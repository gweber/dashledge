import test from 'node:test';
import assert from 'node:assert/strict';
import {deviceAddress, deviceShown, devicePairing} from '../ui/device-pairing.js';
import {leapPairing} from '../ui/leap-pairing.js';
import {permissionSummary} from '../ui/package-manifest.js';

test('a device address is saved as https://host/ and shown without the scheme', () => {
  assert.equal(deviceAddress(' 192.168.1.20 '), 'https://192.168.1.20/');
  assert.equal(deviceAddress('001788FFFE123456.local'), 'https://001788fffe123456.local/');
  assert.equal(deviceShown('https://bridge.local:8443/'), 'bridge.local:8443');
  for (const bad of ['', 'http://192.168.1.20', 'a@b.local', 'b.local/clip', 'b.local?x=1', 'b.local#a']) assert.throws(() => deviceAddress(bad), /device’s address/, bad);
});

test('both kinds of pairing give the form the same parts', () => {
  assert.deepEqual(Object.keys(devicePairing).sort(), Object.keys(leapPairing).sort());
  assert.deepEqual(Object.keys(devicePairing.text).sort(), Object.keys(leapPairing.text).sort());
  assert.equal(devicePairing.text.waiting('Press the round button.'), 'Press the round button. Campo-Deck waits for a minute.');
  assert.equal(leapPairing.text.paired({leapVersion: 1.1}), 'Paired · LEAP 1.1.');
});

test('the install sheet says a widget pairs with a device', () => {
  const lines = permissionSummary({apiVersion: 2, id: 'plugin.x.hue', sources: {min: 1, max: 1, auth: {pair: {}}}, connector: {hosts: []}});
  assert.ok(lines.some(line => line.startsWith('Pairs with a device on your network')), lines.join('\n'));
});
