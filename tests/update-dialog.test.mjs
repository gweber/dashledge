import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {parseNotes, downloadSize, releaseDate} from '../ui/update-notes.js';
import {installCopy} from '../ui/update.js';

// Dashledge 0.26.0's notes, as GitHub generated them.
const generated = `## What's Changed
* docs(widgets): keep the author guides and dashledge.com/docs in lock step by @dgruhin-hrizn in https://github.com/dgruhin-hrizn/dashledge/pull/196
* feat(desktop): pin widgets and pages to the Mac desktop, per Space by @dgruhin-hrizn in https://github.com/dgruhin-hrizn/dashledge/pull/195
* fix(settings): show a move cursor on a Desktop preview's pins by @dgruhin-hrizn in https://github.com/dgruhin-hrizn/dashledge/pull/194
* chore(release): bump Campo-Deck to 0.26.0 by @dgruhin-hrizn in https://github.com/dgruhin-hrizn/dashledge/pull/197

## New Contributors
* @someone made their first contribution in https://github.com/dgruhin-hrizn/dashledge/pull/190

**Full Changelog**: https://github.com/dgruhin-hrizn/dashledge/compare/v0.25.1...v0.26.0`;

test('generated notes become plain changes grouped by kind, without authors, links or the version bump', () => {
  assert.deepEqual(parseNotes(generated), {
    paragraphs: [],
    groups: [
      {title: 'New', items: ['Pin widgets and pages to the Mac desktop, per Space']},
      {title: 'Fixed', items: ["Show a move cursor on a Desktop preview's pins"]},
      {title: 'Other changes', items: ['Keep the author guides and dashledge.com/docs in lock step']},
    ],
  });
});

test('handwritten notes keep their paragraphs and untyped bullets, as plain text', () => {
  const notes = parseNotes('Campo-Deck now **asks** before it updates.\n\n- Works with [Spotify](https://spotify.com) `again`\n* perf!: faster pages');
  assert.deepEqual(notes.paragraphs, ['Campo-Deck now asks before it updates.']);
  assert.deepEqual(notes.groups, [
    {title: 'Faster', items: ['Faster pages']},
    {title: 'Other changes', items: ['Works with Spotify again']},
  ]);
});

test('markup in notes stays text: the dialog never parses it as HTML', () => {
  const notes = parseNotes('* feat: <img src=x onerror=alert(1)> tile');
  assert.deepEqual(notes.groups[0].items, ['<img src=x onerror=alert(1)> tile']);
  const page = readFileSync(new URL('../ui/update.js', import.meta.url), 'utf8');
  assert.doesNotMatch(page, /innerHTML|outerHTML|insertAdjacentHTML/);
});

test('empty or missing notes give nothing to list', () => {
  for (const empty of ['', null, undefined, '## What’s Changed\n\n**Full Changelog**: https://x']) {
    assert.deepEqual(parseNotes(empty), {groups: [], paragraphs: []});
  }
});

test('size and date read the way the dialog shows them', () => {
  assert.equal(downloadSize(48_123_456), '48 MB');
  assert.equal(downloadSize(200_000), '1 MB');
  assert.equal(downloadSize(0), '');
  assert.equal(releaseDate('2026-12-01'), 'December 1, 2026');
  assert.equal(releaseDate(''), '');
  assert.equal(releaseDate('yesterday'), '');
});

test('the automatic check offers the update in the dialog instead of installing it', () => {
  const rust = readFileSync(new URL('../src-tauri/src/updater.rs', import.meta.url), 'utf8');
  const check = rust.slice(rust.indexOf('fn check(automatic: bool)'), rust.indexOf('fn update_offer'));
  assert.match(check, /if !automatic \{\s*return install\(/, 'only Settings’ own button installs straight away');
  assert.match(check, /open_dialog\(\)/);
  const caps = JSON.parse(readFileSync(new URL('../src-tauri/capabilities/default.json', import.meta.url), 'utf8'));
  assert.ok(caps.windows.includes('update'), 'the dialog can call its commands');
});

test('the dialog promises only what this copy does: replace, install with a password, or open the page', () => {
  const replace = installCopy('replace');
  assert.equal(replace.button, 'Install and Relaunch');
  assert.match(replace.note, /quits Campo-Deck and opens the new version/);
  const pkg = installCopy('package');
  assert.equal(pkg.button, 'Install and Relaunch');
  assert.match(pkg.note, /asks for your password/);
  const page = installCopy('page');
  assert.equal(page.button, 'Open Download Page');
  assert.match(page.note, /download page opens/);
  assert.doesNotMatch(page.note + page.starting + page.button, /quit|relaunch|reopen/i);
  assert.match(page.starting, /download page/);
  assert.deepEqual(installCopy('anything else'), replace);
  // updater.rs opens the release page only for a copy that can't update itself.
  const rust = readFileSync(new URL('../src-tauri/src/updater.rs', import.meta.url), 'utf8');
  const off = rust.slice(rust.search(/#\[cfg\(not\(target_os = "macos"\)\)\]\s*fn install\(/), rust.indexOf('/// Downloads, verifies and installs `version` with the updater helper'));
  assert.ok(off.indexOf('if kind.method() == "page"') < off.indexOf('open_link::open('));
  assert.ok(off.indexOf('open_link::open(') < off.indexOf('crate::self_update::install(&kind'));
});

test('the dialog words its button and note for this system before the offer arrives', () => {
  const page = readFileSync(new URL('../ui/update.js', import.meta.url), 'utf8');
  const start = page.slice(page.indexOf('if (globalThis.document)'));
  assert.ok(start.indexOf("$('update-install').textContent = copy.button") < start.indexOf("invoke('update_offer')"));
  assert.ok(start.indexOf("$('update-warning').textContent = copy.note") < start.indexOf("invoke('update_offer')"));
  assert.ok(start.indexOf("invoke('update_method')") < start.indexOf("invoke('update_offer')"), 'worded for this copy first');
});
