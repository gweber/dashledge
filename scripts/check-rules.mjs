#!/usr/bin/env node
// Checks a change against the security and package rules in AGENTS.md → "Rules for
// widgets, plugins and the host". It reads only the lines a change adds or removes, so
// existing code isn't flagged and every finding points at something the author wrote.
//
//   node scripts/check-rules.mjs --staged [--message <file>]   the commit hook
//   node scripts/check-rules.mjs --base <ref>                  CI: the PR against its base
//
// A line can opt out of one rule with a reason, on that line or the line above:
//   // rules-allow: html-sink static icon markup
// Rules that look at the whole change (a boundary change without a test, a removed
// guard…) only warn: the reviewer judges them. A commit trailer such as
// `Rules-Allow: bridge-tests no new message type` silences one.

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const JS = /\.(m?js|html)$/;
const COLLECTOR = /^widgets\/packages\/[^/]+\/collector\/|^widgets\/packages\/_shared\//;
const RUST = /^src-tauri\/(src|package-core\/src)\/.*\.rs$/;
const OBJC = /^src-tauri\/[^/]+\.m$/;
// The credential and trust boundary: these files decide what a package may reach.
const BOUNDARY = /^(src-tauri\/src\/(package_connector|package_stream|package_media|package_playback|sessions|vault|widget_host|marketplace|package_store)\.rs|src-tauri\/src\/(package_connector|connections|pairing)\/.*\.rs|src-tauri\/src\/snmp\/.*\.rs|src-tauri\/package-core\/src\/.*\.rs|ui\/package-(bridge|sdk|manifest)\.js|ui\/marketplace\.js|src-tauri\/connector\.m)$/;

// Rules on added lines. `files` picks the paths; `match` finds the problem.
export const LINE_RULES = [
  {
    id: 'html-sink',
    files: p => JS.test(p),
    match: l => /\.(innerHTML|outerHTML)\s*\+?=|insertAdjacentHTML\s*\(|document\.write\s*\(/.test(l),
    why: 'HTML goes in with textContent or built nodes. Markup from a server, a package or the user is parsed into an inert <template> and rebuilt from an allowlist (see renderRelease in the Emby plugin, dashledge-official-plugins plugins/emby/view/view.js). Static markup may opt out: `// rules-allow: html-sink static icon`.',
  },
  {
    id: 'same-origin-frame',
    files: p => JS.test(p) || RUST.test(p),
    match: l => /allow-same-origin|allow-top-navigation|allow-popups(?!-to-escape)/.test(l),
    why: 'Package frames are sandbox="allow-scripts" only, with an opaque origin. Same-origin, top navigation or popups would give a package the host page.',
  },
  {
    id: 'shell',
    files: p => COLLECTOR.test(p) || RUST.test(p) || /^scripts\/.*\.mjs$/.test(p),
    match: l => /shell:\s*true|\bexecSync\s*\(|child_process['"]?\)?\.exec\b|\{[^}]*\bexec\b[^}]*\}\s*from\s*['"](node:)?child_process|Command::new\("(sh|bash|zsh)"\)|\.arg\("-c"\)/.test(l),
    why: 'Start processes with an argument list (execFile/spawn, Command::new(prog).args([...])), never through a shell, so data can\'t become a command.',
  },
  {
    id: 'osascript-data',
    files: p => RUST.test(p) || COLLECTOR.test(p) || OBJC.test(p),
    match: l => /osascript|NSAppleScript/.test(l) && /format!|\$\{|stringWithFormat|\+\s*\w/.test(l),
    why: 'AppleScript is fixed text. Pass data as arguments (`on run argv`) or use ScriptingBridge; never build a script from data.',
  },
  {
    id: 'tls-off',
    files: () => true,
    match: l => /rejectUnauthorized\s*:\s*false|NODE_TLS_REJECT_UNAUTHORIZED\s*=|danger_accept_invalid_(certs|hostnames)\s*\(\s*true/.test(l),
    why: 'TLS checks stay on. A self-signed server is trusted through the connection\'s saved CA, for that origin only.',
  },
  {
    id: 'secret',
    files: p => !/^tests\/fixtures\//.test(p),
    match: l => /\b(ghp|gho|ghu|ghs)_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,}|\bsk-(ant-)?[A-Za-z0-9_-]{24,}|\bxox[abposr]-[A-Za-z0-9-]{10,}|\bAKIA[0-9A-Z]{16}\b|-----BEGIN [A-Z ]*PRIVATE KEY-----/.test(l),
    why: 'This looks like a real token or private key. Credentials live in the vault, never in the repository.',
  },
  {
    id: 'secret-log',
    files: p => RUST.test(p) || COLLECTOR.test(p),
    match: l => /\b(crate::log|log::\w+!|println!|eprintln!|console\.(log|error|warn))\s*\(/.test(l) && /\b(secret|token|password|api_?key|credential|cookie|authorization)\b/i.test(l),
    why: 'Don\'t log credentials, tokens or cookies, even in part. Log that something failed, not the value.',
  },
  {
    id: 'view-network',
    // The example's view sits at its root beside connector.js, which may fetch.
    files: p => /^widgets\/packages\/[^/]+\/view\/.*\.(m?js|html)$/.test(p) || /^widgets\/example\/(view\.js|index\.html|samples\/)/.test(p),
    match: l => /\bfetch\s*\(|new\s+WebSocket\s*\(|XMLHttpRequest|new\s+EventSource\s*\(/.test(l),
    why: 'A view has no network (connect-src \'none\'). Use declared `data`, `actions`, `images`, `stream` or a connector command, so Rust adds the credential and checks the origin.',
  },
  {
    id: 'frame-loop-paint',
    level: 'warn',
    files: p => /\.m?js$/.test(p) && (/^ui\//.test(p) || /^widgets\//.test(p)),
    match: l => /shadowBlur\s*=\s*[1-9]|create(Linear|Radial|Conic)Gradient\s*\(/.test(l),
    why: 'Inside Dashledge a canvas gradient or shadowBlur in a frame loop drops a view to about one frame a second. Build gradients once outside the loop (docs/widget-packages.md → Rendering performance), then opt out with the reason.',
  },
  {
    id: 'per-kind-case',
    files: p => /^(src-tauri\/src\/(widget_host\.rs|connections\/.*\.rs)|ui\/(model|widget-catalog|dashboard|editor)\.js)$/.test(p),
    // `empty` is a slot with no widget, not a widget kind.
    match: l => /\bkind\s*={2,3}\s*['"](?!empty['"])[a-z-]+['"]|['"](?!empty['"])[a-z-]+['"]\s*={2,3}\s*kind\b|^\s*"[a-z-]+"\s*(\|\s*"[a-z-]+"\s*)*=>/.test(l),
    why: 'Per-widget details come from the package\'s widget.json. Don\'t add per-kind cases here (AGENTS.md → Package layout and the host).',
  },
  {
    id: 'unbounded-queue',
    level: 'warn',
    files: p => RUST.test(p),
    match: l => /\bmpsc::channel\s*(::<[^>]*>)?\s*\(|[^_]\bchannel::<[^>]*>\s*\(\s*\)|unbounded_channel\s*\(/.test(l),
    why: 'A queue a package or server can feed needs a bound (sync_channel / try_send) and a way to drop what\'s queued, or one sender can grow it without limit.',
  },
];

// Guards that must not disappear quietly: a removed line in a boundary file that holds one
// of these names fails unless the commit says why.
const GUARDS = /forbidden_header|scrub\(|Masker|same_origin|check_url|link_for|onScreen|touchedRecently|granted\(|settings_only|declared_url|image_segment|package_path|distinct_ignoring_case|allowed_name|is_symlink|MAX_FILES?|MAX_PACKAGE|RESPONSE_LIMIT|event\.source|claim\(|isFirstParty|verify|signature|sha256/;

// Rules on the change as a whole: a boundary file changed without a test changing with it.
export const CHANGE_RULES = [
  {
    id: 'bridge-tests',
    level: 'warn',
    applies: files => files.some(f => /^ui\/package-(bridge|sdk)\.js$/.test(f)),
    satisfied: files => files.some(f => /^tests\/.*\.test\.mjs$/.test(f)),
    why: 'The bridge and SDK decide what a package frame may do. Change a test in tests/ with them: each message type needs a test that it is refused when it should be.',
  },
  {
    id: 'boundary-tests',
    level: 'warn',
    applies: files => files.some(f => BOUNDARY.test(f) && /\.rs$|\.m$/.test(f)),
    satisfied: (_files, added) => added.some(({ file, line }) => /\.rs$/.test(file) && /#\[(tokio::)?test\]/.test(line)),
    why: 'This changes the credential or package boundary in Rust. Add a #[test] that tries to get past the change (an echo, a path step, a header, a link) and is refused.',
  },
  {
    id: 'docs-with-rules',
    level: 'warn',
    applies: files => files.some(f => /^src-tauri\/package-core\/src\/(manifest|archive|grants|setup)\.rs$/.test(f)) || files.some(f => /^ui\/package-sdk\.js$/.test(f)),
    satisfied: files => files.some(f => /^(docs\/widget-packages\.md|widgets\/README\.md|widgets\/example\/(README\.md|dashledge\.d\.ts))$/.test(f)),
    why: 'A manifest field, archive rule, grant or SDK change must reach the docs authors read (docs/widget-packages.md, widgets/README.md, widgets/example/README.md or dashledge.d.ts).',
  },
  {
    id: 'no-plugin-here',
    applies: (_files, added) => added.some(({ file, line }) => /^widgets\/packages\/[^/]+\/widget\.json$/.test(file) && /"id"\s*:\s*"plugin\./.test(line)),
    satisfied: () => false,
    why: 'Plugins are never built in this repository. First-party plugins live in dgruhin-hrizn/dashledge-official-plugins (AGENTS.md → First-party and third-party plugins).',
  },
];

// The checker and its tests spell out every pattern it looks for.
const SELF = /^(scripts\/check-rules\.mjs|tests\/check-rules\.test\.mjs)$/;
const ALLOW = /rules-allow:\s*([a-z-]+)\s+\S/;

/** Parse `git diff -U0` output into added and removed lines with their files. */
export function parseDiff(text) {
  const added = [], removed = [], files = new Set();
  let oldFile = null, newFile = null, previous = '';
  let minus = 0, plus = 0; // lines left in the current hunk
  for (const raw of text.split('\n')) {
    // Inside a hunk, count lines exactly: a removed line may itself start with "--".
    if (minus > 0 || plus > 0) {
      if (raw.startsWith('-') && minus > 0) {
        minus--;
        removed.push({ file: oldFile ?? newFile, line: raw.slice(1) });
        continue;
      }
      if (raw.startsWith('+') && plus > 0) {
        plus--;
        const line = raw.slice(1);
        added.push({ file: newFile, line, above: previous });
        previous = line;
        continue;
      }
      if (raw.startsWith('\\')) continue; // "\ No newline at end of file"
    }
    if (raw.startsWith('diff --git ')) { oldFile = newFile = null; previous = ''; continue; }
    if (raw.startsWith('--- ')) { oldFile = raw === '--- /dev/null' ? null : raw.slice(6); if (oldFile) files.add(oldFile); continue; }
    if (raw.startsWith('+++ ')) { newFile = raw === '+++ /dev/null' ? null : raw.slice(6); if (newFile) files.add(newFile); continue; }
    const hunk = /^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/.exec(raw);
    if (hunk) {
      minus = hunk[1] === undefined ? 1 : Number(hunk[1]);
      plus = hunk[2] === undefined ? 1 : Number(hunk[2]);
      previous = '';
    }
  }
  return { added, removed, files: [...files] };
}

const allowed = (id, ...lines) => lines.some(l => { const m = ALLOW.exec(l ?? ''); return m && m[1] === id; });
const trailerAllows = (id, messages) => messages.some(m => new RegExp(`^Rules-Allow:\\s*${id}\\s+\\S`, 'mi').test(m));

/** Check a parsed change. Returns findings: {rule, file, line?, text?, why}. */
export function check({ added, removed, files }, messages = []) {
  const findings = [];
  for (const { file, line, above } of added) {
    if (SELF.test(file)) continue;
    for (const rule of LINE_RULES) {
      if (rule.files(file) && rule.match(line) && !allowed(rule.id, line, above) && !trailerAllows(rule.id, messages)) {
        findings.push({ rule: rule.id, level: rule.level ?? 'error', file, text: line.trim(), why: rule.why });
      }
    }
  }
  if (!trailerAllows('guard-removed', messages)) {
    const kept = new Set(added.map(a => `${a.file}\n${a.line.trim()}`));
    for (const { file, line } of removed) {
      // A guard that moved or was reformatted on the same file is still there.
      if (file && BOUNDARY.test(file) && GUARDS.test(line) && !kept.has(`${file}\n${line.trim()}`) &&
          !added.some(a => a.file === file && GUARDS.exec(a.line)?.[0] === GUARDS.exec(line)?.[0])) {
        findings.push({ rule: 'guard-removed', level: 'warn', file, text: line.trim(),
          why: 'A line holding a trust-boundary guard was removed and not re-added in this file. If the guard moved or is no longer needed, say so with a `Rules-Allow: guard-removed <reason>` trailer.' });
      }
    }
  }
  for (const rule of CHANGE_RULES) {
    if (rule.applies(files, added) && !rule.satisfied(files, added) && !trailerAllows(rule.id, messages)) {
      findings.push({ rule: rule.id, level: rule.level ?? 'error', file: '(change)', why: rule.why });
    }
  }
  return findings;
}

/** Bundled widget files whose names differ only in case: a Mac would keep one. */
export function caseCollisions(paths) {
  const seen = new Map(), out = [];
  for (const p of paths) {
    const key = p.toLowerCase();
    if (seen.has(key) && seen.get(key) !== p) out.push([seen.get(key), p]);
    else seen.set(key, p);
  }
  return out;
}

function git(...args) {
  return execFileSync('git', args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
}

function main(argv) {
  const at = name => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : undefined; };
  let diff, messages = [];
  if (argv.includes('--staged')) {
    diff = git('diff', '--cached', '-U0', '--no-color', '--no-ext-diff', '-M');
    const file = at('--message');
    if (file) messages = [readFileSync(file, 'utf8')];
  } else if (at('--base')) {
    const base = git('merge-base', at('--base'), 'HEAD').trim();
    diff = git('diff', '-U0', '--no-color', '--no-ext-diff', '-M', `${base}...HEAD`);
    messages = git('log', '--format=%B%x00', `${base}..HEAD`).split('\0');
  } else {
    console.error('Usage: check-rules.mjs --staged [--message <file>] | --base <ref>');
    return 2;
  }
  const findings = check(parseDiff(diff), messages);
  for (const [a, b] of caseCollisions(git('ls-files', 'widgets').split('\n').filter(Boolean))) {
    findings.push({ rule: 'case-collision', file: b, text: `${a} / ${b}`, why: 'Two files differ only in capitals; a Mac keeps only one.' });
  }
  const errors = findings.filter(f => f.level !== 'warn'), warnings = findings.filter(f => f.level === 'warn');
  const show = (mark, f) => console.error(`${mark} [${f.rule}] ${f.file}${f.text ? `\n    ${f.text.slice(0, 160)}` : ''}\n    ${f.why}\n`);
  // In GitHub Actions, findings also appear on the pull request's diff.
  if (process.env.GITHUB_ACTIONS) {
    const clean = s => String(s).replace(/%/g, '%25').replace(/\r/g, '%0D').replace(/\n/g, '%0A');
    for (const f of findings) {
      const prop = s => clean(s).replace(/,/g, '%2C').replace(/:/g, '%3A');
      const params = [f.file.startsWith('(') ? null : `file=${prop(f.file)}`, `title=${prop(f.rule)}`].filter(Boolean).join(',');
      console.log(`::${f.level === 'warn' ? 'warning' : 'error'} ${params}::${clean(f.why)}`);
    }
  }
  for (const f of warnings) show('⚠', f);
  if (!errors.length) {
    console.log(`Rules check: nothing to fix${warnings.length ? ` (${warnings.length} to look at above)` : ''}.`);
    return 0;
  }
  console.error(`Rules check: ${errors.length} to fix (AGENTS.md → Rules for widgets, plugins and the host).\n`);
  for (const f of errors) show('✖', f);
  console.error('A line can opt out with `// rules-allow: <rule> <reason>` on it or the line above.');
  return 1;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) process.exitCode = main(process.argv.slice(2));
