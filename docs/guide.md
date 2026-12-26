# Campo-Deck guide

How to connect the XENEON EDGE, build pages, connect services and find your way around Settings. The short version is in the [README](../README.md).

## Connect the EDGE

1. **Picture.** Use a USB-C cable to a Thunderbolt or USB-C port on your Mac that carries video (DisplayPort Alt Mode), or use HDMI. macOS shows the EDGE as an extra display.
2. **Touch.** The touch panel talks to your Mac over USB. A single USB-C connection carries it with the picture. With HDMI, connect the USB-C cable too.
3. **Arrange it.** In **System Settings → Displays**, choose the EDGE, keep it as an extended display at 2560 × 720, then choose **Arrange** and drag it under your main display, where it sits on your desk.

## Put it on the EDGE

In **Settings → This Mac → Display & touch**, turn **Show on the Edge** on with the switch beside the map of your displays. If Campo-Deck picks another screen, click the EDGE on the map or choose it under **Display**. Turn on direct touch and grant **Input Monitoring** when macOS asks: that’s how Campo-Deck hears the touch panel. **Test touch** shows a circle on the EDGE and reports where your tap landed. Turn **Show on the Edge** off to release the panel. The window preview keeps working either way.

On Windows and Linux, **Settings → This computer → Display & touch** lists your displays the same way, and Campo-Deck fills the EDGE full screen, which should cover the taskbar or panel there. Campo-Deck never fills your main display, where the taskbar or panel is, or a computer's only display, since nothing would be left to get back to the desktop from: those show greyed out under **Display**. On Wayland too, Campo-Deck names the display and your desktop puts the window on it.

- **Windows:** the system drives the touch panel itself, so there's no direct touch to turn on. Taps, swipes and scrolling work on the EDGE without taking the keyboard from the app you're typing in; tapping a text field in a widget brings Campo-Deck forward so you can type. **Touch** in **Display & touch** says which screen Windows sends the panel's taps to. If it's another screen, choose **Set up touch**: Windows shows its Digitizer Calibration Tool, and may ask for permission first. Tap the EDGE when it asks, and Campo-Deck comes back when you close the tool. **Test touch** shows where a tap lands. If your taskbar shows on the EDGE, turn off **Show my taskbar on all displays** under **Settings → Personalization → Taskbar → Taskbar behaviors**.
- **Linux:** direct touch works as on the Mac. Campo-Deck takes the panel over, so taps go to its window wherever your desktop maps the panel, and nothing else sees them. Reading the panel needs access to its input device:
  - the `.deb` and `.rpm` install a udev rule that gives the signed-in user that access for the EDGE;
  - with the AppImage, or another panel, **Display & touch** shows a one-line command that installs the same rule. Run it once; Campo-Deck picks the panel up within a few seconds.

  Turn direct touch off and the panel goes back to your desktop, which maps it to its screen. On X11, `xinput map-to-output` does that by hand.

Pages that aren’t showing pause: they stop drawing until you swipe to them, and a page you only swipe past doesn’t start loading. Readings keep coming in, so charts have no gaps. Turn this off with **Pause pages that aren’t showing** in the **Pages** card of the same tab, or choose per page in **Settings → Edge → Page options → When not showing…**.

If the macOS Dock keeps jumping onto the EDGE, turn on **Keep the Dock off the Edge** in the **Dock** card of the same tab. While it works, the map outlines the EDGE with a dashed line where the pointer is held back. It holds the pointer a few points short of the EDGE’s Dock-side edge, so the Dock stays on your main display. It needs Accessibility (Device Control and Data Access on macOS 27), and it only works when part of your main display’s Dock-side edge has no display beyond it. The panel explains your arrangement and how to fix it.

### Use another touch monitor

Campo-Deck can drive a touch monitor other than the EDGE, such as a portable USB-C panel, if its touch panel connects over USB as a standard HID touchscreen. Taking over its touch panel, as the steps below do, works on the Mac and Linux. On Linux, run the command **Display & touch** shows for it once. On Windows, choose its screen under **Display** in **Settings → This computer → Display & touch**, and if **Touch** says its taps go to another screen, choose **Set up touch** as described in [3. Put it on the EDGE](#put-it-on-the-edge).

On the Mac:

1. Connect it like the EDGE: one USB-C cable with DisplayPort Alt Mode, or HDMI for the picture plus USB for touch.
2. In **Settings → This Mac → Display & touch**, choose its screen under **Show on the Edge → Display**.
3. Under **Touch → Touchscreen**, choose its panel. The list shows each connected touchscreen by name and USB ID. Then turn on direct touch and use **Test touch** to check where taps land.

**Automatic** means the EDGE’s own panel only. Campo-Deck never takes over another touchscreen unless you choose it, because taking a panel over takes it away from macOS. Changing the choice releases the old panel and takes the new one without a restart.

Pages are laid out for the EDGE’s wide 32:9 shape. On a display with another shape they show smaller, with empty bands, while full-screen widgets fill the display.

## Build a page

Open **Settings → Edge**. It shows the current page on a model of the Edge, with the widget tray beside it.

1. Choose **+ Add page**, then a **Shape**: one widget across the whole screen, or a split into up to six sections.
2. Drag a widget from the tray onto a section. Every section shows an outline while you drag, and the one under the pointer says whether the widget will go there or replace what’s there. You can also select a section and choose **Change**.
3. Select a section to open its settings card. It holds that placement’s options, its connection, its colors, **Split** and **Stack**. The buttons on its four sides add a section there.
4. Arrange the page your way. Drag a widget onto another one to swap them, or to a side of it, or of the whole page, to place it there; the outline shows where it will go. Drag the line between two sections to resize them. It snaps to even sizes, and holding Option (Alt elsewhere) moves it freely.

The Edge updates live as you edit, **Undo** steps back, and **Show Window Preview** opens the page in a floating window.

![Settings, Edge tab](screenshots/settings.jpg)

### Choose a look and refresh rate

Each CPU, GPU, Memory, Disk and Network placement has two choices in its card under **Options**:

- **Look**: Family, Orbit or Console. Each option shows a small sample.
- **Refresh**: Live, 2 s, 5 s (the default), 10 s or 30 s. Campo-Deck still reads the Mac every second, so charts, peaks and the per-core heat map stay complete; only the redraw waits. Each big number shows the average over that window, so it moves with the trend rather than every blip.

**Color** in the same card sets the placement’s own highlight and text colors, and all three looks follow them. A widget that draws in fixed colors offers only the colors it uses.

## Get around

| To… | Do this |
| --- | --- |
| Change pages | Swipe left or right. Over a carousel, start at either bezel. |
| Open the page selector | Swipe up from the bottom middle, tap the middle of the left edge, or press **Option-P**. |
| Edit the current page | Open the page selector and choose **Edit on Mac** (**Edit on this computer** on Windows and Linux). It opens that page in **Settings → Edge**. |
| Change one placement | Tap the widget’s gear. It edits the same placement as **Settings → Edge**. |
| Turn the Edge off and on | On a Mac with Apple silicon, click the Campo-Deck icon in the menu bar and choose **Turn Edge Off**, then **Turn Edge On**. macOS keeps it connected, so your windows stay put and the dashboard keeps running. Touch goes away with the picture, so a tap can’t wake it. Quitting Campo-Deck turns it on again. |
| Set the Edge’s brightness | On a Mac with Apple silicon, drag **Edge Brightness** in the same menu. **Appearance → Edge light** dims it every evening at the hours you choose, and makes its picture warmer. |
| Use our own widgets | None needs a separate helper. On a Mac, Campo-Deck connects Tasten, Tempelhof, Szenen and Mischpult when you install them; Philips Hue finds your bridge and pairs when you press its button. Edit Tasten’s keys in `~/.config/edge-tasten/tasten.json`. |
| Reopen Settings | Click the Campo-Deck icon in the menu bar, or in the system tray on Windows and Linux. If you’ve hidden the icon, open Campo-Deck again from Applications, the Start menu or your app launcher: it brings back Settings. |

## Pin widgets to your desktop

Any widget, or a whole page, can also sit on your desktop, behind your windows. In **Settings → Edge**, choose **Pin to desktop…** in **Page options** for a page, or in the section panel for one widget. Or open **Settings → Desktop**: it has a column for each Desktop, with **+ Add** to pin something there and **×** to take it off.

- **Choose the Spaces.** Pin to one or more Desktops, or to **Every Space**. Each Desktop shows its own set, and a widget pinned to several Desktops remembers where it sits on each.
- **Move it** by holding **⌥ Option** and dragging it, or drag its box in that Desktop’s preview in **Settings → Desktop**. Drag an edge to resize it. Moving it on one Desktop leaves the others as they were.
- **Behind or above windows.** Pins sit just above the desktop icons. Choose **Show above windows** in a pin’s **⋯** menu to keep it in view, like the window preview.
- A pin keeps working when the Edge is off. Full-screen apps’ Spaces can’t show it. **Desktop Widgets** in the menu bar hides them all until Campo-Deck quits.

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

## Connect a service

In **Settings → Widgets**, open the widget’s page, choose **Add connection**, enter the server details, and select **Test**. Pick that connection in the placement’s card on the **Edge** tab. Campo-Deck encrypts saved credentials and keeps the key in the system’s credential store: the macOS Keychain, Windows Credential Manager, or the Secret Service (GNOME Keyring or KWallet) on Linux. On the Mac, existing installations keep their layouts and the Keychain item named **Edge Workbench Connections**.

The connection name is optional. Left blank, widgets show the name the server reports, and otherwise the address’s host. Type a name to rename it everywhere that connection appears.

**Settings → Connections** lists everything Campo-Deck can reach in one place: saved connections grouped by server and, on the Mac, macOS permissions, each with the widgets that use it.

### Spotify and Apple Music

For Spotify playlists, search, and queue access, register `http://127.0.0.1:4848/callback` in your Spotify developer app. Select **Playlists → Connect Spotify** and enter the app’s Client ID. Allow system audio recording if you enable the spectrum analyzer.

The Apple Music widget uses the Music app on this Mac. Allow macOS Automation access when prompted.

### Set up Mail & Calendar

Add **Mail & Calendar** on the **Edge** tab. Tap **Allow calendar access** on the widget. The agenda shows the next seven days from macOS EventKit. For calendars used in Spark, enable the same account under **System Settings → Internet Accounts → Calendars**. You can leave the Mail switch off.

Use the swap button beside **Calendar** to choose which pane comes first. Each placement remembers its own order. On narrow tiles the panes stack. Tap **Calendars** to show or hide individual calendars grouped by account. Each widget placement remembers its selection. Tap a date to filter the agenda.

In the **Inbox** pane, choose **Use Apple Mail** for the unified inbox, unread count, recent messages and compose. Approve the macOS Automation prompt to read inbox headers. Choose **Use Spark** to see the latest eight cached inbox messages and unread total across Spark accounts. Campo-Deck reads local message headers in read-only mode every 20 seconds while the mail view is visible. Tap a recent message to expand its header. Use pinned deep links to open specific conversations in Spark, or save recipients for one-tap compose. On the widget’s page in **Widgets** you can switch clients or pin messages using Spark’s **Copy Deep Link** command.

## macOS permissions

On the Mac, Campo-Deck asks for each permission only when a widget that needs it is in use. **Settings → Connections** shows each one’s state, the widgets that use it, and a button that opens the right pane of **System Settings → Privacy & Security**.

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

Windows and Linux have none of these for Campo-Deck to ask for, so Connections has no **Mac access** list there.

## Settings at a glance

Click the menu-bar icon to open Settings. Four tabs run across the top, with **Overview** and the **Campo-Deck** menu at the right. On Windows and Linux, open it from the Campo-Deck icon in the system tray; there **This Mac** is called **This computer**, and it has no **Voice** or Dock card. Windows 11 keeps Campo-Deck’s icon beside the clock rather than in the hidden icons, unless you’ve moved it yourself. On GNOME, the tray icon needs the **AppIndicator and KStatusNotifierItem Support** extension; KDE Plasma and most other desktops show it as they are.

| Where | What it’s for |
| --- | --- |
| **Edge** | Pages & layouts: add, order and shape pages, drag widgets from the tray onto the Edge, and edit each placement in its card: options, connection, colors, look and refresh. |
| **Widgets → Installed** | Every widget by category. A widget’s page holds its named connections and defaults. |
| **Widgets → Plugin Directory** | Reviewed plugins to install, and updates that need your approval. |
| **Connections** | Saved connections grouped by server and, on the Mac, macOS permissions. |
| **This Mac → Display & touch** | Which screen is the EDGE, **Show on the Edge**, which touchscreen to take over, direct touch, **Test touch**, **Keep the Dock off the Edge**, **Pause pages that aren’t showing**, **Show Window Preview**. Its map outlines what’s pinned to the Desktop in front. |
| **Desktop** | Widgets and pages pinned to your desktop, one column per Desktop (one, **Your desktop**, on Windows and Linux): **+ Add** and **×** in each, and **⋯** to choose Desktops, show above windows or reset a position. |
| **This Mac → Appearance** | The theme every widget follows, and its highlight and text colors, from swatches or your own. **Night** shows another theme while macOS is in Dark Mode, or between two times. A placement can have its own theme and colors in its card. |
| **This Mac → Voice** | Mac only. Spoken reminders and widget speech with Kokoro, a natural voice that runs entirely on this Mac. Download the voices, pick one, set the volume and quiet hours. Nothing is spoken until you install the voices, and nothing said is sent anywhere. |
| **Overview** | Anything that needs you, each with the button that fixes it. The button shows a count when something does. |
| **Campo-Deck menu → Updates & about** | Automatic updates, **Check for updates** with a progress bar, **Open at Login** (**Start with Windows**, **Start at Login** on Linux), version and project links. The tray menu has the same switch. |
| **Campo-Deck menu → Studio** | Tools for widget authors: the example package, **Load unpacked package** and **Install packages…**. |

