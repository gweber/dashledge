// TypeScript declarations for Dashledge widget packages (API version 2).
//
// Views: reference this file from a view script with
//   /// <reference path="./dashledge.d.ts" />
// and use `Dashledge`. Connectors: the `DashledgeConnector` namespace below declares the
// globals a connector script sees; add `/// <reference lib="es2022" />` and
// `/// <reference path="./dashledge.d.ts" />` and use `dashledge`, `fetch`, `WebSocket`,
// the timers and `console`.
//
// Packages may carry .ts files, but Dashledge runs only .js: compile before packaging.

// ---------------------------------------------------------------- views ----

declare namespace DashledgeView {
  type Permission = 'settings' | 'settings.choices' | 'keyboard' | 'ui' | 'mac.metrics' | 'reminders' | 'images' | 'media' | 'audio' | 'stream' | 'speech' | 'links';
  /** `multi` settings hold a list (`["*"]` is every option, including later ones); `names` settings map option values to names; `groups` settings hold named lists. */
  type SettingValue = string | number | boolean | string[] | Record<string, string> | Group[];

  /** One group of a `groups` setting (Dashledge 0.33.0 and later): its name (may be '') and the offered values in it, in order. */
  interface Group {
    name: string;
    items: string[];
  }

  /** An option a view offers for a dynamic setting. */
  interface Choice {
    /** 1–128 ASCII letters, digits, `.`, `_`, `:`, `@`, `/` or `-`, such as `front_door`; `*` is reserved. A `names` setting uses the same values as keys. */
    value: string;
    /** Shown in the settings list (up to 64 characters). */
    label: string;
    /** A second line, such as a status (up to 120 characters). */
    detail?: string;
    /** A heading the settings list files it under, such as a room (up to 48 characters). Options without one are listed under "Other". Dashledge 0.31.0 and later. */
    group?: string;
  }

  interface Theme {
    mode: 'dark';
    /** The user's text color; also set as `--text` on the root element. */
    primary: string;
    /** The user's highlight color; also set as `--accent`. */
    accent: string;
    /** The theme's ID, such as `midnight`; `dashledge` is the standard look. Also `data-theme` on the root element. Like everything below, missing in Dashledge 0.46.0 and earlier. */
    id?: string;
    name?: string;
    /** The theme's surfaces. With any theme but `dashledge` they are also set as `--theme-bg`, `--theme-surface`, `--theme-line` and `--theme-track`: name your own shade as the fallback, `var(--theme-bg, #0b1019)`. */
    background?: string;
    surface?: string;
    line?: string;
    track?: string;
    /** Corner radius in CSS pixels; also set as `--theme-radius`. */
    radius?: number;
    /** A CSS font-family list of system fonts; also set as `--theme-font`. */
    font?: string;
  }

  interface State {
    /** A stable ID for this placement's view. */
    instanceID: string;
    touchMode: boolean;
    /** The name the user gave the connection, or '' for automatic. Prefer `Dashledge.displayName()`. */
    displayName: string;
    /** What the server reported at the manifest's `displayName.serverField`. */
    serverName: string;
    /** The connection address's host. */
    host: string;
    /** The `sources.types` ID of the placement's connection, or ''. */
    connectionType: string;
    /** 'native' when the widget fills the display at its real size, else 'reference' (1920 × 540, scaled). */
    viewport: 'native' | 'reference';
    theme: Theme;
    /** The capabilities the manifest declares. */
    permissions: Permission[];
    /** This placement's settings, when the manifest declares `settings`. */
    settings?: Record<string, SettingValue>;
  }

  interface Data<T = unknown> {
    /** Increases with every new snapshot. */
    rev: number;
    /** Declarative packages: an object keyed by data poll ID. Connectors: whatever `dashledge.emit()` sent. */
    data: T;
    /** Why the last poll or connector step failed, else null. */
    error: string | null;
  }

  interface KeyboardOptions {
    /** Heading of the keyboard sheet. The sheet always names your widget too. */
    title?: string;
    /** Initial text. */
    value?: string;
    placeholder?: string;
    /** Label of the submit key, such as "Search" or "Rename". Defaults to "Done". */
    actionLabel?: string;
    /** 1–1024, default 256. */
    maxLength?: number;
  }

  /** A row offered under the field while the user types. Dashledge shows at most 10, as text: `title` up to 80 characters, `detail` up to 120, `id` up to 128. */
  interface KeyboardSuggestion {
    /** Your own key for the row, handed back when it's tapped. Keep it stable across lists, so a tap that lands as the list changes still means the same thing. */
    id: string | number;
    title: string;
    detail?: string;
  }

  /** Rows, or rows plus a short note shown under them, such as "No matches" (up to 160 characters). */
  type KeyboardSuggestions = KeyboardSuggestion[] | {items: KeyboardSuggestion[]; note?: string};

  interface KeyboardSuggestOptions extends KeyboardOptions {
    /** Called with the field's text when the keyboard opens and after each pause in typing. Answers to older text are dropped. A throw shows no rows. */
    suggest(text: string): KeyboardSuggestions | Promise<KeyboardSuggestions>;
  }

  /** How a keyboard opened with `suggest` was submitted: `id` is the tapped row's, as a string, or null for the action key or Enter. */
  interface KeyboardChoice {
    text: string;
    id: string | null;
  }

  /** The `mac.metrics` readings, about once a second. Values are null while unavailable. */
  /** A Reminders list. `color` is `#RRGGBB` or empty. */
  interface ReminderList {
    id: string;
    title: string;
    color: string;
    account: string;
    writable: boolean;
  }
  /** One reminder: open, or finished today. `due` is `YYYY-MM-DD`, `dueTime` `HH:MM` (24 h). Priority is Apple's 0 (none), 1 (high) … 9 (low). */
  interface Reminder {
    id: string;
    title: string;
    listId: string;
    priority: number;
    completed: boolean;
    due?: string;
    dueTime?: string;
    /** When a timed reminder is due, in milliseconds since the epoch. */
    dueAt?: number;
    notes?: string;
    completedAt?: string;
  }
  interface ReminderVoice {
    enabled: boolean;
    /** Silences Dashledge's voice only; alerts while muted are dropped. */
    muted: boolean;
    /** Also speak this many minutes before the due time: 0, 5, 10, 15, 30 or 60. */
    lead: number;
    quiet: boolean;
    /** Quiet hours in minutes after local midnight, on quarter hours. Alerts wait until they end. */
    quietStart: number;
    quietEnd: number;
    /** 0–1, relative to the system volume. */
    volume: number;
    /** 'kokoro:<Name>', or '' for the default natural voice (Bella). */
    voice: string;
  }
  interface RemindersSnapshot {
    permission: 'allowed' | 'request' | 'denied';
    lists?: ReminderList[];
    defaultList?: string;
    items?: Reminder[];
    /** Why the last read or permission request didn't finish. */
    error?: string;
    detail?: string;
  }

  interface MacMetrics {
    /** Milliseconds since the epoch. */
    at: number;
    /** Total CPU use, 0–100. */
    cpu: number | null;
    perCore: (number | null)[];
    cores: number | null;
    /** GPU use, 0–100. Read on the Mac only: null on Windows and Linux. */
    gpu: number | null;
    /** Bytes. */
    memory: {used: number | null; total: number | null; swap: number | null};
    /** Bytes per second across Ethernet and Wi-Fi. */
    network: {rx: number | null; tx: number | null};
    /** Seconds since boot. */
    uptime: number | null;
    /** The processor's name, such as "Apple M4 Max". */
    chip: string | null;
  }

  /** For a widget whose placement holds several connections (`sources.max` > 1): which one, by position. The first is the one the placement chose. */
  interface ConnectionOption {
    connection?: number;
  }

  /** What a package's long-form audio is doing (the `audio` permission). */
  interface AudioState {
    status: 'loading' | 'playing' | 'paused' | 'ended' | 'stopped' | 'error';
    /** Seconds into the whole book, across its tracks. */
    position: number;
    /** The whole book's length in seconds. */
    duration: number;
    /** 0.5 to 3. */
    rate: number;
    /** Seconds until the sleep timer pauses it, or null. */
    sleep: number | null;
    /** Why it stopped, when `status` is `error`. */
    error: string;
    /** The package's own name for what plays, as given to `play()`. */
    key: string;
    meta: AudioMeta;
  }

  interface AudioMeta {
    title?: string;
    artist?: string;
    album?: string;
    /** Seconds into the whole book. The player's previous and next go by these. */
    chapters?: {start: number; end: number; title?: string}[];
  }

  /** A clip Dashledge downloaded for the view. */
  interface Clip {
    /** A `tauri://localhost/widget-media/…` URL for a `<video>` or `<audio>` `src`. It plays and seeks in byte ranges until `close()`. */
    url: string;
    /** The clip's type as its server sent it, such as `video/mp4`. */
    type: string;
    /** Its size in bytes. */
    size: number;
    /** Release the URL. Closing the widget releases every clip it opened. */
    close(): Promise<boolean>;
  }

  /** An open stream. Set the handlers right after `open()` resolves; events that arrived earlier follow. */
  interface Stream {
    readonly id: number;
    /** An HTTP stream's open carries its reply's `status` and `contentType`, such as `video/mp4` or `video/mp2t`. */
    onopen: ((event: {type: 'open'; status?: number; contentType?: string}) => void) | null;
    /** Text frames arrive as strings, binary frames (such as fMP4 video segments) and an HTTP stream's body as ArrayBuffers. */
    onmessage: ((event: {type: 'message'; data: string | ArrayBuffer}) => void) | null;
    /** `status` is set when an HTTP stream's server refused it, such as 429 or 302. */
    onerror: ((event: {type: 'error'; message: string; status?: number}) => void) | null;
    onclose: ((event: {type: 'close'; code: number}) => void) | null;
    /** Send a text frame of up to 64 KiB. An HTTP stream takes none, and rejects. */
    send(text: string): Promise<unknown>;
    close(): Promise<unknown>;
  }

  /** Whether the web page shows over the view (`webview` permission). `reason` says why not: `edge` off the Edge (the preview, a desktop pin: show the address instead), `address` with no address set, `hidden` while a sheet or the page selector covers it, `unsupported` on systems without web pages (Linux). `direct` is true while a double tap hands swipes to the page. */
  interface WebviewState {
    shown: boolean;
    reason: '' | 'edge' | 'address' | 'hidden' | 'unsupported';
    direct: boolean;
    /** The page's host, such as `grafana.lan:3000`, to name the page off the Edge. The address itself never reaches the view: it's left out of `settings`. */
    host: string;
  }

  interface API {
    /** Called now and whenever theme, names, viewport or settings change. Returns an unsubscribe function. */
    subscribe(callback: (state: State) => void): () => void;
    /** Data from the package's declarative polls or connector. Called with the latest snapshot right away when there is one. */
    onData<T = unknown>(callback: (data: Data<T>) => void): () => void;
    /** Run an action the manifest declares, filling its {placeholders} from `args`. */
    action(id: string, args?: Record<string, string | number | boolean>, options?: ConnectionOption): Promise<{status: number}>;
    /** The name to show for this placement's server: the user's name, else the server's, else the host. */
    displayName(serverName?: string): string;
    /** The `sources.types` ID the placement's connection was made for, such as 'jellyfin', or '' when the manifest declares no types. */
    connectionType(): string;
    /** Send a command the connector declares in `connector.commands` (it answers with `dashledge.onCommand`), or a low-level host command. Prefer the helpers for host features. A command also in `connector.touchCommands` runs only on screen, right after a tap in the widget or with keyboard focus; otherwise it rejects. */
    command(name: string, args?: unknown): Promise<unknown>;

    /** Requires the `settings` permission. */
    settings: {
      /** This placement's values, with manifest defaults filled in. */
      readonly values: Record<string, SettingValue>;
      /** Open this placement's settings editor (the same one as Pages & layouts). Resolves with the saved values, or null if cancelled. Call it from a tap: it opens only on screen, after a tap in your widget, one sheet at a time. */
      open(): Promise<Record<string, SettingValue> | null>;
      /** Dashledge 0.33.0 and later. Change some of this placement's settings, as `{id: value}`, from a tap in your widget, such as "Add to group" or "Hide": it works only on screen, right after a tap in the widget or with keyboard focus. Every value must fit its setting, or nothing is saved and it rejects. Resolves with all of the placement's values; `subscribe` also hears them. */
      set(values: Record<string, SettingValue>): Promise<Record<string, SettingValue>>;
      /** Requires `settings.choices`. Offer the options you found for one of your `dynamic` settings (at most 512; a multi value still holds at most 64). Settings editors list the latest offer, even when no view is on screen. Offer again only when the list changes. */
      offer(setting: string, options: Choice[]): Promise<true>;
      /** Requires `settings.choices`. Called when someone taps Check now in this placement's settings: look again, then offer. Returns an unsubscribe function. */
      onRefresh(callback: () => void): () => void;
    };
    /** Requires the `images` permission. Load an image the manifest's `images` patterns allow: a path under the connection's address (`api/v3/mediacover/12/poster-250.jpg`) or a full URL on a connector host. Resolves with a `blob:` URL for `<img src>` or CSS. The same path reuses its URL; `{fresh: true}` fetches again, as for a camera snapshot, and revokes the previous URL. `{keepUntil}` (a `Date` or epoch milliseconds, at most 8 days ahead) keeps the image on disk until then, so the server is asked once across reloads and restarts; asking again with a later time extends the keep without a fetch. A path segment may carry percent-escapes (`TA%26M`), but not ones for `/`, `\`, `.`, `%` or control characters. Only JPEG, PNG, GIF and WebP load. */
    image(path: string, options?: {fresh?: boolean; keepUntil?: Date | number} & ConnectionOption): Promise<string>;
    /** Requires the `media` permission. */
    media: {
      /** Download a clip the manifest's `media` patterns allow (a path under the connection's address, or a full URL on a connector host) and play it from this computer. MP4, MOV, M4A, WebM, MP3, Ogg, WAV, FLAC and AAC files up to 256 MiB play; HLS playlists and web pages don't. Dashledge keeps the file for an hour, or until `keepUntil` (a `Date` or epoch milliseconds, at most 8 days ahead); opening it again in that time plays the kept copy without asking the server. At most 8 clips per placement are open at once; past that it rejects with an Error whose message starts with `Media limit:`. Create the `<video>` with `document.createElement`, not by cloning a `<template>`. */
      open(path: string, options?: {keepUntil?: Date | number} & ConnectionOption): Promise<Clip>;
    };
    /** Requires the `audio` permission. Long-form audio Dashledge plays itself, in its own hidden player: streamed in byte ranges from the manifest's `media` routes (never downloaded whole), and playing on across page changes until the user pauses or stops it. One book plays at a time, for the whole computer; starting another stops the last. */
    audio: {
      /** Play a book: its tracks in order, each a path the `media` routes allow with its length in seconds (MP3, M4A/M4B, AAC, FLAC, Ogg or WAV; not HLS), from `position` seconds into the whole book. Only on screen and right after a tap in the view. `key` is the package's own name for it, carried in state and `onAudio`. */
      play(options: {tracks: {path: string; duration: number}[]; position?: number; rate?: number; key?: string; meta?: AudioMeta} & ConnectionOption): Promise<{session: string; duration: number}>;
      /** Pause. Works any time. */
      pause(): Promise<true>;
      /** Play again. Only on screen and right after a tap. */
      resume(): Promise<true>;
      /** Go to a point in the whole book, in seconds. Only on screen. */
      seek(seconds: number): Promise<true>;
      /** Go back (negative) or ahead, in seconds. Only on screen. */
      skip(seconds: number): Promise<true>;
      /** Playback speed, 0.5 to 3, keeping the voice's pitch. Only on screen. */
      rate(rate: number): Promise<true>;
      /** Pause after this many minutes, or `null` to cancel. Only on screen. */
      sleep(minutes: number | null): Promise<true>;
      /** Stop and let go of the book. Works any time. */
      stop(): Promise<true>;
      /** What this package's audio is doing now, or null. */
      state(): Promise<AudioState | null>;
      /** Hear every change, about once a second while it plays. Returns an unsubscribe function. */
      onState(callback: (state: AudioState | null) => void): () => void;
    };
    /** Requires the `stream` permission. */
    stream: {
      /** Open a route the manifest's `streams` declare (a WebSocket, or with `"transport": "http"` a live audio or video body), on the placement's connection, filling its {placeholders} from `params`. Dashledge adds the credential. At most 4 per placement and 16 across a widget's placements; past either, it rejects with an Error whose message starts with `Stream limit:`. */
      open(id: string, params?: Record<string, string | number>, options?: ConnectionOption): Promise<Stream>;
    };
    /** Requires the `keyboard` permission. */
    keyboard: {
      /** True when this Dashledge can show suggestions (releases after 0.13.0); undefined on older ones. Check it before passing `suggest`. */
      readonly suggestions?: true;
      /** Open the shared touch keyboard with live suggestions: `suggest` gets the text as it's typed and returns rows, which appear beside the keys. Resolves with {text, id}, or null when closed. */
      open(options: KeyboardSuggestOptions): Promise<KeyboardChoice | null>;
      /** Open the shared touch keyboard. Resolves with the text, or null when closed. Call it from a tap: it opens only on screen, after a tap in your widget, one sheet at a time. */
      open(options?: KeyboardOptions): Promise<string | null>;
    };
    /** Requires the `reminders` permission, which only bundled widgets may declare. */
    reminders: {
      /** Lists, open reminders and those finished today. `request: true` asks macOS for access once; it does so only while the widget is on screen. */
      read(options?: {request?: boolean}): Promise<RemindersSnapshot>;
      /** Check off or reopen a reminder. Only while the widget is on screen. */
      setCompleted(id: string, completed: boolean): Promise<{ok: true; item: Reminder}>;
      /** Add a reminder to `list`, or the default list, due on `due` (YYYY-MM-DD) and at `time` (HH:MM) when given. A timed reminder also gets an alert. Only while the widget is on screen. */
      add(title: string, options?: {list?: string; due?: string; time?: string; priority?: 0 | 1 | 5 | 9}): Promise<{ok: true; item: Reminder}>;
      /** Open Privacy & Security › Reminders in System Settings. */
      openPrivacy(): Promise<void>;
      /** Called when reminders change anywhere: in this view, the Reminders app, through Siri or on another device. Returns an unsubscribe function. */
      onChange(callback: () => void): () => void;
      /** Spoken reminders and Dashledge's voice, one setting for all of Dashledge. */
      voice: {
        get(): Promise<{settings: ReminderVoice; voices: {id: string; name: string; accent: 'US' | 'UK'; best: boolean}[]; natural: {status: {state: 'missing' | 'downloading' | 'ready' | 'failed'; progress?: number; detail?: string}; sizeMb: number}; sample: string}>;
        /** Change spoken reminders (`enabled`, `lead`) or mute. Voice, volume and quiet hours are set in Dashledge Settings › Voice. Only while the widget is on screen. */
        set(settings: Partial<Pick<ReminderVoice, 'enabled' | 'lead' | 'muted'>>): Promise<ReminderVoice>;
        /** Say a sample in the saved voice, even while muted. Only while the widget is on screen. */
        test(): Promise<void>;
        /** Open Dashledge Settings, where the voice, volume and quiet hours are. Only on screen and after a tap in the widget. */
        openSettings(): Promise<void>;
      };
    };
    /** Requires the `speech` permission. */
    speech: {
      /** Say `text` (one line, at most 500 characters) in the user's Dashledge voice. Only while the widget is on screen. Not spoken until the user has downloaded the natural voices (`unavailable`), while muted, in quiet hours, or within a second of the last line from any widget. */
      say(text: string): Promise<{spoken: true} | {spoken: false; reason: 'unavailable' | 'muted' | 'quiet' | 'busy' | 'empty'}>;
      /** Stop whatever Dashledge is saying. Only while the widget is on screen. */
      stop(): Promise<void>;
    };
    /** Requires the `links` permission. Open `url` in the user's browser: an https page on an origin the manifest's `links` allow, or a page on the placement's own connection when they include `connection`. Call it from a tap handler: it works only while the widget is on screen, once per tap, and at most one page a second. Rejects otherwise, or when the URL isn't allowed. */
    openLink(url: string): Promise<true>;
    /** Requires the `webview` permission (Dashledge 0.43.0 and later). The web page the user typed in the placement's setting that the manifest's `webview.address` names, laid over your view by Dashledge as a native web view on the Edge (macOS and Windows). Your view never sees the page or its address, and can't change that setting. */
    webview: {
      /** Show the page over your view, leaving `insets` (your view's CSS pixels) uncovered for controls of your own; `zoom` is 0.25 to 3. Call it again to change either. Resolves with the state. */
      show(options?: {insets?: {top?: number; right?: number; bottom?: number; left?: number}; zoom?: number}): Promise<WebviewState>;
      /** Take the page away. Its view closes after a while unused. */
      hide(): Promise<boolean>;
      /** Load the page again: only on screen, at most once every 5 seconds. */
      reload(): Promise<true>;
      /** Go back in the page's history. Call it from a tap: only on screen, right after a tap in your widget. */
      back(): Promise<true>;
      /** Go forward in the page's history. From a tap, like `back`. */
      forward(): Promise<true>;
      /** Load the placement's address again, leaving wherever the page went. From a tap, like `back`. */
      home(): Promise<true>;
      /** Press Escape in the page, as kiosk and full-screen pages expect. From a tap, like `back`. */
      escape(): Promise<true>;
      /** Open the touch keyboard for the text field focused in the page. A tap on a field opens it by itself; this is for a field the page focused on its own. From a tap, like `back`. */
      keyboard(): Promise<boolean>;
      /** The latest state. */
      readonly state: WebviewState;
      /** Called now and whenever the state changes. Returns an unsubscribe function. */
      onChange(callback: (state: WebviewState) => void): () => void;
    };
    /** With `music.services`: sign the user in to a music service the manifest's `musicServices` declare. */
    musicService: {
      /** Opens the service's sign-in page in the browser and resolves `true` once the user finishes there (at most 5 minutes). Only on screen and once per tap, like `openLink`. `household` and `device` are the music system's household ID and the serial of the speaker that asks. */
      link(service: number, options: {household: string; device: string}): Promise<true>;
      /** Whether the user is signed in to the service for that household. */
      linked(service: number, options: {household: string}): Promise<boolean>;
    };
    /** Requires the `mac.metrics` permission. */
    mac: {
      /** The latest reading, or null before the first one. */
      metrics(): Promise<MacMetrics | null>;
      /** Called with each new reading. Returns an unsubscribe function. */
      onMetrics(callback: (metrics: MacMetrics) => void): () => void;
    };
  }
}

interface Window {
  Dashledge: DashledgeView.API;
  /** The same object as `Dashledge`, for views written against the Zurface API. */
  Zurface: DashledgeView.API;
}
declare var Dashledge: DashledgeView.API;

// ----------------------------------------------------------- connectors ----

declare namespace DashledgeConnector {
  interface Connection {
    /** The placement's connection address, resolved with the manifest's `sources.address` mode (a directory URL ending in `/` for `path`). Join routes to it. */
    address: string;
    /** The connection's name, or '' when automatic. */
    name: string;
    /** The `sources.types` ID this connection was made for, or null when the manifest declares no types. */
    type: string | null;
  }

  interface Host {
    /** The placement's chosen connection, or null when the package declares no sources. */
    readonly connection: Readonly<Connection> | null;
    /** Every connection the placement holds, its chosen one first, up to `sources.max`. */
    readonly connections: ReadonlyArray<Readonly<Connection>>;
    /** Answer a command the manifest's `connector.commands` declares. The view sends it with `Dashledge.command(name, args)` and receives what the handler returns (or a promise of it); a thrown error rejects the view's call. */
    onCommand(name: string, handler: (args: unknown) => unknown): void;
    /** Send data to every view of this connector. Views receive it through `Dashledge.onData`. */
    emit(data: unknown): void;
    /** With the `audio` permission: hear what the package's audio is doing when it starts, pauses, ends or stops, and about every 15 seconds while it plays, with or without a view open. `listened` is the real time played since the last call, in seconds, whatever the rate. */
    onAudio(handler: (state: {status: AudioState['status']; position: number; duration: number; rate: number; key: string; listened: number; sleep: number | null; error: string}) => void): void;
    /** A small per-package store that survives restarts (`connector.storage` bytes, default 64 KiB). */
    readonly storage: {
      get(key: string): unknown;
      set(key: string, value: unknown): void;
    };
    /** SNMP reads on the placement's SNMP connections, with the `snmp` permission. OIDs must lie inside the manifest's `snmp.oids`; Dashledge adds the community or SNMPv3 keys. Read-only: there is no set. */
    readonly snmp: Snmp;
    /** A LEAP session with the placement's i-th connection (default 0), which must use the `lutron-leap` auth. One session per connection; Dashledge owns the TLS socket and the paired certificate. */
    leap(connection?: number): LeapSession;
    /** For a manifest that declares `discover`: the devices found on the network right now. Reach one at `http://${host}:${port}/` or `ws://${host}:${port}/` (the declared schemes and port); Dashledge refuses every other address and never sends a credential to a device. */
    devices(): ReadonlyArray<Readonly<Device>>;
    /** Called with the new list whenever a device appears, moves to a new address or goes away. The first list arrives shortly after the connector starts. */
    onDevices(handler: (devices: ReadonlyArray<Readonly<Device>>) => void): void;
    /** With `music.services`: a read-only call to a music service the manifest's `musicServices` declare, signed in for `household`. Dashledge builds the request and adds the sign-in; resolves with the service's reply as `{xml}`. Rejects with `Sign in to <service> first.` before the user signs in. */
    musicService(service: number, method: 'getMetadata' | 'search' | 'getMediaMetadata' | 'getExtendedMetadata' | 'getLastUpdate',
      args: {id?: string; term?: string; index?: number; count?: number; recursive?: boolean}, options: {household: string}): Promise<{xml: string}>;
  }

  /** A device a discovering widget found over Bonjour. */
  interface Device {
    /** The announced instance name, unique per service, such as `RINCON_7828CA0FB27E01400@Office`. */
    id: string;
    /** The instance name after its first `@`, or the whole name. */
    name: string;
    /** The device's first private address, as DNS-SD resolved it. */
    host: string;
    /** All of its private or link-local IPv4 addresses. */
    addresses: ReadonlyArray<string>;
    /** The port to use: the manifest's `discover.port`. */
    port: number;
    /** The port the service announced, which may differ. */
    announcedPort: number;
    /** The value of the TXT key `discover.household` names, which groups devices into systems; null without one. */
    household: string | null;
    /** The announced TXT record, keys lowercased. Data, not addresses: never reach a host it names. */
    txt: Readonly<Record<string, string>>;
  }

  /** A LEAP message as a Lutron bridge sends it: `{CommuniqueType, Header, Body}`. */
  interface LeapMessage {
    CommuniqueType?: string;
    Header?: {StatusCode?: string; Url?: string; MessageBodyType?: string; ClientTag?: string; [key: string]: unknown};
    Body?: unknown;
    [key: string]: unknown;
  }

  interface LeapSession {
    /** Resolves once the session is open; rejects if it can't open. */
    readonly ready: Promise<void>;
    /** Sends a `ReadRequest`, `CreateRequest`, `UpdateRequest`, `DeleteRequest`, `SubscribeRequest`, `UnsubscribeRequest` or `ExecuteRequest` and resolves with the bridge's reply (10 s at most, 32 waiting). */
    request(type: string, url: string, body?: unknown): Promise<LeapMessage>;
    /** Subscribes to `url`. `handler` gets each later message on the subscription. Resolves with the first reply plus its `tag` (up to 512 per session). */
    subscribe(url: string, handler: (message: LeapMessage) => void, body?: unknown): Promise<LeapMessage & {tag: string}>;
    /** Stops a subscription's events. */
    unsubscribe(tag: string): void;
    /** Closes the session. */
    close(): void;
    onopen: ((event: {type: 'open'}) => void) | null;
    /** Messages the bridge sends on no subscription, such as unsolicited zone status. */
    onevent: ((message: LeapMessage) => void) | null;
    onclose: ((event: {type: 'close'; reason: string}) => void) | null;
  }

  type SnmpType = 'integer' | 'string' | 'null' | 'oid' | 'ipaddress' | 'counter32' | 'gauge32' | 'timeticks' | 'opaque' | 'counter64' | 'noSuchObject' | 'noSuchInstance' | 'endOfMibView';

  interface SnmpValue {
    /** Dotted OID, such as "1.3.6.1.2.1.1.5.0". */
    oid: string;
    type: SnmpType;
    /** A number; a string for `string`, `oid`, `ipaddress` and `counter64` (decimal, as it can pass 2^53); null for a non-UTF-8 string and the exceptions. */
    value: number | string | null;
    /** The raw bytes of `string` and `opaque` values, as lowercase hex. */
    hex?: string;
  }

  interface SnmpOptions {
    /** Which of `dashledge.connections` to read (default 0). It must be an SNMP connection. */
    connection?: number;
    /** Milliseconds to wait for each try, 1000–10000 (default 2000). */
    timeout?: number;
    /** Tries after the first, 0–2 (default 1). */
    retries?: number;
  }

  interface Snmp {
    /** GetRequest for 1–64 OIDs. */
    get(oids: string | string[], options?: SnmpOptions): Promise<SnmpValue[]>;
    /** GetNextRequest: the OID after each of 1–64 OIDs. A step past `snmp.oids` comes back as `endOfMibView`. */
    next(oids: string | string[], options?: SnmpOptions): Promise<SnmpValue[]>;
    /** GetBulkRequest. Values past `snmp.oids` are dropped. */
    bulk(oids: string | string[], options?: SnmpOptions & {nonRepeaters?: number; maxRepetitions?: number}): Promise<SnmpValue[]>;
    /** Every value under one OID, in order: up to `limit` (500 by default, 2000 at most) or 20 seconds. */
    walk(oid: string, options?: SnmpOptions & {limit?: number}): Promise<SnmpValue[]>;
  }

  /** The connector's `fetch`. It reaches only the connection's origin and the manifest's declared hosts; the stored credential is added for the connection; redirects are refused. */
  interface Response {
    readonly status: number;
    readonly ok: boolean;
    readonly headers: {get(name: string): string | null};
    text(): Promise<string>;
    json<T = unknown>(): Promise<T>;
    /** The body's bytes, for images and other binary responses. */
    arrayBuffer(): Promise<ArrayBuffer>;
  }
  interface RequestInit {
    method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
    headers?: Record<string, string>;
    body?: string | ArrayBuffer | ArrayBufferView;
    /** Which of `dashledge.connections` to send it to. Without it, the connection whose address the URL falls under. */
    connection?: number;
    /** Seconds to wait for the reply, up to 600 (default 15), for slow operations such as loading a model. */
    timeout?: number;
  }

  /** WebSocket to the connection or a declared host. Text frames arrive as strings, binary frames as ArrayBuffers. */
  class WebSocket {
    static readonly CONNECTING: 0;
    static readonly OPEN: 1;
    static readonly CLOSING: 2;
    static readonly CLOSED: 3;
    constructor(url: string);
    readonly url: string;
    readonly readyState: 0 | 1 | 2 | 3;
    readonly binaryType: 'arraybuffer';
    onopen: ((event: {type: 'open'}) => void) | null;
    onmessage: ((event: {type: 'message'; data: string | ArrayBuffer}) => void) | null;
    onclose: ((event: {type: 'close'; code: number}) => void) | null;
    onerror: ((event: {type: 'error'; message: string}) => void) | null;
    send(data: string | ArrayBuffer | ArrayBufferView): void;
    close(): void;
  }

  interface Globals {
    dashledge: Host;
    fetch(url: string, init?: RequestInit): Promise<Response>;
    WebSocket: typeof WebSocket;
    setTimeout(callback: (...args: unknown[]) => void, ms?: number, ...args: unknown[]): number;
    setInterval(callback: (...args: unknown[]) => void, ms?: number, ...args: unknown[]): number;
    clearTimeout(id: number): void;
    clearInterval(id: number): void;
    queueMicrotask(callback: () => void): void;
    /** Lines appear in the connector log on the widget's page in Settings (the last 50 per package). */
    console: Record<'log' | 'info' | 'warn' | 'error' | 'debug', (...parts: unknown[]) => void>;
  }
}
