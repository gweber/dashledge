import test from 'node:test';
import assert from 'node:assert/strict';
import {leapAddress, leapShown, pairingText, bridgeLabel, findText} from '../ui/leap-pairing.js';
import {permissionSummary} from '../ui/package-manifest.js';

test('a bridge address is saved as leap://host and shown without the scheme', () => {
  assert.equal(leapAddress(' 192.168.1.170 '), 'leap://192.168.1.170');
  assert.equal(leapAddress('Lutron-01f32a29.local'), 'leap://lutron-01f32a29.local');
  assert.equal(leapAddress('leap://bridge.local:8081'), 'leap://bridge.local:8081');
  assert.equal(leapShown('leap://192.168.1.170'), '192.168.1.170');
  for (const bad of ['', 'user@bridge.local', 'bridge.local/zone', 'bridge.local?x=1', 'bridge.local#a']) {
    assert.throws(() => leapAddress(bad), /bridge’s address/, bad);
  }
});

test('pairing says where it is at each step', () => {
  assert.match(pairingText.waiting, /small black button on the back of the bridge/);
  assert.equal(pairingText.paired(1.115), 'Paired · LEAP 1.115.');
  assert.equal(pairingText.paired(undefined), 'Paired.');
});

test('the install sheet says a widget pairs with a Lutron bridge', () => {
  const manifest = {apiVersion: 2, sources: {min: 1, max: 1, auth: 'lutron-leap'}, connector: {entry: 'connector.js', hosts: []}};
  const lines = permissionSummary(manifest);
  assert.ok(lines.includes('Pairs with a Lutron bridge on your network. Campo-Deck keeps the certificate the bridge signs; the widget never sees it.'), lines.join('\n'));
  const updated = permissionSummary({...manifest, added: [{kind: 'auth', value: 'lutron-leap'}]});
  assert.ok(updated.some(line => line.startsWith('New: Pairs with a Lutron bridge')), updated.join('\n'));
  assert.ok(!updated.some(line => line.includes('Changes how it sends')), 'one line for the auth');
});

test('Find bridge names what it found', () => {
  assert.equal(bridgeLabel({host: 'lutron-01f32a29.local', label: 'Caseta Smart Bridge'}), 'Caseta Smart Bridge · lutron-01f32a29.local');
  assert.match(findText([]), /No bridge answered/);
  assert.match(findText([{}]), /Found your bridge/);
  assert.equal(findText([{}, {}]), 'Found 2 bridges. Choose yours.');
  // A found host saves as the bridge's .local name.
  assert.equal(leapAddress('lutron-01f32a29.local'), 'leap://lutron-01f32a29.local');
});
