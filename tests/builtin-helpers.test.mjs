import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {helperFor} from '../ui/builtin-helpers.js';
import {permissionSummary, grantSummary} from '../ui/package-manifest.js';
import {recordPackage, syncInstalled} from '../ui/widget-catalog.js';

const keys = 'plugin.local.tasten';
const info = {apiVersion: 2, id: keys, title: 'Tasten', version: '1', origin: 'installed', sources: {min: 1, max: 1}};
const layout = () => ({pages: [{slots: [{id: 'a', kind: keys, source: ''}, {id: 'b', kind: 'clock', source: ''}]}], sources: [], plugins: []});

test('a widget with a helper in Campo-Deck is connected without the user', () => {
  const config = layout();
  assert.equal(syncInstalled(config, [info]), 1);
  assert.deepEqual(config.sources, [{id: 'helper-tasten', name: '', kind: keys, address: 'http://127.0.0.1:4721/'}]);
  assert.deepEqual(config.pages[0].slots.map(s => s.source), ['helper-tasten', '']);
  assert.equal(syncInstalled(config, [info]), 0, 'once');
});

test('a widget recorded by an earlier version is connected too', () => {
  const config = layout();
  recordPackage(config, info);
  config.sources = [];
  assert.equal(syncInstalled(config, [info]), 1);
  assert.equal(config.sources.length, 1);
});

test('a connection the user made stays the only one', () => {
  const config = layout();
  config.sources.push({id: 'mine', kind: keys, address: 'http://10.0.0.2:4721/'});
  config.pages[0].slots[0].source = 'mine';
  recordPackage(config, info);
  assert.deepEqual([config.sources.length, config.pages[0].slots[0].source], [1, 'mine']);
});

test('a widget that names a part gets it, whoever made it', () => {
  const pad = {...info, id: 'plugin.other.pad', sources: {min: 1, max: 1, auth: {mac: 'keys'}}};
  const config = layout();
  recordPackage(config, pad);
  assert.deepEqual(config.sources, [{id: 'mac-keys-plugin.other.pad', name: '', kind: pad.id, address: 'http://keys.mac.internal/'}]);
  assert.match(permissionSummary({...pad, view: {}}).join(' '), /Opens the apps.*Campo-Deck does this/);
  const updated = permissionSummary({...pad, view: {}, added: [{kind: 'auth', value: '{"mac":"keys"}'}]});
  assert.ok(updated[0].startsWith('New: Opens the apps'), updated.join('\n'));
  assert.ok(!updated.some(line => line.includes('Changes how it sends')), 'one line for the auth');
  assert.match(grantSummary([{kind: 'connections', value: '1'}, {kind: 'auth', value: '{"mac":"mixer"}'}]).join(' '), /each app’s volume/);
  assert.equal(helperFor({...pad, sources: {max: 1, auth: {mac: 'constructor'}}}), null);
});

test('only our own older widgets have one without naming it, and only on the Mac', () => {
  assert.equal(helperFor(info, false), null);
  assert.equal(helperFor({...info, id: 'plugin.other.tasten'}, true), null);
  assert.equal(helperFor({...info, id: 'plugin.local.constructor'}, true), null);
  assert.equal(helperFor({id: 'cpu'}, true), null);
});

test('Rust answers at the same ports', () => {
  const rust = readFileSync(new URL('../src-tauri/src/helpers/mod.rs', import.meta.url), 'utf8');
  const listed = [...rust.matchAll(/Helper \{ part: MacPart::(\w+), widget: "([\w-]+)", port: (\d+)/g)];
  assert.equal(listed.length, 4);
  for (const [, part, widget, port] of listed) {
    const old = helperFor({...info, id: 'plugin.local.' + widget}, true);
    assert.equal(old?.address, `http://127.0.0.1:${port}/`, widget);
    assert.equal(old.does, helperFor({...info, sources: {max: 1, auth: {mac: part.toLowerCase()}}}, true)?.does, part);
  }
});
