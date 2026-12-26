# Architecture

Campo-Deck is built as ports and adapters (hexagonal architecture). Dashledge, which it comes from, isn't laid out this way everywhere; code is moved over step by step, each step with its tests. New code follows these rules from the start.

## The rules

1. **The core decides and touches nothing.** It holds the rules of a feature and the traits (ports) that name what the feature needs. It uses no HTTP, file, program, database, clock or window. It gets the time as a value.
2. **An adapter does one thing the core asks for**, by implementing its port: the Mac's sensors, a file, a device on the network. It holds no rule of the feature.
3. **Requests come in through adapters too.** A route, a Tauri command or a widget's message turns its input into a call to a port and the answer back.
4. **One place puts them together**, and it's the only one that knows them all.
5. **Dependencies point inwards.** The core names no adapter, and an adapter of one side names none of the other.
6. **The core is tested with stand-ins**, without the Mac, the network or waiting. An adapter has a test of its own against the real thing where that can run.

## Where it stands

| Part | Core | Adapters | Put together in |
|---|---|---|---|
| Keys, focus, sensors | `src-tauri/src/helpers/core/` | in: `routes.rs`, `http.rs`; out: `macos/` | `helpers/mod.rs` |
| Mixer | in the program itself, `src-tauri/mixer/` | `helpers/macos/mixer.rs` starts it | `helpers/mod.rs` |
| Pairing with a device | `src-tauri/src/pairing/core.rs` | in: the commands in `mod.rs`; out: `device.rs`, `network.rs` | `pairing/mod.rs` |
| Connections | `src-tauri/src/connections/address.rs`, `credentials.rs` | in: the commands in `mod.rs`; out: `client.rs`, the vault | `connections/mod.rs` |
| Requests of packages | `src-tauri/src/package_connector/reach.rs`, `credential.rs` | `package_connector.rs`, not split further yet | `package_connector.rs` |

`tests/architecture.test.mjs` checks the direction of these dependencies. Add a part to it when it moves over.

## The app and its widgets

The app has the general abilities: finding a device on the network, pairing with it and keeping its key and certificate, requests with credentials, and the parts of the Mac that a widget can name in its manifest. It knows no single device or service. What a lamp, a key pad or a chat is lives in its package, and a package reaches the outside only through what its manifest declares.

A package follows the same rules inside:

- **`connector.js`** must be one file, so it has sections, each using only those above it: the logic without requests, the use cases with a port as an argument, the adapter that sends requests, and the wiring with `dashledge.*`.
- **The view** keeps its state and rules in a module without the DOM; another one draws them and passes taps on.
- Its tests give the use cases a stand-in for the port.

## Names

The visible name is Campo-Deck. `window.Dashledge`, `dashledge.*`, the bundle identifier, the data folder, the keychain entries and the programs inside the app keep their names, so that widgets for Dashledge run and settings, permissions and connections stay.
