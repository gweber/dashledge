import './helpers/bundled-packages.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {originalKinds} from '../ui/model.js';
import {handOff, handoffs, waitingHandoff, handoffTitle, finishHandoffs, forgetHandoffs} from '../ui/upgrade-handoff.js';
import {needsYou} from '../ui/overview.js';
import {marketplaceGroups} from '../ui/marketplace.js';

const PLUGIN = 'plugin.dashledge.cluster';
// A pretend bundled widget `cluster` that became the first-party plugin above.
const table = carried => ({cluster: {id: PLUGIN, title: 'Cluster', carry: config => carried.push(config.sources.length)}});

// A layout saved while `cluster` was bundled: a full-screen page, a tile beside another
// widget with its own colours, two connections, a default and a hidden flag elsewhere.
const saved = () => ({
  version: 1,
  pages: [
    {id: 'p1', name: 'Lab', preset: 'Two', slots: [
      {id: 's1', kind: 'omlx', source: 'o1', volume: ''},
      {id: 's2', kind: 'cluster', source: 'c2', volume: '', colors: {accent: '#f00'}}]},
    {id: 'p2', name: 'Cluster', preset: 'One', slots: [{id: 's3', kind: 'cluster', source: 'c1', volume: ''}]},
  ],
  sources: [
    {id: 'o1', kind: 'omlx', name: 'Studio Mac', address: 'http://localhost:8000'},
    {id: 'c1', kind: 'cluster', name: 'Home', address: 'https://pve.local:8006'},
    {id: 'c2', kind: 'cluster', name: '', address: 'https://lab.local:8006/pve', gpuGuests: {101: 'root@worker.local'}},
  ],
  widgetDefaults: {cluster: 'c1', omlx: 'o1'},
  removedWidgets: ['weather'],
  plugins: [],
});

test('every hand-off names a first-party plugin and a widget that is no longer bundled', () => {
  for (const [kind, plugin] of Object.entries(handoffs)) {
    assert.ok(!originalKinds.includes(kind), kind + ' is still bundled');
    assert.match(plugin.id, /^plugin\.dashledge\.[a-z0-9-]+$/);
    assert.ok(plugin.title);
  }
});

test('the hand-off table matches the pairs Rust allows a credential to move between', () => {
  const rust = readFileSync(new URL('../src-tauri/src/handoff.rs', import.meta.url), 'utf8');
  const listed = rust.match(/pub\(crate\) const HANDOFFS: &\[\(&str, &str\)\] = &\[([^\]]*)\];/);
  assert.ok(listed, 'HANDOFFS in handoff.rs');
  const pairs = [...listed[1].matchAll(/\("([^"]+)",\s*"([^"]+)"\)/g)].map(m => [m[1], m[2]]);
  assert.deepEqual(pairs, Object.entries(handoffs).map(([kind, plugin]) => [kind, plugin.id]));
});

test('placements, connections and the default move to the plugin, keeping everything else', () => {
  const carried = [], config = saved();
  assert.equal(handOff(config, table(carried)), true);
  assert.deepEqual(config.pages[0].slots[1], {id: 's2', kind: PLUGIN, source: 'c2', volume: '', colors: {accent: '#f00'}});
  assert.deepEqual(config.pages[1].slots, [{id: 's3', kind: PLUGIN, source: 'c1', volume: ''}]);
  assert.deepEqual(config.pages[0].slots[0], {id: 's1', kind: 'omlx', source: 'o1', volume: ''});
  assert.deepEqual(config.sources.map(s => [s.id, s.kind, s.address]),
    [['o1', 'omlx', 'http://localhost:8000'], ['c1', PLUGIN, 'https://pve.local:8006'], ['c2', PLUGIN, 'https://lab.local:8006/pve']]);
  assert.deepEqual(config.widgetDefaults, {omlx: 'o1', [PLUGIN]: 'c1'});
  assert.deepEqual(config.removedWidgets, ['weather']);
  assert.deepEqual(config.handoffs, {[PLUGIN]: {from: 'cluster', title: 'Cluster'}});
  assert.deepEqual(carried, [3], 'carry runs once, before the connections move');
  // Every later load leaves it alone.
  const after = JSON.stringify(config);
  assert.equal(handOff(config, table(carried)), false);
  assert.equal(JSON.stringify(config), after);
  assert.deepEqual(carried, [3]);
});

test('a hidden widget with nothing placed or saved only loses its hidden flag', () => {
  const carried = [], config = {version: 1, pages: [{id: 'p', name: 'A', preset: 'One', slots: [{id: 's', kind: 'empty'}]}],
    sources: [], plugins: [], removedWidgets: ['cluster', 'weather'], widgetDefaults: {cluster: ''}};
  assert.equal(handOff(config, table(carried)), true);
  assert.deepEqual(config.removedWidgets, ['weather']);
  assert.deepEqual(config.widgetDefaults, {[PLUGIN]: ''});
  assert.equal(config.handoffs, undefined, 'nothing waits for an install');
  assert.deepEqual(carried, []);
});

test('a layout without the retired widget is untouched', () => {
  const config = saved();
  for (const page of config.pages) page.slots = page.slots.filter(s => s.kind !== 'cluster');
  config.sources = config.sources.filter(s => s.kind !== 'cluster');
  delete config.widgetDefaults.cluster;
  const before = JSON.stringify(config);
  assert.equal(handOff(config, table([])), false);
  assert.equal(JSON.stringify(config), before);
});

test('the plugin waits, named, until it is installed', () => {
  const config = saved();
  handOff(config, table([]));
  assert.deepEqual(waitingHandoff(config, PLUGIN), {from: 'cluster', title: 'Cluster'});
  assert.equal(handoffTitle(config, PLUGIN), 'Cluster');
  assert.equal(waitingHandoff(config, 'omlx'), null);
  config.plugins.push({id: PLUGIN, apiVersion: 2, title: 'Cluster'});
  assert.equal(waitingHandoff(config, PLUGIN), null);
});

test('credentials move once the plugin is installed, one request per address', async () => {
  const config = saved();
  handOff(config, table([]));
  const calls = [];
  const invoke = async (method, args) => { calls.push([method, args]); return true; };
  // Not installed yet: nothing is asked of Rust.
  assert.deepEqual(await finishHandoffs(config, invoke), {finished: [], error: null});
  assert.deepEqual(calls, []);
  config.plugins.push({id: PLUGIN, apiVersion: 2, title: 'Cluster'});
  config.sources.push({id: 'c3', kind: PLUGIN, name: 'Same server', address: 'https://pve.local:8006'});
  assert.deepEqual(await finishHandoffs(config, invoke), {finished: [PLUGIN], error: null});
  assert.deepEqual(calls, [
    ['handoff_credential', {from: 'cluster', to: PLUGIN, address: 'https://pve.local:8006'}],
    ['handoff_credential', {from: 'cluster', to: PLUGIN, address: 'https://lab.local:8006/pve'}]]);
  assert.equal(forgetHandoffs(config, [PLUGIN]), true);
  assert.equal(config.handoffs, undefined);
  assert.equal(forgetHandoffs(config, []), false);
});

test('a refused or failed move stays to try again, and names why', async () => {
  const config = saved();
  handOff(config, table([]));
  config.plugins.push({id: PLUGIN, apiVersion: 2, title: 'Cluster'});
  const locked = async (_, {address}) => { if (address.includes('lab')) throw Error('Keychain access was declined'); return true; };
  assert.deepEqual(await finishHandoffs(config, locked), {finished: [], error: 'Keychain access was declined'});
  assert.ok(config.handoffs[PLUGIN], 'still waiting');
  // Nothing saved at an address isn't a failure: the plugin asks for a credential as usual.
  assert.deepEqual(await finishHandoffs(config, async () => false), {finished: [PLUGIN], error: null});
});

test('Overview lists the plugin to install, once, with where it is placed', () => {
  const config = saved();
  handOff(config, table([]));
  const items = needsYou(config, {stateOf: () => ({key: 'ready'}), titleOf: kind => kind});
  const rows = items.filter(item => item.kind === PLUGIN);
  assert.equal(rows.length, 1);
  assert.equal(rows[0].title, 'Cluster moved to the Plugin Directory');
  assert.match(rows[0].detail, /^Lab · Section 2 and Cluster · Section 1 wait for it\. Install it/);
  assert.deepEqual(rows[0].action, {label: 'Install…', route: {tab: 'Marketplace', widget: PLUGIN}});
  config.plugins.push({id: PLUGIN, apiVersion: 2, title: 'Cluster'});
  assert.ok(!needsYou(config, {stateOf: () => ({key: 'ready'})}).some(item => item.id === 'handoff:' + PLUGIN));
});

test('the Plugin Directory lists a waiting replacement under Needs your attention', () => {
  const view = {plugins: [
    {id: PLUGIN, title: 'Cluster', category: 'Servers & storage', available: '1.0.0'},
    {id: 'plugin.dashledge.other', title: 'Other', category: 'Servers & storage', available: '1.0.0'}]};
  assert.deepEqual(marketplaceGroups(view, '', id => id === PLUGIN).attention.map(p => p.id), [PLUGIN]);
  assert.deepEqual(marketplaceGroups(view).attention, []);
  view.plugins[0].installed = '1.0.0';
  assert.deepEqual(marketplaceGroups(view, '', id => id === PLUGIN).attention, []);
});

test('Proxmox moves without its GPU guests, which its plugin doesn’t read', () => {
  const config = {pages: [{id: 'p', name: 'Lab', preset: 'One', slots: [{id: 's', kind: 'proxmox', source: 'x', volume: ''}]}],
    sources: [{id: 'x', kind: 'proxmox', name: 'PVE', address: 'https://pve.local:8006', gpuGuests: {101: 'root@worker.local'}}], plugins: []};
  assert.equal(handOff(config), true);
  assert.deepEqual(config.sources, [{id: 'x', kind: 'plugin.dashledge.proxmox', name: 'PVE', address: 'https://pve.local:8006'}]);
  assert.deepEqual(config.handoffs, {'plugin.dashledge.proxmox': {from: 'proxmox', title: 'Proxmox'}});
  assert.equal(handOff(config), false, 'a second load changes nothing');
});

test('what a carry says it left behind waits with the hand-off', () => {
  const config = saved();
  handOff(config, {cluster: {id: PLUGIN, title: 'Cluster', carry: () => 'Pair it again.'}});
  assert.equal(waitingHandoff(config, PLUGIN).note, 'Pair it again.');
});

test('the note shows wherever the hand-off waits', () => {
  for (const [file, use] of [['dashboard.js', /moved\.note/], ['overview.js', /handoff\.note/], ['marketplace.js', /moved\.note/]])
    assert.match(readFileSync(new URL('../ui/' + file, import.meta.url), 'utf8'), use, file);
});

test('Unraid placements and connections move to the plugin with their address, so the credential follows', () => {
  // What the retired bundled widget declared, and what plugin.dashledge.unraid 1.0.0 declares
  // (dashledge-official-plugins, plugins/unraid/widget.json). The vault keys a credential by
  // kind and endpoint(address), and the hand-off changes only the kind: the same auth and
  // address handling mean the token Rust moves still answers at the same base.
  const bundled = {auth: 'bearer', address: 'path', test: ['system', 'array']};
  const plugin = {auth: 'bearer', address: 'path', test: ['system', 'array']};
  assert.deepEqual(plugin, bundled);
  const config = {
    pages: [{id: 'p', name: 'Servers', preset: 'Two', slots: [
      {id: 's1', kind: 'unraid', source: 'u1', volume: ''},
      {id: 's2', kind: 'reminders', source: '', volume: ''}]}],
    sources: [
      {id: 'u1', kind: 'unraid', name: 'Tower', address: 'http://tower.local:8043/api/v1/'},
    ],
    widgetDefaults: {unraid: 'u1'},
    plugins: [],
  };
  assert.equal(handOff(config), true);
  assert.deepEqual(config.pages[0].slots.map(s => [s.kind, s.source]), [['plugin.dashledge.unraid', 'u1'], ['reminders', '']]);
  assert.deepEqual(config.sources[0], {id: 'u1', kind: 'plugin.dashledge.unraid', name: 'Tower', address: 'http://tower.local:8043/api/v1/'});
  assert.deepEqual(config.widgetDefaults, {'plugin.dashledge.unraid': 'u1'});
  assert.deepEqual(config.handoffs, {'plugin.dashledge.unraid': {from: 'unraid', title: 'Unraid'}});
  assert.equal(waitingHandoff(config, 'plugin.dashledge.unraid').from, 'unraid');
  assert.equal(handOff(config), false);
});

test('Weather placements keep their location, units, Show and colours on the plugin', () => {
  const config = {
    pages: [{id: 'p', name: 'Desk', preset: 'Two', slots: [
      {id: 'w1', kind: 'weather', source: '', volume: '', packageSettings: {location: 'Portland, OR', units: 'celsius', show: 'week'}, colors: {accent: '#4af'}},
      {id: 'w2', kind: 'weather', source: '', volume: '', packageSettings: {location: '41.88, -87.63', units: 'fahrenheit', show: 'auto'}}]}],
    sources: [], plugins: [], removedWidgets: ['parallels'],
  };
  assert.equal(handOff(config), true);
  assert.deepEqual(config.pages[0].slots, [
    {id: 'w1', kind: 'plugin.dashledge.weather', source: '', volume: '', packageSettings: {location: 'Portland, OR', units: 'celsius', show: 'week'}, colors: {accent: '#4af'}},
    {id: 'w2', kind: 'plugin.dashledge.weather', source: '', volume: '', packageSettings: {location: '41.88, -87.63', units: 'fahrenheit', show: 'auto'}}]);
  assert.deepEqual(config.handoffs, {'plugin.dashledge.weather': {from: 'weather', title: 'Weather'}});
  assert.deepEqual(config.removedWidgets, ['parallels']);
  assert.equal(handOff(config), false);
});

test('a hidden bundled Weather only loses its hidden flag', () => {
  const config = {pages: [], sources: [], plugins: [], removedWidgets: ['weather', 'parallels']};
  assert.equal(handOff(config), true);
  assert.deepEqual(config.removedWidgets, ['parallels']);
  assert.equal(config.handoffs, undefined);
});

test('Emby placements and connections move to its plugin, address and credential key unchanged', async () => {
  const config = {
    pages: [{id: 'p', name: 'Media', preset: 'One', slots: [{id: 's', kind: 'emby', source: 'e', volume: ''}]}],
    sources: [{id: 'e', kind: 'emby', name: 'Den', address: 'http://media.local:8096/emby/'}],
    widgetDefaults: {emby: 'e'},
    plugins: [],
  };
  assert.equal(handOff(config), true);
  assert.deepEqual(config.pages[0].slots, [{id: 's', kind: 'plugin.dashledge.emby', source: 'e', volume: ''}]);
  assert.deepEqual(config.sources, [{id: 'e', kind: 'plugin.dashledge.emby', name: 'Den', address: 'http://media.local:8096/emby/'}]);
  assert.deepEqual(config.widgetDefaults, {'plugin.dashledge.emby': 'e'});
  assert.deepEqual(config.handoffs, {'plugin.dashledge.emby': {from: 'emby', title: 'Emby'}});
  // The vault keys a credential by kind and the endpoint built from the address with the
  // manifest's address mode and auth. The bundled widget's sources and plugin.dashledge.emby
  // 1.0.0's (dashledge-official-plugins, tag emby-v1.0.0) agree, so the key carries over.
  const bundled = {auth: 'emby-token', address: 'path', test: ['Sessions']};
  const plugin = {auth: 'emby-token', address: 'path', test: ['Sessions']};
  assert.deepEqual(plugin, bundled);
  config.plugins.push({id: 'plugin.dashledge.emby', apiVersion: 2, title: 'Emby'});
  const calls = [];
  assert.deepEqual(await finishHandoffs(config, async (method, args) => { calls.push([method, args]); return true; }),
    {finished: ['plugin.dashledge.emby'], error: null});
  assert.deepEqual(calls, [['handoff_credential', {from: 'emby', to: 'plugin.dashledge.emby', address: 'http://media.local:8096/emby/'}]]);
  assert.equal(handOff(config), false);
});

test('oMLX placements, servers and default wait for plugin.dashledge.omlx, as they were', () => {
  const config = {
    pages: [{id: 'p', name: 'Studio', preset: 'Two', slots: [
      {id: 's1', kind: 'omlx', source: 'o2', volume: '', colors: {accent: '#a0efcb'}},
      {id: 's2', kind: 'reminders', source: '', volume: ''}]}],
    sources: [
      {id: 'o1', kind: 'omlx', name: 'Studio Mac', address: 'http://localhost:8000'},
      {id: 'o2', kind: 'omlx', name: '', address: 'https://proxy.local/omlx'},
    ],
    widgetDefaults: {omlx: 'o1'},
    plugins: [],
  };
  assert.equal(handOff(config), true);
  assert.deepEqual(config.pages[0].slots[0], {id: 's1', kind: 'plugin.dashledge.omlx', source: 'o2', volume: '', colors: {accent: '#a0efcb'}});
  assert.equal(config.pages[0].slots[1].kind, 'reminders');
  // Addresses stay as typed, so each credential's key, kind|endpoint(address), moves as is.
  // No `type`: a connection without one is the plugin's first type, an oMLX server.
  assert.deepEqual(config.sources, [
    {id: 'o1', kind: 'plugin.dashledge.omlx', name: 'Studio Mac', address: 'http://localhost:8000'},
    {id: 'o2', kind: 'plugin.dashledge.omlx', name: '', address: 'https://proxy.local/omlx'},
  ]);
  assert.deepEqual(config.widgetDefaults, {'plugin.dashledge.omlx': 'o1'});
  assert.equal(config.handoffs['plugin.dashledge.omlx'].from, 'omlx');
  assert.equal(waitingHandoff(config, 'plugin.dashledge.omlx').title, 'oMLX');
  assert.equal(handOff(config), false);
});
