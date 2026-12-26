import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

test('SNMP addresses save as snmp://host:port, the same as Rust reads them', async () => {
  const {snmpAddress, typedSnmpAddress, snmpFields} = await import('../ui/snmp-address.js');
  for (const [typed, saved] of [
    ['switch.local', 'snmp://switch.local:161'],
    ['switch.local:1161', 'snmp://switch.local:1161'],
    [' 192.168.1.2:161 ', 'snmp://192.168.1.2:161'],
    ['snmp://pve.lan', 'snmp://pve.lan:161'],
    ['snmp://pve.lan:161/', 'snmp://pve.lan:161'],
    ['[fd00::2]:161', 'snmp://[fd00::2]:161'],
    ['SWITCH.Local', 'snmp://switch.local:161'],
  ]) assert.equal(snmpAddress(typed), saved, typed);
  for (const bad of ['', 'snmp://', 'user@switch', 'switch/path', 'switch?x=1', 'switch#f', 'switch:0', 'switch:65536', 'http://switch', 'a b', 'switch:', 'a:b:c', '-switch'])
    assert.throws(() => snmpAddress(bad), /device’s address/, bad);
  assert.equal(typedSnmpAddress('snmp://sw.local:161'), 'sw.local:161');
  assert.deepEqual(snmpFields('authNoPriv'), {auth: true, privacy: false});
  assert.deepEqual(snmpFields('noAuthNoPriv'), {auth: false, privacy: false});
  // The Rust side of these cases is `connections::address::tests::snmp_addresses_take_one_canonical_form`.
  const rust = await readFile(new URL('../src-tauri/src/connections/address.rs', import.meta.url), 'utf8');
  for (const saved of ['snmp://switch.local:1161', 'snmp://[fd00::2]:161']) assert.ok(rust.includes(saved), saved);
});
