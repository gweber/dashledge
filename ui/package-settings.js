// Per-placement settings for API version 2 packages that declare the `settings`
// permission. Rust validates each manifest's setting schema; this module resolves a
// placement's values against it and draws the one editor that Pages & layouts and the
// package's own gear on the dashboard both open.
import {el, button, field, invoke} from './common.js';
import {system, thisComputerLower} from './platform.js';
import {openTouchKeyboard} from './search-keyboard.js';
import {localizedSettings, placementLanguage} from './package-languages.js';
import {CHOICE_VALUE, MAX_CHOICES, MAX_GROUPS, readChoices, requestRefresh, watchChoices} from './package-choices.js';

const clean = (value, limit) => String(value ?? '').replace(/[\u0000-\u001f\u007f]/g, '').slice(0, limit);
const textLimit = setting => setting.maxLength ?? (setting.type === 'names' || setting.type === 'groups' ? 48 : 256);
const listed = (setting, value) => !!setting.options?.some(option => option.value === value);
// `["*"]` in a multi setting means every option, including ones offered later.
export const EVERY = '*';
const isEvery = value => Array.isArray(value) && value.length === 1 && value[0] === EVERY;
const copy = value => Array.isArray(value) ? [...value] : value && typeof value === 'object' ? {...value} : value;

// A multi setting's list gets a search field past this many options.
export const SEARCH_AFTER = 8;
// A grouped multi list with more options than this starts with its groups folded.
export const COLLAPSE_AFTER = 24;

// Whether an option matches what's typed in a list's search field: every word, in its
// label, detail or value, ignoring case.
export function optionMatches(option, query) {
  const words = String(query || '').toLowerCase().split(/\s+/).filter(Boolean);
  const haystack = [option.label, option.detail, option.group, option.value].filter(Boolean).join(' ').toLowerCase();
  return words.every(word => haystack.includes(word));
}

// An ordered multi setting's chosen options first, in their saved order, then the rest
// in the order they were offered.
export function chosenFirst(options, chosen) {
  const at = new Map((Array.isArray(chosen) ? chosen : []).map((value, i) => [value, i]));
  const picked = options.filter(option => at.has(option.value)).sort((a, b) => at.get(a.value) - at.get(b.value));
  return [...picked, ...options.filter(option => !at.has(option.value))];
}

// The rows of a multi setting's list: when any option names a group (a room, say), the
// options under a heading per group, in the order each group first appears, and those
// without one under "Other" last. An ordered list keeps its chosen options first, under
// "Chosen". Without groups, the options alone.
export function groupedRows(options, chosen = [], ordered = false) {
  if (!options.some(option => option.group)) return options.map(option => ({option}));
  const rows = [], picked = ordered ? options.filter(option => chosen.includes(option.value)) : [];
  if (picked.length) rows.push({heading: 'Chosen'}, ...picked.map(option => ({option})));
  const groups = new Map();
  for (const option of options) {
    if (picked.includes(option)) continue;
    const name = option.group || '';
    if (!groups.has(name)) groups.set(name, []);
    groups.get(name).push(option);
  }
  const names = [...groups.keys()].filter(Boolean);
  if (groups.has('')) names.push('');
  for (const name of names) rows.push({heading: name || 'Other'}, ...groups.get(name).map(option => ({option})));
  return rows;
}

// Move one chosen value up (-1) or down (+1) in a multi setting's list.
export function moveChoice(list, value, step) {
  const out = [...list], from = out.indexOf(value), to = from + step;
  if (from < 0 || to < 0 || to >= out.length) return out;
  [out[from], out[to]] = [out[to], out[from]];
  return out;
}

function fallback(setting) {
  if (setting.default !== undefined) return copy(setting.default);
  if (setting.type === 'number') return setting.min ?? 0;
  if (setting.type === 'toggle') return false;
  if (setting.type === 'choice') return setting.dynamic ? '' : setting.options?.[0]?.value ?? '';
  if (setting.type === 'multi') return [EVERY];
  if (setting.type === 'names') return {};
  if (setting.type === 'groups') return [];
  return '';
}

// A groups value: at most MAX_GROUPS `{name, items}`, each name short and plain and each
// items list distinct choice values. Mirrors groups_fit() in manifest.rs.
export function groupsFit(value, limit = 48) {
  return Array.isArray(value) && value.length <= MAX_GROUPS && value.every(group => {
    if (!group || typeof group !== 'object' || Array.isArray(group)) return false;
    const keys = Object.keys(group);
    if (keys.length !== 2 || !keys.includes('name') || !keys.includes('items')) return false;
    if (typeof group.name !== 'string' || [...group.name].length > limit || /[\u0000-\u001f\u007f]/.test(group.name)) return false;
    return Array.isArray(group.items) && group.items.length <= MAX_CHOICES && new Set(group.items).size === group.items.length &&
      group.items.every(v => typeof v === 'string' && CHOICE_VALUE.test(v));
  });
}

// Dynamic values are checked by shape only, never against the options a view offered:
// an account that is offline right now must keep its place and its name.
function fits(setting, value) {
  switch (setting.type) {
    case 'text': return typeof value === 'string' && value.length <= textLimit(setting);
    case 'number': return typeof value === 'number' && Number.isFinite(value) &&
      (setting.min == null || value >= setting.min) && (setting.max == null || value <= setting.max);
    case 'toggle': return typeof value === 'boolean';
    case 'choice': return setting.dynamic ? typeof value === 'string' && (value === '' || CHOICE_VALUE.test(value)) : listed(setting, value);
    case 'multi': return Array.isArray(value) && value.length <= MAX_CHOICES && (isEvery(value) ||
      (new Set(value).size === value.length && value.every(v => typeof v === 'string' &&
        (setting.dynamic ? CHOICE_VALUE.test(v) : listed(setting, v)))));
    case 'names': return !!value && typeof value === 'object' && !Array.isArray(value) &&
      Object.keys(value).length <= MAX_CHOICES && Object.entries(value).every(([key, name]) =>
        CHOICE_VALUE.test(key) && typeof name === 'string' && name.length <= textLimit(setting));
    case 'groups': return groupsFit(value, textLimit(setting));
    default: return false;
  }
}

function resolved(setting, value) {
  if (setting.type === 'text') return clean(value, textLimit(setting));
  if (setting.type === 'names') {
    const names = {};
    for (const [key, name] of Object.entries(value)) if (clean(name, textLimit(setting)).trim()) names[key] = clean(name, textLimit(setting)).trim();
    return names;
  }
  if (setting.type === 'groups') return value.map(group => ({name: clean(group.name, textLimit(setting)).trim(), items: [...group.items]}));
  return copy(value);
}

// A placement's values: saved values that still fit the schema, the manifest's
// defaults for the rest, and nothing the schema doesn't name.
export function settingValues(schema = [], saved = {}) {
  const values = {};
  for (const setting of schema || []) {
    const value = saved?.[setting.id];
    values[setting.id] = fits(setting, value) ? resolved(setting, value) : fallback(setting);
  }
  return values;
}

// The settings controls for one placement, drawn into `form`. Every change updates
// `draft` and calls `onChange(draft)`. The dialog below and the inline placement panel
// in Pages & layouts both use it, so a package's settings look the same everywhere.
// `choices` ({kind, source}) names the placement whose offered options dynamic settings list.
// `webview` names the text setting that holds a `webview` package's page address: on the Mac
// and Windows, outside the Edge, it gets a button that opens the page in a window to sign in.
// `languages` holds the manifest's texts in other languages. The form follows the draft's own
// `language` setting, so choosing one there turns the form over at once.
export function settingsForm({schema = [], languages = null, draft, webview = '', touch = false, brand = '', icon = '', choices = null, onChange = () => {}}) {
  const form = el('div', 'package-settings-form');
  const changed = () => {
    if (languages && placementLanguage(schema, draft) !== language) {
      build();
      form.querySelector?.('[data-setting="language"] :is(select, .selected, button)')?.focus();
    }
    onChange(draft);
  };
  // Lists of offered options redraw when a view offers new ones, in any window.
  const redraws = [];
  let language;
  let offered = choices ? readChoices(choices.kind, choices.source) : {};
  build();
  if (choices && redraws.length) {
    let shown = false;
    const stop = watchChoices(() => {
      if (form.isConnected) shown = true;
      else if (shown) return stop();
      offered = readChoices(choices.kind, choices.source);
      for (const redraw of redraws) redraw();
    });
  }
  return form;

  function build() {
    language = placementLanguage(schema, draft);
    redraws.length = 0;
    form.replaceChildren();
    for (const setting of localizedSettings(schema, languages, language)) {
      const control = editor(setting);
      const wrap = ['multi', 'names', 'groups'].includes(setting.type) ? group(setting.label, control) : field(setting.label, control);
      wrap.dataset.setting = setting.id;
      if (setting.help) wrap.append(el('small', 'sub', setting.help));
      if (webview && setting.id === webview && !touch && system !== 'linux') wrap.append(signIn(setting));
      form.append(wrap);
    }
  }
  // Opens the page in a window on this computer, in the Edge's web page data, so a sign-in
  // there carries over to the Edge (`web_view_sign_in`). The Edge's pages reload as it closes.
  function signIn(setting) {
    const status = el('span', 'sub package-settings-status');
    status.setAttribute('role', 'status');
    const open = button('Sign in in a window', async () => {
      const address = clean(draft[setting.id], textLimit(setting)).trim();
      if (!address) { status.textContent = 'Type the page’s address first.'; return; }
      status.textContent = '';
      try {
        await invoke('web_view_sign_in', {address});
        status.textContent = 'Sign in there, then close the window. The page on the Edge reloads signed in.';
      } catch (error) {
        status.textContent = String(error?.message || error);
      }
    });
    const line = el('div', 'package-settings-check');
    line.append(open, status);
    line.title = `Opens the page in a window on ${thisComputerLower}, with its keyboard`;
    return line;
  }
  function group(label, control) {
    const wrap = el('fieldset', 'package-settings-group');
    wrap.append(el('legend', '', label), control);
    return wrap;
  }
  // What a list setting offers: its own options or the view's, plus saved values that
  // aren't offered right now, so they can still be seen and removed.
  function optionsOf(setting, keep = []) {
    const list = setting.dynamic ? offered[setting.id] || [] : setting.options || [];
    const out = list.map(option => ({...option}));
    for (const value of keep) if (value && value !== EVERY && !out.some(option => option.value === value))
      out.push({value, label: value, detail: 'Not available right now', missing: true});
    return out;
  }
  function checkNow() {
    const status = el('span', 'sub package-settings-status');
    status.setAttribute('role', 'status');
    const control = button('Check now', () => {
      requestRefresh(choices.kind, choices.source);
      status.textContent = 'Checking. Results appear as each one answers.';
    });
    const line = el('div', 'package-settings-check');
    line.append(control, status);
    return line;
  }
  function optionText(option) {
    const text = el('span', 'package-settings-option');
    text.append(el('span', '', option.label));
    if (option.detail) {
      const detail = el('small', 'sub', option.detail);
      if (option.missing) detail.dataset.missing = 'true';
      text.append(detail);
    }
    return text;
  }
  function multiEditor(setting) {
    const id = setting.id, wrap = el('div', 'package-settings-multi'), list = el('div', 'package-settings-list');
    const every = el('input');
    every.type = 'checkbox';
    const everyLabel = el('label', 'package-settings-row');
    everyLabel.append(every, el('span', '', setting.dynamic ? 'All, including ones found later' : 'All'),
      el('small', 'sub', 'or choose up to ' + MAX_CHOICES));
    every.onchange = () => {
      const values = optionsOf(setting).map(option => option.value);
      // More than a setting can hold: start empty, or the whole choice would be refused.
      draft[id] = every.checked ? [EVERY] : values.length > MAX_CHOICES ? [] : values;
      draw();
      changed();
    };
    // A long list gets a search field; it only filters what's shown, never the value.
    let query = '', collapsed = null;
    const search = el('input', 'package-settings-search');
    search.type = 'search';
    search.placeholder = 'Search ' + setting.label.toLowerCase();
    search.setAttribute('aria-label', 'Search ' + setting.label);
    search.oninput = () => { query = search.value; draw(); };
    if (touch) keyboardFor(search, 'Search ' + setting.label, {maxLength: 64}, text => { query = text; draw(); });
    const move = (value, step, label) => {
      const control = button(step < 0 ? '↑' : '↓', () => {
        draft[id] = moveChoice(draft[id], value, step);
        draw();
        changed();
      }, 'package-settings-move');
      control.setAttribute('aria-label', (step < 0 ? 'Move up: ' : 'Move down: ') + label);
      return control;
    };
    const draw = () => {
      const all = isEvery(draft[id]);
      every.checked = all;
      list.replaceChildren();
      const offered = optionsOf(setting, draft[id]);
      const searching = offered.length > SEARCH_AFTER;
      search.hidden = !searching;
      // An ordered list shows the chosen options first, in their order.
      const options = setting.ordered && !all ? chosenFirst(offered, draft[id]) : offered;
      const shown = searching ? options.filter(option => optionMatches(option, query)) : options;
      if (!offered.length) list.append(el('p', 'sub', setting.dynamic ? 'Nothing found yet.' : 'No options.'));
      else if (!shown.length) list.append(el('p', 'sub', 'Nothing matches “' + query.trim() + '”.'));
      const chosen = all ? [] : draft[id];
      const rows = groupedRows(shown, chosen, setting.ordered);
      // A long grouped list starts with its groups folded, except the chosen ones; each
      // heading folds its group, says how many of it are ticked and ticks all of it.
      const sections = [];
      for (const item of rows) {
        if (item.heading) sections.push({name: item.heading, options: []});
        else sections.at(-1)?.options.push(item.option);
      }
      if (collapsed === null) collapsed = new Set(offered.length > COLLAPSE_AFTER ? sections.map(s => s.name).filter(n => n !== 'Chosen') : []);
      const folding = sections.length > 1 && !query.trim();
      let hide = false;
      for (const item of rows) {
        if (item.heading) {
          const section = sections.find(s => s.name === item.heading);
          if (!folding) { list.append(el('p', 'package-settings-heading', item.heading)); hide = false; continue; }
          const open = !collapsed.has(item.heading);
          hide = !open;
          const ticked = section.options.filter(option => all || chosen.includes(option.value)).length;
          const head = el('div', 'package-settings-heading package-settings-fold');
          const toggle = button('', () => {
            if (open) collapsed.add(item.heading); else collapsed.delete(item.heading);
            draw();
          });
          toggle.setAttribute('aria-expanded', String(open));
          toggle.append(el('span', 'package-settings-chevron', open ? '▾' : '▸'), el('span', '', item.heading),
            el('small', 'sub', ticked + ' of ' + section.options.length));
          if (item.heading !== 'Chosen' && !all) {
            const every = el('input');
            every.type = 'checkbox';
            every.checked = ticked === section.options.length;
            every.indeterminate = ticked > 0 && ticked < section.options.length;
            every.setAttribute('aria-label', 'All of ' + item.heading);
            every.onchange = () => {
              const values = section.options.map(option => option.value);
              draft[id] = every.checked ? [...draft[id], ...values.filter(v => !draft[id].includes(v))].slice(0, MAX_CHOICES)
                : draft[id].filter(value => !values.includes(value));
              draw();
              changed();
            };
            head.append(every);
          }
          head.append(toggle);
          list.append(head);
          continue;
        }
        if (hide) continue;
        const option = item.option;
        const box = el('input'), row = el('label', 'package-settings-row');
        box.type = 'checkbox';
        box.checked = all || chosen.includes(option.value);
        box.disabled = all;
        box.onchange = () => {
          const rest = draft[id].filter(value => value !== option.value);
          if (box.checked && rest.length >= MAX_CHOICES) { box.checked = false; return; }
          draft[id] = box.checked ? [...rest, option.value] : rest;
          if (setting.ordered) draw();
          changed();
        };
        row.append(box, optionText(option));
        const at = chosen.indexOf(option.value);
        if (setting.ordered && at >= 0 && chosen.length > 1) {
          const up = move(option.value, -1, option.label), down = move(option.value, 1, option.label);
          up.disabled = at === 0;
          down.disabled = at === chosen.length - 1;
          const arrows = el('span', 'package-settings-moves');
          arrows.append(up, down);
          row.append(arrows);
        }
        list.append(row);
      }
    };
    redraws.push(draw);
    draw();
    wrap.append(everyLabel, search, list);
    if (setting.ordered) wrap.append(el('small', 'sub', 'Shown in this order. Ticked items come first; use the arrows to arrange them.'));
    if (setting.dynamic && choices) wrap.append(checkNow());
    return wrap;
  }
  // Named groups of offered options, each in its own order: a name, its items with arrows
  // to arrange them and a button to take one out, and a search to add more.
  function groupsEditor(setting) {
    const id = setting.id, wrap = el('div', 'package-settings-groups'), list = el('div', 'package-settings-list');
    const queries = new Map(); // group index → what's typed in its add search
    const labelOf = new Map();
    const add = button('New group', () => commit([...draft[id], {name: '', items: []}]));
    const commit = next => { draft[id] = next; draw(); changed(); };
    const edit = (index, change) => commit(draft[id].map((group, i) => i === index ? change({...group, items: [...group.items]}) : group));
    const arrow = (step, label, onClick) => {
      const control = button(step < 0 ? '↑' : '↓', onClick, 'package-settings-move');
      control.setAttribute('aria-label', (step < 0 ? 'Move up: ' : 'Move down: ') + label);
      return control;
    };
    const nameField = (group, index) => {
      const input = el('input');
      input.type = 'text';
      input.maxLength = textLimit(setting);
      input.placeholder = 'Group name';
      input.value = group.name;
      input.setAttribute('aria-label', 'Name of group ' + (index + 1));
      const apply = text => { draft[id] = draft[id].map((g, i) => i === index ? {...g, name: clean(text, textLimit(setting))} : g); changed(); };
      input.oninput = () => apply(input.value);
      if (touch) keyboardFor(input, 'Group name', setting, apply);
      return input;
    };
    const draw = () => {
      // Don't take a field away while it's being typed in.
      if (list.contains(document.activeElement) && document.activeElement.type === 'text') return;
      const offered = optionsOf(setting, draft[id].flatMap(group => group.items));
      for (const option of offered) labelOf.set(option.value, option);
      list.replaceChildren();
      if (!draft[id].length) list.append(el('p', 'sub', 'No groups yet.'));
      draft[id].forEach((group, index) => {
        const card = el('div', 'package-settings-groupcard'), head = el('div', 'package-settings-row');
        const name = group.name.trim() || 'Group ' + (index + 1);
        const up = arrow(-1, name, () => commit(moveChoice(draft[id], draft[id][index], -1)));
        const down = arrow(1, name, () => commit(moveChoice(draft[id], draft[id][index], 1)));
        up.disabled = index === 0;
        down.disabled = index === draft[id].length - 1;
        const remove = button('Remove', () => commit(draft[id].filter((_, i) => i !== index)));
        remove.setAttribute('aria-label', 'Remove group ' + name);
        const moves = el('span', 'package-settings-moves');
        moves.append(up, down, remove);
        head.append(nameField(group, index), moves);
        card.append(head);
        group.items.forEach((value, at) => {
          const option = labelOf.get(value) || {value, label: value, detail: 'Not available right now', missing: true};
          const row = el('div', 'package-settings-row package-settings-item');
          const itemUp = arrow(-1, option.label, () => edit(index, g => ({...g, items: moveChoice(g.items, value, -1)})));
          const itemDown = arrow(1, option.label, () => edit(index, g => ({...g, items: moveChoice(g.items, value, 1)})));
          itemUp.disabled = at === 0;
          itemDown.disabled = at === group.items.length - 1;
          const out = button('×', () => edit(index, g => ({...g, items: g.items.filter(v => v !== value)})), 'package-settings-move');
          out.setAttribute('aria-label', 'Take ' + option.label + ' out of ' + name);
          const arrows = el('span', 'package-settings-moves');
          arrows.append(itemUp, itemDown, out);
          row.append(optionText(option), arrows);
          card.append(row);
        });
        if (group.items.length < MAX_CHOICES) {
          const search = el('input', 'package-settings-search');
          search.type = 'search';
          search.placeholder = 'Add to ' + name;
          search.setAttribute('aria-label', 'Add to ' + name);
          search.value = queries.get(index) || '';
          const results = el('div', 'package-settings-results');
          const showResults = () => {
            const query = queries.get(index) || '';
            results.replaceChildren();
            if (!query.trim()) return;
            const found = offered.filter(option => !option.missing && !group.items.includes(option.value) && optionMatches(option, query)).slice(0, 8);
            if (!found.length) results.append(el('p', 'sub', 'Nothing matches “' + query.trim() + '”.'));
            for (const option of found) {
              const add = button('', () => { queries.delete(index); edit(index, g => ({...g, items: [...g.items, option.value]})); }, 'package-settings-row package-settings-add');
              add.append(optionText(option), el('span', 'package-settings-plus', 'Add'));
              results.append(add);
            }
          };
          search.oninput = () => { queries.set(index, search.value); showResults(); };
          if (touch) keyboardFor(search, 'Add to ' + name, {maxLength: 64}, text => { queries.set(index, text); search.value = text; showResults(); });
          showResults();
          card.append(search, results);
        }
        list.append(card);
      });
      add.disabled = draft[id].length >= MAX_GROUPS;
    };
    redraws.push(draw);
    draw();
    const footer = el('div', 'package-settings-check');
    footer.append(add);
    wrap.append(list, footer);
    if (setting.dynamic && choices) wrap.append(checkNow());
    return wrap;
  }
  // A name for each option of the setting named by `for`.
  function namesEditor(setting) {
    const id = setting.id, target = schema.find(item => item.id === setting.for), list = el('div', 'package-settings-list');
    const draw = () => {
      // Don't take a field away while it's being typed in.
      if (list.contains(document.activeElement)) return;
      list.replaceChildren();
      const chosen = target ? draft[target.id] : [];
      const keep = [...(Array.isArray(chosen) ? chosen : [chosen]), ...Object.keys(draft[id])];
      const options = target ? optionsOf(target, keep) : [];
      if (!options.length) list.append(el('p', 'sub', 'Nothing to name yet.'));
      for (const option of options) {
        const input = el('input');
        input.type = 'text';
        input.maxLength = textLimit(setting);
        input.placeholder = option.label;
        input.value = draft[id][option.value] || '';
        input.setAttribute('aria-label', 'Name for ' + option.label);
        const apply = text => {
          const names = {...draft[id]}, value = clean(text, textLimit(setting)).trim();
          if (value) names[option.value] = value; else delete names[option.value];
          draft[id] = names;
          changed();
        };
        input.oninput = () => apply(input.value);
        if (touch) keyboardFor(input, option.label, setting, apply);
        const row = el('label', 'package-settings-row');
        row.append(optionText({label: option.label, detail: option.missing ? option.detail : '', missing: option.missing}), input);
        list.append(row);
      }
    };
    redraws.push(draw);
    draw();
    return list;
  }
  // On the Edge, text comes from the shared touch keyboard.
  function keyboardFor(input, title, setting, apply) {
    input.readOnly = true;
    input.inputMode = 'none';
    input.onclick = () => {
      const sheet = openTouchKeyboard({title, brand, icon, placeholder: title,
        actionLabel: 'Done', maxLength: textLimit(setting), onSubmit: () => {
          input.value = clean(sheet.input.value, textLimit(setting));
          apply(input.value);
          sheet.dialog.close();
        }});
      sheet.input.value = input.value;
    };
  }

  function editor(setting) {
    const id = setting.id;
    if (setting.type === 'multi') return multiEditor(setting);
    if (setting.type === 'names') return namesEditor(setting);
    if (setting.type === 'groups') return groupsEditor(setting);
    if (setting.type === 'choice' && setting.dynamic) {
      const choice = el('select');
      const draw = () => {
        choice.replaceChildren(new Option('Automatic', ''));
        for (const option of optionsOf(setting, [draft[id]])) choice.add(new Option(option.missing ? option.label + ' (not available right now)' : option.label, option.value));
        choice.value = draft[id];
      };
      choice.onchange = () => { draft[id] = choice.value; changed(); };
      redraws.push(draw);
      draw();
      return choice;
    }
    if (setting.type === 'toggle') {
      const box = el('input');
      box.type = 'checkbox';
      box.checked = draft[id] === true;
      box.onchange = () => { draft[id] = box.checked; changed(); };
      return box;
    }
    if (setting.type === 'choice') {
      const options = setting.options || [];
      if (options.length > 4) {
        const choice = el('select');
        for (const option of options) choice.add(new Option(option.label, option.value));
        choice.value = draft[id];
        choice.onchange = () => { draft[id] = choice.value; changed(); };
        return choice;
      }
      const group = el('div', 'package-settings-choices');
      group.setAttribute('role', 'group');
      group.setAttribute('aria-label', setting.label);
      const draw = () => {
        for (const [index, node] of [...group.children].entries())
          node.setAttribute('aria-pressed', String(options[index].value === draft[id]));
      };
      for (const option of options) group.append(button(option.label, () => { draft[id] = option.value; draw(); changed(); }));
      draw();
      return group;
    }
    if (setting.type === 'number') {
      const step = setting.step || 1;
      const input = el('input');
      input.type = 'number';
      input.setAttribute('aria-label', setting.label);
      if (setting.min != null) input.min = setting.min;
      if (setting.max != null) input.max = setting.max;
      input.step = step;
      input.value = draft[id];
      if (touch) { input.readOnly = true; input.inputMode = 'none'; }
      const set = value => {
        if (!Number.isFinite(value)) return;
        const bounded = Math.min(setting.max ?? Infinity, Math.max(setting.min ?? -Infinity, value));
        draft[id] = Number(bounded.toFixed(6));
        input.value = draft[id];
        changed();
      };
      input.onchange = () => set(Number(input.value));
      const down = button('−', () => set(Number(draft[id]) - step)), up = button('+', () => set(Number(draft[id]) + step));
      down.setAttribute('aria-label', 'Decrease ' + setting.label);
      up.setAttribute('aria-label', 'Increase ' + setting.label);
      const stepper = el('div', 'package-settings-stepper');
      stepper.append(down, input, up);
      return stepper;
    }
    const input = el('input');
    input.type = 'text';
    input.maxLength = textLimit(setting);
    input.value = draft[id];
    input.oninput = () => { draft[id] = clean(input.value, textLimit(setting)); changed(); };
    if (touch) {
      // On the Edge, text comes from the shared touch keyboard.
      input.readOnly = true;
      input.inputMode = 'none';
      input.onclick = () => {
        const sheet = openTouchKeyboard({title: setting.label, brand, icon, placeholder: setting.label,
          actionLabel: 'Done', maxLength: textLimit(setting), onSubmit: () => {
            draft[id] = clean(sheet.input.value, textLimit(setting));
            input.value = draft[id];
            changed();
            sheet.dialog.close();
          }});
        sheet.input.value = draft[id];
      };
    }
    return input;
  }
}

// Open the settings editor for one placement. The draft changes only on Save:
// `save(values)` stores them (and may throw to keep the editor open with a message).
// Resolves with the saved values, or null when cancelled.
export function editPackageSettings({title, brand = title, icon = '', schema = [], languages = null, values = {}, touch = false, choices = null, save}) {
  return new Promise(resolve => {
    const draft = settingValues(schema, values);
    let result = null;
    const dialog = el('dialog', 'package-settings');
    dialog.setAttribute('aria-label', title);
    const form = settingsForm({schema, languages, draft, touch, brand, icon, choices}), status = el('p', 'package-settings-error');
    status.setAttribute('role', 'alert');

    const footer = el('footer');
    footer.append(button('Cancel', () => dialog.close()), button('Save', () => {
      const values = settingValues(schema, draft);
      try {
        save(values);
        result = values;
        dialog.close();
      } catch (error) {
        status.textContent = String(error?.message || error);
      }
    }, 'primary'));
    dialog.append(el('h2', '', title), form, status, footer);
    dialog.onclose = () => { dialog.remove(); resolve(result); };
    document.body.append(dialog);
    dialog.showModal();
  });
}
