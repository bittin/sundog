//! A weather applet for the COSMIC panel.
//!
//! The panel starts this binary and embeds its one window. The applet shows
//! an icon for the current weather and the current temperature beside it.

mod applet;
// The settings are read by the refresh, which the panel does not run yet.
#[allow(dead_code)]
mod config;
// The cache and the transport serve the provider, which the panel does not
// call yet.
#[allow(dead_code)]
mod cache;
#[allow(dead_code)]
mod disk_cache;
#[allow(dead_code)]
mod http;
mod panel;
// The forecast model, its reading from the weather service and the unit
// texts come before the code that fetches and shows them; until the panel
// reads a model, only the tests use them.
#[allow(dead_code, unused_imports)]
mod provider;
#[cfg(test)]
mod testing;
// The schedule is driven by the refresh, which the panel does not run yet.
#[allow(dead_code)]
mod schedule;
#[allow(dead_code)]
mod time;
#[allow(dead_code)]
mod units;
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
