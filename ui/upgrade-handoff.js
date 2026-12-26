// Bundled widgets that became first-party plugins (dashledge-official-plugins). When one
// retires, its placements and saved connections move to the plugin's ID on the next load,
// and wait there until the user installs the plugin from the Plugin Directory. Nothing
// installs on its own: the install sheet is where the user approves what the plugin may
// do. Once it's installed, Settings asks Rust to move each connection's credential to it
// (handoff.rs), which it does only for the Plugin Directory's copy.
//
// `handoffs` maps a retired bundled kind to {id, title, carry?}. `carry(config)` runs once,
// before the move, for anything the bundled widget kept that the plugin can't, such as
// settings another widget reads. A carry that returns text has left something behind: the
// text says what, and shows wherever the hand-off waits for its plugin. Keep the pairs in
// step with HANDOFFS in handoff.rs; tests/upgrade-handoff.test.mjs checks they agree.
export const handoffs = {
  proxmox: {id: 'plugin.dashledge.proxmox', title: 'Proxmox', carry: dropGpuGuests},
  unraid: {id: 'plugin.dashledge.unraid', title: 'Unraid'},
  // The plugin keeps the bundled widget's settings (location, units, show) by the same IDs
  // and values, so placements need no carry.
  weather: {id: 'plugin.dashledge.weather', title: 'Weather'},
  emby: {id: 'plugin.dashledge.emby', title: 'Emby'},
  // oMLX kept nothing the plugin can't read: its connections are the plugin's oMLX servers.
  omlx: {id: 'plugin.dashledge.omlx', title: 'oMLX'},
};

// The bundled Proxmox widget kept SSH destinations for its GPU guests. The plugin reads no
// GPU, so the mappings go.
export function dropGpuGuests(config) {
  for (const source of config.sources || []) if (source?.kind === 'proxmox') delete source.gpuGuests;
}

// Move a retired widget's placements, connections and defaults to its plugin. Runs on
// every load and changes nothing once applied. Returns whether it changed the layout.
export function handOff(config, table = handoffs) {
  let changed = false;
  for (const [from, plugin] of Object.entries(table)) {
    const slots = (config.pages || []).flatMap(page => page.slots || []).filter(slot => slot?.kind === from);
    const sources = (config.sources || []).filter(source => source?.kind === from);
    if (slots.length || sources.length) {
      const note = plugin.carry?.(config);
      for (const slot of slots) slot.kind = plugin.id;
      for (const source of sources) source.kind = plugin.id;
      // The plugin's own catalog entry arrives with the install; until then this names it.
      config.handoffs = {...config.handoffs, [plugin.id]: {from, title: plugin.title, ...(typeof note === 'string' ? {note} : {})}};
      changed = true;
    }
    if (config.widgetDefaults && from in config.widgetDefaults) {
      config.widgetDefaults[plugin.id] ??= config.widgetDefaults[from];
      delete config.widgetDefaults[from];
      changed = true;
    }
    // A hidden bundled widget has nothing to bring over: the plugin isn't installed.
    if (config.removedWidgets?.includes(from)) {
      config.removedWidgets = config.removedWidgets.filter(kind => kind !== from);
      changed = true;
    }
  }
  return changed;
}

// A plugin still waiting to be installed for a hand-off, or null.
export const waitingHandoff = (config, kind) => {
  const handoff = config.handoffs?.[kind];
  return handoff && !config.plugins?.some(p => p.id === kind && p.apiVersion === 2) ? handoff : null;
};

// The name a placement shows while its plugin waits to be installed.
export const handoffTitle = (config, kind) => config.handoffs?.[kind]?.title;

// After the plugin is installed: move each connection's credential to it, in Rust. A
// hand-off whose every connection answered is finished and forgotten; one that failed,
// such as with the credential store locked or a copy that didn't come from the Plugin
// Directory, stays to try again the next time Settings opens. Returns the finished IDs
// and the first error.
export async function finishHandoffs(config, invoke) {
  const finished = [];
  let error = null;
  for (const [id, {from}] of Object.entries(config.handoffs || {})) {
    if (!config.plugins?.some(p => p.id === id && p.apiVersion === 2)) continue;
    const addresses = [...new Set((config.sources || []).filter(s => s.kind === id).map(s => s.address))];
    const results = await Promise.allSettled(addresses.map(address => invoke('handoff_credential', {from, to: id, address})));
    const failed = results.find(r => r.status === 'rejected');
    if (failed) { error ??= failed.reason?.message || String(failed.reason); continue; }
    finished.push(id);
  }
  return {finished, error};
}

// Forget finished hand-offs. Returns whether anything changed.
export function forgetHandoffs(config, ids) {
  if (!ids.length || !config.handoffs) return false;
  for (const id of ids) delete config.handoffs[id];
  if (!Object.keys(config.handoffs).length) delete config.handoffs;
  return true;
}
