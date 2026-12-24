// AI Plan Monitor view. Read-only on every display: which accounts a placement shows
// and what they're called live in its settings (Pages & layouts on the Mac), and the
// collector reads every account on its own schedule.
(() => {
  const M = globalThis.planModel;
  const host = window.Dashledge;
  const box = document.querySelector('.pm-widget');
  const view = document.getElementById('accounts');

  // Shown before the first snapshot so a placement isn't empty while the collector starts.
  const fallbackAccounts = [
    {id: 'claude:main', provider: 'Claude', name: 'Default', windows: [], state: 'checking'},
    {id: 'codex:local', provider: 'Codex', name: 'Current account', windows: [], state: 'checking'},
  ];
  // A reading that stops arriving for this long means the collector stopped.
  const OFFLINE_AFTER = 20000;
  let snapshot, offline = false, lastRead = 0, loading = false;
  let prefs = {accounts: ['*'], names: {}, fiveHour: true, weekDial: true, gauges: 'used', weekMark: 'used'};
  let drawn = '', offered = '';

  function el(tag, cls = '', text = '') {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    return node;
  }
  function accounts() {
    if (!snapshot) return fallbackAccounts;
    const result = [...snapshot.accounts];
    for (const item of fallbackAccounts) if (!result.some(a => a.provider === item.provider)) result.push(item);
    return result;
  }
  const context = () => ({loaded: !!snapshot, offline});

  function identity(a, alias) {
    const line = el('span', 'pm-identity'), mark = el('span', 'pm-mark');
    line.dataset.provider = a.provider;
    const img = el('img');
    img.src = a.provider.toLowerCase() + '-color.svg';
    img.alt = '';
    mark.append(img);
    mark.setAttribute('aria-hidden', 'true');
    const text = el('span', 'pm-idtext'), top = el('span', 'pm-idtop');
    top.append(el('strong', '', a.provider));
    if (a.plan) top.append(el('span', 'pm-plan', a.plan));
    text.append(top, el('span', 'pm-alias', alias || a.name));
    line.append(mark, text);
    return line;
  }
  // `week` marks on the scale how much of the week is left or gone.
  function dial(w, now, week = null) {
    const face = el('div', 'pm-dial'), scale = el('i', 'pm-scale'), arc = el('i', 'pm-arc'), center = el('span', 'pm-dial-center');
    const s = w && M.windowState(w, now), shown = s && M.gauge(s.left, prefs.gauges);
    arc.style.setProperty('--sweep', ((shown ?? 0) * 2.7) + 'deg');
    scale.setAttribute('aria-hidden', 'true');
    arc.setAttribute('aria-hidden', 'true');
    if (s) {
      const value = el('span', 'pm-value');
      value.append(el('b', '', String(shown)), el('small', '', '%'));
      center.append(value, el('span', 'pm-dial-label', prefs.gauges));
      face.setAttribute('role', 'img');
      face.setAttribute('aria-label', shown + '% ' + prefs.gauges + ' · ' + w.label + (week ? ' · ' + M.positionText(week, prefs.gauges, prefs.weekMark) : ''));
    } else {
      center.append(el('b', 'pm-no-reading', '—'));
      face.setAttribute('aria-hidden', 'true');
    }
    face.append(scale, arc, center);
    if (week) {
      const now = el('i', 'pm-now');
      now.style.setProperty('--at', (M.gauge(week.time, prefs.weekMark) * 2.7) + 'deg');
      now.setAttribute('aria-hidden', 'true');
      face.append(now);
    }
    return face;
  }
  function meter(w, now) {
    const s = M.windowState(w, now), shown = M.gauge(s.left, prefs.gauges), row = el('div', 'pm-window'), labels = el('div', 'pm-window-label');
    row.dataset.level = s.level;
    const when = s.expired ? 'reset' : s.idle ? 'not started' : w.reset ? M.windowCaption(w, now).replace('Resets in ', 'resets ') : '';
    labels.append(el('span', '', w.label), el('b', '', shown + '% ' + prefs.gauges));
    const bar = el('div', 'pm-track'), fill = el('i');
    fill.style.width = shown + '%';
    bar.append(fill);
    row.append(labels, bar);
    if (when) row.append(el('small', 'pm-when', when));
    return row;
  }

  function paceLine(text, warn) {
    const line = el('span', 'pm-pace');
    text.split(' · ').forEach((part, i, all) => line.append(el('span', '', part + (i < all.length - 1 ? ' · ' : ''))));
    line.dataset.warn = String(warn);
    return line;
  }
  // One window as a dial with its caption. A weekly one also says where it stands in the week.
  function instrument(w, now) {
    const box = el('div', 'pm-instrument'), caption = el('div', 'pm-summary');
    const week = prefs.weekDial && w === M.weekWindow([w], now) ? M.position(w, now) : null;
    box.dataset.level = M.windowState(w, now).level;
    box.append(dial(w, now, week), caption);
    caption.append(el('strong', 'pm-caption', w.label + ' allowance'));
    const when = M.windowCaption(w, now);
    if (when) caption.append(el('span', 'pm-reset', when));
    const ahead = M.paceText(M.pace(w, now), w.reset, now), runsOut = ahead.startsWith('At this pace');
    if (week) caption.append(paceLine(M.positionText(week, prefs.gauges, prefs.weekMark), false));
    if (ahead && (!week || runsOut)) caption.append(paceLine(ahead, runsOut));
    return box;
  }

  function accountCard(a, alias, now) {
    const card = el('section', 'pm-account'), status = M.accountStatus(a, now, context());
    card.dataset.provider = a.provider;
    card.setAttribute('aria-label', a.provider + ' · ' + (alias || a.name));
    card.append(identity(a, alias));
    const primary = status.reading ? M.primaryWindow(a.windows, now) : null, s = primary && M.windowState(primary, now);
    card.dataset.level = s?.level || 'none';
    const main = el('div', 'pm-instruments');
    // The week gets a dial of its own when another window is the tightest.
    const week = primary && prefs.weekDial ? M.weekWindow(a.windows, now) : null, second = week !== primary ? week : null;
    if (primary) {
      main.append(instrument(primary, now));
      if (second) {
        const box = instrument(second, now);
        box.classList.add('pm-week');
        main.append(box);
        main.dataset.dials = '2';
      }
    } else {
      const box = el('div', 'pm-instrument'), caption = el('div', 'pm-summary');
      box.append(dial(null, now), caption);
      main.append(box);
      caption.append(el('strong', 'pm-caption', status.title));
      if (status.detail) caption.append(el('span', 'pm-reset pm-guidance', status.detail));
    }
    card.append(main);
    const others = primary ? a.windows.filter(w => w !== primary && M.windowState(w, now)) : [];
    if (others.length) {
      const meters = el('div', 'pm-meters');
      for (const w of others.slice(0, 3)) {
        const row = meter(w, now);
        // Shown only where the tile has no room for the week's dial.
        if (w === second) row.classList.add('pm-week-meter');
        meters.append(row);
      }
      meters.dataset.only = String(others.length === 1 && others[0] === second);
      card.append(meters);
    }
    const foot = el('div', 'pm-foot');
    if (status.reading) {
      const stamp = el('span', 'pm-stamp', status.title);
      stamp.dataset.tone = status.tone;
      if (status.detail) stamp.title = status.detail;
      foot.append(stamp);
    }
    for (const b of M.badges(a)) {
      const chip = el('span', 'pm-chip', b.text);
      chip.dataset.tone = b.tone;
      foot.append(chip);
    }
    if (foot.childElementCount) card.append(foot);
    if (status.reading && status.tone === 'warn' && status.detail) card.append(el('p', 'pm-stale', status.detail));
    return card;
  }

  /** Every account with the windows this placement shows. */
  const shown = now => accounts().map(a => M.shownAccount(a, prefs.fiveHour, now));

  // Every account in view at once: the split follows their number and the tile's size.
  function arrange() {
    const cards = view.querySelectorAll('.pm-account'), count = cards.length;
    if (!count || !view.clientWidth || !view.clientHeight) return;
    const {rows, columns, scroll} = M.arrange(count, view.clientWidth, view.clientHeight);
    // A last row with fewer accounts shares the full width too.
    const last = count - (rows - 1) * columns;
    box.style.setProperty('--rows', rows);
    view.style.setProperty('--columns', columns);
    view.style.setProperty('--tracks', columns * last);
    view.dataset.scroll = String(scroll);
    cards.forEach((card, i) => { card.style.gridColumn = scroll ? '' : 'span ' + (i < count - last ? last : columns); });
  }

  function draw() {
    const now = Date.now(), visible = M.visibleAccounts(shown(now), prefs);
    const version = JSON.stringify([visible, prefs.names, prefs.fiveHour, prefs.weekDial, prefs.gauges, prefs.weekMark, !!snapshot, offline, Math.floor(now / 60000)]);
    if (version === drawn) return;
    drawn = version;
    // Keep the user's place in a row of accounts across live updates.
    const scroll = view.scrollLeft;
    view.replaceChildren();
    box.dataset.single = String(visible.length === 1);
    box.dataset.count = String(visible.length);
    if (!visible.length) {
      const empty = el('div', 'pm-empty');
      const none = !prefs.accounts.length;
      empty.append(el('strong', '', none ? 'No accounts chosen' : 'Account not on this Mac'),
        el('span', '', 'Choose accounts for this placement in Pages & layouts.'));
      view.append(empty);
    }
    for (const a of visible) view.append(accountCard(a, prefs.names?.[a.id], now));
    arrange();
    view.scrollLeft = scroll;
  }

  // Tell Dashledge which accounts this Mac has, for the placement's settings. Only when
  // the list or a status line changes, so an open settings sheet isn't redrawn every poll.
  function offer() {
    if (!snapshot) return;
    const options = M.accountOptions(shown(Date.now()), Date.now(), context(), prefs.gauges);
    const key = JSON.stringify(options);
    if (key === offered) return;
    offered = key;
    host.settings.offer('accounts', options).catch(() => { offered = ''; });
  }

  window.plansSample = data => {
    if (!data || !Array.isArray(data.accounts)) return;
    snapshot = data;
    lastRead = Date.now();
    offline = false;
    draw();
    offer();
  };
  // The collector writes snapshot.js; a missing file means it hasn't finished its first pass.
  function load() {
    if (loading) return;
    loading = true;
    const script = el('script');
    const finish = () => {
      clearTimeout(timeout);
      script.remove();
      loading = false;
      if (snapshot && Date.now() - lastRead > OFFLINE_AFTER && !offline) { offline = true; draw(); offer(); }
    };
    const timeout = setTimeout(finish, 3000);
    script.onload = script.onerror = finish;
    script.src = 'snapshot.js?t=' + Date.now();
    document.head.append(script);
  }

  host.subscribe(state => {
    const s = state.settings || {}, gauges = s.gauges === 'left' ? 'left' : 'used';
    prefs = {accounts: Array.isArray(s.accounts) ? s.accounts : ['*'], names: s.names && typeof s.names === 'object' ? s.names : {}, fiveHour: s.fiveHour !== false, weekDial: s.weekDial !== false, gauges,
      weekMark: s.weekMark === 'match' ? gauges : s.weekMark === 'left' ? 'left' : 'used'};
    // Dials and meters follow the placement's Highlight color unless it keeps the providers' own.
    box.dataset.providerColors = String(s.providerColors === true);
    draw();
    offer();
  });
  // Check now in the placement's settings: read every account again.
  host.settings.onRefresh(() => host.command('refresh').catch(() => {}));
  new ResizeObserver(arrange).observe(view);
  load();
  setInterval(load, 5000);
  // Reset countdowns and "Updated 3m ago" move with the clock between readings.
  setInterval(() => { draw(); offer(); }, 15000);
})();
