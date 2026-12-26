import './helpers/bundled-packages.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {addOriginalPages, titles} from '../ui/model.js';
import {installed, widgetInfo, connectionsFor, defaultSource} from '../ui/widget-catalog.js';
import {retireWidgets} from '../ui/upgrade-retired.js';
import {handOff, handoffs, waitingHandoff} from '../ui/upgrade-handoff.js';

// A layout saved by Dashledge 0.6.5, before bundled widgets were packages. Loading it
// runs the hand-offs, as every load does: Proxmox, Unraid, Emby and oMLX have since become plugins, and ComfyUI has left.
const saved = () => ({
  version: 1, originalDashboards: true,
  pages: [
    {id: 'p1', name: 'Servers', preset: 'Three', slots: [
      {id: 's1', kind: 'unraid', source: 'u1', volume: ''},
      {id: 's2', kind: 'proxmox', source: 'x1', volume: ''},
      {id: 's3', kind: 'emby', source: 'e1', volume: ''}]},
    {id: 'p2', name: 'Studio', preset: 'Featured', slots: [
      {id: 's4', kind: 'comfy', source: 'c1', volume: ''},
      {id: 's5', kind: 'omlx', source: 'o2', volume: ''}]},
  ],
  sources: [
    {id: 'u1', kind: 'unraid', name: 'Tower', address: 'http://tower.local:8043/api/v1/'},
    {id: 'x1', kind: 'proxmox', name: 'Cluster', address: 'https://pve.local:8006', gpuGuests: {101: 'root@worker.local'}},
    {id: 'e1', kind: 'emby', name: 'Media', address: 'http://media.local:8096/emby/'},
    {id: 'c1', kind: 'comfy', name: 'Worker', address: 'http://worker.local:8188'},
    {id: 'c2', kind: 'comfy', name: 'Worker 2', address: 'http://worker2.local:8188'},
    {id: 'o1', kind: 'omlx', name: 'Studio Mac', address: 'http://localhost:8000'},
    {id: 'o2', kind: 'omlx', name: 'Laptop', address: 'http://laptop.local:8000'},
  ],
  widgetDefaults: {omlx: 'o2'},
  plugins: [],
});

const loaded = () => { const config = saved(); retireWidgets(config); handOff(config); return config; };

test('every 0.6.5 placement still resolves to a bundled widget, or waits for its plugin', () => {
  const config = loaded();
  for (const page of config.pages) for (const slot of page.slots) {
    if (slot.kind === 'empty') continue;
    const waiting = waitingHandoff(config, slot.kind);
    if (waiting) { assert.equal(handoffs[waiting.from].id, slot.kind); continue; }
    assert.ok(installed(config, slot.kind), slot.kind + ' is installed');
    const info = widgetInfo(config, slot.kind);
    assert.equal(info.title, titles[slot.kind]);
    assert.equal(info.icon, '/widget-icon/' + slot.kind);
    assert.ok(info.version, slot.kind + ' keeps a version');
  }
});

test('saved connections and defaults still apply', () => {
  const config = loaded();
  // oMLX's connections and default wait for its plugin, in order.
  assert.deepEqual(config.sources.filter(s => s.kind === 'plugin.dashledge.omlx').map(s => s.id), ['o1', 'o2']);
  assert.equal(config.widgetDefaults['plugin.dashledge.omlx'], 'o2');
  assert.ok(!config.sources.some(s => s.kind === 'comfy'), 'ComfyUI’s connections go with it');
  assert.deepEqual(config.sources.find(s => s.id === 'u1'), {id: 'u1', kind: 'plugin.dashledge.unraid', name: 'Tower', address: 'http://tower.local:8043/api/v1/'});
});

test('an upgraded layout gets no duplicate dashboard pages', () => {
  const config = loaded();
  assert.equal(addOriginalPages(config), false);
  assert.equal(config.pages.length, 2);
});
