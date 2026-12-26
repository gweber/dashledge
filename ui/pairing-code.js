// Dashledge Host Helper's pairing code: the one line `dashledge-helper pair` prints,
// `dlh1.` then base64url JSON {v: 1, address, token, caPem}. A form whose manifest sets
// `sources.setup.pairingCode: "dashledge-helper"` reads it to fill the address, the token
// and the CA certificate, then saves through the usual path. Nothing keeps the code, and
// no message repeats it: it holds the token.

export const PAIRING_PREFIX = 'dlh1.';
// A code is a few hundred bytes of JSON around one certificate.
const MAX_CODE = 16384;
const MAX_PEM = 12288;

export const pairingCodeText = {
  label: 'Pairing code',
  hint: 'Paste the line dashledge-helper pair printed under “Pairing code”, starting with dlh1. It fills in the address, the token and the CA certificate.',
  filled: 'Filled in the address, the token and the CA certificate. Check the address, then Connect.',
  notCode: 'That isn’t a Host Helper pairing code. Copy the whole line that starts with dlh1.',
  damaged: 'This pairing code is incomplete or damaged. Copy the whole line again.',
  newer: 'This pairing code comes from a newer Host Helper. Update Campo-Deck, or enter the address, the token and the CA certificate yourself.',
  address: 'The pairing code’s address isn’t an https address. Copy the line again, or enter the address yourself.',
  noCertificate: 'This widget can’t keep a CA certificate, so it can’t use a pairing code.',
};

function decode(body) {
  const base64 = body.replace(/-/g, '+').replace(/_/g, '/');
  const binary = atob(base64 + '='.repeat((4 - base64.length % 4) % 4));
  return new TextDecoder('utf-8', {fatal: true}).decode(Uint8Array.from(binary, c => c.charCodeAt(0)));
}

const PEM = /^-----BEGIN CERTIFICATE-----\r?\n[A-Za-z0-9+/=\r\n]+-----END CERTIFICATE-----\s*$/;

// {address, token, caPem} from a pasted code, or an Error with one of pairingCodeText's
// messages. Line breaks a terminal adds when the line wraps are dropped.
export function readPairingCode(text) {
  const code = String(text ?? '').replace(/\s+/g, '');
  if (!code.startsWith(PAIRING_PREFIX)) throw Error(pairingCodeText.notCode);
  const body = code.slice(PAIRING_PREFIX.length);
  if (!body || code.length > MAX_CODE || !/^[A-Za-z0-9_-]+$/.test(body)) throw Error(pairingCodeText.damaged);
  let data;
  try { data = JSON.parse(decode(body)); } catch { throw Error(pairingCodeText.damaged); }
  if (!data || typeof data !== 'object' || Array.isArray(data)) throw Error(pairingCodeText.damaged);
  if (Number.isInteger(data.v) && data.v > 1) throw Error(pairingCodeText.newer);
  if (data.v !== 1) throw Error(pairingCodeText.damaged);

  const {address, token, caPem} = data;
  let url = null;
  try { url = typeof address === 'string' && address.length <= 300 ? new URL(address) : null; } catch { url = null; }
  if (!url || url.protocol !== 'https:' || !url.hostname || url.username || url.password || url.search || url.hash || url.pathname !== '/') {
    throw Error(pairingCodeText.address);
  }
  // A token is printable ASCII without spaces: the helper's are `dlh_` and base64url.
  if (typeof token !== 'string' || token.length < 16 || token.length > 512 || !/^[\x21-\x7e]+$/.test(token)) throw Error(pairingCodeText.damaged);
  if (typeof caPem !== 'string' || caPem.length > MAX_PEM || !PEM.test(caPem) || caPem.split('-----BEGIN').length !== 2) throw Error(pairingCodeText.damaged);
  return {address: url.href, token, caPem};
}
