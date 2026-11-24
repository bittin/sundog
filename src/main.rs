//! A weather applet for the COSMIC panel.
//!
//! The panel starts this binary and embeds its one window. The applet shows
//! an icon for the current weather and the current temperature beside it.

mod applet;

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<applet::Sundog>(())
}
