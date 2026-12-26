// Host side of the package bridge. Package views run in sandboxed frames; this
// module is the only way they reach Dashledge. A message counts only when its
// source is a registered frame's window, and a command runs only when that
// frame's package declares it.
import {el, invoke} from './common.js';
import {shownGeneral, onShownGeneral} from './general.js';
import {openTouchKeyboard} from './search-keyboard.js';
import {settingValues} from './package-settings.js';
import {placementTheme} from './placement-colors.js';
import {cleanOptions, onRefreshRequest, storeChoices} from './package-choices.js';
import {openSettingsAt} from './settings-route.js';
import * as webViews from './web-views.js';

const frames = new Map(); // contentWindow → entry
// Every registered frame. A view's SDK says `ready` while its document is still
// loading, before the frame's load event, so the first message is matched here.
const entries = new Set();
let latestMetrics = null;
const clean = (value, limit) => String(value ?? '').replace(/[\u0000-\u001f\u007f]/g, '').slice(0, limit);
const readField = (data, path) => path.split('.').reduce((v, k) => v != null && Object.hasOwn(v, k) ? v[k] : undefined, data);

export function packageState(entry) {
  const prefs = shownGeneral();
  return {
    // A stable ID for this placement's frame.
    instanceID: 'omlx-dashboard@' + entry.viewer,
    touchMode: false,
    // The name the user gave the connection ('' means automatic), what the server
    // reports about itself when the manifest says where, and the address's host.
    displayName: entry.displayName || '',
    serverName: entry.serverName || '',
    host: entry.host || '',
    // The manifest's connection type the placement's connection was made for, or ''.
    connectionType: entry.connectionType || '',
    // 'native' when the widget fills the display at its real size; 'reference' in a
    // split page's 1920 × 540 canvas.
    viewport: entry.native ? 'native' : 'reference',
    // The app's theme and colors, or this placement's own when it overrides them.
    theme: {mode: 'dark', ...placementTheme({colors: entry.colors}, prefs)},
    // The capabilities the manifest declares, and this placement's settings.
    permissions: [...(entry.permissions || [])],
    // A web view's address is the user's, and may carry a token: the view gets its host
    // in `webview` state instead.
    ...(granted(entry, 'settings') ? {settings: withoutAddress(entry)} : {}),
  };
}
// What the settings editor saved, as the view may see it: without a web view's address.
function savedForView(entry, saved) {
  if (!saved || typeof saved !== 'object' || !entry.webviewAddress) return saved;
  const copy = {...saved};
  delete copy[entry.webviewAddress];
  return copy;
}
function withoutAddress(entry) {
  const settings = {...entry.settings};
  if (entry.webviewAddress) delete settings[entry.webviewAddress];
  return settings;
}

const granted = (entry, permission) => !!entry.permissions?.includes(permission);
// A package may raise a sheet only while its frame is on the displayed page.
const onScreen = entry => typeof document === 'undefined' ||
  (!document.hidden && entry.frame.isConnected !== false && !entry.frame.closest?.('[hidden]'));
// The user acted on this frame just now: the host forwarded it an Edge touch (`touch.js`
// stamps `__lastTouch`), or it holds keyboard focus after a click in the preview.
const TOUCH_WINDOW_MS = 1500;
const touchedRecently = entry => {
  const at = entry.frame.__lastTouch;
  return typeof at === 'number' && Date.now() - at < TOUCH_WINDOW_MS;
};
const focused = entry => globalThis.document?.activeElement === entry.frame;
const touchCommandRefusal = entry => !onScreen(entry) ? 'This works only while the widget is on screen'
  : touchedRecently(entry) || focused(entry) ? null : 'This works only after a tap in the widget';

// A sheet (the settings editor, the keyboard, the Settings window) interrupts the user, so
// a view raises one only on screen, one at a time, and after a user action in its frame.
// Each action raises at most one sheet: a touch once, and, in the preview, keyboard focus
// once until the frame loses focus with no sheet open (focus comes back as a sheet closes).
function sheetRefusal(entry) {
  if (!onScreen(entry)) return 'only while the widget is on screen';
  if (entry.sheet) return 'one at a time';
  if (touchedRecently(entry) && entry.frame.__lastTouch !== entry.sheetTouch) return null;
  if (focused(entry) && !entry.focusSpent) return null;
  return 'only after a tap in the widget';
}
// A page in the browser (`links`) takes the Mac away from the Edge, so a view opens one
// only on screen and after a user action in its frame, one page per action: a touch
// once, and keyboard focus once until the frame loses focus. Rust checks the URL.
function linkRefusal(entry) {
  if (!onScreen(entry)) return 'Links open only while the widget is on screen';
  if (touchedRecently(entry) && entry.frame.__lastTouch !== entry.linkTouch) return null;
  if (focused(entry) && !entry.linkFocusSpent) return null;
  return 'Links open only after a tap in the widget';
}
// Which audio controls a view may use when. Pausing and stopping only quiet things, so
// they always work; resuming makes sound, so it needs a tap; the rest change what plays,
// so they need the view on screen.
export function audioRefusal(entry, op) {
  if (op === 'pause' || op === 'stop') return null;
  if (op === 'play') return touchCommandRefusal(entry);
  if (['seek', 'skip', 'rate', 'sleep'].includes(op)) return onScreen(entry) ? null : 'This works only while the widget is on screen';
  return 'Unknown audio control';
}

// What the package's audio is doing reaches its own views, in every window, and no other
// package's. Rust sends it with the package's kind.
const tauriEvents = (globalThis.window?.__TAURI__ || (globalThis.window && window.parent !== window && window.parent.__TAURI__))?.event;
export function deliverAudio(payload) {
  if (!payload || typeof payload.kind !== 'string') return;
  for (const entry of entries)
    if (entry.ready && entry.kind === payload.kind && granted(entry, 'audio')) post(entry, {type: 'audio', state: payload.state ?? null});
}
tauriEvents?.listen?.('package-audio-state', ({payload}) => deliverAudio(payload));

// A view changes its own placement's settings, as a tap on its "Add to group" or "Hide"
// would: only on screen, after a user action in its frame, and only to values its own
// schema accepts. Every named value must fit; nothing is saved otherwise.
export function setSettings(entry, values) {
  const refused = touchCommandRefusal(entry);
  if (refused) throw new Error(refused);
  if (!values || typeof values !== 'object' || Array.isArray(values) || !Object.keys(values).length) throw new Error('Name the settings to change');
  for (const [id, value] of Object.entries(values)) {
    const setting = entry.schema.find(item => item.id === id);
    if (!setting) throw new Error('Not a setting of this widget: ' + clean(id, 32));
    // The page a web view shows is the user's to choose, in the placement's settings.
    if (entry.webviewAddress && id === entry.webviewAddress) throw new Error('The web page’s address is set in the placement’s settings');
    const resolved = settingValues([setting], {[id]: value})[id];
    if (JSON.stringify(resolved) !== JSON.stringify(value)) throw new Error('That value doesn’t fit ' + setting.label);
  }
  const next = settingValues(entry.schema, {...entry.settings, ...values});
  entry.saveSettings(next);
  entry.settings = next;
  if (entry.ready) post(entry, {type: 'state', state: packageState(entry)});
  return withoutAddress(entry);
}

async function openLink(entry, args) {
  const refused = linkRefusal(entry);
  if (refused) throw new Error(refused);
  const url = typeof args?.url === 'string' ? args.url : '';
  if (!url || url.length > 2048) throw new Error('Give openLink a full https URL');
  entry.linkTouch = entry.frame.__lastTouch;
  entry.linkFocusSpent = focused(entry);
  await invoke('package_open_link', {id: entry.feed, viewer: entry.viewer, url});
  return true;
}
// Sign in to a music service the manifest declares (`music.services`). It opens the
// service's page in the browser, so it follows the link rules: on screen, one per tap.
// Rust checks the service, household and page, and keeps the sign-in.
async function musicLink(entry, args) {
  const refused = linkRefusal(entry);
  if (refused) throw new Error(refused.replace('Links open', 'Sign-in opens'));
  entry.linkTouch = entry.frame.__lastTouch;
  entry.linkFocusSpent = focused(entry);
  return invoke('package_music_link', {id: entry.feed, viewer: entry.viewer, service: Number(args?.service) || 0,
    household: String(args?.household ?? '').slice(0, 80), device: String(args?.device ?? '').slice(0, 64)});
}
// The `webview` capability (`ui/web-views.js`, `web_view.rs`). Showing, hiding and reloading
// change only the view's own tile; going back, forward, home and pressing Escape act in the
// page, so they need a tap in the view, as the keyboard does.
const RELOAD_EVERY_MS = 5000;
export async function webview(entry, name, args) {
  if (name === 'webview.show') return webViews.show(entry, {insets: args.insets, zoom: args.zoom}, state => post(entry, {type: 'webview', state}));
  if (name === 'webview.hide') return webViews.hide(entry);
  if (!webViews.isShown(entry)) throw new Error('The web page isn’t showing');
  if (name === 'webview.reload') {
    if (!onScreen(entry)) throw new Error('This works only while the widget is on screen');
    if (Date.now() - entry.webviewReload < RELOAD_EVERY_MS) throw new Error('Wait a moment before reloading again');
    entry.webviewReload = Date.now();
    await webViews.control(entry, 'reload');
    return true;
  }
  const kind = {'webview.back': 'back', 'webview.forward': 'forward', 'webview.home': 'home', 'webview.escape': 'escape'}[name];
  if (kind || name === 'webview.keyboard') {
    const refusal = touchCommandRefusal(entry);
    if (refusal) throw new Error(refusal);
  }
  if (kind) { await webViews.control(entry, kind); return true; }
  if (name === 'webview.keyboard') {
    const field = await invoke('web_view_input', {feed: entry.feed, viewer: entry.viewer, input: {kind: 'field'}});
    if (!field) throw new Error('Tap a text field in the page first');
    return pageKeyboard(entry, field);
  }
  throw new Error('Unknown widget command');
}
// The keyboard for a text field in a page. The page named the field, so the sheet also
// shows the package's title and the page's host, from the web view's own address; the text
// goes back only while the page still has that origin (`web_view_type`).
export function pageKeyboard(entry, field) {
  if (!field || typeof field.origin !== 'string' || entry.keyboard) return Promise.resolve(false);
  let host = '';
  try { host = new URL(field.origin).host; } catch { return Promise.resolve(false); }
  return raiseSheet(entry, 'The keyboard opens', () => new Promise(resolve => {
    const lines = field.kind === 'textarea' || field.kind === 'editable';
    const send = () => {
      const text = sheet.input.value;
      sheet.dialog.close();
      invoke('web_view_type', {feed: entry.feed, viewer: entry.viewer, origin: field.origin, text, submit: !lines})
        .then(() => resolve(true), () => resolve(false));
    };
    const sheet = openTouchKeyboard({
      title: clean(field.label, 80) || 'Type here',
      brand: entry.title + ' · ' + clean(host, 80),
      icon: '/widget-icon/' + encodeURIComponent(entry.kind),
      placeholder: clean(host, 80),
      actionLabel: lines ? 'Done' : 'Go',
      maxLength: 1024,
      onSubmit: send,
    });
    if (field.kind === 'password') { sheet.input.type = 'password'; sheet.input.autocomplete = 'off'; }
    sheet.input.value = clean(field.value, 1024);
    entry.keyboard = sheet;
    sheet.dialog.addEventListener('close', () => { entry.keyboard = null; resolve(false); });
  })).catch(() => false);
}
webViews.onField((entry, field) => { pageKeyboard(entry, field); });

// Raise a sheet for `entry`: `open()` returns a promise that settles when it closes.
// `what` names it for the refusal, as in "The keyboard opens".
async function raiseSheet(entry, what, open) {
  const refused = sheetRefusal(entry);
  if (refused) throw new Error(`${what} ${refused}`);
  entry.sheet = what;
  entry.sheetTouch = entry.frame.__lastTouch;
  entry.focusSpent = focused(entry);
  try {
    return await open();
  } finally {
    entry.sheet = null;
  }
}

// The documented subset of read_metrics that `mac.metrics` packages receive. Fields are
// copied one by one, so volume names, interfaces and the host name stay private.
export function publicMetrics(raw) {
  if (!raw) return null;
  const number = value => typeof value === 'number' && Number.isFinite(value) ? value : null;
  return {
    at: number(raw.history?.at?.(-1)?.at) ?? Date.now(),
    cpu: number(raw.cpu),
    perCore: Array.isArray(raw.perCore) ? raw.perCore.map(number) : [],
    cores: number(raw.cores),
    gpu: number(raw.gpu),
    memory: {used: number(raw.memory), total: number(raw.capacity), swap: number(raw.swap)},
    network: {rx: number(raw.rx), tx: number(raw.tx)},
    uptime: number(raw.uptime),
    chip: typeof raw.model === 'string' ? raw.model.slice(0, 80) : null,
  };
}

// The dashboard's metrics poll hands each fresh sample here.
export function deliverMetrics(raw) {
  latestMetrics = publicMetrics(raw);
  for (const entry of frames.values())
    if (entry.ready && entry.metrics && granted(entry, 'mac.metrics')) post(entry, {type: 'metrics', metrics: latestMetrics});
}

// Suggestions a view offers while its keyboard is open: at most 10 rows of plain text,
// each with the view's own ID, and an optional note such as "No matches".
export const SUGGESTION_LIMIT = 10;
export function cleanSuggestions(value) {
  const list = Array.isArray(value) ? value : Array.isArray(value?.items) ? value.items : [];
  const items = [];
  for (const item of list) {
    if (items.length >= SUGGESTION_LIMIT) break;
    if (!item || typeof item !== 'object' || !['string', 'number'].includes(typeof item.id)) continue;
    const id = clean(item.id, 128), title = clean(item.title, 80).trim();
    if (!id || !title || items.some(seen => seen.id === id)) continue;
    items.push({id, title, detail: clean(item.detail, 120).trim()});
  }
  return {items, note: Array.isArray(value) ? '' : clean(value?.note, 160).trim()};
}
const SUGGEST_DELAY = 120; // ms of quiet typing before the view is asked

// The shared touch keyboard, branded with the package's own title so a view can't
// pass itself off as Dashledge or another widget. One sheet per frame.
// With `suggest: true` the view is sent what's typed and answers with rows for the
// sheet's left pane; the call then resolves with {text, id}, id null for the action key.
function openKeyboard(entry, options = {}) {
  if (entry.keyboard) return Promise.reject(new Error('The keyboard is already open'));
  const maxLength = Math.min(1024, Math.max(1, Math.floor(Number(options.maxLength)) || 256));
  const suggest = options.suggest === true;
  return new Promise(resolve => {
    const sheet = openTouchKeyboard({
      title: clean(options.title, 80) || entry.title,
      brand: entry.title,
      icon: '/widget-icon/' + encodeURIComponent(entry.kind),
      placeholder: clean(options.placeholder, 80) || 'Type here',
      actionLabel: clean(options.actionLabel, 16) || 'Done',
      maxLength,
      onSubmit: () => { finish(sheet.input.value, null); sheet.dialog.close(); },
    });
    sheet.input.value = clean(options.value, maxLength);
    let done = false;
    const finish = (value, id) => {
      if (done) return;
      done = true;
      clearTimeout(sheet.timer);
      // Free the frame's sheet before resolving, so the view may open the next one at once.
      entry.keyboard = null;
      if (value == null) return resolve(null);
      const text = clean(value, maxLength);
      resolve(suggest ? {text, id: id ?? null} : text);
    };
    sheet.dialog.addEventListener('close', () => finish(null));
    entry.keyboard = sheet;
    if (!suggest) return;
    sheet.seq = 0;
    sheet.choose = id => { finish(sheet.input.value, id); sheet.dialog.close(); };
    sheet.list = el('div', 'package-suggestions');
    sheet.list.setAttribute('role', 'group');
    sheet.list.setAttribute('aria-label', 'Suggestions');
    // A physical keyboard's arrows move between the field and the rows.
    const rows = () => [...sheet.list.children];
    const step = (event, from) => {
      if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
      const list = rows(), at = from ? list.indexOf(from) : -1;
      const next = event.key === 'ArrowDown' ? list[at + 1] : at > 0 ? list[at - 1] : sheet.input;
      if (!next) return;
      event.preventDefault();
      next.focus();
    };
    sheet.input.addEventListener('keydown', event => step(event, null));
    sheet.list.addEventListener('keydown', event => step(event, event.target.closest?.('.package-suggestion')));
    sheet.note = el('div', 'sp-library-status');
    sheet.note.setAttribute('role', 'status');
    sheet.content.append(sheet.list, sheet.note);
    const ask = () => {
      sheet.sent = sheet.input.value;
      post(entry, {type: 'keyboard', event: 'input', seq: ++sheet.seq, text: clean(sheet.input.value, maxLength)});
    };
    sheet.input.addEventListener('input', () => {
      clearTimeout(sheet.timer);
      if (sheet.input.value !== sheet.sent) sheet.timer = setTimeout(ask, SUGGEST_DELAY);
    });
    ask();
  });
}

// The view's rows for what was typed; an answer to anything but the latest text is dropped.
export function showSuggestions(entry, args) {
  const sheet = entry.keyboard;
  if (!sheet?.list || !Number.isInteger(args?.seq) || args.seq !== sheet.seq) return false;
  const {items, note} = cleanSuggestions({items: args.items, note: args.note});
  sheet.list.replaceChildren(...items.map(item => {
    const row = el('button', 'package-suggestion'), meta = el('span', 'sp-qmeta');
    row.type = 'button';
    meta.append(el('b', '', item.title));
    if (item.detail) meta.append(el('small', '', item.detail));
    row.append(meta);
    row.addEventListener('click', () => sheet.choose(item.id));
    return row;
  }));
  sheet.note.textContent = note;
  return true;
}

// `transfer` moves ArrayBuffers (images, stream frames) into the frame instead of copying.
function post(entry, message, transfer = []) {
  entry.frame.contentWindow?.postMessage({dashledge: 1, ...message}, '*', transfer);
}

// The image type of raw bytes, as Rust checked them: JPEG, PNG, GIF or WebP.
export function imageType(buffer) {
  const b = new Uint8Array(buffer, 0, Math.min(12, buffer.byteLength));
  if (b[0] === 0xff && b[1] === 0xd8) return 'image/jpeg';
  if (b[0] === 0x89 && b[1] === 0x50) return 'image/png';
  if (b[0] === 0x47 && b[1] === 0x49) return 'image/gif';
  if (b[8] === 0x57 && b[9] === 0x45) return 'image/webp';
  return 'application/octet-stream';
}

function track(entry, win) {
  if (!win || entry.window === win) return;
  if (entry.window) frames.delete(entry.window);
  entry.window = win;
  frames.set(win, entry);
}
// The registered frame a message came from, before its load event mapped it.
function claim(source) {
  for (const entry of entries) if (source && entry.frame.contentWindow === source) { track(entry, source); return entry; }
  return null;
}

// What the Reminders view may change of Dashledge's voice: its own alerts (on, how
// early) and mute. Voice, volume and quiet hours belong to Settings › Voice.
function reminderVoicePatch(value) {
  const v = value && typeof value === 'object' ? value : {};
  const patch = {};
  for (const key of ['enabled', 'muted']) if (typeof v[key] === 'boolean') patch[key] = v[key];
  if (typeof v.lead === 'number' && Number.isFinite(v.lead)) patch.lead = Math.max(0, Math.round(v.lead));
  return patch;
}

// Say a line in the user's voice (`speech` permission). Rust trims, caps and limits it.
async function speech(entry, name, args) {
  if (!onScreen(entry)) throw new Error('Widgets speak only while on screen');
  if (name === 'speech.say') {
    if (typeof args.text !== 'string' || !args.text.trim()) throw new Error('Give speech.say some text');
    return invoke('speech_line', {text: args.text.slice(0, 2000)});
  }
  if (name === 'speech.stop') return invoke('speech_stop_all');
  throw new Error('Unknown widget command');
}

// Apple Reminders for bundled views that declare `reminders`. Asking macOS for access,
// changing reminders and changing the voice happen only while the widget is on screen.
async function reminders(entry, name, args) {
  const visible = onScreen(entry);
  if (name === 'reminders.read') return invoke('reminders_read', {request: args.request === true && visible});
  if (name === 'reminders.changes') return invoke('reminders_changes');
  if (name === 'reminders.voice') return invoke('voice_settings');
  if (!visible) throw new Error('Reminders change only while the widget is on screen');
  if (name === 'reminders.complete') {
    if (typeof args.id !== 'string' || typeof args.completed !== 'boolean') throw new Error('Choose a reminder');
    return invoke('reminders_complete', {id: args.id, completed: args.completed});
  }
  if (name === 'reminders.add') {
    if (typeof args.title !== 'string' || !args.title.trim()) throw new Error('Type a reminder first');
    const text = key => typeof args[key] === 'string' ? args[key] : '';
    const priority = [1, 5, 9].includes(args.priority) ? args.priority : 0;
    // Rust trims and caps the title by character and checks the date and time.
    return invoke('reminders_create', {title: args.title, list: text('list') || null, due: text('due') || null, time: text('time') || null, priority});
  }
  if (name === 'reminders.voice.set') return invoke('voice_update', {patch: reminderVoicePatch(args.settings)});
  if (name === 'reminders.voice.settings') return raiseSheet(entry, 'Voice settings open', () => openSettingsAt({tab: 'Voice'}));
  if (name === 'reminders.voice.test') return invoke('voice_test', {patch: null});
  if (name === 'reminders.privacy') return invoke('reminders_privacy');
  throw new Error('Unknown widget command');
}

// Track a package frame. `commands` lists the collector commands, `touchCommands` the
// ones that also need the frame on screen and a fresh touch, `connectorCommands` and
// `connectorTouchCommands` the same for a plugin's connector, and `permissions`
// the capabilities its manifest declares; `schema` is its settings and `saved` this
// placement's stored values; `source` is its connection ID, which keys the options a
// `settings.choices` view offers. `openSettings()` opens this placement's settings editor;
// `saveSettings(values)` stores values the view itself changes (`settings.set`).
// Returns unregister(); `deliver(data)` sends a package feed's data, now or once ready,
// and `settings(saved)` sends the placement's changed settings to the live view.
export function registerFrame(frame, {viewer, feed, kind = '', title = '', commands = [], touchCommands = [], actions = [], permissions = [],
  schema = [], saved = {}, source = '', openSettings = null, saveSettings = null, colors = null, displayName = '', host = '', serverField = '', native = false,
  connectionType = '', connectorCommands = [], connectorTouchCommands = [], webview = null}) {
  const entry = {frame, viewer, feed, kind, title: clean(title, 64) || 'Widget', commands, touchCommands, actions, permissions, schema, source, connectionType,
    connectorCommands, connectorTouchCommands,
    settings: settingValues(schema, saved), openSettings, saveSettings, colors, displayName, host, serverField, native,
    serverName: '', window: null, data: null, ready: false, metrics: false, keyboard: null, sheet: null, sheetTouch: null, focusSpent: false,
    linkTouch: null, linkFocusSpent: false, webviewAddress: typeof webview?.address === 'string' ? webview.address : '', webviewReload: 0,
    streams: new Set(), media: new Set()};
  entries.add(entry);
  // Readiness comes from the view's `ready`, which each new document sends; load fires
  // after it, so it only maps the window.
  frame.addEventListener('load', () => track(entry, frame.contentWindow));
  // The user moved focus away; clicking back into the frame may raise a sheet again.
  frame.addEventListener('blur', () => { if (!entry.sheet) entry.focusSpent = false; entry.linkFocusSpent = false; });
  const unregister = () => {
    entries.delete(entry);
    if (entry.window) frames.delete(entry.window);
    entry.keyboard?.dialog.close();
    for (const stream of entry.streams) invoke('package_stream_close', {id: entry.feed, viewer: entry.viewer, stream}).catch(() => {});
    entry.streams.clear();
    for (const url of entry.media) invoke('package_media_close', {id: entry.feed, viewer: entry.viewer, url}).catch(() => {});
    entry.media.clear();
    webViews.forget(entry);
  };
  unregister.colors = next => {
    entry.colors = next || null;
    if (entry.ready) post(entry, {type: 'state', state: packageState(entry)});
  };
  unregister.settings = next => {
    entry.settings = settingValues(entry.schema, next);
    if (entry.ready && granted(entry, 'settings')) post(entry, {type: 'state', state: packageState(entry)});
  };
  unregister.deliver = data => {
    entry.data = data;
    const reported = entry.serverField ? readField(data.data, entry.serverField) : '';
    if (typeof reported === 'string' && reported.trim() && reported.trim() !== entry.serverName) {
      entry.serverName = reported.trim().slice(0, 80);
      if (entry.ready) post(entry, {type: 'state', state: packageState(entry)});
    }
    if (entry.ready) post(entry, {type: 'data', ...data});
  };
  unregister.entry = entry;
  return unregister;
}

// Which of the placement's connections a command names, as invoke arguments; none means the first.
const connectionIndex = value => (Number.isInteger(value) && value >= 0 && value < 20 ? {connection: value} : {});

// Bytes from a Tauri channel, whichever form the IPC delivered them in.
// A binary stream frame as an ArrayBuffer. On the Edge and in the preview the dashboard is
// a frame that reaches Tauri through its parent (common.js), so the Channel, and every
// ArrayBuffer it delivers, belong to the parent's realm: `instanceof ArrayBuffer` is false
// for them, and checking that alone dropped every video segment. Check the type tag.
const isArrayBuffer = body => Object.prototype.toString.call(body) === '[object ArrayBuffer]';
const toBuffer = body => isArrayBuffer(body) ? body
  : ArrayBuffer.isView(body) ? body.buffer.slice(body.byteOffset, body.byteOffset + body.byteLength)
  : Array.isArray(body) ? new Uint8Array(body).buffer : null;

// Open a declared stream. Rust relays its frames on a channel; each reaches the frame as
// {type: 'stream', stream, event, …}, binary frames by transfer. Events that arrive
// before Rust returns the stream's ID wait, so the view sees them after its reply.
async function openStream(entry, args) {
  const Channel = (window.__TAURI__ || (window.parent !== window && window.parent.__TAURI__))?.core?.Channel;
  if (!Channel) throw new Error('Open the dashboard in Campo-Deck');
  const params = {};
  for (const [key, value] of Object.entries(args?.params && typeof args.params === 'object' ? args.params : {}))
    if (['string', 'number'].includes(typeof value)) params[key] = String(value);
  let stream = null;
  const early = [];
  const forward = body => {
    const buffer = toBuffer(body);
    if (buffer) return post(entry, {type: 'stream', stream, event: 'binary', data: buffer}, [buffer]);
    if (!body || typeof body !== 'object') return;
    if (body.event === 'close') entry.streams.delete(stream);
    post(entry, {type: 'stream', stream, event: String(body.event), text: body.text, message: body.message, code: body.code,
      status: body.status, contentType: body.contentType});
  };
  const channel = new Channel();
  channel.onmessage = body => (stream === null ? early.length < 256 && early.push(body) : forward(body));
  stream = await invoke('package_stream_open', {id: entry.feed, viewer: entry.viewer, stream: String(args?.stream ?? ''), params,
    ...connectionIndex(args?.connection), channel});
  entry.streams.add(stream);
  queueMicrotask(() => early.splice(0).forEach(forward));
  return stream;
}

export async function handleMessage(entry, message) {
  switch (message.type) {
    case 'ready':
      entry.ready = true;
      entry.metrics = false;
      // A new document can't reach the clips the last one opened: release them.
      for (const url of entry.media) invoke('package_media_close', {id: entry.feed, viewer: entry.viewer, url}).catch(() => {});
      entry.media.clear();
      post(entry, {type: 'state', state: packageState(entry)});
      if (activityOf(entry) !== 'running') post(entry, {type: 'activity', level: activityOf(entry)});
      if (entry.data) post(entry, {type: 'data', ...entry.data});
      return;
    case 'gesture':
      entry.frame.__gestureVerdict = message.page === true;
      return;
    case 'swipe':
      // Only the page on screen turns: a view on a hidden page can't move the Edge, and
      // one that turns away from itself is then off screen.
      if ((message.step === 1 || message.step === -1) && onScreen(entry))
        window.dispatchEvent(new CustomEvent('edgepageswipe', {detail: message.step}));
      return;
    case 'pagepicker':
      if (onScreen(entry) && (touchedRecently(entry) || focused(entry)))
        window.dispatchEvent(new CustomEvent('edgepagepicker'));
      return;
    case 'lift': {
      // A mouse drag inside the view, in its coordinates. Map it to the dashboard's.
      const points = [message.from, message.to];
      // Only a drag the user made: in the preview the clicked frame holds keyboard focus.
      if (!onScreen(entry) || !(touchedRecently(entry) || focused(entry))) return;
      if (!points.every(p => Array.isArray(p) && p.length === 2 && p.every(Number.isFinite))) return;
      const frame = entry.frame, rect = frame.getBoundingClientRect();
      if (!rect.width || !rect.height || !frame.offsetWidth || !frame.offsetHeight) return;
      const [[x0, y0], [x1, y1]] = points.map(([x, y]) => [
        rect.left + (x + frame.clientLeft) * rect.width / frame.offsetWidth,
        rect.top + (y + frame.clientTop) * rect.height / frame.offsetHeight]);
      window.__edgeLift?.(x0, y0, x1, y1);
      return;
    }
    case 'focus-window':
      // The SDK asks while handling a tap on a text field, which the host just forwarded.
      if (onScreen(entry) && touchedRecently(entry)) invoke('focus_window').catch(() => {});
      return;
    case 'command': {
      const reply = (value, error) => post(entry, {type: 'reply', id: message.id, value, error});
      try {
        // A command that changes what the Mac shows or does runs only on screen, right
        // after a touch in this frame or with keyboard focus in it (`touchCommands`).
        if (entry.commands.includes(message.name) && entry.touchCommands?.includes(message.name)) {
          const refusal = touchCommandRefusal(entry);
          if (refusal) return reply(undefined, refusal);
        }
        // A collector command the manifest declares; the host checks it again.
        if (entry.commands.includes(message.name))
          return reply(await invoke('widget_command', {id: entry.feed, viewer: entry.viewer, name: message.name, args: message.args ?? null}));
        // A declarative action: the host checks it against the manifest again.
        if (message.name === 'action' && entry.actions.includes(message.args?.id)) {
          const args = message.args.args && typeof message.args.args === 'object' ? message.args.args : {};
          return reply(await invoke('package_action', {id: entry.feed, viewer: entry.viewer, action: message.args.id, args,
            ...connectionIndex(message.args.connection)}));
        }
        // Capabilities, each only when the manifest declares it.
        if (message.name === 'settings.open' && granted(entry, 'settings') && entry.openSettings)
          return reply(savedForView(entry, await raiseSheet(entry, 'Settings open', () => entry.openSettings())));
        if (message.name === 'keyboard.open' && granted(entry, 'keyboard'))
          return reply(await raiseSheet(entry, 'The keyboard opens',
            () => openKeyboard(entry, message.args && typeof message.args === 'object' ? message.args : {})));
        // Rows for the open keyboard's latest text, when the view opened it with suggestions.
        if (message.name === 'keyboard.suggest' && granted(entry, 'keyboard'))
          return reply(showSuggestions(entry, message.args && typeof message.args === 'object' ? message.args : {}));
        // The view changes some of its own placement's settings, after a tap in it on screen.
        if (message.name === 'settings.set' && granted(entry, 'settings') && entry.saveSettings)
          return reply(setSettings(entry, message.args?.values));
        // Options for one of the package's own dynamic settings, kept for the settings editor.
        if (message.name === 'settings.offer' && granted(entry, 'settings.choices')) {
          const setting = entry.schema.find(item => item.id === message.args?.setting && item.dynamic);
          if (!setting) return reply(undefined, 'Not a dynamic setting');
          storeChoices(entry.kind, entry.source, setting.id, cleanOptions(message.args.options));
          return reply(true);
        }
        if (message.name.startsWith('reminders.') && granted(entry, 'reminders'))
          return reply(await reminders(entry, message.name, message.args && typeof message.args === 'object' ? message.args : {}));
        // images: Rust checks the path against the manifest's patterns and the bytes; the
        // frame gets them by transfer and shows them from its own blob: URL.
        if (message.name === 'image' && granted(entry, 'images')) {
          const path = typeof message.args?.path === 'string' ? message.args.path.slice(0, 2048) : '';
          const keepUntil = Number(message.args?.keepUntil);
          const bytes = await invoke('package_image', {id: entry.feed, viewer: entry.viewer, path, fresh: message.args?.fresh === true,
            ...connectionIndex(message.args?.connection), ...(Number.isFinite(keepUntil) && keepUntil > 0 ? {keepUntil} : {})});
          const buffer = bytes instanceof ArrayBuffer ? bytes : new Uint8Array(bytes).buffer;
          return post(entry, {type: 'reply', id: message.id, value: {type: imageType(buffer), bytes: buffer}}, [buffer]);
        }
        // media: a clip the manifest's `media` patterns allow. Rust downloads it once into
        // its cache and answers with a /widget-media/ URL the frame's <video> plays in byte
        // ranges; the bytes never cross the bridge.
        if (message.name === 'media.open' && granted(entry, 'media')) {
          if (entry.media.size >= 8) return reply(undefined, 'Media limit: this placement may keep at most 8 clips open.');
          const path = typeof message.args?.path === 'string' ? message.args.path.slice(0, 2048) : '';
          const keepUntil = Number(message.args?.keepUntil);
          const opened = await invoke('package_media_open', {id: entry.feed, viewer: entry.viewer, path,
            ...connectionIndex(message.args?.connection), ...(Number.isFinite(keepUntil) && keepUntil > 0 ? {keepUntil} : {})});
          const url = typeof opened?.url === 'string' && opened.url.startsWith('/widget-media/') ? opened.url : '';
          if (!url) return reply(undefined, 'Campo-Deck couldn’t open that clip');
          entry.media.add(url);
          return reply({url, type: String(opened.type || ''), size: Number(opened.size) || 0});
        }
        if (message.name === 'media.close' && granted(entry, 'media')) {
          const url = message.args?.url;
          if (!entry.media.delete(url)) return reply(false);
          await invoke('package_media_close', {id: entry.feed, viewer: entry.viewer, url});
          return reply(true);
        }
        // audio: long-form audio Dashledge plays in its hidden player, streamed in byte
        // ranges from the manifest's `media` routes. Starting it (or resuming it) makes
        // sound, so it needs the frame on screen and a fresh touch; seeking, skipping, the
        // rate and the sleep timer need it on screen; pausing and stopping don't. Rust lets
        // only the package that started it control it.
        if (message.name === 'audio.play' && granted(entry, 'audio')) {
          const refusal = touchCommandRefusal(entry);
          if (refusal) return reply(undefined, refusal);
          const args = message.args && typeof message.args === 'object' ? message.args : {};
          return reply(await invoke('package_audio_open', {id: entry.feed, viewer: entry.viewer,
            tracks: Array.isArray(args.tracks) ? args.tracks.slice(0, 512) : [], position: Number(args.position) || 0, rate: Number(args.rate) || 1,
            key: String(args.key ?? '').slice(0, 200), meta: args.meta && typeof args.meta === 'object' ? args.meta : {}, ...connectionIndex(args.connection)}));
        }
        if (message.name === 'audio.control' && granted(entry, 'audio')) {
          const op = String(message.args?.op ?? '');
          const refusal = audioRefusal(entry, op);
          if (refusal) return reply(undefined, refusal);
          const value = message.args?.value;
          return reply(await invoke('package_audio_control', {id: entry.feed, viewer: entry.viewer, op,
            value: typeof value === 'number' && Number.isFinite(value) ? value : null}));
        }
        if (message.name === 'audio.state' && granted(entry, 'audio'))
          return reply(await invoke('package_audio_state', {id: entry.feed, viewer: entry.viewer}));
        // stream: a WebSocket the manifest declares, opened by Rust on the connection.
        if (message.name === 'stream.open' && granted(entry, 'stream')) return reply(await openStream(entry, message.args));
        if ((message.name === 'stream.send' || message.name === 'stream.close') && granted(entry, 'stream')) {
          const stream = message.args?.stream;
          if (!entry.streams.has(stream)) return reply(undefined, 'That stream is closed');
          if (message.name === 'stream.close') {
            entry.streams.delete(stream);
            return reply(await invoke('package_stream_close', {id: entry.feed, viewer: entry.viewer, stream}) ?? true);
          }
          return reply(await invoke('package_stream_send', {id: entry.feed, viewer: entry.viewer, stream, text: String(message.args?.text ?? '')}) ?? true);
        }
        // webview: the page the placement's address setting names, laid over the frame.
        if (message.name.startsWith('webview.') && granted(entry, 'webview') && entry.webviewAddress)
          return reply(await webview(entry, message.name, message.args && typeof message.args === 'object' ? message.args : {}));
        // links: a page the manifest's `links` allow, in the user's browser.
        if (message.name === 'link.open' && granted(entry, 'links')) return reply(await openLink(entry, message.args));
        if (message.name === 'music.link' && granted(entry, 'music.services')) return reply(await musicLink(entry, message.args));
        if (message.name === 'music.linked' && granted(entry, 'music.services'))
          return reply(await invoke('package_music_linked', {id: entry.feed, viewer: entry.viewer, service: Number(message.args?.service) || 0, household: String(message.args?.household ?? '').slice(0, 80)}));
        if (message.name.startsWith('speech.') && granted(entry, 'speech'))
          return reply(await speech(entry, message.name, message.args && typeof message.args === 'object' ? message.args : {}));
        if (message.name === 'mac.metrics' && granted(entry, 'mac.metrics')) return reply(latestMetrics);
        // A command the package's connector declares; Rust checks it again and waits for the answer.
        // One that changes what the server does, such as stopping a container, needs the same
        // touch as a collector's (`connectorTouchCommands`, from `connector.touchCommands`).
        if (entry.connectorCommands?.includes(message.name)) {
          if (entry.connectorTouchCommands?.includes(message.name)) {
            const refusal = touchCommandRefusal(entry);
            if (refusal) return reply(undefined, refusal);
          }
          return reply(await invoke('package_command', {id: entry.feed, viewer: entry.viewer, name: message.name, args: message.args ?? null}));
        }
        if (message.name === 'mac.subscribe' && granted(entry, 'mac.metrics')) {
          entry.metrics = true;
          return reply(latestMetrics);
        }
        reply(undefined, 'Unknown widget command');
      } catch (error) {
        reply(undefined, String(error));
      }
    }
  }
}

if (typeof window !== 'undefined') {
  window.addEventListener('message', event => {
    if (event.data?.dashledge !== 1) return;
    const entry = frames.get(event.source) || claim(event.source);
    if (!entry) return;
    handleMessage(entry, event.data);
  });
  // Check now in a settings editor, in this window or another: ask the live views of
  // that widget and connection to look again.
  onRefreshRequest((kind, source) => {
    for (const entry of entries)
      if (entry.ready && entry.kind === kind && entry.source === source && granted(entry, 'settings.choices')) post(entry, {type: 'refresh'});
  });
  // Theme changes reach every package view.
  onShownGeneral(() => {
    for (const entry of frames.values()) post(entry, {type: 'state', state: packageState(entry)});
  });
}

// The page holding these frames was hidden.
export function blurFrames(root) {
  for (const frame of root?.querySelectorAll('iframe') || []) {
    const entry = frames.get(frame.contentWindow);
    if (entry) post(entry, {type: 'blur'});
    else if (frame.contentDocument) frame.contentWindow.dispatchEvent(new frame.contentWindow.Event('blur'));
  }
}

// How much the page holding a frame may do (`ui/page-activity.js`).
const activityOf = entry => entry.frame.closest?.('[data-activity]')?.dataset.activity || 'running';
export function paceFrames(root, level) {
  for (const entry of entries) if (entry.ready && root.contains(entry.frame)) post(entry, {type: 'activity', level});
}

export const isPackageWindow = win => frames.has(win);
