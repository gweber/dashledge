import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {helperFor} from '../ui/builtin-helpers.js';
import {permissionSummary} from '../ui/package-manifest.js';
import {recordPackage, syncInstalled} from '../ui/widget-catalog.js';

const hue = 'plugin.local.philips-hue';
const info = {apiVersion: 2, id: hue, title: 'Hue', version: '1', origin: 'installed', sources: {min: 1, max: 1}};
const layout = () => ({pages: [{slots: [{id: 'a', kind: hue, source: ''}, {id: 'b', kind: 'clock', source: ''}]}], sources: [], plugins: []});

test('a widget with a helper in Dashledge is connected without the user', () => {
  const config = layout();
  assert.equal(syncInstalled(config, [info]), 1);
  assert.deepEqual(config.sources, [{id: 'helper-philips-hue', name: '', kind: hue, address: 'http://127.0.0.1:4722/'}]);
  assert.deepEqual(config.pages[0].slots.map(s => s.source), ['helper-philips-hue', '']);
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
  config.sources.push({id: 'mine', kind: hue, address: 'http://10.0.0.2:4722/'});
  config.pages[0].slots[0].source = 'mine';
  recordPackage(config, info);
  assert.deepEqual([config.sources.length, config.pages[0].slots[0].source], [1, 'mine']);
});

test('only our widgets have one, and only on the Mac', () => {
  assert.equal(helperFor(hue, false), null);
  assert.equal(helperFor('plugin.other.philips-hue', true), null);
  assert.equal(helperFor('plugin.local.constructor', true), null);
  assert.equal(helperFor('cpu', true), null);
});

test('the install sheet says what the helper can do', () => {
  assert.match(permissionSummary({...info, view: {}}).join(' '), /Philips Hue bridge.*part of Dashledge/);
});

test('Rust answers at the same ports', () => {
  const rust = readFileSync(new URL('../src-tauri/src/helpers/mod.rs', import.meta.url), 'utf8');
  const listed = [...rust.matchAll(/Helper \{ widget: "([\w-]+)", port: (\d+)/g)];
  assert.equal(listed.length, 5);
  for (const [, widget, port] of listed) assert.equal(helperFor('plugin.local.' + widget, true)?.port, Number(port), widget);
});
