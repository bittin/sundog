//! A weather applet for the COSMIC panel.
//!
//! The panel starts this binary and embeds its one window. The applet shows
//! an icon for the current weather and the current temperature beside it.

mod applet;
// The cache and the transport serve the provider, which the panel does not
// call yet.
#[allow(dead_code)]
mod cache;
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
#[allow(dead_code)]
mod time;
#[allow(dead_code)]
mod units;
mod window;

fn main() -> cosmic::iced::Result {
    let panel = panel::PanelInputs::from_environment();
    cosmic::app::run::<applet::Sundog>(window::app_settings(&panel), panel)
}
