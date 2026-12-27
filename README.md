> This repository — [lings03/DS5-Desktop](https://github.com/lings03/DS5-Desktop), the client for the
> firmware fork [lings03/DS5-Dongle](https://github.com/lings03/DS5-Dongle) — is a fork.
> Original project by awalol: [awalol/DS5Dongle](https://github.com/awalol/DS5Dongle) (firmware) and
> [awalol/ds5dongle-config-web](https://github.com/awalol/ds5dongle-config-web) (configuration page).

[中文](./README.CN.md)

## Special features

This fork turns the configuration page into a Windows desktop client and adds what a browser page cannot do:

- **Connects by itself** — no device prompt every time; the app finds the dongle as soon as a controller is on.
- **Lives in the tray** — starts with Windows, shows the controller's battery, and notifies in the corner of the screen
  on connect, disconnect, low battery and full charge, without taking focus from a game.
- **Game profiles** — present the controller as the other model (DualSense ↔ DualSense Edge) only while a chosen game
  is running, and use a different button mapping or different shortcuts while a chosen game or application is in the
  foreground. Needs the firmware from [lings03/DS5-Dongle](https://github.com/lings03/DS5-Dongle).
- **A redesigned interface** — edits are staged and saved together, settings that need a USB reconnect say so, and
  everything is available in English, Chinese, French and Russian, light and dark.

| | |
| :---: | :---: |
| **Overview** — battery, signal, the model the PC sees | **Game profiles** — per-game model and mapping |
| ![Overview](docs/screenshots/en/overview.png) | ![Game profiles](docs/screenshots/en/profiles.png) |
| **Buttons** — remap any button | **Shortcuts** — controller presses to keys and media keys |
| ![Buttons](docs/screenshots/en/buttons.png) | ![Shortcuts](docs/screenshots/en/shortcuts.png) |
| **Dongle** — every firmware setting | **Settings** — startup, tray and notifications |
| ![Dongle](docs/screenshots/en/dongle.png) | ![Settings](docs/screenshots/en/settings.png) |

**Download** the installer from the [latest release](../../releases/latest). GitHub Actions updates it after each
successful build of the default branch. The desktop app has its own version number and lists the supported firmware
on the About page. With companion firmware `v0.8.1-lings.18` or later, the app checks the flash save result and
keeps your edits available for retry if the write fails.

### Manage controllers

Connect a controller and open **Controllers** in Desktop. The list shows this dongle’s saved pairing count,
capacity and Bluetooth addresses. It can remember four controllers and connect to one at a time.
Desktop prompts for an update if the firmware cannot report pairings.

- **Disconnect** keeps the pairing. Press PS to reconnect.
- **Unpair** removes the pairing from the dongle, sends an unpair request to the online controller and disconnects it.
- **Remove pairing** deletes just the selected offline controller’s record and leaves the current connection intact.

Changes take effect on confirmation. The dongle may disappear from the PC after a disconnect. To pair again,
press BOOTSEL once with no controller connected, then hold Create + PS until the light bar flashes.

### Lowering the built-in speaker volume

Go to **Dongle → Audio → Built-in speaker volume** and choose **Apply & save**. The default 100% keeps the original
level and 0% mutes the speaker. Try 30% if a game sets the controller volume to maximum. The setting is saved on the
dongle, applies across games and needs no USB reconnect. It leaves headphones, haptics, microphone and Windows volume alone.

**Speaker boost** controls the controller's additional amplification. Auto lets the game set the boost.
Selecting **Games and software** under **Ignore volume changes** may prevent some games from using the controller's
built-in speaker. If you already selected **Windows volume (UAC)**, you can keep it.
Older firmware (including `v0.8.1-lings.20`) and haptics-only builds show this volume control as unsupported.

Select **×** on the left of a settings warning to dismiss it without changing the dongle. The dismissal survives
page changes and app restarts. The warning returns if its condition clears and then occurs again.

### Updating the dongle and Desktop

- In **Firmware update**, review the connected version, source and board. Choose the fork or upstream and confirm the target. Switching can reset settings. Game profiles require the fork.
- New companion firmware reports its board and can reboot into BOOTSEL automatically. For older or upstream builds, check the markings on the board. When prompted, reconnect to the same USB port while holding BOOTSEL. You can also start in BOOTSEL and rescan. Pico 2 W and Waveshare RP2350B-Plus-W both use RP2350, so the boot drive alone requires a manual choice between them.
- Keep the dongle plugged in while writing. Reconnect the controller afterwards to check the reported version.
- Under **Settings → Desktop updates**, choose **Off** or a check interval of 1, 3, 7, 14 or 30 days. **Off** also turns off automatic installation. You can always check manually.
- Choose **Download update**. After verification, **Restart now** launches the new version without an installer window. This works for installed and portable copies.
- Automatic installation downloads in the background. Desktop restarts in the tray only when hidden, with no controller or dongle detected across repeated scans, no unsaved changes and no firmware update in progress. Both scheduled checks and automatic installation are off by default. Firmware always requires confirmation.

Both updaters try the GitHub API first and automatically fall back to the Release page, expanded asset list and direct download links. Both paths verify GitHub's SHA-256 digest before installation.

Building, the development mock controller and the code layout are described in
[docs/desktop-client.md](docs/desktop-client.md). The same interface still runs in Chrome / Edge over WebHID
(`bun run dev`), without the tray, notifications and game profiles.

---

# DS5Dongle-Config-Web

## 致谢

- [daidr/dualsense-tester](https://github.com/daidr/dualsense-tester)

All code were written by GPT-5.5 xhigh

> The line above is the original author's note about the original configuration page. The desktop client, the
> redesigned interface and the game profiles of this fork were written separately.

Web Config for DS5Dongle v0.8.1


## Development

```sh
bun install --frozen-lockfile
bun run dev
bun test
bun run build
```

## Keyboard hold mappings

The shortcut editor supports **Hold** and **Hold chord** (named **Hold to press** and **Hold chord to press** in the
original page). These modes follow physical button state instead of emitting a timed pulse.
They support keyboard keys/modifiers only, and controller capture preserves
hold mode when switching between one-button and two-button triggers.

Enable the keyboard interface (or wake) and reconnect USB first. Firmware must
include `ENABLE_WAKE_HID` and support `SHORTCUT_FLAG_HOLD` (`0x02` in report
`0xFB`). Older firmware disables hold slots; read-back verification reports
that mismatch. Existing tap/double-tap shortcuts and the 63-byte layout are
unchanged. Gamepad output remains active unless its source is disabled on the
Buttons page.

Tests cover protocol round-trips, invalid combinations, gesture/capture
transitions, the editors and the four locales. Physical device validation
remains a separate hardware check.

## Keep modifiers held / 修饰键保持

Select **Hold chord** (中文：**组合键跟随**) in the shortcut editor,
then turn on **Keep modifiers held** (中文：**保持修饰键**).
Turning it off restores the standard two-button hold behavior.

1. Assign **A: Hold modifiers** and **B: Control the key**, e.g. L1 and R1.
2. Select at least one modifier and one regular key, e.g. Alt + Tab.
3. Save to the device. Holding both buttons in either order activates the mapping.
   Keep A held and tap B repeatedly; release A to finish.

Neither button alone triggers this mapping. B follows press/release state, including
holding the ordinary key down. The A and B selectors determine their roles.
For controller capture, press A first and then B before releasing
both. Capturing only one button keeps the original configuration.

This mode uses flag `0x04` in the existing 7-byte shortcut slot and requires updated
firmware. It cannot be combined with double-tap or other hold flags, media output,
or modifier-only/key-only output. Read-back verification detects unsupported firmware
before saving to Flash. Other explicitly configured hold mappings remain independent,
and the original gamepad output remains active.

Run `bun test` for protocol, capture, read-back verification and four-language
(English, Chinese, French and Russian) checks. Use `bun run dev` for
interactive debugging and `bun run build` for the production build.
