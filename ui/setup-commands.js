// A connection form's setup commands (`sources.setup.commands` in a widget's manifest):
// text the user copies into a terminal or a compose editor to set the server side up.
// Each block shows its full text, built with textContent, and a Copy button. Dashledge
// never runs a command. `{thisMac}` becomes this Mac's private IPv4 addresses, which Rust
// lists (`this_mac_addresses`), as /32 CIDRs.

import {onMac, thisComputer} from './platform.js';

export const THIS_MAC = '{thisMac}';
// What a block shows when Rust finds no private address: visible, so the user replaces it.
export const NO_ADDRESS = 'THIS-MAC-ADDRESS/32';

// The text as the user copies it. Every `{thisMac}` is replaced and nothing else
// changes: `$$`, `${…}` and `$&` stay as written.
export function fillThisMac(text, cidrs) {
  const value = cidrs?.length ? cidrs.join(',') : NO_ADDRESS;
  return String(text).split(THIS_MAC).join(value);
}

// What a block says when no address was found, and when copying failed: each system's own
// copy shortcut, and the computer named as Settings names it.
export const missingText = () => thisComputer + '’s address couldn’t be found. Replace ' + NO_ADDRESS + ' with it.';
export const copyFailedText = () => 'Couldn’t copy. Select the text and press ' + (onMac ? '⌘C' : 'Ctrl+C') + '.';

export const usesThisMac = commands => (commands || []).some(c => String(c.text).includes(THIS_MAC));

// Who wrote the commands, by the package's trust tier (`widgetTrust` in widget-state.js):
// a package's text never passes for Dashledge's own.
export function sourceText(trust) {
  return trust?.key === 'dashledge' ? 'From Dashledge. Read each command before you run it.'
    : trust?.key === 'builtin' ? 'From Campo-Deck. Read each command before you run it.'
    : 'From the widget’s author, not Campo-Deck. Read each command before you run it.';
}

function node(tag, cls = '', text = '') {
  const e = document.createElement(tag);
  e.className = cls;
  e.textContent = text;
  return e;
}

// Copies with the Clipboard API, or else by selecting a hidden text area inside `host`
// (inside the open dialog: everything outside a modal dialog is inert).
export async function copyToClipboard(text, host) {
  // WebKit keeps the click's user activation only until the first await, so the
  // Clipboard API is called first and the fallback only when it is missing or refuses.
  if (globalThis.navigator?.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {}
  }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.className = 'setup-command-scratch';
    host.append(area);
    area.select();
    const done = document.execCommand('copy');
    area.remove();
    return done;
  } catch {
    return false;
  }
}

// The blocks, or null when there are none. `addresses` is a promise of this Mac's CIDRs
// (an empty list when none is found); `trust` is the package's tier as a badge object;
// `badge` draws it; `copy(text, host)` writes the clipboard and resolves to whether it did.
export function commandBlocks(commands, {addresses = Promise.resolve([]), trust, badge, copy = copyToClipboard} = {}) {
  if (!commands?.length) return null;
  const box = node('div', 'setup-commands');
  const source = node('p', 'setup-commands-source');
  if (badge && trust) source.append(badge(trust));
  source.append(node('span', '', sourceText(trust)));
  box.append(source);
  for (const command of commands) {
    const block = node('div', 'setup-command');
    const head = node('div', 'setup-command-head');
    const label = node('strong', 'setup-command-label', command.label);
    const text = node('pre', 'setup-command-text', command.text);
    text.tabIndex = 0;
    text.setAttribute('aria-label', command.label);
    const status = node('small', 'setup-command-status');
    status.setAttribute('aria-live', 'polite');
    status.hidden = true;
    const missing = node('small', 'setup-command-missing', missingText());
    missing.hidden = true;
    let filled = String(command.text), settled = false, timer = null;
    const ready = Promise.resolve(addresses).catch(() => []).then(cidrs => {
      filled = fillThisMac(command.text, cidrs);
      settled = true;
      text.textContent = filled;
      missing.hidden = !(String(command.text).includes(THIS_MAC) && !cidrs?.length);
      return filled;
    });
    const button = node('button', 'setup-command-copy', 'Copy');
    button.type = 'button';
    button.setAttribute('aria-label', 'Copy ' + command.label);
    button.onclick = async () => {
      // Once the addresses are in, copy within the click itself, with nothing awaited first.
      const done = await (settled ? copy(filled, block) : ready.then(value => copy(value, block)));
      clearTimeout(timer);
      button.textContent = done ? 'Copied' : 'Copy';
      status.textContent = done ? '' : copyFailedText();
      status.hidden = done;
      if (done) timer = setTimeout(() => { button.textContent = 'Copy'; }, 2000);
    };
    head.append(label, button);
    block.append(head, text, missing);
    if (command.note) block.append(node('small', 'setup-command-note', command.note));
    block.append(status);
    block.ready = ready;
    box.append(block);
  }
  return box;
}
