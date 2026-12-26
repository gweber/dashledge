import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync, existsSync} from 'node:fs';
import {needsYou, overviewCounts} from '../ui/overview.js';
import {widgetState} from '../ui/widget-state.js';
import {settingsTarget} from '../ui/settings-route.js';
import {recordPackage} from '../ui/widget-catalog.js';
import {initial, makePage, slot} from '../ui/model.js';

// Bundled manifests, as packageInfo has them in the app.
const manifest = kind => {
  const path = new URL('../widgets/packages/' + kind + '/widget.json', import.meta.url);
  return existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : null;
};
const bundledNeedsSource = config => s => !!manifest(s.kind)?.sources && !config.sources.some(x => x.kind === s.kind && x.id === s.source);
const status = {apiVersion: 2, id: 'plugin.status', title: 'Status', tier: 'declarative', origin: 'installed', version: '1.0.0',
  sources: {min: 1, max: 1}, view: {entry: 'index.html'}};

function options(config, extra = {}) {
  return {stateOf: kind => widgetState(config, kind, {bundled: manifest(kind), market: extra.market?.[kind] || null}),
    titleOf: kind => config.plugins.find(p => p.id === kind)?.title || kind, bundledNeedsSource: bundledNeedsSource(config), ...extra};
}
// A layout of Mac widgets: nothing in it needs a connection.
function quiet() {
  const config = initial();
  config.pages = [makePage('Home', 'Three', ['cpu', 'clock', 'photos'])];
  return config;
}

test('a layout of working widgets needs nothing, and preview mode isn’t a problem', () => {
  const config = quiet();
  assert.deepEqual(needsYou(config, options(config, {display: {enabled: false, connected: false, touch: {state: 'off'}}})), []);
  recordPackage(config, status);
  assert.deepEqual(needsYou(config, options(config)), [], 'an installed widget that isn’t placed doesn’t need a connection yet');
});

test('an unconnected widget placed twice is one row whose route opens its connection form', () => {
  const config = quiet();
  recordPackage(config, status);
  config.pages.push(makePage('Servers', 'Two'));
  config.pages[0].slots[1] = {...slot('plugin.status')};
  config.pages[1].slots[0] = {...slot('plugin.status')};
  const rows = needsYou(config, options(config));
  assert.equal(rows.length, 1);
  assert.equal(rows[0].title, 'Status isn’t connected');
  assert.match(rows[0].detail, /^Home · Section 2 and Servers · Section 1 show “Connect Status”/);
  assert.deepEqual(settingsTarget(config, rows[0].action.route), {tab: 'Widget Studio', widget: 'plugin.status', connect: true});
});

test('a placement without a chosen connection is a tile row when the widget has connections', () => {
  const config = quiet();
  recordPackage(config, status);
  config.sources.push({id: 'c1', kind: 'plugin.status', name: '', address: 'http://status.local/'});
  config.pages[0].slots[1] = {...slot('plugin.status'), source: 'c1'};
  config.pages[0].slots[2] = {...slot('plugin.status'), source: ''};
  const rows = needsYou(config, options(config));
  assert.deepEqual(rows.map(row => row.id), ['tile:' + config.pages[0].slots[2].id]);
  assert.deepEqual(settingsTarget(config, rows[0].action.route), {tab: 'Layouts', page: config.pages[0].id, index: 2});
  assert.equal(overviewCounts(config, bundledNeedsSource(config)).fixes, 1);
});

test('a pulled package is one row, not a widget row and a tile row', () => {
  const config = quiet();
  recordPackage(config, status);
  config.plugins.find(p => p.id === 'plugin.status').disabled = 'Leaks keys.';
  config.pages[0].slots[1] = {...slot('plugin.status')};
  const rows = needsYou(config, options(config));
  assert.deepEqual(rows.map(row => row.id), ['widget:plugin.status']);
  assert.equal(rows[0].title, 'Status was pulled');
  assert.deepEqual(settingsTarget(config, rows[0].action.route), {tab: 'Marketplace', widget: 'plugin.status'});
});

test('updates are listed after what’s broken', () => {
  const config = quiet();
  recordPackage(config, status);
  recordPackage(config, {...status, id: 'plugin.other', title: 'Other', sources: undefined});
  config.pages[0].slots[1] = {...slot('plugin.status')};
  const market = {'plugin.other': {update: '1.1.0', updateAdds: ['images']}};
  const rows = needsYou(config, options(config, {market}));
  assert.deepEqual(rows.map(row => row.id), ['widget:plugin.status', 'widget:plugin.other']);
  assert.equal(rows[1].action.label, 'Review update');
});

test('an update doesn’t hide a tile that still needs a connection chosen', () => {
  const config = quiet();
  recordPackage(config, status);
  config.sources.push({id: 'c1', kind: 'plugin.status', name: '', address: 'http://status.local/'});
  config.pages[0].slots[1] = {...slot('plugin.status')};
  const rows = needsYou(config, options(config, {market: {'plugin.status': {update: '1.1.0', updateAdds: []}}}));
  assert.deepEqual(rows.map(row => row.id), ['tile:' + config.pages[0].slots[1].id, 'widget:plugin.status']);
});

test('Mac access is listed only when a placed widget, or direct touch, needs it', () => {
  const config = quiet();
  const access = {photos: 'denied', calendars: 'denied', inputMonitoring: 'denied'};
  let rows = needsYou(config, options(config, {access, display: {enabled: false}}));
  assert.deepEqual(rows.map(row => row.id), ['access:photos'], 'Calendars has no placed widget; touch is released in preview');
  assert.deepEqual(rows[0].action, {label: 'Open System Settings', privacy: 'photos'});
  config.pages[0].slots[2] = slot('clock');
  rows = needsYou(config, options(config, {access, display: {enabled: true, connected: true, touch: {state: 'needsPermission'}}}));
  assert.deepEqual(rows.map(row => row.id), ['access:inputMonitoring'], 'one Input Monitoring row, not two');
  rows = needsYou(config, options(config, {access: {}, display: {enabled: true, connected: true, touch: {state: 'needsPermission'}}, directTouch: true}));
  assert.deepEqual(rows.map(row => row.id), ['touch']);
  rows = needsYou(config, options(config, {access, display: {enabled: true, connected: true, touch: {state: 'needsPermission'}}, directTouch: false}));
  assert.deepEqual(rows, [], 'direct touch off');
});

// Linux has no Privacy & Security: the fix is the udev rule on Display & touch.
test('on Linux, touch without access points at Display & touch, not System Settings', () => {
  const config = quiet();
  const rows = needsYou(config, options(config, {access: {}, os: 'linux',
    display: {enabled: true, connected: true, touch: {state: 'needsPermission'}}, directTouch: true}));
  assert.deepEqual(rows.map(row => row.id), ['touch']);
  assert.deepEqual(rows[0].action, {label: 'Display & touch', route: {tab: 'Display'}});
  assert.doesNotMatch(rows[0].title + rows[0].detail, /macOS|System Settings|Input Monitoring/);
});

test('on Windows, a touchscreen mapped elsewhere points at Set up touch; no touchscreen is no problem', () => {
  const config = quiet();
  const rows = touch => needsYou(config, options(config, {access: {}, os: 'windows', directTouch: true,
    display: {enabled: true, connected: true, touch}}));
  const elsewhere = rows({state: 'needsMapping', detail: 'Display 1'});
  assert.deepEqual(elsewhere.map(row => row.id), ['touch']);
  assert.match(elsewhere[0].title, /Display 1/);
  assert.deepEqual(elsewhere[0].action, {label: 'Display & touch', route: {tab: 'Display'}});
  assert.doesNotMatch(elsewhere[0].title + elsewhere[0].detail, /macOS|System Settings|Input Monitoring|Direct touch/);
  // A plain display with no touchscreen, or touch that works, isn't something to fix.
  assert.deepEqual(rows({state: 'failed', detail: 'Windows doesn’t see the Edge’s touchscreen.'}), []);
  assert.deepEqual(rows({state: 'on'}), []);
  // Nor while Dashledge isn't on the Edge.
  assert.deepEqual(needsYou(config, options(config, {access: {}, os: 'windows',
    display: {enabled: false, connected: true, touch: {state: 'needsMapping', detail: 'Display 1'}}})), []);
});

test('the Dock lock’s permission is listed only while the lock is on', () => {
  const config = quiet();
  const access = {dockControl: 'denied', inputMonitoring: 'denied'};
  let rows = needsYou(config, options(config, {access, display: {enabled: false}, dockLock: false}));
  assert.deepEqual(rows, [], 'the lock is off, and touch is released');
  rows = needsYou(config, options(config, {access, display: {enabled: false}, dockLock: true}));
  assert.deepEqual(rows.map(row => row.id), ['access:dockControl']);
  assert.deepEqual(rows[0].action, {label: 'Open System Settings', privacy: 'dockControl'});
  rows = needsYou(config, options(config, {access: {inputMonitoring: 'denied'}, display: {enabled: true, connected: true, touch: {state: 'on'}}, dockLock: true}));
  assert.deepEqual(rows.map(row => row.id), ['access:inputMonitoring'], 'direct touch still owns Input Monitoring');
});

test('an Edge that isn’t connected is listed; every route leads somewhere', () => {
  const config = initial();
  const rows = needsYou(config, options(config, {display: {enabled: true, connected: false}}));
  assert.equal(rows[0].id, 'display');
  for (const row of rows) if (row.action.route) assert.ok(settingsTarget(config, row.action.route), row.id + ' leads somewhere');
});

test('the Edge row names the system that doesn’t see the display', () => {
  const config = initial();
  const detail = os => needsYou(config, options(config, {display: {enabled: true, connected: false}, os}))[0].detail;
  assert.match(detail('macos'), /but macOS doesn’t/);
  assert.match(detail('windows'), /but Windows doesn’t/);
  assert.match(detail('linux'), /but your computer doesn’t/);
});

test('a saved main or only display says Campo-Deck won’t fill it, not that it’s missing', () => {
  const config = initial();
  const row = (refused, os) => needsYou(config, options(config, {display: {enabled: true, connected: false, refused}, os}))[0];
  assert.equal(row('main', 'windows').title, 'Choose the Edge’s display');
  assert.match(row('main', 'windows').detail, /doesn’t fill your main display, so you can always get back to Windows/);
  assert.match(row('only', 'linux').detail, /doesn’t fill your only display, so you can always get back to your computer/);
  assert.deepEqual(row('only', 'linux').action.route, {tab: 'Display'});
});

test('the Pages card counts pages, widgets and tiles that need a fix', () => {
  const config = quiet();
  config.pages.push(makePage('Media', 'Two', ['unwired']));
  // A tile counts as a fix when the check says it needs a connection.
  assert.deepEqual(overviewCounts(config, s => s.kind === 'unwired'), {pages: 2, widgets: 4, fixes: 1});
});
