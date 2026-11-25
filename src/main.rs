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
mod popup;
mod provider;
mod refresh;
mod schedule;
#[cfg(test)]
mod test_provider;
#[cfg(test)]
mod testing;
mod time;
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
    let open = popup::start_page(std::env::var_os(popup::OPEN_VARIABLE).as_deref()).unwrap_or_else(
        |line| {
            log(&line);
            None
        },
    );
    let start = applet::Start {
        panel,
        open,
        system_zone: popup::system_zone_name(),
    };
    cosmic::app::run::<applet::Sundog>(window::app_settings(&start.panel), start)
}
