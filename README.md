# DS5 Dongle — configuration client

Desktop app (Windows, Tauri 2) and web page for configuring a **DS5Dongle**: firmware that turns a Raspberry Pi
Pico 2 W into a Bluetooth adapter presenting a DualSense / DualSense Edge to the PC as a wired controller.

> **This repository** — [lings03/ds5dongle-config-web](https://github.com/lings03/ds5dongle-config-web), the client
> for the firmware fork [lings03/DS5Dongle](https://github.com/lings03/DS5Dongle) — is a fork.
>
> **Original project by awalol:** [awalol/DS5Dongle](https://github.com/awalol/DS5Dongle) (firmware) and
> [awalol/ds5dongle-config-web](https://github.com/awalol/ds5dongle-config-web) (configuration page). The firmware
> and this client are built on awalol's work; please credit and support the original project.

## Acknowledgements

- [daidr/dualsense-tester](https://github.com/daidr/dualsense-tester) — the controller artwork (MIT)

## What it does

- **Overview** — the connected controller, battery, charging, signal quality, headset and microphone state, the
  identity the PC sees, the firmware version, and what to do when nothing is connected.
- **Buttons / Shortcuts** — the global button remap and the nine shortcut slots (controller trigger → keyboard,
  media key or dongle action), with "press it on the controller" capture.
- **Dongle** — every firmware setting, grouped. Edits are staged: nothing is written until **Apply & save**, and
  settings that only take effect after the dongle re-enumerates are marked and offer **Reconnect now**.
- **Game profiles** — per-game controller identity and mapping (in progress).
- **Desktop app** — finds the dongle on its own, tray icon, start with Windows, and small notifications for
  connect / disconnect / low battery / charged. The Rust backend owns the HID handle, only writes to a device after
  it answered like a DS5Dongle (GET 0xF8 + 0xF7), and allow-lists the feature reports the UI may use.

The same UI runs in Chrome / Edge over WebHID; there you pick the dongle once with **Connect**.

## Development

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

### Mock controller (development only)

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

## Code layout

| Path | What |
| --- | --- |
| `src/protocol/` | Byte-level report encoders / decoders (config, remap, shortcuts, status). |
| `src/device/` | Device session: sources (desktop backend, WebHID), reads, saves, USB reconnect. |
| `src/staged/` | Staged editing (draft vs. device, rebase, change counting). |
| `src/editors/` | Pure, controlled `RemapEditor` and `ShortcutsEditor` (no device knowledge). |
| `src/pages/` | Pages; Buttons and Shortcuts bind the editors to the dongle. |
| `src/ui/`, `src/styles/` | Small UI kit and design tokens (light / dark). |
| `src/desktop/` | Tauri command / event contract, transport, flyout window. |
| `src/dev/` | Mock controller (dev builds only). |

## Shortcut hold modes

**Hold** and **Hold chord** follow the physical button state instead of sending a timed tap. They support keyboard
output only, and need the keyboard interface (or wake) enabled and a USB reconnect. Firmware must support
`SHORTCUT_FLAG_HOLD` (`0x02` in report `0xFB`).

**Keep modifiers held** (on top of Hold chord): A holds the modifiers, B presses and releases the key (e.g. hold
Alt on L1, tap Tab on R1). Neither button alone triggers it. It uses flag `0x04` and needs updated firmware;
read-back verification detects firmware that does not support it before anything is saved to flash. The original
gamepad buttons stay active unless they are disabled on the Buttons page.
