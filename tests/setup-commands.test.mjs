import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

// Just enough DOM for the blocks. Setting innerHTML throws, so a block built from
// markup fails the test.
class FakeElement extends EventTarget {
  constructor(tag) {
    super();
    this.tagName = tag.toUpperCase();
    this.children = [];
    this.attributes = {};
    this.className = '';
    this.textContent = '';
    this.hidden = false;
  }
  set innerHTML(_) { throw new Error('innerHTML used'); }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  getAttribute(name) { return this.attributes[name] ?? null; }
  append(...nodes) { for (const node of nodes) { node.parentNode = this; this.children.push(node); } }
  remove() { const list = this.parentNode?.children; if (list) list.splice(list.indexOf(this), 1); }
}
globalThis.document = {createElement: tag => new FakeElement(tag)};
const {commandBlocks, fillThisMac, usesThisMac, sourceText, NO_ADDRESS} = await import('../ui/setup-commands.js');

const all = (node, cls) => [
  ...(node.className.split(' ').includes(cls) ? [node] : []),
  ...node.children.flatMap(child => all(child, cls))];
const one = (node, cls) => all(node, cls)[0];
const badge = ({label, tone}) => { const b = document.createElement('span'); b.className = 'market-badge ' + tone; b.textContent = label; return b; };

const COMPOSE = 'services:\n  proxy:\n    environment:\n      - ALLOW={thisMac}\n      - HOME=$$HOME ${PORT} $& {{.Names}}\n';
const commands = [
  {label: 'Docker Desktop', text: 'docker run -e ALLOW={thisMac} proxy', note: 'Run it once on each host.'},
  {label: 'Compose file', text: COMPOSE},
  {label: 'Plain', text: 'echo <b>not markup</b>'},
];

test('{thisMac} becomes every private address, and nothing else changes', () => {
  assert.equal(fillThisMac('a={thisMac} b={thisMac}', ['192.168.1.96/32', '192.168.1.115/32']), 'a=192.168.1.96/32,192.168.1.115/32 b=192.168.1.96/32,192.168.1.115/32');
  assert.equal(fillThisMac(COMPOSE, ['10.0.0.2/32']), COMPOSE.replace('{thisMac}', () => '10.0.0.2/32'));
  assert.match(fillThisMac(COMPOSE, ['10.0.0.2/32']), /\$\$HOME \$\{PORT\} \$& \{\{\.Names\}\}/, '$$, ${…}, $& and {{…}} stay');
  assert.equal(fillThisMac('x={thisMac}', []), 'x=' + NO_ADDRESS);
  assert.equal(fillThisMac('x={thisMac}', null), 'x=' + NO_ADDRESS);
  assert.ok(usesThisMac(commands) && !usesThisMac([{label: 'a', text: 'b'}]) && !usesThisMac(undefined));
});

test('the form shows each block as text with its label, note and tier', async () => {
  const box = commandBlocks(commands, {addresses: Promise.resolve(['192.168.1.96/32', '192.168.1.115/32']), trust: {key: 'marketplace', label: 'Community', tone: 'muted'}, badge, copy: async () => true});
  const blocks = all(box, 'setup-command');
  assert.equal(blocks.length, 3);
  await Promise.all(blocks.map(b => b.ready));
  const texts = all(box, 'setup-command-text');
  assert.equal(texts[0].tagName, 'PRE');
  assert.equal(texts[0].textContent, 'docker run -e ALLOW=192.168.1.96/32,192.168.1.115/32 proxy');
  assert.equal(texts[1].textContent, COMPOSE.replace('{thisMac}', '192.168.1.96/32,192.168.1.115/32'));
  assert.equal(texts[2].textContent, 'echo <b>not markup</b>', 'markup shows as text');
  assert.deepEqual(all(box, 'setup-command-label').map(l => l.textContent), ['Docker Desktop', 'Compose file', 'Plain']);
  assert.deepEqual(all(box, 'setup-command-copy').map(b => b.getAttribute('aria-label')), ['Copy Docker Desktop', 'Copy Compose file', 'Copy Plain']);
  assert.deepEqual(all(box, 'setup-command-copy').map(b => b.type), ['button', 'button', 'button'], 'Copy never submits the form');
  assert.equal(one(blocks[0], 'setup-command-note').textContent, 'Run it once on each host.');
  assert.equal(one(blocks[1], 'setup-command-note'), undefined);
  assert.ok(all(box, 'setup-command-missing').every(m => m.hidden), 'addresses were found');
  const source = one(box, 'setup-commands-source');
  assert.equal(one(source, 'market-badge').textContent, 'Community');
  assert.match(source.children[1].textContent, /widget’s author, not Campo-Deck/);
});

test('Copy writes the filled-in text and says Copied', async () => {
  const copied = [];
  const box = commandBlocks(commands, {addresses: Promise.resolve(['100.101.2.3/32']), trust: {key: 'unverified', label: 'Unverified', tone: 'muted'}, badge,
    copy: async text => { copied.push(text); return true; }});
  const [first, second] = all(box, 'setup-command-copy');
  await first.onclick();
  await second.onclick();
  assert.deepEqual(copied, ['docker run -e ALLOW=100.101.2.3/32 proxy', COMPOSE.replace('{thisMac}', '100.101.2.3/32')]);
  assert.equal(first.textContent, 'Copied');
  assert.ok(all(box, 'setup-command-status').every(s => s.hidden));
});

test('Copy waits for the addresses, so it never copies {thisMac}', async () => {
  let resolve;
  const copied = [];
  const box = commandBlocks(commands.slice(0, 1), {addresses: new Promise(r => { resolve = r; }), copy: async text => { copied.push(text); return true; }});
  const click = one(box, 'setup-command-copy').onclick();
  resolve(['192.168.1.96/32']);
  await click;
  assert.deepEqual(copied, ['docker run -e ALLOW=192.168.1.96/32 proxy']);
});

test('once the addresses are in, Copy calls the clipboard within the click', async () => {
  const box = commandBlocks(commands.slice(0, 1), {addresses: Promise.resolve(['10.0.0.2/32']), copy: (text) => { calls.push(text); return Promise.resolve(true); }});
  const calls = [];
  await one(box, 'setup-command').ready;
  const click = one(box, 'setup-command-copy').onclick();
  assert.deepEqual(calls, ['docker run -e ALLOW=10.0.0.2/32 proxy'], 'copy ran before the handler awaited anything');
  await click;
});

test('without an address the block shows a placeholder and says so', async () => {
  const box = commandBlocks(commands, {addresses: Promise.reject(new Error('no Tauri')), copy: async () => false});
  const blocks = all(box, 'setup-command');
  await Promise.all(blocks.map(b => b.ready));
  assert.equal(one(blocks[0], 'setup-command-text').textContent, 'docker run -e ALLOW=THIS-MAC-ADDRESS/32 proxy');
  assert.equal(one(blocks[0], 'setup-command-missing').hidden, false);
  assert.match(one(blocks[0], 'setup-command-missing').textContent, /couldn’t be found/);
  assert.equal(one(blocks[2], 'setup-command-missing').hidden, true, 'only a block that uses {thisMac}');
  const copy = one(blocks[0], 'setup-command-copy');
  await copy.onclick();
  assert.equal(copy.textContent, 'Copy');
  assert.match(one(blocks[0], 'setup-command-status').textContent, /Select the text and press ⌘C/);
});

test('Campo-Deck’s own text says so, and nothing is drawn without commands', () => {
  assert.match(sourceText({key: 'dashledge'}), /^From Dashledge/);
  assert.match(sourceText({key: 'builtin'}), /^From Campo-Deck/);
  for (const key of ['marketplace', 'unverified', 'unpacked']) assert.match(sourceText({key}), /not Campo-Deck/);
  assert.equal(commandBlocks([], {}), null);
  assert.equal(commandBlocks(undefined, {}), null);
});

test('the connection form draws the blocks and asks Rust for this Mac only when needed', async () => {
  const editor = await readFile(new URL('../ui/editor.js', import.meta.url), 'utf8');
  assert.match(editor, /commandBlocks\(form\(\)\.commands,\{addresses:macAddresses,trust:trustOf\(kind\),badge\}\)/);
  assert.match(editor, /trustOf\(kind\)\.key==='unverified'\)invoke\('marketplace_installed'\)/, 'a fresh Marketplace install is not shown as Unverified');
  assert.match(editor, /usesThisMac\(f\.commands\)\)\?invoke\('this_mac_addresses'\)/);
  const lib = await readFile(new URL('../src-tauri/src/lib.rs', import.meta.url), 'utf8');
  assert.match(lib, /this_mac::this_mac_addresses/);
  const source = await readFile(new URL('../ui/setup-commands.js', import.meta.url), 'utf8');
  assert.doesNotMatch(source, /innerHTML|insertAdjacentHTML/);
});
