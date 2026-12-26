# Maintaining Dashledge

These steps are for the maintainer. They sign with the HORIZN INC Developer ID, notarize with the maintainer's Keychain profile and publish GitHub releases, so they won't work from a fork. To work on Dashledge yourself, see [Development](../README.md#development) in the README and [`CONTRIBUTING.md`](../CONTRIBUTING.md).

## Build and sign a personal copy

Develop each widget in its own Git worktree and branch from the latest `origin/main`. Test it there and open one pull request per widget targeting `main`. Once all widget PRs for the release have merged, sync a clean `main` checkout and run the following commands. You can run the signing step in a separate Mac Terminal session.

```sh
npm test
./scripts/package-mac.sh --prepare-only
./scripts/sign-mac.sh "$PWD/dist/Dashledge.app"
```

The signing script signs the app and its bundled runtime, verifies them, creates the release ZIP, and installs and opens the app. If you built in a custom output directory, pass the path to that directory’s app. For a personal build with a bundled Run-DMD card, set `RUNDMD_IMAGE` to your card image when preparing the bundle.

## Publish a macOS release

Run `node scripts/release-version.mjs 0.6.0` with the intended version, then merge the version changes and release content into main. From Mac Terminal run `./scripts/release-mac.sh`. The command checks out main, runs the JavaScript and Rust tests on the same Apple Silicon Mac that builds the app, signs with the HORIZN INC Developer ID, and notarizes using the `ember-notary` Keychain profile. It publishes the Apple Silicon ZIP and SHA-256 checksum under the matching version tag and verifies GitHub marks it Latest.

The authenticated GitHub CLI account needs permission to publish releases. Set `DASHLEDGE_NOTARY_PROFILE` to use a different notary profile. Public builds omit personal Run-DMD artwork. Publishing the release also starts **Windows and Linux packages** (`.github/workflows/packages.yml`). It builds from the release's tag and, in about 15 minutes, attaches `Dashledge-v<version>-windows-x64-setup.exe`, `Dashledge-v<version>-windows-arm64-setup.exe`, `Dashledge-v<version>-linux-x64.AppImage`, `Dashledge-v<version>-linux-x64.deb` and `Dashledge-v<version>-linux-x64.rpm`, and the same three Linux packages as `linux-arm64`, each with its `.sha256` and `.sha256.sig` files. The Arm installer is built on GitHub's Windows 11 Arm runner, and the Arm Linux packages on its `ubuntu-24.04-arm` runner. Until they're attached, Windows and Linux copies aren't offered the update, so check that the run passed. The Windows installers aren't signed yet. Once winget is set up, the same run's **Submit to winget** job opens a pull request in microsoft/winget-pkgs. [`AGENTS.md`](../AGENTS.md) → Cutting a public Dashledge release says which jobs are safe to rerun: once **Submit to winget** has run, rerun only it, since a rebuilt installer no longer matches the hash winget recorded. Publishing the release rebuilds [dashledge.com](https://github.com/dgruhin-hrizn/dashledge-site) on its own: `.github/workflows/site-rebuild.yml` calls the site's Vercel deploy hook, stored in the `VERCEL_SITE_DEPLOY_HOOK` secret, so the site's metadata and demo pick up the new version. To rebuild the site by hand, run **Rebuild dashledge.com** from the Actions tab.

## Refresh the README screenshots

The screenshots in `docs/screenshots/` show the app's own `ui/` in Chromium at 2560 × 720, with a stand-in for the Rust side that answers with made-up data. Never use readings, names or addresses from a real home.

## Update signing

Dashledge on the Mac trusts an update by its HORIZN INC Developer ID signature. The Windows installer and the Linux packages aren't code-signed, so each release signs their checksums instead:

- The release attach job in **Windows and Linux packages** writes `<asset>.sha256.sig` beside each `<asset>.sha256`: the base64 Ed25519 signature of the checksum file's exact bytes (`scripts/sign-update.mjs`).
- The app checks that signature against the public key in `src-tauri/update-key.pub`, which is compiled into it, then checks the download's SHA-256 against the signed line, which also names the file.
- The private key is the `UPDATE_SIGNING_KEY` secret of the repository's `update-signing` environment, which deploys only from `v*` tags, so only a release's attach job can read it. The maintainer's Keychain holds a backup: the generic password **Dashledge update signing key**, account `dashledge-releases`, stored as base64 of the PEM (`security find-generic-password -s 'Dashledge update signing key' -w | base64 -D`).

To replace the key, generate a new Ed25519 key, put its PEM in the environment secret and the Keychain, and its raw 32-byte public key in base64 in `src-tauri/update-key.pub`. Release that app with the **old** key still in the secret, so existing copies trust it, then switch the secret to the new key. Copies older than that release can't verify updates signed with the new key; their users download the next release by hand.
