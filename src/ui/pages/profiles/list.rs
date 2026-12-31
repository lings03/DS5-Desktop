//! The profiles in priority order. Every change is stored at once.

use std::collections::HashMap;

use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Context, Entity, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use rust_i18n::t;

use crate::i18n::plural;
use crate::model::profiles::*;
use crate::profiles::store::Profile;
use crate::ui::kit::*;
use crate::ui::pages::shared::follow;
use crate::ui::state::AppState;
use crate::ui::theme::*;

const VISIBLE_EXECUTABLES: usize = 3;

pub struct ProfileList {
    state: Entity<AppState>,
    refused: Option<Refused>,
    /// What a screen reader says after a move.
    announcement: SharedString,
    focus: HashMap<String, RowFocus>,
}

/// The last change, if the backend did not accept it.
struct Refused {
    issues: Vec<BackendIssue>,
    /// The ids of the document that was sent; the issues count by it.
    ids: Vec<String>,
}

struct RowFocus {
    name: FocusHandle,
    up: FocusHandle,
    down: FocusHandle,
}

impl RowFocus {
    fn new(cx: &mut App) -> Self {
        Self { name: cx.focus_handle(), up: cx.focus_handle(), down: cx.focus_handle() }
    }
}

impl ProfileList {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        follow(&state, cx);
        Self { state, refused: None, announcement: SharedString::default(), focus: HashMap::new() }
    }

    fn commit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Vec<Profile>)) -> bool {
        let mut config = self.state.read(cx).profiles.clone();
        change(&mut config.profiles);
        let ids = config.profiles.iter().map(|profile| profile.id.clone()).collect();
        let result = self.state.update(cx, |state, cx| state.save_profiles(config, cx));
        self.refused = result.err().map(|message| Refused { issues: parse_backend_issues(&message), ids });
        cx.notify();
        self.refused.is_none()
    }

    fn move_by(&mut self, id: &str, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let profiles = &self.state.read(cx).profiles.profiles;
        let count = profiles.len();
        let Some(index) = profiles.iter().position(|profile| profile.id == id) else { return };
        let Some(target) = index.checked_add_signed(delta).filter(|target| *target < count) else { return };
        let name = profiles[index].name.clone();
        if !self.commit(cx, |profiles| move_profile(profiles, index, delta)) {
            return;
        }
        self.announcement = t!("profiles.list.moved", name = name, position = target + 1, count = count).into();
        // The focus moves with the row, but an arrow at the end of the list is off.
        if let Some(focus) = self.focus.get(id) {
            if target == 0 && focus.up.is_focused(window) {
                focus.down.focus(window, cx);
            } else if target + 1 == count && focus.down.is_focused(window) {
                focus.up.focus(window, cx);
            }
        }
    }

    fn duplicate(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let profiles = &self.state.read(cx).profiles.profiles;
        let Some(index) = profiles.iter().position(|profile| profile.id == id) else { return };
        if self.commit(cx, |profiles| duplicate_profile(profiles, index)) {
            if let Some(copy) = self.state.read(cx).profiles.profiles.get(index + 1).map(|copy| copy.id.clone()) {
                self.focus.entry(copy).or_insert_with(|| RowFocus::new(cx)).name.focus(window, cx);
            }
        }
    }

    fn confirm_delete(&self, profile: &Profile, window: &mut Window, cx: &mut Context<Self>) {
        let list = cx.entity();
        let title = SharedString::from(t!("profiles.list.deleteTitle", name = profile.name));
        let id = profile.id.clone();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (list, id) = (list.clone(), id.clone());
            dialog
                .title(title.clone())
                .description(SharedString::from(t!("profiles.list.deleteBody")))
                .confirm()
                .ok_text(t!("profiles.list.deleteConfirm"))
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(t!("profiles.common.cancel"))
                .on_ok(move |_, _, cx| {
                    list.update(cx, |list, cx| list.commit(cx, |profiles| profiles.retain(|profile| profile.id != id)));
                    true
                })
        });
    }

    fn add_button(&self) -> Button {
        let state = self.state.clone();
        primary_button("add-profile", t!("profiles.list.add")).icon(icon("plus")).on_click(move |_, _, cx| {
            state.update(cx, |state, cx| {
                let draft = ProfileDraft::new(new_profile_id(&state.profiles.profiles));
                state.edit_profile(Some(draft), cx);
            });
        })
    }

    /// Why the last change was refused. Problems of a profile are at its row.
    fn refused_notice(&self) -> Option<AnyElement> {
        let refused = self.refused.as_ref()?;
        let general: Vec<_> = refused
            .issues
            .iter()
            .filter(|issue| issue.profile.is_none())
            .map(|issue| issue.message.as_str())
            .collect();
        let text = if general.is_empty() { t!("profiles.list.saveFailedRows") } else { general.join("; ").into() };
        let notice = Notice::new(Tone::Danger).title(t!("profiles.list.saveFailedTitle")).child(text);
        Some(div().p_3().child(notice).into_any_element())
    }

    fn row(&mut self, index: usize, count: usize, profile: &Profile, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.palette();
        let id = SharedString::from(&profile.id);
        let name = SharedString::from(&profile.name);
        let engine = &self.state.read(cx).engine;
        let badges = if profile.enabled { live_badges(engine, &profile.id) } else { Vec::new() };
        let live = !badges.is_empty();
        let problem = self.refused.as_ref().and_then(|refused| {
            let sent = refused.ids.iter().position(|sent| *sent == profile.id)?;
            let texts: Vec<_> = refused
                .issues
                .iter()
                .filter(|issue| issue.profile == Some(sent))
                .map(|issue| match &issue.entry {
                    Some(entry) => format!("{entry}: {}", issue.message),
                    None => issue.message.clone(),
                })
                .collect();
            (!texts.is_empty()).then(|| texts.join("; "))
        });
        let focus = self.focus.entry(profile.id.clone()).or_insert_with(|| RowFocus::new(cx));
        let (name_focus, up_focus, down_focus) = (focus.name.clone(), focus.up.clone(), focus.down.clone());

        let rank = h_flex()
            .flex_none()
            .size(px(24.))
            .items_center()
            .justify_center()
            .rounded(RADIUS_SM)
            .bg(if live { p.success_soft } else { p.bg_inset })
            .text_color(if live { p.success } else { p.text_secondary })
            .text_size(TEXT_XS)
            .font_weight(FontWeight::SEMIBOLD)
            .child((index + 1).to_string());

        let edited = profile.clone();
        let title = div()
            .id("name")
            .role(gpui_kit::Role::Button)
            .aria_label(name.clone())
            .track_focus(&name_focus)
            .tab_index(0)
            .max_w_full()
            .truncate()
            .rounded(px(4.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .font_weight(FontWeight::SEMIBOLD)
            .when(!profile.enabled, |title| title.text_color(p.text_secondary))
            .cursor_pointer()
            .hover(|style| style.text_color(p.accent_text).underline())
            .focus_visible(|style| style.border_color(p.focus))
            .on_click(cx.listener(move |this, _, _, cx| {
                let draft = ProfileDraft::from_profile(&edited);
                this.state.update(cx, |state, cx| state.edit_profile(Some(draft), cx));
            }))
            .child(name.clone());

        let hidden = profile.executables.len().saturating_sub(VISIBLE_EXECUTABLES);
        let programs = h_flex()
            .flex_wrap()
            .gap_x(px(10.))
            .text_size(TEXT_SM)
            .text_color(p.text_secondary)
            .when(profile.executables.is_empty(), |row| {
                row.child(div().text_color(p.warning).child(t!("profiles.list.noPrograms")))
            })
            .children(profile.executables.iter().take(VISIBLE_EXECUTABLES).enumerate().map(|(index, entry)| {
                let entry = SharedString::from(entry);
                div()
                    .id(("program", index))
                    .max_w_full()
                    .truncate()
                    .font_family(FONT_MONO)
                    .child(executable_file_name(&entry).to_owned())
                    .tooltip(move |window, cx| Tooltip::new(entry.clone()).build(window, cx))
            }))
            .when(hidden > 0, |row| {
                row.child(div().text_color(p.text_tertiary).child(t!("profiles.list.moreExecutables", count = hidden)))
            });

        let summary = summarize(profile);
        let buttons = |changes| match changes {
            0 => t!("profiles.list.customButtonsNone").into_owned(),
            changes => plural("profiles.list.customButtons", changes),
        };
        let effects: Vec<_> = [
            summary.identity.map(|model| ("gamepad-2", t!("profiles.list.emulates", model = model.name()).to_string())),
            summary.remap_changes.map(|changes| ("sliders-horizontal", buttons(changes))),
            summary.shortcut_slots.map(|slots| ("keyboard", plural("profiles.list.customShortcuts", slots))),
        ]
        .into_iter()
        .flatten()
        .collect();
        let effects = h_flex()
            .flex_wrap()
            .gap_x(px(14.))
            .gap_y_1()
            .text_size(TEXT_SM)
            .when(!profile.enabled, |row| row.text_color(p.text_secondary))
            .when(effects.is_empty(), |row| {
                row.child(div().text_color(p.text_tertiary).child(t!("profiles.list.doesNothing")))
            })
            .children(effects.into_iter().map(|(sign, text)| {
                h_flex()
                    .items_center()
                    .gap(px(5.))
                    .child(icon_sized(sign, 13.).text_color(p.text_tertiary))
                    .child(text)
            }));

        let toggle = {
            let id = profile.id.clone();
            let list = cx.entity();
            switch("enabled", t!("profiles.list.enable", name = name), profile.enabled, false, move |on, _, cx| {
                list.update(cx, |list, cx| {
                    list.commit(cx, |profiles| {
                        if let Some(profile) = profiles.iter_mut().find(|profile| profile.id == id) {
                            profile.enabled = on;
                        }
                    });
                });
            })
        };
        let tool = |key: &'static str, sign: &str, label: SharedString, disabled: bool| {
            let color = if disabled { p.text_disabled } else { p.text_secondary };
            icon_button(key, sign, label).small().text_color(color).disabled(disabled)
        };
        let step = |delta: isize| {
            let id = profile.id.clone();
            move |this: &mut Self, _: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                this.move_by(&id, delta, window, cx);
            }
        };
        let up = SharedString::from(t!("profiles.list.moveUp", name = name));
        let down = SharedString::from(t!("profiles.list.moveDown", name = name));
        let copied = profile.id.clone();
        let deleted = profile.clone();
        let tools = h_flex()
            .gap(px(2.))
            .child(
                tool("up", "arrow-up", up.clone(), index == 0)
                    .tooltip(format!("{up} (Alt+↑)"))
                    .track_focus(&up_focus)
                    .on_click(cx.listener(step(-1))),
            )
            .child(
                tool("down", "arrow-down", down.clone(), index + 1 == count)
                    .tooltip(format!("{down} (Alt+↓)"))
                    .track_focus(&down_focus)
                    .on_click(cx.listener(step(1))),
            )
            .child(
                tool("duplicate", "copy", t!("profiles.list.duplicate", name = name).into(), false)
                    .on_click(cx.listener(move |this, _, window, cx| this.duplicate(&copied, window, cx))),
            )
            .child(
                tool("delete", "trash-2", t!("profiles.list.delete", name = name).into(), false)
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(p.text_secondary)
                            .hover(p.danger_soft)
                            .hover_foreground(p.danger)
                            .active(p.danger_soft),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.confirm_delete(&deleted, window, cx))),
            );

        let moved = profile.id.clone();
        let marker = if problem.is_some() { Some(p.danger) } else { live.then_some(p.success) };
        h_flex()
            .id(id)
            .role(gpui_kit::Role::ListItem)
            .aria_label(name)
            .relative()
            .items_start()
            .gap_3()
            .px_4()
            .py(px(14.))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let delta = match event.keystroke.key.as_str() {
                    "up" if event.keystroke.modifiers.alt => -1,
                    "down" if event.keystroke.modifiers.alt => 1,
                    _ => return,
                };
                cx.stop_propagation();
                this.move_by(&moved, delta, window, cx);
            }))
            .children(marker.map(|color| {
                div().absolute().left_0().top(px(14.)).bottom(px(14.)).w(px(3.)).rounded_r(px(3.)).bg(color)
            }))
            .child(rank)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_x_2()
                            .gap_y_1()
                            .child(title)
                            .when(!profile.enabled, |row| {
                                row.child(tag(Tone::Neutral, t!("profiles.list.disabledTag"), cx))
                            })
                            .children(badges.into_iter().map(|badge| live_tag(badge, cx))),
                    )
                    .child(programs)
                    .child(effects)
                    .children(problem.map(|text| div().text_size(TEXT_SM).text_color(p.danger).child(text))),
            )
            .child(v_flex().flex_none().items_end().gap_2().child(toggle).child(tools))
            .into_any_element()
    }
}

impl Render for ProfileList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let profiles = self.state.read(cx).profiles.profiles.clone();
        if profiles.is_empty() {
            return card(cx)
                .child(
                    empty("layers", t!("profiles.list.emptyTitle"), t!("profiles.list.emptyBody"), cx)
                        .child(div().mt_2().child(self.add_button())),
                )
                .into_any_element();
        }
        let count = profiles.len();
        let rows: Vec<_> =
            profiles.iter().enumerate().map(|(index, profile)| self.row(index, count, profile, cx)).collect();
        v_flex()
            .child(
                Group::new(t!("profiles.list.title"))
                    .description(t!("profiles.list.priority"))
                    .icon("layers")
                    .flush()
                    .actions(self.add_button().small())
                    .children(self.refused_notice())
                    .children(rows),
            )
            .child(LiveRegion::new("moved", self.announcement.clone()).absolute().size_0().overflow_hidden())
            .into_any_element()
    }
}

pub fn live_tag(badge: LiveBadge, cx: &App) -> impl IntoElement {
    let text = match badge {
        LiveBadge::Emulating(model) => t!("profiles.live.emulating", model = model.name()),
        LiveBadge::Running => t!("profiles.live.running"),
        LiveBadge::Mapping => t!("profiles.live.mapping"),
        LiveBadge::Lingering => return tag(Tone::Warning, t!("profiles.live.lingering"), cx),
    };
    icon_tag(if badge == LiveBadge::Mapping { Tone::Info } else { Tone::Success }, "live-dot", text, cx)
}
