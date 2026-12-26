// Several package files installed in one go: which of them to install, and what became of each.

const parts = version => {
  const [release, pre = ''] = String(version || '').split('+')[0].split(/-(.*)/s);
  return {numbers: release.split('.').map(n => Number(n) || 0), pre};
};
// Negative when `a` is older than `b`. Enough of semver for package versions.
export function compareVersions(a, b) {
  const x = parts(a), y = parts(b);
  for (let i = 0; i < 3; i++) if ((x.numbers[i] || 0) !== (y.numbers[i] || 0)) return (x.numbers[i] || 0) - (y.numbers[i] || 0);
  if (!x.pre || !y.pre) return x.pre ? -1 : y.pre ? 1 : 0;
  return x.pre.localeCompare(y.pre, 'en', {numeric: true});
}

// `checked` is one entry per chosen file: {file, info, bytes}, or {file, error} when it can't be
// installed. `installed(id)` is the version here now: undefined when there is none, null when
// it has no number. Returns {packages, skipped, failed}: one package per widget, its newest file,
// with `state` new, update, same or older. An older one starts unselected.
export function planBatch(checked, installed) {
  const newest = new Map(), skipped = [], failed = checked.filter(entry => entry.error);
  for (const entry of checked) {
    if (entry.error) continue;
    const other = newest.get(entry.info.id);
    if (!other) { newest.set(entry.info.id, entry); continue; }
    const wins = compareVersions(entry.info.version, other.info.version) > 0;
    skipped.push(wins ? other : entry);
    if (wins) newest.set(entry.info.id, entry);
  }
  const packages = [...newest.values()].map(entry => {
    const here = installed(entry.info.id), order = here ? compareVersions(entry.info.version, here) : 1;
    const state = here === undefined ? 'new' : order > 0 ? 'update' : order < 0 ? 'older' : 'same';
    return {...entry, here, state, selected: state !== 'older'};
  }).sort((a, b) => a.info.title.localeCompare(b.info.title));
  return {packages, skipped, failed};
}

export function batchLabel({state, here, info}) {
  const next = info.version || '';
  if (state === 'new') return next ? 'New · ' + next : 'New';
  if (state === 'same') return 'Installed already · ' + next;
  return (state === 'older' ? 'Older than yours · ' : 'Update · ') + (here ? here + ' → ' : '') + next;
}

// Installs the selected packages one after another. One that fails doesn't stop the rest.
// `install(entry)` does the work; `report(entry, error)` hears how each went.
export async function installBatch(packages, install, report = () => {}) {
  const done = [], failed = [];
  for (const entry of packages.filter(p => p.selected && !p.done)) {
    try { await install(entry); entry.done = true; done.push(entry); report(entry, null); }
    catch (error) { failed.push(entry); report(entry, error?.message || String(error)); }
  }
  return {done, failed};
}
