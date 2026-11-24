//! A weather applet for the COSMIC panel.
//!
//! The panel starts this binary and embeds its one window. The applet shows
//! an icon for the current weather and the current temperature beside it.

mod applet;
mod cache;
mod config;
mod disk_cache;
mod http;
mod panel;
// The forecast model, its reading from the weather service and the unit
// texts come before the view that shows them; until the panel shows a
// model, only the tests read most of it.
#[allow(dead_code, unused_imports)]
mod provider;
mod refresh;
mod schedule;
#[cfg(test)]
mod test_provider;
#[cfg(test)]
mod testing;
#[allow(dead_code)]
mod time;
#[allow(dead_code)]
mod units;
mod view;
mod window;

/// Prints one line to standard error, where the panel's session log
/// collects the output of its applets.
pub fn log(text: &str) {
    eprintln!("cosmic-applet-sundog: {text}");
}

fn main() -> cosmic::iced::Result {
    let panel = panel::PanelInputs::from_environment();
    cosmic::app::run::<applet::Sundog>(window::app_settings(&panel), panel)
}
