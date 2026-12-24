import {themeOf} from '../ui/themes.js';
import test from 'node:test';
import assert from 'node:assert/strict';

// A minimal browser surface for the host bridge.
const calls = [];
globalThis.window = new EventTarget();
globalThis.window.__TAURI__ = {core: {invoke: async (cmd, args) => { calls.push([cmd, args]); return 'done'; }}};
globalThis.localStorage = {store: {}, getItem(k) { return this.store[k] ?? null; }, setItem(k, v) { this.store[k] = String(v); }};
globalThis.CustomEvent ??= class extends Event { constructor(type, init) { super(type); this.detail = init?.detail; } };
localStorage.setItem('edge.general.v1', JSON.stringify({primary: '#111111', accent: '#222222'}));
const {registerFrame, handleMessage, packageState, isPackageWindow} = await import('../ui/package-bridge.js');

function fakeFrame() {
  const posted = [];
  const contentWindow = {postMessage: (message, origin) => posted.push([message, origin])};
  const frame = new EventTarget();
  frame.contentWindow = contentWindow;
  return {frame, posted, load: () => frame.dispatchEvent(new Event('load'))};
}
const settle = () => new Promise(resolve => setTimeout(resolve, 0));

test('a frame gets its state when its SDK is ready', async () => {
  const {frame, posted, load} = fakeFrame();
  registerFrame(frame, {viewer: 'v1', feed: 'f1'});
  load();
  window.dispatchEvent(Object.assign(new Event('message'), {source: frame.contentWindow, data: {dashledge: 1, type: 'ready'}}));
  await settle();
  const [message] = posted.at(-1);
  assert.equal(message.type, 'state');
  assert.deepEqual(message.state, {instanceID: 'omlx-dashboard@v1', touchMode: false, displayName: '', serverName: '', host: '', connectionType: '', viewport: 'reference',
    theme: {mode: 'dark', ...themeOf('dashledge'), primary: '#111111', accent: '#222222'}, permissions: []});
  assert.equal(packageState({viewer: 'x', displayName: 'Tower'}).displayName, 'Tower');
});

test('a view that says ready before its frame loads still gets its state and live colors', async () => {
  // The real order: the SDK posts `ready` from <head>, then the frame's load event fires.
  const {frame, posted, load} = fakeFrame();
  const unregister = registerFrame(frame, {viewer: 'v-early', feed: 'f-early', native: true, colors: {accent: '#33aaff'}});
  window.dispatchEvent(Object.assign(new Event('message'), {source: frame.contentWindow, data: {dashledge: 1, type: 'ready'}}));
  await settle();
  assert.equal(posted.at(-1)?.[0].type, 'state', 'ready is answered before load');
  assert.equal(posted.at(-1)[0].state.theme.accent, '#33aaff');
  assert.equal(posted.at(-1)[0].state.viewport, 'native');
  load();
  const count = posted.length;
  unregister.colors({accent: '#ff8fb1'});
  assert.equal(posted.length, count + 1, 'load does not undo readiness');
  assert.equal(posted.at(-1)[0].state.theme.accent, '#ff8fb1');
  assert.ok(isPackageWindow(frame.contentWindow));
  unregister();
  assert.ok(!isPackageWindow(frame.contentWindow));
});

test('messages from windows that are not registered package frames are ignored', async () => {
  const before = calls.length;
  const stranger = {postMessage() { throw Error('should not reply'); }};
  window.dispatchEvent(Object.assign(new Event('message'), {source: stranger,
    data: {dashledge: 1, type: 'command', id: 1, name: 'model', args: {}}}));
  await settle();
  assert.equal(calls.length, before);
  assert.equal(isPackageWindow(stranger), false);
});

test('only commands the manifest declares reach the host', async () => {
  const declared = fakeFrame(), plain = fakeFrame();
  const entry = {frame: declared.frame, viewer: 'v2', feed: 'f2', commands: ['refresh']};
  await handleMessage(entry, {type: 'command', id: 7, name: 'refresh', args: {fast: true}});
  assert.deepEqual(calls.at(-1), ['widget_command', {id: 'f2', viewer: 'v2', name: 'refresh', args: {fast: true}}]);
  assert.deepEqual(declared.posted.at(-1)[0], {dashledge: 1, type: 'reply', id: 7, value: 'done', error: undefined});
  const before = calls.length;
  await handleMessage({frame: plain.frame, viewer: 'v3', feed: 'f3', commands: []}, {type: 'command', id: 8, name: 'refresh', args: {}});
  await handleMessage({frame: plain.frame, viewer: 'v3', feed: 'f3', commands: ['refresh']}, {type: 'command', id: 9, name: 'set_secret', args: {}});
  assert.equal(calls.length, before);
  assert.deepEqual(plain.posted.map(([m]) => m.error), ['Unknown widget command', 'Unknown widget command']);
});

test('a touch command reaches the collector only on screen, right after a touch', async () => {
  const {frame, posted} = fakeFrame();
  const entry = {frame, viewer: 'v-touch', feed: 'f-touch', commands: ['power', 'refresh'], touchCommands: ['power']};
  const power = id => handleMessage(entry, {type: 'command', id, name: 'power', args: {vm: 'a', action: 'start'}});
  const before = calls.length;

  // No touch: refused, and the host never hears of it. A plain command still goes through.
  await power(1);
  assert.equal(posted.at(-1)[0].error, 'This works only after a tap in the widget');
  assert.equal(calls.length, before);
  await handleMessage(entry, {type: 'command', id: 2, name: 'refresh', args: null});
  assert.deepEqual(calls.at(-1), ['widget_command', {id: 'f-touch', viewer: 'v-touch', name: 'refresh', args: null}]);

  // A stale touch counts for nothing; a fresh one lets it through.
  frame.__lastTouch = Date.now() - 5000;
  await power(3);
  assert.equal(posted.at(-1)[0].error, 'This works only after a tap in the widget');
  frame.__lastTouch = Date.now();
  await power(4);
  assert.deepEqual(calls.at(-1), ['widget_command', {id: 'f-touch', viewer: 'v-touch', name: 'power', args: {vm: 'a', action: 'start'}}]);

  // A frame on a hidden page is refused even right after a touch, in a loop.
  frame.closest = selector => selector === '[hidden]' ? {} : null;
  globalThis.document = {hidden: false};
  const count = calls.length;
  try {
    for (let id = 10; id < 20; id++) {
      frame.__lastTouch = Date.now();
      await power(id);
    }
  } finally {
    delete globalThis.document;
  }
  assert.equal(calls.length, count);
  assert.equal(posted.at(-1)[0].error, 'This works only while the widget is on screen');

  // Listing a name in touchCommands never makes an undeclared command reach the host.
  const stray = fakeFrame();
  await handleMessage({frame: stray.frame, viewer: 'v-stray', feed: 'f-stray', commands: [], touchCommands: ['power']},
    {type: 'command', id: 30, name: 'power', args: {}});
  assert.equal(stray.posted.at(-1)[0].error, 'Unknown widget command');
  assert.equal(calls.length, count);
});

test('a music-service sign-in starts only with the permission, on screen, once per tap', async () => {
  const {frame, posted} = fakeFrame();
  const entry = {frame, viewer: 'v-music', feed: 'f-music', commands: [], permissions: ['music.services'], linkTouch: null, linkFocusSpent: false};
  const link = id => handleMessage(entry, {type: 'command', id, name: 'music.link', args: {service: 12, household: 'Sonos_H', device: '00-00-5E-00-53-00:1', token: 'x'}});
  const before = calls.length;

  // No touch: refused before the host hears of it.
  await link(1);
  assert.equal(posted.at(-1)[0].error, 'Error: Sign-in opens only after a tap in the widget');
  assert.equal(calls.length, before);

  // A fresh touch starts one sign-in with only the service, household and device.
  frame.__lastTouch = Date.now();
  await link(2);
  assert.deepEqual(calls.at(-1), ['package_music_link', {id: 'f-music', viewer: 'v-music', service: 12, household: 'Sonos_H', device: '00-00-5E-00-53-00:1'}]);
  await link(3);
  assert.equal(posted.at(-1)[0].error, 'Error: Sign-in opens only after a tap in the widget');
  assert.equal(calls.length, before + 1);

  // Hidden page: refused even right after a touch, in a loop.
  frame.closest = selector => selector === '[hidden]' ? {} : null;
  globalThis.document = {hidden: false};
  try {
    for (let id = 10; id < 20; id++) {
      frame.__lastTouch = Date.now() + id;
      await link(id);
    }
  } finally {
    delete globalThis.document;
    frame.closest = () => null;
  }
  assert.equal(calls.length, before + 1);
  assert.equal(posted.at(-1)[0].error, 'Error: Sign-in opens only while the widget is on screen');

  // Asking whether it's signed in needs no tap, and passes no more than the service and household.
  await handleMessage(entry, {type: 'command', id: 30, name: 'music.linked', args: {service: 12, household: 'Sonos_H'}});
  assert.deepEqual(calls.at(-1), ['package_music_linked', {id: 'f-music', viewer: 'v-music', service: 12, household: 'Sonos_H'}]);

  // Without the permission both are unknown commands.
  const bare = fakeFrame();
  bare.frame.__lastTouch = Date.now();
  for (const name of ['music.link', 'music.linked']) {
    await handleMessage({frame: bare.frame, viewer: 'v-bare', feed: 'f-bare', commands: [], permissions: []}, {type: 'command', id: 40, name, args: {service: 12}});
    assert.equal(bare.posted.at(-1)[0].error, 'Unknown widget command');
  }
  assert.equal(calls.length, before + 2);
});

test('a link opens only with the permission, on screen, once per tap', async () => {
  const {frame, posted} = fakeFrame();
  const entry = {frame, viewer: 'v-link', feed: 'f-link', commands: [], permissions: ['links'], linkTouch: null, linkFocusSpent: false};
  const open = (id, url = 'https://github.com/o/r/pull/1') => handleMessage(entry, {type: 'command', id, name: 'link.open', args: {url}});
  const before = calls.length;

  // No touch: refused before the host hears of it.
  await open(1);
  assert.equal(posted.at(-1)[0].error, 'Error: Links open only after a tap in the widget');
  frame.__lastTouch = Date.now() - 5000;
  await open(2);
  assert.equal(posted.at(-1)[0].error, 'Error: Links open only after a tap in the widget');
  assert.equal(calls.length, before);

  // A fresh touch opens one page; the same touch can't open a second.
  frame.__lastTouch = Date.now();
  await open(3);
  assert.deepEqual(calls.at(-1), ['package_open_link', {id: 'f-link', viewer: 'v-link', url: 'https://github.com/o/r/pull/1'}]);
  assert.equal(posted.at(-1)[0].value, true);
  await open(4, 'https://github.com/o/r/pull/2');
  assert.equal(posted.at(-1)[0].error, 'Error: Links open only after a tap in the widget');
  assert.equal(calls.length, before + 1);

  // Hidden page: refused even right after a touch, in a loop.
  frame.closest = selector => selector === '[hidden]' ? {} : null;
  globalThis.document = {hidden: false};
  try {
    for (let id = 10; id < 20; id++) {
      frame.__lastTouch = Date.now() + id;
      await open(id);
    }
  } finally {
    delete globalThis.document;
    frame.closest = () => null;
  }
  assert.equal(calls.length, before + 1);
  assert.equal(posted.at(-1)[0].error, 'Error: Links open only while the widget is on screen');

  // No URL, or one too long, never reaches the host (Rust checks the origin itself).
  frame.__lastTouch = Date.now() + 100;
  await open(30, '');
  assert.match(posted.at(-1)[0].error, /full https URL/);
  await open(31, 'https://github.com/' + 'a'.repeat(2048));
  assert.match(posted.at(-1)[0].error, /full https URL/);
  assert.equal(calls.length, before + 1);

  // Without the permission it's an unknown command.
  const bare = fakeFrame();
  bare.frame.__lastTouch = Date.now();
  await handleMessage({frame: bare.frame, viewer: 'v-bare', feed: 'f-bare', commands: [], permissions: []},
    {type: 'command', id: 40, name: 'link.open', args: {url: 'https://github.com/'}});
  assert.equal(bare.posted.at(-1)[0].error, 'Unknown widget command');
  assert.equal(calls.length, before + 1);
});

test('swipes, the page picker and gesture verdicts are forwarded safely', async () => {
  const {frame} = fakeFrame();
  const entry = {frame, viewer: 'v4', feed: 'f4', commands: []};
  const steps = [];
  window.addEventListener('edgepageswipe', e => steps.push(e.detail));
  let picker = 0;
  window.addEventListener('edgepagepicker', () => picker++);
  await handleMessage(entry, {type: 'swipe', step: 1});
  await handleMessage(entry, {type: 'swipe', step: 40});
  frame.__lastTouch = Date.now(); // the picker opens only after a touch
  await handleMessage(entry, {type: 'pagepicker'});
  await handleMessage(entry, {type: 'gesture', page: 'yes'});
  assert.deepEqual(steps, [1]);
  assert.equal(picker, 1);
  assert.equal(frame.__gestureVerdict, false, 'only a literal true turns the page');
  await handleMessage(entry, {type: 'gesture', page: true});
  assert.equal(frame.__gestureVerdict, true);
});

test('a mouse swipe-up inside a view reaches the host in dashboard coordinates', async () => {
  // A frame drawn at half size along the bottom of the dashboard.
  const frame = {getBoundingClientRect: () => ({left: 640, top: 270, width: 640, height: 270}),
    offsetWidth: 1280, offsetHeight: 540, clientLeft: 0, clientTop: 0};
  const lifts = [];
  window.__edgeLift = (...points) => lifts.push(points);
  const entry = {frame, viewer: 'v9', feed: 'f9', commands: []};
  // A lift the user didn't make (no recent touch, no focus) opens nothing.
  await handleMessage(entry, {type: 'lift', from: [640, 530], to: [640, 330]});
  assert.deepEqual(lifts, []);
  // In the preview, the clicked frame holds keyboard focus.
  globalThis.document = {hidden: false, activeElement: frame};
  try {
    await handleMessage(entry, {type: 'lift', from: [640, 530], to: [640, 330]});
  } finally {
    delete globalThis.document;
  }
  frame.__lastTouch = Date.now();
  await handleMessage(entry, {type: 'lift', from: ['640', 530], to: [640, 330]});
  await handleMessage(entry, {type: 'lift', from: [640, 530]});
  assert.deepEqual(lifts, [[960, 535, 960, 435]]);
  delete window.__edgeLift;
});

test('package data reaches the frame once its SDK is ready, and only declared actions run', async () => {
  const {frame, posted, load} = fakeFrame();
  const unregister = registerFrame(frame, {viewer: 'v5', feed: 'pkg-1', actions: ['toggle']});
  unregister.deliver({rev: 3, data: {temp: 21}, error: null});
  assert.equal(posted.length, 0, 'nothing is sent before the frame is ready');
  load();
  window.dispatchEvent(Object.assign(new Event('message'), {source: frame.contentWindow, data: {dashledge: 1, type: 'ready'}}));
  await settle();
  assert.deepEqual(posted.at(-1)[0], {dashledge: 1, type: 'data', rev: 3, data: {temp: 21}, error: null});
  unregister.deliver({rev: 4, data: {temp: 22}, error: null});
  assert.equal(posted.at(-1)[0].rev, 4);
  const entry = unregister.entry;
  await handleMessage(entry, {type: 'command', id: 1, name: 'action', args: {id: 'toggle', args: {entity: 'light.desk'}}});
  assert.deepEqual(calls.at(-1), ['package_action', {id: 'pkg-1', viewer: 'v5', action: 'toggle', args: {entity: 'light.desk'}}]);
  const before = calls.length;
  await handleMessage(entry, {type: 'command', id: 2, name: 'action', args: {id: 'reboot'}});
  assert.equal(calls.length, before);
  assert.equal(posted.at(-1)[0].error, 'Unknown widget command');
  unregister();
});

test('a package’s server name is read from its data and sent with its state', async () => {
  const {frame, posted, load} = fakeFrame();
  const unregister = registerFrame(frame, {viewer: 'v6', feed: 'pkg-2', host: 'hub.local', serverField: 'info.value.location_name'});
  load();
  window.dispatchEvent(Object.assign(new Event('message'), {source: frame.contentWindow, data: {dashledge: 1, type: 'ready'}}));
  await settle();
  unregister.deliver({rev: 1, data: {info: {value: {location_name: 'Home'}}}, error: null});
  const state = posted.map(([m]) => m).filter(m => m.type === 'state').at(-1).state;
  assert.equal(state.serverName, 'Home');
  assert.equal(state.host, 'hub.local');
  unregister();
});

test('a view learns its connection type from state', () => {
  assert.equal(packageState({viewer: 'x', connectionType: 'jellyfin'}).connectionType, 'jellyfin');
  assert.equal(packageState({viewer: 'x'}).connectionType, '');
});

test('views turn pages, open the picker and focus the window only after the user acts', async () => {
  const {frame} = fakeFrame();
  const entry = {frame, viewer: 'v-nav', feed: 'f-nav'};
  const seen = [];
  const swipe = e => seen.push(['swipe', e.detail]), picker = () => seen.push(['picker']);
  window.addEventListener('edgepageswipe', swipe);
  window.addEventListener('edgepagepicker', picker);
  const focusCalls = () => calls.filter(([cmd]) => cmd === 'focus_window').length;
  const before = focusCalls();

  // No touch yet: the picker and focus are refused; an on-screen swipe still turns.
  await handleMessage(entry, {type: 'pagepicker'});
  await handleMessage(entry, {type: 'focus-window'});
  await handleMessage(entry, {type: 'swipe', step: 1});
  await handleMessage(entry, {type: 'swipe', step: 5});
  assert.deepEqual(seen, [['swipe', 1]]);
  assert.equal(focusCalls(), before);

  // Right after a forwarded touch, both are honored.
  frame.__lastTouch = Date.now();
  await handleMessage(entry, {type: 'pagepicker'});
  await handleMessage(entry, {type: 'focus-window'});
  assert.deepEqual(seen.at(-1), ['picker']);
  assert.equal(focusCalls(), before + 1);

  // A stale touch counts for nothing.
  frame.__lastTouch = Date.now() - 5000;
  await handleMessage(entry, {type: 'focus-window'});
  assert.equal(focusCalls(), before + 1);

  // A frame on a hidden page can't turn pages at all.
  frame.closest = selector => selector === '[hidden]' ? {} : null;
  globalThis.document = {hidden: false};
  try {
    await handleMessage(entry, {type: 'swipe', step: -1});
    frame.__lastTouch = Date.now();
    await handleMessage(entry, {type: 'pagepicker'});
  } finally {
    delete globalThis.document;
  }
  assert.equal(seen.length, 2);
  window.removeEventListener('edgepageswipe', swipe);
  window.removeEventListener('edgepagepicker', picker);
});

test('in a desktop window, a click is the only user action, and a covered window refuses', async () => {
  // Pinned to the Mac desktop (desktop-host.js), no Edge touch ever reaches the frame:
  // keyboard focus from a click is what counts, and a hidden document (the window
  // covered or on another Space) refuses everything, in a loop.
  const {frame, posted} = fakeFrame();
  const entry = {frame, viewer: 'v-desk', feed: 'f-desk', commands: ['power'], touchCommands: ['power'],
    permissions: ['links'], linkTouch: null, linkFocusSpent: false};
  const power = id => handleMessage(entry, {type: 'command', id, name: 'power', args: {}});
  const open = id => handleMessage(entry, {type: 'command', id, name: 'link.open', args: {url: 'https://github.com/o/r'}});
  const before = calls.length;
  try {
    globalThis.document = {hidden: false, activeElement: null};
    await power(1);
    assert.equal(posted.at(-1)[0].error, 'This works only after a tap in the widget');
    await open(2);
    assert.equal(posted.at(-1)[0].error, 'Error: Links open only after a tap in the widget');
    assert.equal(calls.length, before);

    globalThis.document = {hidden: false, activeElement: frame};
    await power(3);
    assert.deepEqual(calls.at(-1), ['widget_command', {id: 'f-desk', viewer: 'v-desk', name: 'power', args: {}}]);
    await open(4);
    assert.equal(calls.at(-1)[0], 'package_open_link');
    await open(5);
    assert.equal(posted.at(-1)[0].error, 'Error: Links open only after a tap in the widget', 'one page per click');

    const count = calls.length;
    globalThis.document = {hidden: true, activeElement: frame};
    for (let id = 10; id < 20; id++) await power(id);
    entry.linkFocusSpent = false;
    await open(20);
    await handleMessage(entry, {type: 'focus-window'});
    assert.equal(calls.length, count);
    assert.equal(posted.at(-1)[0].error, 'Error: Links open only while the widget is on screen');
  } finally {
    delete globalThis.document;
  }
});
