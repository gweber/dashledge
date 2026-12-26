// The rules of docs/architecture.md that a file can break without anything failing: the
// core of a part knows no adapter, and only the composition root knows them all.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync, readdirSync, statSync} from 'node:fs';
import {join} from 'node:path';

const helpers = new URL('../src-tauri/src/helpers/', import.meta.url).pathname;
const sources = directory => readdirSync(directory).flatMap(name => {
  const path = join(directory, name);
  return statSync(path).isDirectory() ? sources(path) : path.endsWith('.rs') ? [path] : [];
});
/** A file's code without comments or its tests, which may reach further. */
const code = path => readFileSync(path, 'utf8').split('#[cfg(test)]')[0].replace(/^\s*\/\/.*$/gm, '');
const breaks = (paths, banned) => paths.flatMap(path => banned.filter(rule => rule.test(code(path)))
  .map(rule => path.slice(helpers.length) + ' uses ' + rule.source));

test('the core of the Mac parts reaches the world only through its ports', () => {
  const core = sources(join(helpers, 'core'));
  assert.ok(core.length > 1, 'the core is where this test looks');
  assert.deepEqual(breaks(core, [/std::(process|net|fs|env)/, /\bextern "C"/, /\b(tokio|reqwest|tauri)::/,
    /\bmacos::/, /\broutes::/, /\bhttp::/]), []);
});

test('the Mac adapters know the core, never the way requests come in', () => {
  assert.deepEqual(breaks(sources(join(helpers, 'macos')), [/\broutes::/, /\bhttp::/]), []);
});

test('the routes speak to ports, never to an adapter', () => {
  assert.deepEqual(breaks([join(helpers, 'routes.rs')], [/\bmacos::/, /std::(process|fs)/]), []);
});

// Files that only decide: no request, file, program, clock, vault or package store. `reqwest::Url`
// is the URL type, not a request.
const rules = ['pairing/core.rs', 'connections/address.rs', 'connections/credentials.rs', 'package_connector/reach.rs', 'package_connector/credential.rs'];
test('the rules of pairing, connections and package requests touch nothing', () => {
  const source = new URL('../src-tauri/src/', import.meta.url).pathname;
  const banned = [/std::(process|fs|env|time)/, /std::net::(?!Ipv4Addr\b)/, /\b(tokio|tauri|rustls)::/, /reqwest::(?!Url\b)/,
    /\bcrate::(vault|package_store|widget_host|sessions|helpers|websocket)::(?!SnmpUsm\b)/, /\b(device|network|client)::/];
  assert.deepEqual(rules.flatMap(file => banned.filter(rule => rule.test(code(join(source, file)))).map(rule => file + ' uses ' + rule.source)), []);
});
