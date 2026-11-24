//! The panel button: the libcosmic application that the panel embeds.

use cosmic::app::{Core, Task};
use cosmic::iced::Alignment;
use cosmic::widget;
use cosmic::{Element, theme};

/// The application ID. libcosmic uses it as the window's app ID, which is
/// how the panel and the compositor know the window, and later as the name
/// of the config and cache folders.
pub const APP_ID: &str = "io.github.elalonde.sundog";

/// The icon shown while there is no forecast to show.
const NO_DATA_ICON: &str = "weather-symbolic";

/// The temperature text shown while there is no temperature to show.
const NO_DATA_TEXT: &str = "--°F";

pub struct Sundog {
    core: Core,
}

#[derive(Clone, Debug)]
pub enum Message {}

impl cosmic::Application for Sundog {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<Message>) {
        (Self { core }, Task::none())
    }

    fn view(&self) -> Element<'_, Message> {
        let applet = &self.core.applet;
        let (icon_size, _) = applet.suggested_size(true);
        let (major_padding, _) = applet.suggested_padding(true);
        let content = widget::row::with_capacity(2)
            .push(
                widget::icon::from_name(NO_DATA_ICON)
                    .symbolic(true)
                    .size(icon_size),
            )
            .push(applet.text(NO_DATA_TEXT))
            .spacing(4)
            .align_y(Alignment::Center);
        widget::button::custom(widget::container(content).center_y(cosmic::iced::Length::Fill))
            .padding([0, major_padding])
            .class(theme::Button::AppletIcon)
            .into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
