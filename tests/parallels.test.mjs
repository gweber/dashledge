import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

const fixture = name => readFile(new URL('./fixtures/parallels/' + name, import.meta.url), 'utf8');
const prlctl = await import('../widgets/packages/parallels/collector/prlctl.mjs');

const WIN = '11111111-1111-4111-8111-111111111111', MAC = '22222222-2222-4222-8222-222222222222';

test('prlctl is found in the app bundle first, and missing when neither copy exists', async () => {
  const [app, linked] = prlctl.CANDIDATES;
  assert.match(app, /^\/Applications\/Parallels Desktop\.app\/Contents\/MacOS\/prlctl$/);
  assert.equal(await prlctl.findPrlctl(prlctl.CANDIDATES, async path => path === linked), linked);
  assert.equal(await prlctl.findPrlctl(prlctl.CANDIDATES, async () => true), app);
  assert.equal(await prlctl.findPrlctl(prlctl.CANDIDATES, async () => false), null);
});

test('the VM list keeps the UUID, name, state and guest IP', async () => {
  const vms = prlctl.parseList(await fixture('list.json'));
  assert.deepEqual(vms, [
    {uuid: WIN, name: 'Windows 11', status: 'suspended', ip: null},
    {uuid: MAC, name: 'Ember CI Mac', status: 'suspended', ip: null},
  ]);
  const running = prlctl.parseList(JSON.stringify([{uuid: '{' + WIN.toUpperCase() + '}', status: 'running', ip_configured: '192.0.2.42', name: '-rf\u0007 Lab'},
    {uuid: 'not-a-uuid', status: 'running', name: 'x'}, {uuid: MAC, status: 'weird', ip_configured: '-', name: ''}]));
  assert.deepEqual(running, [
    {uuid: WIN, name: '-rf Lab', status: 'running', ip: '192.0.2.42'},
    {uuid: MAC, name: 'Virtual machine', status: 'unknown', ip: null},
  ]);
  assert.deepEqual(prlctl.parseList(''), []);
  assert.throws(() => prlctl.parseList('<html>'), {code: 'parse'});
});

test('VM config keeps what the view shows and nothing that identifies the Mac', async () => {
  const win = prlctl.parseInfo(await fixture('info-11111111.json'));
  assert.deepEqual(prlctl.forView(win), {
    uuid: WIN, name: 'Windows 11', status: 'suspended', os: 'Windows 11', kind: 'pvm', cpus: 4, memoryMB: 8192, diskMB: 262144,
    network: 'bridged', tools: {state: 'outdated', version: '27.0.3'},
    startup: {autostart: false, onWindowClose: 'suspend', pauseIdle: true}, security: {encrypted: false, tpm: true},
  });
  assert.match(win.home, /Windows 11\.pvm\/$/, 'host.mjs needs the bundle path');
  const mac = prlctl.parseInfo(await fixture('info-22222222.json'));
  assert.equal(mac.kind, 'macvm');
  assert.equal(mac.os, 'macOS');
  assert.equal(mac.memoryMB, 32768);
  assert.equal(mac.network, 'shared');
  assert.deepEqual(mac.tools, {state: 'installed', version: '27.1.0'});
  const shown = JSON.stringify([prlctl.forView(win), prlctl.forView(mac)]);
  for (const secret of ['/Users/', '001C42', 'Shared', 'SMBIOS', 'config.pvs']) assert.ok(!shown.includes(secret), secret);
});

test('snapshots: empty output is none, and odd entries are dropped', () => {
  assert.deepEqual(prlctl.parseSnapshots(''), []);
  assert.deepEqual(prlctl.parseSnapshots('\n'), []);
  const id = '33333333-3333-4333-8333-333333333333', child = '44444444-4444-4444-8444-444444444444';
  assert.deepEqual(prlctl.parseSnapshots(JSON.stringify({
    ['{' + id + '}']: {name: 'Clean install', date: '2026-10-02 14:10:00', current: false, parent: ''},
    ['{' + child + '}']: {name: 'Before update', date: '2026-11-18 09:42:00', current: true, parent: '{' + id + '}'},
    '--kill': {name: 'nope'},
  })), [
    {id, name: 'Clean install', date: '2026-10-02 14:10:00', current: false, parent: null},
    {id: child, name: 'Before update', date: '2026-11-18 09:42:00', current: true, parent: id},
  ]);
});

test('the version comes from prlctl --version', () => {
  assert.equal(prlctl.parseVersion('prlctl version 27.1.0 (58756)\n'), '27.1.0');
  assert.equal(prlctl.parseVersion('garbage'), '');
});

test('reading Parallels: missing CLI, a full read, cached config and fixed-text errors', async () => {
  assert.deepEqual(await prlctl.readParallels({bin: null}), {state: 'missing', version: '', vms: []});
  const list = await fixture('list.json'), infos = {[WIN]: await fixture('info-11111111.json'), [MAC]: await fixture('info-22222222.json')};
  const seen = [];
  const exec = async args => {
    seen.push(args.join(' '));
    if (args[0] === '--version') return 'prlctl version 27.1.0 (58756)';
    if (args[0] === 'list' && args[1] === '-a') return list;
    if (args[0] === 'list' && args[1] === '-i') return infos[args[2]];
    throw new Error('unexpected ' + args);
  };
  const infoCache = new Map();
  const first = await prlctl.readParallels({exec, infoCache, bin: 'prlctl'});
  assert.equal(first.state, 'ready');
  assert.equal(first.version, '27.1.0');
  assert.deepEqual(first.vms.map(vm => [vm.name, vm.status, vm.kind, vm.cpus]), [['Windows 11', 'suspended', 'pvm', 4], ['Ember CI Mac', 'suspended', 'macvm', 4]]);
  const reads = seen.filter(s => s.startsWith('list -i')).length;
  await prlctl.readParallels({exec, infoCache, bin: 'prlctl'});
  assert.equal(seen.filter(s => s.startsWith('list -i')).length, reads, 'config is cached while the state holds');

  // A failed child reports fixed text, with prlctl's own words kept only in `detail`.
  const failing = (error, stdout = '', stderr = '') => (bin, args, options, done) => { setImmediate(() => done(error, stdout, stderr)); return {kill() {}}; };
  await assert.rejects(prlctl.run('prlctl', ['list'], {spawn: failing(Object.assign(new Error('x'), {code: 1}), '', 'Failed to get VM config: /Users/me/secret')}),
    error => error.message === 'Parallels refused the request' && error.detail.includes('Failed'));
  await assert.rejects(prlctl.run('prlctl', ['list'], {spawn: failing(Object.assign(new Error('x'), {killed: true, signal: 'SIGKILL'}))}),
    {message: 'Parallels didn’t answer in time', code: 'timeout'});
  assert.equal(await prlctl.run('prlctl', ['list'], {spawn: failing(null, 'ok')}), 'ok');
});

test('prlctl runs from an argument list with a timeout and a clean environment', async () => {
  let call;
  const spawn = (bin, args, options, done) => { call = {bin, args, options}; setImmediate(() => done(null, '')); return {kill() {}}; };
  await prlctl.run('/Applications/Parallels Desktop.app/Contents/MacOS/prlctl', ['list', '-i', WIN, '--json'], {spawn, timeout: 3000});
  assert.deepEqual(call.args, ['list', '-i', WIN, '--json']);
  assert.equal(call.options.timeout, 3000);
  assert.equal(call.options.killSignal, 'SIGKILL');
  assert.equal(call.options.shell, undefined);
  assert.deepEqual(Object.keys(call.options.env), ['PATH', 'LANG']);
});

const host = await import('../widgets/packages/parallels/collector/host.mjs');
const shots = await import('../widgets/packages/parallels/collector/shots.mjs');

test('ps times and rows parse, including days and fractions', async () => {
  assert.equal(host.seconds('00:36'), 36);
  assert.equal(host.seconds('4:16.83'), 256.83);
  assert.equal(host.seconds('01-02:03:04'), 93784);
  assert.equal(host.seconds('junk'), null);
  const rows = host.parsePs(await fixture('ps.txt'));
  assert.equal(rows.length, 6);
  assert.deepEqual(rows[2].pid, 64882);
  assert.equal(rows[2].rssKB, 10125728);
  assert.equal(host.macvmBundle('p65320\nn/System/Library/x\nn/Users/user/Parallels/Ember CI Mac.macvm/aux.bin\n'), '/Users/user/Parallels/Ember CI Mac.macvm/');
  assert.equal(host.macvmBundle('n/tmp/x'), null);
});

test('host readings: each VM’s process, CPU from time deltas over its vCPUs, and a bounded history', async () => {
  const ps = await fixture('ps.txt');
  let clock = 1_000_000, sample = ps;
  const calls = [];
  const exec = async (bin, args) => {
    calls.push([bin, ...args].join(' '));
    if (bin === '/bin/ps') return sample;
    if (bin === '/usr/sbin/lsof') return args[1] === '65320' ? 'p65320\nn/Users/user/Parallels/Ember CI Mac.macvm/harddisk.hdd\n' : '';
    if (bin === '/usr/bin/du') return '54525952\t/Users/user/Parallels/Ember CI Mac.macvm/\n';
    throw new Error(bin);
  };
  const h = host.createHost({exec, now: () => clock, cores: 16, totalMem: 64 * 2 ** 30});
  const vms = [
    {uuid: WIN, status: 'running', cpus: 4, kind: 'pvm', home: '/Users/user/Parallels/Windows 11.pvm/'},
    {uuid: MAC, status: 'running', cpus: 4, kind: 'macvm', home: '/Users/user/Parallels/Ember CI Mac.macvm/'},
  ];
  const first = await h.sample(vms);
  assert.equal(first.get(WIN).cpu, null, 'CPU needs two samples');
  assert.equal(first.get(WIN).memoryBytes, 10125728 * 1024);
  assert.equal(first.get(WIN).upSeconds, 36);
  assert.equal(first.get(MAC).memoryBytes, 7221392 * 1024, 'the Apple VM process, not prl_macvm_app');

  // 5 s later Windows used 15.81 s of CPU: 3.16 cores of 4 → 79%.
  clock += 5000;
  sample = ps.replace('4:16.83', '4:32.64');
  const second = await h.sample(vms);
  assert.equal(Math.round(second.get(WIN).cpu), 79);
  assert.equal(second.get(MAC).cpu, 0);
  assert.equal(calls.filter(c => c.startsWith('/usr/sbin/lsof')).length, 1, 'lsof once per process');
  const point = h.history.at(-1);
  assert.equal(Math.round(point.cpu), 20, '3.16 of 16 cores');
  assert.ok(point.memory > 20 && point.memory < 30);

  // Nothing running: no ps call, and history keeps only the last 10 minutes.
  const before = calls.length;
  clock += host.HISTORY_MS + 1;
  await h.sample(vms.map(vm => ({...vm, status: 'suspended'})));
  assert.equal(calls.length, before);
  assert.equal(h.history.length, 1);
  assert.equal(h.history[0].cpu, 0);

  assert.equal(await h.diskUsed(vms[1]), 54525952 * 1024);
  await h.diskUsed(vms[1]);
  assert.equal(calls.filter(c => c.startsWith('/usr/bin/du')).length, 1, 'disk usage is cached');
});

test('screenshots: capture, shrink, rename, replace the old one, and pause after failures', async () => {
  let clock = 0, failCapture = false;
  const calls = [], removed = [], moved = [];
  const exec = async (bin, args) => { calls.push([bin, ...args]); if (failCapture && args[0] === 'capture') throw new Error('no'); return ''; };
  const s = shots.createShots({directory: '/feed', prlctl: '/p/prlctl', exec, now: () => clock,
    remove: async path => { removed.push(path); }, move: async (from, to) => { moved.push([from, to]); }, makeDir: async () => {}});
  assert.equal(await s.capture('--kill'), null);
  assert.equal(calls.length, 0, 'only UUIDs reach prlctl');

  const first = await s.capture(WIN);
  assert.equal(first, WIN + '-1.jpg');
  assert.deepEqual(calls[0], ['/p/prlctl', 'capture', WIN, '--file', '/feed/shots/' + WIN + '.png']);
  assert.deepEqual(calls[1].slice(0, 7), ['/usr/bin/sips', '-s', 'format', 'jpeg', '-s', 'formatOptions', '70']);
  assert.deepEqual(moved.at(-1), ['/feed/shots/' + WIN + '-1.jpg.tmp', '/feed/shots/' + WIN + '-1.jpg']);
  assert.deepEqual(s.shotFor(WIN), {src: 'shots/' + WIN + '-1.jpg', at: 0});

  await s.capture(WIN);
  assert.ok(removed.includes('/feed/shots/' + WIN + '-1.jpg'), 'the previous shot is deleted');
  assert.equal(s.shotFor(WIN).src, 'shots/' + WIN + '-2.jpg');

  failCapture = true;
  for (let i = 0; i < 3; i++) assert.equal(await s.capture(WIN), WIN + '-2.jpg', 'a failure keeps the last good shot');
  const tries = calls.length;
  await s.capture(WIN);
  assert.equal(calls.length, tries, 'paused after three failures');
  clock += 5 * 60 * 1000 + 1;
  await s.capture(WIN);
  assert.ok(calls.length > tries, 'tried again after five minutes');

  await s.prune(new Set());
  assert.equal(s.shotFor(WIN), null);
  assert.ok(removed.includes('/feed/shots/' + WIN + '-2.jpg'));
});

const png = await import('../widgets/packages/parallels/collector/png.mjs');
const {deflateSync, crc32} = await import('node:zlib');

// A PNG of `width`×`height` whose pixels come from paint(x, y) → [r, g, b], each row
// written with `filters[y % filters.length]` so every PNG filter type gets decoded.
function makePng(width, height, paint, {channels = 3, filters = [0], color = channels === 4 ? 6 : 2} = {}) {
  const rows = [];
  let previous = Buffer.alloc(width * channels);
  for (let y = 0; y < height; y++) {
    const line = Buffer.alloc(width * channels);
    for (let x = 0; x < width; x++) {
      const [r, g, b] = paint(x, y);
      line.set(channels === 4 ? [r, g, b, 255] : [r, g, b], x * channels);
    }
    const filter = filters[y % filters.length], out = Buffer.alloc(line.length);
    for (let i = 0; i < line.length; i++) {
      const left = i >= channels ? line[i - channels] : 0, up = previous[i], corner = i >= channels ? previous[i - channels] : 0;
      const p = left + up - corner, pa = Math.abs(p - left), pb = Math.abs(p - up), pc = Math.abs(p - corner);
      const predict = [0, left, up, (left + up) >> 1, pa <= pb && pa <= pc ? left : pb <= pc ? up : corner][filter];
      out[i] = (line[i] - predict) & 255;
    }
    rows.push(Buffer.from([filter]), out);
    previous = line;
  }
  const chunk = (type, body) => {
    const head = Buffer.alloc(8);
    head.writeUInt32BE(body.length, 0);
    head.write(type, 4, 'latin1');
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(Buffer.concat([Buffer.from(type, 'latin1'), body])), 0);
    return Buffer.concat([head, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr.set([8, color, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(Buffer.concat(rows))), chunk('IEND', Buffer.alloc(0))]);
}
// A pillarboxed guest: black bars left and right of a 40×30 picture at x 20.
const PILLARBOX = (x, y) => x >= 20 && x < 60 ? [100 + (x % 7) * 20, 60 + y, 200] : [0, 0, 0];

test('png: decodes RGB and RGBA through every filter type', () => {
  for (const channels of [3, 4]) {
    const image = png.decodePng(makePng(80, 30, PILLARBOX, {channels, filters: [0, 1, 2, 3, 4]}));
    assert.deepEqual([image.width, image.height, image.channels], [80, 30, channels]);
    for (const [x, y] of [[0, 0], [25, 3], [41, 17], [59, 29], [79, 12]])
      assert.deepEqual([...image.rows[y].subarray(x * channels, x * channels + 3)], PILLARBOX(x, y), `pixel ${x},${y}`);
  }
  assert.deepEqual(png.pngSize(makePng(80, 30, PILLARBOX)), {width: 80, height: 30});
});

test('png: refuses what prlctl capture doesn’t write', () => {
  assert.equal(png.decodePng(Buffer.from('not a png')), null);
  assert.equal(png.decodePng(null), null);
  assert.equal(png.decodePng(makePng(4, 4, () => [9, 9, 9], {color: 0})), null, 'greyscale');
  const broken = makePng(4, 4, () => [200, 0, 0]);
  assert.equal(png.decodePng(broken.subarray(0, broken.length - 20)), null, 'cut short');
  assert.equal(png.pngSize(Buffer.from('nope')), null);
});

test('png: content bounds find the picture inside black bars, and only when bars are worth a crop', () => {
  assert.deepEqual(png.contentBounds(makePng(80, 30, PILLARBOX, {filters: [4, 1]})), {x: 20, y: 0, width: 40, height: 30});
  const letterbox = (x, y) => y >= 10 && y < 40 ? [30, 30, 30] : [0, 0, 0];
  assert.deepEqual(png.contentBounds(makePng(60, 50, letterbox)), {x: 0, y: 10, width: 60, height: 30});
  assert.equal(png.contentBounds(makePng(60, 40, () => [120, 80, 40])), null, 'no bars');
  assert.equal(png.contentBounds(makePng(60, 40, (x) => x < 4 ? [0, 0, 0] : [120, 80, 40])), null, 'a thin dark edge stays');
  assert.equal(png.contentBounds(makePng(60, 40, () => [0, 0, 0])), null, 'all black (a sleeping display)');
  assert.equal(png.contentBounds(makePng(60, 40, () => [8, 8, 8])), null, 'near-black counts as black');
});

test('screenshots: crop black bars before shrinking, and never enlarge', async () => {
  const calls = [];
  let capture = makePng(80, 30, PILLARBOX);
  const s = shots.createShots({directory: '/feed', prlctl: '/p/prlctl', exec: async (bin, args) => { calls.push([bin, ...args]); return ''; },
    read: async () => capture, remove: async () => {}, move: async () => {}, makeDir: async () => {}});
  await s.capture(WIN);
  const full = '/feed/shots/' + WIN + '.png', crop = '/feed/shots/' + WIN + '.crop.png';
  assert.deepEqual(calls[1], ['/usr/bin/sips', '--cropOffset', '0', '20', '-c', '30', '40', full, '--out', crop]);
  assert.deepEqual(calls[2].slice(7), ['-Z', '40', crop, '--out', '/feed/shots/' + WIN + '-1.jpg.tmp'], 'the crop, at its own size');

  calls.length = 0;
  capture = makePng(80, 30, () => [120, 80, 40]);
  await s.capture(WIN);
  assert.equal(calls.length, 2, 'no bars, no crop');
  assert.deepEqual(calls[1].slice(7, 10), ['-Z', '80', full]);

  calls.length = 0;
  capture = null;
  await s.capture(WIN);
  assert.deepEqual(calls[1].slice(7, 10), ['-Z', String(shots.SHOT_WIDTH), full], 'unreadable: shrink to the cap, uncropped');
});

const actions = await import('../widgets/packages/parallels/collector/actions.mjs');

function actionRig({fail = null} = {}) {
  let clock = 0, vms = [
    {uuid: WIN, name: 'Windows 11', status: 'running'},
    {uuid: MAC, name: 'Ember CI Mac', status: 'suspended'},
  ];
  const runs = [], snaps = {[WIN]: [{id: '33333333-3333-4333-8333-333333333333', name: 'Clean'}], [MAC]: [{id: '44444444-4444-4444-8444-444444444444', name: 'Other'}]};
  const a = actions.createActions({
    exec: async (args, options) => { runs.push({args, options}); if (fail) throw Object.assign(new Error('x'), {code: fail}); return ''; },
    listing: () => vms, snapshots: async uuid => snaps[uuid] || [], now: () => clock,
  });
  return {a, runs, set: next => { vms = next; }, tick: ms => { clock += ms; }};
}

test('power actions map to fixed argv and settle when the VM gets there', async () => {
  const {a, runs, set, tick} = actionRig();
  await a.power({vm: WIN, action: 'suspend'});
  assert.deepEqual(runs.at(-1).args, ['suspend', WIN]);
  assert.equal(a.stateFor(WIN).pending.label, 'Suspending…');
  await assert.rejects(a.power({vm: WIN, action: 'pause'}), {message: 'Wait for the current action to finish'});
  set([{uuid: WIN, name: 'Windows 11', status: 'suspended'}, {uuid: MAC, name: 'Ember CI Mac', status: 'suspended'}]);
  a.settle([{uuid: WIN, status: 'suspended'}, {uuid: MAC, status: 'suspended'}]);
  assert.equal(a.stateFor(WIN).pending, null);

  await a.power({vm: MAC, action: 'resume'});
  assert.deepEqual(runs.at(-1).args, ['resume', MAC]);
  tick(actions.SETTLE_MS + 1);
  a.settle([{uuid: WIN, name: 'Windows 11', status: 'suspended'}, {uuid: MAC, name: 'Ember CI Mac', status: 'resuming'}]);
  assert.deepEqual(a.stateFor(MAC), {pending: null, error: {action: 'resume', message: 'Ember CI Mac didn’t resume in 90 seconds', at: actions.SETTLE_MS + 1}});

  set([{uuid: WIN, name: 'Windows 11', status: 'running'}]);
  await a.power({vm: WIN, action: 'shutdown'});
  assert.deepEqual(runs.at(-1).args, ['stop', WIN, '--acpi']);
  a.settle([{uuid: WIN, status: 'stopped'}]);
  await a.power({vm: WIN.toUpperCase(), action: 'force-stop'}).catch(() => {});
  assert.deepEqual(runs.at(-1).args, ['stop', WIN, '--kill'], 'the listing’s own UUID is passed, not the request’s');
});

test('power and snapshot requests are refused before prlctl runs', async () => {
  const {a, runs} = actionRig();
  const refused = [
    [a.power({vm: WIN, action: 'delete-everything'}), 'Unknown action'],
    [a.power({vm: WIN, action: '__proto__'}), 'Unknown action'],
    [a.power({vm: '--kill', action: 'suspend'}), 'Choose a virtual machine'],
    [a.power({vm: 'Windows 11', action: 'suspend'}), 'Choose a virtual machine'],
    [a.power({vm: '55555555-5555-4555-8555-555555555555', action: 'suspend'}), 'That virtual machine is gone'],
    [a.power({vm: MAC, action: 'suspend'}), 'Ember CI Mac can’t suspend while it’s suspended'],
    [a.power({vm: WIN, action: 'start'}), 'Windows 11 can’t start while it’s running'],
    [a.snapshot({vm: WIN, action: 'take', name: '--kill'}), 'Name the snapshot in up to 64 characters'],
    [a.snapshot({vm: WIN, action: 'take', name: 'a\nb'}), 'Name the snapshot in up to 64 characters'],
    [a.snapshot({vm: WIN, action: 'take', name: 'x'.repeat(65)}), 'Name the snapshot in up to 64 characters'],
    [a.snapshot({vm: WIN, action: 'switch', id: '--children'}), 'Choose a snapshot'],
    [a.snapshot({vm: WIN, action: 'delete', id: '44444444-4444-4444-8444-444444444444'}), 'That snapshot is gone'],
    [a.snapshot({vm: WIN, action: 'rename', id: '33333333-3333-4333-8333-333333333333'}), 'Unknown action'],
  ];
  for (const [promise, message] of refused) await assert.rejects(promise, {message});
  assert.equal(runs.length, 0);

  await a.snapshot({vm: WIN, action: 'take', name: '  Before update  '});
  assert.deepEqual(runs.at(-1).args, ['snapshot', WIN, '--name', 'Before update']);
  await a.snapshot({vm: WIN, action: 'switch', id: '{33333333-3333-4333-8333-333333333333}'});
  assert.deepEqual(runs.at(-1).args, ['snapshot-switch', WIN, '--id', '33333333-3333-4333-8333-333333333333']);
  await a.snapshot({vm: WIN, action: 'delete', id: '33333333-3333-4333-8333-333333333333'});
  assert.deepEqual(runs.at(-1).args, ['snapshot-delete', WIN, '--id', '33333333-3333-4333-8333-333333333333']);
  assert.equal(a.stateFor(WIN).pending, null, 'snapshot actions end with their command');
});

test('a failed action leaves fixed text for the view', async () => {
  const {a} = actionRig({fail: 'timeout'});
  await a.power({vm: WIN, action: 'restart'});
  assert.deepEqual(a.stateFor(WIN), {pending: null, error: {action: 'restart', message: 'Parallels didn’t answer in time', at: 0}});
  a.dismiss(WIN);
  assert.equal(a.stateFor(WIN).error, null);
  const other = actionRig({fail: 'failed'});
  await other.a.snapshot({vm: WIN, action: 'take', name: 'x'});
  assert.equal(other.a.stateFor(WIN).error.message, 'Parallels refused the request');
});

const collect = await import('../widgets/packages/parallels/collector/collect.mjs');

function feedRig({find = async () => '/p/prlctl'} = {}) {
  let clock = 1000, statuses = {[WIN]: 'running', [MAC]: 'suspended'};
  const written = [], runs = [];
  const infos = {};
  const run = async (bin, args) => {
    runs.push([bin, ...args]);
    if (args[0] === '--version') return 'prlctl version 27.1.0 (58756)';
    if (args[0] === 'list' && args[1] === '-a') return JSON.stringify(Object.entries(statuses).map(([uuid, status]) =>
      ({uuid, status, ip_configured: status === 'running' ? '192.0.2.42' : '-', name: uuid === WIN ? 'Windows 11' : 'Ember CI Mac'})));
    if (args[0] === 'list' && args[1] === '-i') return infos[args[2]];
    if (args[0] === 'snapshot-list') return '';
    return '';
  };
  const host = {sample: async () => new Map([[WIN, {cpu: 18, memoryBytes: 6e9, upSeconds: 36}]]), diskUsed: async () => 1e9, history: [{at: 1, cpu: 5, memory: 9}], macMemory: 64e9};
  const shot = {captured: [], async capture(uuid) { this.captured.push(uuid); }, async prune() {}, shotFor: uuid => ({src: 'shots/' + uuid + '-1.jpg', at: 1})};
  const feed = collect.createFeed({directory: '/feed', find, run, host, makeShots: () => shot, now: () => clock,
    write: async (file, text) => written.push([file, text])});
  return {feed, written, runs, shot, infos, set: next => { statuses = next; }, tick: ms => { clock += ms; },
    last: () => JSON.parse(/^window\.parallelsSample\?\.\((.*)\);\n$/s.exec(written.at(-1)[1])[1])};
}

test('the feed writes one snapshot with VMs, readings, screenshots and action state', async () => {
  const rig = feedRig();
  rig.infos[WIN] = await fixture('info-11111111.json');
  rig.infos[MAC] = await fixture('info-22222222.json');
  await rig.feed.tick();
  assert.equal(rig.written.at(-1)[0], '/feed/snapshot.js');
  const data = rig.last();
  assert.equal(data.state, 'ready');
  assert.equal(data.version, '27.1.0');
  assert.equal(data.macMemoryBytes, 64e9);
  const [win, mac] = data.vms;
  assert.deepEqual([win.name, win.status, win.ip, win.cpu, win.upSeconds, win.shot.src], ['Windows 11', 'running', '192.0.2.42', 18, 36, 'shots/' + WIN + '-1.jpg']);
  assert.deepEqual([mac.status, mac.cpu, mac.shot, mac.snapshots], ['suspended', null, null, []]);
  assert.deepEqual(rig.shot.captured, [WIN], 'only running VMs are captured');
  assert.ok(!JSON.stringify(data).includes('/Users/'), 'no home paths reach the view');
});

test('commands: a power action runs, shows as pending and paces reads at 2 s; refusals land on the card', async () => {
  const rig = feedRig();
  await rig.feed.tick();
  await rig.feed.command('power', {vm: WIN, action: 'suspend'});
  assert.deepEqual(rig.runs.find(r => r[1] === 'suspend'), ['/p/prlctl', 'suspend', WIN]);
  assert.equal(collect.pace(rig.feed.actions.busy()), collect.BUSY_MS);
  await rig.feed.tick();
  assert.equal(rig.last().vms[0].pending.label, 'Suspending…');
  rig.set({[WIN]: 'suspended', [MAC]: 'suspended'});
  await rig.feed.tick();
  assert.equal(rig.last().vms[0].pending, null);
  assert.equal(collect.pace(rig.feed.actions.busy()), collect.IDLE_MS);

  await rig.feed.command('power', {vm: MAC, action: 'suspend'});
  await rig.feed.tick();
  assert.equal(rig.last().vms[1].notice.message, 'Ember CI Mac can’t suspend while it’s suspended');
  await rig.feed.command('power', {vm: '--kill', action: 'suspend'});
  await rig.feed.command('format-disk', {vm: WIN});
  assert.equal(rig.runs.filter(r => !['--version', 'list', 'snapshot-list'].includes(r[1])).length, 1, 'only the one valid action ran');
  rig.feed.stop();
});

test('without prlctl the feed says so, and looks again every minute or on refresh', async () => {
  let installed = false, looks = 0;
  const rig = feedRig({find: async () => { looks++; return installed ? '/p/prlctl' : null; }});
  await rig.feed.tick();
  assert.deepEqual([rig.last().state, rig.last().vms], ['missing', []]);
  await rig.feed.tick();
  assert.equal(looks, 1, 'not again within a minute');
  installed = true;
  await rig.feed.command('refresh');
  await rig.feed.tick();
  assert.equal(looks, 2);
  assert.equal(rig.last().state, 'ready');
  rig.feed.stop();
});

test('a broken prlctl read reports fixed text', async () => {
  const feed = collect.createFeed({directory: '/feed', find: async () => '/p/prlctl', run: async () => { throw new Error('boom /Users/me'); },
    host: {sample: async () => new Map(), diskUsed: async () => null, history: [], macMemory: 1}, makeShots: () => null,
    write: async (file, text) => { feed.text = text; }});
  await feed.tick();
  const data = JSON.parse(/\((.*)\);/s.exec(feed.text)[1]);
  assert.deepEqual([data.state, data.message], ['error', 'Campo-Deck couldn’t read Parallels']);
  feed.stop();
});

test('the collector stops its children when it exits and only starts when run directly', async () => {
  const source = await readFile(new URL('../widgets/packages/parallels/collector/collect.mjs', import.meta.url), 'utf8');
  assert.match(source, /process\.on\('exit', stopChildren\)/);
  assert.match(source, /import\.meta\.url === pathToFileURL\(process\.argv\[1\]\)\.href/);
  for (const file of ['prlctl.mjs', 'host.mjs', 'shots.mjs', 'actions.mjs', 'collect.mjs']) {
    const text = await readFile(new URL('../widgets/packages/parallels/collector/' + file, import.meta.url), 'utf8');
    assert.doesNotMatch(text, /\bexec\(\s*['"`]|execSync|spawnSync|shell:\s*true/, file + ' starts processes from argument lists only');
  }
});

test('the manifest: native view, no page of its own, touch-gated power and snapshot commands', async () => {
  const manifest = JSON.parse(await readFile(new URL('../widgets/packages/parallels/widget.json', import.meta.url), 'utf8'));
  assert.equal(manifest.view.viewport, 'native');
  assert.equal(manifest.page, false, 'a fresh layout gets no Parallels page for people without Parallels');
  assert.deepEqual(manifest.collector.outputs, ['snapshot.js', 'shots/*.jpg']);
  assert.deepEqual(manifest.collector.commands, ['power', 'snapshot', 'take-snapshot', 'refresh']);
  assert.deepEqual(manifest.collector.touchCommands, ['power', 'snapshot']);
  assert.equal(manifest.sources, undefined, 'it reads this Mac, with no connection');
  assert.deepEqual(manifest.settings.map(s => [s.id, s.type, s.dynamic ?? false]), [['vms', 'multi', true], ['screenshots', 'toggle', false]]);
});

import vm from 'node:vm';
const viewFile = name => readFile(new URL('../widgets/packages/parallels/view/' + name, import.meta.url), 'utf8');
vm.runInThisContext(await viewFile('model.js'));
const model = globalThis.parallelsModel;

test('layouts follow the reference-canvas size of each placement', () => {
  const cases = [[1920, 540, 'full'], [2560, 720, 'full', 4 / 3], [1280, 540, 'featured'], [960, 540, 'half'], [640, 540, 'column'],
    [384, 540, 'narrow'], [640, 270, 'rows'], [540, 384, 'rows'], [1920, 270, 'rows']];
  for (const [w, h, expected, scale = 1] of cases) assert.equal(model.layoutFor(w, h, scale), expected, `${w}×${h}`);
});

test('status chips and the primary action follow state, and a running action wins', () => {
  assert.deepEqual(model.status({status: 'running'}), {label: 'Running', tone: 'run'});
  assert.deepEqual(model.status({status: 'suspended'}), {label: 'Suspended', tone: 'sus'});
  assert.deepEqual(model.status({status: 'resuming'}), {label: 'Resuming…', tone: 'busy'});
  assert.deepEqual(model.status({status: 'running', pending: {label: 'Suspending…'}}), {label: 'Suspending…', tone: 'busy'});
  assert.deepEqual(model.status({status: 'weird'}), {label: 'Unknown', tone: 'off'});
  assert.deepEqual(model.primaryAction({status: 'running'}), {action: 'suspend', label: 'Suspend'});
  assert.deepEqual(model.primaryAction({status: 'suspended'}), {action: 'resume', label: 'Resume'});
  assert.deepEqual(model.primaryAction({status: 'stopped'}), {action: 'start', label: 'Start'});
  assert.equal(model.primaryAction({status: 'running', pending: {}}), null, 'nothing to tap while an action runs');
  assert.equal(model.primaryAction({status: 'starting'}), null);
  const power = model.powerActions({status: 'paused'});
  assert.deepEqual(power.filter(a => a.enabled).map(a => a.action), ['force-stop']);
  assert.ok(power.find(a => a.action === 'force-stop').danger);
});

test('destructive actions ask first, in words that name what is lost', () => {
  assert.deepEqual(['force-stop', 'switch', 'delete', 'suspend', 'take'].map(model.needsConfirm), [true, true, true, false, false]);
  const back = model.confirmation({name: 'Windows 11'}, 'switch', {name: 'Before update', date: '2026-11-18 09:42:00'});
  assert.equal(back.title, 'Go back to “Before update”?');
  assert.match(back.body, /Windows 11 returns to Nov 18 · 09:42/);
  assert.equal(back.snapshotFirst, true);
  assert.equal(model.confirmation({name: 'Windows 11'}, 'force-stop').confirm, 'Force stop');
  assert.equal(model.confirmation({name: 'x'}, 'suspend'), null);
});

test('numbers keep their units: bytes, percent, uptime and snapshot dates', () => {
  assert.equal(model.bytes(10125728 * 1024), '9.7 GB');
  assert.equal(model.bytes(8 * 2 ** 30), '8 GB');
  assert.equal(model.bytes(256 * 2 ** 30), '256 GB');
  assert.equal(model.bytes(null), '—');
  assert.equal(model.megabytes(32768), '32 GB');
  assert.equal(model.percent(78.6), '79%');
  assert.equal(model.percent(140), '100%');
  assert.equal(model.percent(null), '—');
  assert.deepEqual([model.uptime(586607), model.uptime(11520), model.uptime(720), model.uptime(30), model.uptime(null)],
    ['6 d 18 h', '3 h 12 min', '12 min', 'under 1 min', '']);
  assert.equal(model.snapshotDate('2026-10-02 14:10:00'), 'Oct 2 · 14:10');
  assert.equal(model.snapshotDate('nonsense'), '');
});

test('a placement shows the VMs it chose, and counts and options read the list', () => {
  const vms = [{uuid: WIN, name: 'Windows 11', os: 'Windows 11', status: 'running', cpus: 4, memoryMB: 8192, network: 'bridged'},
    {uuid: MAC, name: 'Ember CI Mac', os: 'macOS', status: 'suspended', cpus: 4, memoryMB: 32768, network: 'shared'}];
  assert.equal(model.visible(vms, ['*']).length, 2);
  assert.deepEqual(model.visible(vms, [MAC, 'gone']).map(v => v.name), ['Ember CI Mac']);
  assert.equal(model.visible(vms, []).length, 2);
  assert.deepEqual(model.counts(vms), {total: 2, running: 1, suspended: 1});
  assert.equal(model.heroLine(vms), 'of 2 VMs · 1 suspended');
  assert.equal(model.heroLine([vms[0]]), 'of 1 VM');
  assert.deepEqual(model.vmOptions(vms)[1], {value: MAC, label: 'Ember CI Mac', detail: 'macOS · Suspended'});
  assert.equal(model.facts(vms[0]), 'Windows 11 · 4 vCPU · 8 GB · bridged');
  assert.equal(model.toolsNote({tools: {state: 'outdated', version: '27.0.3'}}), 'Tools 27.0.3 · update');
  assert.equal(model.toolsNote({tools: {state: 'installed'}}), '');
  assert.equal(model.focusFor(vms, MAC), MAC);
  assert.equal(model.focusFor(vms, 'gone'), WIN, 'the first running VM');
  assert.equal(model.focusFor([], WIN), null);
  assert.equal(model.canSnapshot({snapshots: []}), true);
  assert.equal(model.canSnapshot({snapshots: null}), false);
});

test('the load chart maps 10 minutes of history onto its viewBox', () => {
  const history = [{at: 0, cpu: 0, memory: 50}, {at: 300000, cpu: 50, memory: 50}, {at: 600000, cpu: 100, memory: null}];
  assert.equal(model.chartPoints(history, 'cpu', 600, 140), '0,140 300,70 600,0');
  assert.equal(model.chartPoints(history, 'memory', 600, 140), '0,70 300,70');
  assert.equal(model.chartPoints([], 'cpu', 600, 140), '');
});

test('the catalog icon is the Parallels mark: two red bars on a white tile', async () => {
  const icon = await viewFile('icon.svg');
  assert.match(icon, /<title>Parallels<\/title>/);
  assert.equal((icon.match(/fill="#E2463C"/g) || []).length, 2);
  assert.match(icon, /fill="#FFFFFF"/);
  assert.doesNotMatch(icon, /<image|data:|href=/, 'vector only, no embedded artwork');
});

test('taking a snapshot has its own ungated command; going back and deleting stay gated', async () => {
  const rig = feedRig();
  await rig.feed.tick();
  await rig.feed.command('snapshot', {vm: WIN, action: 'take', name: 'Sneaky'});
  assert.ok(!rig.runs.some(r => r[1] === 'snapshot'), 'the gated command can’t take one');
  await rig.feed.command('take-snapshot', {vm: WIN, name: 'Before update', action: 'delete', id: '33333333-3333-4333-8333-333333333333'});
  assert.deepEqual(rig.runs.filter(r => r[1].startsWith('snapshot') && r[1] !== 'snapshot-list'), [['/p/prlctl', 'snapshot', WIN, '--name', 'Before update']],
    'take-snapshot only ever takes');
  const manifest = JSON.parse(await readFile(new URL('../widgets/packages/parallels/widget.json', import.meta.url), 'utf8'));
  assert.ok(!manifest.collector.touchCommands.includes('take-snapshot'));
  rig.feed.stop();
});

test('the view sizes everything in scaled px and never parses markup', async () => {
  const css = await viewFile('style.css');
  const bare = (css.match(/(?<!calc\()(?<![\d.])\d*\.?\d+px\b/g) || []).filter(v => !['0px', '1px'].includes(v));
  assert.deepEqual(bare, [], 'every size is calc(Npx*var(--px-scale,1))');
  const sizes = [...css.matchAll(/font(?:-size)?:[^;}]*?calc\((\d+(?:\.\d+)?)px\*var\(--px-scale,1\)\)/g)].map(m => Number(m[1]));
  assert.ok(Math.min(...sizes) >= 16, 'labels are 16 px or more on the reference canvas (21 on the Edge)');
  assert.doesNotMatch(css, /conic-gradient|radial-gradient|shadow/, 'no gradients or shadows behind live readings');
  const js = await viewFile('widget.js');
  assert.doesNotMatch(js, /innerHTML|outerHTML|insertAdjacentHTML|document\.write/);
  assert.doesNotMatch(js, /fetch\(|XMLHttpRequest|WebSocket|EventSource/, 'views have no network');
  const html = await viewFile('index.html');
  assert.ok(html.indexOf('src="model.js"') < html.indexOf('src="detail.js"') && html.indexOf('src="detail.js"') < html.indexOf('src="widget.js"'));
});

test('buttons are 52 px pills or squares, and the primary action comes from the model', async () => {
  const css = await viewFile('style.css');
  assert.match(css, /\.pl-btn\{height:calc\(52px\*var\(--px-scale,1\)\);min-width:calc\(52px\*var\(--px-scale,1\)\)/);
  const js = await viewFile('widget.js');
  assert.match(js, /M\.primaryAction\(vm\)/);
  assert.match(js, /send\('take-snapshot'/, 'naming a snapshot on the keyboard uses the ungated command');
  assert.match(js, /aria-label/);
});

test('detail: going back, deleting and force stop run only after the in-view confirmation', async () => {
  globalThis.window = globalThis;
  vm.runInThisContext(await viewFile('detail.js'));
  const detail = globalThis.parallelsDetail;
  const sent = [], buttons = new Map();
  const node = () => ({children: [], className: '', dataset: {}, append(...c) { this.children.push(...c); }, setAttribute() {}, addEventListener(type, fn) { this.click = fn; }});
  let renders = 0;
  const c = {
    h: (tag, className, text) => Object.assign(node(), {tag, className, textContent: text}),
    append: (parent, ...children) => { parent.append(...children.filter(Boolean)); return parent; },
    button: (label, {onTap, disabled} = {}) => { const b = Object.assign(node(), {label, disabled, tap: onTap}); buttons.set(label, b); return b; },
    chip: () => node(), mark: () => node(), alertLine: () => null,
    power: (target, action) => sent.push(['power', action]), send: (name, args) => sent.push([name, args.action, args.id]),
    takeSnapshot: () => sent.push(['take']), rerender: () => { renders++; }, close: () => {},
  };
  const ubuntu = {uuid: WIN, name: 'Ubuntu', os: 'Ubuntu', status: 'running', cpus: 2, memoryMB: 4096, network: 'shared', startup: {}, security: {}, tools: {},
    snapshots: [{id: '33333333-3333-4333-8333-333333333333', name: 'Clean install', date: '2026-10-02 14:10:00'}]};
  const find = (parts, test) => { for (const p of parts.flat()) { if (!p) continue; if (test(p)) return p; const hit = find(p.children || [], test); if (hit) return hit; } return null; };

  buttons.clear();
  let parts = detail.build(ubuntu, c);
  assert.ok(!buttons.has('Go back here'), 'nothing to go back to until a snapshot is picked');
  find(parts, p => p.className === 'pl-snap-pick').click();
  buttons.clear(); parts = detail.build(ubuntu, c);
  buttons.get('Go back here').tap();
  buttons.clear(); parts = detail.build(ubuntu, c);
  assert.ok(find(parts, p => p.className === 'pl-confirm'), 'a confirmation, not an action');
  assert.deepEqual(sent, []);
  buttons.get('Snapshot first').tap();
  assert.deepEqual(sent, [['take']]);
  buttons.get('Go back').tap();
  assert.deepEqual(sent.at(-1), ['snapshot', 'switch', '33333333-3333-4333-8333-333333333333']);

  buttons.clear(); parts = detail.build(ubuntu, c);
  assert.equal(find(parts, p => p.className === 'pl-confirm'), null, 'the confirmation closes after it runs');
  buttons.get('Force stop…').tap();
  assert.equal(sent.at(-1)[0], 'snapshot', 'force stop waits for its confirmation');
  buttons.clear(); detail.build(ubuntu, c);
  buttons.get('Cancel').tap();
  buttons.clear(); detail.build(ubuntu, c);
  assert.ok(!buttons.has('Force stop'), 'cancel closes it without stopping');
  buttons.get('Force stop…').tap();
  buttons.clear(); detail.build(ubuntu, c);
  buttons.get('Force stop').tap();
  assert.deepEqual(sent.at(-1), ['power', 'force-stop']);
  buttons.get('Restart').tap();
  assert.deepEqual(sent.at(-1), ['power', 'restart'], 'a restart needs no confirmation');
  assert.ok(renders > 0);
});

test('settings: the VM list is offered when it changes, prefs come from the placement, Check now refreshes', async () => {
  const js = await viewFile('widget.js');
  assert.match(js, /host\.settings\.offer\('vms', options\)/);
  assert.match(js, /if \(key === offered\) return;/, 'offered only when the list changes');
  assert.match(js, /saved\.screenshots !== false/);
  assert.match(js, /Array\.isArray\(saved\.vms\) && saved\.vms\.length \? saved\.vms : \['\*'\]/);
  assert.match(js, /host\?\.settings\?\.onRefresh\?\.\(\(\) => send\('refresh'\)\)/);
  assert.match(js, /host\.settings\.open\(\)/, 'the gear opens this placement’s settings');
  // A saved choice for a VM that's gone stays saved: the view filters, it never rewrites settings.
  assert.doesNotMatch(js, /settings\.(set|save|write)\(/);
  assert.deepEqual(model.vmOptions([{uuid: WIN, name: 'Windows 11', os: 'Windows 11', status: 'running'}]).map(o => o.value), [WIN]);
});

test('memory bars measure a VM against the Mac’s memory, since it can pass its own size', async () => {
  const js = await viewFile('widget.js');
  assert.match(js, /const memoryFill = vm => macShare\(vm\) \?\? 0;/);
  assert.doesNotMatch(js, /memoryBytes \/ \(vm\.memoryMB/);
});

test('every full-page VM card carries its own Start, Resume or Suspend button', async () => {
  const js = await viewFile('widget.js');
  assert.match(js, /const go = primaryButton\(vm, \{kind: 'round', className: 'pl-card-go'\}\);/);
  const css = await viewFile('style.css');
  assert.match(css, /\.pl-card-go\{width:calc\(44px\*var\(--px-scale,1\)\);min-width:calc\(44px\*var\(--px-scale,1\)\);height:calc\(44px\*var\(--px-scale,1\)\)/,
    'a 44 px target on the reference canvas, 59 on the Edge');
});
