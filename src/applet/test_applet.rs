//! Makes the applets that the tests of the applet share, and hands them
//! messages as the event loop does, without its tasks.

use super::tests::button;
use super::{Clocks, Message, Page, PanelInputs, Sundog};
use crate::config::Settings;
use crate::provider::Forecast;
use crate::refresh::Refresh;
use crate::refresh::tests::{Counting, drive};
use cosmic::iced::window;
use cosmic::{Application, Core};

/// An applet just made over `refresh`, with no settings applied. It has a
/// main window, since the applet opens no popup without one.
pub(super) fn new_applet(refresh: Refresh) -> Sundog {
    let mut core = Core::default();
    core.set_main_window_id(Some(window::Id::unique()));
    let (applet, _) = Sundog::new(core, PanelInputs::default(), refresh);
    applet
}

/// An applet with `settings` applied and no job running, whose rounds give
/// `model`.
#[track_caller]
pub(super) fn settled_applet(model: Forecast, settings: Settings) -> Sundog {
    let provider = Counting::new(vec![Ok(())], model.clone());
    let mut applet = new_applet(Refresh::new(provider, None));
    // The applet reads the system's clocks, so the first rounds run at the
    // boot time of now, and the next one is due a whole interval later.
    let now = Clocks::read();
    let load = applet.refresh.settings_changed(settings, now);
    let second = now.boot.as_secs();
    let wall = model.now.unix() - second as i64;
    drive(&mut applet.refresh, load, second, wall);
    assert!(applet.refresh.idle());
    applet
}

impl Sundog {
    /// Hands `message` to the applet and drops the task that it gives
    /// back, so that nothing the task would do happens.
    pub(super) fn send(&mut self, message: Message) {
        let _ = self.update(message);
    }

    /// The settings that the applet goes by now.
    #[track_caller]
    pub(super) fn settings_in_force(&self) -> &Settings {
        self.refresh.settings().expect("settings were applied")
    }

    /// Opens the popup with a press of the panel button and goes to
    /// `page`; the popup opens on the forecast page.
    #[track_caller]
    pub(super) fn open_page(&mut self, page: Page) {
        self.send(Message::Pressed(button()));
        if page != Page::Forecast {
            self.send(Message::Show(page));
        }
        assert_eq!(self.popup.surface().map(|open| open.page), Some(page));
    }
}
