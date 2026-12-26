# Commands

Install dependencies with `npm ci`. Run the app in development with `npm run dev`. Run `npm test` for the JavaScript and Rust tests before opening a pull request.

## Trying a widget in the real app

`npm run dev` renders package views: bundled widgets, installed plugins and unpacked folders, on the Edge and in the preview. It runs `tauri dev --no-dev-server --additional-watch-folders ../ui` (the CLI resolves the watch folder from `src-tauri/`), so the app loads from `tauri://localhost` like the release build, and `widget_host::serve` answers every `/widget-view/` request with the view CSP. Never drop `--no-dev-server` or add a `devUrl`: Tauri's HTTP dev server bypasses `widget_host::serve`, and every widget frame goes white. `tests/dev-script.test.mjs` checks both.

- **Package views** come straight from `widgets/packages/` and your unpacked folder in a debug build. After editing one, reload its frame; no rebuild needed.
- **`ui/`** is compiled into the app. An edit there rebuilds and relaunches the app, with no hot reload.
- **Unpacked plugins** load with Widget Studio → **Load unpacked package**.
- **The dev build has its own layout and connection list.** They live in WebKit's storage, which is `~/Library/WebKit/edge-starter/` for the dev binary and `~/Library/WebKit/dev.edgeworkbench.desktop/` for the installed app. Only the vault (the credentials) is shared. To start the dev build with the installed app's pages and connections, quit both, back up the dev folder, and copy the installed app's `WebsiteData` folder over the dev one. Both load from `tauri://localhost`, so the data carries over, and no credential leaves the Keychain.
- **One Dashledge owns the Edge.** Quit any other running Dashledge first, and check with the user before quitting one that another session started.

Use the prepared app (`scripts/package-mac.sh --prepare-only`, then `open dist/Dashledge.app`) when a check depends on the signed bundle, such as macOS permission prompts, and before a release.

# Pull requests

Every pull request follows [`CONTRIBUTING.md`](CONTRIBUTING.md) → Pull requests, and the **PR title, summary and type** check (`.github/workflows/pr-check.yml`, rules in `.github/scripts/check-pr.mjs`) enforces it:

- Title `type(scope): what changes`, where the type is one of `feat`, `fix`, `docs`, `refactor`, `perf`, `test` or `chore`. Add `!` for a breaking change.
- The body follows `.github/pull_request_template.md`. It has a real Summary and How it was tested, and exactly one box ticked under Type, matching the title.
- The check sets the `type: …` label and `breaking change`. Don't set those labels by hand: the check replaces them.

`main` is protected. Every change goes through a pull request that needs a passing check and the code owner's approval (`.github/CODEOWNERS`). The maintainer merges their own PRs with the admin bypass (`gh pr merge --admin`), and only when they ask.

# Widget development

For each new widget or update to an existing widget, create a dedicated branch and Git worktree from the latest `origin/main`. Implement and test that widget in its worktree, then push the branch and open one pull request targeting `main`.

Merge every widget PR intended for a release before signing. Sync a clean `main` checkout to the merged revision, run `npm test`, and prepare a fresh app from that checkout. For a public release, follow the release procedure below.

## Widget packages

Every widget with its own view is a package. The host reads all of its per-widget details from the package’s `widget.json`, which `src-tauri/package-core/src/manifest.rs` validates as the only validator.

Read [`docs/widget-packages.md`](docs/widget-packages.md) before building a widget or changing how packages load, talk to Dashledge or store placement state. It maps the code, the data flow, the trust tiers, the bridge and per-placement state, and lists the rules and recipes. For widget authors outside the project, [`widgets/README.md`](widgets/README.md) walks through building a package, and [`widgets/example/README.md`](widgets/example/README.md) is the reference that ships in the downloadable example. Keep both current when the manifest, the SDK or a capability changes. dashledge.com publishes both at `/docs` and `/docs/reference`, rebuilt from each release by `.github/workflows/site-rebuild.yml`, and `tests/author-docs.test.mjs` keeps their links and anchors working there and on GitHub.

### Plugins first

Dashledge is moving every widget to a true plugin system. A plugin is a package with a `plugin.` ID that Dashledge runs sandboxed. The user installs it, gives it a host address and a credential, and nothing outside its manifest is trusted.

- **Build each new widget that talks to a server as a plugin.** Make it declarative (`data`/`actions`), or give it a connector if it needs joins, WebSockets, state or long operations. Don't write a new Node collector for it. Collectors are only for widgets that need this Mac itself, such as its files, its CLIs or a native API.
- **Extend the platform instead of working around it.** When a plugin can't do something a collector could, add it to the host as a manifest field or capability, with its validation, tests and docs. Examples are a new auth form, a binary format or a capability. Don't reach for a collector.
- **The platform gives plugins these pieces. Reuse them:**
  - **Auth forms:** `bearer`, a custom header with an optional format, a query key, `basic` with a username, `emby-token`, `pve-token`, `login` sessions (cookie or token), and `lutron-leap` (a paired Lutron bridge over LEAP, through `dashledge.leap()`).
  - **`sources.types`:** one widget for several products, such as SABnzbd, NZBGet and qBittorrent, or Emby and Jellyfin, each with its own auth and Test.
  - **`sources.setup`:** the connection form's intro, steps, help link and field texts, per widget or type. The fields themselves follow the auth. Every widget with a connection tells the user where to find its address and credential there, never in its view or README alone.
  - **Several connections per placement.**
  - **The `images` capability:** posters and snapshots.
  - **The `stream` capability:** a WebSocket relayed to the view. Play live MSE video with `video.srcObject`; only where that throws (Chromium, so Windows) fall back to `URL.createObjectURL(mediaSource)`. A `blob:` media URL doesn't play in a sandboxed frame on the Mac.
  - **Connector commands:** `Dashledge.command` from the view to the connector.
  - **Binary connector I/O.**
  - **The `webview` capability:** a web page the user names, laid over the tile on the Edge (macOS and Windows).
- **Credentials stay in Rust.** Rust adds every credential and sign-in session, only on the connection's own origin. It scrubs any echo of it in replies, so connectors and views never see it. A package can't set `Authorization`, `Cookie`, `Host`, `X-Emby-Token`, `Proxy-Authorization`, `Content-Length`, content-coding or framing headers such as `Accept-Encoding`, or its own credential header.
- **Package rules live in `src-tauri/package-core/`**, a crate without Tauri that the app and the Plugin Directory registry's `dashledge-package` checker share. Change a manifest field, limit or archive rule there, with its tests, and keep `cargo build --manifest-path src-tauri/package-core/Cargo.toml --bin dashledge-package` working. The Plugin Directory's trust chain is in `docs/widget-packages.md` → Plugin Directory.
- **Migrating a bundled widget to a plugin** is its own branch and PR, like any widget. The PR says what happens to existing placements and saved connections.

### First-party and third-party plugins

Every plugin this project builds is **first-party**: Dashledge's own, built in [dgruhin-hrizn/dashledge-official-plugins](https://github.com/dgruhin-hrizn/dashledge-official-plugins) to the first-party spec in that repository's `AGENTS.md`. **Third-party** plugins come from outside authors through the Plugin Directory's review.

| | First-party | Third-party |
|---|---|---|
| ID | `plugin.dashledge.<name>`. The registry lists it only from a maintainer. | `plugin.<GitHub login>.<name>` |
| Source | `plugins/<name>/` in dashledge-official-plugins | The author's own repository |
| Release | Tag `<name>-v<version>`. CI packs it with `dashledge-package pack` and creates the GitHub release. | **Submit to Plugin Directory** on the unpacked widget's page, or `dashledge-package pack` |
| Listing | A maintainer's pull request to the registry | The author's pull request, reviewed by a maintainer |
| Rules | The first-party spec, enforced by that repository's CI | The validator's rules. The spec's look and behaviour are recommendations. |
| In the app | **by Dashledge** with a Dashledge badge in the Plugin Directory. Widgets labels it **Dashledge**. | **by** the author's login. Widgets labels it **Community**. |

- **Never build a plugin in this repository.** `widgets/example` is the third-party author template that ships in the downloadable example. It isn't a Plugin Directory plugin.
- **The first-party spec** requires, among other things:
  - a complete manifest: description, category, icon, semver version, `license`, `homepage` and `minAppVersion`;
  - Dashledge's look: the `ui` kit, `view.theme` and the native viewport;
  - a README, plus tests with recorded server replies that run in CI;
  - this file's widget design principles and settings rules.
- **The app derives first-party from the ID and the origin.** Only a Plugin Directory install, or a catalog entry, with a `plugin.dashledge.` ID shows as Dashledge (`isFirstParty` in `ui/marketplace.js`). A copy with that ID installed from a file or loaded from a folder stays Unverified or Unpacked.
- **A new platform piece a first-party plugin needs lands here first.** Merge it, release Dashledge, then raise the plugin's `minAppVersion` to that release.
- **Migrating a bundled widget** produces a first-party plugin in dashledge-official-plugins, plus a Dashledge PR that retires the bundled package and carries over its placements and connections.

### Package layout and the host

- Bundled widgets live in `widgets/packages/<kind>/` with `widget.json`, `view/`, and a Node `collector/`. Shared collector code lives in `widgets/packages/_shared/`. Installed packages are extracted to `<app_data>/packages/<id>/` and may not declare a collector.
- A package may carry its own design rules in `DESIGN.md` (for example `widgets/packages/parallels/DESIGN.md`). They apply only to that widget; follow them when changing it.
- To add or change a bundled widget, edit its package. Its title, category, icon, connection count, auth header, address label, Test routes, collector outputs and commands, display-name field, and native viewport come from the manifest. Don’t add per-kind cases to `widget_host.rs`, `connections/`, `model.js`, `widget-catalog.js`, `dashboard.js` or `editor.js`.
- Package views run in `sandbox="allow-scripts"` frames with an opaque origin. Never give a view same-origin access or reach into its document from the dashboard. Everything a view needs passes through the message bridge: `ui/package-bridge.js` on the host and `ui/package-sdk.js` in the frame. The bridge refuses commands and capabilities that the manifest doesn’t declare. Serve view files with the explicit `tauri://localhost` CSP from `widget_host.rs`; `'self'` blocks scripts in an opaque-origin frame.
- Views name a server with `Dashledge.displayName()`: the connection name the user typed, else what the server reports at `displayName.serverField`, else the address’s host. Never hardcode a server or host name in a view or collector.
- A new capability needs a `Permission` in the manifest, a line in the install sheet (`ui/package-manifest.js`), a gated command in the bridge, an SDK entry, declarations in `widgets/example/dashledge.d.ts`, and a section in `widgets/example/README.md`. `tests/package-dev-tools.test.mjs` checks that the declarations match the SDK.

## Rules for widgets, plugins and the host

These rules come from security reviews of Dashledge. A plugin is untrusted code: assume its author wants the user's credential, files or attention, and check each change against that. `scripts/check-rules.mjs` enforces the rules marked with a rule ID, on the lines a change adds or removes. The rest are for the author and the reviewer.

### Credentials and requests

- **Every byte a package gets back from a request that carries the credential is scrubbed.** That covers text, binary bodies, headers, WebSocket frames and image bytes. Use `scrub` for text and `Masker` for bytes. A new reply path adds masking and a test that an echo comes back masked.
- **Rust owns the request's framing.** Package-set headers go through `forbidden_header`. Grow that list; don't shrink it. Content codings, ranges and connection headers stay Rust's, so a reply can't arrive compressed or split past the scrubber. Removing a guard needs a stated reason (`guard-removed`).
- **Values that fill a path refuse path steps.** Route placeholders, image segments and stream params refuse `.`, `..`, `/`, `\` and `%` escapes of them. Use `fill` and `image_segment`; don't hand-roll a URL from view input.
- **Redirects stay refused and TLS stays on** (`tls-off`). A self-signed server is trusted through its connection's saved CA, for that origin only. Errors are fixed text, never a URL that may carry a key.
- **Everything a package can start has a limit:** bytes per reply, requests in flight, open sockets, queued work and time. A close that races an open must win, and stopping a package stops everything it started. Queues a package or server can feed are bounded (`unbounded-queue`).
- **Native objects are released on every path.** Anything from an IOKit or Core Foundation `Create` or `Copy` call is released, including in loops that only count devices.

### Package frames and the bridge

- **Frames are `sandbox="allow-scripts"` only** (`same-origin-frame`), and the host never reaches into one.
- **Every bridge message is checked twice:** `event.source` must be a registered frame, and the manifest must declare the permission.
- **A view changes only its own page.** Anything that changes what the Edge or the Mac shows needs the frame on screen (`onScreen`): turning pages, opening the page selector or a sheet, focusing the window, speaking. Anything that interrupts the user also needs a user action in that frame (`touchedRecently` or `focused`). A view has at most one sheet open at a time.
- **Every new message type or capability gets a test that it is refused when it should be** (`bridge-tests`).
- **HTML goes in as text or built nodes** (`html-sink`). Markup from a server, a package or the user is parsed into an inert `<template>` and rebuilt from an allowlist, as `renderRelease` in the Emby plugin's `plugins/emby/view/view.js` (dashledge-official-plugins) does.
- **Views have no network** (`view-network`). They use `data`, `actions`, `images`, `stream` or a connector command, so Rust adds the credential.
- **Package text never passes for Dashledge's own.** A sheet or prompt that shows a package's title or text also shows its tier: Dashledge, Community or Unverified.

### Package files and the Plugin Directory

- **Package rules live in `package-core` only**, shared by the app and the registry's checker.
- **An archive or folder is refused** if it has links (including in folders the reader skips), names that differ only in capitals, or paths outside the package. A view is served only the files that were checked.
- **A manifest, archive, grant or SDK change updates the author docs** in the same change (`docs-with-rules`).
- **No plugin is built in this repository** (`no-plugin-here`).

### Native code and collectors

- **Processes start from an argument list, never a shell** (`shell`). AppleScript is fixed text, with data passed as arguments (`osascript-data`).
- **Credentials reach a collector on stdin only.** They never go in argv, the environment, logs (`secret-log`) or the repository (`secret`).
- **A settings file that fails to parse falls back to defaults.** It never stops the app from launching.
- **A collector's child processes stop with it.** A native call that can hang gets a timeout.
- **Per-widget details come from `widget.json`** (`per-kind-case`).

### Checks before a commit and a merge

- **Hooks:** the hooks in `.githooks/` are opt-in. Turn them on with `npm run hooks`; maintainers and agents working here always do.
  - **`pre-commit`** runs the JavaScript tests, plus the `package-core` tests and checker build when those change.
  - **`commit-msg`** runs the rules check on the staged change.
  - **`pre-push`** runs `npm test` when Rust changed.
  - Never skip them with `--no-verify`. Fix the finding, or opt out with a reason.
- **Errors and warnings:** a line rule fails the check. `// rules-allow: <rule> <reason>` on the line, or the line above it, opts out of one, and the reviewer judges the reason. Rules about the whole change only warn: `bridge-tests`, `boundary-tests`, `docs-with-rules` and `guard-removed`. They show as annotations on the pull request for the reviewer to weigh. A `Rules-Allow: <rule> <reason>` commit trailer silences one.
- **CI:** every pull request runs **Tests and rules** (`.github/workflows/ci.yml`): the rules check, `npm test` on macOS, and a Linux build with the Rust tests. **PR title, summary and type** runs too. Both workflows must pass before the maintainer merges.
- **Building off the Mac:** native code that only the Mac has stays behind `cfg(target_os = "macos")`. A Rust `extern` that links to Objective-C or to a Mac framework gets a stand-in in `src-tauri/src/native_stubs.rs` that answers the way the Mac does when the feature is unavailable. The Linux job builds and tests that. A widget package that needs the Mac itself lists `"platforms": ["macos"]` in its `widget.json`, so other systems leave it out.
- **Reviewing a widget or plugin change:** try it as a hostile package would.
  - Echo the credential back from the server.
  - Send `..` in a route value.
  - Post the bridge message from a hidden page, in a loop.
  - Ship two files that differ only in case.
  - Run it for a day and watch memory.

## Widget design principles

- **Choose what gets noticed first.** On a music deck it is the current track and playback controls. On a CPU tile it is the reading and its unit. On a photo page it is the photographs. Give that content the strongest visual emphasis. Move settings, history, and occasional actions into a clearly reachable secondary view.
- **Compose for the available space.** Follow the full-screen rendering rule below. Use the wide Edge for related content side by side, as Mail & Calendar does. In a narrow tile, stack panes, show one pane at a time, or drop secondary details before reducing reading size. Keep the primary action reachable with long titles and real data.
- **Preserve the source’s identity and meaning.** Use available album covers, posters, avatars, and service colors. Reserve the same space for a fallback when artwork is missing. Render Slack names, mentions, and thread structure as people recognize them. Related widgets should share controls and message rendering so a user can move between them without relearning the interface.
- **Design for a fingertip at desk distance.** Use legible, high-contrast type and hit areas at least 44 × 44 CSS pixels on the Edge, including pagination and icon buttons. Center the glyph inside its hit area. Label icon controls for accessibility, show pressed and keyboard-focus states, preserve bezel navigation, and use the shared touch keyboard for text entry.
- **Keep live views steady.** Use tabular digits and reserve space for the expected precision and unit so a changing reading cannot shift its neighbors. Animate toward the latest sample and distinguish zero, idle, and unavailable data. Preserve selection and scroll position across refreshes. Honor reduced motion and give continuously moving galleries a pause control. Never put a CSS gradient on or behind content that changes every frame, or make canvas gradients or `shadowBlur` in a frame loop: inside Dashledge each gradient paint is expensive enough to drop a view to about one frame a second. See `docs/widget-packages.md` → Rendering performance.
- **Make first use and waiting actionable.** An empty Shortcuts tile offers “Choose shortcuts.” A disconnected service should offer its connection action. Distinguish loading, an empty result, and failure. For large collections, show a usable first page as soon as it arrives, reuse cached results, and load visible artwork independently. Keep each placement’s display choices with that placement.

When reviewing a widget PR, exercise its main task in the full Edge viewport and a compact placement. Try a long real-world label, a missing or empty input, and a live refresh where applicable. Check that the user can still read the primary content, tap the intended control, and return to where they were.

## Widget settings

- **Use Settings' type and spacing scale.** Every size, line height, gap, padding and chip in Settings comes from the tokens at the top of `ui/settings.css`, and [`docs/settings-design.md`](docs/settings-design.md) says which role uses which. Measure a Settings change against it on every tab it touches: font sizes on the scale, 16px between blocks, no text closer than 8px to a control, and 26px chips.
- **Put each choice where its effect is clear.** A widget's page in Widgets manages its named connections and defaults. Studio holds the author tools: the example, unpacked folders and package files. Connections lists everything Dashledge can reach in one place: saved connections grouped by server, shared accounts, and macOS permissions (`ui/connections-view.js`, `access.rs`). A new shared account or macOS permission gets a row there, with the widgets that use it. Shared accounts are edited only there: a widget page says which account it uses and links to Connections, and the Edge’s Connect buttons for accounts and permissions open it. Pages & layouts configures a specific page and section. A gear on the live widget edits that same placement. Identify the scope in the editor, especially when changing a default or disconnecting a shared account.
- **Reuse the same editor across entry points.** Follow Apple Photos and Mac Shortcuts, which open the same configuration interface from the layout editor and the display. Start with the placement’s saved values. Give a new placement useful defaults and offer setup immediately if it needs a source or selection to work.
- **Use controls that show the choice.** Use named source pickers, grouped calendar or album lists, and visual samples for appearance settings. Show ordering for pinned shortcuts. Make selected items easy to identify and find again in large libraries. Support the shared touch keyboard on the Edge and ordinary typing in desktop Settings.
- **Make saving predictable.** Keep multi-step edits in a draft. Save applies the draft to the indicated scope and updates the widget. Cancel discards it. For immediate controls such as swapping panes, reflect the change immediately and remember it for that placement. Keep independent placements and their explicit overrides intact when editing one of them.
- **Explain missing prerequisites at the control.** Identify the account, permission, or source needed and offer the relevant Connect, Allow, Test, or Retry action. Preserve the draft across recoverable failures. Keep credentials in the existing connection store and out of layout data and previews.

For a settings change, configure two placements differently, edit one, cancel a second edit, then reopen the app. Verify both placements retained their intended values. Exercise each supported settings entry point and the disconnected or permission-denied state when applicable.

# Cutting a public Dashledge release

1. **Prepare and merge.** Choose the stable version and run `node scripts/release-version.mjs <version>` from the repository root to update the Node, Cargo, and Tauri manifests and lockfiles together. Use the normal Git and GitHub PR workflow to push and merge the version bump and every intended widget change. Confirm both the changes and the version on GitHub’s `main`, then fast-forward the clean local `main` checkout in `~/edge-workbench`.
2. **Publish.** Run the existing command directly in Mac Terminal on Apple Silicon:

   ```sh
   ~/edge-workbench/scripts/release-mac.sh
   ```

   Use this command for every public release. Never create a per-widget or per-version wrapper, including one that combines PR preparation with publishing. The script reads the version from the local checkout, clones GitHub’s `main`, runs the tests, builds the public app without personal Run-DMD artwork, signs with the HORIZN INC Developer ID, notarizes and staples the app, and uploads the ZIP and checksum.
3. **Verify publication.** Confirm that GitHub’s `releases/latest` endpoint returns `v<version>` and lists both `Dashledge-v<version>-macOS-arm64.zip` and its `.sha256` file. Then report the published release URL. Dashledge checks this same endpoint for updates.
4. **Windows and Linux.** Publishing the release starts **Windows and Linux packages** (`.github/workflows/packages.yml`), which builds from the release's tag and attaches these, each with its `.sha256` file:
   - `Dashledge-v<version>-windows-x64-setup.exe`;
   - `Dashledge-v<version>-windows-arm64-setup.exe`;
   - `Dashledge-v<version>-linux-x64.AppImage`;
   - `Dashledge-v<version>-linux-x64.deb`;
   - `Dashledge-v<version>-linux-x64.rpm`;
   - `Dashledge-v<version>-linux-arm64.AppImage`;
   - `Dashledge-v<version>-linux-arm64.deb`;
   - `Dashledge-v<version>-linux-arm64.rpm`.

   It also signs each `.sha256` file into a `.sha256.sig`, which the app checks before it installs an update (`docs/maintaining.md` → Update signing). It takes about 15 minutes. Until those files are there, Windows and Linux copies of Dashledge aren't offered the update. Confirm the run passed and the twenty-four files are listed (each package, its `.sha256` and its `.sha256.sig`), or rerun its failed jobs. The Windows installers aren't signed yet.
5. **winget.** Once winget is set up (below), the same run's **Submit to winget** job opens a pull request in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) that adds the new Windows installers, x64 and Arm. Microsoft's checks run on it, then a winget moderator or bot merges it, often within a day or two. Confirm the job passed and report the pull request's link. If Microsoft's checks fail, the pull request says why. Once that job has run, rerun only it, never the build or attach jobs: a rebuilt installer has a different hash from the one winget recorded, and `winget install` refuses it until a new winget pull request goes in.

**Setting up winget** is a one-time step, after the first release that carries the Windows installer:

1. In the account that will submit, fork `microsoft/winget-pkgs` and create a classic personal access token with only the `public_repo` scope.
2. Submit the first version by hand, with the package identifier `Dashledge.Dashledge`: `komac new` or `wingetcreate new`, given the release's `Dashledge-v<version>-windows-x64-setup.exe` URL. Wait for it to merge.
3. In this repository's **Settings → Secrets and variables → Actions**, add the secret `WINGET_TOKEN` with that token and the variable `WINGET_IDENTIFIER` set to `Dashledge.Dashledge`. Until the variable exists, the job is skipped.
4. Add `winget install Dashledge.Dashledge` to the README's Windows install steps.

If a push or merge is blocked, identify the pending branch or PR and the GitHub error so work can resume at that step. If the changes are merged and the current shell lacks signing or notarization access, give the user the exact Mac Terminal command above.

# Personal Dashledge macOS builds

Test the changes and prepare the integrated app with `scripts/package-mac.sh --prepare-only`. Use the build's actual output directory and preserve the user's bundled Run-DMD card when preparing their personal build.

For signing and installation, use the repository's `scripts/sign-mac.sh` with the absolute path of the prepared app. For the default output directory, run this command in Mac Terminal.

```sh
~/edge-workbench/scripts/sign-mac.sh "$HOME/edge-workbench/dist/Dashledge.app"
```

Use the actual output directory of the merged build. The script uses the HORIZN INC Developer ID, signs and verifies the bundled Node runtime and app, writes the ZIP, installs into /Applications, and relaunches Dashledge.

If the build shell cannot access the Developer ID, leave the prepared app ready and provide the single pasteable command for the user's Mac Terminal. An ad-hoc signature does not complete this workflow. Confirm the installer reported `Installed and opened /Applications/Dashledge.app` before reporting success.

## Full-screen widget rendering

Render new full-screen widgets directly at the Edge or preview window’s actual viewport size. Scaling a 1920 × 540 dashboard to 2560 × 720 magnifies already-rendered text by 4/3 and can soften glyphs. Use responsive layout and typography to achieve the desired physical size.

- In `ui/dashboard.js`, route the standalone widget through `data-native-viewport`. The shared `fitDashboard` in `ui/general.js` sets the frame to the destination width and height, positions it at the origin, and clears the scaling transform. Embedded widget frames should fill that viewport. Let the browser handle display pixel density.
- Full-screen pages are edge-to-edge, with zero outer border and corner radius. When switching to a split page, restore its existing reference-canvas layout.
- When changing widget sizing, verify through both `edge.html` and `preview.html`. At 2560 × 720, check that the dashboard and any full-screen inner frame measure 2560 × 720 CSS pixels for a host of that size, have no scaling transform, and receive taps at the displayed control coordinates. Also check a resized preview and the transition back to a split page.

## Touch keyboard

Use Spotify’s full-screen search keyboard for text entry on the Dashledge touch display. Open it with `openTouchKeyboard` from `ui/search-keyboard.js`. Spotify, Apple Music, and Slack share this entry point and the keyboard sheet styles in `ui/spotify.css`.

Keep the input and task content on the left and the four-row keyboard on the right on the Edge. Preserve Shift, symbols, Backspace, Space, caret and selection editing, physical keyboard input, and touch targets of at least 44 CSS pixels on the Edge. Give the primary key the action’s name, such as Search or Follow. When changing the keyboard, exercise a touch submission and a physical Enter submission through a consuming widget.
