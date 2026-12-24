import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

// Dock lock goes through macOS (dock_lock.rs answers `false` elsewhere). Direct touch runs on
// the Mac and Linux; on Windows touch.rs answers `unsupported`. Settings reads the system from the webview at load, so this checks the
// Display tab's source for both branches.
const editor = await readFile(new URL('../ui/editor.js', import.meta.url), 'utf8');
const displayTab = editor.slice(editor.indexOf('function displayTab('), editor.indexOf('function appearanceTab('));

test('off the Mac, the Display tab leaves out the Dock, and Windows the direct touch controls', () => {
  assert.ok(displayTab.length > 1000, 'found the Display tab');
  assert.match(displayTab, /cards\.append\(touch,\.\.\.\(onMac\?\[dock\]:\[\]\),pages,preview\)/);
  assert.match(displayTab, /if\(onMac\|\|system==='linux'\)touch\.append\(cardHead\('Touch',touchBadge\),\s*line\('Direct touch'/);
  assert.match(displayTab, /if\(onMac\)\{\s*drawDock\(d\);\s*permission\.replaceChildren\(permissionRow\('Input Monitoring'/);
  assert.match(displayTab, /\}else if\(system==='linux'\)drawLinuxAccess\(d,prefs\);/, 'Linux shows the udev rule instead');
  assert.match(displayTab, /else if\(system==='windows'\)drawWindowsMapping\(d\);/, 'Windows checks where its touchscreen goes');
  assert.match(displayTab, /else if\(system==='windows'\)touch\.append\(cardHead\('Touch',touchBadge\),[^;]*permission,touchPick,testRow,another\)/,
    'Windows has no Direct touch switch, but its own setup, the touchscreen and the test tap');
  assert.match(displayTab, /button\('Set up touch',async\(\)=>\{try\{await invoke\('open_touch_setup'\)/);
});

test('touch the system handles reads as such, not as a failure', () => {
  assert.match(editor, /if\(d\.touch\?\.state==='unsupported'\)return \['System touch','muted'\];/);
});

test('the Display tab names macOS only on the Mac', () => {
  const unguarded = displayTab.split('\n').filter(line => /'[^']*\bmacOS\b[^']*'/.test(line) && !/onMac/.test(line)
    && !/Input Monitoring|How macOS lets/.test(line));
  assert.deepEqual(unguarded, []);
});
