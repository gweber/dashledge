import test from 'node:test';
import assert from 'node:assert/strict';
import {permissionSummary, grantSummary} from '../ui/package-manifest.js';

const sonos = {apiVersion: 2, discover: {bonjour: '_sonos._tcp', port: 1400, schemes: ['http', 'ws'], household: 'hhid'},
  connector: {entry: 'connector.js', hosts: []}};
const line = 'Finds Sonos devices on your network by itself and reaches them on port 1400, with no connection to add. It can’t reach any other device, and Campo-Deck never sends it a credential.';

test('the install sheet says which devices a widget finds, and on which port', () => {
  const lines = permissionSummary(sonos);
  assert.ok(lines.includes(line), lines.join('\n'));
  assert.ok(!lines.some(l => l.startsWith('Uses one connection')), 'a discovering widget asks for no connection');
});

test('an update that starts discovering, or moves port, says so as new', () => {
  assert.ok(permissionSummary({...sonos, added: [{kind: 'discover', value: '_sonos._tcp:1400 (http, ws)'}]}).includes('New: ' + line));
  assert.ok(permissionSummary({...sonos, added: []}).includes(line), 'unchanged is not new');
});

test('the Plugin Directory says the same from the grants alone', () => {
  const lines = grantSummary([{kind: 'connector', value: ''}, {kind: 'discover', value: '_sonos._tcp:1400 (http, ws)'}]);
  assert.ok(lines.includes(line), lines.join('\n'));
});
