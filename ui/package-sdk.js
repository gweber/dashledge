// Dashledge package SDK. The widget host injects this script into every package
// view. Views run in a sandboxed frame with no access to the app, so everything
// they need from Dashledge arrives here by message from the dashboard:
//   state   theme, display name and instance details (window.Dashledge.subscribe)
//   touch   touches from the Edge, replayed as pointer events, scrolls and taps
//   blur    the page holding the view was hidden
//   activity how much the view may do: running, passing (just swiped to) or paused
//   reply   the answer to window.Dashledge.command()
//   metrics this Mac's readings, for views that declare mac.metrics
//   refresh Check now in the placement's settings, for views that declare settings.choices
//   keyboard what's typed on a keyboard opened with suggest(), for the view's rows
//   webview  whether the web page Dashledge lays over the view is showing
// `window.Zurface` is the same object, for views written against that API.
(() => {
  const host = window.parent;
  if (host === window) return;
  const send = message => host.postMessage({dashledge: 1, ...message}, '*');

  // ---- Pausing. A page that isn't showing behaves like a browser's background tab: no
  // animation frames or CSS animations, timers at most once a second, and document.hidden
  // is true. Messages (data, metrics, streams) keep arriving, so no history gets a gap.
  // These wrap the browser's own functions before any script of the view runs.
  const SLOW = 1000;
  let level = 'running', setLevel = next => { level = next; };
  const draws = () => level !== 'paused', works = () => level === 'running';
  if (window.requestAnimationFrame) {
    const request = window.requestAnimationFrame.bind(window), cancel = window.cancelAnimationFrame.bind(window);
    const later = window.setTimeout.bind(window), every = window.setInterval.bind(window);
    const held = new Map(), moved = new Map(); // held ID → callback, then → the browser's ID
    let nextHeld = -1;
    window.requestAnimationFrame = callback => {
      if (draws() || typeof callback !== 'function') return request(callback);
      held.set(nextHeld, callback);
      return nextHeld--;
    };
    window.cancelAnimationFrame = id => {
      if (held.delete(id)) return;
      if (moved.has(id)) { cancel(moved.get(id)); moved.delete(id); } else cancel(id);
    };
    window.setTimeout = (callback, delay, ...args) => later(callback, works() ? delay : Math.max(SLOW, Number(delay) || 0), ...args);
    window.setInterval = (callback, delay, ...args) => {
      if (typeof callback !== 'function' || Number(delay) >= SLOW) return every(callback, delay, ...args);
      let ran = -Infinity;
      return every(() => {
        const now = performance.now();
        if (!works() && now - ran < SLOW) return;
        ran = now;
        callback(...args);
      }, delay);
    };
    const still = document.createElement('style');
    still.textContent = '*,*::before,*::after{animation-play-state:paused!important}';
    const covered = Object.getOwnPropertyDescriptor(Document.prototype, 'hidden').get;
    const hidden = () => !works() || covered.call(document);
    Object.defineProperty(document, 'hidden', {configurable: true, get: hidden});
    Object.defineProperty(document, 'visibilityState', {configurable: true, get: () => hidden() ? 'hidden' : 'visible'});
    setLevel = next => {
      const before = document.hidden;
      level = next;
      if (draws()) {
        still.remove();
        const waiting = [...held];
        held.clear();
        for (const [id, callback] of waiting) moved.set(id, request(time => { moved.delete(id); callback(time); }));
      } else (document.head || document.documentElement).append(still);
      if (document.hidden !== before) document.dispatchEvent(new Event('visibilitychange', {bubbles: true}));
    };
  }
  let state = {instanceID: '', touchMode: false, displayName: '',
    theme: {mode: 'dark', id: 'dashledge', name: 'Campo-Deck', primary: '#edf0e6', accent: '#f88d4f',
      background: '#0c0e0e', surface: '#141817', line: '#343936', track: '#242a2a', radius: 15, font: '-apple-system,BlinkMacSystemFont,"Helvetica Neue",sans-serif'}};
  const subscribers = new Set(), pending = new Map(), dataListeners = new Set(), metricListeners = new Set(), refreshListeners = new Set();
  let latest = null, metrics = null, metricsWanted = false;
  let nextId = 1;

  // --px-scale keeps px-authored sizes at their reference-canvas physical size
  // when the view renders natively: the factor the 1920 × 540 canvas was scaled by.
  function pxScale() {
    if (state.viewport !== 'native') return 1;
    const width = window.innerWidth, height = window.innerHeight, wide = width >= height;
    return Math.max(0.25, Math.min(width / (wide ? 1920 : 540), height / (wide ? 540 : 1920)));
  }
  function applyTheme() {
    const root = document.documentElement;
    root.style.setProperty('--text', state.theme.primary);
    root.style.setProperty('--accent', state.theme.accent);
    // The surfaces of a theme the user chose. Dashledge's own look sets none, so a view keeps
    // the shades it names as fallbacks: var(--theme-bg, #0b1019). The UI kit reads these too.
    const t = state.theme, chosen = t.id && t.id !== 'dashledge';
    for (const [name, value] of [['--theme-bg', t.background], ['--theme-surface', t.surface], ['--theme-line', t.line],
      ['--theme-track', t.track], ['--theme-radius', t.radius + 'px'], ['--theme-font', t.font]]) {
      root.style.setProperty(name, chosen ? value : ''); // '' removes it
    }
    root.dataset.theme = t.id || 'dashledge';
    root.style.setProperty('--px-scale', String(pxScale()));
    root.dataset.viewport = state.viewport || 'reference';
  }
  window.addEventListener('resize', () => applyTheme());

  const api = {
    subscribe(callback) {
      subscribers.add(callback);
      callback(state);
      return () => subscribers.delete(callback);
    },
    // Ask the host to run a command the package's manifest declares.
    command(name, args) {
      return new Promise((resolve, reject) => {
        const id = nextId++;
        pending.set(id, {resolve, reject});
        send({type: 'command', id, name, args});
      });
    },
  };
  // Data from the package's declarative polls or connector: {rev, data, error}.
  api.onData = callback => {
    dataListeners.add(callback);
    if (latest) callback(latest);
    return () => dataListeners.delete(callback);
  };
  // The name to show for this placement's server: the user's name for the
  // connection, else the name the server reports, else the address's host.
  api.displayName = serverName => state.displayName || String(serverName || state.serverName || '').trim() || state.host || '';
  // The manifest's connection type the placement's connection was made for ('' without types).
  api.connectionType = () => state.connectionType || '';
  // Run an action the manifest declares, with values for its {placeholders}.
  // `{connection: i}` sends it to the placement's i-th connection instead of its first.
  api.action = (id, args = {}, options = {}) => api.command('action', {id, args, connection: options.connection});

  // ---- Capabilities: each works only when the manifest's permissions declare it ----
  // settings: this placement's values, also in subscribe() state; open() shows the
  // same editor as Pages & layouts and resolves with the saved values or null.
  api.settings = {
    get values() { return {...(state.settings || {})}; },
    open: () => api.command('settings.open'),
    // Change some of this placement's settings, after a tap in the view: {id: value}.
    set: values => api.command('settings.set', {values}),
    // settings.choices: the options this view found for one of its dynamic settings,
    // as [{value, label, detail?}]. Settings editors list the latest offer.
    offer: (setting, options) => api.command('settings.offer', {setting, options}),
    // Called when someone taps Check now in this placement's settings.
    onRefresh(callback) {
      refreshListeners.add(callback);
      return () => refreshListeners.delete(callback);
    },
  };
  // reminders (bundled widgets only): Apple Reminders through EventKit. read() returns
  // {permission: 'allowed'|'request'|'denied', lists, defaultList, items}; request: true
  // asks macOS once, while the widget is on screen. Changes resolve with {ok, item}.
  // onChange fires when reminders change anywhere: here, in Reminders, through Siri.
  const changeListeners = new Set();
  let changeTimer = 0, lastChange = null;
  async function pollChanges() {
    if (!changeListeners.size) { changeTimer = 0; return; }
    if (!document.hidden) {
      try {
        const count = await api.command('reminders.changes');
        if (lastChange !== null && count !== lastChange) for (const callback of changeListeners) callback();
        lastChange = count;
      } catch {}
    }
    changeTimer = setTimeout(pollChanges, 1500);
  }
  api.reminders = {
    read: ({request = false} = {}) => api.command('reminders.read', {request: request === true}),
    setCompleted: (id, completed) => api.command('reminders.complete', {id, completed: !!completed}),
    add: (title, {list = '', due = '', time = '', priority = 0} = {}) => api.command('reminders.add', {title, list, due, time, priority}),
    openPrivacy: () => api.command('reminders.privacy'),
    onChange(callback) {
      changeListeners.add(callback);
      if (!changeTimer) changeTimer = setTimeout(pollChanges, 0);
      return () => changeListeners.delete(callback);
    },
    // Spoken reminders and Dashledge's voice: {settings, voices, natural}. set() changes
    // only the reminder fields (enabled, lead) and mute; the rest is in Settings › Voice.
    voice: {
      get: () => api.command('reminders.voice'),
      set: settings => api.command('reminders.voice.set', {settings}),
      test: () => api.command('reminders.voice.test'),
      openSettings: () => api.command('reminders.voice.settings'),
    },
  };
  // images: an image the manifest's `images` patterns allow, from the connection or a
  // declared host. Resolves with a blob: URL for <img src> or CSS. The same path reuses
  // its URL; `{fresh: true}` fetches again (a camera snapshot) and revokes the old one.
  // `{keepUntil}` (a Date or epoch milliseconds, at most 8 days ahead) keeps the image
  // on disk until then, so the server is asked once across reloads and restarts.
  const images = new Map();
  const kept = new Map(); // key → the longest keepUntil sent for it
  api.image = (path, options = {}) => {
    const key = (options.connection ?? 0) + ' ' + String(path);
    const known = images.get(key);
    const asked = options.keepUntil instanceof Date ? options.keepUntil.getTime() : Number(options.keepUntil);
    const keepUntil = Number.isFinite(asked) && asked > 0 ? asked : 0;
    const longer = keepUntil > (kept.get(key) ?? 0);
    if (longer) kept.set(key, keepUntil);
    const args = {path: String(path), connection: options.connection, ...(keepUntil ? {keepUntil} : {})};
    if (known && !options.fresh) {
      // Kept longer than before: Dashledge extends the keep from its cache, not the server.
      if (longer) api.command('image', {...args, fresh: false}).catch(() => {});
      return known;
    }
    const next = api.command('image', {...args, fresh: options.fresh === true})
      .then(({type, bytes}) => URL.createObjectURL(new Blob([bytes], {type})));
    images.set(key, next);
    next.then(() => known?.then(url => URL.revokeObjectURL(url)).catch(() => {}),
      () => { if (images.get(key) === next) { images.delete(key); kept.delete(key); } });
    return next;
  };
  // media: a video or audio clip the manifest's `media` patterns allow, from the connection
  // or a declared host. Dashledge downloads it once (MP4, MOV, M4A, WebM, MP3, Ogg, WAV,
  // FLAC or AAC, up to 256 MiB) and resolves with {url, type, size, close()}: set the url
  // as a <video> or <audio> src, which plays and seeks in byte ranges. `{keepUntil}` (a
  // Date or epoch milliseconds, at most 8 days ahead) keeps the file on this Mac until
  // then; without it Dashledge keeps it for an hour. close() releases the url.
  api.media = {
    async open(path, options = {}) {
      const asked = options.keepUntil instanceof Date ? options.keepUntil.getTime() : Number(options.keepUntil);
      const keepUntil = Number.isFinite(asked) && asked > 0 ? asked : 0;
      const opened = await api.command('media.open', {path: String(path), connection: options.connection, ...(keepUntil ? {keepUntil} : {})});
      const url = new URL(opened.url, location.href).href;
      return {url, type: opened.type, size: opened.size, close: () => api.command('media.close', {url: opened.url}).catch(() => false)};
    },
  };
  // audio: long-form audio (an audiobook, a podcast) that Dashledge itself plays, streamed
  // from the manifest's `media` routes in byte ranges, never downloaded whole, and kept
  // playing across page changes until the user stops it. One book plays at a time, for the
  // whole Mac. play({tracks: [{path, duration}], position, rate, key, meta: {title, artist,
  // album, chapters: [{start, end, title}]}}) starts it (only on screen, after a tap);
  // `key` is the package's own name for it, which state and the connector's onAudio carry.
  // The rest control what this package started: pause(), resume(), seek(seconds),
  // skip(seconds), rate(0.5–3), sleep(minutes or null), stop(). state() resolves with
  // {status, position, duration, rate, sleep, error, key, meta} or null; onState(fn) hears
  // every change, about once a second while it plays.
  const audioListeners = new Set();
  let audioState = null;
  const control = (op, value) => api.command('audio.control', {op, value});
  api.audio = {
    play(options = {}) {
      const tracks = Array.isArray(options.tracks) ? options.tracks.map(t => ({path: String(t?.path ?? ''), duration: Number(t?.duration)})) : [];
      return api.command('audio.play', {tracks, position: Number(options.position) || 0, rate: Number(options.rate) || 1,
        key: String(options.key ?? ''), meta: options.meta && typeof options.meta === 'object' ? options.meta : {}, connection: options.connection});
    },
    pause: () => control('pause'),
    resume: () => control('play'),
    seek: seconds => control('seek', Number(seconds)),
    skip: seconds => control('skip', Number(seconds)),
    rate: rate => control('rate', Number(rate)),
    sleep: minutes => control('sleep', minutes == null ? null : Number(minutes)),
    stop: () => control('stop'),
    async state() { audioState = await api.command('audio.state'); return audioState; },
    onState(callback) {
      audioListeners.add(callback);
      if (audioState) callback(audioState);
      return () => audioListeners.delete(callback);
    },
  };
  // stream: a route the manifest's `streams` declare, opened by Dashledge on the
  // connection: a WebSocket, or an HTTP body of live audio or video. The handle works like
  // a WebSocket: onopen, onmessage (data is a string or an ArrayBuffer), onerror, onclose,
  // send(text) and close(). An HTTP stream's open and error events carry its `status`, and
  // open its `contentType`; its body arrives as ArrayBuffers and it takes no messages.
  const streams = new Map(), waiting = new Map();
  function deliverStream(handle, m) {
    if (m.event === 'open') handle.onopen?.({type: 'open', ...(m.status ? {status: m.status, contentType: String(m.contentType || '')} : {})});
    else if (m.event === 'binary') handle.onmessage?.({type: 'message', data: m.data});
    else if (m.event === 'message') handle.onmessage?.({type: 'message', data: m.text});
    else if (m.event === 'error') handle.onerror?.({type: 'error', message: m.message || 'Stream error', ...(m.status ? {status: m.status} : {})});
    else if (m.event === 'close') { streams.delete(handle.id); handle.onclose?.({type: 'close', code: Number(m.code) || 1006}); }
  }
  function streamMessage(m) {
    const handle = streams.get(m.stream);
    if (handle) return deliverStream(handle, m);
    const queue = waiting.get(m.stream) || [];
    if (queue.length < 256) queue.push(m);
    waiting.set(m.stream, queue);
  }
  api.stream = {
    async open(id, params = {}, options = {}) {
      const n = await api.command('stream.open', {stream: id, params, connection: options.connection});
      const handle = {id: n, onopen: null, onmessage: null, onerror: null, onclose: null,
        send: text => api.command('stream.send', {stream: n, text: String(text)}),
        close() { streams.delete(n); return api.command('stream.close', {stream: n}).catch(() => {}); }};
      streams.set(n, handle);
      // Events that came before this handle existed, once the caller has set its handlers.
      const early = waiting.get(n) || [];
      waiting.delete(n);
      if (early.length) setTimeout(() => early.forEach(m => deliverStream(handle, m)), 0);
      return handle;
    },
  };
  // speech: say a line aloud in the user's Dashledge voice, while the widget is on
  // screen. Resolves with {spoken: true} or {spoken: false, reason: 'muted'|'quiet'|'busy'}.
  api.speech = {
    say: text => api.command('speech.say', {text: String(text ?? '')}),
    stop: () => api.command('speech.stop'),
  };
  // links: open a page the manifest's `links` allow in the user's browser. Call it from a
  // tap handler: it works only on screen, once per tap. Resolves true, or rejects.
  api.openLink = url => api.command('link.open', {url: String(url ?? '')});
  // webview: the web page the user typed in this placement's address setting (the one the
  // manifest's `webview.address` names), laid over this view by Dashledge on the Edge. The
  // view never sees the page. show() leaves `insets` (in the view's CSS pixels) uncovered,
  // for controls of its own, and resolves with {shown, reason, direct}: reason is 'edge' off
  // the Edge, 'address' with no address set, 'hidden' while something covers it and
  // 'unsupported' on systems without web pages; direct is true while a double tap hands
  // swipes to the page, and host is the page's host, to show off the Edge (the address
  // itself stays out of the view's settings). onChange() gets the same state as it changes. back(), forward(),
  // home(), escape() and keyboard() act in the page, so call them from a tap handler.
  let webviewState = {shown: false, reason: '', direct: false, host: ''};
  const webviewListeners = new Set();
  api.webview = Object.freeze({
    show: ({insets, zoom} = {}) => api.command('webview.show', {insets, zoom}),
    hide: () => api.command('webview.hide'),
    reload: () => api.command('webview.reload'),
    back: () => api.command('webview.back'),
    forward: () => api.command('webview.forward'),
    home: () => api.command('webview.home'),
    escape: () => api.command('webview.escape'),
    keyboard: () => api.command('webview.keyboard'),
    get state() { return {...webviewState}; },
    onChange(callback) {
      webviewListeners.add(callback);
      callback({...webviewState});
      return () => webviewListeners.delete(callback);
    },
  });
  // music.services: sign the user in to a music service the manifest declares, for a household
  // and the speaker that asks (resolves true once they finish on the service's page), and
  // whether they already are. The connector searches with dashledge.musicService().
  api.musicService = Object.freeze({
    link: (service, {household, device} = {}) => api.command('music.link', {service: Number(service), household: String(household ?? ''), device: String(device ?? '')}),
    linked: (service, {household} = {}) => api.command('music.linked', {service: Number(service), household: String(household ?? '')}),
  });
  // keyboard: the shared touch keyboard. Resolves with the text, or null when closed.
  // With `suggest(text)`, Dashledge asks the view for rows while the user types and shows
  // them beside the keys; the call then resolves with {text, id}: the tapped row's id, or
  // null when the action key or Enter submitted. `suggestions` says this host can.
  let suggester = null;
  api.keyboard = {
    suggestions: true,
    async open(options = {}) {
      const {suggest, ...rest} = options && typeof options === 'object' ? options : {};
      if (typeof suggest !== 'function') return api.command('keyboard.open', rest);
      suggester = suggest;
      try { return await api.command('keyboard.open', {...rest, suggest: true}); }
      finally { if (suggester === suggest) suggester = null; }
    },
  };
  async function keyboardInput(m) {
    const suggest = suggester;
    if (!suggest || m.event !== 'input') return;
    let answer;
    try { answer = await suggest(String(m.text ?? '')); }
    catch (error) { console.warn('Campo-Deck: keyboard suggest', error?.message || error); answer = []; }
    if (suggester !== suggest) return;
    const list = Array.isArray(answer) ? answer : Array.isArray(answer?.items) ? answer.items : [];
    const items = list.slice(0, 10).map(item => ({id: typeof item?.id === 'number' ? item.id : String(item?.id ?? ''),
      title: String(item?.title ?? ''), detail: String(item?.detail ?? '')}));
    const note = Array.isArray(answer) ? '' : String(answer?.note ?? '');
    api.command('keyboard.suggest', {seq: m.seq, items, note}).catch(() => {});
  }
  // mac.metrics: this Mac's CPU, GPU, memory and network readings, about once a second.
  function emitMetrics(next) {
    metrics = next;
    for (const callback of metricListeners) callback(next);
  }
  api.mac = {
    metrics: () => api.command('mac.metrics'),
    onMetrics(callback) {
      metricListeners.add(callback);
      if (metrics) callback(metrics);
      if (!metricsWanted) {
        metricsWanted = true;
        api.command('mac.subscribe').then(first => { if (first && !metrics) emitMetrics(first); })
          .catch(error => { metricsWanted = false; console.warn('Campo-Deck: mac.metrics', error.message); });
      }
      return () => metricListeners.delete(callback);
    },
  };
  window.Dashledge = api;
  window.Zurface = api;

  // ---- Touch: the same distance, direction and scroll rules as ui/touch.js ----
  const slop = 12;
  let gesture;
  const interactive = 'button,a,label,summary,[role=button],input,textarea';
  function scroller(target, axis) {
    for (let node = target; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      const vertical = axis === 'y';
      if (/(auto|scroll)/.test(vertical ? style.overflowY : style.overflowX) &&
          (vertical ? node.scrollHeight > node.clientHeight : node.scrollWidth > node.clientWidth)) return node;
    }
  }
  function pointer(type, target, x, y) {
    target?.dispatchEvent(new PointerEvent(type, {bubbles: true, cancelable: true, pointerId: 1,
      pointerType: 'touch', isPrimary: true, clientX: x, clientY: y, buttons: type === 'pointerdown' ? 1 : 0}));
  }
  function rangeTouch(range, x, commit) {
    const rect = range.getBoundingClientRect();
    if (rect.width <= 0) return;
    const fraction = Math.min(1, Math.max(0, (x - rect.left) / rect.width));
    const min = Number(range.min), max = Number(range.max), step = Number(range.step) || 1;
    range.value = min + Math.round(fraction * (max - min) / step) * step;
    range.dispatchEvent(new Event('input', {bubbles: true}));
    if (commit) range.dispatchEvent(new Event('change', {bubbles: true}));
  }
  function decide(g, x, y) {
    const dx = x - g.x, dy = y - g.y;
    if (g.axis || Math.hypot(dx, dy) <= slop) return;
    g.axis = Math.abs(dx) > Math.abs(dy) ? 'x' : 'y';
    g.pressed?.classList.remove('edge-pressed');
    const room = dx < 0 ? g.left < g.max - 1 : g.left > 1;
    // Tell the dashboard whether this horizontal drag belongs to the page.
    // A slider takes its own sideways drag; only one at the bezel still turns the page.
    g.page = g.axis === 'x' && !g.blocked && (g.bezel || (!g.range && (!g.scrollX || !room)));
    send({type: 'gesture', page: g.page});
  }
  function touch(kind, x, y, message) {
    if (kind === 'down') {
      // A finger whose lift never arrived leaves nothing pressed (see release() in ui/touch.js).
      (gesture?.range || gesture?.pressed)?.classList.remove('edge-pressed');
      const target = document.elementFromPoint(x, y);
      const pressed = target?.closest(interactive);
      pressed?.classList.add('edge-pressed');
      const scrollX = scroller(target, 'x');
      gesture = {target, pressed, x, y, lastX: x, lastY: y, scrollX, scrollY: scroller(target, 'y'),
        left: scrollX?.scrollLeft || 0, max: scrollX ? scrollX.scrollWidth - scrollX.clientWidth : 0,
        bezel: !!message.bezel, blocked: !!(target?.closest('input,textarea,select,[contenteditable=true]') ||
          document.querySelector('dialog[open]'))};
      if (pressed?.matches('input[type=range][data-edge-range]') && !pressed.disabled) {
        gesture.range = pressed;
        // In a list that scrolls up and down, the finger's direction decides: sideways drives
        // the slider, up or down scrolls the list, and a tap sets the slider where it lands.
        // Elsewhere the slider follows the finger from the first touch.
        if (gesture.scrollY) gesture.rangeWaits = true;
        else rangeTouch(pressed, x, false);
        return;
      }
      pointer('pointerdown', target, x, y);
      return;
    }
    const g = gesture;
    if (!g) return;
    if (g.range && g.rangeWaits) {
      decide(g, x, y);
      if (g.axis === 'y') {
        // A scroll after all: the slider lets go and the list follows the finger.
        g.range.classList.remove('edge-pressed');
        g.range = null;
      } else if (g.axis === 'x' || kind === 'up') g.rangeWaits = false;
    }
    if (g.range) {
      if (!g.rangeWaits && g.range.isConnected && !g.range.disabled) rangeTouch(g.range, x, kind === 'up');
      if (kind === 'up') { g.range.classList.remove('edge-pressed'); gesture = null; }
      return;
    }
    decide(g, x, y);
    if (kind === 'move') {
      // The content follows the finger whatever the view's CSS scroll-behavior says: a smooth
      // scroll would restart its animation on every move and trail behind.
      if (g.axis === 'x' && !g.page) g.scrollX?.scrollBy({left: g.lastX - x, behavior: 'instant'});
      if (g.axis === 'y') g.scrollY?.scrollBy({top: g.lastY - y, behavior: 'instant'});
      g.lastX = x; g.lastY = y;
      return;
    }
    gesture = null;
    g.pressed?.classList.remove('edge-pressed');
    if (message.turned) { pointer('pointercancel', g.target, x, y); return; }
    const target = document.elementFromPoint(x, y) || g.target;
    pointer('pointerup', target, x, y);
    if (g.axis || !target?.isConnected) return;
    const released = target.closest(interactive);
    if (g.pressed !== released) return;
    // A tap on blank background at the left edge opens the page picker.
    if (message.edge && !released && ['BODY', 'HTML', 'MAIN'].includes(target.tagName) &&
        !document.querySelector('dialog[open]')) {
      send({type: 'pagepicker'});
      return;
    }
    const field = target.closest('input,textarea,[contenteditable=true]');
    if (field) { send({type: 'focus-window'}); field.focus(); }
    const options = {bubbles: true, cancelable: true, clientX: x, clientY: y, view: window};
    for (const type of ['mousedown', 'mouseup']) target.dispatchEvent(new MouseEvent(type, options));
    if (typeof target.click === 'function') target.click();
    else target.dispatchEvent(new MouseEvent('click', options));
  }

  // Mouse and trackpad input in the preview window, and touch the system delivers itself
  // (Windows): same page-swipe rules. The browser would claim a finger's drag as its own pan
  // and cancel it, so it gets none here and a finger scrolls the content as direct touch does.
  if (typeof document.createElement === 'function') {
    const noPan = document.createElement('style');
    noPan.textContent = '*,*::before,*::after{touch-action:none!important}';
    (document.head || document.documentElement)?.append(noPan);
  }
  let browser, suppressClick = false;
  document.addEventListener('pointerdown', e => {
    if (!e.isTrusted || !e.isPrimary || e.button !== 0) return;
    suppressClick = false;
    const scrollX = scroller(e.target, 'x');
    browser = {id: e.pointerId, x: e.clientX, y: e.clientY, lastX: e.clientX, lastY: e.clientY, scrollX, scrollY: scroller(e.target, 'y'),
      left: scrollX?.scrollLeft || 0, max: scrollX ? scrollX.scrollWidth - scrollX.clientWidth : 0,
      bezel: e.clientX <= 24 || e.clientX >= innerWidth - 24,
      blocked: !!(e.target.closest('input,textarea,select,[contenteditable=true]') || document.querySelector('dialog[open]'))};
  }, true);
  document.addEventListener('pointermove', e => {
    const g = browser;
    if (!e.isTrusted || g?.id !== e.pointerId) return;
    decideBrowser(g, e.clientX, e.clientY);
    if (e.pointerType !== 'touch') return;
    if (g.axis === 'x' && !g.page) g.scrollX?.scrollBy({left: g.lastX - e.clientX, behavior: 'instant'});
    if (g.axis === 'y') g.scrollY?.scrollBy({top: g.lastY - e.clientY, behavior: 'instant'});
    g.lastX = e.clientX; g.lastY = e.clientY;
  }, true);
  function decideBrowser(g, x, y) {
    const dx = x - g.x, dy = y - g.y;
    if (g.axis || Math.hypot(dx, dy) <= slop) return;
    g.axis = Math.abs(dx) > Math.abs(dy) ? 'x' : 'y';
    const room = dx < 0 ? g.left < g.max - 1 : g.left > 1;
    g.page = g.axis === 'x' && !g.blocked && (g.bezel || !g.scrollX || !room);
  }
  document.addEventListener('pointerup', e => {
    const g = browser;
    if (!e.isTrusted || !g || g.id !== e.pointerId) return;
    browser = null;
    decideBrowser(g, e.clientX, e.clientY);
    const dx = e.clientX - g.x, threshold = Math.max(48, Math.min(96, innerWidth * 0.05));
    if (g.page && Math.abs(dx) >= threshold && Math.abs(dx) >= Math.abs(e.clientY - g.y) * 1.4) {
      suppressClick = true;
      send({type: 'swipe', step: dx < 0 ? 1 : -1});
    } else if (g.axis === 'y' && !g.blocked && e.clientY < g.y) {
      // An upward drag may start on the display's home strip; the host knows where this frame sits.
      send({type: 'lift', from: [g.x, g.y], to: [e.clientX, e.clientY]});
    } else if (e.pointerType === 'touch' && !g.axis && e.target?.closest?.('input,textarea,[contenteditable=true]')) {
      // A tapped text field asks for the window, so a keyboard types into it. The tap didn't
      // focus it, because the window doesn't activate on touch, so focus it here.
      send({type: 'focus-window'});
      e.target.closest('input,textarea,[contenteditable=true]').focus({preventScroll: true});
    }
  }, true);
  document.addEventListener('pointercancel', e => { if (e.isTrusted) browser = null; }, true);
  document.addEventListener('click', e => {
    if (e.isTrusted && suppressClick) { suppressClick = false; e.preventDefault(); e.stopImmediatePropagation(); }
  }, true);
  document.addEventListener('keydown', e => {
    if (e.altKey && e.code === 'KeyP') { e.preventDefault(); send({type: 'pagepicker'}); }
  });
  window.addEventListener('contextmenu', event => event.preventDefault());

  window.addEventListener('message', e => {
    if (e.source !== host || e.data?.dashledge !== 1) return;
    const message = e.data;
    if (message.type === 'state') {
      state = {...state, ...message.state};
      applyTheme();
      for (const callback of subscribers) callback(state);
    } else if (message.type === 'touch') {
      touch(message.kind, message.x, message.y, message);
    } else if (message.type === 'data') {
      latest = {rev: message.rev, data: message.data, error: message.error ?? null};
      for (const callback of dataListeners) callback(latest);
    } else if (message.type === 'metrics') {
      emitMetrics(message.metrics);
    } else if (message.type === 'refresh') {
      for (const callback of refreshListeners) callback();
    } else if (message.type === 'audio') {
      audioState = message.state ?? null;
      for (const callback of audioListeners) callback(audioState);
    } else if (message.type === 'stream') {
      streamMessage(message);
    } else if (message.type === 'keyboard') {
      keyboardInput(message);
    } else if (message.type === 'webview') {
      const next = message.state && typeof message.state === 'object' ? message.state : {};
      webviewState = {shown: next.shown === true, reason: String(next.reason ?? ''), direct: next.direct === true, host: String(next.host ?? '')};
      for (const callback of webviewListeners) callback({...webviewState});
    } else if (message.type === 'activity') {
      if (['running', 'passing', 'paused'].includes(message.level) && message.level !== level) setLevel(message.level);
    } else if (message.type === 'blur') {
      window.dispatchEvent(new Event('blur'));
    } else if (message.type === 'reply') {
      const waiting = pending.get(message.id);
      if (!waiting) return;
      pending.delete(message.id);
      if (message.error) waiting.reject(new Error(message.error));
      else waiting.resolve(message.value);
    }
  });
  applyTheme();
  send({type: 'ready'});
})();
