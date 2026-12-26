// Lutron bridges (lutron-leap auth): the connection form asks for the bridge's address
// and pairs instead of taking a key. Rust (src-tauri/src/leap/) runs the pairing and
// keeps the certificate the bridge signs; the form only shows where it is.
import {thisComputerLower} from './platform.js';

// The address as saved: `leap://host[:port]`. The user types a host name or IP address.
export function leapAddress(text) {
  const raw = String(text || '').trim();
  if (!raw) throw Error('Enter the bridge’s address, such as 192.168.1.20.');
  let url;
  try { url = new URL(/^leap:\/\//i.test(raw) ? raw : 'leap://' + raw); } catch { url = null; }
  if (!url || !url.hostname || url.username || url.password || url.search || url.hash || !['', '/'].includes(url.pathname)) {
    throw Error('Enter the bridge’s address, such as 192.168.1.20.');
  }
  // Host names ignore case; one spelling keeps one vault entry.
  return 'leap://' + url.host.toLowerCase();
}

// The address as the form shows it: without the scheme.
export const leapShown = address => String(address || '').replace(/^leap:\/\//i, '');

// A bridge Find bridge lists: "Caseta Smart Bridge · lutron-01abc234.local".
export const bridgeLabel = bridge => (bridge?.label || 'Lutron bridge') + ' · ' + (bridge?.host || '');

// What Find bridge says after looking.
export function findText(bridges) {
  if (!bridges.length) return 'No bridge answered. Check that ' + thisComputerLower + ' and the bridge are on the same network, or type its address.';
  return bridges.length === 1 ? 'Found your bridge. Choose it to use its address.' : 'Found ' + bridges.length + ' bridges. Choose yours.';
}

// The status line for each step of pairing.
export const pairingText = {
  unpaired: 'Not paired yet. Pair before you save.',
  waiting: 'Press the small black button on the back of the bridge. Campo-Deck waits for 3 minutes.',
  paired: version => 'Paired' + (version != null ? ' · LEAP ' + version : '') + '.',
  saved: 'Paired. Pair again only if you reset the bridge or removed Campo-Deck in the Lutron app.',
  moved: 'The address changed. Pair with the bridge at the new address.',
  already: 'Already paired with this bridge. Connect to use it, or pair again.',
  looking: 'Looking for bridges on this network…',
};

// What the connection form needs to pair with a bridge; ui/device-pairing.js has the same
// for other devices.
export const leapPairing = {
  scheme: /^leap:/i, address: leapAddress, shown: leapShown, label: bridgeLabel, found: findText,
  buttons: {pair: 'Pair with bridge', find: 'Find bridge'},
  text: {...pairingText, waiting: () => pairingText.waiting, paired: result => pairingText.paired(result?.leapVersion), first: 'Pair with the bridge first.'},
  calls: {pair: 'leap_pair', cancel: 'leap_pair_cancel', paired: 'leap_paired', find: 'leap_discover'},
};
