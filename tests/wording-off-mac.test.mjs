import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

// What Dashledge says on Windows, where WebView2 names the system in its user agent. This
// file's own process plays Windows before any module reads it; the Mac's wording is checked
// in wording-on-mac.test.mjs, which runs as the Mac.
Object.defineProperty(globalThis, 'navigator', {configurable: true, value: {
  userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0'}});
const {onMac} = await import('../ui/platform.js');
const {findText} = await import('../ui/leap-pairing.js');
const {permissionSummary} = await import('../ui/package-manifest.js');
const {missingText, copyFailedText, NO_ADDRESS} = await import('../ui/setup-commands.js');
const {appMemory} = await import('../ui/system-data.js');
const {catalogGroups} = await import('../ui/widget-catalog.js');
const source = async path => readFile(new URL('../' + path, import.meta.url), 'utf8');

const sayMac = /\bMac\b|⌘/;
const base = {apiVersion: 2, id: 'plugin.alice.thing', title: 'Thing', view: {entry: 'view/index.html'}};

test('the test runs as Windows', () => assert.equal(onMac, false));

test('Find bridge names this computer', () => {
  assert.equal(findText([]), 'No bridge answered. Check that this computer and the bridge are on the same network, or type its address.');
});

test('the install sheet names this computer', () => {
  const lines = permissionSummary({...base, permissions: ['mac.metrics', 'media', 'audio', 'speech']}).join(' ');
  assert.match(lines, /Reads this computer’s CPU, GPU, memory and network activity\./);
  assert.match(lines, /keeps them on this computer for a while\./);
  assert.match(lines, /through this computer, streaming as it goes/);
  assert.match(lines, /Speak aloud: can say things in your Campo-Deck voice while it’s on screen\./, 'speech is the same everywhere');
  assert.doesNotMatch(lines, /isn’t available on this system/);
  assert.doesNotMatch(lines, sayMac);
  const collector = permissionSummary({...base, collector: {entry: 'collector/index.mjs'}}).join(' ');
  assert.match(collector, /Runs a collector with full access to this computer\./);
});

test('setup commands use Ctrl+C and name this computer', () => {
  assert.equal(copyFailedText(), 'Couldn’t copy. Select the text and press Ctrl+C.');
  assert.equal(missingText(), 'This computer’s address couldn’t be found. Replace ' + NO_ADDRESS + ' with it.');
});

test('the memory tiles call the rest of what’s used Used, since only macOS splits it', async () => {
  assert.deepEqual(appMemory(false), {word: 'Used', letter: 'U'});
  assert.deepEqual(appMemory(true), {word: 'App', letter: 'A'});
  const js = await source('ui/system-widgets.js');
  assert.match(js, /const app=D\.appMemory\(onMac\);/);
  assert.equal(js.split("['app',app.word]").length - 1, 2, 'Family and Orbit');
  assert.match(js, /\['app',app\.letter\+' '\+app\.word\.toLowerCase\(\)\]/, 'Console');
  assert.match(js, /\['app',app\.letter\]/, 'Console’s memory map');
  assert.doesNotMatch(js, /\['app','A?\s?[Aa]pp'\]/);
});

test('a package filed under Mac system joins the built-in System group', () => {
  const config = {pages: [], sources: [], plugins: [{id: 'plugin.alice.fans', title: 'Fans', category: 'Mac system'}]};
  const groups = new Map(catalogGroups(config));
  assert.ok(groups.get('System').includes('plugin.alice.fans'));
  assert.ok(!groups.has('Mac system'));
});

// These read the system when Settings, the Edge or the player loads, so the source is checked.
test('Settings, the Edge, Run-DMD and the player name the computer by system', async () => {
  const editor = await source('ui/editor.js');
  assert.match(editor, /'Reads '\+info\.field\+' from '\+thisComputerLower\+'\.'/);
  assert.match(editor, /pkg\.feed==='mac'\?\(onMac\?'Reads local Mac metrics\.':'Reads this computer’s metrics\.'\)/);
  assert.match(editor, /if\(!onMac\)about\.querySelector\('\[data-about-system\]'\)\.textContent=system==='windows'\?'Windows':system==='linux'\?'Linux':'your computer';/);
  assert.match(await source('ui/settings.html'), /a touch dashboard for <span data-about-system>Mac<\/span>\./);
  const dashboard = await source('ui/dashboard.js');
  assert.match(dashboard, /const editWhere=onMac\?'Mac':'this computer';/);
  assert.match(dashboard, /\$\('#picker-settings'\)\.textContent='Edit on '\+editWhere;/);
  assert.match(dashboard, /setAttribute\('aria-label','Edit '\+page\.name\+' on '\+editWhere\)/);
  assert.match(dashboard, /customView\(t,custom,metrics,thisComputer\)/);
  assert.match(await source('ui/rundmd/menu.js'), /button\(onMac\?'Use Mac time':'Use this computer’s time',/);
  assert.match(await source('ui/audio-player.js'), /'This file’s format didn’t play on ' \+ thisComputerLower \+ '\.'/);
});

