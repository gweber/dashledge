// How much a page that isn't showing does. Every page stays mounted so a swipe shows it at
// once; a paused one keeps what it drew and its timers, but stops drawing (`ui/package-sdk.js`
// applies the level inside each view). Data keeps arriving, so no history gets a gap.
//   paused   not showing: no drawing, timers at most once a second, document.hidden is true
//   passing  just swiped to: it draws, and starts working once the finger has settled on it
//   running  everything
export const SETTLE_MS = 400;
export const WHEN_HIDDEN = [['', 'As set in Display & touch'], ['pause', 'Pause it'], ['run', 'Keep it running']];

// A page's own choice (`page.whenHidden`) wins over the one for all pages.
export const pausesWhenHidden = (page, prefs) =>
  page?.whenHidden === 'pause' || (page?.whenHidden !== 'run' && prefs?.pauseHidden !== false);

// Keeps each page's level. `apply(id, level)` runs only when a page's level changes.
export function pageActivity(apply, {later = setTimeout, cancel = clearTimeout, settle = SETTLE_MS} = {}) {
  const levels = new Map();
  let timer = null, arriving = null;
  const set = (id, level) => {
    if (levels.get(id) === level) return;
    levels.set(id, level);
    apply(id, level);
  };
  const forget = () => { cancel(timer); timer = arriving = null; };
  return {
    level: id => levels.get(id) || 'running',
    // A page was rebuilt: its new views start from nothing.
    drop(id) { levels.delete(id); if (arriving === id) forget(); },
    update(pages, shownId, prefs) {
      for (const id of [...levels.keys()]) if (!pages.some(page => page.id === id)) this.drop(id);
      if (arriving !== null && arriving !== shownId) forget();
      for (const page of pages) {
        if (page.id !== shownId) set(page.id, pausesWhenHidden(page, prefs) ? 'paused' : 'running');
        else if (!pausesWhenHidden(page, prefs)) { if (arriving === page.id) forget(); set(page.id, 'running'); }
        else if (levels.get(page.id) === 'paused') {
          set(page.id, 'passing');
          arriving = page.id;
          timer = later(() => { timer = arriving = null; set(page.id, 'running'); }, settle);
        } else if (arriving !== page.id) set(page.id, 'running');
      }
    },
  };
}
