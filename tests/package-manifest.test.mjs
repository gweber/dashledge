import test from 'node:test';
import assert from 'node:assert/strict';
import {isV2, packageFacts, packageTier, permissionSummary, grantSummary} from '../ui/package-manifest.js';

const base = {apiVersion: 2, id: 'plugin.home', title: 'Home', icon: 'icon.png', view: {entry: 'index.html'}};

test('tiers follow the most powerful declaration', () => {
  assert.equal(packageTier(base), 'view');
  assert.equal(packageTier({...base, data: [{id: 's', path: 'x', every: 5}]}), 'declarative');
  assert.equal(packageTier({...base, data: [{}], connector: {entry: 'c.js'}}), 'connector');
  assert.equal(packageTier({...base, collector: {entry: 'c.mjs', outputs: ['snapshot.js']}}), 'collector');
  assert.ok(isV2(base) && !isV2({apiVersion: 1}));
});

test('permission summary names every declared host and tier', () => {
  const lines = permissionSummary({...base, sources: {min: 1, max: 1}, actions: [{}],
    connector: {entry: 'c.js', hosts: ['https://api.example.com']}});
  assert.match(lines.join(' '), /one connection/);
  assert.match(lines.join(' '), /1 action/);
  assert.match(lines.join(' '), /sandbox/);
  assert.match(lines.join(' '), /https:\/\/api\.example\.com/);
  assert.deepEqual(permissionSummary(base), ['Shows its own view only. It can’t reach the network.']);
});

test('the install sheet lists the servers a typed widget connects to', () => {
  const lines = permissionSummary({...base, sources: {min: 1, max: 1, types: [{id: 'sabnzbd', label: 'SABnzbd'}, {id: 'nzbget', label: 'NZBGet'}, {id: 'qbittorrent', label: 'qBittorrent'}]}});
  assert.ok(lines.includes('Connects to SABnzbd, NZBGet or qBittorrent.'), lines.join(' | '));
});

test('the install sheet names the SNMP data a widget reads and what an update adds', () => {
  const manifest = {...base, sources: {min: 1, max: 2, protocol: 'snmp'}, connector: {entry: 'c.js'}, permissions: ['snmp'],
    snmp: {oids: ['1.3.6.1.2.1.1', '1.3.6.1.2.1.31.1.1', '1.3.6.1.4.1.9.9.13']}};
  const lines = permissionSummary(manifest);
  assert.ok(lines.includes('Reads SNMP data from those devices, never changing them: system details (1.3.6.1.2.1.1), interface traffic (ifXTable) (1.3.6.1.2.1.31.1.1), 1.3.6.1.4.1.9.9.13.'), lines.join(' | '));
  const update = permissionSummary({...manifest, added: [{kind: 'snmp', value: '1.3.6.1.4.1.9.9.13'}]});
  assert.ok(update.includes('New: Reads more SNMP data: 1.3.6.1.4.1.9.9.13.'), update.join(' | '));
  assert.ok(grantSummary([{kind: 'permission', value: '"snmp"'}, {kind: 'snmp', value: '1.3.6.1.2.1.1'}]).some(l => l.includes('system details')));
});

test('the install sheet names the music services a widget searches', () => {
  const manifest = {...base, connector: {entry: 'c.js'}, permissions: ['music.services'],
    musicServices: [{id: 12, name: 'Spotify', endpoint: 'https://spotify-v5.ws.sonos.com/smapi', link: 'appLink'}, {id: 2, name: 'Deezer', endpoint: 'https://api.deezer.com/sonos', link: 'deviceLink'}]};
  const line = 'Searches Spotify and Deezer once you sign in there. Campo-Deck keeps the sign-in; the widget can only search and read, never change your library.';
  assert.ok(permissionSummary(manifest).includes(line), permissionSummary(manifest).join(' | '));
  const update = permissionSummary({...manifest, added: [{kind: 'musicService', value: '2 Deezer https://api.deezer.com/sonos'}]});
  assert.ok(update.includes('New: ' + line), update.join(' | '));
  assert.ok(grantSummary([{kind: 'permission', value: '"music.services"'}, {kind: 'musicService', value: '12 Spotify https://spotify-v5.ws.sonos.com/smapi'}])
    .includes('Searches Spotify once you sign in there. Campo-Deck keeps the sign-in; the widget can only search and read, never change your library.'));
});

test('the install sheet states version, license, home page and the app it needs', () => {
  assert.equal(packageFacts({version: '1.2.0', license: 'MIT', homepage: 'https://example.com/widget', minAppVersion: '0.9.0'}),
    'Version 1.2.0 · MIT license · example.com · Needs Campo-Deck 0.9.0 or later');
  assert.equal(packageFacts({}), '');
  assert.equal(packageFacts({version: '1.0.0', platforms: ['macos']}), 'Version 1.0.0 · macOS only');
  assert.equal(packageFacts({platforms: ['macos', 'linux'], minAppVersion: '0.39.0'}), 'macOS and Linux only · Needs Campo-Deck 0.39.0 or later');
  assert.equal(packageFacts({platforms: ['linux', 'windows']}), 'Linux and Windows only');
  assert.equal(packageFacts({platforms: ['macos', 'windows', 'linux']}), '', 'every system is no limit');
  assert.equal(packageFacts({platforms: []}), '');
});

test('a catalog version’s grants read like the install sheet', async () => {
  const {grantSummary} = await import('../ui/package-manifest.js');
  const lines = grantSummary([{kind: 'connections', value: '2'}, {kind: 'connectionType', value: 'nzbget'}, {kind: 'data', value: 'api/q'},
    {kind: 'data', value: 'api/h'}, {kind: 'action', value: '"POST" api/pause'}, {kind: 'permission', value: '"images"'}, {kind: 'connector', value: ''}, {kind: 'host', value: 'api.example.com'}]);
  assert.ok(lines.includes('Uses up to 2 connections you choose.'));
  assert.ok(lines.includes('Reads 2 routes from that connection.'));
  assert.ok(lines.some(line => line.startsWith('Can send 1 action')));
  assert.ok(lines.some(line => line.includes('api.example.com')));
  assert.ok(lines.some(line => /images/i.test(line)), 'quoted permission names are read');
  assert.deepEqual(grantSummary([]), ['Shows its own view only. It can’t reach the network.']);
  assert.deepEqual(grantSummary(), ['Shows its own view only. It can’t reach the network.']);
});

test('the install sheet names the sites a view may open, and marks new ones', () => {
  const manifest = {...base, sources: {min: 1, max: 1}, permissions: ['links'], links: ['https://github.com', 'https://*.atlassian.net', 'connection']};
  assert.ok(permissionSummary(manifest).includes('Opens pages in your browser when you tap: github.com, any atlassian.net site and its server.'));
  const update = {...manifest, added: [{kind: 'link', value: 'https://*.atlassian.net'}]};
  assert.ok(permissionSummary(update).some(line => line.startsWith('New: Opens pages in your browser')));
  const unchanged = {...manifest, added: []};
  assert.ok(permissionSummary(unchanged).some(line => line.startsWith('Opens pages in your browser')));
});
