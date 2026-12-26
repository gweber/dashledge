<h1 align="center">Campo-Deck</h1>

<p align="center"><strong>Your desk, on one long touchscreen.</strong><br>A touch dashboard for the CORSAIR XENEON EDGE on the Mac. Free and open source.</p>

<p align="center">
  <a href="#build-it">Build it</a> ·
  <a href="docs/guide.md">Guide</a> ·
  <a href="widgets/README.md">Write a widget</a> ·
  <a href="docs/architecture.md">Architecture</a> ·
  <a href="LICENSE">MIT license</a>
</p>

<p align="center"><img src="docs/screenshots/hero.jpg" width="100%" alt="A Campo-Deck page: lights by room, the Mac's processor with a heat map per core, and a pad of twelve keys"></p>

Campo-Deck fills the 14.5″, 2560 × 720 XENEON EDGE with pages you put together yourself. Dim the lights, mute your microphone, open an app or watch your Mac at work, and swipe to the next page. It reads the touch panel itself, so your finger works the EDGE while the mouse stays where it is.

- **Pages in any split.** Up to six sections, added on any side, dragged to the size you want.
- **One theme for everything.** Widgets follow it or bring their own colors. A second theme can take over at night.
- **Light that suits the hour.** The EDGE dims and turns warmer in the evening, at times you set, and switches off from the menu bar.
- **Devices found, not typed in.** Campo-Deck looks for devices on your network, pairs with them and from then on trusts only that device's own certificate.
- **Widgets that can use the Mac.** Keys, focus, sensors and the sound mixer are part of the app. No helper program to install.
- **Widgets stay in their box.** Each one runs in a sandbox. Passwords and keys stay in an encrypted vault that no widget can read.

<sub>Every picture here is the app itself with made-up data.</sub>

## Take a look

**Philips Hue.** Every room with its own color, switch, brightness and scenes. It talks straight to the bridge on your network.

<img src="docs/screenshots/hue.jpg" width="100%" alt="Six rooms with their color, brightness slider, switch and scenes">

**Mixer and keys.** A large mute button for the microphone, a fader for each app that plays sound, and a pad that opens apps, links and folders or runs shortcuts.

<img src="docs/screenshots/desk.jpg" width="100%" alt="A mixer with a microphone button and faders per app, beside a pad of twelve keys">

**Your AI allowance and your own models.** How much of a plan is used and whether the pace fits, beside the speed of the model servers at home.

<img src="docs/screenshots/models.jpg" width="100%" alt="Weekly allowance dials for two AI plans beside token throughput of two model servers">

**The Mac at work.** Processor, graphics, memory, disk and network, in three looks.

<img src="docs/screenshots/system.jpg" width="100%" alt="Family look: heat map per core, graphics ring, memory, disk volumes and network bars">

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/system-orbit.jpg" alt="Orbit look: each reading as a ring"><br><b>Orbit</b></td>
    <td width="50%"><img src="docs/screenshots/system-console.jpg" alt="Console look: green monospace telemetry"><br><b>Console</b></td>
  </tr>
</table>

**Reminders.** By list, with what's next on the left. Tap the ring and it's done.

<img src="docs/screenshots/reminders.jpg" width="100%" alt="Reminders in three lists with a dial of what is left today">

**Themes.** Eight of them, for the whole deck or for a single widget.

<img src="docs/screenshots/themes.jpg" width="100%" alt="The same page in the themes Midnight, Ember, Forest, Synthwave, Arctic and Terminal">

**Settings.** The page you're editing is live. Drag widgets onto it, split a section, pick a connection.

<p align="center"><img src="docs/screenshots/settings.jpg" width="90%" alt="Settings with a live model of the EDGE, the options of a section and the widget tray"></p>

## Widgets

**In the app:** Apple Music, Spotify, Apple Photos, Mail & Calendar, Reminders, AI Plan Monitor, clocks, a focus timer, a scratchpad, your own JSON endpoint, and the Mac's processor, graphics, memory, disk, network, power and temperature.

**As packages:** Philips Hue, the mixer, the key pad and the model servers shown above. They're separate ZIP files and not published here yet. A package installs in Settings under **Widgets → Install packages…**, several at once if you like.

Packages written for [Dashledge](https://github.com/dgruhin-hrizn/dashledge) run too, and its Plugin Directory is built in.

## What you need

- A Mac with Apple silicon.
- A CORSAIR XENEON EDGE, connected with one USB-C cable that carries video, or with HDMI plus USB-C for touch. Another USB touch monitor can stand in, and **Show Window Preview** works without any.

The code also has builds for Windows and Linux. Campo-Deck is only built and tried on the Mac.

## Build it

There's no ready-made download yet. You need Xcode with its command line tools, Rust, and an official standalone Node 24 or later.

```sh
git clone https://github.com/gweber/campo-deck
cd campo-deck
npm ci
npm run dev
```

`scripts/package-mac.sh --prepare-only` puts an unsigned `Campo-Deck.app` in `dist/`. Sign it with a certificate of your own before you use it for longer: macOS ties the permission for the touch panel to the signature.

The [guide](docs/guide.md) covers connecting the EDGE, permissions, pages and every setting.

## Write a widget

A widget is a folder with a manifest, an HTML view and, if it talks to something, one JavaScript file. [Build a widget](widgets/README.md) goes from the first file to a finished package, and [`widgets/example/`](widgets/example/README.md) has a working one. **Studio** in Settings loads a folder directly and reloads it when you save.

Campo-Deck and its widgets are built as ports and adapters: what a feature decides is kept apart from how the Mac, a device or a page does it. [docs/architecture.md](docs/architecture.md) has the rules.

| Path | What's in it |
| --- | --- |
| `src-tauri/` | The app in Rust: windows, touch, connections, vault, widget host |
| `src-tauri/src/helpers/` | What the app does on the Mac for widgets |
| `ui/` | The dashboard and Settings |
| `widgets/` | Bundled widgets and the example |
| `tests/` | JavaScript tests; `npm test` runs these and the Rust ones |

## Where it comes from

Campo-Deck is based on [Dashledge](https://github.com/dgruhin-hrizn/dashledge) by David Gruhin and contributors, which began as a fork of [Edge Starter](https://github.com/joshsorenson/edge-starter) by Josh Sorenson. Their history and the [MIT license](LICENSE) are kept in this repository. Parts from other projects are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Campo-Deck goes its own way and isn't made or supported by the Dashledge project. It isn't affiliated with or endorsed by CORSAIR, Apple or Signify. Product names belong to their owners.
