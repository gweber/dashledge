// What the AI Plan Monitor shows, computed without the DOM. widget.js renders what these
// return; tests load this file with node:vm.
(function (root) {
"use strict";

const LOW = 25, CRITICAL = 10, WEEK = 10080, FIVE_HOURS = 300;
// A reading older than this is called out even if the collector didn't flag it.
const OLD_READING = 10 * 60000;

/** Whole percent left, so a changing reading can't shift its neighbors with decimals. */
function remaining(w) { return Math.max(0, Math.min(100, Math.round(100 - w.used))); }

/** A window as the view reads it. A window past its reset counts as full until the next reading. */
function windowState(w, now) {
  if (!Number.isFinite(w?.used)) return null;
  const expired = !!w.reset && w.reset <= now;
  const left = expired ? 100 : remaining(w);
  const level = left <= 0 ? 'out' : left <= CRITICAL ? 'critical' : left <= LOW ? 'low' : 'ok';
  return {left, expired, idle: !expired && w.used === 0 && !w.reset, level};
}

/** Providers don't always report a window's length, so its name counts too. */
function isFiveHour(w) { return w.minutes === FIVE_HOURS || /(^|· )5-hour$/.test(w.label || ''); }

/**
 * An account as a placement shows it. Without the 5-hour allowance its windows are left out,
 * unless the account has no other. One that is used up still sets `fiveHourOut`, so the tile
 * can say why requests are refused.
 */
function shownAccount(a, fiveHour, now) {
  if (fiveHour) return a;
  const readable = (a.windows || []).filter(w => windowState(w, now)), rest = readable.filter(w => !isFiveHour(w));
  if (!rest.length || rest.length === readable.length) return a;
  return {...a, windows: rest, fiveHourOut: readable.some(w => isFiveHour(w) && windowState(w, now).level === 'out')};
}

/** The tightest window: least left, then the soonest reset. */
function primaryWindow(windows, now) {
  let best = null, bestState = null;
  for (const w of windows || []) {
    const s = windowState(w, now);
    if (!s) continue;
    const sooner = (w.reset ?? Infinity) < (best?.reset ?? Infinity);
    if (!best || s.left < bestState.left || (s.left === bestState.left && sooner)) { best = w; bestState = s; }
  }
  return best;
}

/**
 * Where usage is heading, from how much of the window has passed. Only for windows whose length the
 * provider reported, and only once a tenth of the window has passed, so early bursts don't alarm.
 * `outAt` is set when the current rate would use the rest before the reset.
 */
function pace(w, now) {
  if (!w?.minutes || !w.reset || w.reset <= now || !(w.used > 0) || w.used >= 100) return null;
  const span = w.minutes * 60000, start = w.reset - span, spent = now - start;
  if (spent < span * 0.1 || spent >= span) return null;
  const projected = w.used * span / spent;
  const outAt = projected > 100 ? now + (100 - w.used) * spent / w.used : null;
  return {projected: Math.round(projected), elapsed: spent / span, outAt};
}

function until(ts, now) {
  const mins = Math.max(1, Math.ceil((ts - now) / 60000));
  if (mins < 60) return mins + 'm';
  if (mins < 1440) return Math.floor(mins / 60) + 'h ' + mins % 60 + 'm';
  return Math.floor(mins / 1440) + 'd ' + Math.floor(mins % 1440 / 60) + 'h';
}

function ago(ts, now) {
  const mins = Math.max(0, Math.floor((now - ts) / 60000));
  return mins < 1 ? 'just now' : mins < 60 ? mins + 'm ago' : mins < 1440 ? Math.floor(mins / 60) + 'h ago' : Math.floor(mins / 1440) + 'd ago';
}

function paceText(p, reset, now) {
  if (!p) return '';
  if (p.outAt && p.outAt < reset) return 'At this pace, runs out in ' + until(p.outAt, now);
  return 'On pace for ' + Math.min(p.projected, 100) + '% used by reset';
}

/** The account's weekly window, if its provider reports one with a reset: "Weekly" first, else the tightest. */
function weekWindow(windows, now) {
  const weekly = (windows || []).filter(w => w.minutes === WEEK && w.reset > now && windowState(w, now));
  return weekly.find(w => w.label === 'Weekly') || primaryWindow(weekly, now);
}

/**
 * How the allowance left compares with the time left in the window, both in whole percent.
 * `spare` is the difference: positive when more allowance than time is left.
 */
function position(w, now) {
  const s = windowState(w, now);
  if (!s || !w.minutes || !w.reset || w.reset <= now) return null;
  const time = Math.max(0, Math.min(100, Math.round((w.reset - now) / (w.minutes * 600))));
  return {time, left: s.left, spare: s.left - time};
}

/** `show` is what the gauges show, `mark` what the week's mark shows; the verdict depends on neither. */
function positionText(p, show = 'left', mark = show) {
  if (!p) return '';
  const verdict = Math.abs(p.spare) < 3 ? 'right on pace' : p.spare > 0 ? p.spare + (show === 'used' ? '% under pace' : '% to spare') : -p.spare + '% over pace';
  return gauge(p.time, mark) + '% of the week ' + (mark === 'used' ? 'gone' : 'left') + ' · ' + verdict;
}

/** A share left as a gauge or the week's mark shows it: what is left, or what is used with the rest open on the other side. */
function gauge(left, show = 'left') { return show === 'used' ? 100 - left : left; }

/** The line under the dial for a window. */
function windowCaption(w, now) {
  const s = windowState(w, now);
  if (!s) return '';
  if (s.expired) return 'Reset · updating';
  if (s.idle) return 'Starts with your next request';
  return w.reset ? 'Resets in ' + until(w.reset, now) : '';
}

const titles = {
  signedOut: 'Not signed in', noPlan: 'No subscription', empty: 'No limits reported',
  missing: 'Not installed', limited: 'Checks paused', error: 'Can’t reach provider',
};

/**
 * One account's status for the tile and the settings list.
 * `reading` says whether windows can be shown; `tone` is calm, warn or alert.
 */
function accountStatus(a, now, {loaded = true, offline = false} = {}) {
  const reading = !!a.at && (a.windows || []).some(w => windowState(w, now));
  if (!loaded && !offline) return {reading: false, tone: 'calm', title: 'Checking…', detail: 'Reading accounts on this Mac'};
  if (offline && !reading) return {reading: false, tone: 'alert', title: 'Monitor stopped', detail: 'Campo-Deck will reconnect on its own.'};
  if (a.state === 'checking' && !reading) return {reading: false, tone: 'calm', title: 'Checking…', detail: 'Reading this account'};
  if (reading) {
    const old = a.stale || offline || now - a.at > OLD_READING;
    const detail = a.stale ? a.message || '' : offline ? 'Campo-Deck will reconnect on its own.' : '';
    return {reading, tone: old ? 'warn' : 'calm', title: (old ? 'Last reading ' : 'Updated ') + ago(a.at, now), detail};
  }
  return {reading, tone: ['limited', 'error'].includes(a.state) ? 'warn' : 'alert',
    title: titles[a.state] || 'No reading yet', detail: a.message || ''};
}

/**
 * Accounts a placement shows, in discovery order. `accounts` is this placement's
 * list: `["*"]` (the default) is every account, including ones found later. An account whose
 * provider's app isn't installed is offered in settings but shows only where it was chosen.
 */
function visibleAccounts(all, prefs) {
  const chosen = Array.isArray(prefs?.accounts) ? prefs.accounts : ['*'];
  return chosen.includes('*') ? all.filter(a => !a.absent) : all.filter(a => chosen.includes(a.id));
}

// A card reads well from about this size, and stays legible down to the smaller one.
const CARD = {width: 300, height: 330}, SMALLEST = {width: 240, height: 150};

/**
 * Rows and columns that show `count` accounts at once on a tile: the fewest rows whose cards
 * have room, else the split with the largest cards. When no split leaves a legible card, one
 * row to swipe through, with as many columns in view as fit.
 */
function arrange(count, width, height) {
  let best = null;
  for (let rows = 1; rows <= count; rows++) {
    const columns = Math.ceil(count / rows), w = width / columns, h = height / rows;
    if (Math.ceil(count / columns) !== rows || w < SMALLEST.width || h < SMALLEST.height) continue;
    const size = Math.min(w / CARD.width, h / CARD.height);
    if (!best || (best.size < .85 && size > best.size)) best = {rows, columns, size};
  }
  if (best) return {rows: best.rows, columns: best.columns, scroll: false};
  const columns = Math.max(1, Math.min(count, Math.floor(width / SMALLEST.width)));
  return {rows: 1, columns, scroll: count > columns};
}

/** Small facts worth a glance: a reached limit and banked resets. */
function badges(a) {
  const out = [];
  if (a.reached) out.push({tone: 'alert', text: 'Limit reached'});
  else if (a.fiveHourOut) out.push({tone: 'alert', text: '5-hour limit reached'});
  if (a.resets > 0) out.push({tone: 'calm', text: a.resets === 1 ? '1 reset banked' : a.resets + ' resets banked'});
  return out;
}

/**
 * What this view offers Dashledge for the placement's "Accounts" setting: each account
 * with its status, so the settings list reads like the tile.
 */
function accountOptions(all, now, context, show = 'left') {
  return all.map(a => {
    const s = accountStatus(a, now, context), p = s.reading && primaryWindow(a.windows, now);
    const detail = p ? gauge(windowState(p, now).left, show) + '% ' + show + ' · ' + p.label + ' · ' + s.title : s.title + (s.detail ? ' — ' + s.detail : '');
    return {value: a.id, label: a.provider + (a.plan ? ' ' + a.plan : '') + ' · ' + a.name, detail: detail.slice(0, 120)};
  });
}

root.planModel = {LOW, CRITICAL, OLD_READING, remaining, windowState, shownAccount, primaryWindow, weekWindow, position, positionText, gauge, pace, until, ago, paceText, windowCaption, titles, accountStatus, visibleAccounts, arrange, badges, accountOptions};
})(globalThis);
