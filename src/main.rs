//! A weather applet for the COSMIC panel.
//!
//! The panel starts this binary and embeds its one window. The applet shows
//! an icon for the current weather and the current temperature beside it.

mod applet;
mod panel;
mod window;

fn main() -> cosmic::iced::Result {
    let panel = panel::PanelInputs::from_environment();
    cosmic::app::run::<applet::Sundog>(window::app_settings(&panel), panel)
}
