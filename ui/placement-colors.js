// Per-placement colors. Settings › Appearance chooses the text and highlight colors every
// widget follows; a placement may override either for itself, saved on its slot as
// `colors: {theme?, primary?, accent?}`. A missing value keeps following Appearance, or the
// placement's own theme when it has one (ui/themes.js).
import {isTheme, themeOf, applyTheme, clearTheme} from './themes.js';
const HEX = /^#[0-9a-f]{6}$/i;
const clean = value => typeof value === 'string' && HEX.test(value) ? value.toLowerCase() : null;

// Built-in widgets with a palette of their own (artwork, brand or provider colors).
// Mail & Calendar colors each pane itself, so Appearance and an override can't reach it.
const ownPalette = new Set(['applemusic', 'spotify', 'markets', 'photos', 'shortcuts', 'rundmd', 'googledesk', 'empty']);

// Does this widget follow the Appearance colors, and so take a per-placement override?
// Packages say so in their manifest (`view.theme`); built-in tiles follow them unless
// they carry their own palette.
export function followsColors(kind, options = {}) {
  return colorKeys(kind, options).length > 0;
}

// Built-in tiles that show only text: the highlight reaches nothing but a faint wash
// behind them, so only the text color is worth choosing.
const textOnly = new Set(['clock', 'world', 'focus', 'notes']);

// A package's `view.theme`: `true` (both colors), a list drawn from 'accent' and 'text',
// or nothing. The manifest's 'text' is the placement's 'primary'.
function themeKeys(theme) {
  if (theme === true) return ['accent', 'primary'];
  if (!Array.isArray(theme)) return [];
  return [['accent', 'accent'], ['text', 'primary']].filter(([name]) => theme.includes(name)).map(([, key]) => key);
}

// Which colors a placement of this widget can override: 'accent' (Highlight) and
// 'primary' (Text). Settings offers a picker only for these.
export function colorKeys(kind, {slack = false, custom = null, bundled = null} = {}) {
  if (slack) return [];
  if (bundled) return themeKeys(bundled.view?.theme);
  if (custom?.apiVersion === 2) return themeKeys(custom.theme);
  if (ownPalette.has(kind)) return [];
  return textOnly.has(kind) ? ['primary'] : ['accent', 'primary'];
}

// The override to save: only valid colors that differ from Appearance.
export function placementOverride(colors, general = {}) {
  const out = {};
  if (isTheme(colors?.theme)) out.theme = colors.theme;
  const follows = out.theme ? themeOf(out.theme) : general;
  for (const key of ['primary', 'accent']) {
    const value = clean(colors?.[key]);
    if (value && value !== clean(follows[key])) out[key] = value;
  }
  return Object.keys(out).length ? out : null;
}

// The colors a placement shows: its override, else Appearance.
export function placementColors(slot, general = {}) {
  const own = isTheme(slot?.colors?.theme) ? themeOf(slot.colors.theme) : null;
  const follows = own || general;
  return {
    primary: clean(slot?.colors?.primary) || follows.primary || '#edf0e6',
    accent: clean(slot?.colors?.accent) || follows.accent || '#f88d4f',
  };
}
// Everything a view gets as `state.theme`: those colors and the surfaces they sit on.
export function placementTheme(slot, general = {}) {
  const {id, name, background, surface, line, track, radius, font} = themeOf(isTheme(slot?.colors?.theme) ? slot.colors.theme : general.theme);
  return {id, name, ...placementColors(slot, general), background, surface, line, track, radius, font};
}

// Curated choices for the placement panel. `null` follows Appearance.
export const HIGHLIGHTS = [['Lime', '#c4f38f'], ['Mint', '#7ee0b5'], ['Teal', '#4fd1c5'], ['Sky', '#7cc4ff'], ['Iris', '#a99cff'],
  ['Rose', '#ff8fb1'], ['Coral', '#ff7a6b'], ['Amber', '#ffc566'], ['Sand', '#e2c9a0'], ['Slate', '#9aa7b0']];
export const TEXTS = [['Warm', '#f6ecd9'], ['Cool', '#e3edf7'], ['Soft', '#b9c2bb']];

// Live preview while a placement is being edited. The settings window writes the
// draft (colors and package settings) here; the dashboard shows it on that one
// placement without saving it, and drops it when the key goes away. A stale preview
// (editor closed abnormally) expires.
export const PREVIEW_KEY = 'edge.placementPreview';
const PREVIEW_TTL = 10 * 60 * 1000;
export function writePreview(slot, {colors = null, packageSettings} = {}) {
  const value = {slot, colors: placementOverride(colors) || {}, at: Date.now()};
  if (packageSettings && typeof packageSettings === 'object') value.packageSettings = packageSettings;
  localStorage.setItem(PREVIEW_KEY, JSON.stringify(value));
}
export function clearPreview() { localStorage.removeItem(PREVIEW_KEY); }
export function readPreview(raw = localStorage.getItem(PREVIEW_KEY), now = Date.now()) {
  try {
    const value = JSON.parse(raw);
    if (typeof value?.slot !== 'string' || !(now - value.at < PREVIEW_TTL)) return null;
    const out = {slot: value.slot, colors: placementOverride(value.colors) || null};
    if (value.packageSettings && typeof value.packageSettings === 'object' && !Array.isArray(value.packageSettings)) out.packageSettings = value.packageSettings;
    return out;
  } catch { return null; }
}

// Apply a placement's override to its tile. Built-in tiles read these variables, so
// setting them on the tile scopes the colors to it; without an override the tile
// inherits the dashboard's Appearance colors.
export function applyTileColors(box, slot) {
  const own = isTheme(slot?.colors?.theme) ? themeOf(slot.colors.theme) : null;
  const primary = clean(slot?.colors?.primary) || own?.primary, accent = clean(slot?.colors?.accent) || own?.accent;
  if (own) applyTheme(box, own.id, {scoped: true});
  else clearTheme(box);
  box.toggleAttribute('data-theme', !!own);
  for (const [name, value] of [['--primary', primary], ['--highlight', accent]]) {
    if (value) box.style.setProperty(name, value);
    else box.style.removeProperty(name);
  }
  box.toggleAttribute('data-colors', !!(primary || accent));
}

// A placement draft edits a snapshot of the saved slot, its `base`. When the slot is saved
// from elsewhere meanwhile (the gear on the Edge, say), rebase the draft onto the new
// values: what the draft changed from its base stays, everything else takes the saved
// value. Saving then never writes back a value the user didn't touch here.
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
function rebaseValues(draft, base, saved) {
  if (!saved || typeof saved !== 'object') return saved ?? null;
  const out = {...saved};
  for (const key of new Set([...Object.keys(draft || {}), ...Object.keys(base || {})]))
    if (!same(draft?.[key], base?.[key])) {
      if (draft && key in draft) out[key] = draft[key];
      else delete out[key];
    }
  return out;
}
export function rebaseDraft(draft, saved) {
  if (same(draft.base, saved)) return draft;
  draft.colors = rebaseValues(draft.colors, draft.base?.colors, saved.colors);
  draft.packageSettings = saved.packageSettings == null ? null
    : rebaseValues(draft.packageSettings, draft.base?.packageSettings, saved.packageSettings);
  draft.base = structuredClone(saved);
  return draft;
}
