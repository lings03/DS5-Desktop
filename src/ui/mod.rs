//! The GPUI interface.

pub mod artwork;
pub mod assets;
pub mod editors;
pub mod flyout;
pub mod kit;
pub mod main_window;
pub mod pages;
mod placement;
pub mod state;
pub mod theme;

use std::cell::Cell;
use std::rc::Rc;

use futures::channel::mpsc::UnboundedReceiver;
use futures::StreamExt as _;
use gpui_kit::component::Root;
use gpui_kit::{App, AppContext as _, Entity, QuitMode, WindowHandle};

use crate::backend::{self, Event};
use crate::i18n;
use crate::tray::Tray;
use main_window::MainWindow;
use state::AppState;

/// Everything that outlives the window. Closing the window to the tray drops
/// it completely; drafts and the device session are in the [`AppState`].
struct Desktop {
    app: backend::App,
    state: Entity<AppState>,
    tray: Option<Tray>,
    window: Option<WindowHandle<Root>>,
    flyout: Option<WindowHandle<Root>>,
    exit_code: Rc<Cell<i32>>,
}

/// Runs until the application quits, and returns the requested exit code.
pub fn run(app: backend::App, events: UnboundedReceiver<Event>, hidden: bool) -> i32 {
    let exit_code = Rc::new(Cell::new(0));
    let result = exit_code.clone();
    gpui_kit::application().with_quit_mode(QuitMode::Explicit).with_assets(assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        let settings = app.settings.snapshot();
        i18n::set_language(settings.language);
        theme::apply(settings.theme, cx);
        let state = cx.new(|cx| AppState::new(app.clone(), cx));
        backend::start(&app);
        let tray = Tray::new(&app).inspect_err(|error| log::error!("no tray icon: {error}")).ok();
        // Without a tray icon there would be no way to open a hidden window.
        let show = !hidden || tray.is_none();
        let desktop = Desktop { app, state, tray, window: None, flyout: None, exit_code };
        cx.spawn(async move |cx| desktop.pump(events, show, cx).await).detach();
    });
    result.get()
}

impl Desktop {
    async fn pump(mut self, mut events: UnboundedReceiver<Event>, show: bool, cx: &mut gpui_kit::AsyncApp) {
        if show {
            self.show_window(cx).await;
        }
        while let Some(event) = events.next().await {
            match event {
                Event::ShowWindow => self.show_window(cx).await,
                Event::Flyout(payload) => {
                    let previous = self.flyout.take();
                    let opened = cx.update(|cx| {
                        // Nothing follows the system theme while no window is open.
                        theme::apply(self.app.settings.snapshot().theme, cx);
                        flyout::Flyout::show(&self.state, payload, previous, cx)
                    });
                    self.flyout = opened.await;
                }
                Event::Quit => self.quit(cx).await,
                Event::Exit(code) => {
                    if let Some(window) = self.window {
                        // Closing the window saved it already, if it is gone.
                        let bounds = window.update(cx, |_, window, _| window.window_bounds());
                        bounds.map(|bounds| placement::save(self.app.config_dir(), bounds)).ok();
                    }
                    self.exit_code.set(code);
                    self.tray = None;
                    cx.update(|cx| cx.quit());
                    return;
                }
                event => {
                    if let Event::Settings(settings) = &event {
                        cx.update(|cx| {
                            i18n::set_language(settings.language);
                            theme::apply(settings.theme, cx);
                        });
                    }
                    let tray = !matches!(event, Event::Device(crate::device::DeviceEvent::Input(_)));
                    cx.update(|cx| self.state.update(cx, |state, cx| state.apply(event, cx)));
                    if let Some(icon) = self.tray.as_ref().filter(|_| tray) {
                        icon.refresh(&self.app);
                    }
                }
            }
        }
    }

    async fn show_window(&mut self, cx: &mut gpui_kit::AsyncApp) {
        if let Some(window) = self.window {
            // Fails once the user has closed it.
            if window.update(cx, |_, window, _| window.activate_window()).is_ok() {
                return;
            }
        }
        let opened = cx.update(|cx| MainWindow::open(&self.state, cx));
        self.window = opened.await.inspect_err(|error| log::error!("cannot open the window: {error}")).ok();
        self.app.set_window_open(self.window.is_some());
    }

    /// Asks about unsaved edits first, in the window.
    async fn quit(&mut self, cx: &mut gpui_kit::AsyncApp) {
        if self.app.has_unsaved() {
            self.show_window(cx).await;
            if self.window.is_some() {
                cx.update(|cx| self.state.update(cx, |_, cx| cx.emit(state::UiEvent::ConfirmQuit)));
                return;
            }
        }
        quit_now(&self.app, cx);
    }
}

/// Clearing the dongle's overlay takes a moment, so not on this thread.
fn quit_now(app: &backend::App, cx: &impl BackgroundSpawn) {
    let app = app.clone();
    cx.background(move || {
        app.quit();
    });
}

trait BackgroundSpawn {
    fn background(&self, task: impl FnOnce() + Send + 'static);
}

impl BackgroundSpawn for gpui_kit::AsyncApp {
    fn background(&self, task: impl FnOnce() + Send + 'static) {
        self.background_executor().spawn(async move { task() }).detach();
    }
}

impl BackgroundSpawn for App {
    fn background(&self, task: impl FnOnce() + Send + 'static) {
        self.background_executor().spawn(async move { task() }).detach();
    }
}
