import test from 'node:test';
import assert from 'node:assert/strict';

// On the Mac, Dashledge keeps saying Mac (wording-off-mac.test.mjs plays Windows). Node has
// no webview, so this process reads as the Mac.
const {onMac} = await import('../ui/platform.js');
const {findText} = await import('../ui/leap-pairing.js');
const {permissionSummary} = await import('../ui/package-manifest.js');
const {missingText, copyFailedText, NO_ADDRESS} = await import('../ui/setup-commands.js');
const {catalogGroups} = await import('../ui/widget-catalog.js');

const base = {apiVersion: 2, id: 'plugin.alice.thing', title: 'Thing', view: {entry: 'view/index.html'}};

test('the test runs as the Mac', () => assert.equal(onMac, true));

test('on the Mac, the wording names the Mac', () => {
  assert.match(findText([]), /Check that this Mac and the bridge/);
  const lines = permissionSummary({...base, permissions: ['mac.metrics', 'media', 'audio', 'speech']}).join(' ');
  assert.match(lines, /Reads this Mac’s CPU, GPU, memory and network activity\./);
  assert.match(lines, /keeps them on this Mac for a while\./);
  assert.match(lines, /through this Mac, streaming as it goes/);
  assert.match(lines, /Speak aloud: can say things in your Campo-Deck voice while it’s on screen\.$/m);
  assert.doesNotMatch(lines, /isn’t available/);
  assert.match(permissionSummary({...base, collector: {entry: 'collector/index.mjs'}}).join(' '), /full access to this Mac\./);
  assert.equal(copyFailedText(), 'Couldn’t copy. Select the text and press ⌘C.');
  assert.equal(missingText(), 'This Mac’s address couldn’t be found. Replace ' + NO_ADDRESS + ' with it.');
});

test('on the Mac, a package filed under Mac system keeps that group', () => {
  const config = {pages: [], sources: [], plugins: [{id: 'plugin.alice.fans', title: 'Fans', category: 'Mac system'}]};
  const groups = new Map(catalogGroups(config));
  assert.ok(groups.get('Mac system').includes('plugin.alice.fans'));
  assert.ok(!groups.has('System'));
});
