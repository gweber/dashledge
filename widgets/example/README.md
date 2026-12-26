# Build a Dashledge widget package

This ZIP is a working package: a weather widget that shows current conditions and today's temperatures from Open-Meteo. Install it as it is from **Studio → Install packages…** (in Settings, Studio is in the version menu at the top right, or choose **Widgets → Build a widget**), then add **Weather (example)** to a page. Edit the files to make your own widget.

This file is the reference for the manifest and the APIs. For a step-by-step walkthrough, see "Build widgets for Dashledge" in the `widgets` folder of the Dashledge repository on GitHub, or on dashledge.com/docs.

## What's in a package

| File | Purpose |
| --- | --- |
| `widget.json` | The manifest: identity, view, connections, and where the widget's data comes from. |
| `index.html`, `view.js`, `style.css` | The view, shown on the Edge in a sandboxed frame. |
| `connector.js` | Optional. JavaScript that fetches and prepares data, run sandboxed by Dashledge. |
| `icon.svg` or `icon.png` | Square icon, up to 256 KiB. |
| `samples/declarative.widget.json` | A manifest for a widget that needs no connector code. |
| `dashledge.d.ts` | TypeScript declarations for the view and connector APIs. |

Compress the files into a ZIP with `widget.json` at the top level, or in a single folder. To update an installed widget, keep its `id`; its placements stay.

**Limits:** 8 MiB per package, 4 MiB per file, 256 files. Allowed file types: HTML, JS, CSS, JSON, images, fonts, text, license and TypeScript source files. Dashledge runs only `.js`. No links or hidden files. File and folder names use letters, digits, `-`, `_` and `.`, don't end in `.`, and aren't Windows device names such as `nul.js` or `com1.png`.

## Where the data comes from

Every view runs isolated. It can't reach the network, other widgets, Dashledge's settings, your files or your credentials. Data reaches it in one of three ways, and the install sheet shows which before you install.

1. **Declarative.** The manifest lists `data` routes for Dashledge to poll and `actions` it may send. Dashledge makes the requests to the connection you choose, adding the credential you saved. No package code runs outside the view. See `samples/declarative.widget.json`.
2. **Connector.** `connector.js` runs in its own JavaScript context with no files, processes or modules. Its `fetch` and `WebSocket` reach only the connection's address and the `hosts` listed in the manifest; install shows those hosts. Dashledge adds the connection's credential itself, so connector code never sees it. A manifest with a connector runs no `data` polls: the view receives what the connector emits. `actions`, `images` and `streams` still work beside it.
3. **Collector.** Node programs with full access to the computer Dashledge runs on. Only widgets built into Dashledge use these. Installed packages that declare one are refused.

## widget.json

```json
{
  "apiVersion": 2,
  "id": "plugin.your-widget",
  "title": "Your widget",
  "description": "One line for the widget list and the Plugin Directory.",
  "version": "1.0.0",
  "minAppVersion": "0.9.0",
  "homepage": "https://github.com/you/your-widget",
  "license": "MIT",
  "icon": "icon.svg",
  "view": {"entry": "index.html", "viewport": "native"},
  "sources": {"min": 1, "max": 1, "auth": "bearer", "test": ["api/status"],
              "setup": {"intro": "Shows your server's services, with a restart button for each.",
                        "steps": ["Open your server's settings and create an API token."],
                        "link": {"label": "Creating a token", "url": "https://example.com/docs/tokens"},
                        "address": {"label": "Server URL", "placeholder": "http://server.local/"},
                        "credential": {"label": "API token"}}},
  "displayName": {"serverField": "status.value.hostname"},
  "data": [{"id": "status", "path": "api/status", "every": 10}],
  "actions": [{"id": "restart", "method": "POST", "path": "api/services/{service}/restart", "body": {"service": "{service}"}}],
  "connector": {"entry": "connector.js", "hosts": ["https://api.example.com"], "storage": 65536},
  "permissions": ["settings", "keyboard", "ui", "mac.metrics"],
  "settings": [{"id": "units", "label": "Units", "type": "choice",
                "options": [{"value": "c", "label": "Celsius"}, {"value": "f", "label": "Fahrenheit"}]}]
}
```

- **`id`** starts with `plugin.` and uses lowercase letters, digits, `-` and `.`.
- **`version`** is yours to choose. Use `major.minor.patch` if you plan to publish to the Plugin Directory, which requires it.
- **`minAppVersion`** (optional) is the oldest Dashledge that can run the widget, such as `0.9.0`. Dashledge refuses to install it on an older app, with a message to update. Versions of Dashledge from before this field existed refuse the package with an "unknown field" message.
- **`platforms`** (optional) lists the systems the widget runs on: `macos`, `windows` and `linux`. Leave it out when the widget works wherever Dashledge does, which is true of anything that only talks to a server. List `["macos"]` when it needs the Mac itself. Elsewhere, Dashledge leaves the widget out of the Plugin Directory and refuses to install it. It needs Dashledge 0.39.0, so set `minAppVersion` to at least `0.39.0`.
- **`homepage`** (optional, https) and **`license`** (optional, such as `MIT`) appear on the install sheet.
- **`view.theme`**: which of Dashledge's text and highlight colors your view follows (`state.theme`, also the CSS variables `--text` and `--accent`). `true` is both; a list names only the ones it shows, `["accent"]` or `["text"]` (needs Dashledge 0.24.0, so set `minAppVersion`); `false`, the default, is neither. Pages & layouts then lets each placement choose its own colors for what you listed, and your view receives them in the same theme.
- **`view.viewport`**: `native` renders at the Edge's real size (2560 × 720) when the widget fills a page; `reference` uses the scaled 1920 × 540 canvas. Size type with `clamp()` and viewport units so the widget reads well in a narrow tile too.
- **`sources`** asks for connections. `test` lists routes the Test button reads, with `Accept: application/json`. Each must answer 2xx with JSON, so pick routes the server refuses without a valid credential. Omit `sources` for a widget that needs no connection, like this example. `auth` says how Dashledge sends the saved credential to the connection, and only to it:

  | `auth` | Sends | For example |
  | --- | --- | --- |
  | `"bearer"` | `Authorization: Bearer <key>` | Home Assistant, Unraid |
  | `{"header": "X-Api-Key"}` | `X-Api-Key: <key>` | Radarr, Sonarr, Prowlarr |
  | `{"header": "Authorization", "format": "MediaBrowser Token=\"{key}\""}` | the format, with `{key}` (and `{user}`) filled in | Jellyfin |
  | `{"query": "apikey"}` | `?apikey=<key>` on every request | SABnzbd |
  | `"basic"` | `Authorization: Basic` with the saved username and key | NZBGet |
  | `"emby-token"`, `"pve-token"` | `X-Emby-Token`, `Authorization: PVEAPIToken=` | Emby, Proxmox |
  | `{"login": …}` | signs in with the saved username and key, then sends the session | qBittorrent, Frigate (port 8971), Dispatcharr |
  | `"lutron-leap"` | pairs with a Lutron bridge and keeps the certificate it signs; the connector talks LEAP with `dashledge.leap()` | Lutron Caseta, RA3 |
  | `{"headers": {"X-Key-Id": "{user}", "X-Secret": "{key}"}}` | up to four headers, each with the saved username or key (this fork) | Alpaca |
  | `{"pair": …}` | gets a key while the user presses the device's button, then sends it in a header, only to the device with the same certificate (this fork) | Philips Hue |
  | `{"mac": "keys"}` | connects to a part of Dashledge on the Mac: `keys`, `focus`, `sensors` or `mixer` (this fork) | |
  | `"none"` | nothing | |

  A sign-in form names its route, body and fields, and where the session comes back:

  ```json
  "auth": {"login": {"path": "api/v2/auth/login", "fields": {"username": "{user}", "password": "{key}"}, "session": "cookie"}}
  "auth": {"login": {"path": "api/accounts/token/", "body": "json", "fields": {"username": "{user}", "password": "{key}"},
                     "session": {"token": "/access", "format": "Bearer {token}"}}}
  ```

  `body` is `form` (the default) or `json`. A `cookie` session sends back what the reply set. A `token` session reads the JSON pointer and sends it in `header` (default `Authorization`), shaped by `format`. Dashledge signs in when it first needs to, keeps the session in memory, signs in again once when the server answers 401 or 403, and waits 15 seconds after a refused sign-in. Test always signs in afresh.

  A pairing names the route that hands out keys, what to post there, where the reply holds the key and the header that carries it. `find` lets the form look for the device on the network:

  ```json
  "auth": {"pair": {"path": "api", "body": {"devicetype": "dashledge#computer"}, "key": "/0/success/username", "header": "hue-application-key",
                    "prompt": "Press the round button on the bridge.", "find": "_hue._tcp"}}
  ```

  The connection form asks for what the auth sends: a credential unless it is `"none"`, and a username for `basic` or `{user}` in a header format or sign-in form. One widget can talk to several products with `"types"`: each `{"id", "label"}` may bring its own `auth`, `test` and `setup`, the connection form asks which one, and your code reads it as `dashledge.connection.type` and `Dashledge.connectionType()`:

  ```json
  "sources": {"min": 1, "max": 1, "auth": "none", "types": [
    {"id": "sabnzbd", "label": "SABnzbd", "auth": {"query": "apikey"}, "test": ["api?mode=queue&output=json&limit=1"],
     "setup": {"credential": {"label": "API key"}}},
    {"id": "nzbget", "label": "NZBGet", "auth": "basic", "test": ["jsonrpc/version"]}
  ]}
  ```

- **`sources.setup`** (Dashledge 0.10.0 and later) is what the connection form tells the user. All of it is optional plain text:

  | Field | Shows | Limit |
  | --- | --- | --- |
  | `intro` | A sentence or two at the top: what connecting gives the user | 300 characters |
  | `steps` | Numbered steps: where to find the address and the credential | 6 steps of 240 |
  | `link` | `{"label", "url"}`: one https page the form opens in the browser, labeled with its host | label 60 |
  | `address`, `username` | `{"label", "placeholder", "hint"}`, the hint a line under the field | 40, 120, 240 |
  | `credential` | The same, plus `"optional": true` when the server works without one. Otherwise a new connection needs it. | 40, 120, 240 |
  | `name` | The same texts, or `false` to leave the connection's name out. Left blank, the name comes from `displayName.serverField` or the host. | 40, 120, 240 |
  | `commands` | 1–4 `{"label", "text", "note"}` blocks the user copies, such as a `docker run` line or a compose file, each with a **Copy** button. `text` keeps line breaks and tabs, and `{thisMac}` in it becomes this computer's private IPv4 addresses as /32s. Dashledge 0.30.0 and later. | label 60, text 4,000, note 240 |
  | `pairingCode` | `"dashledge-helper"`: a **Pairing code** field that fills the address, the token and the CA certificate from the line `dashledge-helper pair` prints. Only for `"auth": "bearer"`. Dashledge 0.44.0 and later. | — |

  Dashledge never runs a command, and the form names the widget's tier above the blocks. `{thisMac}` is the only placeholder: any other `{name}` is refused, while `$$`, `${VAR}` and `{{…}}` are kept. Labels must differ, and invisible or direction-changing characters (zero-width spaces, bidi overrides and other format characters) are refused, so the user pastes what they read.

  A type's `setup` replaces the widget's one text at a time. `username` is refused for an auth that sends none, and `credential` for `"none"`. The older `addressLabel`, `addressPlaceholder`, `credentialLabel` and `usernameLabel` still work, but not beside the same text in `setup`. `dashledge-package check` prints the form each type gets as `connectionForms`.

  Your code never sees the username, the key or a sign-in session:
  - A package can't set the credential's header.
  - Dashledge replaces any query parameter with the same name.
  - A credential the server echoes back, in a redirect's `Location` or in a response body, reaches your connector as `[credential]`.
- **`displayName.serverField`** is a dot path into your data where the server reports its own name. Dashledge shows the name the user typed for the connection, else this, else the address's host.
- **`data`** routes are relative to the connection address, polled every 2–3600 seconds. They must return JSON.
- **`actions`** are `POST`, `PUT` or `DELETE` routes. `{name}` placeholders, in the route or as whole string values in `body`, take 1–128 letters, digits, `.`, `_`, `:` or `-` from the view, but not only dots, so `.` and `..` can't step out of the route.
- **`connector.hosts`** are up to 48 distinct bare origins such as `https://api.example.com`. Each is a grant the user approves at install. `storage` is up to 1 MiB of key-value storage.
- **`permissions`** asks for Dashledge capabilities; see below. Install lists them, and an update marks new ones.
- **`settings`** (with the `settings` permission) declares up to 16 per-placement settings: `text` (`maxLength` up to 1024), `number` (`min`, `max`, `step`), `toggle`, `choice` (2–24 `options`), `multi` (several of 2–24 `options`; the value is a list, and `["*"]` means all; `"ordered": true` lets the user arrange the chosen ones, and the list keeps that order; a list of more than 8 options gets a search field), `names` (`"for": "<a choice or multi setting>"`: the user's own name for each of its options, keyed by the option's value, `maxLength` up to 128), or `groups` (Dashledge 0.33.0 and later, always `"dynamic": true`: up to 16 named groups of the options your view offers, such as favorites; the value is a list of `{"name", "items"}`, each `items` up to 64 offered values in the user's order, and `maxLength`, up to 128, limits the names). Each has an `id`, a `label`, an optional `help` line and an optional `default`; Dashledge fills in a default when you leave it out. With the `settings.choices` permission, a `choice` or `multi` setting may be `"dynamic": true` instead of listing `options`: your view offers them at run time (see below).
- Unknown fields are refused, so a typo can't silently change what a widget may do.

## The view API: `window.Dashledge`

Dashledge injects this into every package view.

```js
Dashledge.subscribe(state => {
  // state.theme.primary and state.theme.accent follow the user's colors.
  // They are also set as the CSS variables --text and --accent.
  // state.theme.id, background, surface, line, track, radius and font describe the
  // user's theme. In CSS: background: var(--theme-bg, #0b1019), and likewise
  // --theme-surface, --theme-line, --theme-track, --theme-radius and --theme-font.
  // The standard look sets none of these variables, so your fallback shows.
});
Dashledge.onData(({rev, data, error}) => {
  // Connector: data is the last value passed to dashledge.emit().
  // Declarative: data.<id> is {value, at} or {error, at} for each poll.
  // error is set when the connector stopped.
});
Dashledge.displayName(serverName);          // the name to show for this placement's server
Dashledge.connectionType();                 // the connection's type id from sources.types, or ''
await Dashledge.action('restart', {service: 'web'}); // runs a declared action
await Dashledge.command('pause', {minutes: 30});    // asks your connector (connector.commands)
```

Use ordinary buttons, links and scrolling containers. Dashledge replays touches from the Edge inside the view: taps, vertical and horizontal scrolling, and range sliders marked `data-edge-range`. A touch scroll follows the finger directly, even in a container with `scroll-behavior: smooth`, which applies only to scrolls your code starts. A slider marked `data-edge-range` follows the finger from the first touch; inside a list that scrolls up and down, it waits for the direction, so a sideways drag sets it, a vertical drag scrolls the list, and a tap sets it where it lands. Replayed touches carry no `pointermove`, so build sliders on `<input type=range data-edge-range>`, not on pointer drags. A horizontal swipe turns the page when it starts at the bezel or when nothing under the finger can scroll sideways or is a slider. A swipe up from the bottom middle of the display opens Dashledge's page selector, so your view doesn't receive that drag; keep scrolling lists and drag controls out of that strip. On Windows the EDGE's taps reach the view as the system's own touch events. There the SDK sets `touch-action: none` on everything in the view, so the browser's own panning can't cancel a page swipe, and scrolls lists itself as the finger moves; a `touch-action` your view sets has no effect. Keep hit areas at least 44 × 44 CSS pixels.

Views can't use `fetch`, storage or nested frames. Load your own files with `<script>`, `<link>` and `<img>` only.

## Capabilities

Each capability works only when `permissions` declares it. Otherwise the call is refused.

```js
// settings: this placement's values, with defaults filled in. They also arrive in
// subscribe() state, and again whenever the user saves new ones.
Dashledge.settings.values.units;
await Dashledge.settings.open();   // the same editor as Pages & layouts; your gear can open it
await Dashledge.settings.set({hidden: [...Dashledge.settings.values.hidden, 'switch.alarm']});   // from a tap: Hide, Add to group

// keyboard: Dashledge's touch keyboard, which also accepts typing. Resolves with the text or null.
const city = await Dashledge.keyboard.open({title: 'Choose a city', value: 'Lisbon', actionLabel: 'Search'});

// keyboard with suggestions: rows that follow the typing, shown beside the keys. Resolves
// with {text, id}, where id is the tapped row's (or null for the action key), or null.
if (Dashledge.keyboard.suggestions) {
  const choice = await Dashledge.keyboard.open({title: 'Choose a city', actionLabel: 'Search',
    suggest: text => findCities(text).map(c => ({id: c.code, title: c.name, detail: c.country}))});
}

// settings.choices: offer what you found for a dynamic setting, such as accounts,
// and look again when the user taps Check now in the placement's settings.
await Dashledge.settings.offer('accounts', [{value: 'work', label: 'Work account', detail: '72% left'}]);
Dashledge.settings.onRefresh(() => lookAgain());

// speech: say a line aloud in the user's Dashledge voice, while on screen.
const {spoken, reason} = await Dashledge.speech.say('Your export is ready');

// links: open a page your manifest's `links` allow in the browser, from a tap.
row.addEventListener('click', () => Dashledge.openLink('https://github.com/owner/repo/pull/12'));

// mac.metrics: this computer's readings, about once a second (gpu is null off the Mac).
Dashledge.mac.onMetrics(({cpu, gpu, memory, network, chip}) => { /* … */ });

// images: a poster or snapshot your manifest's `images` patterns allow.
poster.src = await Dashledge.image('api/v3/mediacover/12/poster-250.jpg');
snapshot.src = await Dashledge.image('api/front_door/latest.jpg?h=360', {fresh: true});

// media: a video or audio clip your manifest's `media` patterns allow.
const clip = await Dashledge.media.open('https://cdn.example.com/clips/12/goal.mp4', {keepUntil: endOfToday});
video.src = clip.url;      // plays and seeks from this computer; clip.close() when done

// audio: an audiobook or podcast Dashledge plays itself, streamed from your `media` routes.
await Dashledge.audio.play({tracks: [{path: 'api/items/7/file/12', duration: 41400}], position: 3600, key: 'session-42',
  meta: {title: 'Dracula', artist: 'Bram Stoker', chapters: [{start: 0, end: 1800, title: 'Chapter 1'}]}});
Dashledge.audio.onState(({status, position, duration}) => { /* … */ }); // pause(), resume(), seek(s), skip(s), rate(r), sleep(min), stop()

// stream: a WebSocket your manifest's `streams` declare, opened on the connection.
const live = await Dashledge.stream.open('live', {camera: 'front_door'});
live.onmessage = ({data}) => typeof data === 'string' ? handshake(data) : append(data);

// webview: lay the web page the user chose over your view, leaving room for your bar.
const page = await Dashledge.webview.show({insets: {bottom: 64}, zoom: 1.25});   // {shown, reason, direct, host}
Dashledge.webview.onChange(state => note.hidden = state.shown);
backButton.addEventListener('click', () => Dashledge.webview.back());              // also forward, home, escape, keyboard, reload
```

- **settings** are per placement and reach only the view. A connector serves every placement on the same connection, so it doesn't see them. `Dashledge.settings.open()` opens the editor only from a tap, like the keyboard below. `Dashledge.settings.set(values)` (Dashledge 0.33.0 and later) changes some of them from your own controls, such as a long-press menu's **Hide** or **Add to group**: only on screen and right after a tap in the widget, and only to values that fit their settings, or nothing is saved.
- **settings.choices** offers up to 512 options per dynamic setting (64 before Dashledge 0.31.0; a multi value holds at most 64 of them), each a `value` of 1–128 ASCII letters, digits, `.`, `_`, `:`, `@`, `/` or `-` (so `front_door` and `user@host` work as they are), a `label`, an optional `detail` and an optional `group`, such as a room: the settings list files options under a heading per group, in the order each group first appears, and an ordered list shows the chosen ones first under **Chosen**. Search matches the group too. Dashledge keeps the latest offer for each widget and connection, so the settings editor lists it even when no view is on screen. A saved value that isn't offered right now is kept and shown as not available, never dropped. Offer again only when the list changes.
- **keyboard** opens only while your widget is on screen, one sheet at a time, and always shows your widget's title. Open it from a tap in your view: without one, or when a sheet is already open, `open()` rejects. Each tap opens at most one sheet, so a view can't reopen it as it closes. Pass `suggest(text)` for typeahead: Dashledge calls it with the field's text when the sheet opens and after each pause in typing (about 120 ms), and lists what it returns as touch rows under the field: up to 10 `{id, title, detail}`, as plain text, or `{items, note}` to add a line such as "No matches". Answers to older text are dropped, so a slow lookup can't overwrite a newer one. Tapping a row resolves with `{text, id}`; the action key or Enter resolves with `id: null`. Without `suggest`, `open()` resolves with the text as before. Dashledge 0.13.0 and earlier have no `Dashledge.keyboard.suggestions`: check it, and fall back to listing your own results after the user submits.
- **ui** links Dashledge's `package-ui.css` before your styles, which follows the user's theme. It provides `--dl-*` tokens and the classes `dl-surface`, `dl-panel`, `dl-caption`, `dl-reading` with `dl-unit`, `dl-list` with `dl-row`, `dl-button`, `dl-loading`, `dl-empty` and `dl-error`. Sizes follow `--px-scale`, so they keep their physical size at the native viewport.
- **reminders** is for bundled widgets only; an installed package that declares it is refused. It reads, checks off and adds Apple Reminders, and asks macOS for access, or changes a reminder, only while the widget is on screen. `onChange` reports changes made anywhere, and `voice` turns spoken reminders on or off, sets how early they're said and mutes Dashledge's voice.
- **speech** says one line (up to 500 characters) in the natural voice the user chose in **Settings › Voice**. You don't choose the voice or volume. Numbers, times, symbols and unfamiliar words are handled for you. Nothing is said until the user has downloaded the natural voices, while Dashledge's voice is muted, during their quiet hours, or within a second of another widget's line; `say` then resolves with `{spoken: false, reason: 'unavailable' | 'muted' | 'quiet' | 'busy'}`. Only views on screen may speak, so keep anything important visible as well.
- **links** needs `"links"` in the manifest: up to 8 entries, each an https origin (`"https://github.com"`), every subdomain of a domain (`"https://*.atlassian.net"`, for a site the user names), or `"connection"` for the placement's own server, which may be `http://` on your network. `Dashledge.openLink(url)` opens the page in the user's default browser. Dashledge opens it only while your widget is on screen and right after a tap in it, one page per tap and at most one a second, so call it from the tap's handler, not after a slow request. A URL with a user name or password, another scheme, or an origin the manifest doesn't list is refused. The install sheet lists the sites.
- **mac.metrics** reports CPU, per-core load, GPU, memory, network throughput, uptime and the chip name, on the Mac, Windows and Linux. GPU use is read on the Mac only, so `gpu` is `null` on Windows and Linux. It never includes the computer's name, volumes or network interfaces.
- **images** needs `"images"` in the manifest: up to 16 patterns, each a path under the connection's address or a full URL on a connector host, where `*` matches within one path segment. For example `["api/v3/mediacover/*/*.jpg", "https://image.tmdb.org/t/p/*/*"]`. Dashledge fetches the image (with the connection's credential only on the connection), accepts only JPEG, PNG, GIF and WebP, caches it for 10 minutes, and resolves with a `blob:` URL. A query such as `?h=360` may follow the path. A pattern may pin up to 4 exact query pairs, such as `api/v2?cmd=pms_image_proxy`; a request must then carry each pinned pair once, so an API that serves images through one command can't be asked for any other. A path segment may carry percent-escapes for names like `TA%26M` (`encodeURIComponent`), but not escapes of `/`, `\`, `.`, `%` or control characters. Pass `{fresh: true}` for images that change, like camera snapshots. Pass `{keepUntil}`, a `Date` or epoch milliseconds up to 8 days ahead, for an image that stays right until a known time, such as tonight's matchup art: Dashledge keeps it on disk until then and asks the server once, even across restarts. Asking again with a later time extends the keep without a fetch. Each widget keeps up to 64 MiB; images due to expire soonest make room first. Paths are relative to the address, so strip a leading `/` and any URL base the server includes.
- **music.services** needs `"music.services"` and `musicServices` in the manifest (see [widgets/README.md](../README.md#music-services)). `Dashledge.musicService.link(id, {household, device})` signs the user in: Dashledge asks the service for its sign-in page, opens it in the browser and resolves `true` once the user finishes there, at most 5 minutes later. Like `openLink`, it starts only on screen and once per tap. `household` is the music system's household ID and `device` the serial of the speaker that asks (for Sonos, `SystemProperties#GetString R_TrialZPSerial`). `Dashledge.musicService.linked(id, {household})` says whether the user is signed in. Dashledge keeps the sign-in per widget, service and household; your connector searches with `dashledge.musicService()`. A service that asks the user to type a code isn't supported yet.
- **media** needs `"media"` in the manifest: up to 16 patterns, written like `images` patterns, such as `["api/recordings/*/*.mp4", "https://cdn.example.com/clips/*/*.mp4"]`. `Dashledge.media.open(path)` downloads the clip once, with the connection's credential only on the connection, and resolves with `{url, type, size, close()}`. Set `url` as a `<video>` or `<audio>` `src`; it plays and seeks in byte ranges from this computer, so the server is asked once however often the user scrubs. Dashledge accepts MP4, MOV, M4A, WebM, MP3, Ogg, WAV, FLAC and AAC files up to 256 MiB that answer with an audio, video or `application/octet-stream` type, checks the file's signature, and doesn't follow redirects. HLS playlists (`.m3u8`) and web pages are refused: ask the server for the MP4 rendition. Files are kept for an hour, or until `{keepUntil}` (a `Date` or epoch milliseconds, at most 8 days ahead); opening the same clip in that time plays the kept file, and a later `keepUntil` extends it. Each widget keeps up to 1 GiB, and clips due to expire soonest make room first. A placement may have 8 clips open; past that `open()` rejects with an `Error` whose message starts with `Media limit:`. Closing the widget releases its clips. `samples/clip-player.js` plays one with 44-pixel controls, a seek bar that works on the Edge, and a "Tap for sound" offer when WebKit refuses to start with sound, which touch from the Edge can't always unlock.
- **stream** needs `"streams"` in the manifest: up to 8 `{"id", "path"}` routes on the connection, with `{placeholders}` in the path or query, such as `{"id": "live", "path": "live/mse/api/ws?src={camera}"}` for Frigate. Dashledge opens them as `ws`/`wss` with the connection's credential and saved certificate, and each placement may keep 4 open (16 across a widget's placements). Past a limit, `open()` rejects with an `Error` whose message starts with `Stream limit:`; fall back on it, for example to snapshots. Text frames arrive as strings, binary frames as ArrayBuffers; `send()` takes text up to 64 KiB. Streams close when the widget leaves the screen. To play fMP4 video, attach a `MediaSource` with `video.srcObject = mediaSource`: on the Mac, WebKit won't play a `blob:` media URL in the widget's sandboxed frame. Chromium (WebView2 on Windows) refuses a `MediaSource` as `srcObject`, so where that assignment throws, set `video.src = URL.createObjectURL(mediaSource)` instead; the view CSP allows `blob:` media. `samples/mse-player.js` does both for go2rtc. Show the `<video>` itself rather than drawing it on a canvas, which plays unevenly in a widget's frame. Create the element with `document.createElement` or `document.importNode`: a `<video>` cloned from a `<template>` with `cloneNode` plays but shows black.
- **An HTTP stream** is a route with `"transport": "http"`, such as `{"id": "tv", "path": "proxy/ts/stream/{channel}?output_format=fmp4", "transport": "http"}`: a GET whose body is live audio or video, like an IPTV channel. Dashledge sends it with the connection's credential and relays the body as ArrayBuffers of about 64 KiB. `onopen` gets `{status, contentType}`, so a view can tell fragmented MP4 (`video/mp4`, ready for a `MediaSource`) from MPEG-TS (`video/mp2t`, which needs converting first). Only `video/*`, `audio/*` and `application/octet-stream` replies are relayed; anything else, a redirect or an error status ends with `onerror` carrying `status`, then `onclose`. Dashledge doesn't follow redirects, so ask the server to proxy the stream itself. It takes no `send()`, closes when nothing arrives for 20 seconds, and counts toward the same stream limits.
- **webview** (Dashledge 0.43.0 and later) needs `"webview": {"address": "<setting id>"}` in the manifest, naming one of your `text` settings. The user types the page's address there; your view never reads it, can't set it with `settings.set`, and gets only its host in `webview` state. `Dashledge.webview.show({insets, zoom})` lays a browser view of Dashledge's own over your frame, less the insets (in your CSS pixels), at `zoom` (0.25–3). It shows only on the Edge, only while your page is the one showing and no sheet is open. Elsewhere, and on Linux, the state says why (`edge`, `hidden`, `address`, `unsupported`), so show the address's host or a note instead. `reload()` works on screen, at most every 5 seconds. `back()`, `forward()`, `home()`, `escape()` and `keyboard()` act in the page, so they need a tap in your view. See [Web pages](#web-pages).

### Web pages

A web page widget shows a dashboard, a router's status page or any other site the user names, in a tile on the Edge. Declare the capability and the setting that holds the address:

```json
"permissions": ["settings", "webview"],
"webview": {"address": "address"},
"settings": [{"id": "address", "type": "text", "label": "Address", "placeholder": "grafana.lan:3000/d/abc", "maxLength": 1024}]
```

- **What the page is.** Dashledge loads it in a native web view, macOS's WebKit or Windows's WebView2, with its own cookie store, so a sign-in there stays there. The page can't call Dashledge, and your view can't read or script the page. An address must be `http` or `https`, without a user name or password in it; a bare host gets `https://`. The page may go anywhere on the web, but not to Dashledge's own addresses, and downloads are refused. A link that opens a new window opens in the same view.
- **Touch.** A tap clicks, and the touch keyboard opens for a text field it focused (a password's text is never read back). A vertical swipe scrolls the page, past a table, a list or a map under the finger, and a horizontal one still turns Dashledge's page. A double tap hands swipes to what's under the finger, so a map pans, a table scrolls or a chart selects, until a single tap or 4 idle seconds; `state.direct` says when. On Windows, taps reach the page directly.
- **What doesn't work.** Linux has no web view over the dashboard, so `show()` answers `{reason: 'unsupported'}`, and the plugin should list `"platforms": ["macos", "windows"]`. Passkeys, file pickers and a `<select>`'s native menu don't open.

### Live camera video (Frigate)

Frigate serves each camera through go2rtc as fragmented MP4 over a WebSocket (MSE). Declare the route and copy `samples/mse-player.js` into your view:

```json
"sources": {"min": 1, "max": 1, "auth": "none", "setup": {"address": {"label": "Frigate URL", "placeholder": "http://frigate.local:5000/"}}},
"permissions": ["stream", "images"],
"streams": [{"id": "live", "path": "live/mse/api/ws?src={camera}"}],
"images": ["api/*/latest.jpg"]
```

```js
const player = playLive(document.querySelector('video'), 'live', {camera: 'front_door'},
  {onState: state => badge.textContent = state});   // connecting, live, reconnecting, paused, unavailable, unsupported
```

`playLive` offers go2rtc the codecs this computer decodes, attaches the stream with `video.srcObject` (or a `blob:` URL where the engine refuses that, as Chromium does on Windows), keeps about 10 seconds buffered near the live edge, reconnects with backoff, and pauses while the page is hidden. Cameras send a keyframe only every few seconds, and WebKit won't evict the group of pictures being played, so a trim can remove nothing. The player therefore trims only behind the playhead and at most every 5 seconds. It starts afresh when the buffer passes 90 seconds anyway, or when no data arrives or the picture stops moving for 12 seconds. Keep those guards if you write your own player: trimming on every append loops on `remove()` and freezes the picture after a few seconds. For a grid, show `Dashledge.image('api/<camera>/latest.jpg?h=360', {fresh: true})` snapshots and play live video only for the camera the user opens. Each placement keeps at most 4 streams, and a widget 16 across its placements. When `open()` rejects with a message starting `Stream limit:`, show refreshing snapshots instead. go2rtc on its own port uses `api/ws?src={camera}`.

### Video clips

Declare the clip routes, and the clip's host among the connector's hosts if it isn't the connection, then copy `samples/clip-player.js` into your view:

```json
"permissions": ["media", "images"],
"connector": {"entry": "connector.js", "hosts": ["https://cdn.example.com"]},
"media": ["https://cdn.example.com/clips/*/*.mp4"]
```

```js
const player = playClip(stage, clip.mp4, {title: clip.title, keepUntil: endOfToday,
  onState: state => badge.textContent = state,   // loading, playing, paused, ended, error
  onClose: () => player.stop()});
```

`playClip` creates the `<video>` itself, starts with sound and falls back to muted with a "Tap for sound" button, and `stop()` releases the clip. Show a thumbnail with `Dashledge.image` and start the clip only when the user taps it: each open downloads the whole file.

### Audiobooks and podcasts

Declare the audio routes in `media` and add `audio`:

```json
"permissions": ["audio", "images"],
"media": ["api/items/*/file/*"]
```

Start a book from a tap with `Dashledge.audio.play()`, giving each track's path and length in seconds; a book in many files plays as one. Dashledge plays it in its own player: streamed in byte ranges, never downloaded whole, and playing on across page changes until the user pauses or stops it. One book plays at a time, for the whole computer. Starting and resuming work only on screen after a tap; seeking, skipping, the rate and the sleep timer only on screen; pausing and stopping always. Only your package controls or hears what it started.

Your connector saves progress: `dashledge.onAudio(state => …)` hears each change of `status` and about every 15 seconds while it plays, with `position`, `duration`, `rate`, your `key` and `listened` (real seconds played since the last call). It runs even when no view is open, because Dashledge keeps your connector while its audio plays. HLS playlists don't play: ask the server for the original file.

### Commands to your connector

Declare `"connector": {"entry": "connector.js", "commands": ["pause", "load-model"]}` and the view can ask the connector to act:

```js
// connector.js
dashledge.onCommand('pause', async ({minutes}) => {
  const r = await fetch(dashledge.connection.address + 'api?mode=pause&value=' + minutes, {method: 'POST'});
  return {ok: r.ok};
});
dashledge.onCommand('load-model', ({id}) => fetch(base + 'admin/api/models/' + id + '/load', {method: 'POST', timeout: 600}).then(r => r.ok));

// view
const result = await Dashledge.command('pause', {minutes: 30});
```

A command name is lowercase letters, digits, `-` or `_`, and `action`, `image` and `model` are reserved. The handler may return a value or a promise; a thrown error rejects the view's call. Requests that take longer than 15 seconds pass `timeout` (seconds, up to 600) to `fetch`.

A command that changes what the server does, such as stopping a container, also goes in `touchCommands`: `"connector": {"entry": "connector.js", "commands": ["refresh", "stop"], "touchCommands": ["stop"]}`. Each must also be in `commands`. Dashledge forwards one only while your widget is on screen and right after a tap in it, or while it has keyboard focus; otherwise the view's call rejects with "This works only after a tap in the widget" or "This works only while the widget is on screen". Send it from a tap handler. Other commands, such as `refresh`, need neither. Dashledge 0.29.0 and earlier don't know `touchCommands` and refuse the manifest, so raise `minAppVersion` when you add it.

### Several connections

With `"sources": {"min": 1, "max": 4}` a placement holds up to four connections: the one the user picked, then their other saved connections for your widget. A connector sees all of them in `dashledge.connections` (`dashledge.connection` is the first). Its `fetch` and `WebSocket` send each request with the credential of the connection whose address it falls under, so two services behind one reverse proxy (`/radarr/`, `/sonarr/`) keep their own keys. Pass `{connection: i}` to `fetch` to choose one explicitly. A view does the same with `Dashledge.action(id, args, {connection: i})`, `Dashledge.image(path, {connection: i})` and `Dashledge.stream.open(id, params, {connection: i})`. Declarative `data` polls read the first connection.

With `"min": 0`, connections are optional: the widget works on its own, and the user's saved connections add to it, such as their own status pages beside a built-in list. A placement gets every saved connection for your widget, up to `max`, even when it hasn't chosen one (Dashledge 0.31.0 and later; earlier versions pass none until the placement chooses one). With `"auth": "none"` the connection form asks only for the address, and Test still reads your `test` routes.

## Develop with an unpacked folder

In **Studio**, choose **Load unpacked package** and pick the folder that holds `widget.json`. Dashledge checks it like an install and runs it from that folder. When a file in it changes, open views reload and the connector restarts. After editing `widget.json`, choose **Reload** on the widget's page to pick up new settings or permissions. An unpacked folder takes the place of an installed package with the same ID. If Dashledge refuses the folder, for example because a field is too long, Studio says why under the folder, and an installed copy with the same ID runs instead until you fix it and choose **Reload**. To stop working on a folder, choose **Remove** next to it in Studio, or on the widget's page. Dashledge stops loading and watching it and leaves your files where they are. An installed copy with the same ID runs again in the same sections. With no installed copy, those sections stay on your pages and show the widget as missing until you load the folder again or install the widget.

A connector widget's page has **Connector log**, with the last 50 lines it wrote with `console` and any error that stopped it.

For TypeScript, reference `dashledge.d.ts` and compile to JavaScript:

```ts
/// <reference path="./dashledge.d.ts" />
Dashledge.onData<{temperature: number}>(({data}) => render(data.temperature));
```

## The connector API

```js
dashledge.connection;               // {address, name, type} of the chosen connection, or null
dashledge.connections;              // every connection the placement holds; connections[0] is dashledge.connection
const r = await fetch(url, {method, headers, body, timeout, connection});
                                     // r.ok, r.status, r.headers.get(), await r.json(), r.text(), r.arrayBuffer()
const socket = new WebSocket('wss://…'); // onopen, onmessage, onclose, onerror, send(), close()
const bridge = dashledge.leap(i);    // a LEAP session with a Lutron bridge ("lutron-leap" auth only)
dashledge.onCommand(name, handler); // answer Dashledge.command(name, args) from the view
dashledge.onAudio(handler);          // with `audio`: what your audio is doing, every 15 s while it plays
setTimeout(fn, ms); setInterval(fn, ms); clearTimeout(id); clearInterval(id); queueMicrotask(fn);
dashledge.storage.get(key); dashledge.storage.set(key, value); // persists across restarts
dashledge.emit(data);               // send JSON-compatible data (up to 1 MiB) to the view
await dashledge.snmp.get(['1.3.6.1.2.1.1.5.0']); // SNMP reads with the snmp permission: get, next, bulk, walk
dashledge.devices();                // with `discover`: [{id, name, host, addresses, port, announcedPort, household, txt}]
dashledge.onDevices(list => {});     // the list again whenever a device appears, moves or goes away
await dashledge.musicService(12, 'search', {id: 'tracks', term: 'jazz'}, {household}); // with `music.services`: {xml}
console.log(...);                    // also info, warn, error and debug; shown in the connector log
```

- **`connection.address`** is the resolved address, the same one Test uses. It ends in `/` (just the origin when the manifest sets `"address": "origin"`), so append relative paths: `address + 'api/status'`.
- **`fetch`** takes `GET`, `HEAD`, `POST`, `PUT`, `PATCH` and `DELETE`. `body` is a string, an `ArrayBuffer` or a typed array, up to 1 MiB. Requests time out after 15 seconds, and `timeout` asks for up to 600. `connection` picks a connection by index; otherwise Dashledge uses the one whose address the URL falls under.
- **`WebSocket`** messages arrive as strings or `ArrayBuffer`s, and `send()` takes either. A connector keeps up to 8 sockets open.
- **`dashledge.leap(i = 0)`** opens a LEAP session with the placement's i-th connection, which must use `"lutron-leap"` auth. The user pairs the bridge from the connection form (**Pair with bridge**, then the button on the back of the bridge); Dashledge keeps the key and certificate, and the connector never sees them. One session per connection.

  ```js
  const bridge = dashledge.leap();
  bridge.onopen = () => {};          // the session is up; requests made earlier wait for it
  bridge.onclose = ({reason}) => {};  // the bridge went away or the session closed: open a new one later
  bridge.onevent = message => {};    // a message with no tag, such as a status the bridge pushes
  const ping = await bridge.request('ReadRequest', '/server/1/status/ping');
  const devices = (await bridge.request('ReadRequest', '/device')).Body.Devices;
  await bridge.request('CreateRequest', '/zone/5/commandprocessor', {Command: {CommandType: 'GoToLevel', Parameter: [{Type: 'Level', Value: 75}]}});
  const first = await bridge.subscribe('/zone/status', message => {}); // later messages on its tag
  bridge.unsubscribe(first.tag);
  bridge.close();
  ```

  A request resolves with the bridge's whole message (`CommuniqueType`, `Header` without `ClientTag`, `Body`). Types are `ReadRequest`, `CreateRequest`, `UpdateRequest`, `DeleteRequest`, `SubscribeRequest`, `UnsubscribeRequest` and `ExecuteRequest`; URLs are paths of up to 256 characters; bodies are objects of up to 64 KiB. At most 32 requests wait at once, each for 10 seconds, and a session holds 512 subscriptions. A bridge message over 1 MiB ends the session. Check `Header.StatusCode` (for example `200 OK`) yourself: an error status still resolves.
- **Requests can't set** `Authorization`, `Cookie`, `Host`, `X-Emby-Token`, `Proxy-Authorization`, `Content-Length`, `Accept-Encoding`, `TE`, `Connection`, `Keep-Alive`, `Transfer-Encoding`, `Upgrade` or the header your `auth` uses, and requests to a connection can't set `Range` or `If-Range`. Dashledge drops them. It adds the connection's credential or session itself, to requests for that connection only. Set `Content-Type`, `Accept` and other headers as you need.
- **Redirects aren't followed. Responses are limited to 8 MiB.**
- **Requests and messages wait their turn.** A connector runs 8 `fetch` calls at once, and the rest wait. Past 128 started and not yet answered, `fetch` rejects with "This widget already has 128 requests waiting." If 1024 WebSocket messages, or 32 MiB of them, are waiting because your script is busy, Dashledge closes the socket that sent the next one: `onerror` gets "The widget’s connector isn’t keeping up with this socket.", then `onclose` gets code 1008. Reconnect with a backoff and keep each handler short. A view's `Dashledge.command` rejects while 16 others are waiting for your connector.
- **`dashledge.snmp`** reads SNMP devices, for a widget with `"protocol": "snmp"` sources, the `snmp` permission and `snmp.oids` (see [widgets/README.md](../README.md#connecting-to-real-servers)). Every call resolves with a list of `{oid, type, value}` (plus `hex` for octet strings) and rejects with an `Error` in plain words:
  - `get(oids, options)` and `next(oids, options)` take 1–64 dotted OIDs. `next` returns the OID after each one.
  - `bulk(oids, {nonRepeaters, maxRepetitions})` is a GetBulk, up to 50 repetitions.
  - `walk(oid, {limit})` reads a whole subtree, such as a table column, up to `limit` values (500 by default, 2000 at most) or 20 seconds.
  - `options` may name a `connection` index (default 0), a `timeout` in milliseconds (1000–10000, default 2000) and `retries` (0–2, default 1).
  - `type` is `integer`, `string`, `oid`, `ipaddress`, `counter32`, `gauge32`, `timeticks`, `counter64` (its `value` is a decimal string, since it can pass 2^53), `opaque`, `null`, `noSuchObject`, `noSuchInstance` or `endOfMibView`. A string `value` is `null` when the bytes aren't UTF-8, such as a MAC address; read `hex`.
  - Every OID must lie inside `snmp.oids`. Values past those subtrees, which `next` and `bulk` can reach, are dropped (`next` keeps an `endOfMibView` in their place). There's no `set`: Dashledge only reads.
  - Dashledge adds the community or the SNMPv3 keys and never shows them to the connector; a value that repeats one is masked with `*`. A connector may have 4 SNMP requests running and 64 waiting; past that a call rejects with "SNMP is busy".
- **`dashledge.devices()`**, for a widget that declares `discover` instead of `sources` (see [widgets/README.md](../README.md#devices-found-on-the-network)), lists the devices Dashledge found over Bonjour. `host` is a private address Bonjour resolved; reach it at `http://${host}:${port}/` or `ws://${host}:${port}/`, with the declared `port` and `schemes` only. `name` is the instance name after its first `@`, `household` the value of the TXT key `discover.household` names, and `txt` the whole TXT record, keys lowercased. TXT values are data: Dashledge refuses any host one names. The first list arrives shortly after the connector starts; `onDevices` hears every change. No credential goes to a device.
- **`dashledge.musicService(id, method, args, {household})`**, with the `music.services` permission (see [widgets/README.md](../README.md#music-services)), calls a service the manifest's `musicServices` declare and resolves with `{xml}`, the service's reply.
  - Only reads: `getMetadata` (`id`, `index`, `count`, `recursive`), `search` (`id`, `term`, `index`, `count`), `getMediaMetadata` and `getExtendedMetadata` (`id`) and `getLastUpdate`. Any other method or argument is refused. Text is at most 512 characters, `count` 1–100.
  - Dashledge builds the request, adds the sign-in the user made for that household, and masks it with `*` if the reply repeats it. When the service hands out a new token, Dashledge keeps it and sends the call again.
  - Without a sign-in the call rejects with `Sign in to <service> first.`, and when the service no longer accepts it with `Sign in to <service> again.` Other refusals are fixed text too, never the service's own message. A connector may have 2 calls running and 16 waiting.
- **A connector that runs for more than two seconds without returning is stopped**, and the view receives the error. Waiting on `fetch` or a timer doesn't count.
- **A connector may hold 128 MiB of memory.** Past that, the work in progress fails and the view receives the error.
- **The engine is QuickJS (ES2023), without `Intl`.** Format numbers and dates for people in the view; `localeCompare` sorts by letter, then accent, then case, and ignores locale arguments.

## Legacy single-value widgets

API version 1 packages still install: a `widget.json` with `feed` (`mac` or `json`), a dot-path `field`, `view` (`number`, `trend` or `list`), `unit`, `accent` and a PNG `icon`.
