// The Parallels feed: reads prlctl every 5 seconds (every 2 while an action runs), adds
// the Mac-side readings and screenshots, and writes `snapshot.js`, which calls
// `window.parallelsSample(…)`. The view's commands (`power`, `snapshot`, `take-snapshot`, `refresh`) arrive
// on stdin; the manifest marks `power` and `snapshot` as needing a touch on screen.
import {writeFile, rename} from 'node:fs/promises';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {findPrlctl, forView, readParallels, readSnapshots, run, stopChildren} from './prlctl.mjs';
import {createHost} from './host.mjs';
import {createShots} from './shots.mjs';
import {createActions, Refusal} from './actions.mjs';

export const IDLE_MS = 5000, BUSY_MS = 2000, SNAPSHOTS_MS = 30000, FIND_MS = 60000;
export const pace = busy => busy ? BUSY_MS : IDLE_MS;

// `find()` locates prlctl; while it's missing, it's looked for again every minute.
export function createFeed({directory, find = findPrlctl, run: runner = run, host = createHost(),
  makeShots = prlctl => createShots({directory, prlctl}), now = Date.now,
  write = async (file, text) => { await writeFile(file + '.tmp', text, {mode: 0o600}); await rename(file + '.tmp', file); }}) {
  const file = join(directory, 'snapshot.js');
  let bin = null, lookedAt = -Infinity, shots = null;
  const exec = (args, options) => runner(bin, args, options);
  async function locate() {
    if (bin || now() - lookedAt < FIND_MS) return;
    lookedAt = now();
    bin = await find();
    if (bin) shots = makeShots(bin);
  }
  const infoCache = new Map(), snapshotCache = new Map();
  let vms = [], wake = null, timer = null, stopped = false;
  const notices = new Map();

  async function snapshotsOf(uuid, fresh = false) {
    const cached = snapshotCache.get(uuid);
    if (!fresh && cached && now() - cached.at < SNAPSHOTS_MS) return cached.list;
    const list = await readSnapshots(exec, uuid).catch(() => cached?.list ?? null);
    snapshotCache.set(uuid, {list, at: now()});
    return list;
  }
  const actions = createActions({exec, listing: () => vms, snapshots: uuid => snapshotsOf(uuid, true).then(list => list || []),
    changed: () => soon(), now});

  // One read of everything, written as one snapshot.
  async function tick() {
    let state = 'ready', version = '', message = '';
    await locate();
    try {
      const read = await readParallels({bin, exec, infoCache});
      ({state, version} = read);
      vms = read.vms;
    } catch {
      state = 'error';
      message = 'Campo-Deck couldn’t read Parallels';
    }
    actions.settle(vms);
    const readings = await host.sample(vms).catch(() => new Map());
    const running = new Set(vms.filter(vm => vm.status === 'running').map(vm => vm.uuid));
    if (shots) {
      await Promise.all([...running].map(uuid => shots.capture(uuid)));
      await shots.prune(running);
    }
    for (const uuid of snapshotCache.keys()) if (!vms.some(vm => vm.uuid === uuid)) snapshotCache.delete(uuid);
    const shown = await Promise.all(vms.map(async vm => ({
      ...forView(vm),
      ...(readings.get(vm.uuid) || {cpu: null, memoryBytes: null, upSeconds: null}),
      diskUsedBytes: await host.diskUsed(vm),
      shot: running.has(vm.uuid) ? shots?.shotFor(vm.uuid) ?? null : null,
      snapshots: await snapshotsOf(vm.uuid),
      ...actions.stateFor(vm.uuid),
      notice: notices.get(vm.uuid) || null,
    })));
    const snapshot = {at: now(), state, message, version, macMemoryBytes: host.macMemory, history: host.history, vms: shown};
    await write(file, 'window.parallelsSample?.(' + JSON.stringify(snapshot) + ');\n');
    return snapshot;
  }

  let running = false, again = false;
  async function loop() {
    if (stopped) return;
    if (running) { again = true; return; }
    running = true;
    clearTimeout(timer);
    try { await tick(); } catch {} finally {
      running = false;
      if (again) { again = false; queueMicrotask(loop); }
      else if (!stopped) timer = setTimeout(loop, pace(actions.busy()));
    }
  }
  // Read again now (after a command, or on refresh), without overlapping a running read.
  function soon() { clearTimeout(wake); wake = setTimeout(loop, 0); }

  // A refusal goes on that VM's card for a few seconds; anything else is dropped.
  async function command(name, args) {
    try {
      if (name === 'power') await actions.power(args);
      // Going back or deleting follows a confirmation tap in the frame, so `snapshot` is
      // touch-gated. A new snapshot is named on the host keyboard, whose taps never reach the
      // frame, and changes nothing on screen, so `take-snapshot` is not.
      else if (name === 'snapshot') { await actions.snapshot(args, ['switch', 'delete']); snapshotCache.delete(String(args?.vm).toLowerCase()); }
      else if (name === 'take-snapshot') { await actions.snapshot({...args, action: 'take'}, ['take']); snapshotCache.delete(String(args?.vm).toLowerCase()); }
      else if (name === 'refresh') { snapshotCache.clear(); if (!bin) lookedAt = -Infinity; }
    } catch (error) {
      const uuid = String(args?.vm || '').toLowerCase();
      if (error instanceof Refusal && vms.some(vm => vm.uuid === uuid)) {
        notices.set(uuid, {message: error.message, at: now()});
        setTimeout(() => { if (notices.get(uuid)?.message === error.message) { notices.delete(uuid); soon(); } }, 6000);
      }
    }
    soon();
  }

  // 'refresh' also looks for prlctl again at once ("Check now").
  function stop() { stopped = true; clearTimeout(timer); clearTimeout(wake); }
  return {tick, loop, command, stop, actions};
}

// Run as the collector: read the setup from stdin, then loop until the app closes it.
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const {context, onCommand} = await import('../../_shared/context.mjs');
  process.on('exit', stopChildren);
  const feed = createFeed({directory: context.directory});
  for (const name of ['power', 'snapshot', 'take-snapshot', 'refresh']) onCommand(name, args => feed.command(name, args));
  feed.loop();
}
