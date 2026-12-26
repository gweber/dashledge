// Dashledge's player for packages' long-form audio (the `audio` capability). It lives in
// the hidden `audio` window, so it keeps playing whatever the Edge, the preview or Settings
// do. Rust (src-tauri/src/package_audio.rs) hands it a book's tracks as
// dashledge-audio:// URLs it streams in byte ranges, and the views' controls; it reports
// what it's doing back, which Rust passes to the package's views and connector.
import {chapterAt, chapterStep, cleanRate, clampPosition, locate, total} from './audio-queue.js';
import {thisComputerLower} from './platform.js';

const tauri = window.__TAURI__;
const audio = document.getElementById('player');
audio.preservesPitch = true;

let book = null; // {session, tracks, meta, index, rate, sleepAt, retried}
let reportedAt = 0, playingSince = 0, listened = 0, pendingSeek = null;
const FADE = 10000;

// Until a track's metadata loads, its place is the seek still pending, not 0.
const position = () => (book ? book.tracks[book.index].start + (pendingSeek ?? (audio.currentTime || 0)) : 0);

// Start again from where it was: after a failed stream, play() on the same element only
// rejects, so a tap on Play reloads the track.
function reload() {
  const at = locate(book.tracks, clampPosition(book.tracks, position())) || {index: book.index, offset: 0};
  book.error = '';
  book.retried = false;
  load(at.index, at.offset, true);
  report(true);
}
const resume = () => { if (book.error || audio.error) reload(); else audio.play().catch(() => {}); };

function status() {
  if (!book) return 'stopped';
  if (book.ended) return 'ended';
  if (book.error) return 'error';
  if (audio.paused) return book.loading ? 'loading' : 'paused';
  return 'playing';
}

// Real time spent playing, at any rate: what the server counts as listening.
function count() {
  const now = Date.now();
  if (playingSince) listened += Math.min(10, (now - playingSince) / 1000);
  playingSince = book && !audio.paused ? now : 0;
}

function report(force = false) {
  if (!book) return;
  const now = Date.now();
  if (!force && now - reportedAt < 1000) return;
  reportedAt = now;
  count();
  const state = {status: status(), position: position(), duration: total(book.tracks), rate: book.rate, listened,
    sleep: book.sleepAt ? Math.max(0, (book.sleepAt - now) / 1000) : null, error: book.error || ''};
  listened = 0;
  tauri.core.invoke('package_audio_report', {session: book.session, state}).catch(() => {});
}

// Play track `index` from `offset` seconds.
function load(index, offset, play) {
  book.index = index;
  book.loading = true;
  pendingSeek = offset;
  audio.src = book.tracks[index].url;
  audio.defaultPlaybackRate = audio.playbackRate = book.rate;
  if (play) audio.play().catch(() => {});
}

function seek(to, play = !audio.paused) {
  const at = locate(book.tracks, clampPosition(book.tracks, to));
  if (!at) return;
  book.ended = false;
  if (at.index !== book.index) return load(at.index, at.offset, play);
  audio.currentTime = at.offset;
  if (play) audio.play().catch(() => {});
}

function nowPlaying() {
  const session = navigator.mediaSession;
  if (!session || !book) return;
  try {
    session.metadata = new MediaMetadata({title: book.meta.title || '', artist: book.meta.artist || '', album: book.meta.album || ''});
  } catch {}
  const chapters = book.meta.chapters || [];
  const handlers = {
    play: () => book && resume(),
    pause: () => audio.pause(),
    seekbackward: e => seek(position() - (e?.seekOffset || 15)),
    seekforward: e => seek(position() + (e?.seekOffset || 30)),
    seekto: e => Number.isFinite(e?.seekTime) && seek(e.seekTime),
    previoustrack: () => { const to = chapterStep(chapters, position(), -1); if (to !== null) seek(to); },
    nexttrack: () => { const to = chapterStep(chapters, position(), 1); if (to !== null) seek(to); },
  };
  for (const [name, fn] of Object.entries(handlers)) { try { session.setActionHandler(name, fn); } catch {} }
}

function stop() {
  count();
  if (book) { book.ended = false; book.error = ''; }
  audio.pause();
  report(true);
  const last = book;
  book = null;
  audio.removeAttribute('src');
  audio.load();
  if (navigator.mediaSession) navigator.mediaSession.metadata = null;
  if (last) tauri.core.invoke('package_audio_report', {session: last.session, state: {status: 'stopped', position: 0, duration: 0, rate: 1, listened: 0}}).catch(() => {});
}

const commands = {
  load(c) {
    if (book) stop();
    book = {session: c.session, tracks: c.tracks, meta: c.meta || {}, index: 0, rate: cleanRate(c.rate), sleepAt: 0, retried: false, ended: false, error: ''};
    const at = locate(book.tracks, clampPosition(book.tracks, c.position)) || {index: 0, offset: 0};
    nowPlaying();
    load(at.index, at.offset, true);
    report(true);
  },
  play: () => { if (book.ended) seek(0, true); else resume(); },
  pause: () => audio.pause(),
  seek: c => seek(c.value),
  skip: c => seek(position() + c.value),
  rate: c => { book.rate = cleanRate(c.value); audio.defaultPlaybackRate = audio.playbackRate = book.rate; report(true); },
  sleep: c => { book.sleepAt = c.value ? Date.now() + c.value * 60000 : 0; if (!book.sleepAt) audio.volume = 1; report(true); },
  stop: () => stop(),
};

tauri.event.listen('package-audio-command', ({payload}) => {
  if (!payload || typeof payload !== 'object') return;
  if (payload.op !== 'load' && payload.session !== book?.session) return;
  commands[payload.op]?.(payload);
});

audio.addEventListener('loadedmetadata', () => {
  if (!book) return;
  if (pendingSeek !== null) { audio.currentTime = pendingSeek; pendingSeek = null; }
  audio.playbackRate = book.rate;
});
audio.addEventListener('playing', () => { if (book) { book.loading = false; book.error = ''; book.retried = false; } count(); report(true); });
audio.addEventListener('pause', () => { count(); report(true); });
audio.addEventListener('ratechange', () => report(true));
audio.addEventListener('seeked', () => report(true));
// Positions and the sleep timer follow playback itself: a hidden window's timers are slowed.
audio.addEventListener('timeupdate', () => {
  if (!book) return;
  // The sleep timer fades out over its last 10 seconds, then pauses at full volume again.
  const left = book.sleepAt ? book.sleepAt - Date.now() : Infinity;
  audio.volume = left < FADE ? Math.max(0, left / FADE) : 1;
  if (book.sleepAt && left <= 0) { book.sleepAt = 0; audio.pause(); audio.volume = 1; }
  report();
});
audio.addEventListener('ended', () => {
  if (!book) return;
  if (book.index + 1 < book.tracks.length) return load(book.index + 1, 0, true);
  count();
  book.ended = true;
  report(true);
});
// A read that failed (the server went away a moment): try once more from the same place.
audio.addEventListener('error', () => {
  if (!book || !audio.getAttribute('src')) return;
  if (!book.retried) {
    book.retried = true;
    const at = position();
    setTimeout(() => { if (book) { const l = locate(book.tracks, at); load(l.index, l.offset, true); } }, 1500);
    return;
  }
  // Rust replaces this with why a read failed, when one did.
  book.error = audio.error?.code === 4 ? 'This file’s format didn’t play on ' + thisComputerLower + '.' : 'Campo-Deck couldn’t stream this from the server.';
  book.loading = false;
  report(true);
});

// Exposed for the chapter arithmetic's tests and for debugging in the inspector.
window.__dashledgeAudio = {position, status, chapterAt: () => chapterAt(book?.meta?.chapters || [], position())};
