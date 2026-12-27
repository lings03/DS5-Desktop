use std::io::{Cursor, Read};
use std::thread;
use std::time::{Duration, Instant};

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::{background, bootsel, github, ready, Updates};
use crate::device::{DeviceInfo, DeviceManager};

const EVENT: &str = "ds5://firmware-update";
const MAX_IMAGE: u64 = 8 * 1024 * 1024;
const MAX_HISTORY: u64 = 128 * 1024;
const WAIT: Duration = Duration::from_secs(90);

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[repr(u8)]
pub enum Board {
    PicoW = 1,
    Pico2W = 2,
    Waveshare = 3,
}

impl Board {
    const ALL: [Board; 3] = [Self::PicoW, Self::Pico2W, Self::Waveshare];

    fn filename(self, version: &str) -> String {
        let suffix = match self {
            Self::PicoW => "-picow",
            Self::Pico2W => "",
            Self::Waveshare => "-waveshare",
        };
        format!("ds5-bridge{suffix}-{version}.uf2")
    }

    fn sdk_name(self) -> &'static str {
        match self {
            Self::PicoW => "pico_w",
            Self::Pico2W => "pico2_w",
            Self::Waveshare => "waveshare_rp2350b_plus_w",
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    Fixed,
    Original,
}

impl Channel {
    fn repo(self) -> &'static str {
        match self {
            Self::Fixed => github::FIXED,
            Self::Original => github::ORIGINAL,
        }
    }

    // Neither commit hashes nor development builds identify an upstream release.
    fn identify(s: &str) -> Option<Self> {
        let version = Version::parse(s.strip_prefix('v').unwrap_or(s)).ok()?;
        if !version.build.is_empty() {
            return None;
        }
        let pre = version.pre.as_str();
        if pre.is_empty() || pre == "hotfix" {
            return Some(Self::Original);
        }
        pre.strip_prefix("lings.")?.parse::<u64>().ok()?;
        Some(Self::Fixed)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    device_id: Option<String>,
    version: Option<String>,
    channel: Option<Channel>,
    board: Option<Board>,
    can_reboot: bool,
    bootloader: Option<&'static str>,
}

impl Target {
    fn connected(info: &DeviceInfo) -> Self {
        let update = info.status.as_ref().and_then(|s| s.update);
        let board = update.and_then(|u| Board::ALL.into_iter().find(|&b| b as u8 == u.board));
        let channel = if update.is_some() { Some(Channel::Fixed) } else { Channel::identify(&info.firmware_version) };
        Self {
            device_id: Some(format!("hid-{}", info.session)),
            version: Some(info.firmware_version.clone()),
            channel,
            board,
            can_reboot: update.is_some_and(|u| u.can_reboot) && board.is_some(),
            bootloader: None,
        }
    }

    fn rom(drive: Option<&bootsel::Drive>) -> Self {
        Self {
            device_id: drive.map(bootsel::Drive::id),
            version: None,
            channel: None,
            board: drive.filter(|d| d.is_rp2040()).map(|_| Board::PicoW),
            can_reboot: false,
            bootloader: drive.map(|d| if d.is_rp2040() { "rp2040" } else { "rp2350" }),
        }
    }
}

#[tauri::command]
pub async fn firmware_target(app: AppHandle) -> Result<Target, String> {
    background(move || {
        if let Some(info) = app.state::<DeviceManager>().current() {
            return Ok(Target::connected(&info));
        }
        Ok(Target::rom(bootsel::detect(None)?.as_ref()))
    })
    .await
}

#[derive(Serialize)]
pub struct FirmwareRelease {
    version: String,
    boards: Vec<Board>,
}

fn release(channel: Channel) -> Result<(FirmwareRelease, github::Release), String> {
    let assets = github::latest(channel.repo())?;
    let version = match channel {
        Channel::Fixed => assets.name.clone().ok_or("release")?,
        Channel::Original => assets.tag_name.clone(),
    };
    if Channel::identify(&version) != Some(channel) {
        return Err("release".into());
    }
    let boards: Vec<_> = Board::ALL
        .into_iter()
        .filter(|b| {
            assets.has(&b.filename(&version))
                || (channel == Channel::Original && *b != Board::Pico2W && assets.has("other.board.zip"))
        })
        .collect();
    if boards.is_empty() {
        return Err("release".into());
    }
    Ok((FirmwareRelease { version, boards }, assets))
}

fn firmware_history(assets: &github::Release) -> Option<String> {
    let bytes = assets.download(github::FIXED, "UPDATES.md", MAX_HISTORY).ok()?;
    String::from_utf8(bytes).ok()
}

#[tauri::command]
pub async fn check_firmware_update(
    channel: Channel,
    history: tauri::ipc::Channel<Option<String>>,
) -> Result<FirmwareRelease, String> {
    let (info, assets) = background(move || release(channel)).await?;
    // Bind the optional history to this exact release and its SHA-256. A slow
    // or missing attachment must never delay board detection or flashing.
    if channel == Channel::Fixed && assets.has("UPDATES.md") {
        tauri::async_runtime::spawn_blocking(move || {
            let _ = history.send(firmware_history(&assets));
        });
    } else {
        let _ = history.send(None);
    }
    Ok(info)
}

fn download(channel: Channel, board: Board, version: &str, assets: &github::Release) -> Result<Vec<u8>, String> {
    let name = board.filename(version);
    let bytes = if assets.has(&name) {
        assets.download(channel.repo(), &name, MAX_IMAGE)?
    } else if channel == Channel::Original && board != Board::Pico2W {
        // Upstream v0.8.0 puts the other two variants inside a single ZIP.
        // Read only the named member into memory, never extract paths to disk.
        let archive = assets.download(channel.repo(), "other.board.zip", MAX_IMAGE)?;
        let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|_| "integrity")?;
        let file = zip.by_name(&name).map_err(|_| "release")?;
        let mut bytes = Vec::new();
        file.take(MAX_IMAGE + 1).read_to_end(&mut bytes).map_err(|_| "integrity")?;
        if bytes.len() as u64 > MAX_IMAGE {
            return Err("integrity".into());
        }
        bytes
    } else {
        return Err("release".into());
    };
    bootsel::validate_uf2(&bytes, board)?;
    // A family ID alone cannot distinguish the two RP2350 builds. SDK binary
    // info strings may cross UF2 block boundaries, so join just the payloads.
    let mut image = Vec::with_capacity(bytes.len() / 2);
    for block in bytes.chunks_exact(512) {
        image.extend_from_slice(&block[32..288]);
    }
    let contains = |value: &str| {
        let marker = format!("{value}\0");
        image.windows(marker.len()).any(|window| window == marker.as_bytes())
    };
    if !contains(board.sdk_name()) || !contains(version) {
        return Err("incompatible".into());
    }
    Ok(bytes)
}

#[derive(Clone, Default, Serialize)]
pub struct Progress {
    phase: Phase,
    error: Option<String>,
}

#[derive(Copy, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Downloading,
    Rebooting,
    Waiting,
    Writing,
    Written,
    Error,
    Cancelled,
}

fn progress(app: &AppHandle, phase: Phase, error: Option<String>) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let mut guard = updates.firmware.lock().unwrap();
    // Cancellation and the start of the non-interruptible write are atomic.
    if guard.phase == Phase::Cancelled && phase != Phase::Downloading {
        return Err("cancelled".into());
    }
    *guard = Progress { phase, error };
    let _ = app.emit(EVENT, &*guard);
    Ok(())
}

#[tauri::command]
pub fn firmware_progress(app: AppHandle) -> Progress {
    app.state::<Updates>().firmware.lock().unwrap().clone()
}

#[tauri::command]
pub fn cancel_firmware_update(app: AppHandle) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let mut guard = updates.firmware.lock().unwrap();
    if guard.phase != Phase::Waiting {
        return Err("busy".into());
    }
    guard.phase = Phase::Cancelled;
    let _ = app.emit(EVENT, &*guard);
    Ok(())
}

fn wait_for_rom(app: &AppHandle, port: &str) -> Result<bootsel::Drive, String> {
    progress(app, Phase::Waiting, None)?;
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if app.state::<Updates>().firmware.lock().unwrap().phase == Phase::Cancelled {
            return Err("cancelled".into());
        }
        if let Some(drive) = bootsel::detect(Some(port))? {
            return Ok(drive);
        }
        thread::sleep(Duration::from_millis(500));
    }
    Err("timeout".into())
}

fn flash(app: &AppHandle, device_id: &str, channel: Channel, board: Board, version: &str) -> Result<(), String> {
    let manager = app.state::<DeviceManager>();
    let connected = manager.current();
    let drive = if connected.is_none() { bootsel::detect(None)? } else { None };
    let target = match &connected {
        Some(device) => Target::connected(device),
        None => Target::rom(drive.as_ref()),
    };
    if target.device_id.as_deref() != Some(device_id) {
        return Err("changed".into());
    }
    if target.board.is_some_and(|actual| actual != board)
        || drive.as_ref().is_some_and(|d| !d.supports(board))
        || connected.as_ref().and_then(|d| d.status.as_ref()?.update).is_some() && target.board.is_none()
    {
        return Err("incompatible".into());
    }
    let (current, assets) = release(channel)?;
    if current.version != version || !current.boards.contains(&board) {
        return Err("changed".into());
    }
    let bytes = download(channel, board, version, &assets)?;
    ready(app)?;
    let drive = if let Some(device) = connected {
        let port = bootsel::hid_port(&device.path)?;
        if manager.current().is_none_or(|info| info.session != device.session)
            || bootsel::detect(Some(&port))?.is_some()
        {
            return Err("changed".into());
        }
        if target.can_reboot {
            progress(app, Phase::Rebooting, None)?;
            tauri::async_runtime::block_on(manager.reboot_bootsel(device.session, board as u8))
                .map_err(|_| "changed")?;
        }
        wait_for_rom(app, &port)?
    } else {
        let expected = drive.ok_or("changed")?;
        if manager.current().is_some() || bootsel::detect(None)?.as_ref() != Some(&expected) {
            return Err("changed".into());
        }
        expected
    };
    ready(app)?;
    progress(app, Phase::Writing, None)?;
    bootsel::write(&drive, &bytes, board)
}

#[tauri::command]
pub async fn install_firmware(
    app: AppHandle,
    device_id: String,
    channel: Channel,
    board: Board,
    version: String,
) -> Result<(), String> {
    background(move || {
        let updates = app.state::<Updates>();
        let _lock = updates.begin(&app)?;
        progress(&app, Phase::Downloading, None)?;
        let result = flash(&app, &device_id, channel, board, &version);
        match &result {
            Ok(()) => progress(&app, Phase::Written, None)?,
            Err(code) if code == "cancelled" => (),
            Err(code) => progress(&app, Phase::Error, Some(code.clone()))?,
        }
        result
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::{check_webview_set, parse_extended_status, REPORT_SET_COMMAND};

    #[test]
    fn firmware_channel_does_not_guess_for_development_builds() {
        assert_eq!(Channel::identify("v0.8.1-lings.18"), Some(Channel::Fixed));
        assert_eq!(Channel::identify("v0.8.0"), Some(Channel::Original));
        assert_eq!(Channel::identify("v0.7.2-hotfix"), Some(Channel::Original));
        for name in ["dev", "0.8.1-unofficial", "v0.8.1-lings.foo", "4c91a49"] {
            assert_eq!(Channel::identify(name), None);
        }
    }

    #[test]
    fn board_and_reboot_require_the_new_extension() {
        let mut payload = [0; 63];
        payload[2] = 1;
        assert!(parse_extended_status(&payload).unwrap().update.is_none());
        for board in Board::ALL {
            payload[12..16].copy_from_slice(&[0xd5, 1, board as u8, 1]);
            let update = parse_extended_status(&payload).unwrap().update.unwrap();
            assert_eq!(update.board, board as u8);
            assert!(update.can_reboot);
            assert!(check_webview_set(REPORT_SET_COMMAND, &[4, 68, 83, 53, 85, board as u8]).is_err());
        }
        payload[13] = 2;
        assert!(parse_extended_status(&payload).unwrap().update.is_none());
        assert_eq!(serde_json::to_string(&Board::Pico2W).unwrap(), "\"pico2W\"");
    }

    #[test]
    #[ignore = "read-only check of the published firmware history"]
    fn live_firmware_history() {
        let (info, assets) = release(Channel::Fixed).unwrap();
        let notes = firmware_history(&assets).unwrap();
        assert_eq!(notes.lines().filter(|line| *line == format!("## {}", info.version)).count(), 4);
    }

    #[test]
    #[ignore = "downloads public GitHub release assets without accessing HID or storage devices"]
    fn live_firmware_releases() {
        for channel in [Channel::Original, Channel::Fixed] {
            let (info, assets) = release(channel).unwrap();
            for board in info.boards {
                println!("{channel:?} {} {board:?}", info.version);
                download(channel, board, &info.version, &assets).unwrap();
            }
        }
    }
}
