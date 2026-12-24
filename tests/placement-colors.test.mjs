import './helpers/bundled-packages.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {followsColors, colorKeys, placementOverride, placementColors, applyTileColors, writePreview, readPreview, clearPreview, rebaseDraft, PREVIEW_KEY, HIGHLIGHTS, TEXTS} from '../ui/placement-colors.js';
import {packageInfo} from '../ui/packages.js';
import {packageEntry} from '../ui/widget-catalog.js';

globalThis.window ??= new EventTarget();
globalThis.window.__TAURI__ ??= {core: {invoke: async () => null}};
globalThis.localStorage ??= {store: {}, getItem(k) { return this.store[k] ?? null; }, setItem(k, v) { this.store[k] = String(v); }, removeItem(k) { delete this.store[k]; }};
localStorage.removeItem ??= function (k) { delete this.store[k]; };
const {registerFrame, handleMessage} = await import('../ui/package-bridge.js');

const general = {primary: '#edf0e6', accent: '#f88d4f'};

test('two placements of one widget keep their own colors', () => {
  const page = {slots: [{id: 'a', kind: 'cpu', colors: {accent: '#33aaff'}}, {id: 'b', kind: 'cpu'}]};
  assert.deepEqual(placementColors(page.slots[0], general), {primary: '#edf0e6', accent: '#33aaff'});
  assert.deepEqual(placementColors(page.slots[1], general), general);
  assert.deepEqual(placementColors({colors: {primary: 'red', accent: '#ZZZZZZ'}}, general), general, 'invalid values fall back');
});

test('only real changes are saved as an override', () => {
  assert.deepEqual(placementOverride({primary: '#FFFFFF', accent: '#f88d4f'}, general), {primary: '#ffffff'});
  assert.equal(placementOverride({primary: '#edf0e6', accent: null}, general), null, 'matching General is not an override');
  assert.equal(placementOverride({primary: 'url(x)'}, general), null);
});

test('widgets that follow General colors are the ones that can override them', () => {
  for (const kind of ['cpu', 'gpu', 'memory', 'disk', 'network', 'machine', 'power', 'interfaces', 'volumes', 'clock', 'world', 'focus', 'notes']) assert.ok(followsColors(kind), kind);
  for (const kind of ['spotify', 'applemusic', 'photos', 'markets', 'rundmd', 'googledesk', 'empty']) assert.ok(!followsColors(kind), kind);
  assert.ok(!followsColors('slackmentions', {slack: true}));
  assert.ok(followsColors('omlx', {bundled: packageInfo.get('omlx')}));
  assert.ok(followsColors('plugin.x', {custom: packageEntry({id: 'plugin.x', title: 'X', tier: 'view', view: {theme: true}})}));
  assert.ok(!followsColors('plugin.y', {custom: packageEntry({id: 'plugin.y', title: 'Y', tier: 'view', view: {}})}));
  assert.ok(followsColors('plugin.v1', {custom: {id: 'plugin.v1', feed: 'mac'}}), 'single-value widgets use the tile colors');
});

test('a placement offers only the colors its widget shows', () => {
  for (const kind of ['cpu', 'gpu', 'memory', 'disk', 'network', 'machine', 'power', 'interfaces', 'volumes']) assert.deepEqual(colorKeys(kind), ['accent', 'primary'], kind);
  for (const kind of ['clock', 'world', 'focus', 'notes']) assert.deepEqual(colorKeys(kind), ['primary'], kind);
  for (const kind of ['spotify', 'markets', 'empty']) assert.deepEqual(colorKeys(kind), [], kind);
  assert.deepEqual(colorKeys('slackmentions', {slack: true}), []);
  assert.deepEqual(colorKeys('omlx', {bundled: packageInfo.get('omlx')}), ['accent', 'primary']);
  assert.deepEqual(colorKeys('plans', {bundled: packageInfo.get('plans')}), ['accent', 'primary'], 'AI Plan Monitor offers what a GPU tile does');
});

test('a package offers only the colors its manifest lists', () => {
  const bundled = theme => ({view: {entry: 'index.html', ...(theme === undefined ? {} : {theme})}});
  assert.deepEqual(colorKeys('w', {bundled: bundled(true)}), ['accent', 'primary']);
  assert.deepEqual(colorKeys('w', {bundled: bundled(['accent'])}), ['accent']);
  assert.deepEqual(colorKeys('w', {bundled: bundled(['text'])}), ['primary'], 'the manifest\'s text is the Text picker');
  assert.deepEqual(colorKeys('w', {bundled: bundled(['text', 'accent'])}), ['accent', 'primary']);
  assert.deepEqual(colorKeys('w', {bundled: bundled(false)}), []);
  assert.deepEqual(colorKeys('w', {bundled: bundled()}), []);
  const plugin = theme => packageEntry({id: 'plugin.t', title: 'T', tier: 'view', view: {entry: 'index.html', theme}});
  assert.deepEqual(plugin(['accent']).theme, ['accent']);
  assert.deepEqual(colorKeys('plugin.t', {custom: plugin(['accent'])}), ['accent']);
  assert.deepEqual(colorKeys('plugin.t', {custom: plugin(['text'])}), ['primary']);
  assert.deepEqual(colorKeys('plugin.t', {custom: plugin(true)}), ['accent', 'primary']);
  assert.deepEqual(colorKeys('plugin.t', {custom: plugin(false)}), []);
  assert.ok(!('theme' in plugin(false)));
  assert.ok(followsColors('plugin.t', {custom: plugin(['text'])}));
  assert.deepEqual(colorKeys('plugin.old', {custom: {apiVersion: 2, theme: true}}), ['accent', 'primary'], 'a saved catalog entry from before the list still offers both');
});

test('a tile scopes its override and returns to General without one', () => {
  const props = new Map(), attrs = new Set();
  const box = {style: {setProperty: (k, v) => props.set(k, v), removeProperty: k => props.delete(k)},
    toggleAttribute: (name, on) => on ? attrs.add(name) : attrs.delete(name)};
  applyTileColors(box, {colors: {accent: '#33aaff'}});
  assert.deepEqual([...props], [['--highlight', '#33aaff']]);
  assert.ok(attrs.has('data-colors'));
  applyTileColors(box, {});
  assert.equal(props.size, 0);
  assert.ok(!attrs.has('data-colors'));
});

test('a package view gets its placement colors and live changes', async () => {
  const posted = [];
  const frame = new EventTarget();
  frame.contentWindow = {postMessage: message => posted.push(message)};
  const unregister = registerFrame(frame, {viewer: 'v', feed: 'f', colors: {accent: '#33aaff'}});
  frame.dispatchEvent(new Event('load'));
  await handleMessage(unregister.entry, {dashledge: 1, type: 'ready'});
  assert.equal(posted.at(-1).state.theme.accent, '#33aaff');
  unregister.colors(null);
  assert.equal(posted.at(-1).state.theme.accent, '#f88d4f', 'back to General');
});

test('a placement draft previews on one placement until it is cleared', () => {
  writePreview('slot-a', {colors: {primary: null, accent: '#33AAFF'}});
  assert.deepEqual(readPreview(), {slot: 'slot-a', colors: {accent: '#33aaff'}});
  writePreview('slot-a', {colors: {primary: '#edf0e6', accent: null}});
  assert.deepEqual(readPreview(), {slot: 'slot-a', colors: {primary: '#edf0e6'}}, 'a preview shows even a General color');
  writePreview('slot-a', {colors: {primary: null, accent: null}});
  assert.deepEqual(readPreview(), {slot: 'slot-a', colors: null}, 'following General previews no override');
  writePreview('slot-b', {colors: null, packageSettings: {metric: 'memory', trace: false}});
  assert.deepEqual(readPreview(), {slot: 'slot-b', colors: null, packageSettings: {metric: 'memory', trace: false}}, 'settings preview with the colors');
  assert.equal(readPreview(JSON.stringify({slot: 'slot-b', colors: {}, packageSettings: [1], at: Date.now()})).packageSettings, undefined, 'settings must be an object');
  const stale = JSON.stringify({slot: 'slot-a', colors: {accent: '#33aaff'}, at: Date.now() - 11 * 60 * 1000});
  assert.equal(readPreview(stale), null, 'an abandoned preview expires');
  assert.equal(readPreview('not json'), null);
  clearPreview();
  assert.equal(localStorage.getItem(PREVIEW_KEY), null);
  assert.equal(readPreview(), null);
});

test('the curated palettes are valid colors with names', () => {
  for (const [name, value] of [...HIGHLIGHTS, ...TEXTS]) {
    assert.ok(name && /^#[0-9a-f]{6}$/.test(value), name);
    assert.deepEqual(placementOverride({accent: value}, general), value === general.accent ? null : {accent: value});
  }
  assert.equal(new Set(HIGHLIGHTS.map(([, v]) => v)).size, HIGHLIGHTS.length, 'no duplicate swatches');
});

test('a placement draft rebases onto a save made elsewhere instead of reverting it', () => {
  const saved = {colors: {primary: null, accent: '#c4f38f'}, packageSettings: {units: 'metric', refresh: 30}};
  const draft = {slot: 's1', kind: 'k', base: structuredClone(saved), ...structuredClone(saved)};
  // In the editor the user changes the refresh only.
  draft.packageSettings.refresh = 60;
  // Meanwhile the Edge's gear saves new units and an accent.
  const fromGear = {colors: {primary: null, accent: '#7cc4ff'}, packageSettings: {units: 'imperial', refresh: 30}};
  rebaseDraft(draft, fromGear);
  assert.deepEqual(draft.packageSettings, {units: 'imperial', refresh: 60}, 'the gear’s units stay; the draft’s refresh stays');
  assert.deepEqual(draft.colors, {primary: null, accent: '#7cc4ff'}, 'colors the draft never touched follow the save');
  assert.deepEqual(draft.base, fromGear);

  // An untouched draft simply becomes the new saved values, so it isn't dirty.
  const idle = {base: structuredClone(saved), ...structuredClone(saved)};
  rebaseDraft(idle, fromGear);
  assert.deepEqual({colors: idle.colors, packageSettings: idle.packageSettings}, fromGear);

  // A color the user picked here survives a gear save of settings.
  const picked = {base: structuredClone(saved), ...structuredClone(saved)};
  picked.colors.primary = '#e3edf7';
  rebaseDraft(picked, {...saved, packageSettings: {units: 'imperial', refresh: 30}});
  assert.equal(picked.colors.primary, '#e3edf7');
  assert.equal(picked.packageSettings.units, 'imperial');
});
