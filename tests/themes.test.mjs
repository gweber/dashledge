import './helpers/bundled-packages.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {THEMES, THEME_VARIABLES, DEFAULT_THEME, themeOf, isTheme, themeVariables, applyTheme, isNight, shownPreferences} from '../ui/themes.js';
import {placementOverride, placementColors, placementTheme} from '../ui/placement-colors.js';
import {defaults} from '../ui/general.js';

const luminance = hex => {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255).map(v => v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4);
  return .2126 * r + .7152 * g + .0722 * b;
};
const contrast = (a, b) => { const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x); return (hi + .05) / (lo + .05); };
const element = () => { const values = {}; return {values, style: {setProperty: (k, v) => { values[k] = v; }, removeProperty: k => { delete values[k]; }}}; };

test('every theme is complete and readable on its own surfaces', () => {
  assert.equal(new Set(THEMES.map(t => t.id)).size, THEMES.length);
  for (const t of THEMES) {
    assert.match(t.id, /^[a-z0-9-]{1,32}$/, 'the ID general.json accepts');
    for (const key of ['primary', 'accent', 'background', 'surface', 'line', 'track']) assert.match(t[key], /^#[0-9a-f]{6}$/, `${t.id} ${key}`);
    for (const on of ['background', 'surface', 'track']) {
      assert.ok(contrast(t.primary, t[on]) >= 7, `${t.id}: text on ${on}`);
      assert.ok(contrast(t.accent, t[on]) >= 4.5, `${t.id}: highlight on ${on}`);
    }
  }
});

test('the standard look sets no variables, so every stylesheet keeps its own shades', () => {
  assert.deepEqual(themeVariables(DEFAULT_THEME), {});
  assert.deepEqual(Object.keys(themeVariables('midnight')), THEME_VARIABLES);
  assert.deepEqual([themeOf(DEFAULT_THEME).primary, themeOf(DEFAULT_THEME).accent, DEFAULT_THEME], [defaults.primary, defaults.accent, defaults.theme]);
});

test('a theme this version lacks falls back to the standard look', () => {
  assert.equal(isTheme('from-the-future'), false);
  assert.equal(themeOf('from-the-future').id, DEFAULT_THEME);
  assert.equal(placementOverride({theme: 'from-the-future'}, defaults), null);
});

test('changing back clears the variables, and a scoped tile brings the fallbacks back', () => {
  const page = element(), tile = element();
  applyTheme(page, 'ember');
  assert.equal(page.values['--theme-bg'], themeOf('ember').background);
  applyTheme(page, DEFAULT_THEME);
  assert.deepEqual(page.values, {});
  applyTheme(tile, DEFAULT_THEME, {scoped: true});
  assert.deepEqual(tile.values, Object.fromEntries(THEME_VARIABLES.map(name => [name, 'initial'])));
});

test('a placement: own colors, then own theme, then the app', () => {
  const app = {...defaults, theme: 'forest', primary: '#eeeeee', accent: '#a9d86b'};
  const midnight = themeOf('midnight');
  assert.deepEqual(placementColors({}, app), {primary: '#eeeeee', accent: '#a9d86b'});
  assert.deepEqual(placementColors({colors: {theme: 'midnight'}}, app), {primary: midnight.primary, accent: midnight.accent});
  assert.deepEqual(placementColors({colors: {theme: 'midnight', accent: '#33aaff'}}, app), {primary: midnight.primary, accent: '#33aaff'});
  assert.equal(placementTheme({}, app).background, themeOf('forest').background);
  assert.equal(placementTheme({colors: {theme: 'midnight'}}, app).id, 'midnight');
  // Only what differs from the chosen theme is saved, and the app's own theme can be pinned.
  assert.deepEqual(placementOverride({theme: 'midnight', primary: midnight.primary, accent: '#33aaff'}, app), {theme: 'midnight', accent: '#33aaff'});
  assert.deepEqual(placementOverride({theme: 'forest'}, app), {theme: 'forest'});
});

test('the package SDK sets the same variables', () => {
  const sdk = readFileSync(new URL('../ui/package-sdk.js', import.meta.url), 'utf8');
  for (const name of THEME_VARIABLES) assert.ok(sdk.includes(`'${name}'`), name);
  const standard = themeOf(DEFAULT_THEME);
  for (const key of ['primary', 'accent', 'background', 'surface', 'line', 'track']) assert.ok(sdk.includes(`${key}: '${standard[key]}'`), key);
});

test('night follows the system, or a schedule over midnight', () => {
  const at = (h, m = 0) => ({now: new Date(2026, 11, 24, h, m)});
  assert.equal(isNight(defaults, {dark: true, ...at(23)}), false, 'off by default');
  assert.equal(isNight({...defaults, nightMode: 'system'}, {dark: true, ...at(12)}), true);
  assert.equal(isNight({...defaults, nightMode: 'system'}, {dark: false, ...at(23)}), false);
  const evening = {...defaults, nightMode: 'schedule'};
  assert.deepEqual([[19, 59], [20, 0], [23, 59], [0, 0], [6, 59], [7, 0]].map(t => isNight(evening, at(...t))), [false, true, true, true, true, false]);
  const siesta = {...evening, nightFrom: '13:00', nightTo: '15:00'};
  assert.deepEqual([12, 13, 14, 15].map(h => isNight(siesta, at(h))), [false, true, true, false]);
  assert.equal(isNight({...evening, nightTo: '20:00'}, at(21)), false, 'the same time twice is no night');
  assert.equal(isNight({...evening, nightFrom: 'x'}, at(21)), false);
});

test('the night theme brings its colors, and a placement with its own keeps them', () => {
  const app = {...defaults, theme: 'forest', accent: '#33aaff', nightTheme: 'blackout', focusMinutes: 50};
  assert.equal(shownPreferences(app, false), app);
  const night = shownPreferences(app, true), blackout = themeOf('blackout');
  assert.deepEqual([night.theme, night.primary, night.accent, night.focusMinutes], ['blackout', blackout.primary, blackout.accent, 50]);
  assert.equal(placementTheme({}, night).id, 'blackout');
  assert.equal(placementTheme({colors: {theme: 'midnight'}}, night).id, 'midnight');
});
