// Helpers for normalized API version 2 manifests. Rust validates every manifest
// (src-tauri/package-core/src/manifest.rs); the UI only reads the result.

import {helperFor} from './builtin-helpers.js';
import {onMac, system, thisComputerLower} from './platform.js';

export const isV2 = manifest => manifest?.apiVersion === 2;

const PLATFORM_NAMES = {macos: 'macOS', windows: 'Windows', linux: 'Linux'};

// "macOS only", "macOS and Linux only": the systems a manifest's `platforms` lists.
// Nothing when it lists none or every one.
export function platformsFact(platforms) {
  if (!Array.isArray(platforms) || !platforms.length) return '';
  if (Object.keys(PLATFORM_NAMES).every(p => platforms.includes(p))) return '';
  const names = platforms.map(p => PLATFORM_NAMES[p] || p);
  return (names.length > 1 ? names.slice(0, -1).join(', ') + ' and ' + names.at(-1) : names[0]) + ' only';
}

// One line of facts for the install sheet: version, license, home page host and the
// systems and app it needs.
export function packageFacts(manifest) {
  const facts = [];
  if (manifest.version) facts.push('Version ' + manifest.version);
  if (manifest.license) facts.push(manifest.license + ' license');
  if (manifest.homepage) {
    try { facts.push(new URL(manifest.homepage).host); } catch {}
  }
  const platforms = platformsFact(manifest.platforms);
  if (platforms) facts.push(platforms);
  if (manifest.minAppVersion) facts.push('Needs Campo-Deck ' + manifest.minAppVersion + ' or later');
  return facts.join(' · ');
}

// The highest trust tier a manifest uses: view, declarative, connector or collector.
export function packageTier(manifest) {
  if (manifest.collector) return 'collector';
  if (manifest.connector) return 'connector';
  if (manifest.data?.length || manifest.actions?.length) return 'declarative';
  return 'view';
}

const capabilityLines = {
  settings: 'Has settings you choose for each placement.',
  'settings.choices': 'Lists what it finds, such as accounts, as choices in its settings.',
  keyboard: 'Can open the on-screen keyboard to ask you for text.',
  'mac.metrics': onMac ? 'Reads this Mac’s CPU, GPU, memory and network activity.' : 'Reads this computer’s CPU, GPU, memory and network activity.',
  reminders: 'Reads, checks off and adds your Apple Reminders, and can say them aloud when they’re due. Bundled widgets only.',
  images: 'Shows images from that connection, such as posters and camera snapshots.',
  media: 'Plays video and audio clips from that connection, such as game highlights, and keeps them on ' + thisComputerLower + ' for a while.',
  stream: 'Plays live streams from that connection, such as camera video or TV channels.',
  audio: 'Plays audiobooks and podcasts from that connection through ' + thisComputerLower + ', streaming as it goes, and keeps playing when you change pages until you pause or stop it.',
  speech: 'Speak aloud: can say things in your Campo-Deck voice while it’s on screen.',
  // web_view.rs: macOS and Windows only for now.
  webview: 'Shows a web page you choose on the Edge, in a browser view of Campo-Deck’s own. Sign-ins stay in that view; the widget never sees the page, and the page can’t reach Campo-Deck.' +
    (system === 'linux' ? ' Web pages aren’t available on Linux yet.' : ''),
};

// Common SNMP subtrees by the names network admins know them by.
const SNMP_NAMES = {
  '1.3.6.1.2.1': 'all of MIB-2',
  '1.3.6.1.2.1.1': 'system details',
  '1.3.6.1.2.1.2': 'interfaces',
  '1.3.6.1.2.1.2.2': 'the interface table',
  '1.3.6.1.2.1.31.1.1': 'interface traffic (ifXTable)',
  '1.3.6.1.2.1.25': 'host resources',
  '1.3.6.1.2.1.25.2.3': 'storage',
  '1.3.6.1.2.1.25.3.3': 'processor load',
  '1.3.6.1.2.1.33': 'UPS status',
  '1.3.6.1.2.1.43': 'printer status',
  '1.3.6.1.2.1.47': 'hardware inventory (ENTITY-MIB)',
  '1.3.6.1.2.1.99': 'sensors (ENTITY-SENSOR-MIB)',
  '1.3.6.1.4.1.2021': 'Net-SNMP system stats (UCD-SNMP)',
};
export const snmpSubtreeName = oid => SNMP_NAMES[oid] ? SNMP_NAMES[oid] + ' (' + oid + ')' : oid;
// The sites a `links` entry lets a view open, in words: “github.com”, “any atlassian.net
// site”, “its server”.
const linkName = link => link === 'connection' ? 'its server'
  : link.startsWith('https://*.') ? 'any ' + link.slice('https://*.'.length) + ' site' : link.replace(/^https:\/\//, '');
const listed = names => names.length > 1 ? names.slice(0, -1).join(', ') + ' and ' + names.at(-1) : names[0];

// What the install sheet calls the devices a `discover` service type finds.
const DEVICE_NAMES = {'_sonos._tcp': 'Sonos'};

// Plain-language permissions for the install sheet. When the package replaces an
// installed version, Rust lists what it adds in `manifest.added` ({kind, value} grants)
// and each line it touches is marked as new. Without that list, `previous` (the
// layout's catalog entry) marks capabilities only.
export function permissionSummary(manifest, previous = null) {
  const lines = [];
  const added = Array.isArray(manifest.added) ? manifest.added : null;
  const addedOf = kind => added ? added.filter(grant => grant.kind === kind).map(grant => grant.value) : [];
  const push = (line, isNew) => lines.push((isNew ? 'New: ' : '') + line);
  const sources = manifest.sources;
  const helper = helperFor(manifest), pair = sources?.auth?.pair;
  if (helper) push(helper.does + '. Campo-Deck does this for the widget.', addedOf('connections').length || addedOf('auth').length);
  else if (sources?.max) push(sources.max === 1 ? 'Uses one connection you choose.' : 'Uses up to ' + sources.max + ' connections you choose.', addedOf('connections').length);
  if (sources?.types?.length) {
    const names = sources.types.map(type => type.label);
    push('Connects to ' + (names.length > 1 ? names.slice(0, -1).join(', ') + ' or ' + names.at(-1) : names[0]) + '.', addedOf('connectionType').length);
  }
  if (sources?.auth === 'lutron-leap') push('Pairs with a Lutron bridge on your network. Campo-Deck keeps the certificate the bridge signs; the widget never sees it.', addedOf('auth').length);
  else if (pair) push('Pairs with a device on your network when you press its button. Campo-Deck keeps the key and accepts only that device’s certificate; the widget never sees them.', addedOf('auth').length);
  else if (addedOf('auth').length && !helper) push('Changes how it sends your saved key or sign-in to that connection.', true);
  if (manifest.data?.length) push('Reads ' + manifest.data.length + (manifest.data.length === 1 ? ' route' : ' routes') + ' from that connection.', addedOf('data').length);
  if (manifest.actions?.length) push('Can send ' + manifest.actions.length + (manifest.actions.length === 1 ? ' action' : ' actions') + ' to that connection when you tap.', addedOf('action').length);
  if (manifest.connector) {
    push('Runs its own code in a sandbox, with no access to your files or other widgets.', addedOf('connector').length);
    const hosts = manifest.connector.hosts || [], newHosts = addedOf('host');
    const oldHosts = hosts.filter(host => !newHosts.includes(host));
    if (oldHosts.length) push('Can also connect to: ' + oldHosts.join(', ') + '.', false);
    if (newHosts.length) push('Can also connect to: ' + newHosts.join(', ') + '.', true);
  }
  if (manifest.discover?.bonjour) {
    const what = DEVICE_NAMES[manifest.discover.bonjour] || 'compatible';
    push(`Finds ${what} devices on your network by itself and reaches them on port ${manifest.discover.port}, with no connection to add. It can’t reach any other device, and Campo-Deck never sends it a credential.`, addedOf('discover').length);
  }
  if (addedOf('command').length) push('Adds commands its view can run: ' + addedOf('command').join(', ') + '.', true);
  if (manifest.collector) lines.push('Runs a collector with full access to ' + thisComputerLower + '. Bundled widgets only.');
  const permissions = manifest.permissions || [];
  for (const permission of permissions) {
    if (permission === 'music.services') {
      const names = (manifest.musicServices || []).map(service => service.name).filter(Boolean), fresh = addedOf('musicService');
      const isNew = added ? addedOf('permission').includes(permission) : previous && !(previous.permissions || []).includes(permission);
      push('Searches ' + listed(names) + ' once you sign in there. Campo-Deck keeps the sign-in; the widget can only search and read, never change your library.', isNew || fresh.length > 0);
      continue;
    }
    if (permission === 'snmp') {
      const subtrees = manifest.snmp?.oids || [], fresh = addedOf('snmp');
      const isNew = added ? addedOf('permission').includes('snmp') : previous && !(previous.permissions || []).includes('snmp');
      push('Reads SNMP data from those devices, never changing them: ' + subtrees.map(snmpSubtreeName).join(', ') + '.', isNew);
      if (fresh.length && !isNew) push('Reads more SNMP data: ' + fresh.map(snmpSubtreeName).join(', ') + '.', true);
      continue;
    }
    const line = capabilityLines[permission];
    if (!line) continue;
    const isNew = added ? addedOf('permission').includes(permission) : previous && !(previous.permissions || []).includes(permission);
    push(line, isNew);
  }
  const links = manifest.links || [];
  if (permissions.includes('links') && links.length) {
    const newLinks = addedOf('link');
    push('Opens pages in your browser when you tap: ' + listed(links.map(linkName)) + '.', newLinks.length > 0 || (added ? addedOf('permission').includes('links') : previous && !(previous.permissions || []).includes('links')));
  }
  if (addedOf('image').length && !addedOf('permission').includes('images') && permissions.includes('images')) push('Loads more kinds of images from that connection.', true);
  if (addedOf('media').length && !addedOf('permission').includes('media') && permissions.includes('media')) push('Plays more kinds of clips from that connection.', true);
  if (addedOf('stream').length && !addedOf('permission').includes('stream') && permissions.includes('stream')) push('Opens more kinds of live streams from that connection.', true);
  if (!lines.length) lines.push('Shows its own view only. It can’t reach the network.');
  return lines;
}

// What a catalog version may do, from its grants (package-core grants.rs), in the
// same words as the install sheet. The Marketplace lists it before anything downloads.
export function grantSummary(grants = []) {
  const of = kind => grants.filter(grant => grant?.kind === kind).map(grant => String(grant.value ?? ''));
  const unquote = value => value.replace(/^"|"$/g, '');
  const max = Math.max(0, ...of('connections').map(Number).filter(Number.isFinite));
  const manifest = {
    sources: max ? {max, auth: of('auth').map(auth => { try { return JSON.parse(auth) } catch { return auth } })[0], types: of('connectionType').map(id => ({id, label: id}))} : undefined,
    data: of('data'), actions: of('action'),
    connector: of('connector').length ? {hosts: of('host')} : undefined,
    collector: of('collector').length > 0,
    permissions: of('permission').map(unquote),
    snmp: {oids: of('snmp')},
    links: of('link'),
    // `12 Spotify https://…`, as grants.rs writes it.
    musicServices: of('musicService').map(v => /^\d+ (.+) https:\/\/\S+$/.exec(v)?.[1]).filter(Boolean).map(name => ({name})),
  };
  // `_sonos._tcp:1400 (http, ws)`, as grants.rs writes it.
  const found = of('discover').map(v => /^(\S+):(\d+)/.exec(v)).find(Boolean);
  if (found) manifest.discover = {bonjour: found[1], port: Number(found[2])};
  if (!manifest.sources?.types?.length && manifest.sources) delete manifest.sources.types;
  return permissionSummary(manifest);
}

