// The widget picker dialog: a search, headed groups and icon tiles, each with an optional
// state note. Settings and the Edge share it so choosing widgets looks the same
// everywhere: pickWidget (page-actions.js) picks a widget for a section, and the Desktop
// tab picks widgets and pages to pin (editor.js). On the Edge, search opens the shared
// touch keyboard.
import {button, el} from './common.js';
import {openTouchKeyboard} from './search-keyboard.js';

// `groups()` returns [{title, items: [{key, name, icon, state: {label, tone}?, done?, match?}]}].
// It's a function so `refresh()` can redraw after a pick. A `done` item shows its state and
// can't be picked again. `closeOnPick` false keeps the dialog open to pick several.
export function openWidgetPicker({title, groups, onPick, touch = false, closeOnPick = true, closeLabel = 'Cancel',
  searchPlaceholder = 'Find a widget', empty = 'No matching widgets'}) {
  const dlg = el('dialog', 'widget-picker' + (touch ? ' touch' : ''));
  dlg.setAttribute('aria-label', title);
  const pick = item => {
    if (closeOnPick) dlg.close();
    onPick(item.key, item);
  };
  // A tile: the icon in a fixed well (a monogram when there's none), the name and its
  // state centred as one block beside it, and a + (or ✓ once picked) at the end.
  const tile = (item, onTile = () => pick(item)) => {
    const b = button('', onTile, 'picker-widget' + (item.done ? ' picked' : ''));
    const well = el('span', 'picker-icon'), monogram = () => well.replaceChildren(el('span', 'picker-monogram', (item.name || '?').trim().slice(0, 1).toUpperCase()));
    if (item.icon) {
      const image = el('img'); image.src = item.icon; image.alt = ''; image.onerror = monogram;
      well.append(image);
    } else monogram();
    const text = el('span', 'picker-text');
    text.append(el('span', 'picker-name', item.name));
    if (item.state) text.append(el('span', 'picker-state ' + (item.state.tone || ''), item.state.label));
    const mark = el('span', 'picker-mark', item.done ? '✓' : '+'); mark.setAttribute('aria-hidden', 'true');
    b.append(well, text, mark);
    b.disabled = !!item.done;
    b.setAttribute('aria-label', item.name + (item.state ? ', ' + item.state.label : ''));
    return b;
  };
  const matches = query => {
    const q = query.trim().toLowerCase();
    return groups().map(g => ({...g, items: g.items.filter(i => !q || i.name.toLowerCase().includes(q) || (i.match || '').toLowerCase().includes(q))}))
      .filter(g => g.items.length);
  };
  const body = el('div', 'picker-body');
  let lastQuery = '', lastInto = body, lastOnPick;
  const draw = (query = '', into = body, onTile) => {
    lastQuery = query; lastInto = into; lastOnPick = onTile;
    into.replaceChildren();
    for (const g of matches(query)) {
      const grid = el('div', 'picker-grid');
      grid.append(...g.items.map(i => tile(i, onTile && (() => onTile(i)))));
      into.append(el('h3', 'picker-group', g.title), grid);
    }
    if (!into.childElementCount) into.append(el('p', 'sub', empty));
  };
  let search;
  if (touch) {
    search = button('Search widgets', () => {
      const sheet = openTouchKeyboard({title: searchPlaceholder, brand: 'Campo-Deck', icon: 'dashledge-icon.png', placeholder: 'Widget name', actionLabel: 'Done', onSubmit: () => sheet.dialog.close()});
      const results = () => draw(sheet.input.value, sheet.content, item => {sheet.dialog.close(); pick(item);});
      sheet.input.addEventListener('input', results); results();
    }, 'picker-search');
  } else {
    search = el('input', 'picker-search'); search.type = 'search'; search.placeholder = searchPlaceholder;
    search.setAttribute('aria-label', searchPlaceholder); search.oninput = () => draw(search.value);
  }
  const head = el('div', 'picker-head'), top = el('div', 'picker-title');
  top.append(el('h2', '', title), button(closeLabel, () => dlg.close(), closeOnPick ? '' : 'primary'));
  head.append(top, search);
  dlg.append(head, body); draw();
  dlg.onclose = () => dlg.remove();
  document.body.append(dlg); dlg.showModal();
  if (!touch) search.focus();
  return {dialog: dlg, refresh: () => draw(lastQuery, lastInto, lastOnPick)};
}
