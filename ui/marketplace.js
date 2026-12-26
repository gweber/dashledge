// The Marketplace tab in Settings: reviewed plugins from Dashledge's registry.
// Rust fetches and verifies the signed catalog, downloads and checks every package,
// and installs only bytes it verified (src-tauri/src/marketplace.rs). This page only
// shows what Rust returns and asks it to act.
import {packageFacts, grantSummary} from './package-manifest.js';
import {categories} from './widget-catalog.js';

// First-party plugins: built and released by Dashledge from dashledge-official-plugins.
// The registry admits only Dashledge maintainers under this prefix, so a plugin from the
// signed catalog with this ID is Dashledge's own. A copy installed from a file or loaded
// from a folder is not: it shows as Unverified or Unpacked like any other.
export const FIRST_PARTY = 'plugin.dashledge.';
export const isFirstParty = (id, origin = 'marketplace') => origin === 'marketplace' && typeof id === 'string' && id.startsWith(FIRST_PARTY);

// Who a catalog plugin is by. Every catalog entry comes from the signed catalog.
export const pluginPublisher = plugin => isFirstParty(plugin.id) ? 'Dashledge' : plugin.publisher;

// Group the catalog's plugins by category, filtered by a search query, with the
// plugins that need attention (updates, pulled versions, a bundled widget's replacement
// that `waiting` names) listed first.
export function marketplaceGroups(view, query = '', waiting = () => false) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = plugin => {
    const text = [plugin.title, plugin.summary, plugin.publisher, plugin.category, plugin.id].filter(Boolean).join(' ').toLowerCase();
    return words.every(word => text.includes(word));
  };
  const plugins = (view?.plugins || []).filter(matches);
  const attention = plugins.filter(p => p.update || p.pulled || (!p.installed && waiting(p.id)));
  const groups = new Map();
  for (const plugin of plugins) {
    const category = plugin.category || 'Other';
    if (!groups.has(category)) groups.set(category, []);
    groups.get(category).push(plugin);
  }
  // Installed widgets' order (widget-catalog.js), then other categories alphabetically, then Other.
  const known = Object.keys(categories), rank = name => name === 'Other' ? Infinity : known.includes(name) ? known.indexOf(name) : known.length;
  const sorted = [...groups].sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b));
  for (const [, list] of sorted) list.sort((a, b) => a.title.localeCompare(b.title));
  return {attention, groups: sorted};
}

// One short status for a plugin card.
export function pluginStatus(plugin) {
  if (plugin.pulled) return {label: 'Pulled', tone: 'danger', text: 'This version was pulled: ' + plugin.pulled};
  if (plugin.update) return plugin.updateAdds?.length
    ? {label: 'Update needs approval', tone: 'warning', text: 'Version ' + plugin.update + ' asks for more access.'}
    : {label: 'Update available', tone: 'accent', text: 'Version ' + plugin.update + ' is ready.'};
  if (plugin.installed) {
    if (plugin.origin === 'marketplace') return {label: 'Installed', tone: 'ok', text: 'Version ' + plugin.installed + ' from the Plugin Directory.'};
    if (plugin.origin === 'unpacked') return {label: 'Unpacked', tone: 'muted', text: 'A folder with this ID is loaded in Studio.'};
    return {label: 'Unverified', tone: 'muted', text: 'Installed from a file, not from the Plugin Directory.'};
  }
  if (!plugin.available) return {label: 'Needs a newer Campo-Deck', tone: 'muted', text: 'Update Campo-Deck in Updates & about to install it.'};
  return null;
}

// The main action a plugin card offers, if any.
export function pluginAction(plugin) {
  if (plugin.origin === 'unpacked') return null;
  if (plugin.update) return {label: plugin.updateAdds?.length ? 'Review update' : 'Update', version: plugin.update};
  if (plugin.pulled && plugin.available && plugin.available !== plugin.installed) return {label: 'Install ' + plugin.available, version: plugin.available};
  if (!plugin.installed && plugin.available) return {label: 'Install', version: plugin.available};
  if (plugin.installed && plugin.origin !== 'marketplace' && plugin.available) return {label: 'Replace with Plugin Directory version', version: plugin.available};
  return null;
}

// The Marketplace header's line about automatic updates. Unknown until the catalog loads.
export function autoUpdateText(on) {
  if (on === undefined) return '';
  return on ? 'Widgets update automatically' : 'Widget updates wait for you';
}

// What an author does after Dashledge saves their package for the Marketplace.
export function submissionSteps(prepared) {
  const {repo, tag, asset} = prepared.listing.source;
  return [
    'Saved ' + asset + ' (' + Math.ceil(prepared.size / 1024) + ' KiB, sha256 ' + prepared.sha256.slice(0, 12) + '…).',
    'Publish a release tagged ' + tag + ' in github.com/' + repo + ' and attach ' + asset + ' to it. If your code lives in another repository, change "source" in the listing below to match.',
    'Open GitHub to propose listings/' + prepared.id + '/' + prepared.version + '.json. GitHub copies the registry to your account and opens the pull request.',
    'Registry checks run on the pull request, then a maintainer reviews it. Once it merges, the plugin appears in everyone’s Plugin Directory within a few minutes.',
  ];
}

// The submission sheet's contents, for the editor's form dialog.
export function submissionFields(el, prepared) {
  const steps = el('ol', 'market-steps');
  for (const step of submissionSteps(prepared)) steps.append(el('li', '', step));
  const listing = el('pre', 'market-listing', JSON.stringify(prepared.listing, null, 2));
  listing.tabIndex = 0;
  listing.setAttribute('aria-label', 'Listing file');
  return [steps, listing];
}

// Installed plugins can be removed from the Marketplace too. An author's unpacked folder
// is only unlinked, which Widgets does.
export const pluginCanRemove = plugin => !!plugin.installed && plugin.origin !== 'unpacked';

// The letter a listing's icon falls back to when its image can't load.
export const listingInitial = title => (String(title || '').trim().match(/[\p{L}\p{N}]/u)?.[0] || '?').toLocaleUpperCase();

// An icon or screenshot from the catalog in a box of its final size. The box shows a flat
// skeleton until Rust returns the image (from its disk cache or the registry), then the
// image, or `fallback` (the plugin's initial) if it can't load, never a broken image.
// `images` keeps each path's request for the session, so redrawing (searching, say)
// neither asks again nor flashes the skeleton for an image already here.
export function listingImage({el, invoke, images}, path, {cls, alt = '', fallback = ''}) {
  const box = el('span', cls + ' market-art');
  if (alt) { box.setAttribute('role', 'img'); box.setAttribute('aria-label', alt); }
  const picture = src => {
    const img = el('img');
    img.alt = '';
    img.decoding = 'async';
    img.onerror = failed;
    img.src = src;
    return img;
  };
  const ready = img => { box.replaceChildren(img); box.dataset.state = 'ready'; };
  function failed() {
    box.dataset.state = 'failed';
    box.replaceChildren();
    if (fallback) box.append(el('span', 'market-initial', fallback));
  }
  let entry = images.get(path);
  if (!entry) {
    entry = {};
    entry.request = invoke('marketplace_image', {path}).then(src => { entry.src = src; }, e => { entry.failed = true; throw e; });
    images.set(path, entry);
  }
  if (entry.src) ready(picture(entry.src));
  else if (entry.failed) failed();
  else {
    box.dataset.state = 'pending';
    // Shown only once decoded, so the skeleton never gives way to a half-drawn image.
    entry.request.then(() => {
      const img = picture(entry.src);
      return img.decode ? img.decode().then(() => ready(img)) : ready(img);
    }).catch(failed);
  }
  return box;
}

export const publishedDate = seconds => new Date(seconds * 1000).toLocaleDateString(undefined, {year: 'numeric', month: 'short', day: 'numeric'});

// Render the tab. `ui` carries the Settings page's helpers so this module has no
// dependency on the editor: {main, invoke, el, button, row, heading, notice, installSheet, rerender, openTab, localState, openWidget}.
export function renderMarketplace(ui, state) {
  const {main, invoke, el, button, row, heading, notice} = ui;
  const images = state.images ??= new Map();
  const icon = (plugin, cls) => listingImage({el, invoke, images}, plugin.icon, {cls, fallback: listingInitial(plugin.title)});
  const load = async refresh => {
    state.loading = true;
    // Images that failed get another try with the next catalog.
    for (const [path, entry] of images) if (entry.failed) images.delete(path);
    try {
      state.view = await invoke('marketplace_catalog', {refresh});
      state.error = '';
      await ui.syncLayout?.();
    } catch (e) {
      state.error = e?.message || String(e);
    } finally {
      state.loading = false;
      ui.rerender();
    }
  };
  const remove = plugin => ui.removePackage(plugin.id, plugin.title, () => load(false));
  const removeButton = plugin => {
    const b = button('Remove', () => remove(plugin), 'quiet');
    b.setAttribute('aria-label', 'Remove ' + plugin.title);
    return b;
  };
  const install = async (plugin, version) => {
    try {
      const sheet = await invoke('marketplace_inspect', {id: plugin.id, version});
      // Refresh only after Settings has recorded the package in the layout.
      ui.installSheet(sheet, () => invoke('marketplace_install', {id: plugin.id, version}), () => load(false));
    } catch (e) { notice(e?.message || String(e)); }
  };

  const check = button('Check for updates', async () => {
    check.disabled = true;
    try {
      const result = await invoke('marketplace_check');
      const parts = [];
      if (result.updated.length) parts.push(result.updated.length + ' updated');
      if (result.needsApproval.length) parts.push(result.needsApproval.length + ' waiting for your approval');
      if (result.pulled.length) parts.push(result.pulled.length + ' pulled');
      notice(parts.length ? 'Plugin Directory: ' + parts.join(', ') + '.' : 'Everything from the Plugin Directory is up to date.');
      await load(false);
    } catch (e) { notice(e?.message || String(e)); } finally { check.disabled = false; }
  });
  // The automatic-update choice lives in Updates & about, beside Dashledge's own.
  const autoNote = el('span', 'market-auto', autoUpdateText(state.view?.autoUpdate));
  const change = button('Change', () => ui.openTab?.('Updates'), 'quiet market-change');
  change.setAttribute('aria-label', 'Change automatic updates in Updates & about');
  const actions = row(autoNote, change, check);
  actions.classList.add('market-actions');
  main.append(heading('Marketplace', actions));

  if (!state.view && !state.error) {
    main.append(el('p', 'market-empty', 'Loading the Plugin Directory…'));
    if (!state.loading) load(false);
    return;
  }
  if (state.error && !state.view) {
    const p = el('section', 'panel market-empty');
    p.append(el('p', '', state.error), button('Try again', () => { state.error = ''; ui.rerender(); }));
    main.append(p);
    return;
  }
  const view = state.view;
  if (view.expired) main.append(el('p', 'market-note', 'The Plugin Directory catalog is out of date, so installs and updates are paused. Pulled versions still turn off.'));

  if (state.detail) {
    const plugin = view.plugins.find(p => p.id === state.detail);
    if (plugin) return detail(plugin);
    state.detail = null;
  }

  const search = el('input', 'market-search');
  search.type = 'search';
  search.placeholder = 'Search plugins';
  search.setAttribute('aria-label', 'Search plugins');
  search.value = state.query || '';
  const results = el('div', 'market-results');
  search.oninput = () => { state.query = search.value; draw(); };
  main.append(search, results);
  draw();

  // An installed plugin's state on this Mac (widget-state.js): Needs connection, Not
  // placed or On N pages. The Marketplace's own status covers updates and pulls.
  function localBadge(plugin) {
    if (!plugin.installed || plugin.origin === 'unpacked') return null;
    const local = ui.localState?.(plugin.id);
    return local && ['connect', 'place', 'ready'].includes(local.key) ? el('span', 'market-badge ' + local.tone, local.label) : null;
  }

  function firstPartyBadge() {
    const badge = el('span', 'market-badge first-party', 'Dashledge');
    badge.title = 'Built and released by Dashledge.';
    return badge;
  }

  function card(plugin) {
    const article = el('article', 'panel studio-card market-card');
    const title = el('div', 'card-title');
    const name = el('h3');
    const open = button(plugin.title, () => { state.detail = plugin.id; ui.rerender(); }, 'market-open');
    open.setAttribute('aria-label', 'Open ' + plugin.title);
    name.append(open);
    title.append(icon(plugin, 'market-icon'), name);
    article.append(title, el('p', 'card-description', plugin.summary || ''));
    const status = pluginStatus(plugin), action = pluginAction(plugin);
    // A pulled version or an update that asks for more says why on the card itself.
    if (status && (status.tone === 'danger' || status.tone === 'warning')) article.append(el('p', 'market-status ' + status.tone, status.text));
    // A bundled widget that became this plugin: its sections wait for the install.
    const moved = !plugin.installed && ui.handoff?.(plugin.id);
    if (moved) article.append(el('p', 'market-status accent', 'Replaces Campo-Deck’s built-in ' + moved.title + '. Your sections and connection move over when you install it.' + (moved.note ? ' ' + moved.note : '')));
    const byline = el('div', 'card-byline');
    // The Dashledge badge already says who made it; anyone else is named.
    const first = isFirstParty(plugin.id), version = plugin.available ? 'v' + plugin.available : '';
    if (first) byline.append(firstPartyBadge());
    const by = first ? version : 'by ' + pluginPublisher(plugin) + (version ? ' · ' + version : '');
    if (by) byline.append(el('small', 'card-meta', by));
    article.append(byline);
    const actions = row();
    actions.classList.add('card-actions');
    // "On 1 page" already says it's installed, so Installed shows only when there's no such line.
    const local = localBadge(plugin);
    if (status && !(local && status.label === 'Installed')) {
      const badge = el('span', 'market-badge ' + status.tone, status.label);
      badge.title = status.text;
      actions.append(badge);
    }
    if (local) actions.append(local);
    if (action) actions.append(button(action.label, () => install(plugin, action.version), 'primary'));
    if (pluginCanRemove(plugin)) actions.append(removeButton(plugin));
    article.append(actions);
    return article;
  }

  function draw() {
    const {attention, groups} = marketplaceGroups(view, state.query, id => !!ui.handoff?.(id));
    results.replaceChildren();
    if (!groups.length) {
      results.append(el('p', 'market-empty', view.plugins.length ? 'No plugins match “' + state.query + '”.' : 'No plugins are published yet.'));
      return;
    }
    if (attention.length && !state.query) {
      const s = el('section', 'studio-group');
      s.append(el('h2', 'studio-heading', 'Needs your attention'));
      const grid = el('div', 'studio-grid');
      for (const plugin of attention) grid.append(card(plugin));
      s.append(grid);
      results.append(s);
    }
    for (const [category, list] of groups) {
      const s = el('section', 'studio-group');
      s.append(el('h2', 'studio-heading', category));
      const grid = el('div', 'studio-grid');
      for (const plugin of list) grid.append(card(plugin));
      s.append(grid);
      results.append(s);
    }
  }

  function detail(plugin) {
    const back = button('Back to the Plugin Directory', () => { state.detail = null; ui.rerender(); });
    const section = el('section', 'panel market-detail');
    const top = el('div', 'card-title');
    const name = el('div');
    const by = el('p', 'card-meta', 'by ' + pluginPublisher(plugin));
    if (isFirstParty(plugin.id)) by.append(' ', firstPartyBadge());
    name.append(el('h2', '', plugin.title), by);
    top.append(icon(plugin, 'market-icon large'), name);
    section.append(top);
    if (plugin.summary) section.append(el('p', '', plugin.summary));
    const newest = plugin.versions[0];
    const offered = plugin.versions.find(v => v.version === plugin.available);
    const facts = packageFacts({version: plugin.available || newest?.version, license: plugin.license, homepage: plugin.homepage,
      minAppVersion: offered?.minAppVersion, platforms: offered?.platforms});
    if (facts) section.append(el('p', 'package-facts', facts));
    const status = pluginStatus(plugin), action = pluginAction(plugin);
    if (status) section.append(el('p', 'market-status ' + status.tone, status.text));
    const local = localBadge(plugin);
    if (local) section.append(row(local));
    const buttons = row();
    if (action) buttons.append(button(action.label, () => install(plugin, action.version), 'primary'));
    if (pluginCanRemove(plugin)) buttons.append(removeButton(plugin));
    // An installed plugin's own page: its connections, defaults and placements.
    if (plugin.installed && ui.openWidget) buttons.append(button('Widget page', () => ui.openWidget(plugin.id)));
    if (buttons.childElementCount) section.append(buttons);
    // What the version you'd get may do, before anything downloads.
    const shown = plugin.versions.find(v => v.version === (plugin.available || plugin.installed)) || newest;
    if (shown?.grants) {
      const can = el('ul', 'package-permissions');
      for (const line of grantSummary(shown.grants)) can.append(el('li', '', line));
      section.append(el('h3', '', 'What it can do'), can);
    }
    if (plugin.screenshots?.length) {
      const shots = el('div', 'market-shots');
      plugin.screenshots.forEach((path, i) => shots.append(listingImage({el, invoke, images}, path, {cls: 'market-shot', alt: plugin.title + ' screenshot ' + (i + 1)})));
      section.append(shots);
    }
    const history = el('ul', 'market-versions');
    for (const v of plugin.versions) {
      const item = el('li');
      item.append(el('strong', '', v.version), el('span', 'card-meta', ' · ' + publishedDate(v.published)));
      if (v.notes) item.append(el('p', '', v.notes));
      history.append(item);
    }
    section.append(el('h3', '', 'Versions'), history);
    main.append(row(back), section);
  }
}
