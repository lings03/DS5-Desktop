//! The editor of one profile. It edits the draft in the [`AppState`]; saving
//! stores the whole document with this profile replaced.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyView, App, AppContext as _, Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use rust_i18n::t;

use super::list::live_tag;
use super::{app_picker, notices};
use crate::device::protocol::REMAP_REPORT_SIZE;
use crate::i18n::plural;
use crate::model::profiles::*;
use crate::model::remap::identity_remap;
use crate::profiles::matching::is_path_pattern;
use crate::profiles::store::Identity;
use crate::shell::Model;
use crate::ui::editors::remap::{RemapChanged, RemapEditor};
use crate::ui::editors::shortcuts::{ShortcutsChanged, ShortcutsEditor};
use crate::ui::kit::*;
use crate::ui::pages::shared::UnsavedBar;
use crate::ui::state::AppState;
use crate::ui::theme::*;

const IDENTITIES: [Identity; 3] = [Identity::Native, Identity::Dualsense, Identity::DualsenseEdge];

pub struct ProfileEditor {
    state: Entity<AppState>,
    name: Entity<InputState>,
    /// The name of a new profile is not missing before it was typed in.
    name_touched: bool,
    program: Entity<InputState>,
    /// Why the last program was not added.
    note: Option<SharedString>,
    browsing: bool,
    identity_focus: [FocusHandle; 3],
    buttons: Entity<RemapEditor>,
    shortcuts: Entity<ShortcutsEditor>,
}

impl ProfileEditor {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(t!("profiles.editor.namePlaceholder")));
        let program = cx.new(|cx| InputState::new(window, cx).placeholder(t!("profiles.editor.typePlaceholder")));
        let buttons = cx.new(|cx| RemapEditor::new(state.clone(), window, cx));
        let shortcuts = cx.new(|cx| ShortcutsEditor::new(state.clone(), window, cx));

        cx.observe_in(&state, window, |this, _, window, cx| this.sync(window, cx)).detach();
        cx.subscribe(&name, |this, input, event, cx| {
            let name = input.read(cx).value();
            let known = this.state.read(cx).profile_draft.as_ref().is_none_or(|draft| draft.name == *name);
            if matches!(event, InputEvent::Change) && !known {
                this.name_touched = true;
                this.edit(cx, |draft| draft.name = name.into());
            }
        })
        .detach();
        cx.subscribe_in(&program, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                this.note = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.add_typed(window, cx),
            _ => {}
        })
        .detach();
        cx.subscribe(&buttons, |this, _, RemapChanged(table), cx| {
            this.edit(cx, |draft| draft.remap = Some(table.clone()));
        })
        .detach();
        cx.subscribe(&shortcuts, |this, _, ShortcutsChanged(slots), cx| {
            this.edit(cx, |draft| draft.shortcuts = Some(*slots));
        })
        .detach();
        if state.read(cx).profile_draft.as_ref().is_some_and(|draft| draft.is_new) {
            name.update(cx, |name, cx| name.focus(window, cx));
        }
        let mut this = Self {
            state,
            name,
            name_touched: false,
            program,
            note: None,
            browsing: false,
            identity_focus: std::array::from_fn(|_| cx.focus_handle()),
            buttons,
            shortcuts,
        };
        this.sync(window, cx);
        this
    }

    fn edit(&self, cx: &mut App, change: impl FnOnce(&mut ProfileDraft)) {
        edit(&self.state, cx, change);
    }

    /// The handler of a control that edits the draft.
    fn change<T: 'static>(
        &self,
        change: impl Fn(&mut ProfileDraft, T) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let state = self.state.clone();
        move |value, _, cx| edit(&state, cx, |draft| change(draft, value))
    }

    /// Hands the draft to the controls that keep a value of their own.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let app = self.state.read(cx);
        let Some(draft) = &app.profile_draft else { return };
        let name = (self.name.read(cx).value() != draft.name).then(|| draft.name.clone());
        let model = real_model(app).unwrap_or(Model::DualSense);
        let remap = draft.remap.clone().map(|table| {
            let global = app.session.remap.base().cloned();
            (table, global.unwrap_or_else(|| identity_remap(REMAP_REPORT_SIZE)))
        });
        let stored = app.saved_profile(&draft.id).and_then(|saved| ProfileDraft::from_profile(saved).shortcuts);
        let shortcuts = draft.shortcuts;
        if let Some(name) = name {
            self.name.update(cx, |input, cx| input.set_value(name, window, cx));
        }
        if let Some((table, global)) = remap {
            self.buttons.update(cx, |editor, cx| editor.set(&table, Some(&global), model, false, cx));
        }
        if let Some(slots) = shortcuts {
            self.shortcuts.update(cx, |editor, cx| editor.set(&slots, stored.as_ref(), false, cx));
        }
    }

    /// Adds a program to the draft, or says why not.
    fn add(&mut self, entry: &str, cx: &mut Context<Self>) -> bool {
        let mut added = false;
        self.edit(cx, |draft| added = add_executable(&mut draft.executables, entry));
        let entry = entry.trim();
        self.note = (!added && !entry.is_empty()).then(|| t!("profiles.editor.alreadyListed", entry = entry).into());
        cx.notify();
        added
    }

    fn add_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self.program.read(cx).value();
        let added = self.add(&entry, cx);
        self.program.update(cx, |input, cx| {
            if added {
                input.set_value("", window, cx);
            }
            input.focus(window, cx);
        });
    }

    fn browse(&mut self, cx: &mut Context<Self>) {
        self.browsing = true;
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("profiles.editor.add").into()),
        };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.browsing = false;
                cx.notify();
                let path = match chosen {
                    Ok(Ok(Some(paths))) => paths.into_iter().next(),
                    Ok(Err(error)) => {
                        this.state.update(cx, |state, cx| state.toast(Tone::Danger, error.to_string(), cx));
                        None
                    }
                    _ => None,
                };
                let Some(path) = path else { return };
                let entry = path.to_string_lossy();
                if !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("exe")) {
                    let name = executable_file_name(&entry).to_owned();
                    this.note = Some(DraftIssue::NoExe(name).message().into());
                } else if this.add(&entry, cx) {
                    this.edit(cx, |draft| {
                        if draft.name.trim().is_empty() {
                            draft.name = name_from_title("", &entry);
                        }
                    });
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Back to the list; unsaved edits are asked about.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.state.read(cx);
        let Some(draft) = app.profile_draft.as_ref().filter(|_| app.profile_dirty()) else {
            return self.state.update(cx, |state, cx| state.edit_profile(None, cx));
        };
        let can_save = !draft.issues().iter().any(DraftIssue::blocks_saving);
        let title = SharedString::from(match app.saved_profile(&draft.id) {
            Some(saved) => t!("profiles.editor.discardTitle", name = saved.name),
            None => t!("profiles.editor.discardTitleNew"),
        });
        let state = self.state.clone();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let keep = Button::new("keep")
                .ghost()
                .label(t!("profiles.editor.keepEditing"))
                .on_click(|_, window, cx| window.close_dialog(cx));
            let saved = state.clone();
            let save = button("save-and-leave", t!("profiles.editor.saveAndLeave")).on_click(move |_, window, cx| {
                window.close_dialog(cx);
                saved.update(cx, |state, cx| {
                    if state.save_profile_draft(cx) {
                        state.edit_profile(None, cx);
                    }
                });
            });
            let discarded = state.clone();
            let discard = Button::new("discard-profile")
                .danger()
                .label(t!("profiles.editor.discardConfirm"))
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    discarded.update(cx, |state, cx| state.edit_profile(None, cx));
                });
            dialog
                .title(title.clone())
                .description(SharedString::from(t!("profiles.editor.discardBody")))
                .footer(DialogFooter::new().child(keep).children(can_save.then_some(save)).child(discard))
        });
    }

    fn general(&self, draft: &ProfileDraft, form: &Form, cx: &App) -> Group {
        let label = SharedString::from(t!("profiles.editor.name"));
        let name = v_flex()
            .w(px(360.))
            .gap_1()
            .child(Input::new(&self.name).aria_label(label.clone()).when(form.failed(DraftField::Name), |input| {
                input.border_color(cx.palette().danger)
            }))
            .children(form.messages(DraftField::Name, cx));
        let enabled = SharedString::from(t!("profiles.editor.enabled"));
        let toggle = self.change(|draft, on| draft.enabled = on);
        Group::new(t!("profiles.editor.general"))
            .flush()
            .child(SettingRow::new("profile-name", label).changed(form.changed(DraftField::Name)).control(name))
            .child(
                SettingRow::new("profile-enabled", enabled.clone())
                    .description(t!("profiles.editor.enabledHint"))
                    .changed(form.changed(DraftField::Enabled))
                    .control(switch("profile-enabled", enabled, draft.enabled, false, toggle)),
            )
    }

    fn programs(&self, draft: &ProfileDraft, form: &Form, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let rows = draft.executables.iter().enumerate().map(|(index, entry)| {
            let problems = form.entry_messages(entry);
            let (kind, hint) = if is_path_pattern(entry) {
                (t!("profiles.editor.byPath"), t!("profiles.editor.byPathHint"))
            } else {
                (t!("profiles.editor.byName"), t!("profiles.editor.byNameHint"))
            };
            let remove = icon_button(("remove", index), "x", t!("profiles.editor.remove", entry = entry)).small();
            v_flex()
                .gap(px(2.))
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .min_h(px(36.))
                        .pl_3()
                        .pr_1()
                        .rounded(RADIUS_MD)
                        .bg(p.bg_subtle)
                        .border_1()
                        .border_color(if problems.is_empty() { gpui_kit::transparent_black() } else { p.danger })
                        .child(div().flex_1().min_w_0().truncate().font_family(FONT_MONO).child(entry.clone()))
                        .child(with_hint(("kind", index), hint, tag(Tone::Neutral, kind, cx)))
                        .child(remove.on_click(cx.listener(move |this, _, _, cx| {
                            this.edit(cx, |draft| {
                                if index < draft.executables.len() {
                                    draft.executables.remove(index);
                                }
                            });
                        }))),
                )
                .children(problems.into_iter().map(|text| {
                    div().pl_3().text_size(TEXT_SM).text_color(p.danger).child(text)
                }))
        });
        let rows: Vec<_> = rows.collect();

        let first = rows.is_empty();
        let running = t!("profiles.editor.addRunning");
        let running = if first { primary_button("add-running", running) } else { button("add-running", running) };
        let state = self.state.clone();
        let add = h_flex()
            .items_center()
            .gap_2()
            .child(
                running.icon(icon("plus")).on_click(move |_, window, cx| app_picker::open(&state, window, cx)),
            )
            .child(
                button("browse", t!("profiles.editor.browse"))
                    .icon(icon("folder-open"))
                    .loading(self.browsing)
                    .on_click(cx.listener(|this, _, _, cx| this.browse(cx))),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.program).aria_label(t!("profiles.editor.typeLabel")).font_family(FONT_MONO),
                ),
            )
            .child(
                button("add-typed", t!("profiles.editor.add"))
                    .icon(icon("plus"))
                    .disabled(self.program.read(cx).value().trim().is_empty())
                    .on_click(cx.listener(|this, _, window, cx| this.add_typed(window, cx))),
            );
        let help = h_flex()
            .items_start()
            .gap_2()
            .text_size(TEXT_SM)
            .text_color(p.text_secondary)
            .child(icon_sized("file-search", 14.).mt(px(3.)).text_color(p.text_tertiary))
            .child(div().flex_1().min_w_0().child(t!("profiles.editor.programsHelp")));
        section(
            Heading {
                icon: "app-window",
                title: t!("profiles.editor.programs").into(),
                description: t!("profiles.editor.programsDescription").into(),
                changed: form.changed(DraftField::Executables),
            },
            None,
            Group::untitled()
                .children((!first).then(|| v_flex().gap_1().children(rows)))
                .child(add)
                .children(self.note.clone().map(|note| {
                    div().text_size(TEXT_SM).text_color(p.text_secondary).child(note)
                }))
                .children(form.messages(DraftField::Executables, cx))
                .child(help),
            cx,
        )
    }

    fn identity(&self, draft: &ProfileDraft, form: &Form, cx: &mut Context<Self>) -> Div {
        let p = cx.palette();
        let app = self.state.read(cx);
        let controller = app.engine.controller.and_then(emulated_model);
        let grace = app.profiles.exit_grace_seconds;
        let choices = IDENTITIES.into_iter().enumerate().map(|(index, identity)| {
            let checked = draft.identity == identity;
            let (label, hint) = match emulated_model(identity) {
                None => (t!("profiles.editor.identityNative"), t!("profiles.editor.identityNativeHint")),
                Some(model @ Model::DualSense) => (model.name(), t!("profiles.editor.identityDualSenseHint")),
                Some(model @ Model::DualSenseEdge) => (model.name(), t!("profiles.editor.identityEdgeHint")),
            };
            let label = SharedString::from(label);
            let radio = div().flex_none().size(px(16.)).rounded_full().bg(p.bg_card);
            let radio = if checked {
                radio.border(px(5.)).border_color(p.accent)
            } else {
                radio.border_1().border_color(p.border_control_bottom)
            };
            v_flex()
                .id(("identity", index))
                .role(gpui_kit::Role::RadioButton)
                .aria_label(label.clone())
                .aria_description(hint.clone())
                .aria_selected(checked)
                .track_focus(&self.identity_focus[index])
                .tab_index(0)
                .tab_stop(checked)
                .flex_1()
                .min_w_0()
                .items_start()
                .gap_1()
                .px(px(14.))
                .py_3()
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(if checked { p.accent } else { p.border_control })
                .bg(if checked { p.accent_soft } else { p.bg_card })
                .focus_visible(|style| style.border_color(p.focus).shadow_xs())
                .when(!checked, |choice| choice.cursor_pointer().hover(|style| style.bg(p.bg_subtle)))
                .on_click(cx.listener(move |this, _, _, cx| this.edit(cx, |draft| draft.identity = identity)))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let step = match event.keystroke.key.as_str() {
                        "right" | "down" => 1,
                        "left" | "up" => IDENTITIES.len() - 1,
                        _ => return,
                    };
                    let next = (index + step) % IDENTITIES.len();
                    cx.stop_propagation();
                    this.identity_focus[next].focus(window, cx);
                    this.edit(cx, |draft| draft.identity = IDENTITIES[next]);
                }))
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(radio)
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(label)),
                )
                .child(div().text_size(TEXT_SM).text_color(p.text_secondary).child(hint))
                .when(identity_is_no_op(identity, controller), |choice| {
                    choice.child(tag(Tone::Neutral, t!("profiles.editor.noChange"), cx))
                })
        });
        let switches = draft.identity != Identity::Native && !identity_is_no_op(draft.identity, controller);
        let note = if switches {
            plural("profiles.editor.identityNote", grace as usize)
        } else {
            t!("profiles.editor.identityNoteNative").into()
        };
        let title = SharedString::from(t!("profiles.editor.identity"));
        section(
            Heading {
                icon: "gamepad-2",
                title: title.clone(),
                description: t!("profiles.editor.identityDescription").into(),
                changed: form.changed(DraftField::Identity),
            },
            None,
            Group::untitled()
                .child(
                    div()
                        .id("identities")
                        .role(gpui_kit::Role::RadioGroup)
                        .aria_label(title)
                        .flex()
                        .items_stretch()
                        .gap_2()
                        .children(choices),
                )
                .child(div().text_size(TEXT_SM).text_color(p.text_secondary).child(note)),
            cx,
        )
    }

    fn buttons(&self, draft: &ProfileDraft, form: &Form, cx: &App) -> Div {
        let global = self.state.read(cx).session.remap.base().cloned();
        let start = global.clone();
        let table = Table {
            icon: "sliders-horizontal",
            title: t!("profiles.editor.buttons").into(),
            use_global: t!("profiles.editor.useGlobal").into(),
            global_hint: t!("profiles.editor.globalButtonsHint").into(),
            field: DraftField::Remap,
            own: draft.remap.is_some(),
            connected: global.is_some(),
            same: global == draft.remap,
            editor: self.buttons.clone().into(),
        };
        let mode = self.change(move |draft, own| draft.use_own_remap(own, start.as_deref()));
        let copy = self.change(move |draft, ()| draft.remap.clone_from(&global));
        table.render(form, mode, copy, cx)
    }

    fn shortcuts(&self, draft: &ProfileDraft, form: &Form, cx: &App) -> Div {
        let global = self.state.read(cx).session.shortcuts.base().copied();
        let table = Table {
            icon: "keyboard",
            title: t!("profiles.editor.shortcuts").into(),
            use_global: t!("profiles.editor.useGlobalShortcuts").into(),
            global_hint: t!("profiles.editor.globalShortcutsHint").into(),
            field: DraftField::Shortcuts,
            own: draft.shortcuts.is_some(),
            connected: global.is_some(),
            same: global == draft.shortcuts,
            editor: self.shortcuts.clone().into(),
        };
        let mode = self.change(move |draft, own| draft.use_own_shortcuts(own, global.as_ref()));
        let copy = self.change(move |draft, ()| draft.shortcuts = global);
        table.render(form, mode, copy, cx)
    }
}

fn edit(state: &Entity<AppState>, cx: &mut App, change: impl FnOnce(&mut ProfileDraft)) {
    state.update(cx, |state, cx| {
        if let Some(draft) = &mut state.profile_draft {
            change(draft);
            cx.notify();
        }
    });
}

/// The model in the user's hands, as far as it is known.
fn real_model(app: &AppState) -> Option<Model> {
    let reported = app.engine.controller.and_then(emulated_model);
    reported.or_else(|| app.session.identity().map(|identity| identity.real))
}

/// What the fields say about themselves.
struct Form {
    is_new: bool,
    changes: Vec<DraftField>,
    issues: Vec<DraftIssue>,
    refused: Vec<BackendIssue>,
}

impl Form {
    /// Everything about a new profile is a change, so that is not marked.
    fn changed(&self, field: DraftField) -> bool {
        !self.is_new && self.changes.contains(&field)
    }

    /// The text and whether it is an error or only a hint, without what is
    /// about a single program.
    fn texts(&self, field: DraftField) -> impl Iterator<Item = (SharedString, bool)> + '_ {
        let own = self
            .issues
            .iter()
            .filter(move |issue| issue.field() == Some(field) && !matches!(issue, DraftIssue::NoExe(_)))
            .map(|issue| (issue.message().into(), issue.blocks_saving()));
        let refused = self
            .refused
            .iter()
            .filter(move |issue| issue.field == Some(field) && issue.entry.is_none())
            .map(|issue| (backend_text(issue), true));
        own.chain(refused)
    }

    fn failed(&self, field: DraftField) -> bool {
        self.texts(field).any(|(_, error)| error)
    }

    fn messages(&self, field: DraftField, cx: &App) -> Option<Div> {
        let p = cx.palette();
        let mut texts = self.texts(field).peekable();
        texts.peek()?;
        Some(v_flex().gap(px(2.)).text_size(TEXT_SM).children(texts.map(|(text, error)| {
            div().text_color(if error { p.danger } else { p.text_secondary }).child(text)
        })))
    }

    fn entry_messages(&self, entry: &str) -> Vec<SharedString> {
        let entry = entry.trim();
        let own = self.issues.iter().filter(|issue| matches!(issue, DraftIssue::NoExe(about) if about == entry));
        let refused = self.refused.iter().filter(|issue| issue.entry.as_deref() == Some(entry));
        own.map(|issue| issue.message().into()).chain(refused.map(backend_text)).collect()
    }

    /// What was refused about the profile as a whole.
    fn rejection(&self) -> Option<Notice> {
        if self.refused.is_empty() {
            return None;
        }
        let general: Vec<_> =
            self.refused.iter().filter(|issue| issue.field.is_none()).map(|issue| issue.message.as_str()).collect();
        let detail = (!general.is_empty()).then(|| general.join("; "));
        Some(
            Notice::new(Tone::Danger)
                .title(t!("profiles.editor.rejected"))
                .child(t!("profiles.editor.rejectedBody"))
                .children(detail.map(|text| div().font_family(FONT_MONO).text_size(TEXT_XS).child(text))),
        )
    }
}

fn backend_text(issue: &BackendIssue) -> SharedString {
    t!("profiles.issues.backend", message = issue.message).into()
}

struct Heading {
    icon: &'static str,
    title: SharedString,
    description: SharedString,
    changed: bool,
}

/// A group whose title can be marked as changed.
fn section(heading: Heading, actions: Option<Div>, body: Group, cx: &App) -> Div {
    let p = cx.palette();
    let dot = heading.changed.then(|| {
        let dot = div().size(px(7.)).rounded_full().bg(p.accent);
        with_hint("changed", t!("profiles.editor.changedSection"), dot)
    });
    let title = h_flex()
        .items_center()
        .gap_2()
        .child(div().text_size(TEXT_LG).font_weight(FontWeight::SEMIBOLD).child(heading.title.clone()))
        .children(dot);
    v_flex()
        .gap_3()
        .child(
            h_flex()
                .id(gpui_kit::ElementId::Name(heading.title))
                .items_center()
                .gap_3()
                .child(icon_sized(heading.icon, 16.).text_color(p.text_secondary))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(title)
                        .child(div().text_size(TEXT_SM).text_color(p.text_secondary).child(heading.description)),
                )
                .children(actions),
        )
        .child(body)
}

/// A table that is either the global one or the profile's own, with its editor.
struct Table {
    icon: &'static str,
    title: SharedString,
    use_global: SharedString,
    global_hint: SharedString,
    field: DraftField,
    own: bool,
    /// The global table is known, so it can be copied.
    connected: bool,
    /// The own table is a copy of the global one already.
    same: bool,
    editor: AnyView,
}

impl Table {
    fn render(
        self,
        form: &Form,
        on_mode: impl Fn(bool, &mut Window, &mut App) + 'static,
        on_copy: impl Fn((), &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Div {
        let p = cx.palette();
        let mode = segmented(
            format!("{}-mode", self.icon),
            &self.own,
            vec![Choice::new(false, self.use_global), Choice::new(true, t!("profiles.editor.custom"))],
            false,
            cx,
            on_mode,
        );
        let body = if self.own {
            let (text, hint) = if self.connected {
                (t!("profiles.editor.customHint"), t!("profiles.editor.copyFromGlobalHint"))
            } else {
                (t!("profiles.editor.customHintOffline"), t!("profiles.editor.copyNeedsDongle"))
            };
            let copy = Button::new(SharedString::from(format!("{}-copy", self.icon)))
                .ghost()
                .small()
                .icon(icon("copy"))
                .label(t!("profiles.editor.copyFromGlobal"))
                .tooltip(hint)
                .disabled(!self.connected || self.same)
                .on_click(move |_, window, cx| on_copy((), window, cx));
            let source = h_flex()
                .items_center()
                .gap_4()
                .child(div().flex_1().min_w_0().text_color(p.text_secondary).child(text))
                .child(copy);
            Group::untitled().bare().child(source).children(form.messages(self.field, cx)).child(self.editor)
        } else {
            Group::untitled().child(div().text_size(TEXT_SM).text_color(p.text_secondary).child(self.global_hint))
        };
        let heading = Heading {
            icon: self.icon,
            title: self.title,
            description: t!("profiles.editor.mappingDescription").into(),
            changed: form.changed(self.field),
        };
        section(heading, Some(mode), body, cx)
    }
}

fn with_hint(id: impl Into<gpui_kit::ElementId>, hint: impl Into<SharedString>, content: Div) -> impl IntoElement {
    use gpui_kit::component::tooltip::Tooltip;
    let hint = hint.into();
    content.id(id).tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
}

impl Render for ProfileEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.state.read(cx);
        let Some(draft) = app.profile_draft.clone() else { return div().into_any_element() };
        let saved = app.saved_profile(&draft.id);
        let issues = draft.issues();
        let blocked = issues.iter().find(|issue| issue.blocks_saving()).map(|issue| issue.message().into());
        // A new profile does not start out scolded. The bar still says what is missing.
        let shown = issues.into_iter().filter(|issue| match issue {
            DraftIssue::NameEmpty => !draft.is_new || self.name_touched,
            DraftIssue::DoesNothing => !draft.is_new || !draft.executables.is_empty(),
            _ => true,
        });
        let form = Form {
            is_new: draft.is_new,
            changes: draft.changes(saved),
            issues: shown.collect(),
            refused: app.profile_issues.clone(),
        };
        let typed = draft.name.trim();
        let title = match saved {
            Some(saved) => saved.name.clone(),
            None if typed.is_empty() => t!("profiles.editor.newTitle").into_owned(),
            None => typed.to_owned(),
        };
        let live = saved.is_some_and(|saved| saved.enabled);
        let badges = if live { live_badges(&app.engine, &draft.id) } else { Vec::new() };

        let mut bar = UnsavedBar::new(form.changes.len(), false);
        bar.blocked = blocked;
        bar.message = draft.is_new.then(|| t!("profiles.editor.unsavedNew").into());
        bar.save = Some((t!("profiles.editor.save").into(), t!("profiles.editor.saveHint").into()));
        let state = self.state.clone();
        let editor = cx.entity();
        let bar = bar.render(
            move |_, cx| {
                state.update(cx, |state, cx| state.save_profile_draft(cx));
            },
            move |window, cx| editor.update(cx, |this, cx| this.leave(window, cx)),
            cx,
        );
        let back = Button::new("back")
            .ghost()
            .small()
            .icon(icon("arrow-left"))
            .label(t!("profiles.editor.back"))
            .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx)));

        Page::new(title)
            .key(draft.id.clone())
            .description(t!("profiles.editor.description"))
            .wide()
            .leading(h_flex().ml(px(-10.)).child(back))
            .when(!badges.is_empty(), |page| {
                page.actions(h_flex().gap(px(6.)).children(badges.into_iter().map(|badge| live_tag(badge, cx))))
            })
            .footer(bar)
            .children(notices::render(&self.state, true, cx))
            .children(form.rejection())
            .children(form.issues.iter().filter(|issue| issue.field().is_none()).map(|issue| {
                Notice::new(Tone::Neutral).child(issue.message())
            }))
            .child(self.general(&draft, &form, cx))
            .child(self.programs(&draft, &form, cx))
            .child(self.identity(&draft, &form, cx))
            .child(self.buttons(&draft, &form, cx))
            .child(self.shortcuts(&draft, &form, cx))
            .into_any_element()
    }
}
