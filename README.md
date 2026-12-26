<h1 align="center">
  <img src="docs/brand/dashledge-icon.svg" width="58" align="middle" alt=""> &nbsp;<img src="docs/brand/dashledge-wordmark.svg" width="260" align="middle" alt="Dashledge">
</h1>

<p align="center"><strong>Put it on the ledge.</strong><br>A touch dashboard for the CORSAIR XENEON EDGE on your Mac, Windows PC or Linux desktop. Free and open source.</p>

<p align="center">
  <a href="https://github.com/dgruhin-hrizn/dashledge/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/dgruhin-hrizn/dashledge?label=download&color=f08a4b"></a>
  <img alt="macOS on Apple silicon" src="https://img.shields.io/badge/macOS-Apple%20silicon-111">
  <img alt="Windows and Linux on x64" src="https://img.shields.io/badge/Windows%20%C2%B7%20Linux-x64-111">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/dgruhin-hrizn/dashledge?color=444"></a>
  <a href="https://dashledge.com"><img alt="dashledge.com" src="https://img.shields.io/badge/web-dashledge.com-444"></a>
</p>

<p align="center">
  <a href="https://github.com/dgruhin-hrizn/dashledge/releases/latest"><strong>Download for Mac</strong></a> ·
  <a href="https://github.com/dgruhin-hrizn/dashledge/releases/latest">Windows</a> ·
  <a href="https://github.com/dgruhin-hrizn/dashledge/releases/latest">Linux</a> ·
  <a href="https://dashledge.com">Try the live demo</a> ·
  <a href="https://dashledge.com/marketplace">Plugin Directory</a> ·
  <a href="https://dashledge.com/xeneon-edge-mac">XENEON EDGE on Mac setup guide</a> ·
  <a href="widgets/README.md">Build a widget</a>
</p>

<p align="center"><img src="docs/screenshots/hero.jpg" width="100%" alt="Dashledge pages for weather, Mac instruments and Mail & Calendar on a XENEON EDGE"></p>

Dashledge turns the 14.5″, 2560 × 720 CORSAIR XENEON EDGE touchscreen into a dashboard for your Mac, or for a Windows or Linux PC. Give Apple Music the whole display, keep your reminders beside your calendar, or swipe to a page of live computer and server metrics. Every tap lands where your finger is: on the Mac, Dashledge reads the EDGE’s touch panel itself, which macOS doesn’t do on its own. Windows and Linux drive it as a touchscreen. See [Windows and Linux](#windows-and-linux) for the widgets that need a Mac.

- **Pages you design.** Give one widget the whole panel, or split a page into up to six sections. Drag widgets onto the Edge in Settings, and swipe between pages from the bezel.
- **Widgets for your desk, your computer and your servers.** Music, Mail & Calendar, Reminders, Shortcuts, Photos, weather, stocks, CPU and GPU, AI plan limits, Unraid, Proxmox, Emby, ComfyUI and more.
- **Plugins anyone can build.** Every widget view runs sandboxed. Credentials stay encrypted, with their key in the system’s credential store, and never reach plugin code. Reviewed plugins install from the built-in Plugin Directory.
- **Native and light.** Rust, Tauri and the system’s own web view: WebKit on the Mac and Linux, WebView2 on Windows. On the Mac it’s signed and notarized, and it updates itself.

<sub>Screenshots come from the <a href="https://dashledge.com">dashledge.com</a> demo, which runs the real app with made-up data. The people, servers and numbers are fictional.</sub>

## Contents

- [See it on the ledge](#see-it-on-the-ledge)
- [Requirements](#requirements)
- [Get started](#get-started)
- [What goes on the ledge?](#what-goes-on-the-ledge)
- [Connect a service](#connect-a-service)
- [macOS permissions](#macos-permissions)
- [Settings at a glance](#settings-at-a-glance)
- [Add your own widget](#add-your-own-widget)
- [Updates](#updates)
- [FAQ](#faq)
- [Development](#development)
- [Contributing](#contributing)
- [Upstream credit](#upstream-credit)

## See it on the ledge

Each screenshot is one page at the EDGE’s native 2560 × 720. Open [dashledge.com](https://dashledge.com) to tap through the same pages in your browser.

**Mac instruments.** CPU, GPU, memory, disk and network, live from this Mac, in three looks you choose per tile. **Family** matches the Proxmox, oMLX and Unraid widgets: a per-core heat map, a GPU ring, a memory breakdown, volume slots and mirrored download and upload bars.

<img src="docs/screenshots/system.jpg" width="100%" alt="Family look: CPU with a per-core heat map, GPU ring and activity trace, memory breakdown, disk volumes as slots, and mirrored network bars">

**Orbit** draws each reading as a clock face, with now at 12 o’clock. Each tile here has its own highlight color.

<img src="docs/screenshots/system-orbit.jpg" width="100%" alt="Orbit look: CPU core ring with history rays, GPU radar, memory and disk rings, and network rays, each tile in its own color">

**Console** is monospace telemetry: block histograms, a row per core, a 128-cell memory map and a volume table.

<img src="docs/screenshots/system-console.jpg" width="100%" alt="Console look: block histograms for CPU and GPU, per-core load rows, a memory map of W, A and C cells, a volume table and download and upload tickers">

**Mail & Calendar.** Your next meetings with a one-tap Join, beside your Apple Mail or Spark inbox.

<img src="docs/screenshots/desk.jpg" width="100%" alt="A week calendar with the next meeting and a Join meeting button, beside an inbox of recent messages">

**Weather.** Conditions over a live sky, a 24-hour curve with the chance of rain, and a 7-day forecast, from the Plugin Directory.

<img src="docs/screenshots/weather.jpg" width="100%" alt="Weather page with current temperature, a 24-hour temperature curve and a 7-day forecast">

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/today.jpg" alt="Reminders lists beside Mac Shortcuts buttons and a clock"><br><b>Today.</b> Reminders by list, pinned Shortcuts and a clock.</td>
    <td width="50%"><img src="docs/screenshots/markets.jpg" alt="Market Watch with an NVDA intraday chart and a watchlist"><br><b>Market Watch.</b> Real-time IEX trades and your watchlist.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/plans.jpg" alt="AI Plan Monitor dials for a Claude and a Codex account"><br><b>AI Plan Monitor.</b> Claude, Codex, Grok and MiniMax allowances, resets and pace.</td>
    <td><img src="docs/screenshots/omlx.jpg" alt="oMLX live decode speed, unified memory split and resident models"><br><b>oMLX.</b> Decode speed, memory by model and cache hits, from the Plugin Directory.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/proxmox.jpg" alt="Proxmox cluster with running VMs, cluster load and node utilization"><br><b>Proxmox.</b> Nodes, VMs and cluster load, from the Plugin Directory.</td>
    <td><img src="docs/screenshots/unraid.jpg" alt="Unraid array, performance graphs, disk health and Docker containers"><br><b>Unraid.</b> Array health, I/O and containers, from the Plugin Directory.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/comfy.jpg" alt="ComfyUI render monitor with two workers rendering"><br><b>ComfyUI.</b> Render queues, live previews and GPU load, from the Plugin Directory.</td>
    <td align="center"><a href="https://dashledge.com"><b>Tap through the live demo →</b></a><br><sub>Spotify, Emby and more are on the site.</sub></td>
  </tr>
</table>

## Requirements

| | |
| --- | --- |
| **Mac** | Apple silicon (M1 or later): MacBook Air and Pro, Mac mini, Mac Studio, iMac, Mac Pro. The release is an Apple silicon build. |
| **Windows or Linux** | 64-bit Intel or AMD. Windows on Arm runs the x64 build. See [Windows and Linux](#windows-and-linux). |
| **Display** | CORSAIR XENEON EDGE, 14.5″, 2560 × 720 at 60 Hz, in landscape. Portrait runs, but widgets are designed for the wide panel. |
| **Connection** | One USB-C cable with DisplayPort Alt Mode for picture and touch, or HDMI for picture plus USB-C for touch. |
| **Another touch monitor?** | A USB-C or HDMI touch monitor whose touch panel connects over USB as a standard HID touchscreen can stand in for the EDGE. See [Use another touch monitor](#use-another-touch-monitor). |
| **No EDGE?** | **Show Window Preview** runs the same dashboard in a resizable window on any screen. |

## Get started

### 1. Connect the EDGE

1. **Picture.** Use a USB-C cable to a Thunderbolt or USB-C port on your Mac that carries video (DisplayPort Alt Mode), or use HDMI. macOS shows the EDGE as an extra display.
2. **Touch.** The touch panel talks to your Mac over USB. A single USB-C connection carries it with the picture. With HDMI, connect the USB-C cable too.
3. **Arrange it.** In **System Settings → Displays**, choose the EDGE, keep it as an extended display at 2560 × 720, then choose **Arrange** and drag it under your main display, where it sits on your desk.

The [XENEON EDGE on Mac guide](https://dashledge.com/xeneon-edge-mac) walks through the same steps with pictures.

### 2. Install Dashledge

Open the [latest release](https://github.com/dgruhin-hrizn/dashledge/releases/latest) and download `Dashledge-v<version>-macOS-arm64.zip`. Expand it and move **Dashledge.app** to **Applications**. It’s signed with a Developer ID and notarized by Apple, and it lives in the menu bar. Quit an existing copy of Dashledge, or of its predecessor Edge Workbench, before you open the new version.

To check the download, keep the `.sha256` file published beside it in the same folder and run:

```sh
shasum -a 256 -c Dashledge-v<version>-macOS-arm64.zip.sha256
```

#### Windows and Linux

Each release also has a Windows installer and Linux packages, beside the Mac build, on the [latest release](https://github.com/dgruhin-hrizn/dashledge/releases/latest) page. Some widgets, such as Reminders and Parallels, need a Mac and don't appear there. Some Mac features are left out on purpose: Voice, macOS permissions and the **Mac access** list in Connections, and the **Dock** card. Touch works on both: on Windows the EDGE's touch panel stays the system's own touchscreen, and Linux has direct touch.

- **Windows:** download `Dashledge-v<version>-windows-x64-setup.exe`, or `Dashledge-v<version>-windows-arm64-setup.exe` on a Windows on Arm PC, and run it. The installer isn't code-signed yet, so the first time Windows says **Windows protected your PC**. Choose **More info**, then **Run anyway**. On a PC with **Smart App Control** turned on, Windows blocks unsigned apps without offering that choice. Releases before 0.42.0 have only the x64 installer, which Windows on Arm runs too.
- **Linux:** pick the package for your system. Each comes for x64 and, from 0.42.1, for Arm (`linux-arm64` in place of `linux-x64`):
  - **Debian, Ubuntu and Mint:** download `Dashledge-v<version>-linux-x64.deb` and run `sudo apt install ./Dashledge-v<version>-linux-x64.deb`.
  - **Fedora and RHEL:** download `Dashledge-v<version>-linux-x64.rpm` and run `sudo dnf install ./Dashledge-v<version>-linux-x64.rpm`. On openSUSE, run `sudo zypper install ./Dashledge-v<version>-linux-x64.rpm`.
  - **Any other distribution:** download `Dashledge-v<version>-linux-x64.AppImage`, make it executable and run it.

Each has a `.sha256` file beside it. On Linux, check a download with `sha256sum -c <file>.sha256`. On Windows, run `Get-FileHash <file>` in PowerShell and compare the hash with the one in the `.sha256` file.

Saved connections need the system's credential store, which holds the key to Dashledge's encrypted vault: Windows Credential Manager, or on Linux the Secret Service, which GNOME Keyring and KWallet provide. On Linux, if the keyring isn't running or declines access, start it and choose **Unlock connections** in **Settings → Connections**.

### 3. Put it on the EDGE

In **Settings → This Mac → Display & touch**, turn **Show on the Edge** on with the switch beside the map of your displays. If Dashledge picks another screen, click the EDGE on the map or choose it under **Display**. Turn on direct touch and grant **Input Monitoring** when macOS asks: that’s how Dashledge hears the touch panel. **Test touch** shows a circle on the EDGE and reports where your tap landed. Turn **Show on the Edge** off to release the panel. The window preview keeps working either way.

On Windows and Linux, **Settings → This computer → Display & touch** lists your displays the same way, and Dashledge fills the EDGE full screen, which should cover the taskbar or panel there. Dashledge never fills your main display, where the taskbar or panel is, or a computer's only display, since nothing would be left to get back to the desktop from: those show greyed out under **Display**. On Wayland too, Dashledge names the display and your desktop puts the window on it.

- **Windows:** the system drives the touch panel itself, so there's no direct touch to turn on. Taps, swipes and scrolling work on the EDGE without taking the keyboard from the app you're typing in; tapping a text field in a widget brings Dashledge forward so you can type. **Touch** in **Display & touch** says which screen Windows sends the panel's taps to. If it's another screen, choose **Set up touch**: Windows shows its Digitizer Calibration Tool, and may ask for permission first. Tap the EDGE when it asks, and Dashledge comes back when you close the tool. **Test touch** shows where a tap lands. If your taskbar shows on the EDGE, turn off **Show my taskbar on all displays** under **Settings → Personalization → Taskbar → Taskbar behaviors**.
- **Linux:** direct touch works as on the Mac. Dashledge takes the panel over, so taps go to its window wherever your desktop maps the panel, and nothing else sees them. Reading the panel needs access to its input device:
  - the `.deb` and `.rpm` install a udev rule that gives the signed-in user that access for the EDGE;
  - with the AppImage, or another panel, **Display & touch** shows a one-line command that installs the same rule. Run it once; Dashledge picks the panel up within a few seconds.

  Turn direct touch off and the panel goes back to your desktop, which maps it to its screen. On X11, `xinput map-to-output` does that by hand.

Pages that aren’t showing pause: they stop drawing until you swipe to them, and a page you only swipe past doesn’t start loading. Readings keep coming in, so charts have no gaps. Turn this off with **Pause pages that aren’t showing** in the **Pages** card of the same tab, or choose per page in **Settings → Edge → Page options → When not showing…**.

If the macOS Dock keeps jumping onto the EDGE, turn on **Keep the Dock off the Edge** in the **Dock** card of the same tab. While it works, the map outlines the EDGE with a dashed line where the pointer is held back. It holds the pointer a few points short of the EDGE’s Dock-side edge, so the Dock stays on your main display. It needs Accessibility (Device Control and Data Access on macOS 27), and it only works when part of your main display’s Dock-side edge has no display beyond it. The panel explains your arrangement and how to fix it.

#### Use another touch monitor

Dashledge can drive a touch monitor other than the EDGE, such as a portable USB-C panel, if its touch panel connects over USB as a standard HID touchscreen. Taking over its touch panel, as the steps below do, works on the Mac and Linux. On Linux, run the command **Display & touch** shows for it once. On Windows, choose its screen under **Display** in **Settings → This computer → Display & touch**, and if **Touch** says its taps go to another screen, choose **Set up touch** as described in [3. Put it on the EDGE](#3-put-it-on-the-edge).

On the Mac:

1. Connect it like the EDGE: one USB-C cable with DisplayPort Alt Mode, or HDMI for the picture plus USB for touch.
2. In **Settings → This Mac → Display & touch**, choose its screen under **Show on the Edge → Display**.
3. Under **Touch → Touchscreen**, choose its panel. The list shows each connected touchscreen by name and USB ID. Then turn on direct touch and use **Test touch** to check where taps land.

**Automatic** means the EDGE’s own panel only. Dashledge never takes over another touchscreen unless you choose it, because taking a panel over takes it away from macOS. Changing the choice releases the old panel and takes the new one without a restart.

Pages are laid out for the EDGE’s wide 32:9 shape. On a display with another shape they show smaller, with empty bands, while full-screen widgets fill the display.

### 4. Build a page

Open **Settings → Edge**. It shows the current page on a model of the Edge, with the widget tray beside it.

1. Choose **+ Add page**, then a **Shape**: one widget across the whole screen, or a split into up to six sections.
2. Drag a widget from the tray onto a section. Every section shows an outline while you drag, and the one under the pointer says whether the widget will go there or replace what’s there. You can also select a section and choose **Change**.
3. Select a section to open its settings card. It holds that placement’s options, its connection, its colors, **Split** and **Stack**. The buttons on its four sides add a section there.
4. Arrange the page your way. Drag a widget onto another one to swap them, or to a side of it, or of the whole page, to place it there; the outline shows where it will go. Drag the line between two sections to resize them. It snaps to even sizes, and holding Option (Alt elsewhere) moves it freely.

The Edge updates live as you edit, **Undo** steps back, and **Show Window Preview** opens the page in a floating window.

<p align="center"><img src="docs/screenshots/settings.jpg" width="85%" alt="Settings, Edge tab: the System page on a model of the Edge, the CPU placement card with Look and Refresh choices, and the widget tray"></p>

#### Choose a look and refresh rate

Each CPU, GPU, Memory, Disk and Network placement has two choices in its card under **Options**:

- **Look**: Family, Orbit or Console. Each option shows a small sample.
- **Refresh**: Live, 2 s, 5 s (the default), 10 s or 30 s. Dashledge still reads the Mac every second, so charts, peaks and the per-core heat map stay complete; only the redraw waits. Each big number shows the average over that window, so it moves with the trend rather than every blip.

**Color** in the same card sets the placement’s own highlight and text colors, and all three looks follow them. A widget that draws in fixed colors offers only the colors it uses.

### 5. Get around

| To… | Do this |
| --- | --- |
| Change pages | Swipe left or right. Over a carousel, start at either bezel. |
| Open the page selector | Swipe up from the bottom middle, tap the middle of the left edge, or press **Option-P**. |
| Edit the current page | Open the page selector and choose **Edit on Mac** (**Edit on this computer** on Windows and Linux). It opens that page in **Settings → Edge**. |
| Change one placement | Tap the widget’s gear. It edits the same placement as **Settings → Edge**. |
| Turn the Edge off and on | On a Mac with Apple silicon, click the Dashledge icon in the menu bar and choose **Turn Edge Off**, then **Turn Edge On**. macOS keeps it connected, so your windows stay put and the dashboard keeps running. Touch goes away with the picture, so a tap can’t wake it. Quitting Dashledge turns it on again. |
| Set the Edge’s brightness | On a Mac with Apple silicon, drag **Edge Brightness** in the same menu. **Appearance → Edge light** dims it every evening at the hours you choose, and makes its picture warmer. |
| Use our own widgets | None needs a separate helper. On a Mac, Dashledge connects Tasten, Tempelhof, Szenen and Mischpult when you install them; Philips Hue finds your bridge and pairs when you press its button. Edit Tasten’s keys in `~/.config/edge-tasten/tasten.json`. |
| Reopen Settings | Click the Dashledge icon in the menu bar, or in the system tray on Windows and Linux. If you’ve hidden the icon, open Dashledge again from Applications, the Start menu or your app launcher: it brings back Settings. |

### 6. Pin widgets to your desktop

Any widget, or a whole page, can also sit on your desktop, behind your windows. In **Settings → Edge**, choose **Pin to desktop…** in **Page options** for a page, or in the section panel for one widget. Or open **Settings → Desktop**: it has a column for each Desktop, with **+ Add** to pin something there and **×** to take it off.

- **Choose the Spaces.** Pin to one or more Desktops, or to **Every Space**. Each Desktop shows its own set, and a widget pinned to several Desktops remembers where it sits on each.
- **Move it** by holding **⌥ Option** and dragging it, or drag its box in that Desktop’s preview in **Settings → Desktop**. Drag an edge to resize it. Moving it on one Desktop leaves the others as they were.
- **Behind or above windows.** Pins sit just above the desktop icons. Choose **Show above windows** in a pin’s **⋯** menu to keep it in view, like the window preview.
- A pin keeps working when the Edge is off. Full-screen apps’ Spaces can’t show it. **Desktop Widgets** in the menu bar hides them all until Dashledge quits.

On Windows and Linux there are no Spaces to choose. **Settings → Desktop** has one column, **Your desktop**:

- **Move a pin** by dragging the bar at its top. The bar shows while the pointer is over the pin. Drag an edge to resize it. The pin keeps its widget's shape.
- **Behind or above windows** works as on the Mac. On Windows, a pin shown above windows steps aside while a full-screen app, game or presentation is in front.
- **Out of the way:** pins stay out of the taskbar and Alt+Tab. On Linux with X11 they show on every workspace; on Windows they're expected to show on every virtual desktop.
- **Wayland** doesn't let ordinary windows place themselves or stay behind others. On desktops that offer layer shell, which include KDE Plasma, Sway and Hyprland but not GNOME, install gtk-layer-shell and pins sit on the desktop the way panels do:
  - behind or above windows (above is expected to stay under full-screen apps);
  - where you left them, and expected on every workspace;
  - moved by the bar at the top and resized from the bottom-right corner, because Wayland's own window dragging doesn't reach them.

  The package is `libgtk-layer-shell0` on Debian and Ubuntu, and `gtk-layer-shell` on Fedora and Arch. Without it, and on GNOME, pins sit among your other windows, and each one opens where Wayland puts it.

The page selector marks pages with tiles that need a fix. In Settings, the **Overview** button at the top right shows how many things need you and lists them, such as a widget without a connection, a permission that’s off in macOS or an update waiting for approval. Each item has the button that fixes it.

## What goes on the ledge?

**Settings → Widgets** and the tray on the **Edge** tab group widgets by purpose. Widgets opens with the first available category expanded. Select a category heading to switch sections. More widgets install from **Widgets → Plugin Directory** or the [Plugin Directory](https://dashledge.com/marketplace) on the web.

### Music & media

| Widget | What you can see or do |
| --- | --- |
| Apple Music | Browse playlists by cover, search your library, and see what follows the current song in album or playlist order. Choose AirPlay speakers, adjust EQ, rate a track, or read lyrics saved with it. |
| Spotify | Browse playlists and recent plays, search for songs, add to the queue, switch playback devices, and watch a live audio spectrum. |
| Apple Photos | Show your library, selected albums, or your iCloud Shared Photo Library on supported Macs. Choose Editorial montage, Instant prints, Filmstrip, Panorama gallery, or Daydream, where several photos drift and zoom across the screen. Set the speed and direction or tap to pause. |
| Emby | See who's watching, with posters and how each stream plays, the server's tasks and what was recently added. Install it from the Plugin Directory; it replaces the built-in widget and keeps your placements and connection. |
| Run-DMD | Turn the screen into a pinball dot-matrix clock with selectable animation groups and clips. |

### Desk & productivity

| Widget | What you can see or do |
| --- | --- |
| Mail & Calendar | Read recent Apple Mail or Spark Desktop inbox headers alongside your upcoming Mac calendar events. Filter individual calendars, swap the panes, and tap a meeting link to join. |
| Slack Workspace | Read mentions, direct messages, favorite channels, and thread replies in one full-screen view. Ten individual Slack widgets are also available for split layouts. |
| Reminders | See open Apple Reminders across your lists, by list or by due date, with overdue ones in red. Tap a ring to check one off and **+** to add one with the touch keyboard. Choose which lists each placement shows in its card on the **Edge** tab; with one list chosen, new reminders go straight to it. macOS asks once for Reminders access. Dashledge can also say reminders out loud when they’re due (see [Settings at a glance](#settings-at-a-glance) → Voice). |
| Mac Shortcuts | Pin shortcuts from your Mac, choose each button’s color and icon, and arrange them in a different order on each page. Tap to run a shortcut and see when it finishes. |
| Weather | See the temperature and conditions over a live sky (rain, snow, stars or lightning to match), today’s range, a 24-hour temperature curve with the chance of rain, a 7-day forecast, and sunrise, wind, humidity and UV, from Open-Meteo (no account or key). The full Edge shows it all; smaller placements choose what fits, or what you pick under **Show**. Type each placement’s city in its settings, such as Chicago or Paris, France, and choose °F or °C. Install it from the Plugin Directory; it replaces the built-in widget and keeps each placement’s location, units and **Show**. |
| Market Watch | Follow real-time IEX trades for US stocks and ETFs. Use **Edit list** to add or remove US tickers per placement. Stock and ETF logos load automatically from LogoAPI.sh, with ticker initials for missing artwork. Pre-market and after-hours trades carry a session label, and after-hours movement is measured from the last observed regular-session IEX price. Connect an Alpaca paper or live account in **Settings → Connections** using its API key ID and secret. |
| Everyday tools | Add local and world clocks, a focus timer, a scratchpad, or a widget backed by your own JSON endpoint. |

### Your Mac

| Widget | What you can see or do |
| --- | --- |
| Mac instruments | Track CPU, GPU, memory, disk space, network throughput, power and thermals. CPU, GPU, Memory, Disk and Network each come in three looks (Family, Orbit and Console) with a refresh rate you set per placement. See [Choose a look and refresh rate](#choose-a-look-and-refresh-rate). Disk shows the volume you pick, or the startup volume, alongside the drives you’ve mounted. Separate widgets show individual network interfaces, mounted volumes, and Mac hardware details. Available counters depend on the Mac. |

### AI & development

| Widget | What you can see or do |
| --- | --- |
| AI Plan Monitor | See the tightest Claude or Codex allowance on a dial, when it resets, and whether your current pace runs it out before then. Each account shows its plan (Max, Pro, Plus…), its other windows, a reached limit and any banked Codex resets. An account without a reading says why, such as which profile to sign in to, and a reading that couldn’t be refreshed shows its age. The Edge shows readings only. Choose the accounts each placement shows, and name them, in its card on the **Edge** tab; one chosen account fills the tile. The list shows each account’s status and offers **Check now**. Sign in to Claude Code or Codex on your Mac. Dashledge bundles Anthropic’s Claude Agent and TypeScript SDKs and OpenAI’s Codex SDK to read subscription windows without sending prompts. It also discovers named profiles in `~/.claude-NAME` and `~/.codex-NAME` with their provider settings file. Provider artwork from LobeHub ships inside the app. |
| oMLX | Watch live decode speed with request markers, memory split by loaded model, cache hits, and a week of usage. Load, unload and compare models by how they fit in memory. Install it from the Plugin Directory; it replaces the built-in widget and keeps your placements and connections. Pair Host Helper on a server’s Mac to see its chip, cores and GPU load. |
| ComfyUI | Follow render queues and worker activity, live sampler previews and the latest image. GPU load comes from Dashledge Host Helper paired on the ComfyUI machine, or the Crystools node. Install it from the Plugin Directory; it replaces the built-in widget and keeps your placements and connections. GPU load over SSH doesn’t carry over: Dashledge names the machines to pair Host Helper on. |

### Servers & storage

| Widget | What you can see or do |
| --- | --- |
| Unraid | Check array health, storage activity, and containers. Install it from the Plugin Directory; it replaces the built-in widget and keeps your placements and connection. |
| Proxmox | Monitor cluster nodes, virtual machines and containers, and cluster load. Install it from the Plugin Directory; it replaces the built-in widget and keeps your placements and connection. |

## Connect a service

In **Settings → Widgets**, open the widget’s page, choose **Add connection**, enter the server details, and select **Test**. Pick that connection in the placement’s card on the **Edge** tab. Dashledge encrypts saved credentials and keeps the key in the system’s credential store: the macOS Keychain, Windows Credential Manager, or the Secret Service (GNOME Keyring or KWallet) on Linux. On the Mac, existing installations keep their layouts and the Keychain item named **Edge Workbench Connections**.

The connection name is optional. Left blank, widgets show the name the server reports, such as Emby’s server name, Unraid’s host name or the Proxmox cluster, and otherwise the address’s host. Type a name to rename it everywhere that connection appears.

**Settings → Connections** lists everything Dashledge can reach in one place: saved connections grouped by server, shared accounts such as Slack, and, on the Mac, macOS permissions, each with the widgets that use it.

### Spotify and Apple Music

For Spotify playlists, search, and queue access, register `http://127.0.0.1:4848/callback` in your Spotify developer app. Select **Playlists → Connect Spotify** and enter the app’s Client ID. Allow system audio recording if you enable the spectrum analyzer.

The Apple Music widget uses the Music app on this Mac. Allow macOS Automation access when prompted.

### Choose your Slack view

This fork leaves out the Slack widgets, Market Watch, Mac Shortcuts, Parallels and Run-DMD (`leftOut` in `ui/widget-catalog.js`). What this README says about them applies to the original Dashledge.

In **Settings → Connections**, under the Slack workspace, choose **Create workspace app**. Install the preconfigured Slack app in your workspace, copy its **User OAuth Token** from **OAuth & Permissions**, and paste it into **Connect workspace**. All eleven Slack widgets share that connection.

Use **Slack Workspace** for the full reader. For a split page, choose the widget that matches what you want to follow or control.

| To… | Add |
| --- | --- |
| Catch up on conversations addressed to you | Mentions or Direct Messages |
| Follow a channel, saved search, or single thread | Channel Watch, Keyword Watch, or Thread Monitor |
| Open a channel’s pinned items or saved links | Channel Pins or Channel Bookmarks |
| Find a coworker, set a timed status, or pause notifications | People Directory, My Status, or Quiet Hours |

### Set up Mail & Calendar

Add **Mail & Calendar** on the **Edge** tab. Tap **Allow calendar access** on the widget. The agenda shows the next seven days from macOS EventKit. For calendars used in Spark, enable the same account under **System Settings → Internet Accounts → Calendars**. You can leave the Mail switch off.

Use the swap button beside **Calendar** to choose which pane comes first. Each placement remembers its own order. On narrow tiles the panes stack. Tap **Calendars** to show or hide individual calendars grouped by account. Each widget placement remembers its selection. Tap a date to filter the agenda.

In the **Inbox** pane, choose **Use Apple Mail** for the unified inbox, unread count, recent messages and compose. Approve the macOS Automation prompt to read inbox headers. Choose **Use Spark** to see the latest eight cached inbox messages and unread total across Spark accounts. Dashledge reads local message headers in read-only mode every 20 seconds while the mail view is visible. Tap a recent message to expand its header. Use pinned deep links to open specific conversations in Spark, or save recipients for one-tap compose. On the widget’s page in **Widgets** you can switch clients or pin messages using Spark’s **Copy Deep Link** command.

### Load a Run-DMD card

Add **Run-DMD** to a page and tap the dot matrix to open its menu. Under **Animations**, load your own HDD Raw Copy Tool image (`.imgc`) or raw disk image (`.img`). Choose which groups can play, preview individual clips, or adjust the clock face, brightness, and playback interval. The original B134 animation artwork comes from the card you supply. The clock faces and panel effects are software recreations. Animation timing draws on [RunDMD-Utils](https://github.com/Pwedge/RunDMD-Utils).

## macOS permissions

On the Mac, Dashledge asks for each permission only when a widget that needs it is in use. **Settings → Connections** shows each one’s state, the widgets that use it, and a button that opens the right pane of **System Settings → Privacy & Security**.

| Permission | Used for |
| --- | --- |
| Input Monitoring | Direct touch on the EDGE |
| Accessibility (Device Control and Data Access on macOS 27) | Keeping the Dock off the EDGE, only if you turn it on |
| Photos | Apple Photos |
| Calendars | The Mail & Calendar agenda |
| Reminders | Reminders |
| Automation · Mail | The Mail & Calendar inbox from Apple Mail |
| Automation · Music | Apple Music controls |
| Automation · Spotify | Spotify controls |
| System audio recording | Spotify’s spectrum analyzer, only if you turn it on |

Windows and Linux have none of these for Dashledge to ask for, so Connections has no **Mac access** list there.

## Settings at a glance

Click the menu-bar icon to open Settings. Four tabs run across the top, with **Overview** and the **Dashledge** menu at the right. On Windows and Linux, open it from the Dashledge icon in the system tray; there **This Mac** is called **This computer**, and it has no **Voice** or Dock card. Windows 11 keeps Dashledge’s icon beside the clock rather than in the hidden icons, unless you’ve moved it yourself. On GNOME, the tray icon needs the **AppIndicator and KStatusNotifierItem Support** extension; KDE Plasma and most other desktops show it as they are.

| Where | What it’s for |
| --- | --- |
| **Edge** | Pages & layouts: add, order and shape pages, drag widgets from the tray onto the Edge, and edit each placement in its card: options, connection, colors, look and refresh. |
| **Widgets → Installed** | Every widget by category. A widget’s page holds its named connections and defaults. |
| **Widgets → Plugin Directory** | Reviewed plugins to install, and updates that need your approval. |
| **Connections** | Saved connections grouped by server, shared accounts such as Slack, and, on the Mac, macOS permissions. |
| **This Mac → Display & touch** | Which screen is the EDGE, **Show on the Edge**, which touchscreen to take over, direct touch, **Test touch**, **Keep the Dock off the Edge**, **Pause pages that aren’t showing**, **Show Window Preview**. Its map outlines what’s pinned to the Desktop in front. |
| **Desktop** | Widgets and pages pinned to your desktop, one column per Desktop (one, **Your desktop**, on Windows and Linux): **+ Add** and **×** in each, and **⋯** to choose Desktops, show above windows or reset a position. |
| **This Mac → Appearance** | The theme every widget follows, and its highlight and text colors, from swatches or your own. **Night** shows another theme while macOS is in Dark Mode, or between two times. A placement can have its own theme and colors in its card. |
| **This Mac → Voice** | Mac only. Spoken reminders and widget speech with Kokoro, a natural voice that runs entirely on this Mac. Download the voices, pick one, set the volume and quiet hours. Nothing is spoken until you install the voices, and nothing said is sent anywhere. |
| **Overview** | Anything that needs you, each with the button that fixes it. The button shows a count when something does. |
| **Dashledge menu → Updates & about** | Automatic updates, **Check for updates** with a progress bar, **Open at Login** (**Start with Windows**, **Start at Login** on Linux), version and project links. The tray menu has the same switch. |
| **Dashledge menu → Studio** | Tools for widget authors: the example package, **Load unpacked package** and **Install packages…**. |

## Add your own widget

Widgets are plugins: a folder with a manifest, an HTML view and, if needed, a small JavaScript connector. You give a plugin a server’s address and its API key or sign-in. **[Build widgets for Dashledge](widgets/README.md)** walks through writing, testing and sharing one, and [`widgets/example/`](widgets/example/README.md) holds the full reference. **Settings → Dashledge menu → Studio → Download example** gives you the same working package as a ZIP. Edit it and use **Install packages…** to add it. Keep its package ID to update an existing widget; its placements stay.

Every widget view runs in a sandbox. It can’t reach the network, your files, your credentials or other widgets. A package gets its data in one of two ways, and the install sheet says which before you confirm:

- **Declarative.** The manifest lists routes for Dashledge to poll on the connection you choose, and actions it may send when you tap. No package code runs outside the view.
- **Connector.** Package JavaScript runs in its own sandboxed context. It can reach only the connection’s address and the hosts the manifest names. Dashledge adds the saved credential itself.

Dashledge keeps the credential in its encrypted vault and sends it the way the server expects:

- a bearer token, a custom header such as `X-Api-Key`, or a key in the URL;
- Basic auth with a username;
- a sign-in form whose cookie or token session it keeps.

The plugin’s code never sees it. One plugin can serve several products, such as SABnzbd, NZBGet and qBittorrent: the connection form asks which one you have. A placement can also hold several connections.

Packages can also ask for Dashledge capabilities, listed at install:

- **settings** for each placement, edited in its card on the **Edge** tab or from the widget’s own gear, with choices the widget can discover (**settings.choices**);
- the shared on-screen **keyboard**;
- Dashledge’s **UI** styles;
- **images** such as posters and camera snapshots from the connection;
- **stream**: live WebSocket data such as camera video;
- this computer’s CPU, memory and network readings, and on the Mac its GPU (**mac.metrics**).

### The Plugin Directory

**Settings → Widgets → Plugin Directory** lists plugins that passed the registry’s checks and a maintainer’s review. Browse them on the web at [dashledge.com/marketplace](https://dashledge.com/marketplace). Updates that ask for nothing new install on their own; the rest wait for your approval. Packages installed from a file show as Unverified. To publish your own, see [Publish to the Plugin Directory](widgets/README.md#publish-to-the-plugin-directory).

| Label | Who made it |
| --- | --- |
| **Dashledge** | First-party plugins built by this project in [dashledge-official-plugins](https://github.com/dgruhin-hrizn/dashledge-official-plugins) |
| **Community** | Third-party plugins reviewed into the registry, shown with the author’s GitHub login |
| **Unverified** | Installed from a file |
| **Unpacked** | Loaded from a folder in Studio while you develop it |

For widget authors, **Studio** in the **Dashledge** menu has the example package, **Load unpacked package**, which runs a package straight from its folder and reloads it when files change, and **Install packages…** for one or more ZIPs. A connector widget’s page in **Widgets** shows its recent console output. `dashledge.d.ts` in the example declares the view and connector APIs for TypeScript. The architecture and security rules behind packages are in [`docs/widget-packages.md`](docs/widget-packages.md).

## Updates

**Dashledge menu → Updates & about → Install Dashledge updates automatically** checks GitHub at launch and every 24 hours while Dashledge is running. A newer release downloads, verifies its checksum and HORIZN INC signature, replaces the app, and reopens it. Use **Check for updates** to run the same process manually: a progress bar follows the check, download and verification, and Settings tells you when you’re already up to date. Install version 0.6.1 once to receive future updates this way. Windows and Linux update the same way, and check each download against a signature from Dashledge's release key before installing it:

- **Windows:** the installer runs with a progress bar, then Dashledge reopens. On Windows on Arm, an x64 copy updates to the Arm build.
- **AppImage:** the new AppImage replaces the old one in its folder, then opens. The folder must be one you can write to.
- **.deb and .rpm:** the system's package manager installs the new package (`apt-get`, `dnf` or `zypper`), so your system asks for your password, then Dashledge reopens.

Versions before 0.41.0 can't install updates themselves on Windows and Linux: they open the release page, where you download the new version once by hand.

## FAQ

**Does the XENEON EDGE work with a Mac?**
Yes. macOS shows it as an extra display over USB-C with DisplayPort Alt Mode, or over HDMI.

**Does the touchscreen work on macOS?**
Not out of the box: macOS has no setting that ties the EDGE’s touch panel to the EDGE’s screen, so a tap can land on the wrong display. Dashledge reads the panel itself and maps every tap to the right spot.

**Which Macs does Dashledge run on?**
Macs with Apple silicon (M1 or later).

**Does Dashledge run on Windows or Linux?**
Yes, on 64-bit Intel or AMD PCs, and Windows on Arm runs the x64 build. Widgets that need a Mac, such as Reminders, aren't offered there. See [Windows and Linux](#windows-and-linux).

**Do I need a XENEON EDGE to try it?**
No. **Show Window Preview** runs the dashboard in a resizable window, and [dashledge.com](https://dashledge.com) runs a live demo in your browser.

**Does Dashledge work with other touch monitors?**
Yes, with a touch monitor whose touch panel connects over USB as a standard HID touchscreen. On the Mac, choose its screen and its panel in **Settings → This Mac → Display & touch**. On Windows and Linux, choose its screen there too. Linux takes its panel over as the Mac does; on Windows, **Set up touch** maps its panel to its screen if taps land elsewhere. Pages are designed for the EDGE’s 32:9 shape, so on another shape they show smaller, with empty bands. See [Use another touch monitor](#use-another-touch-monitor).

**Can the EDGE stand vertically?**
Portrait runs, but widgets are designed for the wide landscape panel.

**Is Dashledge free?**
Yes. It’s open source under the [MIT license](LICENSE).

**Is Dashledge made by CORSAIR?**
No. Dashledge is an independent project, not affiliated with or endorsed by CORSAIR.

**Where are my credentials stored?**
In an encrypted vault whose key is in the system’s credential store: the macOS Keychain, Windows Credential Manager, or the Secret Service (GNOME Keyring or KWallet) on Linux. Dashledge adds them to requests on the connection’s own address, so widget views and plugin code never see them.

**Where does Dashledge keep its data?**
In the app-data folder on this computer: `~/Library/Application Support/dev.edgeworkbench.desktop` on the Mac, `%LOCALAPPDATA%\dev.edgeworkbench.desktop` on Windows and `~/.local/share/dev.edgeworkbench.desktop` on Linux. Installed plugins and the encrypted vault live there.

## Development

Dashledge uses Rust, Tauri, and the system's web view. The app bundles Node for its collectors. For local development, install Rust, an official standalone Node 24+ distribution, and your system's build tools:

- **Mac:** Xcode Command Line Tools.
- **Windows:** Microsoft C++ Build Tools with **Desktop development with C++**, Rust's MSVC toolchain, and the WebView2 runtime, which Windows 10 and 11 usually have already.
- **Linux:** on Debian or Ubuntu, `sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libxdo-dev`, the packages the Linux CI job installs. Saving a connection needs a running Secret Service, such as GNOME Keyring or KWallet.

Then run:

```sh
npm ci
npm run dev
```

| Command | What it does |
| --- | --- |
| `npm run dev` | Runs the app with Tauri in development mode. Widget views reload with their frame; `ui/` edits rebuild the app |
| `npm test` | Runs the JavaScript and Rust tests |
| `npm run check:rules` | Checks the lines your branch changes against the security rules in [`AGENTS.md`](AGENTS.md) |
| `npm run hooks` | Turns on the Git hooks in `.githooks/` |

### Project layout

| Path | What it is |
| --- | --- |
| `src-tauri/` | The Rust app: windows, touch, connections, the package host and the Plugin Directory |
| `src-tauri/package-core/` | Package rules shared with the Plugin Directory registry’s `dashledge-package` checker |
| `ui/` | The dashboard, Settings, and the package bridge and SDK |
| `widgets/packages/` | Bundled widget packages, each with `widget.json`, a view and a collector |
| `widgets/example/` | The downloadable example package and author reference |
| `docs/` | Architecture notes, brand assets and README screenshots |
| `scripts/` | Packaging, signing, release and rules-check scripts |
| `tests/` | JavaScript tests |

Signing, releases and the README screenshots are maintainer tasks, described in [`docs/maintaining.md`](docs/maintaining.md).

## Contributing

Bug fixes, widget improvements and docs are all welcome. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) before you open a pull request: it covers the title and description format, the checks that run, and review. Building a plugin? You don’t need a pull request here. Build it in your own repository and [submit it to the Plugin Directory](widgets/README.md#publish-to-the-plugin-directory). For something bigger, open an [issue](https://github.com/dgruhin-hrizn/dashledge/issues) first. Found a security problem? Don’t open an issue: report it privately as [`SECURITY.md`](SECURITY.md) explains.

## Upstream credit

Dashledge began as a fork of **Josh Sorenson’s Edge Starter**. Its macOS HID touch handling and mapping of touch coordinates to the XENEON EDGE display form the basis of Dashledge’s touchscreen controls. The upstream MIT copyright and license are retained. You can also find the project links in **Settings → Dashledge menu → Updates & about**.

CORSAIR and XENEON EDGE are trademarks of CORSAIR. Mac, macOS and Apple silicon are trademarks of Apple Inc. Dashledge is an independent project, not affiliated with or endorsed by CORSAIR or Apple.

[dashledge.com](https://dashledge.com) · [Dashledge on GitHub](https://github.com/dgruhin-hrizn/dashledge) · [Edge Starter on GitHub](https://github.com/joshsorenson/edge-starter) · [MIT license](LICENSE)
