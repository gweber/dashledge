import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {marketplaceGroups, pluginStatus, pluginAction, pluginCanRemove, submissionSteps, isFirstParty, pluginPublisher, autoUpdateText, listingImage, listingInitial} from '../ui/marketplace.js';

const plugin = (over = {}) => ({id: 'plugin.alice.queue', title: 'Queue', publisher: 'alice', summary: 'Downloads now.',
  category: 'Music & media', available: '1.1.0', versions: [{version: '1.1.0', published: 0}], ...over});

test('plugins group by category, search across text, and updates come first', () => {
  const view = {plugins: [
    plugin(),
    plugin({id: 'plugin.bob.docker', title: 'Docker hosts', publisher: 'bob', category: 'Servers & storage', installed: '1.0.0', origin: 'marketplace', update: '1.1.0', updateAdds: []}),
    plugin({id: 'plugin.bob.misc', title: 'Misc', category: undefined}),
  ]};
  const {attention, groups} = marketplaceGroups(view);
  assert.deepEqual(attention.map(p => p.id), ['plugin.bob.docker']);
  assert.deepEqual(groups.map(([name]) => name), ['Music & media', 'Servers & storage', 'Other'], 'Other sorts last');
  assert.deepEqual(marketplaceGroups(view, 'BOB docker').groups.flatMap(([, list]) => list.map(p => p.id)), ['plugin.bob.docker']);
  assert.deepEqual(marketplaceGroups(view, 'nothing here').groups, []);
});

test('Marketplace sections follow the order of installed widgets, then other categories, then Other', () => {
  const view = {plugins: ['Sports', 'Productivity', 'Servers & storage', 'Music & media', undefined, 'AI & development', 'Home']
    .map((category, i) => plugin({id: 'plugin.alice.p' + i, title: 'P' + i, category}))};
  assert.deepEqual(marketplaceGroups(view).groups.map(([name]) => name),
    ['Music & media', 'Productivity', 'Servers & storage', 'AI & development', 'Home', 'Sports', 'Other']);
});

test('each plugin shows where it stands and offers the right action', () => {
  assert.equal(pluginStatus(plugin()), null);
  assert.deepEqual(pluginAction(plugin()), {label: 'Install', version: '1.1.0'});

  const quiet = plugin({installed: '1.0.0', origin: 'marketplace', update: '1.1.0', updateAdds: []});
  assert.equal(pluginStatus(quiet).label, 'Update available');
  assert.deepEqual(pluginAction(quiet), {label: 'Update', version: '1.1.0'});

  const asks = {...quiet, updateAdds: [{kind: 'host', value: 'https://api.example.com'}]};
  assert.equal(pluginStatus(asks).label, 'Update needs approval');
  assert.equal(pluginAction(asks).label, 'Review update');

  const pulled = plugin({installed: '1.0.0', origin: 'marketplace', pulled: 'Leaks keys.'});
  assert.equal(pluginStatus(pulled).tone, 'danger');
  assert.match(pluginStatus(pulled).text, /Leaks keys/);
  assert.deepEqual(pluginAction(pulled), {label: 'Install 1.1.0', version: '1.1.0'});

  const fromFile = plugin({installed: '1.1.0', origin: 'installed'});
  assert.equal(pluginStatus(fromFile).label, 'Unverified');
  assert.equal(pluginAction(fromFile).label, 'Replace with Plugin Directory version');

  const unpacked = plugin({installed: '1.1.0', origin: 'unpacked'});
  assert.equal(pluginStatus(unpacked).label, 'Unpacked');
  assert.equal(pluginAction(unpacked), null, 'an author’s folder is never replaced from here');

  const newer = plugin({available: null});
  assert.equal(pluginStatus(newer).label, 'Needs a newer Campo-Deck');
  assert.match(pluginStatus(newer).text, /in Updates & about/, 'the app updater is in Updates & about');
  assert.equal(pluginAction(newer), null);
  assert.equal(pluginAction(plugin({installed: '1.1.0', origin: 'marketplace'})), null, 'up to date');
});

test('the submission sheet walks the author from release to review', () => {
  const steps = submissionSteps({id: 'plugin.alice.queue', version: '1.2.0', size: 20481, sha256: 'abcdef0123456789',
    listing: {source: {repo: 'alice/queue', tag: 'v1.2.0', asset: 'queue-1.2.0.zip'}}});
  assert.equal(steps.length, 4);
  assert.equal(steps[0], 'Saved queue-1.2.0.zip (21 KiB, sha256 abcdef012345…).');
  assert.match(steps[1], /tagged v1\.2\.0 in github\.com\/alice\/queue and attach queue-1\.2\.0\.zip/);
  assert.match(steps[2], /listings\/plugin\.alice\.queue\/1\.2\.0\.json/);
});

test('installed plugins can be removed from the Marketplace, but not an author’s folder', () => {
  assert.equal(pluginCanRemove(plugin()), false, 'nothing to remove');
  assert.equal(pluginCanRemove(plugin({installed: '1.0.0', origin: 'marketplace'})), true);
  assert.equal(pluginCanRemove(plugin({installed: '1.0.0', origin: 'installed', pulled: 'x'})), true, 'a pulled or file-installed copy too');
  assert.equal(pluginCanRemove(plugin({installed: '1.0.0', origin: 'unpacked'})), false);
});

test('Dashledge’s own plugins say so, but only when they come from the Marketplace', () => {
  const own = plugin({id: 'plugin.dashledge.download-clients', publisher: 'dgruhin-hrizn'});
  assert.equal(pluginPublisher(own), 'Dashledge');
  assert.equal(pluginPublisher(plugin()), 'alice', 'everyone else is shown by their GitHub login');
  assert.equal(isFirstParty('plugin.dashledge.download-clients'), true);
  assert.equal(isFirstParty('plugin.dashledge.download-clients', 'installed'), false, 'a copy from a file is unverified');
  assert.equal(isFirstParty('plugin.dashledge.download-clients', 'unpacked'), false, 'so is an author’s folder');
  assert.equal(isFirstParty('plugin.dashledgex.queue'), false);
  assert.equal(isFirstParty('plugin.alice.dashledge'), false);
});

test('the Marketplace header says whether widgets update on their own, set in Updates & about', () => {
  assert.equal(autoUpdateText(true), 'Widgets update automatically');
  assert.equal(autoUpdateText(false), 'Widget updates wait for you');
  assert.equal(autoUpdateText(undefined), '', 'nothing until the catalog loads');
});

// Just enough DOM for listingImage.
const fakeEl = (tag, cls = '', text = '') => ({tag, className: cls, textContent: text, children: [], dataset: {}, attributes: {},
  setAttribute(name, value) { this.attributes[name] = String(value); },
  append(...nodes) { this.children.push(...nodes); },
  replaceChildren(...nodes) { this.children = [...nodes]; }});
const settle = () => new Promise(resolve => setTimeout(resolve, 0));
const deferred = () => { let resolve, reject; const promise = new Promise((a, b) => { resolve = a; reject = b; }); return {promise, resolve, reject}; };

test('a listing icon holds a skeleton in its box until the image is ready, and is reused on redraw', async () => {
  const pending = deferred(), asked = [];
  const ui = {el: fakeEl, images: new Map(), invoke: (command, args) => { asked.push([command, args]); return pending.promise; }};
  const box = listingImage(ui, 'icons/plugin.alice.queue/1.0.0.png', {cls: 'market-icon', fallback: 'Q'});
  assert.equal(box.className, 'market-icon market-art');
  assert.equal(box.dataset.state, 'pending');
  assert.deepEqual(box.children, [], 'no image element, so no broken-image glyph, while it loads');
  const again = listingImage(ui, 'icons/plugin.alice.queue/1.0.0.png', {cls: 'market-icon', fallback: 'Q'});
  assert.equal(again.dataset.state, 'pending');
  pending.resolve('data:image/png;base64,AA==');
  await settle();
  for (const b of [box, again]) {
    assert.equal(b.dataset.state, 'ready');
    assert.equal(b.children[0].tag, 'img');
    assert.equal(b.children[0].src, 'data:image/png;base64,AA==');
  }
  assert.equal(asked.length, 1, 'one request per image per session');
  const redrawn = listingImage(ui, 'icons/plugin.alice.queue/1.0.0.png', {cls: 'market-icon large', fallback: 'Q'});
  assert.equal(redrawn.dataset.state, 'ready', 'an image already here shows at once, without a skeleton');
  assert.equal(asked.length, 1);
});

test('a listing icon that fails shows the plugin initial in the same box', async () => {
  const ui = {el: fakeEl, images: new Map(), invoke: () => Promise.reject(new Error('Could not reach the Plugin Directory.'))};
  const box = listingImage(ui, 'icons/plugin.alice.queue/1.0.0.png', {cls: 'market-icon', fallback: listingInitial('queue')});
  await settle();
  assert.equal(box.dataset.state, 'failed');
  assert.deepEqual(box.children.map(c => [c.tag, c.className, c.textContent]), [['span', 'market-initial', 'Q']]);
  const shot = listingImage(ui, 'screenshots/plugin.alice.queue/1.png', {cls: 'market-shot', alt: 'Queue screenshot 1'});
  await settle();
  assert.equal(shot.dataset.state, 'failed');
  assert.deepEqual(shot.children, [], 'a screenshot keeps a plain tile');
  assert.equal(shot.attributes['aria-label'], 'Queue screenshot 1');
  // A broken image that Rust returned anyway also falls back.
  const odd = listingImage({...ui, images: new Map(), invoke: () => Promise.resolve('data:image/png;base64,')}, 'icons/x.png', {cls: 'market-icon', fallback: 'X'});
  await settle();
  odd.children[0].onerror();
  assert.equal(odd.dataset.state, 'failed');
  assert.equal(odd.children[0].textContent, 'X');
});

test('listing initials and the skeleton style', () => {
  assert.equal(listingInitial('queue'), 'Q');
  assert.equal(listingInitial('  ☆ élan'), 'É');
  assert.equal(listingInitial('3D printer'), '3');
  assert.equal(listingInitial(''), '?');
  const css = readFileSync(new URL('../ui/settings.css', import.meta.url), 'utf8');
  const rules = css.split('\n').filter(line => /market-(art|icon|shot|initial|pulse)/.test(line)).join('\n');
  assert.doesNotMatch(rules, /gradient/, 'no gradient over a loading image');
  assert.match(css, /prefers-reduced-motion:reduce\)\{\.market-art\[data-state=pending\]\{animation:none\}/);
  assert.match(css, /\.market-icon \{width:40px;height:40px/, 'the box keeps the icon size while loading');
});
