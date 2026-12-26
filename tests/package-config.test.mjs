import test from 'node:test';
import assert from 'node:assert/strict';
import {existsSync} from 'node:fs';
import {readFile} from 'node:fs/promises';
import {RELEASES, VERSION, layout} from '../scripts/prepare-widget-runtime.mjs';

const read = async name => JSON.parse(await readFile(new URL('../src-tauri/' + name, import.meta.url), 'utf8'));
const portable = 'node scripts/prepare-widget-runtime.mjs';

// Tauri merges tauri.<os>.conf.json over tauri.conf.json, replacing arrays whole.
test('the Mac keeps its own runtime script; Windows and Linux run the portable one', async () => {
  const main = await read('tauri.conf.json');
  assert.equal(main.build.beforeBuildCommand, './scripts/prepare-widget-runtime.sh');
  assert.equal(main.build.beforeDevCommand, './scripts/prepare-widget-runtime.sh');
  for (const name of ['tauri.windows.conf.json', 'tauri.linux.conf.json']) {
    const config = await read(name);
    assert.equal(config.build.beforeBuildCommand, portable, name);
    assert.equal(config.build.beforeDevCommand, portable, name);
  }
});

test('each system builds its own package, with icons that exist', async () => {
  const targets = {'tauri.conf.json': ['app'], 'tauri.windows.conf.json': ['nsis'], 'tauri.linux.conf.json': ['appimage', 'deb', 'rpm']};
  for (const [name, expected] of Object.entries(targets)) {
    const {bundle} = await read(name);
    assert.deepEqual(bundle.targets, expected, name);
    for (const icon of bundle.icon) assert.ok(existsSync(new URL('../src-tauri/' + icon, import.meta.url)), `${name}: ${icon}`);
  }
  assert.ok((await read('tauri.windows.conf.json')).bundle.icon.includes('icons/icon.ico'), 'the Windows installer needs an .ico');
  // Without it, Tauri names the identifier's second part (edgeworkbench) as the publisher in
  // Apps & features and in the winget listing.
  assert.equal((await read('tauri.windows.conf.json')).bundle.publisher, 'Dashledge');
  const linux = await read('tauri.linux.conf.json');
  assert.deepEqual(Object.keys(linux).sort(), ['$schema', 'build', 'bundle'], 'Linux shares the main CSP and everything else');
});

// self_update.rs starts the installer with /UPDATE and then quits, which takes a few seconds.
// Without the hook, the installer's own running-app check aborts on a copy that is quitting.
test('an update installer waits for Campo-Deck to quit before checking it is closed', async () => {
  const {bundle} = await read('tauri.windows.conf.json');
  assert.equal(bundle.windows.nsis.installerHooks, 'windows/installer-hooks.nsh');
  const hooks = await readFile(new URL('../src-tauri/windows/installer-hooks.nsh', import.meta.url), 'utf8');
  const body = hooks.slice(hooks.indexOf('!macro NSIS_HOOK_PREINSTALL'), hooks.indexOf('!macroend'));
  assert.match(body, /\$\{If\} \$UpdateMode = 1/, 'only an update waits');
  assert.match(body, /RmGetList/, 'it asks Restart Manager whether the app still runs');
  assert.match(body, /\$R9 < 120[\s\S]*Sleep 250/, 'for at most 30 seconds');
  assert.match(body, /RestartManager_EndSession/, 'and closes each Restart Manager session');
});

test('every pinned Node release is the same version with a full SHA-256', () => {
  assert.match(VERSION, /^v24\.\d+\.\d+$/);
  assert.deepEqual(Object.keys(RELEASES).sort(), ['linux-arm64', 'linux-x64', 'win32-arm64', 'win32-x64']);
  for (const [key, {file, sha256}] of Object.entries(RELEASES)) {
    assert.ok(file.startsWith(`node-${VERSION}-`), key);
    assert.match(sha256, /^[0-9a-f]{64}$/, key);
  }
});

test('the binary and its LICENSE are found where each archive keeps them', () => {
  assert.deepEqual(layout('win32', RELEASES['win32-x64'].file), {node: `node-${VERSION}-win-x64/node.exe`, license: `node-${VERSION}-win-x64/LICENSE`});
  assert.deepEqual(layout('linux', RELEASES['linux-x64'].file), {node: `node-${VERSION}-linux-x64/bin/node`, license: `node-${VERSION}-linux-x64/LICENSE`});
});
