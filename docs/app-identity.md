# App identity and the master → og transition

Tine's app identifier (`page.tine.Tine` for the released app) keys everything a
user's install owns outside their graph. That covers the app-data dir
(`~/.local/share/<id>` on Linux), the config dir (`~/.config/<id>`, window
geometry), the WebKitGTK localStorage inside the app-data dir, the Linux desktop
entry and Wayland `app_id`, the single-instance lock, and on Android the
application id. Master ships stable **Tine**; og ships **Tine Beta**, a separate
app with its own settings and a `beta` updater channel. Stable never sees Beta
updates, and Beta never installs stable releases (both notifier and installer
validate through `checkedBetaUpdate` in `src/update.ts`); Beta publication is a
prerelease and never becomes GitHub's `latest` release.

On Linux the `.deb` and `.rpm` name their command, icons, desktop entry
(`Exec=`, `Icon=`) and man pages after the identity's `linuxBinaryName` (`tine`,
`tine-beta`), so the two apps' packages share no file and install next to each
other with no package relation. The AppImage is built in the same step, so its
internal binary, icon and desktop entry carry the name too (it has no man
pages); how it is started does not change. `scripts/build-release-bundles.mjs` passes the name to the bundler
(which renames the built binary to it); every other build keeps
`target/release/tine`. The release build compares its packages with the latest
stable release's (`scripts/check-linux-package-paths.mjs`).

The internal switch key remains `experiment`. Its Beta identity is new: the
former experiment identity never shipped, so there is no migration from it.

Beta uses amber `#e8890c` masters (`docs/app-icon-beta.svg` and
`docs/app-icon-beta-macos.svg`), with only the background fill changed from the
stable masters. Regenerate with `node scripts/render-beta-icons.mjs` (Playwright
Chromium and Python Pillow required); it uses the shared renderer, Tauri icon
tooling and macOS ICNS renderer, including opaque iOS assets in
`src-tauri/icons-beta/ios`. The stable iOS set remains untouched.
Use `node scripts/render-beta-icons.mjs --ios-only` to regenerate just that set.
`docs/app-icon-nightly.svg` is reserved for a possible nightly identity and is unused.

Desktop seeding still reads only stable Tine's compatible settings and leaves
stable data intact. The local deploy destination remains `~/research/tine-og`.
Beta release versions use `X.Y.0-beta.N` (N = 1–999), with the Android code
mapping and packaging checks in `scripts/release-policy.mjs`; numeric versions
remain accepted for the current campaign build and stable tooling.

## The switch

`src-tauri/app-identity.json` is the only place either identity is written:

```json
{ "ship": "experiment",
  "identities": {
    "release": {
      "identifier": "page.tine.Tine", "productName": "Tine",
      "androidApplicationId": "page.tine.app", "deployName": "tine", "linuxBinaryName": "tine", "iconDirectory": "icons",
      "ios": {
        "displayName": "TineOutline", "appStoreAppleId": "6804403687",
        "provisioningProfileSecret": "IOS_MOBILE_PROVISION",
        "shareExtensionProvisioningProfileSecret": "IOS_SHARE_EXTENSION_MOBILE_PROVISION"
      }
    },
    "experiment": {
      "identifier": "page.tine.TineBeta", "productName": "Tine Beta",
      "androidApplicationId": "page.tine.beta", "deployName": "tine-og", "linuxBinaryName": "tine-beta", "iconDirectory": "icons-beta",
      "ios": {
        "displayName": "Tine Beta", "appStoreAppleId": "6832052325",
        "provisioningProfileSecret": "IOS_BETA_MOBILE_PROVISION",
        "shareExtensionProvisioningProfileSecret": "IOS_BETA_SHARE_EXTENSION_MOBILE_PROVISION"
      }
    }
  }
}
```

To flip it, run `node scripts/set-app-identity.mjs release` (or
`experiment`). The script rewrites the switch and the files derived from it:

| Derived place | How |
|---|---|
| `src-tauri/tauri.conf.json` `identifier`, `productName`, main window `title` | rewritten by the script; `src-tauri/build.rs` refuses to compile when they disagree with the switch |
| Desktop bundle/window/tray icons and Linux runtime desktop icons | `iconDirectory` selects the bundle icon list and `build.rs` emits `TINE_ICON_DIRECTORY` for embedded Linux PNGs |
| Android launcher/adaptive icons | the derived Gradle `tineIconDirectory` adds Beta resources to both build types, overriding the stable main resources only for Beta |
| iOS plists, app and Share Extension entitlements, native Swift group/container/notification/Spotlight identifiers | `IOS_IDENTITY_FILES` in the front door derives them, including display and iCloud folder names; `iosIdentity()` derives the extension bundle ID, App Group and iCloud container from `identifier` |
| Generated iOS project and export options | `prepare-ios-project.mjs` selects the identity's opaque iOS icon catalog, app and extension bundle IDs and their separate profiles; `ios-native-integrations.mjs` adds the matching extension target |
| iOS TestFlight workflow | `ios-distribution-inputs.mjs` checks tag/version/identity agreement before signing and selects the profile secret names and App Store Connect app ID from the switch |
| iOS Welcome and folder-refusal messages | `APP_IOS_DISPLAY_NAME` in `src/appIdentity.ts` supplies the selected display name to the localized catalogs |
| Rust code (`app_identity.rs`, `linux_window_identity.rs`, the seed) | `build.rs` emits `TINE_APP_IDENTIFIER`, `TINE_PRODUCT_NAME` and `TINE_RELEASE_IDENTIFIER` |
| Release filenames (`scripts/release-layout.mjs`) | derive from `productName`; whitespace becomes `-` for GitHub assets, while `sourceAssets` names Tauri outputs verbatim |
| Android `applicationId` (`src-tauri/gen/android/app/build.gradle.kts`) | rewritten by the script; the Kotlin `namespace` stays `page.tine.app` |
| Deploy destination (`scripts/deploy.sh`) | `~/research/<deployName>` |
| Command and icon names in the Linux `.deb`, `.rpm` and AppImage; man-page names in the `.deb` and `.rpm` | `linuxBinaryName` |
| Native E2E journeys | `scripts/lib/app-identity.mjs` (`APP_ID`, `IDENTITY`) |
| Flatpak (`.github/workflows/flatpak.yml`) | `flatpak/` carries the released identity; `scripts/derive-flatpak-identity.mjs` derives the app id, `Name=`, metainfo `<id>`/`<name>`/`<releases>` and every install path for the identity the tree ships (the Beta bundle is `page.tine.TineBeta`, so it installs beside a stable Tine Flatpak with its own `~/.var/app/<id>/` data). The workflow's `identity` input must equal `ship`; a mismatch is refused |

Android release preparation (`scripts/release-workflow-inputs.mjs android-config`)
uses the committed Gradle Kotlin namespace for Tauri's Java source lookup in the
ephemeral runner checkout. It keeps the switch-derived Gradle `applicationId`.
`build.rs` accepts that namespace only on Android and verifies `applicationId`
against the switch. Direct Android `cargo check` keeps the canonical desktop
config; desktop builds require the selected desktop identifier.
The Android version code uses `releaseVersion`, including the Beta sequence.

Release staging copies signed bundles without changing their bytes. Only zsync
headers (`Filename` and `URL`) are changed to the canonical published AppImage
name, preserving the binary checksum payload. The workflow's embedded AppImage
update pattern, Windows portable lookup, APK name, updater manifest and publisher
all consume the same layout. Beta updates remain restricted to the `beta` release.
`scripts/test-release-identity.mjs` drives staging and assembly for both ships.

The Beta Flatpak bundle is published with the other Beta assets as
`Tine-Beta_<version>_x86_64.flatpak` (`flatpak-x64` lane in
`scripts/release-layout.mjs`; `release.yml` calls `flatpak.yml` with
`identity: experiment`). It is a manual download: updates mean installing the
next bundle, and `latest.json` never references it.

A few identity-bearing places need no file of their own:

- The iOS bundle id is Tauri's `identifier`. No `gen/apple` project is
  checked in.
- iOS Betas use the separate TestFlight-only **Tine Beta** app
  (`page.tine.TineBeta`, App Store Connect **TineOutline Beta**, 6832052325).
  Stable uses **TineOutline** (`page.tine.Tine`, 6804403687). Both install
  together. Beta uses `group.page.tine.TineBeta` and
  `iCloud.page.tine.TineBeta`; stable keeps `group.page.tine.Tine` and
  `iCloud.page.tine.Tine`. The workflow has no `beta_as_release` fallback:
  retaining it would allow a Beta to replace the App Store app again.
  Marketing versions remain `X.Y.Z`, stripping `-beta.N`; Tauri prefixes the
  Actions run number with that version for `CFBundleVersion`.
- The Linux window class, Wayland `app_id` and runtime `.desktop` file come
  from `TINE_APP_IDENTIFIER`. Tauri's deb/rpm launcher filename uses the
  product name. When that packaged launcher is present, the runtime app-ID
  entry has `NoDisplay=true`: it supplies Wayland icon lookup without adding
  another app-grid launcher. Existing Tine-managed entries are updated too;
  user-owned entries are preserved. An unpackaged run with no product-named
  package launcher restores the runtime entry's visibility.
- The Cargo binary is `tine` in both settings; only the deploy name differs.

A desktop keyboard shortcut or dock pin bound to `page.tine.Tine.desktop` does
not apply to a Beta build, because its window reports
`page.tine.TineBeta`. It applies again once the switch ships `release`.

`node scripts/set-app-identity.mjs --check` exits 1 if any derived file has
drifted. `src/appIdentity.guard.test.ts` enforces the switch. It checks that
every derived file matches it, that both settings round-trip, and that the
release identity is the one master ships. It also checks that no source file
outside the derived set and this front door spells either identifier or
"Tine Beta".

## iOS Beta first launch

Tine Beta starts on Welcome with fresh settings and no remembered graph. Its
local Documents folder, iCloud Drive folder and share inbox are separate from
stable's. It cannot see stable's settings or `iCloud Drive → TineOutline`;
the desktop config seed never runs on mobile. Open or create a graph under
`On My iPhone/iPad → Tine Beta` or `iCloud Drive → Tine Beta`. To try existing
notes, copy the graph into one of those Beta folders using Files. The copy is
independent of the original. Existing TestFlight data under the stable identity
stays with TineOutline and is not automatically imported.

The old TineOutline TestFlight invitation belongs to the stable app record;
the new app needs its own testers and invitation. See
`docs/APPLE-DISTRIBUTION.md` for signing and delivery.

## What the released identity finds in a master user's dir

These are the entries master writes in its app-data dir, and how og treats
each one. The inventory was taken from master `6c380173` and checked on a dir
written by master's own binary (`scripts/og-identity-transition.mjs`). None is
rewritten into another format, and none is deleted or made into an error.

| Entry | Class | Notes |
|---|---|---|
| `tine-settings.json` | read as-is | Same file and keys. og preserves keys it does not know (`link_autocomplete_policy`, theme composition, …) when it saves. `last_graph_path` / `known_graphs` open master's graph. |
| `sessions/<graph>-<fnv>.json`, `…-workspaces.json` | read as-is | Same FNV naming and v1 workspace validator: tabs and last page come back. |
| `sessions/<graph>-<fnv>-notices.json` | read/write as-is | Query-crossing dismissals are device-local and keyed by graph, including live graph switches. The old global OG boolean is ignored. Unknown dismissal keys and fields survive writes. |
| `plugins/<id>/<version>/` | read as-is | Same package layout. |
| WebKit localStorage (`localstorage/`, `storage/`) | read as-is | Same origin and keys (`tine.graphPath`, theme, shortcuts, sidebar, recents). |
| `.window-state.json` (config dir) | read as-is | tauri-plugin-window-state. |
| `diagnostics/process.lock`, `session-active` | read as-is | Same semantics. The single-instance lock stops master and og from running at once. |
| `diagnostics/*.jsonl` | disjoint | og writes `history.jsonl`; master's `current`/`previous` files are left alone. |
| `backups/<graph>/<stamp>/` schema 3 | read as-is, never pruned | og-B (ADR 0062) wrote the same schema-3 layout, marking its own with `"writer": "og"` (master ignores the field). Since ADR 0074 og writes no new folders. It still lists and restores master's snapshots and its own older ones, and its keep-count prunes only its own and schema-2 ones: `backup::is_foreign_snapshot`. Master's keep-count counts every folder there, og's older ones included. |
| `backups/<graph>.zips/<name>.zip` schema 5 | og-only | ADR 0074: og's launch and safety snapshots, one zip each. Master never opens this folder (it reads only `backups/<graph>/`), so master neither lists, restores nor prunes them, and a rollback to master keeps them untouched. og's keep-count counts its own zips and its own older folders together (`backup::maintain_locked`). |
| `backups/<graph>/.partial-*` | cleaned | A crashed, never-published schema-3 snapshot. Whichever Tine runs cleans it; the single-instance lock means it is never a live one. |
| `backups/<graph>.zips/.partial-*.zip` | cleaned by og | A crashed, never-published zip. og removes it only while holding that folder's lock file `lock`, so it is never another writer's live one. |
| `direct-files-projections/`, `direct-move-recovery/`, `conflict-capsules/`, `mediakeys/`, `hsts-storage.sqlite`, `WebKitCache/` | master-only | og has no reader and never opens them. They are byte-identical after an og run. |
| `concord-ledger/<root>/` | **conflict (open)** | Same path and schema number, but a different layout. Each build's prune deletes the other's pin files. See Open items. |

Inside the graph dir, master writes these `.tine*` entries, and og treats them
as follows:

- `logseq/.tine-trash/` and `assets/.tine-restore-recovery/` are shared.
  og reads both; its deletions go to `logseq/.recycle`, so `.tine-trash` only
  holds older ones.
- `.tine-sync/` (left by Managed Storage, which no longer exists) is read by neither build and
  left alone.
- The write-probe sentinels (`.tine-capability-*`, `.tine-write-probe-*`) are
  transient.

Opening a graph writes nothing into it on either build, and the differential
checks that the whole graph dir is byte-identical.

Rollback (C) means master opens a dir og has used with the user's config
intact. It holds because og writes only the shared formats above, in the same
layout master reads.

## Beta config seed

While the Beta identity ships, its app-data dir starts empty and a tester
would see Welcome instead of their graphs. `src-tauri/src/experiment_config_seed.rs`
fixes that, once, before the webview exists. It runs only when the experiment
dir has no configured graph and the released dir has one. It then copies the
allowlist (`tine-settings.json`, `sessions/`, `plugins/`, `localstorage/`,
`storage/`, plus `.window-state.json` if the experiment has none) into a
staging dir, fsyncs it, and renames it into place.

- The released dir is only read. The index, projections, backups, ledger and
  anything unknown are never copied.
- In-scope scenarios:
  - Crash or power loss mid-copy leaves only the staging dir, which the next
    launch discards and rebuilds.
  - A disk error abandons the seed, and the build starts on Welcome. This is
    recovery, not a refusal.
  - An experiment dir that only ever showed Welcome is renamed to
    `<id>.pre-seed.N`, not deleted.
  - An experiment dir whose `tine-settings.json` exists but cannot be read or
    decoded (an external edit, a link to an absent target) is left alone: the
    seed does not run.
- Config and external browser stores publish independently. If startup stops after
  config publication, the next launch retries any missing external browser store
  without replacing existing experiment browser state. Windows uses the native
  LocalData `EBWebView` directory; macOS uses `Library/WebKit/<id>/WebsiteData`.
  Fixture copy/retry tests prove preservation; native browser reopening remains
  a Windows/macOS integration gate.
- In a release build it is a no-op (`APP_IDENTIFIER == RELEASE_IDENTIFIER`).
- Only on desktop. Mobile app data is private to each application id.

**Delete it when the switch ships `release`** (done in 0.7.0 and again in
0.8.0). Remove the file, its `_tests.rs`, the `mod` line and the one call in
`lib::run()`, and its rows in the portable host-path allowlist
(`src-tauri/src/portable.rs`) and the regression row's test list; point the
updater endpoint at the stable address. `src/appIdentity.guard.test.ts` fails
until you do.

About, update notifications and copied version information derive their app name
from the same switch through `src/appIdentity.ts`. **Copy version** preserves
the complete runtime version, including the Beta sequence.

## Proof

`scripts/og-identity-transition.mjs` (Linux, tauri-driver + Xvfb) runs a
released Tine binary on a copy of a test graph in an isolated HOME: the user
opens a page and toggles the theme. It then checks three things:

- An experiment og build started with no graph argument shows the same graph,
  page and theme, with no Welcome. Master's dir stays byte-identical, and no
  master-only artifact is copied.
- A release-identity og build shows the same config and changes no master-only
  artifact or master snapshot.
- Master reopens the dir og used with the same config.

On the pre-change og build the first check fails (Welcome, default theme).

## Portable Windows (GH #719)

A Windows exe is portable (`src-tauri/src/portable.rs`) only when a real
`tine-data` directory sits beside it (read with `symlink_metadata`: no
symlink, no junction or other reparse point), no NSIS `uninstall.exe` sits
beside it (Tauri's NSIS template writes it into `$INSTDIR`), and the process
has no MSIX package identity. Any missing or unanswerable probe means
installed. The portable ZIP ships the folder; the NSIS installer and MSIX
never do. Its state is keyed by the identifier like an
installed build's, one level down, so a stable and a Beta exe in one folder
stay separate:

| Installed | Portable |
| --- | --- |
| `%APPDATA%\<identifier>` (config, data) | `tine-data\<identifier>\roaming` |
| `%LOCALAPPDATA%\<identifier>` (local data, cache, WebView2 `EBWebView`) | `tine-data\<identifier>\local` |
| `%LOCALAPPDATA%\<identifier>\logs` | `tine-data\<identifier>\local\logs` (also the default `--debug` log) |

The layout goes to Tauri's `app > appDirectoriesOverride` before the Builder,
so every `app.path().app_*_dir()` and the WebView2 user-data folder follow it;
`app_identity::current_app_data_dir()` asks `portable::dirs()` first. The
identifier migration and the Beta config seed do nothing when portable (they
read or write the host's per-user folders). A portable build updates by
download (`gpu_env().portable`), because the updater's NSIS installer would add
an installed copy; installing in place needs an affirmative "not MSIX, not
Flatpak, not portable" from one `gpu_env()` read. A portable folder that
cannot take a file stops the launch first (`portable::preflight()`, the first
call in `main` and `run`) with a native error naming the folder; it never
falls back to the installed profile, which would split state across two homes.
`host_folder_lookups_go_through_the_portable_owner` scans production code in
`src-tauri/src` for host-folder lookups (`dirs::`, the temp dir, Tauri's
host `BaseDirectory` variants, `APPDATA`/`LOCALAPPDATA`/`USERPROFILE`/`HOME`)
and accepts each only at a listed call site with its reason. It is a text
scan: a lookup spelled another way (an alias, a macro, a dependency) is not
seen.

## Open items

- **Concord ledger namespace.** og and master share `concord-ledger/<root>/`
  with incompatible layouts, and each prune deletes the other's pins. The
  ledger is disposable (a lost pin costs a later conflict prompt, not data).
  Still, og should namespace its dir before the flip. The owner is
  `concord_ledger.rs` (lane 20a).
- **Legacy identifiers are restored.** Before settings or Tauri starts, a release
  build migrates the newest `page.tine.app` / `dev.tine.app` app-data directory
  into the switch-derived released directory. Beta builds do not run it.
  A destination containing user state (including backups) prevents migration.
  A Welcome-only scaffold is parked and retained; complete payload directories
  move without translating their contents. Copy fallback preserves its source.
  The native one-shot flag produces a sticky startup toast explaining the move
  and that some app preferences may need setting again.
- **Unwritable data home is restored.** `data_home.rs` relocates app data to
  `~/.tine-data` for that launch when the usual location is unwritable, and
  App shows the sticky notice with that location.
- Windows/macOS external browser-store seeding is implemented and retries after
  interrupted publication. Actual WebView2/WKWebsiteDataStore reopening and
  preference continuity still require native platform proof.
