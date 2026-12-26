// Themes: one choice in Settings › Appearance that every widget follows. A theme brings
// the text and highlight colors, the surfaces behind them, a corner radius and a typeface.
//
// Who decides what a placement shows, strongest first:
//   1. the placement's own highlight and text (`slot.colors.accent` and `.primary`)
//   2. the placement's own theme (`slot.colors.theme`)
//   3. the app's highlight and text, then the app's theme (Settings › Appearance)
// A package follows with the UI kit or the `--theme-…` variables, and overrides any part by
// using a color of its own instead.
export const DEFAULT_THEME = 'dashledge';
const MONO = 'ui-monospace,"SF Mono",Menlo,Consolas,monospace';
const ROUND = 'ui-rounded,"SF Pro Rounded",-apple-system,BlinkMacSystemFont,sans-serif';
const SANS = '-apple-system,BlinkMacSystemFont,"Helvetica Neue",sans-serif';

// primary: text. accent: highlight. background: behind the tiles. surface: a tile. line:
// borders. track: the unlit part of a bar, and buttons. radius: a tile's corners, in px on
// the 1920 × 540 canvas. Surfaces stay flat: live content never sits on a gradient.
export const THEMES = [
  {id: 'dashledge', name: 'Campo-Deck', primary: '#edf0e6', accent: '#f88d4f', background: '#0c0e0e', surface: '#141817', line: '#343936', track: '#242a2a', radius: 15, font: SANS},
  {id: 'midnight', name: 'Midnight', primary: '#e6ecfa', accent: '#7fb2ff', background: '#080c18', surface: '#10172a', line: '#2a3654', track: '#1d2741', radius: 18, font: SANS},
  {id: 'arctic', name: 'Arctic', primary: '#e8f1f4', accent: '#6fe0e6', background: '#1b232c', surface: '#25303b', line: '#435260', track: '#33414e', radius: 10, font: SANS},
  {id: 'forest', name: 'Forest', primary: '#eaf0dc', accent: '#a9d86b', background: '#0a120d', surface: '#122018', line: '#2d4535', track: '#1e3226', radius: 22, font: ROUND},
  {id: 'ember', name: 'Ember', primary: '#fbeadb', accent: '#ff7a4d', background: '#150a08', surface: '#231210', line: '#533029', track: '#3a201b', radius: 14, font: SANS},
  {id: 'synthwave', name: 'Synthwave', primary: '#f6e6ff', accent: '#ff6ad5', background: '#120824', surface: '#1f1038', line: '#4b2f78', track: '#331d57', radius: 26, font: ROUND},
  {id: 'terminal', name: 'Terminal', primary: '#c9f7cf', accent: '#4dff88', background: '#000000', surface: '#050a06', line: '#1f5a30', track: '#10291a', radius: 2, font: MONO},
  {id: 'blackout', name: 'Blackout', primary: '#ffffff', accent: '#ffffff', background: '#000000', surface: '#000000', line: '#2b2b2b', track: '#1f1f1f', radius: 0, font: SANS},
];
const byId = new Map(THEMES.map(theme => [theme.id, theme]));

export const isTheme = id => byId.has(id);
// The theme with this ID, or Dashledge's own look: a layout may name one this version lacks.
export const themeOf = id => byId.get(id) || byId.get(DEFAULT_THEME);

// The surfaces as CSS variables. Dashledge's own look sets none of them, so each widget
// keeps the exact shades its stylesheet names as the fallback: var(--theme-bg, #0b1019).
export function themeVariables(id) {
  const theme = themeOf(id);
  if (theme.id === DEFAULT_THEME) return {};
  return {'--theme-bg': theme.background, '--theme-surface': theme.surface, '--theme-line': theme.line,
    '--theme-track': theme.track, '--theme-radius': theme.radius + 'px', '--theme-font': theme.font};
}
export const THEME_VARIABLES = ['--theme-bg', '--theme-surface', '--theme-line', '--theme-track', '--theme-radius', '--theme-font'];

// Show a theme's surfaces on an element. `scoped` is for a tile inside a themed dashboard:
// `initial` there brings back a stylesheet's fallback, which removing a variable wouldn't.
export function applyTheme(node, id, {scoped = false} = {}) {
  const values = themeVariables(id);
  for (const name of THEME_VARIABLES) {
    if (values[name]) node.style.setProperty(name, values[name]);
    else if (scoped) node.style.setProperty(name, 'initial');
    else node.style.removeProperty(name);
  }
}
export function clearTheme(node) {
  for (const name of THEME_VARIABLES) node.style.removeProperty(name);
}

// The night theme (Settings › Appearance › Night). `nightMode` is 'off', 'system' (while
// the system's appearance is dark) or 'schedule' (from `nightFrom` to `nightTo`, as HH:MM
// in local time, usually over midnight).
export const NIGHT_MODES = ['off', 'system', 'schedule'];
const minutes = text => { const m = /^([01]\d|2[0-3]):([0-5]\d)$/.exec(text || ''); return m ? +m[1] * 60 + +m[2] : null; };
export function isNight(prefs, {dark = false, now = new Date()} = {}) {
  if (prefs?.nightMode === 'system') return dark;
  if (prefs?.nightMode !== 'schedule') return false;
  const from = minutes(prefs.nightFrom), to = minutes(prefs.nightTo), at = now.getHours() * 60 + now.getMinutes();
  if (from === null || to === null || from === to) return false;
  return from < to ? at >= from && at < to : at >= from || at < to;
}
// The preferences as they show right now. At night the night theme brings its own colors;
// a placement with a theme or colors of its own keeps them.
export function shownPreferences(prefs, night) {
  if (!night) return prefs;
  const {id, primary, accent} = themeOf(prefs.nightTheme);
  return {...prefs, theme: id, primary, accent};
}
