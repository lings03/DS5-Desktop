# DS5 Dongle desktop client — development notes

The Windows desktop client (Tauri 2) for [lings03/DS5-Dongle](https://github.com/lings03/DS5-Dongle). The same React
UI also runs as a web page over WebHID.

## What it does

- **Overview** — the connected controller, battery, charging, signal quality, headset and microphone state, the
  identity the PC sees, the firmware version, the active game profile, and what to do when nothing is connected.
- **Game profiles** — per-game controller identity and per-game button mapping / shortcuts. The profiles live on the
  PC; the Rust backend watches running processes and the foreground window and drives the firmware's runtime profile
  (a RAM-only overlay with a 30 s lease, see `docs/runtime-profile.md` in the firmware repository). The identity
  follows *is the game running* (with an exit grace), the mapping follows *the foreground window*.
- **Buttons / Shortcuts** — the global button remap and the nine shortcut slots (controller trigger → keyboard,
  media key or dongle action), with "press it on the controller" capture.
- **Dongle** — every firmware setting, grouped. Edits are staged: nothing is written until **Apply & save**, and
  settings that only take effect after the dongle re-enumerates are marked and offer **Reconnect now**.
- **Desktop shell** — finds the dongle on its own, tray icon, start with Windows, and small notifications for
  connect / disconnect / low battery / charged / profile switches.
- **Controllers** — Desktop reads the pairing list in the existing two-second status poll. A tagged extension
  in bytes 16–51 of `0xF9` distinguishes an empty list from old firmware. The dedicated `manage_pairing`
  command checks the verified USB session and current Bluetooth address, sends `0xF6` function `0x06`
  and verifies the generation and saved list. Raw `set_feature` rejects this function. Disconnecting may
  hide the USB device until a controller connects again. See the firmware's `docs/runtime-profile.md`.
  Desktop remembers the physical model, factory finish code, optional nickname and color override
  by Bluetooth address on this PC. The active device is learned even outside the Controllers page.
  The verified native HID worker makes one fixed system-information query per eligible connection
  (`0x80` payload `01 13`, result `0x81`). It checks the address again and keeps only characters 5–6
  of the serial number. The webview cannot send test commands. Unknown finishes, emulation and
  replacement shells can be handled with a manual color or name.

Safety properties of the device backend (`src-tauri/src/device`, `src-tauri/src/profiles`):

- A HID handle can only be written to after the device answered like a DS5Dongle (GET `0xF8` + `0xF7`). A real
  DualSense on the same VID/PID never receives a write.
- The UI can only use allow-listed feature reports; runtime-profile commands are sent by the backend alone.
- Runtime commands are never sent to firmware without the extended status report, identity switches are rate
  limited, and an override that keeps getting lost suspends identity switching instead of re-connecting the
  controller over and over.

## Built-in speaker volume

Config version 5 keeps bytes 0–40 unchanged. The config body stores `speaker_scale` at byte 41
(integer PCM amplitude percentage, 0–100) and a presence byte at 42. These offsets exclude the report ID
and the `0x01` command byte on SET. The legacy byte 5 remains unused. GET `0xF7` advertises support with
marker 1, including when the level is 0. Short reads, missing markers and zero-padded legacy replies decode
to `speakerScale: null`. Desktop leaves the marker clear on these devices. On current firmware, older clients'
short or zero-padded writes preserve the stored level. The normal config write, read-back and flash save apply.

## Light bar battery display

The 45-byte version 5 config adds `lightbar_battery` at byte 43 and its presence marker at byte 44.
The value defaults to 1 on new and upgraded dongles. A missing marker means an older device, so Desktop
shows the feature as unavailable and keeps the marker clear even when restoring defaults.
The five white player lights still use bytes 37–38 independently.

While enabled, games can set the RGB light bar. Outside game control the firmware displays red
(0–20%), yellow (21–50%), blue (51–80%) or green (81–100%). A light reset releases control immediately.
With no runtime profile active, 30 seconds of host output silence also restores the battery display.
Disabling the feature restores the saved manual colour, lock and reset preferences.

## Building

```sh
bun install --frozen-lockfile
bun run dev          # web UI on http://127.0.0.1:5173
bun test
bun run build
```

Desktop app (needs Rust with MSVC and WebView2):

```sh
bun run tauri dev
bun run tauri build
cd src-tauri && cargo test
```

## Versions and releases

DS5 Desktop is developed on `master` and has its own semantic version. Keep `version` in
`package.json`, `src-tauri/tauri.conf.json` and the Cargo package in sync. Update
`supportedFirmware` in `package.json` when adapting the client to a new DS5 Dongle firmware.
The About page and release notes use that value even when no device is connected.
Run tests locally. CI builds every push and updates the single `latest` release after a
successful build of the default branch.

### Update paths

Windows x64 builds read the Desktop and fork release names because both tags roll forward under
`latest`. The upstream version comes from its release tag. Increment the Desktop version for each
build you want to deliver automatically. Desktop only installs a higher stable version. Installed
copies use the per-user NSIS installer with `/UPDATE /S /R`. Standalone copies replace the executable
in place and relaunch after Tauri releases its single-instance lock. The Rust timer stores the last
successful check in `desktop-update.json` and runs while the main window is hidden.

The check interval and **Off** share a single selector. Changes to the schedule go to the backend
in one settings patch. A manual check only looks for a release. **Download update** verifies the
matching executable and keeps it in memory for this session. **Restart now** applies that exact
version without another network request or confirmation. A check that finds a different release
discards the pending download.

With automatic installation enabled, the same download can run in the background. Automatic restart
requires the window to be hidden, all edits saved and the firmware install lock free. The HID worker
must report successful empty scans across the USB re-enumeration window (10 seconds). A final Windows
USB check catches controllers whose HID interfaces are still opening and BOOTSEL devices without a
mounted volume. A manual restart opens the window, while an automatic restart stays in the tray
independently of the Windows login preference.

`src-tauri/src/updates/github.rs` restricts requests to the three project repositories and GitHub's
asset hosts. API failures trigger a lookup via `releases/latest` and `releases/expanded_assets`.
Downloads retain the expected SHA-256 on direct-link retries. Both paths trust GitHub's HTTPS release
metadata. A missing or incorrect digest prevents installation. For an opt-in, read-only integration
test of downloads, run `cargo test --lib live_ -- --ignored` in `src-tauri`.

The firmware path verifies the board-specific UF2 structure, target and embedded version before
requesting BOOTSEL. Upstream's `other.board.zip` is read in memory. A verified HID session is matched
to the ROM disk by physical USB location. The ROM USB identity, volume and board family are checked
again before writing. The 0xF6 reboot command stays outside the webview's raw HID allow-list. See the
firmware [update protocol](https://github.com/lings03/DS5-Dongle/blob/master/docs/runtime-profile.md#firmware-update).

### Release notes

Each repository keeps its five latest published versions in `docs/updates/{en,zh,fr,ru}.md`.
Put the newest version first. Use a level-two heading matching the release name exactly, then
one short user-facing change per bullet, for example `- **New** View paired controllers.`
Group related changes and omit internal work. The release workflow extracts only the matching
English and Chinese sections, separated by a horizontal rule, with links at the bottom.

Desktop bundles its own Markdown for offline use. The first launch records a baseline in
`desktop-version.txt`. After an upgrade, closing the summary advances that baseline. The NSIS
hook can read the installed version when upgrading older clients. If a legacy portable updater
only recorded the destination, Desktop shows that release alone. Use **Settings → Update history**
to review all five versions. To preview an upgrade in development, open `?mock&updatedFrom=1.1.1`.

The fork publishes the four firmware histories in a single `UPDATES.md` release asset.
Desktop verifies it against the same release as the UF2 list and displays only the requested
language and version range. The original project's highlights are curated separately in
`docs/updates/original.md` and require an exact version match. Missing notes leave the link to
the release available and never change the flash procedure.

## Mock controller (development only)

The dev server can feed the UI a fake dongle, so every state can be seen without hardware. It is compiled out of
production builds (`import.meta.env.DEV`).

- Open `http://127.0.0.1:5173/?mock` (or `?mock=<scenario>`; add `&shell=web` for the browser flow with a
  **Connect** button). Scenarios: `ds-80`, `edge-charging`, `edge-emulated`, `ds-low`, `ds-full-dock`, `legacy`
  (old firmware), `disconnected`.
- The choice is remembered; `?mock=off` turns it off. In `bun run tauri dev`, run
  `localStorage.setItem("ds5-mock", "ds-80")` in the dev tools and reload.
- Game profiles get a mock backend too (desktop shell only; the browser flow has none, like production). Add
  `&profiles=<scenario>`: `none`, `idle`, `emulating`, `lingering` (exit grace), `mapping`, `paused`, `off`,
  `suspended` (flap breaker), `unsupported` (old firmware). Each also picks a fitting controller. The profile
  document lives in memory and is validated like the real store, so its error messages can be seen too.
- The **MOCK** pill (top right) switches scenarios, unplugs / plugs the dongle, fails the next write and simulates
  button presses (passed through the active remap, like the firmware). With profiles it also starts / stops the
  first profile's game, brings it to the front and trips the flap breaker. **Ctrl+Shift+D** hides it.
- `?flyout-preview` shows every notification card.

The screenshots in the README are taken from this mock (`?mock=edge-emulated&profiles=emulating`, 1120×720 at 2×).

## Code layout

| Path | What |
| --- | --- |
| `src/protocol/` | Byte-level report encoders / decoders (config, remap, shortcuts, status). |
| `src/device/` | Device session: sources (desktop backend, WebHID), reads, saves, USB reconnect. |
| `src/staged/` | Staged editing (draft vs. device, rebase, change counting). |
| `src/editors/` | Pure, controlled `RemapEditor` and `ShortcutsEditor` (no device knowledge). |
| `src/profiles/` | Game profile editing model and context. |
| `src/pages/` | Pages; Buttons and Shortcuts bind the editors to the dongle. |
| `src/ui/`, `src/styles/` | Small UI kit and design tokens (light / dark). |
| `src/desktop/` | Tauri command / event contract, transport, flyout window. |
| `src/dev/` | Mock controller and mock profile backend (dev builds only). |
| `src-tauri/src/device/` | HID worker thread, verified-handle types, protocol. |
| `src-tauri/src/profiles/` | Profile store, process / foreground watcher, decision engine. |
| `src-tauri/src/` | Shell: tray, flyout notifications, settings, commands. |

## Licence

MIT, see [LICENSE](../LICENSE). The controller artwork comes from
[daidr/dualsense-tester](https://github.com/daidr/dualsense-tester) (MIT).
