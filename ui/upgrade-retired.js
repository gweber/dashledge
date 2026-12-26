// Bundled widgets Campo-Deck no longer ships, taken out of saved layouts. state() runs it on
// every load; it changes nothing once applied.
//
// Each placement becomes an empty section with the same ID, so the page keeps its layout
// and the user can put another widget there. A page left with only empty sections goes,
// such as the full-screen page Dashledge made for the widget, unless it is the last page.
// The widget's saved connections, hidden flag and default connection go too. Returns whether it changed.
import {slot} from './model.js';

export const retiredWidgets = ['ember', 'comfy'];

export function retireWidgets(config) {
  let changed = false;
  const emptied = new Set();
  for (const page of config.pages || []) for (const [i, placed] of (page.slots || []).entries()) {
    if (!retiredWidgets.includes(placed?.kind)) continue;
    page.slots[i] = {...slot(), id: placed.id};
    emptied.add(page);
    changed = true;
  }
  for (const page of emptied) {
    if (config.pages.length > 1 && page.slots.every(s => s.kind === 'empty')) config.pages.splice(config.pages.indexOf(page), 1);
  }
  if (config.sources?.some(source => retiredWidgets.includes(source?.kind))) {
    config.sources = config.sources.filter(source => !retiredWidgets.includes(source?.kind));
    changed = true;
  }
  if (config.removedWidgets?.some(kind => retiredWidgets.includes(kind))) {
    config.removedWidgets = config.removedWidgets.filter(kind => !retiredWidgets.includes(kind));
    changed = true;
  }
  for (const kind of retiredWidgets) {
    if (config.widgetDefaults && kind in config.widgetDefaults) {
      delete config.widgetDefaults[kind];
      changed = true;
    }
  }
  return changed;
}
