import test from 'node:test';
import assert from 'node:assert/strict';

// What each system's webview says. This file's own process plays Linux, before any module
// reads the user agent; the other test files run as the Mac.
const agents = {
  macos: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)',
  windows: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0',
  linux: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15',
};
Object.defineProperty(globalThis, 'navigator', {value: {userAgent: agents.linux}, configurable: true});
const {systemOf, system, onMac, thisComputer, thisComputerLower} = await import('../ui/platform.js');
const {installed, macOnly, catalogGroups} = await import('../ui/widget-catalog.js');
const {initial, titles} = await import('../ui/model.js');

test('each webview names its system', () => {
  for (const [os, agent] of Object.entries(agents)) assert.equal(systemOf(agent), os, os);
  assert.equal(systemOf('Node.js/24'), 'macos', 'tests and anything unknown read as the Mac');
  assert.equal(system, 'linux');
  assert.equal(onMac, false);
  assert.equal(thisComputer, 'This computer', 'Settings names the computer, not a Mac');
  assert.equal(thisComputerLower, 'this computer');
});

test('off the Mac, the built-in widgets that need it are left out', () => {
  const config = {pages: [], sources: [], plugins: []};
  for (const kind of macOnly) assert.equal(installed(config, kind), false, kind);
  for (const kind of ['cpu', 'memory', 'disk', 'network', 'machine', 'clock', 'world', 'notes']) assert.ok(installed(config, kind), kind);
  const listed = catalogGroups(config).flatMap(([, kinds]) => kinds);
  assert.ok(![...macOnly].some(kind => listed.includes(kind)));
  assert.ok(catalogGroups(config).some(([name]) => name === 'System'));
  assert.ok(!catalogGroups(config).some(([name]) => name === 'Mac system'));
  assert.equal(titles.machine, 'This computer');
});

test('a fresh layout off the Mac holds only widgets that work there', () => {
  const kinds = initial().pages.flatMap(page => page.slots.map(slot => slot.kind));
  assert.ok(!kinds.some(kind => macOnly.has(kind)), kinds.join());
  assert.ok(kinds.includes('volumes') && kinds.includes('world'));
});

test('Settings asks macOS for its permissions only on the Mac', async () => {
  const {readFile} = await import('node:fs/promises');
  const editor = await readFile(new URL('../ui/editor.js', import.meta.url), 'utf8');
  // Each read of Privacy & Security is behind onMac: the Connections column's load(), and
  // the Overview and Display refreshes.
  const reads = editor.split("invoke('mac_access')").length - 1;
  const guarded = editor.split("onMac?invoke('mac_access')").length - 1;
  assert.equal(reads - guarded, 1, 'only load() reads it unguarded');
  assert.match(editor, /if\(onMac\)grid\.append\(access\);main\.append\(grid\);\n\s*if\(onMac\)load\(\);/);
  assert.match(editor, /const refocus=\(\)=>\{if\(onMac\)load\(\)/);
});
