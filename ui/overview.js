// Settings › Overview: what the Edge is showing and what needs you. `needsYou` gathers
// what Dashledge already detects (widget states, tiles that need a fix, Mac access, the
// display and touch) into one list with one fix per row. The sidebar badge counts it.
// Pure, so it's tested without Settings.
import {placements} from './widget-catalog.js';
import {tilesNeedingFix} from './page-actions.js';
import {MAC_ACCESS, accessValue} from './connections-view.js';
import {system} from './platform.js';
import {waitingHandoff} from './upgrade-handoff.js';

const spot = ({page, index}) => page.name + ' · Section ' + (index + 1);
const series = (names, max = 2) => names.length <= max ? names.join(' and ') : names.slice(0, max).join(', ') + ' and ' + (names.length - max) + ' more';

// Rows, most urgent first: {id, kind?, title, detail, why, action}. An action has a
// `label` and either a Settings `route` (settings-route.js) or a Privacy & Security
// `privacy` pane. `stateOf(kind)` is widget-state.js's widgetState for that widget.
// `access` is the `mac_access` answer and `display` the `display_info` answer, each null
// until known. A widget that needs a connection is listed only once it's on a page, so
// a fresh install with nothing placed needs nothing.
export function needsYou(config, {stateOf, titleOf = kind => kind, bundledNeedsSource = () => false,
  access = null, display = null, directTouch = true, dockLock = false, os = system} = {}) {
  const items = [], listed = new Set();
  const placed = kind => placements(config, kind);
  const widget = (kind, state) => {
    const title = titleOf(kind), where = placed(kind);
    const market = {route: {tab: 'Marketplace', widget: kind}};
    switch (state.key) {
      case 'pulled': return {title: title + ' was pulled', why: 'Widget',
        detail: 'The Plugin Directory turned it off.' + (where.length ? ' Its tiles show a notice until you update or remove it.' : ''),
        action: {label: 'Open in Plugin Directory', ...market}};
      case 'approve': return {title: title + ' has an update that needs approval', why: 'Update',
        detail: 'The update asks for more access than this version has.', action: {label: 'Review update', ...market}};
      case 'update': return {title: state.label + ' for ' + title, why: 'Update',
        detail: 'Ready to install from the Plugin Directory.', action: {label: 'Update…', ...market}};
      case 'connect': return where.length ? {title: title + ' isn’t connected', why: 'Widget',
        detail: series(where.map(spot)) + (where.length === 1 ? ' shows' : ' show') + ' “Connect ' + title + '”. Connect it, or put another widget there.',
        action: {label: 'Connect', route: {widget: kind, slot: where[0].page.slots[where[0].index].id, connect: true}}} : null;
      default: return null;
    }
  };
  // A bundled widget that became a plugin, waiting to be installed (upgrade-handoff.js).
  for (const kind of Object.keys(config.handoffs || {})) {
    const handoff = waitingHandoff(config, kind);
    if (!handoff) continue;
    const where = placed(kind);
    items.push({id: 'handoff:' + kind, kind, why: 'Widget', title: handoff.title + ' moved to the Plugin Directory',
      detail: (where.length ? series(where.map(spot)) + (where.length === 1 ? ' waits' : ' wait') + ' for it. ' : '')
        + 'Install it to keep its connection.' + (handoff.note ? ' ' + handoff.note : ''),
      action: {label: 'Install…', route: {tab: 'Marketplace', widget: kind}}});
    listed.add(kind);
  }
  const kinds = new Set([...config.plugins.map(p => p.id),
    ...config.pages.flatMap(page => page.slots.map(slot => slot.kind)).filter(kind => kind !== 'empty')]);
  for (const kind of kinds) {
    if (listed.has(kind)) continue;
    const row = widget(kind, stateOf(kind));
    if (!row) continue;
    const state = stateOf(kind).key;
    items.push({id: 'widget:' + kind, kind, state, ...row});
    // A pulled or unconnected widget's row already explains its tiles; an update doesn't.
    if (state === 'pulled' || state === 'connect') listed.add(kind);
  }
  // A tile whose widget has connections, but not one chosen for this placement.
  for (const page of config.pages) for (const slot of tilesNeedingFix(config, page, bundledNeedsSource)) {
    if (listed.has(slot.kind)) continue;
    const index = page.slots.indexOf(slot), title = titleOf(slot.kind);
    items.push({id: 'tile:' + slot.id, kind: slot.kind, why: 'Page', title: title + ' on ' + page.name + ' has no connection chosen',
      detail: 'Section ' + (index + 1) + ' shows nothing until you choose one.', action: {label: 'Choose connection', route: {tab: 'Layouts', slot: slot.id}}});
  }
  // macOS permissions a placed widget, or direct touch on the Edge, can't work without.
  const touching = !!display?.enabled && directTouch;
  for (const item of access ? MAC_ACCESS : []) {
    if (accessValue(access, item.key) !== 'denied') continue;
    const users = item.kinds ? item.kinds.filter(kind => placed(kind).length)
      : item.feature === 'dockLock' ? (dockLock ? ['dockLock'] : []) : (touching ? ['touch'] : []);
    if (!users.length) continue;
    items.push({id: 'access:' + item.key, why: 'Mac access', title: item.title + ' is off in macOS',
      detail: item.use + ' can’t work until you allow it in Privacy & Security.', action: {label: 'Open System Settings', privacy: item.pane}});
  }
  // The display and touch. Turning the Edge off is a choice, not a problem.
  // Off the Mac Dashledge never fills the main or only display (touch::pick_edge), so a
  // saved choice of one waits for the Edge to be chosen.
  if (display?.enabled && !display.connected && display.refused) items.push({id: 'display', why: 'Display', title: 'Choose the Edge’s display',
    detail: 'Campo-Deck doesn’t fill your ' + display.refused + ' display, so you can always get back to ' + systemName(os) + '. Choose the Edge, or Automatic.', action: {label: 'Display & touch', route: {tab: 'Display'}}});
  else if (display?.enabled && !display.connected) items.push({id: 'display', why: 'Display', title: 'The Edge isn’t connected',
    detail: 'Campo-Deck is set to show on the Edge, but ' + systemName(os) + ' doesn’t see the display.', action: {label: 'Display & touch', route: {tab: 'Display'}}});
  // Windows keeps the panel as its own touchscreen and has no direct touch to turn off, but its
  // taps reach Dashledge only once Windows maps the panel to the Edge.
  if (os === 'windows') {
    if (display?.enabled && display.connected && display.touch?.state === 'needsMapping')
      items.push({id: 'touch', why: 'Display', title: 'Windows sends the Edge’s taps to ' + (display.touch.detail === 'no display' ? 'no display' : display.touch.detail),
        detail: 'Set up touch in Display & touch tells Windows the panel belongs to the Edge.', action: {label: 'Display & touch', route: {tab: 'Display'}}});
  } else if (touching && display.touch?.state === 'needsPermission' && os === 'linux')
    items.push({id: 'touch', why: 'Display', title: 'Campo-Deck can’t read the Edge’s touch panel',
      detail: 'Linux needs a rule that lets Campo-Deck read it. Display & touch shows the command.', action: {label: 'Display & touch', route: {tab: 'Display'}}});
  else if (touching && display.touch?.state === 'needsPermission' && !items.some(item => item.id === 'access:inputMonitoring'))
    items.push({id: 'touch', why: 'Mac access', title: 'Input Monitoring is off in macOS',
      detail: 'Direct touch on the Edge can’t work until you allow it in Privacy & Security.', action: {label: 'Open System Settings', privacy: 'inputMonitoring'}});
  else if (touching && display.touch?.state === 'failed') items.push({id: 'touch', why: 'Display', title: 'Direct touch isn’t working',
    detail: display.touch.detail || 'Campo-Deck couldn’t start direct touch.', action: {label: 'Display & touch', route: {tab: 'Display'}}});
  return items.sort((a, b) => rank(a) - rank(b));
}
// What sees the displays, by `platform.js`'s system name.
const systemName = os => os === 'macos' ? 'macOS' : os === 'windows' ? 'Windows' : 'your computer';
// Most urgent first: what's broken, then what's waiting.
const RANKS = ['widget:pulled', 'display', 'access', 'touch', 'widget:connect', 'tile', 'widget:approve', 'widget:update'];
const rank = item => {
  const key = item.id.startsWith('widget:') ? 'widget:' + item.state : item.id.split(':')[0];
  const i = RANKS.indexOf(key);
  return i < 0 ? RANKS.length : i;
};

// The Pages card: how many pages, widgets on them, and tiles that need a fix.
export function overviewCounts(config, bundledNeedsSource = () => false) {
  const slots = config.pages.flatMap(page => page.slots);
  return {pages: config.pages.length, widgets: slots.filter(slot => slot.kind !== 'empty').length,
    fixes: config.pages.reduce((n, page) => n + tilesNeedingFix(config, page, bundledNeedsSource).length, 0)};
}
