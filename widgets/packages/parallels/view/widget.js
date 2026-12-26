// Parallels view: draws the collector's snapshot.js for the placement's size (see
// DESIGN.md → Layouts). Everything is built from nodes and textContent. Screenshot <img>
// elements are kept per VM so a refresh doesn't reload them, and scroll positions survive.
(() => {
  const M = window.parallelsModel, host = window.Dashledge;
  const root = document.documentElement, app = document.getElementById('app');
  const SVG = 'http://www.w3.org/2000/svg';
  const STALE_MS = 20000, NOTE_MS = 6000;
  let data = null, readAt = 0, layout = 'full', focus = null, note = null;
  let prefs = {vms: ['*'], screenshots: true};
  const images = new Map();
  const view = {detail: null};

  // ---- building blocks ----
  function h(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }
  function append(parent, ...children) { for (const child of children) if (child) parent.append(child); return parent; }
  function svg(tag, attrs = {}, ...children) {
    const node = document.createElementNS(SVG, tag);
    for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
    for (const child of children) node.append(child);
    return node;
  }
  const ICONS = {
    suspend: 'M9 6v12M15 6v12', pause: 'M9 6v12M15 6v12', resume: 'M8 5l11 7-11 7z', start: 'M8 5l11 7-11 7z',
    shutdown: 'M12 3v8M6.5 6.5a8 8 0 1 0 11 0', 'force-stop': 'M12 3v8M6.5 6.5a8 8 0 1 0 11 0',
    restart: 'M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7', snapshot: 'M4 8h3l2-3h6l2 3h3v12H4zM12 17a4 4 0 1 0 0-8 4 4 0 0 0 0 8z',
    more: 'M9 6l6 6-6 6', gear: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z', back: 'M15 6l-6 6 6 6', trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3',
  };
  const icon = name => svg('svg', {viewBox: '0 0 24 24', 'aria-hidden': 'true', class: 'pl-icon'}, svg('path', {d: ICONS[name] || ICONS.more}));
  // The Parallels logo mark: two upright red bars.
  const mark = () => svg('svg', {viewBox: '0 0 24 24', 'aria-hidden': 'true', class: 'pl-mark'},
    svg('rect', {x: '4.5', y: '2', width: '5.6', height: '20', rx: '1.2'}), svg('rect', {x: '13.9', y: '2', width: '5.6', height: '20', rx: '1.2'}));

  function button(label, {kind = 'ghost', glyph = null, aria = null, onTap, disabled = false, className = ''} = {}) {
    const node = h('button', `pl-btn pl-${kind} ${className}`.trim());
    node.type = 'button';
    if (glyph) node.append(icon(glyph));
    if (kind !== 'square' && kind !== 'round') node.append(h('span', '', label));
    node.setAttribute('aria-label', aria || label);
    node.disabled = disabled;
    if (onTap) node.addEventListener('click', event => { event.stopPropagation(); onTap(); });
    return node;
  }
  function chip(vm) {
    const {label, tone} = M.status(vm);
    return h('span', `pl-chip pl-${tone}`, label);
  }
  function meter(value, tone) {
    const bar = h('div', 'pl-seg');
    const fill = h('b', 'pl-' + tone);
    fill.style.width = (Number.isFinite(value) ? Math.max(0, Math.min(100, value)) : 0) + '%';
    bar.append(fill);
    return bar;
  }
  function readingRow(label, value, tone) {
    const row = h('div', 'pl-mrow');
    append(row, h('span', 'pl-' + tone + '-text', label), h('b', '', value));
    return row;
  }

  // ---- data helpers ----
  const vmsShown = () => M.visible(data?.vms, prefs.vms);
  // A VM's memory on the Mac counts video memory and overhead, so it can pass its own
  // configured size: bars measure it against the Mac's memory, as the ring does.
  const memoryFill = vm => macShare(vm) ?? 0;
  const macShare = vm => Number.isFinite(vm.memoryBytes) && data?.macMemoryBytes ? vm.memoryBytes / data.macMemoryBytes * 100 : null;
  const live = () => !!data && Date.now() - readAt < STALE_MS;
  const isRunning = vm => vm.status === 'running' || vm.status === 'paused';

  // ---- commands ----
  function showNote(text) {
    note = {text, at: Date.now()};
    render();
    setTimeout(() => { if (note && Date.now() - note.at >= NOTE_MS) { note = null; render(); } }, NOTE_MS + 50);
  }
  function send(name, args) {
    if (!host) return Promise.resolve();
    return host.command(name, args).then(() => setTimeout(load, 300), error => showNote(String(error?.message || error).replace(/^Error:\s*/, '')));
  }
  const power = (vm, action) => send('power', {vm: vm.uuid, action});
  async function takeSnapshot(vm) {
    if (!host?.keyboard) return;
    const today = new Date().toLocaleDateString(undefined, {month: 'short', day: 'numeric'});
    try {
      const name = await host.keyboard.open({title: `Name a snapshot of ${vm.name}`, value: `Snapshot ${today}`, actionLabel: 'Take snapshot'});
      if (typeof name === 'string' && name.trim()) send('take-snapshot', {vm: vm.uuid, name: name.trim().slice(0, 64)});
    } catch (error) { showNote(String(error?.message || error).replace(/^Error:\s*/, '')); }
  }
  function primaryButton(vm, {kind = 'primary', className = ''} = {}) {
    const primary = M.primaryAction(vm);
    if (!primary) return button(M.status(vm).label, {kind, disabled: true, className});
    return button(primary.label, {kind, glyph: primary.action, aria: `${primary.label} ${vm.name}`, className, onTap: () => power(vm, primary.action)});
  }
  const openDetail = vm => { if (window.parallelsDetail) { view.detail = vm.uuid; render(); } };

  // ---- pieces ----
  function header({tabs = false, compact = false} = {}) {
    const bar = h('header', 'pl-head');
    const c = M.counts(vmsShown());
    append(bar, mark(), h('strong', 'pl-word', 'Parallels'));
    if (tabs) bar.append(vmTabs());
    else if (!compact || layout !== 'narrow') {
      bar.append(h('span', 'pl-host', layout === 'full' ? `This Mac · Desktop ${data?.version || ''}`.trim() : `${c.running} / ${c.total} running`));
    }
    const status = h('div', 'pl-live');
    status.append(h('span', live() ? 'pl-chip pl-run' : 'pl-chip pl-sus', live() ? 'Live' : data ? 'Stale' : 'Waiting'));
    if (layout === 'full') status.append(h('span', 'pl-clock', new Date().toLocaleTimeString([], {hour: 'numeric', minute: '2-digit'})));
    // The gear edits this placement's settings: which VMs it shows, and screenshots.
    if (host?.settings) status.append(button('Settings', {kind: 'square', glyph: 'gear', aria: 'Settings for this placement', className: 'pl-gear',
      onTap: () => host.settings.open().catch(error => showNote(String(error?.message || error).replace(/^Error:\s*/, '')))}));
    bar.append(status);
    return bar;
  }
  function vmTabs() {
    const nav = h('nav', 'pl-tabs');
    nav.setAttribute('aria-label', 'Virtual machines');
    nav.dataset.scroll = 'tabs';
    for (const vm of vmsShown()) {
      const tab = h('button', 'pl-tab' + (vm.uuid === focus ? ' pl-on' : ''), vm.name);
      tab.type = 'button';
      tab.setAttribute('aria-pressed', String(vm.uuid === focus));
      tab.addEventListener('click', () => { focus = vm.uuid; render(); });
      nav.append(tab);
    }
    return nav;
  }
  function hero({short = false} = {}) {
    const card = h('section', 'pl-hero');
    const c = M.counts(vmsShown());
    append(card, h('h2', 'pl-hero-title', short ? 'Running' : 'Running VMs'), h('strong', 'pl-hero-count', String(c.running)), h('span', 'pl-hero-line', M.heroLine(vmsShown())));
    return card;
  }
  function chart({mini = false} = {}) {
    const card = h('section', 'pl-chart' + (mini ? ' pl-chart-mini' : ''));
    const head = h('div', 'pl-chart-head');
    const legend = h('span', 'pl-axis');
    append(legend, h('span', 'pl-cpu-text', '━ CPU '), h('span', 'pl-mem-text', '━ Memory'));
    append(head, h('h2', 'pl-title', 'Load on this Mac'), legend);
    const plot = svg('svg', {viewBox: '0 0 600 140', preserveAspectRatio: 'none', role: 'img', class: 'pl-plot',
      'aria-label': 'CPU and memory the VMs use on this Mac over the last 10 minutes'},
    svg('path', {class: 'pl-grid', d: 'M0 1H600M0 70H600M0 139H600'}),
    svg('polyline', {class: 'pl-line-mem', points: M.chartPoints(data?.history, 'memory', 600, 140)}),
    svg('polyline', {class: 'pl-line-cpu', points: M.chartPoints(data?.history, 'cpu', 600, 140)}));
    const body = h('div', 'pl-chart-body');
    if (!mini) {
      const ticks = h('div', 'pl-axis pl-yaxis');
      append(ticks, h('span', '', '100%'), h('span', '', '50%'), h('span', '', '0%'));
      body.append(ticks);
    }
    body.append(plot);
    append(card, head, body);
    if (!mini) {
      const x = h('div', 'pl-axis pl-xaxis');
      append(x, h('span', '', '−10 min'), h('span', '', '−5 min'), h('span', '', 'Now'));
      card.append(x);
    }
    return card;
  }
  function ring(value, label, tone) {
    const wrap = h('div', 'pl-ring');
    const dash = (Number.isFinite(value) ? Math.max(0, Math.min(100, value)) : 0) / 100 * 263.9;
    const box = h('div', 'pl-ring-box');
    append(box, svg('svg', {viewBox: '0 0 100 100', 'aria-hidden': 'true'},
      svg('circle', {cx: '50', cy: '50', r: '42', class: 'pl-ring-track'}),
      svg('circle', {cx: '50', cy: '50', r: '42', class: 'pl-ring-fill pl-' + tone + '-stroke', 'stroke-dasharray': `${dash.toFixed(1)} 263.9`, transform: 'rotate(-90 50 50)'})),
    h('span', 'pl-ring-value', M.percent(value)));
    append(wrap, box, h('span', 'pl-ring-label', label));
    return wrap;
  }
  function rings(vm) {
    const card = h('section', 'pl-rings');
    card.append(h('h2', 'pl-title', vm ? vm.name : 'No VM running'));
    const row = h('div', 'pl-ring-row');
    append(row, ring(vm?.cpu, 'CPU', 'cpu'), ring(vm ? macShare(vm) : null, 'Of Mac memory', 'mem'));
    card.append(row);
    return card;
  }
  function shot(vm, {label = true} = {}) {
    const frame = h('div', 'pl-shot');
    frame.dataset.os = vm.kind === 'macvm' ? 'mac' : 'other';
    if (prefs.screenshots !== false && vm.shot?.src && isRunning(vm)) {
      let img = images.get(vm.uuid);
      if (!img) { img = h('img', 'pl-shot-img'); img.alt = `${vm.name} screen`; img.decoding = 'async'; images.set(vm.uuid, img); }
      if (img.getAttribute('src') !== vm.shot.src) img.src = vm.shot.src;
      frame.append(img);
      if (label) frame.append(h('span', 'pl-chip pl-run pl-shot-age', `Screen · ${Math.max(1, Math.round((Date.now() - vm.shot.at) / 1000))} s ago`));
    } else {
      const empty = h('div', 'pl-shot-empty');
      append(empty, icon(vm.status === 'stopped' ? 'shutdown' : vm.status === 'running' ? 'resume' : 'suspend'), h('span', '', M.status(vm).label));
      frame.append(empty);
    }
    return frame;
  }
  function alertLine(vm) {
    const message = vm.notice?.message || vm.error?.message;
    return message ? h('p', 'pl-alert', message) : null;
  }
  function meters(vm) {
    const box = h('div', 'pl-meters');
    if (isRunning(vm)) {
      append(box, readingRow('CPU', `${M.percent(vm.cpu)} · ${vm.cpus ?? '—'} vCPU`, 'cpu'), meter(vm.cpu, 'cpu'),
        readingRow('Memory', `${M.bytes(vm.memoryBytes)} on this Mac`, 'mem'), meter(memoryFill(vm), 'mem'));
    } else {
      const disk = vm.diskUsedBytes && vm.diskMB ? vm.diskUsedBytes / (vm.diskMB * 2 ** 20) * 100 : null;
      append(box, readingRow('Configured', [vm.cpus ? `${vm.cpus} vCPU` : '', M.megabytes(vm.memoryMB)].filter(Boolean).join(' · '), 'mute'),
        readingRow('Disk', `${M.bytes(vm.diskUsedBytes)} / ${M.megabytes(vm.diskMB)}`, 'dsk'), meter(disk, 'dsk'));
    }
    return box;
  }
  function vmCard(vm) {
    const card = h('article', 'pl-card pl-vm' + (vm.uuid === focus ? ' pl-focused' : ''));
    card.addEventListener('click', () => { focus = vm.uuid; render(); });
    const top = h('div', 'pl-vm-top');
    // Each card starts, resumes or suspends its VM in one tap, without focusing it first.
    const go = primaryButton(vm, {kind: 'round', className: 'pl-card-go'});
    append(top, h('strong', 'pl-name', vm.name), h('span', 'pl-push'), chip(vm), go);
    const foot = h('div', 'pl-foot');
    append(foot, h('span', '', [vm.network !== 'none' ? vm.network : '', vm.ip || ''].filter(Boolean).join(' · ') || vm.os),
      h('span', '', isRunning(vm) && vm.upSeconds != null ? `Up ${M.uptime(vm.upSeconds)}` : vm.os));
    append(card, top, meters(vm), alertLine(vm), foot);
    return card;
  }
  function actionRow(vm, {detail = true} = {}) {
    const row = h('div', 'pl-actions');
    row.append(primaryButton(vm, {className: 'pl-grow'}));
    if (vm.status === 'running' && !vm.pending) row.append(button('Shut down', {kind: 'square', glyph: 'shutdown', aria: `Shut down ${vm.name}`, onTap: () => power(vm, 'shutdown')}));
    if (M.canSnapshot(vm) && !vm.pending) row.append(button('Take snapshot', {kind: 'square', glyph: 'snapshot', aria: `Take a snapshot of ${vm.name}`, onTap: () => takeSnapshot(vm)}));
    if (detail && window.parallelsDetail) row.append(button('Details', {kind: 'square', glyph: 'more', aria: `Snapshots and settings for ${vm.name}`, onTap: () => openDetail(vm)}));
    return row;
  }
  function snapLine(vm) {
    const line = h('div', 'pl-snapline');
    const count = Array.isArray(vm.snapshots) ? vm.snapshots.length : null;
    append(line, h('span', '', count == null ? 'Snapshots unavailable' : count ? `${count} snapshot${count === 1 ? '' : 's'}` : 'No snapshots yet'),
      M.toolsNote(vm) ? h('span', 'pl-chip pl-sus', M.toolsNote(vm)) : null);
    return line;
  }
  function focusPanel(vm) {
    const panel = h('aside', 'pl-card pl-focus');
    const top = h('div', 'pl-vm-top');
    append(top, h('h2', 'pl-title', vm.name), chip(vm));
    append(panel, top, shot(vm), alertLine(vm), actionRow(vm), snapLine(vm));
    return panel;
  }
  function row(vm, {round = false} = {}) {
    const card = h('article', 'pl-card pl-row');
    const info = h('div', 'pl-row-info');
    const title = h('div', 'pl-row-title');
    append(title, h('strong', 'pl-name', vm.name), chip(vm));
    info.append(title);
    if (isRunning(vm)) {
      const line = h('div', 'pl-inline');
      append(line, h('span', 'pl-cpu-text', `CPU ${M.percent(vm.cpu)}`), meter(vm.cpu, 'cpu'), h('span', 'pl-mem-text', M.bytes(vm.memoryBytes)), meter(memoryFill(vm), 'mem'));
      info.append(line);
    } else info.append(h('span', 'pl-facts', M.facts(vm)));
    const alert = alertLine(vm);
    if (alert) info.append(alert);
    append(card, info, primaryButton(vm, {kind: round ? 'round' : 'primary'}));
    if (window.parallelsDetail) card.addEventListener('click', () => openDetail(vm));
    return card;
  }
  function scroller(className, key, children) {
    const box = h('div', className + ' pl-scroll');
    box.dataset.scroll = key;
    for (const child of children) box.append(child);
    return box;
  }

  // ---- whole-widget states ----
  function stateCard() {
    const card = h('section', 'pl-card pl-state');
    let tag = 'Waiting', title = 'Reading Parallels…', body = '', retry = false;
    if (data?.state === 'missing') {
      tag = 'Not on this Mac'; title = 'Parallels Desktop isn’t installed'; retry = true;
      body = 'Install Parallels Desktop Pro or Business, which include the prlctl tool Campo-Deck uses. Campo-Deck checks again every minute.';
    } else if (data?.state === 'error') {
      tag = 'Unavailable'; title = data.message || 'Campo-Deck couldn’t read Parallels'; retry = true;
      body = 'Parallels may be updating or starting. Campo-Deck tries again every few seconds.';
    } else if (data && !vmsShown().length) {
      tag = 'No VMs'; title = data.vms?.length ? 'No VMs chosen for this placement' : 'No virtual machines yet';
      body = data.vms?.length ? 'Choose which VMs to show in this placement’s settings.' : 'Create a VM in Parallels Desktop and it appears here.';
      if (data.vms?.length && host?.settings) append(card, h('span', 'pl-tag', tag), h('strong', 'pl-state-title', title), h('p', '', body),
        button('Choose VMs', {onTap: () => host.settings.open().catch(error => showNote(String(error?.message || error)))}));
      if (card.childElementCount) return card;
    }
    append(card, h('span', 'pl-tag', tag), h('strong', 'pl-state-title', title), body ? h('p', '', body) : null,
      retry ? button('Check now', {onTap: () => send('refresh')}) : null);
    return card;
  }

  // ---- layouts ----
  const BUILD = {
    full(vms, focused) {
      const main = h('main', 'pl-main');
      const left = h('div', 'pl-left');
      const top = h('section', 'pl-card pl-top');
      append(top, hero(), chart(), rings(focused?.status === 'running' ? focused : vms.find(vm => vm.status === 'running')));
      const list = h('section', 'pl-list');
      const head = h('div', 'pl-list-head');
      const total = vms.reduce((sum, vm) => sum + (vm.diskUsedBytes || 0), 0);
      append(head, h('h2', 'pl-title', 'Virtual machines'), h('span', 'pl-sub', `${M.counts(vms).running} / ${vms.length} running`),
        total ? h('span', 'pl-sub pl-push', `${M.bytes(total)} on disk`) : null);
      append(list, head, scroller('pl-cards', 'cards', vms.map(vmCard)));
      append(left, top, list);
      append(main, left, focusPanel(focused));
      return [header(), main];
    },
    featured(vms, focused) {
      const main = h('main', 'pl-main');
      const side = h('section', 'pl-card pl-side');
      const top = h('div', 'pl-vm-top');
      append(top, h('strong', 'pl-name pl-big-name', focused.name), chip(focused));
      const facts = h('span', 'pl-facts', [M.facts(focused), isRunning(focused) && focused.upSeconds != null ? `up ${M.uptime(focused.upSeconds)}` : ''].filter(Boolean).join(' · '));
      const values = h('div', 'pl-values');
      const value = (label, text, unit, tone, fill) => {
        const box = h('div', 'pl-value');
        const big = h('span', 'pl-val', text);
        if (unit) big.append(h('small', '', unit));
        append(box, h('span', 'pl-' + tone + '-text pl-label', label), big, meter(fill, tone));
        return box;
      };
      if (isRunning(focused)) {
        const cpu = M.percent(focused.cpu);
        append(values, value('CPU', cpu.replace('%', ''), cpu.endsWith('%') ? '%' : '', 'cpu', focused.cpu),
          value('Memory on this Mac', M.bytes(focused.memoryBytes).replace(' GB', ''), M.bytes(focused.memoryBytes).endsWith('GB') ? ' GB' : '', 'mem', memoryFill(focused)));
      } else {
        const used = M.bytes(focused.diskUsedBytes);
        append(values, value('Disk', used.replace(' GB', ''), used.endsWith('GB') ? ` / ${M.megabytes(focused.diskMB)}` : '', 'dsk',
          focused.diskUsedBytes && focused.diskMB ? focused.diskUsedBytes / (focused.diskMB * 2 ** 20) * 100 : 0));
      }
      append(side, top, facts, values, alertLine(focused), actionRow(focused), snapLine(focused));
      append(main, shot(focused), side);
      return [header({tabs: true}), main];
    },
    half(vms) {
      const cards = vms.map(vm => {
        const card = h('article', 'pl-card pl-tile');
        const top = h('div', 'pl-vm-top');
        append(top, h('strong', 'pl-name', vm.name), chip(vm));
        append(card, shot(vm, {label: false}), top, meters(vm), alertLine(vm), actionRow(vm));
        return card;
      });
      return [header(), scroller('pl-main pl-tiles', 'tiles', cards)];
    },
    column(vms) {
      const top = h('section', 'pl-card pl-top pl-top-mini');
      append(top, hero({short: true}), chart({mini: true}));
      return [header({compact: true}), top, scroller('pl-rows', 'rows', vms.map(vm => row(vm)))];
    },
    narrow(vms) {
      return [header({compact: true}), hero(), scroller('pl-rows', 'rows', vms.map(vm => row(vm, {round: true})))];
    },
    rows(vms) {
      return [header({compact: true}), scroller('pl-rows', 'rows', vms.map(vm => row(vm)))];
    },
  };
  const scale = () => Number.parseFloat(getComputedStyle(root).getPropertyValue('--px-scale')) || 1;

  function render() {
    // Keep each scroller's position across the rebuild.
    const scrolls = new Map([...app.querySelectorAll('[data-scroll]')].map(node => [node.dataset.scroll, [node.scrollTop, node.scrollLeft]]));
    layout = M.layoutFor(innerWidth, innerHeight, scale());
    root.dataset.layout = layout;
    const vms = vmsShown();
    focus = M.focusFor(vms, focus);
    const focused = vms.find(vm => vm.uuid === focus);
    let parts;
    if (view.detail && window.parallelsDetail && vms.some(vm => vm.uuid === view.detail)) {
      parts = window.parallelsDetail.build(vms.find(vm => vm.uuid === view.detail), detailContext);
    } else {
      view.detail = null;
      parts = !data || data.state !== 'ready' || !vms.length ? [header({compact: true}), stateCard()] : BUILD[layout](vms, focused);
    }
    if (note) {
      const toast = h('p', 'pl-note', note.text);
      toast.setAttribute('role', 'status');
      parts.push(toast);
    }
    app.replaceChildren(...parts);
    app.setAttribute('aria-busy', String(!data));
    for (const node of app.querySelectorAll('[data-scroll]')) {
      const saved = scrolls.get(node.dataset.scroll);
      if (saved) { node.scrollTop = saved[0]; node.scrollLeft = saved[1]; }
    }
    for (const uuid of images.keys()) if (!data?.vms?.some(vm => vm.uuid === uuid && vm.shot)) images.delete(uuid);
  }
  // What detail.js gets to build with.
  const detailContext = {h, append, svg, icon, mark, button, chip, meter, shot, alertLine, power, send, takeSnapshot, showNote,
    close: () => { view.detail = null; render(); }, rerender: () => render(), data: () => data, live};

  // ---- feed ----
  window.parallelsSample = sample => {
    if (!sample || !Array.isArray(sample.vms)) return;
    data = sample;
    readAt = Date.now();
    render();
    offer();
  };
  // Tell Dashledge which VMs this Mac has, for the placement's VM setting. Only when the
  // list changes, so an open settings sheet isn't redrawn every read. A saved choice for a
  // VM that's gone stays saved; the editor shows it as not available.
  let offered = '';
  function offer() {
    if (!host?.settings || !data) return;
    const options = M.vmOptions(data.vms);
    const key = JSON.stringify(options);
    if (key === offered) return;
    offered = key;
    host.settings.offer('vms', options).catch(() => { offered = ''; });
  }
  // The placement's own settings, live.
  function readPrefs(state) {
    const saved = state?.settings || {};
    return {vms: Array.isArray(saved.vms) && saved.vms.length ? saved.vms : ['*'], screenshots: saved.screenshots !== false};
  }
  let loading = false;
  function load() {
    if (loading) return;
    loading = true;
    const script = document.createElement('script');
    const done = () => { clearTimeout(timeout); script.remove(); loading = false; };
    const timeout = setTimeout(done, 3000);
    script.onload = script.onerror = done;
    script.src = 'snapshot.js?t=' + Date.now();
    document.head.append(script);
  }
  window.parallelsView = {
    setPrefs(next) { prefs = {...prefs, ...next}; render(); },
    render,
  };
  host?.subscribe?.(state => { prefs = readPrefs(state); render(); });
  // Check now in the placement's settings: read Parallels again.
  host?.settings?.onRefresh?.(() => send('refresh'));
  addEventListener('resize', () => render());
  load();
  setInterval(load, 2000);
  // The clock, "Live" and screenshot ages move between readings.
  setInterval(render, 15000);
})();
