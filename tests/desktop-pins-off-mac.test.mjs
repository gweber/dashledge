import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {whereText, subtitle, columns, badgeText, pagePinned} from '../ui/desktop-pins-view.js';

// Off the Mac there are no Spaces: every pin is on the desktop (desktop_layer.rs), so
// Settings › Desktop says less there. The view functions take `mac`; Settings and the
// pinned page read the system from the webview, so their source is checked for both branches.
const config = {pages: [
  {id: 'sys', name: 'System', preset: 'One', slots: [{id: 'cpu1', kind: 'cpu'}]},
  {id: 'day', name: 'Everyday', preset: 'One', slots: [{id: 'c', kind: 'clock'}]}]};
const cpu = {id: 'a1', page: 'sys', slot: 'cpu1', spaces: 'every', layer: 'behind', size: [320, 360], frames: {}};
const day = {id: 'a2', page: 'day', slot: null, spaces: 'every', layer: 'above', size: [960, 270], frames: {}};

test('off the Mac, pins are on the desktop, with no Spaces to name', () => {
  assert.equal(whereText(day, [], false), '');
  assert.equal(subtitle(cpu, config, k => k.toUpperCase(), [], false), 'System page');
  assert.equal(subtitle(day, config, k => k, [], false), 'Whole page');
  assert.equal(badgeText([cpu, day], [], false), '2 pinned');
  assert.equal(pagePinned(config.pages[1], [day], [], false), 'On the desktop');
  const cols = columns([cpu, day], [], false);
  assert.deepEqual(cols.map(c => [c.key, c.label, c.sub, c.pins.length]), [['every', 'Your desktop', '', 2]]);
});

test('on the Mac, the same pins still name Every Space', () => {
  assert.equal(whereText(day, [], true), 'Every Space');
  assert.equal(badgeText([cpu, day], [], true), '2 pinned · Every Space');
  assert.equal(columns([day], [], true)[0].label, 'Every Space');
});

const editor = await readFile(new URL('../ui/editor.js', import.meta.url), 'utf8');
const desktopTab = editor.slice(editor.indexOf('function openPinSheet('), editor.indexOf('function desktopTab('));

test('Settings › Desktop shows the ⌥ Option gesture and Spaces only on the Mac', () => {
  assert.ok(desktopTab.length > 1000, 'found the Desktop tab');
  assert.match(desktopTab, /if\(onMac\)fields\.push\(spacesField\);/);
  assert.match(desktopTab, /if\(onMac\)\{\s*const keys=el\('div','pins-keys'\);keys\.setAttribute\('aria-label','Hold Option and drag to move'\);/);
  assert.match(desktopTab, /\.\.\.\(onMac\?\[button\('Choose Desktops…'/);
  // Every line naming the Mac, its Spaces or ⌥ Option chooses by system.
  const unguarded = desktopTab.split('\n').filter(line => /Mac’s|This Mac|⌥|Every Space|every Space|Each Desktop/.test(line)
    && !/onMac/.test(line) && !/^\s*(\/\/|spaces\.append|const note=|:'This Mac|if\(!every\.checked|keys\.append\(el\('kbd')/.test(line));
  assert.deepEqual(unguarded, []);
});

test('Settings leaves out what the system can’t do with a pin', () => {
  assert.match(desktopTab, /if\(pinAbilities\(\)\.layers\)fields\.push\(group\('Layer',layer\)\);/);
  assert.match(desktopTab, /if\(!monitor\|\|column\.key===''\|\|!pinAbilities\(\)\.position\)return wrap;/);
  assert.match(desktopTab, /Wayland, which places every window itself/);
  assert.match(desktopTab, /install gtk-layer-shell and reopen Campo-Deck/);
});

test('the pinned page has a move grip off the Mac, above its dashboard', async () => {
  const page = await readFile(new URL('../ui/desktop.js', import.meta.url), 'utf8');
  const css = await readFile(new URL('../ui/preview.css', import.meta.url), 'utf8');
  assert.match(page, /if\(!onMac\)\{\s*const grip=document\.createElement\('div'\);/);
  assert.match(page, /invoke\('desktop_window_drag'\)/);
  assert.match(css, /\.desktop-output \.pin-grip\{position:fixed;[^}]*z-index:2/);
  assert.match(css, /prefers-reduced-motion/);
});

test('on a Wayland layer surface the page moves and resizes its own window', async () => {
  const page = await readFile(new URL('../ui/desktop.js', import.meta.url), 'utf8');
  const css = await readFile(new URL('../ui/preview.css', import.meta.url), 'utf8');
  assert.match(page, /invoke\('desktop_window_abilities'\)\.then\(a=>\{own=!!a\?\.ownMoves;if\(own\)document\.body\.append\(corner\)\}\)/);
  // Without a layer surface the grip still hands off to the system's move loop.
  assert.match(page, /if\(!own\)\{if\(el===grip\)invoke\('desktop_window_drag'\)/);
  assert.match(page, /stale\?\{dx:0,dy:0,done\}:\{dx:e\.clientX-from\.x,dy:e\.clientY-from\.y,done\}/);
  // One move at a time, two frames apart, so each distance is measured after the last landed.
  assert.match(page, /\.then\(frames\)\.finally\(\(\)=>\{busy=false;pump\(\)\}\)/);
  // A release at the last move's position only saves: KDE sends no new position when the
  // window moves under a still pointer, so it would count that move twice.
  assert.match(page, /const repeat=sent&&ev\.clientX===sent\.clientX&&ev\.clientY===sent\.clientY;\s*invoke\(\.\.\.step\(from,ev,true,busy\|\|repeat\)\)/);
  assert.match(page, /'desktop_window_resize',/);
  assert.match(css, /\.desktop-output \.pin-corner\{position:fixed;right:0;bottom:0;width:28px;height:28px;z-index:2/);
});

// On Windows a pin stays out of the taskbar and Alt+Tab through an owner window. A style
// set on the window itself doesn't last: tao rebuilds the extended style from its flags
// whenever one changes, and gives an unowned window WS_EX_APPWINDOW back.
test('pins on Windows are owned by one hidden window, not restyled', async () => {
  const pins = await readFile(new URL('../src-tauri/src/desktop_pins.rs', import.meta.url), 'utf8');
  const layer = await readFile(new URL('../src-tauri/src/desktop_layer.rs', import.meta.url), 'utf8');
  assert.match(pins, /#\[cfg\(windows\)\]\s*let builder = match crate::desktop_layer::owner\(\) \{\s*Some\(owner\) => builder\.owner_raw\(owner\),/);
  assert.match(layer, /static OWNER: OnceLock<isize>/);
  assert.doesNotMatch(layer + pins, /SetWindowLongPtrW\([^)]*GWL_EXSTYLE/);
});
