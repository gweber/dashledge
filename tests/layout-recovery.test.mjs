import test from 'node:test';
import assert from 'node:assert/strict';

const store = {};
globalThis.localStorage = {getItem: k => store[k] ?? null, setItem(k, v) { store[k] = String(v); }, removeItem(k) { delete store[k]; }};
globalThis.window ??= new EventTarget();
const {state} = await import('../ui/common.js');
const KEY = 'edge-workbench.layout.v1';
const quiet = async run => { const log = console.error; console.error = () => {}; try { return await run(); } finally { console.error = log; } };

test('an upgrade step that throws leaves the saved pages alone', () => quiet(() => {
  const saved = JSON.stringify({version: 1, pages: [{id: 'a', name: 'Mine', preset: 'One', slots: [null]}], sources: [], plugins: []});
  store[KEY] = saved;
  assert.equal(state().pages[0].name, 'Mine');
  assert.equal(store[KEY], saved);
}));

test('full storage does not replace the layout with a fresh one', () => quiet(() => {
  store[KEY] = JSON.stringify({version: 1, pages: [{id: 'a', name: 'Mine', preset: 'One', slots: [{id: 's', kind: 'plans', planDisplay: {mode: 'all'}}]}], sources: [], plugins: []});
  const set = localStorage.setItem;
  localStorage.setItem = () => { throw new Error('QuotaExceededError'); };
  try { assert.equal(state().pages[0].name, 'Mine'); } finally { localStorage.setItem = set; }
}));

test('an unreadable layout is kept before a fresh one replaces it', () => {
  store[KEY] = '{"version":1,"pages":[';
  assert.ok(state().pages.length > 0);
  assert.equal(store[KEY + '.unreadable'], '{"version":1,"pages":[');
  assert.equal(JSON.parse(store[KEY]).version, 1);
});
