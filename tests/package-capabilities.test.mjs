import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import {readFile} from 'node:fs/promises';

// A minimal browser surface for the host bridge.
globalThis.window = new EventTarget();
globalThis.window.__TAURI__ = {core: {invoke: async () => 'done'}};
globalThis.localStorage = {store: {}, getItem(k) { return this.store[k] ?? null; }, setItem(k, v) { this.store[k] = String(v); }};
globalThis.CustomEvent ??= class extends Event { constructor(type, init) { super(type); this.detail = init?.detail; } };
const {registerFrame, handleMessage, packageState, publicMetrics, deliverMetrics} = await import('../ui/package-bridge.js');
const {settingValues} = await import('../ui/package-settings.js');
const {permissionSummary} = await import('../ui/package-manifest.js');
const {packageEntry} = await import('../ui/widget-catalog.js');

const fixture = JSON.parse(await readFile(new URL('./fixtures/capabilities-package/widget.json', import.meta.url), 'utf8'));
// Rust fills each setting's default; the fixture leaves the choice's out.
const schema = fixture.settings.map(s => s.id === 'metric' ? {...s, default: 'cpu'} : s);

function frameFor(options) {
  const posted = [];
  const frame = new EventTarget();
  frame.contentWindow = {postMessage: message => posted.push(message)};
  const unregister = registerFrame(frame, {viewer: 'v', feed: 'pkg-1', kind: 'plugin.capabilities-demo', title: 'Capabilities demo', ...options});
  frame.dispatchEvent(new Event('load'));
  return {entry: unregister.entry, posted, unregister};
}
const command = async (entry, posted, name, args) => {
  await handleMessage(entry, {dashledge: 1, type: 'command', id: 7, name, args});
  return posted.at(-1);
};

test('a placement resolves saved settings against the schema', () => {
  assert.deepEqual(settingValues(schema, {}), {label: 'This Mac', metric: 'cpu', precision: 1, trace: true});
  assert.deepEqual(settingValues(schema, {label: 'Studio', metric: 'gpu', precision: 7, trace: 'yes', stray: 1}),
    {label: 'Studio', metric: 'cpu', precision: 1, trace: true}, 'values outside the schema fall back to defaults');
  assert.equal(settingValues(schema, {label: 'a\u0007b'}).label, 'ab');
  assert.equal(settingValues(schema, {label: 'x'.repeat(41)}).label, 'This Mac', 'text longer than maxLength is refused');
});

test('two placements keep their own settings', () => {
  const page = {slots: [{id: 'a', kind: 'plugin.capabilities-demo'}, {id: 'b', kind: 'plugin.capabilities-demo', packageSettings: {metric: 'memory'}}]};
  page.slots[0] = {...page.slots[0], packageSettings: settingValues(schema, {metric: 'network', precision: 2})};
  assert.equal(settingValues(schema, page.slots[0].packageSettings).metric, 'network');
  assert.equal(settingValues(schema, page.slots[1].packageSettings).metric, 'memory');
  assert.equal(settingValues(schema, page.slots[1].packageSettings).precision, 1);
});

test('settings reach the view in its state and update live', async () => {
  const {entry, posted, unregister} = frameFor({permissions: ['settings'], schema, saved: {metric: 'memory'}});
  await handleMessage(entry, {dashledge: 1, type: 'ready'});
  assert.equal(posted.at(-1).state.settings.metric, 'memory');
  unregister.settings({metric: 'network'});
  assert.equal(posted.at(-1).type, 'state');
  assert.equal(posted.at(-1).state.settings.metric, 'network');
  assert.equal(packageState(frameFor({schema}).entry).settings, undefined, 'no settings without the permission');
});

test('undeclared capabilities are refused', async () => {
  const {entry, posted} = frameFor({permissions: [], schema, openSettings: async () => ({})});
  for (const name of ['settings.open', 'keyboard.open', 'keyboard.suggest', 'mac.metrics', 'mac.subscribe'])
    assert.equal((await command(entry, posted, name, {})).error, 'Unknown widget command', name);
  const declared = frameFor({permissions: ['settings']});
  assert.equal((await command(declared.entry, declared.posted, 'settings.open')).error, 'Unknown widget command',
    'settings.open needs an editor to open');
});

test('images load only with the permission and move into the frame by transfer', async () => {
  const refused = frameFor({permissions: []});
  assert.equal((await command(refused.entry, refused.posted, 'image', {path: 'api/a.jpg'})).error, 'Unknown widget command');

  const calls = [], sent = [];
  const jpeg = new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3]).buffer;
  const previous = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (cmd, args) => { calls.push([cmd, args]); return jpeg; };
  try {
    const frame = new EventTarget();
    frame.contentWindow = {postMessage: (message, _origin, transfer) => sent.push({message, transfer})};
    const {entry} = registerFrame(frame, {viewer: 'v', feed: 'pkg-9', kind: 'plugin.posters', permissions: ['images']});
    frame.dispatchEvent(new Event('load'));
    await handleMessage(entry, {dashledge: 1, type: 'command', id: 3, name: 'image', args: {path: 'api/v3/mediacover/1/poster.jpg', fresh: true}});
    assert.deepEqual(calls, [['package_image', {id: 'pkg-9', viewer: 'v', path: 'api/v3/mediacover/1/poster.jpg', fresh: true}]]);
    const {message, transfer} = sent.at(-1);
    assert.equal(message.type, 'reply');
    assert.equal(message.value.type, 'image/jpeg');
    assert.equal(transfer[0], message.value.bytes, 'the bytes are transferred, not copied');
    await handleMessage(entry, {dashledge: 1, type: 'command', id: 4, name: 'image', args: {path: 'api/a.jpg', connection: 2}});
    assert.equal(calls.at(-1)[1].connection, 2, 'a view may name one of its connections');
    await handleMessage(entry, {dashledge: 1, type: 'command', id: 5, name: 'image', args: {path: 'api/a.jpg', connection: 'x'}});
    assert.equal('connection' in calls.at(-1)[1], false, 'anything but a small index means the first');
    await handleMessage(entry, {dashledge: 1, type: 'command', id: 6, name: 'image', args: {path: 'api/a.jpg', keepUntil: 1_900_000_000_000}});
    assert.equal(calls.at(-1)[1].keepUntil, 1_900_000_000_000, 'a keep time passes through');
    for (const keepUntil of ['soon', -5, Infinity, null]) {
      await handleMessage(entry, {dashledge: 1, type: 'command', id: 7, name: 'image', args: {path: 'api/a.jpg', keepUntil}});
      assert.equal('keepUntil' in calls.at(-1)[1], false, `no keep for ${keepUntil}`);
    }
  } finally {
    window.__TAURI__.core.invoke = previous;
  }
});

test('a stream relays frames into the frame, binary ones by transfer, and closes with it', async () => {
  const refused = frameFor({permissions: []});
  assert.equal((await command(refused.entry, refused.posted, 'stream.open', {stream: 'live'})).error, 'Unknown widget command');

  const calls = [], sent = [];
  let channel = null;
  const previous = window.__TAURI__.core;
  window.__TAURI__.core = {
    Channel: class { constructor() { channel = this; this.onmessage = null; } },
    invoke: async (cmd, args) => { calls.push([cmd, args]); return cmd === 'package_stream_open' ? 41 : null; },
  };
  try {
    const frame = new EventTarget();
    frame.contentWindow = {postMessage: (message, _origin, transfer) => sent.push({message, transfer})};
    const registered = registerFrame(frame, {viewer: 'v', feed: 'pkg-3', kind: 'plugin.cameras', permissions: ['stream']});
    frame.dispatchEvent(new Event('load'));
    const entry = registered.entry;
    await handleMessage(entry, {dashledge: 1, type: 'command', id: 1, name: 'stream.open', args: {stream: 'live', params: {camera: 'front', bad: {x: 1}}}});
    assert.deepEqual(calls[0].slice(0, 1), ['package_stream_open']);
    assert.deepEqual(calls[0][1].params, {camera: 'front'}, 'only string and number params pass');
    assert.equal(sent.at(-1).message.value, 41);
    const segment = new Uint8Array([0, 0, 0, 24, 102, 116, 121, 112]).buffer;
    channel.onmessage({event: 'open'});
    channel.onmessage(segment);
    const [open, binary] = sent.slice(-2);
    assert.deepEqual([open.message.type, open.message.stream, open.message.event], ['stream', 41, 'open']);
    assert.equal(binary.message.event, 'binary');
    assert.equal(binary.transfer[0], segment, 'video segments move by transfer');
    // The Edge's dashboard is a frame using its parent's Tauri Channel, so segments arrive
    // as ArrayBuffers from another realm.
    const foreign = vm.runInNewContext('new Uint8Array([0, 0, 0, 8, 109, 111, 111, 102]).buffer');
    assert.equal(foreign instanceof ArrayBuffer, false);
    channel.onmessage(foreign);
    assert.equal(sent.at(-1).message.event, 'binary', 'a segment from the parent window’s realm is still binary');
    assert.equal(sent.at(-1).transfer[0], foreign);
    await handleMessage(entry, {dashledge: 1, type: 'command', id: 2, name: 'stream.send', args: {stream: 41, text: '{"type":"mse"}'}});
    assert.deepEqual(calls.at(-1), ['package_stream_send', {id: 'pkg-3', viewer: 'v', stream: 41, text: '{"type":"mse"}'}]);
    await handleMessage(entry, {dashledge: 1, type: 'command', id: 3, name: 'stream.send', args: {stream: 99, text: 'x'}});
    assert.equal(sent.at(-1).message.error, 'That stream is closed', 'a view can only use streams it opened');
    registered();
    assert.deepEqual(calls.at(-1), ['package_stream_close', {id: 'pkg-3', viewer: 'v', stream: 41}], 'removing the frame closes its streams');
  } finally {
    window.__TAURI__.core = previous;
  }
});

test('only commands the connector declares reach it', async () => {
  const calls = [];
  const previous = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (cmd, args) => { calls.push([cmd, args]); return {paused: true}; };
  try {
    const {entry, posted} = frameFor({connectorCommands: ['pause']});
    assert.deepEqual((await command(entry, posted, 'pause', {minutes: 30})).value, {paused: true});
    assert.deepEqual(calls, [['package_command', {id: 'pkg-1', viewer: 'v', name: 'pause', args: {minutes: 30}}]]);
    assert.equal((await command(entry, posted, 'delete-everything', {})).error, 'Unknown widget command');
    assert.equal(calls.length, 1, 'an undeclared command never reaches the host');
  } finally {
    window.__TAURI__.core.invoke = previous;
  }
});

test('a connector touch command reaches the connector only on screen, after a touch or with focus', async () => {
  const calls = [];
  const previous = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (cmd, args) => { calls.push([cmd, args]); return {ok: true}; };
  try {
    const {entry, posted} = frameFor({connectorCommands: ['stop', 'refresh'], connectorTouchCommands: ['stop']});
    const frame = entry.frame;
    const stop = () => command(entry, posted, 'stop', {id: 'web'});
    const forwarded = ['package_command', {id: 'pkg-1', viewer: 'v', name: 'stop', args: {id: 'web'}}];

    // No touch: refused before the host hears of it. An ungated command still goes through.
    assert.equal((await stop()).error, 'This works only after a tap in the widget');
    assert.equal(calls.length, 0);
    assert.deepEqual((await command(entry, posted, 'refresh', null)).value, {ok: true});
    assert.deepEqual(calls, [['package_command', {id: 'pkg-1', viewer: 'v', name: 'refresh', args: null}]]);

    // A stale touch counts for nothing; a fresh one lets it through.
    frame.__lastTouch = Date.now() - 5000;
    assert.equal((await stop()).error, 'This works only after a tap in the widget');
    assert.equal(calls.length, 1);
    frame.__lastTouch = Date.now();
    assert.deepEqual((await stop()).value, {ok: true});
    assert.deepEqual(calls.at(-1), forwarded);

    // On a hidden page it is refused even right after a touch, in a loop.
    frame.closest = selector => selector === '[hidden]' ? {} : null;
    globalThis.document = {hidden: false};
    try {
      for (let i = 0; i < 10; i++) {
        frame.__lastTouch = Date.now();
        assert.equal((await stop()).error, 'This works only while the widget is on screen');
      }
      assert.equal(calls.length, 2);
      // On screen with keyboard focus in the frame, and no touch, it goes through.
      frame.closest = () => null;
      frame.__lastTouch = undefined;
      assert.equal((await stop()).error, 'This works only after a tap in the widget');
      globalThis.document = {hidden: false, activeElement: frame};
      assert.deepEqual((await stop()).value, {ok: true});
      assert.deepEqual(calls.at(-1), forwarded);
    } finally {
      delete globalThis.document;
    }

    // Listing a name only in connectorTouchCommands never makes it reach the host.
    const stray = frameFor({connectorCommands: [], connectorTouchCommands: ['stop']});
    stray.entry.frame.__lastTouch = Date.now();
    assert.equal((await command(stray.entry, stray.posted, 'stop', {})).error, 'Unknown widget command');
    assert.equal(calls.length, 3);
  } finally {
    window.__TAURI__.core.invoke = previous;
  }
});

test('the install sheet names the images capability', () => {
  assert.ok(permissionSummary({permissions: ['images'], images: ['api/*.jpg']}).some(line => line.includes('images from that connection')));
});

test('the settings gear opens the placement editor', async () => {
  const {entry, posted} = frameFor({permissions: ['settings'], schema, openSettings: async () => ({metric: 'cpu'})});
  entry.frame.__lastTouch = Date.now();
  const reply = await command(entry, posted, 'settings.open');
  assert.deepEqual(reply.value, {metric: 'cpu'});
});

test('settings open one at a time, and only after a tap that hasn’t opened one yet', async () => {
  let opened = 0, close;
  const {entry, posted} = frameFor({permissions: ['settings'], schema,
    openSettings: () => { opened++; return new Promise(resolve => { close = resolve; }); }});
  // A view that opens settings by itself, in a loop, gets nothing.
  for (let i = 0; i < 5; i++) assert.match((await command(entry, posted, 'settings.open')).error, /only after a tap/);
  assert.equal(opened, 0);

  entry.frame.__lastTouch = Date.now();
  const first = handleMessage(entry, {dashledge: 1, type: 'command', id: 1, name: 'settings.open'});
  assert.equal(opened, 1);
  assert.match((await command(entry, posted, 'settings.open')).error, /one at a time/, 'no second sheet over the first');
  close({metric: 'cpu'});
  await first;
  // The same tap can't reopen it as it closes.
  assert.match((await command(entry, posted, 'settings.open')).error, /only after a tap/);
  assert.equal(opened, 1);
  // A tap long past doesn't count either.
  entry.frame.__lastTouch = Date.now() - 5000;
  assert.match((await command(entry, posted, 'settings.open')).error, /only after a tap/);

  // In the preview, a click gives the frame focus: that opens one sheet, and focus coming
  // back as it closes doesn't open another until focus leaves the frame and returns.
  // `onScreen` reads `hidden`; `focused` reads `activeElement`.
  const previous = globalThis.document;
  globalThis.document = {hidden: false, activeElement: entry.frame};
  try {
    const clicked = handleMessage(entry, {dashledge: 1, type: 'command', id: 2, name: 'settings.open'});
    assert.equal(opened, 2);
    close({});
    await clicked;
    assert.match((await command(entry, posted, 'settings.open')).error, /only after a tap/);
    entry.frame.dispatchEvent(new Event('blur'));
    const again = handleMessage(entry, {dashledge: 1, type: 'command', id: 3, name: 'settings.open'});
    assert.equal(opened, 3);
    close({});
    await again;
  } finally {
    globalThis.document = previous;
  }
});

test('Mac metrics carry only the documented fields', async () => {
  const raw = {cpu: 12.5, perCore: [10, 15], cores: 2, gpu: null, memory: 8, capacity: 16, swap: 0, rx: 1000, tx: 2000,
    uptime: 90, model: 'Apple M4 Max', host: 'private-hostname', disks: [{name: 'Secret volume'}], interfaces: [{name: 'en0'}],
    history: [{at: 42}]};
  const metrics = publicMetrics(raw);
  assert.deepEqual(metrics, {at: 42, cpu: 12.5, perCore: [10, 15], cores: 2, gpu: null, memory: {used: 8, total: 16, swap: 0},
    network: {rx: 1000, tx: 2000}, uptime: 90, chip: 'Apple M4 Max'});
  assert.ok(!JSON.stringify(metrics).includes('private-hostname'));

  const subscribed = frameFor({permissions: ['mac.metrics']}), bystander = frameFor({permissions: []});
  for (const f of [subscribed, bystander]) await handleMessage(f.entry, {dashledge: 1, type: 'ready'});
  await command(subscribed.entry, subscribed.posted, 'mac.subscribe');
  await command(bystander.entry, bystander.posted, 'mac.subscribe');
  const before = bystander.posted.length;
  deliverMetrics(raw);
  assert.deepEqual(subscribed.posted.at(-1), {dashledge: 1, type: 'metrics', metrics});
  assert.equal(bystander.posted.length, before, 'frames without mac.metrics get nothing');
  assert.deepEqual((await command(subscribed.entry, subscribed.posted, 'mac.metrics')).value, metrics);
});

test('the install sheet lists capabilities and marks new ones on update', () => {
  const lines = permissionSummary(fixture);
  assert.ok(lines.includes('Has settings you choose for each placement.'));
  assert.ok(lines.includes('Can open the on-screen keyboard to ask you for text.'));
  assert.ok(lines.some(line => line.startsWith('Reads this Mac')));
  const update = permissionSummary(fixture, {permissions: ['settings']});
  assert.ok(update.includes('New: Can open the on-screen keyboard to ask you for text.'));
  assert.ok(update.includes('Has settings you choose for each placement.'));
});

test('an update marks every grant Rust says it adds, not only capabilities', () => {
  const manifest = {
    sources: {min: 1, max: 1, auth: 'bearer'}, data: [{id: 's', path: 'api/s'}],
    connector: {entry: 'connector.js', hosts: ['https://old.example.com', 'https://new.example.com']},
    permissions: ['images', 'settings'],
    added: [{kind: 'host', value: 'https://new.example.com'}, {kind: 'auth', value: 'bearer'},
      {kind: 'command', value: 'search'}, {kind: 'image', value: 'api/cover/*.jpg'}],
  };
  const lines = permissionSummary(manifest, {permissions: []});
  assert.ok(lines.includes('Can also connect to: https://old.example.com.'), lines.join(' | '));
  assert.ok(lines.includes('New: Can also connect to: https://new.example.com.'));
  assert.ok(lines.includes('New: Changes how it sends your saved key or sign-in to that connection.'));
  assert.ok(lines.includes('New: Adds commands its view can run: search.'));
  assert.ok(lines.includes('New: Loads more kinds of images from that connection.'));
  assert.ok(lines.includes('Has settings you choose for each placement.'), 'Rust’s list wins over the layout entry');
  assert.ok(lines.includes('Reads 1 route from that connection.'));
  assert.ok(!permissionSummary({...manifest, added: []}).some(line => line.startsWith('New: ')), 'an update that adds nothing marks nothing');
});

test('the catalog entry carries permissions and settings to the dashboard', () => {
  const entry = packageEntry({...fixture, settings: schema, tier: 'view'});
  assert.deepEqual(entry.permissions, ['settings', 'keyboard', 'ui', 'mac.metrics']);
  assert.equal(entry.settings.length, 4);
});

test('Reminders reach only views that declare them, with checked arguments', async () => {
  const calls = [];
  const original = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (name, args) => { calls.push([name, args]); return {permission: 'allowed', items: []}; };
  try {
    const bystander = frameFor({permissions: []});
    for (const name of ['reminders.read', 'reminders.changes', 'reminders.complete', 'reminders.add', 'reminders.privacy', 'reminders.voice', 'reminders.voice.set', 'reminders.voice.test', 'reminders.voice.settings', 'speech.say', 'speech.stop'])
      assert.equal((await command(bystander.entry, bystander.posted, name, {})).error, 'Unknown widget command', name);
    assert.equal(calls.length, 0, 'nothing reaches EventKit without the permission');

    const {entry, posted} = frameFor({permissions: ['reminders']});
    assert.deepEqual((await command(entry, posted, 'reminders.read', {request: 'yes'})).value, {permission: 'allowed', items: []});
    assert.deepEqual(calls.at(-1), ['reminders_read', {request: false}], 'only a literal true asks macOS');
    await command(entry, posted, 'reminders.read', {request: true});
    assert.deepEqual(calls.at(-1), ['reminders_read', {request: true}]);

    assert.equal((await command(entry, posted, 'reminders.complete', {id: 7, completed: true})).error, 'Error: Choose a reminder');
    await command(entry, posted, 'reminders.complete', {id: 'ABC-1', completed: false});
    assert.deepEqual(calls.at(-1), ['reminders_complete', {id: 'ABC-1', completed: false}]);

    assert.equal((await command(entry, posted, 'reminders.add', {title: '   '})).error, 'Error: Type a reminder first');
    await command(entry, posted, 'reminders.add', {title: 'x'.repeat(400)});
    assert.deepEqual(calls.at(-1), ['reminders_create', {title: 'x'.repeat(400), list: null, due: null, time: null, priority: 0}], 'Rust caps the length by character');
    await command(entry, posted, 'reminders.add', {title: 'Milk', list: 'LIST-1', due: '2026-11-28', time: '09:30', priority: 1});
    assert.deepEqual(calls.at(-1), ['reminders_create', {title: 'Milk', list: 'LIST-1', due: '2026-11-28', time: '09:30', priority: 1}]);
    await command(entry, posted, 'reminders.add', {title: 'Milk', due: 7, priority: 3});
    assert.deepEqual(calls.at(-1), ['reminders_create', {title: 'Milk', list: null, due: null, time: null, priority: 0}], 'odd values are dropped');

    await command(entry, posted, 'reminders.changes');
    assert.deepEqual(calls.at(-1), ['reminders_changes', {}]);
    await command(entry, posted, 'reminders.voice');
    assert.deepEqual(calls.at(-1), ['voice_settings', {}]);
    await command(entry, posted, 'reminders.voice.set', {settings: {enabled: true, muted: 'yes', lead: 15, volume: 0.5, voice: 'x', quiet: false}});
    assert.deepEqual(calls.at(-1), ['voice_update', {patch: {enabled: true, lead: 15}}],
      'Reminders changes only its alerts and mute; voice, volume and quiet hours are Settings’');
    await command(entry, posted, 'reminders.voice.test');
    assert.deepEqual(calls.at(-1), ['voice_test', {patch: null}]);
    const before = calls.length;
    assert.match((await command(entry, posted, 'reminders.voice.settings')).error, /only after a tap/);
    assert.equal(calls.length, before, 'Settings never opens without a tap in the widget');
    entry.frame.__lastTouch = Date.now();
    await command(entry, posted, 'reminders.voice.settings');
    assert.deepEqual(calls.at(-1), ['open_settings', {}]);
    assert.equal(JSON.parse(localStorage.getItem('edge.settings.route')).tab, 'Voice', 'Settings opens at Voice');
  } finally {
    window.__TAURI__.core.invoke = original;
  }
  assert.ok(permissionSummary({permissions: ['reminders']}).some(line => line.includes('Apple Reminders')));
});

test('Widgets that declare speech can say a line, only while on screen', async () => {
  const calls = [];
  const original = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (name, args) => { calls.push([name, args]); return {spoken: true}; };
  try {
    const bystander = frameFor({permissions: []});
    assert.equal((await command(bystander.entry, bystander.posted, 'speech.say', {text: 'hi'})).error, 'Unknown widget command');
    assert.equal(calls.length, 0);
    const {entry, posted} = frameFor({permissions: ['speech']});
    assert.equal((await command(entry, posted, 'speech.say', {text: '  '})).error, 'Error: Give speech.say some text');
    assert.deepEqual((await command(entry, posted, 'speech.say', {text: 'Build finished'})).value, {spoken: true});
    assert.deepEqual(calls.at(-1), ['speech_line', {text: 'Build finished'}]);
    await command(entry, posted, 'speech.say', {text: 'y'.repeat(5000)});
    assert.equal(calls.at(-1)[1].text.length, 2000, 'the bridge bounds what crosses; Rust caps at 500');
    await command(entry, posted, 'speech.stop');
    assert.deepEqual(calls.at(-1), ['speech_stop_all', {}]);
  } finally {
    window.__TAURI__.core.invoke = original;
  }
  assert.ok(permissionSummary({permissions: ['speech']}).some(line => line.includes('aloud')));
});

test('the SDK reuses an image and extends its keep without fetching it again', async () => {
  const script = await readFile(new globalThis.URL('../ui/package-sdk.js', import.meta.url), 'utf8');
  const listeners = new Map(), sent = [];
  const host = {postMessage: message => {
    sent.push(message);
    if (message.type === 'command') queueMicrotask(() => listeners.get('message')({source: host,
      data: {dashledge: 1, type: 'reply', id: message.id, value: {type: 'image/png', bytes: new ArrayBuffer(4)}}}));
  }};
  const window = {parent: host, addEventListener: (name, cb) => listeners.set(name, cb)};
  const document = {documentElement: {dataset: {}, style: {setProperty() {}}}, addEventListener() {}, querySelector() { return null; }};
  let made = 0;
  const blobs = {createObjectURL: () => `blob:${++made}`, revokeObjectURL() {}};
  vm.runInNewContext(script, {window, document, Event, setTimeout, queueMicrotask, Blob, URL: blobs});
  const images = () => sent.filter(m => m.type === 'command' && m.name === 'image').map(m => m.args);
  const D = window.Dashledge;

  const first = await D.image('nfl/a/b/thumb.png', {keepUntil: 1000});
  assert.equal(first, 'blob:1');
  assert.equal(images().at(-1).keepUntil, 1000);
  assert.equal(await D.image('nfl/a/b/thumb.png'), first, 'reused without asking again');
  assert.equal(await D.image('nfl/a/b/thumb.png', {keepUntil: 500}), first, 'a shorter keep changes nothing');
  assert.equal(images().length, 1);
  assert.equal(await D.image('nfl/a/b/thumb.png', {keepUntil: new Date(2000)}), first, 'same blob: URL when kept longer');
  assert.equal(images().length, 2);
  assert.deepEqual({...images().at(-1), connection: undefined}, {path: 'nfl/a/b/thumb.png', connection: undefined, keepUntil: 2000, fresh: false}, 'only extends the keep');
  assert.equal(await D.image('nfl/a/b/thumb.png', {fresh: true}), 'blob:2', 'fresh fetches again');
});

test('clips open only with the permission, stay within the frame and close with it', async () => {
  const refused = frameFor({permissions: []});
  assert.equal((await command(refused.entry, refused.posted, 'media.open', {path: 'clips/a.mp4'})).error, 'Unknown widget command');

  const calls = [];
  const previous = window.__TAURI__.core.invoke;
  let token = 0;
  window.__TAURI__.core.invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    return cmd === 'package_media_open' ? {url: `/widget-media/t${++token}`, type: 'video/mp4', size: 1234, extra: 'dropped'} : null;
  };
  try {
    const {entry, posted, unregister} = frameFor({permissions: ['media']});
    const opened = await command(entry, posted, 'media.open', {path: 'clips/a.mp4', keepUntil: 1_900_000_000_000, connection: 1});
    assert.deepEqual(opened.value, {url: '/widget-media/t1', type: 'video/mp4', size: 1234}, 'only the documented fields cross');
    assert.deepEqual(calls.at(-1), ['package_media_open', {id: 'pkg-1', viewer: 'v', path: 'clips/a.mp4', connection: 1, keepUntil: 1_900_000_000_000}]);
    await command(entry, posted, 'media.open', {path: 'clips/b.mp4', keepUntil: 'later'});
    assert.equal('keepUntil' in calls.at(-1)[1], false, 'a keep time must be a number');

    assert.equal((await command(entry, posted, 'media.close', {url: '/widget-media/other'})).value, false, 'only its own clips');
    assert.equal(calls.at(-1)[0], 'package_media_open', 'an unknown url never reaches Rust');
    assert.equal((await command(entry, posted, 'media.close', {url: '/widget-media/t1'})).value, true);
    assert.deepEqual(calls.at(-1), ['package_media_close', {id: 'pkg-1', viewer: 'v', url: '/widget-media/t1'}]);

    for (let i = 0; i < 7; i++) await command(entry, posted, 'media.open', {path: `clips/${i}.mp4`});
    assert.match((await command(entry, posted, 'media.open', {path: 'clips/9.mp4'})).error, /^Media limit:/, 'at most 8 open');

    window.__TAURI__.core.invoke = async (cmd, args) => { calls.push([cmd, args]); return cmd === 'package_media_open' ? {url: 'https://evil.example/x'} : null; };
    await command(entry, posted, 'media.close', {url: '/widget-media/t2'});
    assert.equal((await command(entry, posted, 'media.open', {path: 'clips/c.mp4'})).error, 'Campo-Deck couldn’t open that clip');

    calls.length = 0;
    unregister();
    assert.equal(calls.filter(([cmd]) => cmd === 'package_media_close').length, 7, 'closing the frame releases every clip');
  } finally {
    window.__TAURI__.core.invoke = previous;
  }
});

test('a new document releases the clips the last one opened', async () => {
  const calls = [];
  const previous = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (cmd, args) => { calls.push([cmd, args]); return {url: '/widget-media/r1', type: 'video/mp4', size: 1}; };
  try {
    const {entry, posted} = frameFor({permissions: ['media']});
    await command(entry, posted, 'media.open', {path: 'clips/a.mp4'});
    await handleMessage(entry, {dashledge: 1, type: 'ready'});
    assert.deepEqual(calls.at(-1), ['package_media_close', {id: 'pkg-1', viewer: 'v', url: '/widget-media/r1'}]);
    assert.equal(entry.media.size, 0);
  } finally {
    window.__TAURI__.core.invoke = previous;
  }
});

test('the install sheet names the media capability and new clip routes', () => {
  assert.ok(permissionSummary({permissions: ['media'], media: ['clips/*.mp4']}).some(line => line.includes('video and audio clips')));
  const lines = permissionSummary({permissions: ['media'], media: ['clips/*.mp4', 'trailers/*.mp4'],
    added: [{kind: 'media', value: 'trailers/*.mp4'}]});
  assert.ok(lines.includes('New: Plays more kinds of clips from that connection.'));
});

test('the SDK opens a clip as an absolute url and closes it', async () => {
  const script = await readFile(new globalThis.URL('../ui/package-sdk.js', import.meta.url), 'utf8');
  const listeners = new Map(), sent = [];
  const host = {postMessage: message => {
    sent.push(message);
    if (message.type === 'command') queueMicrotask(() => listeners.get('message')({source: host, data: {dashledge: 1, type: 'reply', id: message.id,
      value: message.name === 'media.open' ? {url: '/widget-media/abc', type: 'video/mp4', size: 99} : true}}));
  }};
  const window = {parent: host, addEventListener: (name, cb) => listeners.set(name, cb)};
  const document = {documentElement: {dataset: {}, style: {setProperty() {}}}, addEventListener() {}, querySelector() { return null; }};
  vm.runInNewContext(script, {window, document, Event, setTimeout, queueMicrotask, Blob, URL, location: {href: 'tauri://localhost/widget-view/f/index.html'}});
  const clip = await window.Dashledge.media.open('https://cdn.example/a.mp4', {keepUntil: new Date(5000), connection: 1});
  assert.equal(clip.url, 'tauri://localhost/widget-media/abc');
  assert.deepEqual([clip.type, clip.size], ['video/mp4', 99]);
  assert.deepEqual({...sent.at(-1).args}, {path: 'https://cdn.example/a.mp4', connection: 1, keepUntil: 5000}, 'the frame realm’s object, copied');
  assert.equal(await clip.close(), true);
  assert.deepEqual([sent.at(-1).name, {...sent.at(-1).args}], ['media.close', {url: '/widget-media/abc'}]);
});

test('a view changes its own settings only after a tap on screen, and only to values that fit', async () => {
  const saves = [];
  const {entry, posted} = frameFor({permissions: ['settings'], schema, saved: {metric: 'memory'}, saveSettings: values => saves.push(values)});
  await handleMessage(entry, {dashledge: 1, type: 'ready'});
  // A view that changes settings by itself, in a loop, gets nothing.
  for (let i = 0; i < 3; i++) assert.match((await command(entry, posted, 'settings.set', {values: {metric: 'cpu'}})).error, /after a tap/);
  entry.frame.__lastTouch = Date.now();
  assert.match((await command(entry, posted, 'settings.set', {values: {metric: 'disk'}})).error, /doesn’t fit Reading/);
  assert.match((await command(entry, posted, 'settings.set', {values: {stray: 1}})).error, /Not a setting/);
  assert.match((await command(entry, posted, 'settings.set', {values: {metric: 'cpu', precision: 9}})).error, /doesn’t fit/,
    'one value that doesn’t fit saves none');
  assert.match((await command(entry, posted, 'settings.set', {values: {}})).error, /Name the settings/);
  assert.equal(saves.length, 0);
  const reply = await command(entry, posted, 'settings.set', {values: {metric: 'network', trace: false}});
  assert.deepEqual(reply.value, {label: 'This Mac', metric: 'network', precision: 1, trace: false});
  assert.deepEqual(saves, [{label: 'This Mac', metric: 'network', precision: 1, trace: false}]);
  assert.equal(posted.find(m => m.type === 'state' && m.state.settings.metric === 'network')?.state.settings.trace, false, 'the view hears it');
});

test('settings.set needs the settings permission and a place to save', async () => {
  const bare = frameFor({permissions: [], schema, saveSettings: () => {}});
  bare.entry.frame.__lastTouch = Date.now();
  assert.equal((await command(bare.entry, bare.posted, 'settings.set', {values: {metric: 'cpu'}})).error, 'Unknown widget command');
  const nowhere = frameFor({permissions: ['settings'], schema});
  nowhere.entry.frame.__lastTouch = Date.now();
  assert.equal((await command(nowhere.entry, nowhere.posted, 'settings.set', {values: {metric: 'cpu'}})).error, 'Unknown widget command');
});
