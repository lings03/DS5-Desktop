//! The firmware of the dongle: which one it runs, and flashing another.

use std::path::PathBuf;

use futures::channel::oneshot;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::{DialogButtonProps, DialogId};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, Disableable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, App, Context, Div, Entity, FontWeight, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Task, Window,
};
use rust_i18n::t;

use super::settings::{release_list, update_error};
use super::shared::Dismissed;
use crate::model::release_notes::{self, older_build, ORIGINAL_FIRMWARE};
use crate::ui::kit::*;
use crate::ui::state::{AppState, FirmwareInstall, Phase};
use crate::ui::theme::*;
use crate::updates::firmware::{self, Board, Channel, FirmwareRelease, Target};

const BOARDS: [Board; 3] = [Board::PicoW, Board::Pico2W, Board::Waveshare];

/// The setting its warning is dismissed for.
const WARNING: &str = "firmware";

fn board_name(board: Board) -> &'static str {
    match board {
        Board::PicoW => "Pico W",
        Board::Pico2W => "Pico 2 W",
        Board::Waveshare => "Waveshare RP2350B-Plus-W",
    }
}

fn channel_name(channel: Channel) -> SharedString {
    match channel {
        Channel::Fixed => t!("updates.firmware.fixed"),
        Channel::Original => t!("updates.firmware.original"),
    }
    .into()
}

/// The page with the newest release, and the name of its repository.
fn source(channel: Channel) -> (&'static str, &'static str) {
    match channel {
        Channel::Fixed => ("https://github.com/lings03/DS5-Dongle/releases/latest", "lings03/DS5-Dongle"),
        Channel::Original => ("https://github.com/awalol/DS5Dongle/releases/latest", "awalol/DS5Dongle"),
    }
}

/// The boards the user can choose between while the dongle does not tell. The
/// ROM does give away the chip.
fn candidates(target: &Target) -> impl Iterator<Item = Board> {
    let rp2350 = target.bootloader == Some("rp2350");
    BOARDS.into_iter().filter(move |board| !rp2350 || *board != Board::PicoW)
}

/// The version to compare a release of `channel` with.
fn installed(target: &Target, channel: Channel) -> Option<&str> {
    target.version.as_deref().filter(|_| target.channel == Some(channel))
}

/// What the newest release of a channel would do to a dongle.
#[derive(Debug, PartialEq, Eq)]
struct Plan {
    /// The key of the button.
    action: &'static str,
    current: bool,
    /// The release was not built for this board.
    unsupported: bool,
}

fn plan(target: &Target, channel: Channel, board: Option<Board>, release: Option<&FirmwareRelease>) -> Plan {
    let switching = target.channel.is_some_and(|installed| installed != channel);
    let running = target.version.as_deref().filter(|_| !switching);
    let versions = release.map(|release| release.version.as_str()).zip(running);
    let action = if switching {
        "updates.firmware.switch"
    } else if versions.is_some_and(|(offered, installed)| older_build(offered, installed)) {
        "updates.firmware.rollback"
    } else {
        "updates.firmware.install"
    };
    Plan {
        action,
        current: versions.is_some_and(|(offered, installed)| offered == installed),
        unsupported: board.zip(release).is_some_and(|(board, release)| !release.boards.contains(&board)),
    }
}

/// The newest release of the chosen channel. Choosing another one starts over,
/// so nothing that arrives late can end up under the wrong channel.
struct Offer {
    channel: Channel,
    release: Option<FirmwareRelease>,
    error: Option<String>,
    /// `None` while it is on its way; it can also turn out to be missing.
    history: Option<Option<String>>,
    _check: Task<()>,
}

pub struct FirmwarePage {
    state: Entity<AppState>,
    /// The session, firmware version and flash the target was looked up for.
    seen: (Phase, Option<String>, bool),
    target: Option<Target>,
    error: Option<String>,
    /// While a dongle is found.
    offer: Option<Offer>,
    /// The board chosen for a dongle that does not tell.
    manual: Option<Board>,
    dismissed: Dismissed,
    confirming: Option<(DialogId, FirmwareInstall)>,
    _scan: Task<()>,
}

impl FirmwarePage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&state, window, |this, _, window, cx| {
            this.follow_device(window, cx);
            this.changed(window, cx);
        })
        .detach();
        let mut this = Self {
            seen: Self::watched(&state, cx),
            dismissed: Dismissed::load(state.read(cx).app.config_dir().map(PathBuf::as_path)),
            state,
            target: None,
            error: None,
            offer: None,
            manual: None,
            confirming: None,
            _scan: Task::ready(()),
        };
        this.scan(window, cx);
        this
    }

    fn watched(state: &Entity<AppState>, cx: &App) -> (Phase, Option<String>, bool) {
        let app = state.read(cx);
        (app.session.phase, app.session.info.as_ref().map(|info| info.firmware_version.clone()), app.flashing())
    }

    fn follow_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seen = Self::watched(&self.state, cx);
        if self.seen != seen {
            self.seen = seen;
            self.scan(window, cx);
        }
    }

    /// Looks for the connected dongle, else for a board in BOOTSEL mode. That
    /// one can appear without an event, hence also the button.
    fn scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._scan = Task::ready(());
        let (phase, _, flashing) = &self.seen;
        if *flashing {
            return;
        }
        self.error = None;
        if !matches!(phase, Phase::Ready | Phase::Idle) {
            self.target = None;
            self.offer = None;
            return;
        }
        let app = self.state.read(cx).app.clone();
        let work = cx.background_executor().spawn(async move { firmware::target(&app) });
        self._scan = cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(target) => this.found(target, window, cx),
                    Err(code) => {
                        this.error = Some(code);
                        this.offer = None;
                    }
                }
                this.changed(window, cx);
            });
        });
    }

    fn found(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.target.as_ref().is_some_and(|old| old.device_id == target.device_id);
        if self.offer.is_none() || !same {
            let channel = target.channel.unwrap_or(Channel::Fixed);
            self.manual = None;
            self.offer = target.device_id.is_some().then(|| Self::check(channel, window, cx));
        }
        self.target = Some(target);
    }

    fn scan_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.dismiss_firmware_result(cx));
        self.target = None;
        self.offer = None;
        self.scan(window, cx);
        cx.notify();
    }

    fn check(channel: Channel, window: &mut Window, cx: &mut Context<Self>) -> Offer {
        let (sender, history) = oneshot::channel();
        let work = cx.background_executor().spawn(async move {
            firmware::check(channel, move |notes| {
                let _ = sender.send(notes);
            })
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(offer) = &mut this.offer {
                    match result {
                        Ok(release) => offer.release = Some(release),
                        Err(code) => offer.error = Some(code),
                    }
                }
                this.changed(window, cx);
            });
            let history = history.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if let Some(offer) = &mut this.offer {
                    offer.history = Some(history);
                }
                cx.notify();
            });
        });
        Offer { channel, release: None, error: None, history: None, _check: task }
    }

    fn choose_channel(&mut self, channel: Channel, window: &mut Window, cx: &mut Context<Self>) {
        self.offer = Some(Self::check(channel, window, cx));
        cx.notify();
    }

    fn board(&self) -> Option<Board> {
        self.target.as_ref()?.board.or(self.manual)
    }

    /// What the button would flash, unless something is in the way.
    fn install(&self, cx: &App) -> Option<FirmwareInstall> {
        let target = self.target.as_ref()?;
        let offer = self.offer.as_ref()?;
        let release = offer.release.as_ref()?;
        let board = self.board()?;
        let plan = plan(target, offer.channel, Some(board), Some(release));
        if plan.current || plan.unsupported || self.state.read(cx).update_blocked().is_some() {
            return None;
        }
        Some(FirmwareInstall {
            device_id: target.device_id.clone()?,
            channel: offer.channel,
            board,
            version: release.version.clone(),
            can_reboot: target.can_reboot,
        })
    }

    fn confirm(&mut self, action: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(install) = self.install(cx) else { return };
        let by_hand = !install.can_reboot && self.target.as_ref().is_some_and(|target| target.bootloader.is_none());
        let state = self.state.clone();
        let confirmed = install.clone();
        let id = window.open_alert_dialog(cx, move |dialog, _, cx| {
            let state = state.clone();
            let install = install.clone();
            let p = cx.palette();
            let more = |text| div().text_size(TEXT_SM).text_color(p.text_secondary).child(text);
            let title = t!(
                "updates.firmware.confirm",
                board = board_name(install.board),
                version = install.version,
                channel = channel_name(install.channel)
            );
            dialog
                .title(title.into_owned())
                .description(t!("updates.firmware.warning").into_owned())
                .when(install.channel == Channel::Original, |dialog| {
                    dialog.child(more(t!("updates.firmware.originalHelp")))
                })
                .when(by_hand, |dialog| dialog.child(more(t!("updates.firmware.manual"))))
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(t!(action))
                        .ok_variant(ButtonVariant::Danger)
                        .cancel_text(t!("updates.cancel"))
                        .show_cancel(true),
                )
                .on_ok(move |_, _, cx| {
                    state.update(cx, |state, cx| state.install_firmware(install.clone(), cx));
                    true
                })
        });
        self.confirming = Some((id, confirmed));
    }

    /// Why the button is disabled: the key of the text, and what dismissing it
    /// covers. `Err` while that is not known yet.
    fn obstacle(&self, cx: &App) -> Result<Option<(&'static str, String)>, ()> {
        let blocked = self.state.read(cx).update_blocked();
        let (Some(target), Some(offer)) = (&self.target, &self.offer) else { return Err(()) };
        let board = self.board();
        if let (Some(board), true) = (board, plan(target, offer.channel, board, offer.release.as_ref()).unsupported) {
            return Ok(Some(("updates.firmware.noBuild", format!("no-build-{:?}-{board:?}", offer.channel))));
        }
        match blocked {
            None if offer.release.is_none() => Err(()),
            blocked => Ok(blocked.map(|text| (text, text.into()))),
        }
    }

    /// Something the page shows is different now.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(obstacle) = self.obstacle(cx) {
            self.dismissed.follow(WARNING, obstacle.as_ref().map(|(_, reason)| reason.as_str()));
        }
        self.close_stale_confirmation(window, cx);
        cx.notify();
    }

    /// The confirmation is for exactly this dongle and release.
    fn close_stale_confirmation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, confirmed)) = &self.confirming {
            if self.install(cx).as_ref() != Some(confirmed) {
                window.close_dialog_by_id(*id, cx);
                self.confirming = None;
            }
        }
    }

    /// The dongle as it is now.
    fn device(&self, target: &Target, cx: &mut Context<Self>) -> Group {
        let unknown = || SharedString::from(t!("common.unknown"));
        let (label, version) = match target.bootloader {
            Some(chip) => ("BOOTSEL".into(), chip.to_uppercase().into()),
            None => (t!("about.firmwareVersion"), target.version.clone().map_or_else(unknown, Into::into)),
        };
        let running = SettingRow::new("firmware", label)
            .when(target.bootloader.is_none(), |row| {
                let tone = if target.channel.is_some() { Tone::Info } else { Tone::Neutral };
                row.tag(tag(tone, target.channel.map_or_else(unknown, channel_name), cx))
                    .when(!target.can_reboot, |row| row.description(t!("updates.firmware.manual")))
            })
            .control(mono(version));
        let board = SettingRow::new("board", t!("updates.firmware.board"));
        let board = match target.board {
            Some(known) => board.control(div().font_weight(FontWeight::SEMIBOLD).child(board_name(known))),
            None => {
                let help = if target.bootloader.is_some() { "sharedChip" } else { "identify" };
                let page = cx.entity();
                board.description(t!(format!("updates.firmware.{help}"))).control(select(
                    "board",
                    self.manual.as_ref(),
                    candidates(target).map(|board| Choice::new(board, board_name(board))).collect(),
                    t!("updates.firmware.choose"),
                    false,
                    move |board, window, cx| {
                        page.update(cx, |page, cx| {
                            page.manual = Some(board);
                            page.changed(window, cx);
                        })
                    },
                ))
            }
        };
        Group::new(t!("updates.firmware.device")).icon("usb").flush().child(running).child(board)
    }

    /// What can be installed on it.
    fn offered(&self, target: &Target, cx: &mut Context<Self>) -> Option<Group> {
        let offer = self.offer.as_ref()?;
        let channel = offer.channel;
        let release = offer.release.as_ref();
        let plan = plan(target, channel, self.board(), release);
        let page = cx.entity();
        let channels = segmented(
            "channel",
            &channel,
            [Channel::Fixed, Channel::Original].map(|channel| Choice::new(channel, channel_name(channel))).to_vec(),
            false,
            cx,
            move |channel, window, cx| page.update(cx, |page, cx| page.choose_channel(channel, window, cx)),
        );
        let help = match channel {
            Channel::Fixed => t!("updates.firmware.fixedHelp"),
            Channel::Original => t!("updates.firmware.originalHelp"),
        };
        let latest = SettingRow::new("latest", t!("updates.firmware.latest"));
        let latest = match (&offer.error, release) {
            (Some(code), _) => latest.description(update_error(code)).control(
                button("retry-check", t!("common.retry"))
                    .icon(icon("refresh-cw"))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose_channel(channel, window, cx))),
            ),
            (None, Some(release)) if plan.current => {
                latest.description(mono(release.version.clone())).tag(tag(Tone::Success, t!("updates.current"), cx))
            }
            (None, release) => {
                let install = primary_button("install", t!(plan.action))
                    .icon(icon("download"))
                    .loading(release.is_none())
                    .disabled(self.install(cx).is_none())
                    .on_click(cx.listener(move |this, _, window, cx| this.confirm(plan.action, window, cx)));
                latest
                    .when_some(release, |row, release| row.description(mono(release.version.clone())))
                    .control(install)
            }
        };

        let obstacle = self.obstacle(cx).ok().flatten().filter(|(_, reason)| !self.dismissed.contains(WARNING, reason));
        let latest = latest.children(obstacle.map(|(text, reason)| {
            let dismiss = cx.listener(move |this, _, _, cx| {
                this.dismissed.insert(WARNING, &reason);
                cx.notify();
            });
            Notice::new(Tone::Warning).child(t!(text)).on_dismiss("dismiss-warning", dismiss)
        }));

        let (url, repository) = source(channel);
        Some(
            Group::new(t!("updates.firmware.target"))
                .icon("cpu")
                .flush()
                .actions(link("releases", repository, url, cx))
                .child(SettingRow::new("channel", t!("updates.firmware.channel")).description(help).control(channels))
                .child(latest),
        )
    }

    /// What the release brings, compared with the firmware on the dongle.
    fn changes(&self, target: &Target, cx: &App) -> Option<Group> {
        let offer = self.offer.as_ref()?;
        let release = offer.release.as_ref()?;
        let markdown = match offer.channel {
            Channel::Original => Some(Some(ORIGINAL_FIRMWARE)),
            Channel::Fixed => offer.history.as_ref().map(Option::as_deref),
        };
        let content = match markdown {
            None => h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new())
                .child(t!("updates.notes.loading"))
                .into_any_element(),
            Some(markdown) => {
                let history = markdown.unwrap_or_default();
                let changes =
                    release_notes::firmware(history, installed(target, offer.channel), &release.version);
                if changes.is_empty() {
                    let p = cx.palette();
                    div()
                        .text_size(TEXT_SM)
                        .text_color(p.text_secondary)
                        .child(t!("updates.notes.unavailable"))
                        .into_any_element()
                } else {
                    release_list(&changes, cx)
                }
            }
        };
        let (url, _) = source(offer.channel);
        Some(
            Group::new(t!("updates.notes.firmware"))
                .icon("sparkles")
                .actions(link("release", t!("updates.notes.details"), url, cx))
                .child(content),
        )
    }

    fn content(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if let Some(code) = &self.error {
            return vec![Notice::new(Tone::Danger).child(update_error(code)).into_any_element()];
        }
        let Some(target) = self.target.clone() else {
            return vec![loading(cx).into_any_element()];
        };
        if target.device_id.is_none() {
            let none = empty("usb", t!("updates.firmware.none"), t!("updates.firmware.connect"), cx);
            return vec![none.into_any_element()];
        }
        let device = self.device(&target, cx);
        let offered = self.offered(&target, cx);
        let changes = self.changes(&target, cx);
        [Some(device), offered, changes].into_iter().flatten().map(IntoElement::into_any_element).collect()
    }
}

fn mono(text: impl Into<SharedString>) -> Div {
    div().font_family(FONT_MONO).child(text.into())
}

fn link(id: &'static str, label: impl Into<SharedString>, url: &'static str, cx: &App) -> Div {
    h_flex()
        .gap_1()
        .items_center()
        .child(external_link(id, label, url, cx))
        .child(icon_sized("external-link", 12.).text_color(cx.palette().accent_text))
}

fn loading(cx: &App) -> Div {
    h_flex()
        .py_10()
        .gap_3()
        .items_center()
        .justify_center()
        .text_color(cx.palette().text_secondary)
        .child(Spinner::new())
        .child(t!("status.reading"))
}

impl Render for FirmwarePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let progress = &self.state.read(cx).firmware;
        let result = match progress.phase {
            firmware::Phase::Written => Some(Notice::new(Tone::Success).child(t!("updates.firmware.written"))),
            firmware::Phase::Cancelled => Some(Notice::new(Tone::Info).child(t!("updates.errors.cancelled"))),
            firmware::Phase::Error if self.error.is_none() => {
                let code = progress.error.as_deref().unwrap_or_default();
                Some(Notice::new(Tone::Danger).child(update_error(code)))
            }
            _ => None,
        };
        let scan = button("scan", t!("updates.firmware.refresh"))
            .icon(icon("refresh-cw"))
            .loading(self.target.is_none() && self.error.is_none())
            .on_click(cx.listener(|this, _, window, cx| this.scan_again(window, cx)));
        Page::new(t!("updates.firmware.title"))
            .description(t!("updates.firmware.description"))
            .actions(scan)
            .children(result)
            .children(self.content(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected(version: &str) -> Target {
        Target {
            device_id: Some("hid-1".into()),
            version: Some(version.into()),
            channel: Some(Channel::Fixed),
            board: Some(Board::Pico2W),
            can_reboot: true,
            bootloader: None,
        }
    }

    fn release(version: &str) -> FirmwareRelease {
        FirmwareRelease { version: version.into(), boards: vec![Board::Pico2W, Board::Waveshare] }
    }

    fn action(target: &Target, channel: Channel, version: &str) -> &'static str {
        plan(target, channel, target.board, Some(&release(version))).action
    }

    #[test]
    fn the_button_says_what_the_release_is_to_the_installed_one() {
        let target = connected("v0.8.1-lings.1");
        assert_eq!(action(&target, Channel::Fixed, "v0.8.1-lings.2"), "updates.firmware.install");
        assert_eq!(action(&target, Channel::Original, "v0.8.0"), "updates.firmware.switch");
        // A preview ahead of the published revision.
        let preview = connected("v0.8.1-lings.19-preview");
        assert_eq!(action(&preview, Channel::Fixed, "v0.8.1-lings.2"), "updates.firmware.rollback");
        // An unknown build has no channel to switch from.
        let unknown = Target { channel: None, ..connected("dev") };
        assert_eq!(action(&unknown, Channel::Fixed, "v0.8.1-lings.2"), "updates.firmware.install");
    }

    #[test]
    fn only_the_same_release_of_the_same_channel_is_current() {
        let target = connected("v0.8.1-lings.2");
        let current = |target: &Target, channel, version| plan(target, channel, None, Some(&release(version))).current;
        assert!(current(&target, Channel::Fixed, "v0.8.1-lings.2"));
        assert!(!current(&target, Channel::Fixed, "v0.8.1-lings.3"));
        assert!(!current(&target, Channel::Original, "v0.8.1-lings.2"));
        assert!(!current(&Target::default(), Channel::Fixed, "v0.8.1-lings.2"));
        assert!(!plan(&target, Channel::Fixed, None, None).current);
    }

    #[test]
    fn rp2350_requires_a_model_and_cannot_be_a_pico_w() {
        let rom = Target { device_id: Some("rom-1".into()), bootloader: Some("rp2350"), ..Target::default() };
        assert_eq!(candidates(&rom).collect::<Vec<_>>(), [Board::Pico2W, Board::Waveshare]);
        assert_eq!(candidates(&Target { bootloader: None, ..rom.clone() }).count(), 3);
        let unsupported = |board| plan(&rom, Channel::Fixed, board, Some(&release("v0.8.1-lings.2"))).unsupported;
        assert!(!unsupported(None));
        assert!(!unsupported(Some(Board::Waveshare)));
        assert!(unsupported(Some(Board::PicoW)));
    }

    #[test]
    fn notes_compare_only_within_a_channel() {
        let target = connected("v0.8.1-lings.1");
        assert_eq!(installed(&target, Channel::Fixed), Some("v0.8.1-lings.1"));
        assert_eq!(installed(&target, Channel::Original), None);
    }
}
