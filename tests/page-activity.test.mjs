import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import vm from 'node:vm';
import {pageActivity, pausesWhenHidden} from '../ui/page-activity.js';

const pages = [{id: 'a'}, {id: 'b'}, {id: 'c', whenHidden: 'run'}];
function setup() {
  const log = [], timers = new Map();
  let n = 0;
  const activity = pageActivity((id, level) => log.push(id + ' ' + level), {later: run => { timers.set(++n, run); return n; }, cancel: id => timers.delete(id)});
  return {activity, take: () => log.splice(0), settle: () => { for (const [id, run] of [...timers]) { timers.delete(id); run(); } }, timers};
}

test('a page follows the choice for all pages unless it has its own', () => {
  assert.equal(pausesWhenHidden({}, {pauseHidden: true}), true);
  assert.equal(pausesWhenHidden({}, {pauseHidden: false}), false);
  assert.equal(pausesWhenHidden({whenHidden: 'run'}, {pauseHidden: true}), false);
  assert.equal(pausesWhenHidden({whenHidden: 'pause'}, {pauseHidden: false}), true);
});

test('hidden pages rest, and a page works again once a swipe settles on it', () => {
  const {activity, take, settle, timers} = setup(), on = {pauseHidden: true};
  activity.update(pages, 'a', on);
  assert.deepEqual(take(), ['a running', 'b paused', 'c running']);
  activity.update(pages, 'b', on);
  assert.deepEqual(take(), ['a paused', 'b passing']);
  activity.update(pages, 'b', on); // a redraw while it settles changes nothing
  assert.deepEqual(take(), []);
  settle();
  assert.deepEqual(take(), ['b running']);
  activity.update(pages, 'a', on);
  activity.update(pages, 'c', on); // swiped past before it settled: it never worked
  assert.deepEqual(take(), ['a passing', 'b paused', 'a paused']);
  assert.equal(timers.size, 0);
});

test('turning pausing off wakes every page at once, also one still settling', () => {
  const {activity, take, timers} = setup();
  activity.update(pages, 'a', {pauseHidden: true});
  activity.update(pages, 'b', {pauseHidden: true});
  take();
  activity.update(pages, 'b', {pauseHidden: false});
  assert.deepEqual(take(), ['a running', 'b running']);
  assert.equal(timers.size, 0);
  activity.drop('b');
  activity.update(pages, 'b', {pauseHidden: false});
  assert.deepEqual(take(), ['b running'], 'a rebuilt page is told again');
});

test('a paused view draws nothing, slows its timers and still gets its data', () => {
  const listeners = new Map(), frames = new Map(), timeouts = [], intervals = [], seen = [], styles = new Set();
  let id = 0, now = 0;
  class Document { get hidden() { return false; } }
  const document = Object.assign(new Document(), {documentElement: {dataset: {}, style: {setProperty() {}}}, addEventListener() {}, querySelector: () => null,
    createElement: () => { const style = {remove: () => styles.delete(style)}; return style; }, head: {append: style => styles.add(style)},
    dispatchEvent: event => seen.push(event.type + ' ' + document.hidden)});
  const host = {postMessage() {}};
  const window = {parent: host, addEventListener: (name, run) => listeners.set(name, run),
    requestAnimationFrame: run => { frames.set(++id, run); return id; }, cancelAnimationFrame: n => frames.delete(n),
    setTimeout: (run, delay) => timeouts.push(delay), setInterval: run => intervals.push(run)};
  vm.runInNewContext(readFileSync(new URL('../ui/package-sdk.js', import.meta.url), 'utf8'), {window, document, Document, Event, performance: {now: () => now}});
  const post = data => listeners.get('message')({source: host, data: {dashledge: 1, ...data}});
  const drawn = [], ticks = [];
  window.setInterval(() => ticks.push(now), 50);

  post({type: 'activity', level: 'paused'});
  assert.equal(document.hidden, true);
  assert.equal(document.visibilityState, 'hidden');
  assert.deepEqual(seen, ['visibilitychange true']);
  const still = styles.size;
  window.requestAnimationFrame(() => drawn.push('one'));
  const gone = window.requestAnimationFrame(() => drawn.push('gone'));
  window.cancelAnimationFrame(gone);
  assert.equal(frames.size, 0, 'nothing asks the browser for a frame');
  window.setTimeout(() => {}, 16);
  window.setTimeout(() => {}, 5000);
  assert.deepEqual(timeouts, [1000, 5000]);
  for (now = 0; now < 3000; now += 50) intervals[0]();
  assert.deepEqual(ticks, [0, 1000, 2000]);
  const got = [];
  window.Dashledge.onData(data => got.push(data.rev));
  for (const rev of [1, 2, 3]) post({type: 'data', rev, data: {}});
  assert.deepEqual(got, [1, 2, 3]);

  post({type: 'activity', level: 'passing'});
  assert.equal(document.hidden, true, 'it draws, but doesn’t load yet');
  assert.equal(styles.size, still - 1, 'CSS animations run');
  for (const run of frames.values()) run(0);
  assert.deepEqual(drawn, ['one']);
  post({type: 'activity', level: 'running'});
  assert.deepEqual(seen, ['visibilitychange true', 'visibilitychange false']);
  window.setTimeout(() => {}, 16);
  assert.equal(timeouts.at(-1), 16);
  post({type: 'activity', level: 'nonsense'});
  assert.equal(document.hidden, false);
});
