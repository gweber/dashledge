import './helpers/bundled-packages.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {originalKinds} from '../ui/model.js';
import {retireWidgets, retiredWidgets} from '../ui/upgrade-retired.js';

// A layout saved while Ember was bundled: its own full-screen page, a tile beside other
// widgets, a hidden flag and a default.
const saved = () => ({
  version: 1, originalDashboards: true,
  pages: [
    {id: 'p1', name: 'Studio', preset: 'Three', slots: [
      {id: 's1', kind: 'omlx', source: 'o1', volume: ''},
      {id: 's2', kind: 'ember', source: '', volume: '', packageSettings: {view: 'chat'}, colors: {accent: '#f00'}},
      {id: 's3', kind: 'comfy', source: 'c1', volume: ''},
      {id: 's5', kind: 'clock', source: '', volume: ''}]},
    {id: 'p2', name: 'Ember', preset: 'One', slots: [{id: 's4', kind: 'ember', source: '', volume: ''}]},
  ],
  sources: [{id: 'o1', kind: 'omlx', name: 'Studio Mac', address: 'http://localhost:8000'},
    {id: 'c1', kind: 'comfy', name: 'Worker', address: 'http://worker.local:8188'}],
  widgetDefaults: {ember: '', omlx: 'o1'},
  removedWidgets: ['ember', 'weather'],
  plugins: [],
});

test('no retired widget is still bundled', () => {
  for (const kind of retiredWidgets) assert.ok(!originalKinds.includes(kind), kind);
});

test('a retired widget leaves an empty section where it was', () => {
  const config = saved();
  assert.equal(retireWidgets(config), true);
  const studio = config.pages.find(p => p.id === 'p1');
  assert.deepEqual(studio.slots.map(s => [s.id, s.kind]), [['s1', 'omlx'], ['s2', 'empty'], ['s3', 'empty'], ['s5', 'clock']]);
  assert.deepEqual(studio.slots[1], {id: 's2', kind: 'empty', source: '', volume: ''}, 'its settings and colors go with it');
});

test('its own page goes, and so do its connections, hidden flag and default', () => {
  const config = saved();
  retireWidgets(config);
  assert.deepEqual(config.pages.map(p => p.id), ['p1']);
  assert.deepEqual(config.removedWidgets, ['weather']);
  assert.deepEqual(config.widgetDefaults, {omlx: 'o1'});
  assert.deepEqual(config.sources.map(s => s.id), ['o1']);
});

test('the last page stays, empty', () => {
  const config = saved();
  config.pages = [config.pages[1]];
  retireWidgets(config);
  assert.deepEqual(config.pages.map(p => [p.id, p.slots.map(s => s.kind)]), [['p2', ['empty']]]);
});

test('a second load changes nothing', () => {
  const config = saved();
  retireWidgets(config);
  const once = JSON.stringify(config);
  assert.equal(retireWidgets(config), false);
  assert.equal(JSON.stringify(config), once);
});
