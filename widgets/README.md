# Build widgets for Dashledge

A Dashledge widget is a **plugin package**: a folder with a `widget.json` manifest, an HTML view, and optionally a small JavaScript connector. You don't need to build Dashledge or know Rust. You need the Dashledge app, a text editor, and the server or API your widget will show.

This guide walks through building, testing and sharing a plugin. The complete API reference is [`example/README.md`](example/README.md). It ships inside the example package as well, and [`example/dashledge.d.ts`](example/dashledge.d.ts) declares every API for TypeScript.

- [How a plugin works](#how-a-plugin-works)
- [Set up](#set-up)
- [Your first plugin in ten minutes](#your-first-plugin-in-ten-minutes)
- [Choose how your widget gets data](#choose-how-your-widget-gets-data)
- [Walkthrough: a download queue with posters](#walkthrough-a-download-queue-with-posters)
- [When you need a connector](#when-you-need-a-connector)
- [Connecting to real servers](#connecting-to-real-servers)
- [Artwork and live video](#artwork-and-live-video)
- [Designing for the Edge](#designing-for-the-edge)
- [Package, install, update and share](#package-install-update-and-share)
- [Publish to the Plugin Directory](#publish-to-the-plugin-directory)
- [Troubleshooting](#troubleshooting)

## How a plugin works

```
            your server (Radarr, SABnzbd, Frigate, …)
                    ▲
                    │  Dashledge adds the saved credential,
                    │  only on that server's address
   ┌────────────────┴────────────────┐
   │ Dashledge (Rust)                │
   │  • polls your declared routes   │  or  ┌─────────────────────────┐
   │  • runs your actions            │◄────►│ connector.js (sandboxed)│
   │  • fetches declared images      │      │ fetch · WebSocket · emit│
   │  • relays declared streams      │      └─────────────────────────┘
   └────────────────┬────────────────┘
                    │  message bridge (window.Dashledge)
                    ▼
   ┌─────────────────────────────────┐
   │ your view (sandboxed iframe)    │
   │ index.html · view.js · style.css│
   └─────────────────────────────────┘
```

The user installs your package, adds a **connection** (the server's address and its API key, password or token), and places the widget on a page. Three rules shape everything you write:

1. **Your view is sandboxed.** It can't use `fetch`, storage or nested frames, and it can't reach Dashledge's settings or other widgets. Everything comes through `window.Dashledge`.
2. **Your code never sees the credential.** Dashledge stores it encrypted, with the key in the system's credential store (the macOS Keychain, Windows Credential Manager or the Linux Secret Service), and adds it to requests for that connection only. You declare *how* the server expects it, such as `X-Api-Key`, `?apikey=`, Basic or a sign-in form.
3. **The manifest is the contract.** Unknown fields are refused, and every capability, host, route and command must be declared. The install sheet shows the user what you declared before they confirm.

## Set up

1. Install Dashledge from the [releases page](https://github.com/dgruhin-hrizn/dashledge/releases/latest). It runs on Apple Silicon Macs, and you don't need a XENEON EDGE to develop: **Show Window Preview** opens the dashboard in a resizable window.
2. Open **Studio** and choose **Download example**. You get a ZIP of a working package. Unzip it somewhere you keep code. Studio is in Settings' version menu at the top right, which reads “Version” and the number, and **Widgets → Build a widget** opens it too.
3. Optional: if you write TypeScript, add `/// <reference path="./dashledge.d.ts" />` at the top of your files and compile them to `.js`. Dashledge runs only JavaScript.

## Your first plugin in ten minutes

The example is a weather widget with a connector that reads Open-Meteo.

1. Open `widget.json` and change the `id` to your own, for example `plugin.my-weather`, and the `title`. The `id` is your widget's identity: placements and saved connections follow it, so choose it before you place the widget.
2. In **Studio**, choose **Load unpacked package** and pick the folder. Dashledge checks it as if you'd installed it, then runs it straight from that folder. If it refuses the folder, Studio says why under it. **Remove** next to the folder stops loading it and leaves your files on disk.
3. In **Pages & layouts**, add a page and choose **Add widget**, then your widget. Watch it on the live page there or in the window preview. When you change `widget.json` later, choose **Reload** on the widget's page in **Widgets**. Other files reload by themselves.
4. In `connector.js`, change `PLACE` to your city and save. The connector restarts and the view updates.
5. Add `console.log('reading', reading)` before `dashledge.emit(...)` and save. Open the widget's page in **Widgets**. **Connector log** shows the last 50 lines and any error that stopped the connector.
6. In `view.js` and `style.css`, change what's shown. Open views reload when you save.

That loop is all of development: edit, save, look. When you're happy, [package it](#package-install-update-and-share).

## Choose how your widget gets data

| You need | Use | Package code that runs outside the view |
| --- | --- | --- |
| JSON from a server on a timer, plus a few buttons that POST | **Declarative**: `data` routes and `actions` | None |
| To combine several calls, keep state, page through results, use a WebSocket, sign in to a service and call it, or run long operations | **Connector**: `connector.js` | Your connector, sandboxed |
| Nothing from a network, such as a clock or a calculator | **View only**: omit `sources`, `data` and `connector` | None |

Start declarative when you can. Users trust it more, and there's less to break. Move to a connector when the declarative routes can't express what you need.

## Walkthrough: a download queue with posters

This builds a declarative widget for a Radarr server: the download queue with each movie's poster. Radarr wants its API key in an `X-Api-Key` header.

**1. The manifest.** Create a folder with this `widget.json`, plus an `icon.svg` (any square SVG or PNG up to 256 KiB):

```json
{
  "apiVersion": 2,
  "id": "plugin.radarr-queue",
  "title": "Radarr queue",
  "description": "Movies downloading now, with posters.",
  "version": "1.0.0",
  "category": "Music & media",
  "icon": "icon.svg",
  "view": {"entry": "index.html", "viewport": "native", "theme": true},
  "sources": {
    "min": 1, "max": 1,
    "auth": {"header": "X-Api-Key"},
    "test": ["api/v3/system/status"],
    "setup": {
      "intro": "Shows the movies Radarr is downloading now.",
      "steps": ["Copy the address you open Radarr at.", "In Radarr, open Settings → General and copy the API key."],
      "address": {"label": "Radarr URL", "placeholder": "http://radarr.local:7878/"},
      "credential": {"label": "API key"}
    }
  },
  "displayName": {"serverField": "status.value.instanceName"},
  "data": [
    {"id": "status", "path": "api/v3/system/status", "every": 300},
    {"id": "queue", "path": "api/v3/queue?includeMovie=true&pageSize=20", "every": 5}
  ],
  "permissions": ["images", "ui"],
  "images": ["api/v3/mediacover/*/*.jpg"]
}
```

What each part does:

- **`sources`** asks the user for one connection. **Test** reads `api/v3/system/status` with the key, so the user knows the address and key work before they leave the form.
- **`setup`** is what the connection form tells the user: what connecting gives them, where to find the address and the key, and your field labels. See [Tell the user how to connect](#tell-the-user-how-to-connect).
- **`auth: {"header": "X-Api-Key"}`** tells Dashledge how to send the key. See [Connecting to real servers](#connecting-to-real-servers) for the other forms.
- **`data`** polls two routes, relative to the address the user typed, every 300 and 5 seconds.
- **`displayName.serverField`** points at the server's own name inside your data. Dashledge shows the name the user gave the connection, else this field, else the host.
- **`images`** lets the view load posters from routes that match the pattern. `*` matches within one path segment.
- **`ui`** links Dashledge's stylesheet, with its `dl-*` classes and tokens.
- **`category`** groups the widget in the Plugin Directory, Widgets and the Pages & layouts library. Use one of Dashledge's (Music & media, Productivity, Clocks, Finance, System, Servers & storage, AI & development) to sit beside related widgets. On the Mac that group is named `Mac system`, so use `Mac system` to sit beside the system widgets: on Windows and Linux, Dashledge files it under their `System` group. A widget whose category is `System` joins that group on Windows and Linux only; on the Mac it makes its own group. A new name makes its own group. Without one, the widget goes under Installed packages.
- Optional **`minAppVersion`**, **`platforms`**, **`homepage`** and **`license`** describe the package on the install sheet; see the [manifest reference](example/README.md#widgetjson).

**2. The view.** `index.html`:

```html
<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><link rel="stylesheet" href="style.css"><script defer src="view.js"></script></head>
<body class="dl-surface">
  <header><h1 id="server">Radarr</h1><p class="dl-caption" id="summary">Loading…</p></header>
  <ul class="dl-list" id="queue"></ul>
</body>
</html>
```

`view.js`:

```js
const list = document.getElementById('queue');
const summary = document.getElementById('summary');

Dashledge.onData(({data}) => {
  // Each declarative route arrives as data.<id>: {value, at} or {error, at}.
  const status = data.status?.value;
  document.getElementById('server').textContent = Dashledge.displayName(status?.instanceName);

  const queue = data.queue;
  if (!queue) return;                                    // the first poll hasn't come back yet
  if (queue.error) { summary.textContent = 'Radarr unavailable · ' + queue.error; return; }
  const records = queue.value.records || [];
  summary.textContent = records.length ? records.length + ' downloading' : 'Nothing downloading';

  list.replaceChildren(...records.map(item => {
    const row = document.createElement('li');
    row.className = 'dl-row';
    const poster = document.createElement('img');
    poster.alt = '';
    poster.width = 60; poster.height = 90;              // reserve the space even if artwork is missing
    Dashledge.image(`api/v3/mediacover/${item.movieId}/poster-250.jpg`).then(url => poster.src = url, () => {});
    const title = document.createElement('span');
    title.textContent = item.movie?.title || item.title;  // always textContent, never innerHTML, for server data
    const left = document.createElement('span');
    left.className = 'dl-caption';
    left.textContent = item.timeleft || item.status;
    row.append(poster, title, left);
    return row;
  }));
});
```

**3. Try it.** Load the folder with **Load unpacked package**. Open the widget in **Widgets**, choose **Add connection**, enter your Radarr URL and API key, and select **Test**. Add the widget to a page and pick that connection.

That's a complete plugin. No package code runs outside the view, and the API key never reaches your files.

## When you need a connector

A connector is `connector.js`, run in its own JavaScript context with no files, processes or modules. It reaches only the connection's address and the extra `hosts` you declare (up to 48 origins), and Dashledge adds the credential to requests for the connection. It sends data to the view with `dashledge.emit(data)`.

**A connector replaces `data` polls.** When the manifest has a `connector`, Dashledge doesn't poll `data` routes, so the connector fetches everything itself. The view then receives exactly what you emit: `data.queue` below, not `data.queue.value`. `actions`, `images` and `streams` keep working beside a connector.

To turn the walkthrough's widget into a connector widget, remove `data` from the manifest and add:

```json
"connector": {"entry": "connector.js", "hosts": ["https://api.themoviedb.org"], "storage": 65536, "commands": ["search"]}
```

A command that changes what the server does, such as stopping a container, also goes in `connector.touchCommands`. Dashledge runs it only while the widget is on screen, right after a tap in it or with keyboard focus. See [Commands to your connector](example/README.md#commands-to-your-connector).

```js
// connector.js: Radarr queue plus today's calendar, one emit for the view.
const base = dashledge.connection.address;      // the resolved address, ending in "/"

async function refresh() {
  try {
    const [queue, calendar] = await Promise.all([
      fetch(base + 'api/v3/queue?includeMovie=true').then(r => r.json()),
      fetch(base + 'api/v3/calendar?start=' + new Date().toISOString().slice(0, 10)).then(r => r.json()),
    ]);
    dashledge.emit({queue: queue.records, calendar});
  } catch (error) {
    dashledge.emit({error: String(error.message || error)});
  }
}
refresh();
setInterval(refresh, 10_000);

// The view calls Dashledge.command('search', {movieId: 12}).
dashledge.onCommand('search', async ({movieId}) => {
  const r = await fetch(base + 'api/v3/command', {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({name: 'MoviesSearch', movieIds: [movieId]}),
  });
  return {ok: r.ok};
});
```

Things to know:

- **`dashledge.connection.address` is the resolved base and ends in `/`.** Append relative paths such as `'api/v3/queue'`, not `'/api/v3/queue'`.
- **Synchronous work has a 2-second watchdog.** A connector that blocks longer is stopped, and the view gets the error. Awaiting a request doesn't count.
- **A connector has 128 MiB of memory.** Past that, the work in progress fails with "The connector used too much memory", and the connector carries on. Keep large replies trimmed to what the view needs.
- **Connectors run in QuickJS, a small standard JavaScript engine (ES2023), as classic scripts.** It has no `Intl`, and `toLocaleString` doesn't format for a locale: format numbers and dates in the view. `localeCompare` sorts by letter, then accent, then case, and ignores locale and options. `Date.parse` reads ISO 8601 and the usual HTTP date forms.
- **Requests time out after 15 seconds.** Pass `{timeout: 600}` (seconds, at most 600) for slow operations such as loading a model.
- **Redirects aren't followed. Responses are capped at 8 MiB, request bodies and `emit()` data at 1 MiB.**
- **`r.arrayBuffer()` reads binary bodies**, and `WebSocket` sends and receives `ArrayBuffer`s.
- **`dashledge.storage` keeps up to your declared `storage` bytes** (1 MiB at most) across restarts. Use it to show the last good reading after a restart.
- **A connector serves every placement on the same connection**, so per-placement settings reach only the view. Filter in the view.

The full list is in [The connector API](example/README.md#the-connector-api), [Commands to your connector](example/README.md#commands-to-your-connector) and [Several connections](example/README.md#several-connections).

## Connecting to real servers

Set `sources.auth` to how the server expects its credential:

| Server expects | `auth` | Examples |
| --- | --- | --- |
| `Authorization: Bearer <token>` | `"bearer"` | Home Assistant, Unraid |
| A custom header | `{"header": "X-Api-Key"}` | Radarr, Sonarr, Prowlarr, Lidarr |
| A header with a format | `{"header": "Authorization", "format": "MediaBrowser Token=\"{key}\""}` | Jellyfin |
| A key in the URL | `{"query": "apikey"}` | SABnzbd |
| Basic auth | `"basic"` | NZBGet |
| A sign-in form, then a cookie | `{"login": {"path": "api/v2/auth/login", "fields": {"username": "{user}", "password": "{key}"}, "session": "cookie"}}` | qBittorrent, Frigate on port 8971 |
| A sign-in form, then a token | `{"login": {…, "body": "json", "session": {"token": "/access", "format": "Bearer {token}"}}}` | Dispatcharr |
| Nothing | `"none"` | A server on your LAN without auth, public APIs |
| An SNMP v2c community | `"snmp-community"`, with `"protocol": "snmp"` | Switches, routers, UPSes, printers |
| An SNMPv3 user | `"snmp-usm"`, with `"protocol": "snmp"` | The same devices with SNMPv3 on |
| A Lutron bridge's LEAP pairing | `"lutron-leap"` | Lutron Caseta, RA3. Needs a connector, which talks to the bridge with `dashledge.leap()` |

**SNMP devices.** Network gear speaks SNMP over UDP, not HTTP. Set `"protocol": "snmp"` in `sources` and use one of the two SNMP auths, typically as two `types` so the user picks the version:

```json
"sources": {"min": 1, "max": 4, "protocol": "snmp", "auth": "snmp-community",
  "types": [{"id": "v2c", "label": "SNMP v2c"}, {"id": "v3", "label": "SNMP v3", "auth": "snmp-usm"}]},
"snmp": {"oids": ["1.3.6.1.2.1.1", "1.3.6.1.2.1.31.1.1"]},
"connector": {"entry": "connector.js"},
"permissions": ["snmp"]
```

- Dashledge speaks SNMP v2c and v3, not SNMPv1, which has no GetBulk or 64-bit counters. Nearly every device that has v1 also has v2c.
- The address is `host` or `host:port` (port 161 by default). The form asks for the community for `snmp-community`. For `snmp-usm` it asks for the username, security level, authentication and privacy protocols, and both passphrases. `setup.privacy` sets the privacy field's texts.
- `snmp.oids` lists the dotted OID subtrees your connector may read, each at least six arcs long (`1.3.6.1.2.1` is the broadest). Dashledge refuses any other OID and never sends a SET. The install sheet lists the subtrees, and an update that adds one asks the user again.
- Your connector reads the device; Dashledge adds the community or the SNMPv3 keys and hands back only the values. `data`, `actions`, `streams`, and `images` or `media` under the connection are HTTP, so an SNMP widget doesn't declare them.
- Test reads the device's system group. Leave out `test` routes, and set `displayName.serverField` to the field your connector emits sysName in.

<a id="devices-found-on-the-network"></a>**Devices found on the network.** Some products are a household of devices rather than one server, such as Sonos speakers, and each device answers only for itself at its own address, which the router may change. Instead of `sources`, such a widget declares `discover`, and the user adds nothing:

```json
"discover": {"bonjour": "_sonos._tcp", "port": 1400, "schemes": ["http", "ws"], "household": "hhid"},
"connector": {"entry": "connector.js"}
```

- Dashledge browses Bonjour for the service and resolves each device's address itself. Only private and link-local addresses count, never one a TXT record or a device's reply names.
- Your connector reads the list with `dashledge.devices()` and hears changes with `dashledge.onDevices()`. It may reach `http://${device.host}:${port}/` and `ws://${device.host}:${port}/` with the declared schemes and port, and nothing else on the network. Discovered devices have no saved CA, so TLS isn't offered.
- `household` names a TXT key that groups devices into systems; each device carries its value. With more than one system on the network, offer the user a choice with a `dynamic` setting.
- No credential ever goes to a device. A widget that discovers declares no `sources`, `data`, `actions` or `streams`. Relative `images` routes are fetched from the devices it found, taking turns, so a page of pictures doesn't wait on one device; each picture is cached by its path, whichever device served it.
- The service type must be one Dashledge lists (`_sonos._tcp` today), because macOS lets an app browse only the types in its `NSBonjourServices`. Other systems use the same list. Ask for a new one in an issue.
- The install sheet names the devices and the port, and Settings → Connections lists what was found under **On this network**.

<a id="music-services"></a>**Music services.** A widget for a music system can search the user's music services, such as Spotify, through the protocol Sonos uses for them (SMAPI). It declares each service with the `music.services` permission:

```json
"permissions": ["music.services"],
"musicServices": [{"id": 12, "name": "Spotify", "endpoint": "https://spotify-v5.ws.sonos.com/smapi", "link": "appLink"}],
"connector": {"entry": "connector.js"}
```

- `id` is the service's Sonos ID, `endpoint` its SMAPI URL and `link` how the user signs in (`appLink` or `deviceLink`), all as the speaker's `MusicServices#ListAvailableServices` lists them. Up to 8 services. An endpoint is https on a public host name, with no port, query or user name.
- The view starts the sign-in with `Dashledge.musicService.link()` from a tap, and the user finishes it on the service's own page in the browser. Dashledge keeps the sign-in, and neither the view nor the connector ever sees it.
- The connector searches with `dashledge.musicService()`, which sends only reads: no rating, adding or deleting, and no stream URLs.
- The install sheet names each service, and an update that adds one waits for approval. Settings → Connections lists each sign-in with Disconnect, and uninstalling the widget forgets them.

Every request Dashledge makes to a connection names it as `User-Agent: Dashledge/<version>`, such as `Dashledge/0.12.1`. Some servers refuse requests without one: CrowdSec's Local API refuses a machine's sign-in. A connector may send its own `User-Agent` instead.

For sign-in forms, Dashledge signs in when it first needs to and keeps the session in memory. If the server answers 401 or 403 later, it signs in once more. Test always signs in fresh. The connection form asks for a username on its own when the auth sends one: `basic`, or `{user}` in a header format or sign-in form.

<a id="tell-the-user-how-to-connect"></a>**Tell the user how to connect.** The connection form shows only what your auth uses: no credential field for `"none"`, a username only when the auth sends one. `sources.setup` writes the rest:

```json
"setup": {
  "intro": "Shows your upcoming episodes and Sonarr's queue.",
  "steps": [
    "Copy the address you open Sonarr at, such as http://sonarr.local:8989/.",
    "In Sonarr, open Settings → General and copy the API key under Security."
  ],
  "link": {"label": "Sonarr's settings guide", "url": "https://wiki.servarr.com/sonarr/settings"},
  "address": {"label": "Sonarr URL", "placeholder": "http://sonarr.local:8989/"},
  "credential": {"label": "API key", "hint": "32 letters and digits."}
}
```

- `intro` sits at the top of the form: one or two sentences on what connecting gives the user.
- `steps` are numbered: where to find the address and the credential, in the product's own words for its menus. Up to 6.
- `link` opens one https page in the browser, such as the product's guide to API keys. The form shows its label and host.
- `address`, `username` and `credential` each take a `label`, a `placeholder` and a `hint`, a line under the field. A credential is required for a new connection unless you add `"optional": true`.
- `name` takes the same texts, or `false` to leave the connection's name out of the form. The name is optional either way: left blank, Dashledge shows the server's own name (`displayName.serverField`) or the address's host.
- `commands` shows up to 4 blocks the user copies to set the server side up, such as a `docker run` line or a compose file. Each block is `{"label", "text", "note"}`: a label of up to 60 characters, the full text of up to 4,000 characters, which keeps its line breaks and tabs, and an optional one-line note under it. The form shows the text in a box that scrolls sideways, with a **Copy** button, and names your widget's tier (Dashledge, Community, Unverified or Unpacked) above the blocks. Dashledge never runs a command. `{thisMac}` in `text` becomes this computer's private IPv4 addresses (10/8, 172.16/12, 192.168/16 and Tailscale's 100.64/10) as comma-separated /32s, such as `192.168.1.96/32,192.168.1.115/32`, so a socket proxy or firewall can let only this computer in. When Dashledge finds none, the block shows `THIS-MAC-ADDRESS/32` and says so. Any other `{name}` in `text` is refused, so a typo fails at check time; `$$`, `${VAR}` and `{{.Names}}` are kept as written. A type's `commands` replace the widget's. Labels must differ, and no field may hold a control character other than a line break or tab in `text`, or an invisible or direction-changing character such as a zero-width space or a bidi override, so what the user reads is what they paste. `commands` needs Dashledge 0.30.0.

```json
"commands": [
  {"label": "Docker Desktop", "text": "docker run -d --name socket-proxy -e ALLOWED_IPS={thisMac} -p 2375:2375 proxy-image", "note": "Run it once on each Docker host."},
  {"label": "Compose file", "text": "services:\n  socket-proxy:\n    image: proxy-image\n    environment:\n      - ALLOWED_IPS={thisMac}\n"}
]
```

- `pairingCode`: `"dashledge-helper"` adds a **Pairing code** field above the address, for a widget that reads [Dashledge Host Helper](#read-a-machine-with-host-helper). Only for `"auth": "bearer"`. `pairingCode` needs Dashledge 0.44.0.

Everything is plain text. `setup` needs Dashledge 0.10.0, so set `minAppVersion` to at least `0.10.0`. The older `addressLabel`, `addressPlaceholder`, `credentialLabel` and `usernameLabel` still work, but not beside the same text in `setup`. Run `dashledge-package check` on your ZIP to see the form each connection type gets in `connectionForms`.

**Self-signed certificates.** Dashledge accepts an `https://` server only when it trusts the server's certificate. For a server with a self-signed certificate or one from a private CA, such as Frigate on port 8971 or Proxmox, the connection form shows a **CA certificate** field beside the credential. It appears when the address starts with `https://` and the auth isn't `"none"`. The user pastes the PEM text or chooses a `.pem`/`.crt` file of up to 64 KiB. Dashledge keeps it with that connection's credential, encrypted, and trusts it for every request to the connection's address: Test, `data`, `actions`, connector `fetch` and WebSockets, `images` and `streams`. Other hosts still use the system's trusted roots. Your package declares nothing for this. In `sources.setup`, tell users where to find their server's certificate and that they can use this field. Dashledge 0.10.0 and earlier offer the field only for Proxmox, so there the server needs a certificate this Mac trusts, such as one set to **Always Trust** in Keychain Access.

**Choose Test routes that prove the credential.** Test reads each route with `Accept: application/json`, and passes when every route answers 2xx with JSON. A server that picks its format from that header, such as Plex, answers JSON. Pick a route the server refuses without a valid credential, and one that replies in JSON. SABnzbd answers `mode=version` without checking the key, so use `mode=queue`. qBittorrent's `app/version` replies in plain text, so use `transfer/info`.

**One widget for several products.** A download-client widget can serve SABnzbd, NZBGet and qBittorrent. Declare `sources.types`, each with its own `auth`, `test` and `setup`. The connection form asks which product it is and switches its instructions and fields with the choice. A type's `setup` replaces the widget's one text at a time, so shared texts such as the `intro` go on `sources.setup`. Your code branches on `dashledge.connection.type` (connector) or `Dashledge.connectionType()` (view):

```json
"sources": {"min": 1, "max": 1, "auth": "none", "setup": {"intro": "Shows what your download clients are doing."}, "types": [
  {"id": "sabnzbd", "label": "SABnzbd", "auth": {"query": "apikey"}, "test": ["api?mode=queue&output=json&limit=1"],
   "setup": {"steps": ["In SABnzbd, open Config → General and copy the API key."], "credential": {"label": "API key"}}},
  {"id": "nzbget", "label": "NZBGet", "auth": "basic", "test": ["jsonrpc/version"],
   "setup": {"steps": ["Use the username and password you sign in to NZBGet with."]}},
  {"id": "qbittorrent", "label": "qBittorrent", "test": ["api/v2/transfer/info"],
   "auth": {"login": {"path": "api/v2/auth/login", "fields": {"username": "{user}", "password": "{key}"}, "session": "cookie"}}}
]}
```

**Several servers in one placement.** With `"max": 4`, a placement holds up to four connections, such as Radarr and Sonarr behind one reverse proxy. A connector sees them all in `dashledge.connections`, and each request carries the credential of the connection whose address it falls under. See [Several connections](example/README.md#several-connections).
## Read a machine with Host Helper

[Dashledge Host Helper](https://github.com/dgruhin-hrizn/dashledge-helper) is a small read-only service for a Mac, Windows or Linux machine. It answers on port 7820 over HTTPS with the machine's CPU, memory, disks and network, behind a bearer token and its own CA certificate. Build a widget for a machine on it rather than asking users to run an exporter. The helper's API, its fields, units and limits, are in its `docs/api.md`, with recorded replies from real machines in `docs/recorded/` for your tests.

```json
"minAppVersion": "0.44.0",
"sources": {
  "min": 1, "max": 1, "auth": "bearer", "test": ["v1/system"],
  "setup": {
    "intro": "Shows a machine's CPU, memory, disks and network.",
    "steps": ["Install Host Helper on the machine and start its service.", "On the machine, run sudo dashledge-helper pair --name \"Dashledge\".", "Paste the pairing code it prints."],
    "pairingCode": "dashledge-helper"
  }
},
"displayName": {"serverField": "system.hostName"}
```

- **The pairing code.** `dashledge-helper pair` prints the address, a token and the CA certificate, and one line that holds all three, starting with `dlh1.`. With `"pairingCode": "dashledge-helper"`, the connection form takes that line and fills in the address, the token and the CA certificate; the user checks them and connects. Dashledge keeps the token and certificate as it does any other, and your widget sees neither. Without it, the user types the address and token and pastes the certificate. Dashledge 0.43 and earlier don't know `pairingCode` and refuse the manifest, so set `minAppVersion` to at least `0.44.0` when you add it.
- **Test with `v1/system`.** It needs the token, so Test checks the address, the certificate and the token at once. `v1/health` answers without one.
- **Check the API version first.** Read `v1/health` at start and refuse anything but `"apiVersion": 1`. Version 1 only grows: new fields may appear, none changes meaning.
- **Poll at the helper's pace.** It samples once a second and serves the latest sample, so reading `v1/live` faster only repeats it. It allows 20 requests a second per token.
- **Unknown is `null`.** A reading the machine can't give is `null`, never left out, so tell unavailable from zero.

Connections lists every machine paired with a widget that sets `pairingCode` under **Host Helper**, with **Get Host Helper** and **Add a machine**.

## Artwork and live video

**Images.** Add `"images"` to `permissions` and list route patterns in `images`. `Dashledge.image(path)` resolves with a `blob:` URL for an `<img>`. Dashledge fetches the image with the connection's credential and accepts only JPEG, PNG, GIF or WebP. It caches images for 10 minutes; pass `{fresh: true}` for camera snapshots. Full URLs on a declared connector host work too, such as `https://image.tmdb.org/t/p/*/*`. When a server serves images only through its API, pin the query pairs that pick the image command, such as `api/v2?cmd=pms_image_proxy`: the view then can't use the image grant to call any other command. A request's query may be up to 1,024 characters of letters, digits and `- _ . ~ = & , : % +`. Escape anything else, such as `(` as `%28`.

**Video clips.** Add `"media"` to `permissions` and declare the clip routes in `media`, written like `images` patterns. `Dashledge.media.open(path)` downloads an MP4, WebM or audio file once and resolves with a `url` a `<video>` plays and seeks from this computer. Copy [`example/samples/clip-player.js`](example/samples/clip-player.js) for touch-sized controls and the muted fallback. HLS playlists aren't played: ask the server for its MP4.

**Audiobooks and podcasts.** Add `"audio"` to `permissions` and declare where the audio files live in `media`. `Dashledge.audio.play({tracks, position, key, meta})` hands Dashledge a book's tracks, each a path with its length in seconds, and Dashledge plays them itself: it streams them in byte ranges (nothing is downloaded whole), keeps playing when the user changes pages, and shows the book in macOS Now Playing. The view controls it with `pause`, `resume`, `seek`, `skip`, `rate` and `sleep`, and hears it with `onState`; your connector hears it with `dashledge.onAudio`, every 15 seconds while it plays, to save the listener's progress.

**Links to the browser.** Add `"links"` to `permissions` and list the sites in `links`: https origins such as `"https://github.com"`, `"https://*.atlassian.net"` for a site each user names, or `"connection"` for the placement's own server. Call `Dashledge.openLink(url)` from a tap handler to open a page, such as a pull request or the server's admin page, in the user's browser. It works only on screen, once per tap.

**Live video and other streams.** Add `"stream"` to `permissions` and declare WebSocket routes in `streams`. `Dashledge.stream.open(id, params)` opens one on the connection. Text frames arrive as strings and binary frames as `ArrayBuffer`s, and each placement keeps at most four streams open (sixteen across a widget's placements). Past either limit `open()` rejects with an `Error` whose message starts with `Stream limit:`, so a view can fall back to snapshots. For Frigate and other go2rtc cameras, copy [`example/samples/mse-player.js`](example/samples/mse-player.js) into your view and call `playLive(video, 'live', {camera: 'front_door'})`. It plays fragmented MP4 through Media Source Extensions.

**Live TV and other HTTP media.** A server that sends live video as one long HTTP reply, such as an IPTV proxy's `…/stream/<channel>`, uses a stream with `"transport": "http"`. Dashledge makes the GET with the connection's credential and hands the body to the view in ArrayBuffers as it arrives. `onopen` reports the reply's `status` and `contentType`. Append `video/mp4` (fragmented MP4) to a `MediaSource` attached with `video.srcObject`; convert `video/mp2t` (MPEG-TS) to fragmented MP4 in the view first. Only audio and video replies are relayed, redirects aren't followed, and a refused stream's `onerror` carries the `status`, such as 429 when the server's stream limit is reached.

> **Important:** in the sandboxed view, attach a `MediaSource` with `video.srcObject = mediaSource`. A `blob:` media URL doesn't play there on the Mac. Where `srcObject` throws (Chromium, so Windows), set `video.src = URL.createObjectURL(mediaSource)` instead. The sample attaches with `srcObject`.

**Web pages.** Add `"webview"` to `permissions` and name the `text` setting that holds the address in `"webview": {"address": "address"}`. `Dashledge.webview.show({insets, zoom})` lays the page the user typed over your view on the Edge, on macOS and Windows. Your view never sees the address or the page. It gets the host and whether the page is showing. See [Web pages](example/README.md#web-pages).

See [Capabilities](example/README.md#capabilities) and [Live camera video (Frigate)](example/README.md#live-camera-video-frigate).

## Designing for the Edge

The XENEON EDGE is a 2560 × 720 touch display at arm's length. Widgets that feel native follow these rules:

- **Decide what's noticed first,** such as the current reading, the playing track or the camera, and give it the strongest emphasis. Put settings and history behind a secondary view.
- **Render at the real size.** Use `"viewport": "native"` and size with `clamp()`, viewport units or `calc(Npx * var(--px-scale, 1))`. The same widget must also read well in a narrow tile on a split page. Stack panes or drop secondary details before you shrink the primary text.
- **Make targets fingertip-sized:** at least 44 × 44 CSS pixels, with the glyph centered. Label icon buttons for accessibility, and show pressed and focus states.
- **Keep live numbers steady.** Use tabular digits and reserve space for the unit and precision, so a changing value doesn't shift its neighbors. Tell apart *zero*, *idle* and *unavailable*.
- **Keep animation cheap for Dashledge's WebKit.** Don't put a CSS gradient (a background, `mask-image` or `border-image`) on or behind anything that changes every frame, such as an animated canvas, a ticking clock or a line being typed. On a canvas, don't call `createLinearGradient`, `createRadialGradient` or set `shadowBlur` in your frame loop. Inside Dashledge every gradient paint builds a new color converter in WebKit's GPU process: a full-screen CSS scanline overlay over a canvas once held a war-board view to about one frame a second. Draw gradients, glows and overlays once into an off-screen canvas, `drawImage` it each frame, and give live text a solid background. A browser won't show the problem; check with `scripts/wk-probe.swift` (see [docs/widget-packages.md](../docs/widget-packages.md#rendering-performance)).
- **Make every state actionable.** Show loading, empty and failure differently. Say what's wrong ("Radarr unavailable · HTTP 401") and keep the last good data on screen with its age.
- **Preserve the source's identity.** Use posters, avatars and service colors, and reserve the artwork's space when it's missing.
- **Follow the user's colors:** set `"view": {"theme": true}` and use `var(--text)` and `var(--accent)`, or `state.theme`. Each placement can then have its own colors. If your view shows only one of them, list it instead, such as `"theme": ["accent"]`, so Pages & layouts doesn't offer a picker that changes nothing. A list needs Dashledge 0.24.0, so set `minAppVersion` to at least `0.24.0`.
- **Follow the user's theme:** the UI kit does it for you. In your own CSS, name your shade as the fallback: `background: var(--theme-bg, #0b1019)`, and likewise `--theme-surface`, `--theme-line`, `--theme-track`, `--theme-radius` and `--theme-font`. The standard look and older apps set none of them, so your shades stay. To keep a fixed look in every theme, use plain colors.
- **Your view may also run on the desktop.** On the Mac, Windows and Linux, a user can pin a page, or just your widget, to their desktop. Nothing changes for your code, but there a click, not an Edge touch, is what lets a view open a sheet or link, and a covered window counts as hidden. Don't rely on timers while hidden: catch up when the page shows again.
- **Your view pauses while its page isn't showing,** unless the user keeps it running. It then works like a browser's background tab: `document.hidden` is `true`, `requestAnimationFrame` and CSS animations wait, and timers run at most once a second. Data, metrics and stream messages keep arriving, so a history has no gaps. Work out elapsed time from the clock, not from counted ticks, stop sound on `visibilitychange`, and refresh there when the page shows again.
- **Touch just works.** Use ordinary buttons, links and scrolling containers. Dashledge replays touches from the Edge as pointer events, and a sideways swipe turns the page unless something under the finger scrolls sideways. A swipe up from the bottom middle of the display opens the page selector, so don't put drag controls in that strip. Build sliders on `<input type=range data-edge-range>`: touches replay without `pointermove`, so a pointer-drag slider won't follow the finger. A sideways drag on one never turns the page, and inside a vertical list a vertical drag on it scrolls the list. On Windows, where touches arrive as the system's own, the SDK turns off the browser's touch panning in the view and scrolls for the finger itself, so `touch-action` in your CSS has no effect.
- **For text entry, ask for the `keyboard` permission** and call `Dashledge.keyboard.open()`. It opens the shared touch keyboard, which also accepts typing. For search-as-you-type, pass `suggest(text)` and return rows; Dashledge shows them as touch rows beside the keys and tells you which one was tapped. Check `Dashledge.keyboard.suggestions` first, since older Dashledge releases don't have it.
- **Per-placement options** go in `settings` with the `settings` permission. Users edit them in Pages & layouts or from your own gear button with `Dashledge.settings.open()`.

Before you share a widget, try it full screen and in a small tile. Test a long real title, an empty result, a wrong API key, a stopped server, and a refresh while you're scrolled down a list.

## Package, install, update and share

**Package.** Zip the folder's contents so that `widget.json` is at the top level, or inside a single folder:

```sh
cd my-widget && zip -r ../my-widget.zip . -x '.*' '*/.*'
```

Packages are limited to 8 MiB, 4 MiB per file and 256 files. Allowed files are HTML, JS, CSS, JSON, images, fonts, text, license and TypeScript sources. Links and hidden files are refused, and so are two names that differ only in capitals (`App.js` and `app.js`), since a Mac's disk would keep only one. A file or folder name uses letters, digits, `-`, `_` and `.`, doesn't end in `.`, and isn't a name Windows reserves for a device, such as `nul.js`, `aux.css` or `com1.png`.

**Install.** Choose **Studio → Install packages…** and pick the ZIP, or several at once. The install sheet lists where the data comes from, the hosts, and every capability.

**Update.** Keep the same `id` and raise `version`. Installing over the old version keeps every placement. The sheet marks everything the new version may do that the old one couldn't, such as a new host, image route, stream, command, connection type, sign-in form or capability.

**Share.** A ZIP is the whole distribution. Attach it to a GitHub release of your repository, together with its source. Tell users which server versions you tested, and how to find the API key or account the widget needs. A ZIP installed this way shows as **Unverified** in Widgets. To reach people through **Settings → Plugin Directory** instead, publish it there.

## Publish to the Plugin Directory

The Plugin Directory lists plugins that passed the registry's checks and a maintainer's review. Its registry is [dashledge-plugins](https://github.com/dgruhin-hrizn/dashledge-plugins). The rules and the reviewers' checklist are in its [CONTRIBUTING.md](https://github.com/dgruhin-hrizn/dashledge-plugins/blob/main/CONTRIBUTING.md).

**Your plugin and Dashledge's own.** Plugins Dashledge builds itself have IDs under `plugin.dashledge.` and show as **by Dashledge** in the Plugin Directory. Only Dashledge maintainers can publish that namespace. Yours shows your GitHub login. Dashledge's plugins all use the `ui` kit, `view.theme` and the native viewport, and follow [Designing for the Edge](#designing-for-the-edge). Doing the same makes yours look at home next to them.

**Before you submit:**
- **ID:** use your namespace, `plugin.<your GitHub login>.<name>`, such as `plugin.alice.radarr-queue`.
- **Version:** give `widget.json` a version such as `1.0.0`. Each release raises it.
- **Source:** keep it in a public GitHub repository.
- **Optional fields:** add `homepage` and `license`. Add `minAppVersion` if you use something only newer Dashledge has, and `platforms` if the widget needs one system, such as the Mac.

**Submit from Dashledge:**
1. Load your folder with **Studio → Load unpacked package**, open its widget page and choose **Submit to Plugin Directory…**. Dashledge runs the registry's own checks and saves a ZIP. It then shows the listing file it will propose, `listings/<id>/<version>.json`.
2. Publish a release tagged `v<version>` in your repository and attach that ZIP.
3. Choose **Open GitHub**. GitHub fills in the listing, forks the registry and opens your pull request.

**Packing in CI.** To build release ZIPs in a workflow instead, build the CLI from the Dashledge repository and run `dashledge-package pack <folder> --out <name>-<version>.zip`. It keeps the same files Submit to Plugin Directory does, applies the same checks and makes the same bytes each time. It prints the id, version, sha256 and grants for your listing.

**What happens next.**
1. The pull request's check downloads your ZIP and verifies its sha256. It validates the package with the same Rust code the app runs and lists everything the plugin may do.
2. A maintainer reviews that list and your code. They look hardest at a connector that reads the user's server and also declares an outside host.
3. After the merge, the registry signs a new catalog. The plugin appears in the Plugin Directory within a few minutes.

**Updates.** Submit each version the same way.
- **Automatic:** people who installed your plugin from the Plugin Directory get an update on their own if it asks for nothing new.
- **Approval needed:** an update that adds a grant waits in **Needs your attention** until they approve it, with each new grant marked.
- **Can't change:** a published version is never edited.

**Pulled versions.** If a version turns out to be harmful or broken, maintainers pull it. Every copy of Dashledge turns it off at its next daily check and shows the reason on the widget. Publishing a fixed version turns the widget back on.

**Testing a catalog yourself.** If you build Dashledge from source, a development build (`npm run dev`) can use your own registry instead of the real one. Point `DASHLEDGE_REGISTRY` at its `v1/` folder and set `DASHLEDGE_REGISTRY_KEY` to your public key. The Dashledge repository's [`docs/widget-packages.md`](../docs/widget-packages.md#plugin-directory) shows how to build and sign one with `dashledge-package`. Released Dashledge always uses the real Plugin Directory.

## Troubleshooting

| You see | Why | Fix |
| --- | --- | --- |
| Install refuses with "unknown field" | A typo or a field that doesn't exist | Check the name against [widget.json](example/README.md#widgetjson) |
| "Installed packages can't run a collector" | `collector` is for widgets built into Dashledge | Use declarative routes or a connector |
| Test fails with HTTP 401 or 403 | Wrong key, or the wrong `auth` form | Check how the server expects the key. For sign-in forms, check `fields` |
| "… isn't a host this widget declared." | The connector reached a host outside the connection | Add the origin to `connector.hosts`, or fix the URL |
| A path is doubled (`//api`) or missing | You joined a path to `connection.address` with a leading `/` | The address ends in `/`, so append `'api/…'` |
| The connector log shows a stop after 2 seconds | Synchronous work blocked the connector | Break the work up, or move it to the view |
| The connector log says it used too much memory | The connector holds more than 128 MiB | Keep only the fields the view needs from each reply |
| "Response exceeds 8 MiB" | The route returns too much | Ask the server for a page, for example with `pageSize` |
| `Dashledge.image` rejects | The path doesn't match an `images` pattern, or the reply isn't JPEG, PNG, GIF or WebP | Check the pattern (`*` is one segment) and strip a leading `/` |
| Animation is smooth in a browser but crawls on the Edge, at a few frames a second or with pauses | A CSS gradient on or behind something that changes every frame, or a canvas gradient or `shadowBlur` made in the frame loop. Inside Dashledge, WebKit's GPU process rebuilds a color converter for each gradient paint, and the frames queue behind it | Draw the gradient, glow or overlay once into an off-screen canvas and `drawImage` it each frame; use solid backgrounds behind live text. Confirm with `scripts/wk-probe.swift` and by sampling WebKit's GPU process ([docs/widget-packages.md](../docs/widget-packages.md#rendering-performance)) |
| Video stays black | The `<video>` was cloned from a `<template>` (`template.content.firstElementChild.cloneNode(true)`), which leaves it without WebKit's video layer; or the view used a `blob:` URL on the Mac; or its own CSS still hides the `<video>` (an `opacity: 0` waiting on a `playing` event that never came) | Create it with `document.importNode(template.content.firstElementChild, true)` or `document.createElement('video')`. Use `video.srcObject = mediaSource`, or `samples/mse-player.js`. If `readyState` is 2 or more and `currentTime` advances, check the view's CSS and state. Show the `<video>` itself: a widget frame gets about 30 rendering updates a second, so frames drawn on a canvas play unevenly |
| Live video freezes after 10–20 seconds | The player trims the buffer on every append, and WebKit won't evict the group of pictures being played | Trim only behind the playhead, at most every few seconds, as `samples/mse-player.js` does |
| "Unknown widget command" in the view | The capability or command isn't declared | Add it to `permissions` or `connector.commands`, then **Reload** |
| "This works only after a tap in the widget" | The command is in `connector.touchCommands`, and the view sent it without a fresh tap or keyboard focus | Send it from the tap's handler, not from a timer or a refresh |
| Changes to `widget.json` don't show | Manifest changes need a reload | Choose **Reload** on the widget's page |

Found a bug in Dashledge itself, or need something the platform doesn't offer yet, such as a new auth form? Open an issue on [GitHub](https://github.com/dgruhin-hrizn/dashledge/issues) with the manifest you tried.
