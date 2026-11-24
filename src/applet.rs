//! The panel button: the libcosmic application that the panel embeds.

use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Duration;

use cosmic::app::{Core, Task};
use cosmic::iced::event::{self, PlatformSpecific, wayland};
use cosmic::iced::{Alignment, Event, Rectangle, Size, Subscription, window};
use cosmic::widget::wayland::tooltip::widget::Tooltip;
use cosmic::widget::{self, autosize};
use cosmic::{Element, theme};

use crate::panel::{PanelInputs, TextStyle};
use crate::window::{self as applet_window, Layout, SPACING};

/// The application ID. libcosmic uses it as the window's app ID, which is
/// how the panel and the compositor know the window, and later as the name
/// of the config and cache folders.
pub const APP_ID: &str = "io.github.elalonde.sundog";

/// The icon shown while there is no forecast to show.
const NO_DATA_ICON: &str = "weather-symbolic";

/// The temperature text shown while there is no temperature to show.
const NO_DATA_TEXT: &str = "--°F";

/// The tooltip while the applet has no place to show the weather for.
const NO_PLACE_TOOLTIP: &str = "No place set";

/// How long the pointer rests on the button before the tooltip shows.
const TOOLTIP_DELAY: Duration = Duration::from_millis(100);

/// The ID of the widget that sizes the window to the button. libcosmic
/// tracks the window's size under this ID between layouts.
static AUTOSIZE_ID: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("sundog-autosize"));

/// The tooltip's popup window. There is at most one tooltip at a time.
static TOOLTIP_WINDOW: LazyLock<window::Id> = LazyLock::new(window::Id::unique);

/// The class of the panel button: libcosmic's style for a button in the
/// panel, which shows its hover and press states the way the panel's own
/// applets do.
pub fn button_class() -> theme::Button {
    theme::Button::AppletIcon
}

pub struct Sundog {
    core: Core,
    panel: PanelInputs,
    /// The largest size that the panel suggests for the window, once it has
    /// sent one.
    bound: Option<Size>,
}

#[derive(Clone, Debug)]
pub enum Message {
    /// The panel suggested a new largest size for the window.
    Bounds(Option<Size>),
    /// The button was pressed. The popup that a press opens comes later; for
    /// now the press only keeps the button in its enabled look.
    Pressed,
    /// A popup to open or close, passed on to libcosmic.
    Surface(cosmic::surface::Action<Message>),
}

impl cosmic::Application for Sundog {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = PanelInputs;
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, panel: Self::Flags) -> (Self, Task<Message>) {
        applet_window::make_applet_core(&mut core);
        // libcosmic gives a window with no resize border, but the window
        // itself stays resizable unless it is told otherwise, and a
        // compositor could then let the user drag the panel button larger.
        let main = core.main_window_id().unwrap_or(window::Id::RESERVED);
        let task = window::set_resizable(main, false);
        let applet = Self {
            core,
            panel,
            bound: None,
        };
        (applet, task)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Bounds(bound) => self.bound = bound,
            Message::Pressed => {}
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        event::listen_with(suggested_bounds)
    }

    fn view(&self) -> Element<'_, Message> {
        let anchor = self.panel.anchor;
        let metrics = self.panel.size.metrics();
        let icon = widget::icon::from_name(NO_DATA_ICON)
            .symbolic(true)
            .size(metrics.icon)
            .icon()
            .class(on_background_icon());
        let text = styled_text(metrics.text, NO_DATA_TEXT);
        let content: Element<'_, Message> = match applet_window::layout(anchor) {
            Layout::Row => widget::row::with_capacity(2)
                .push(icon)
                .push(text)
                .spacing(SPACING)
                .align_y(Alignment::Center)
                .into(),
            Layout::Column => widget::column::with_capacity(2)
                .push(icon)
                .push(text)
                .spacing(SPACING)
                .align_x(Alignment::Center)
                .into(),
        };
        let (horizontal, vertical) = applet_window::button_padding(anchor, metrics);
        let button = widget::button::custom(
            widget::container(content)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding([vertical, horizontal])
        .class(button_class())
        .on_press(Message::Pressed);

        let parent = self.core.main_window_id().unwrap_or(window::Id::RESERVED);
        let tooltip = Tooltip::new(
            button,
            Some(move |button: Rectangle| {
                applet_window::tooltip_settings(anchor, parent, *TOOLTIP_WINDOW, button)
            }),
            || {
                Element::from(autosize::autosize(
                    widget::layer_container(widget::text(NO_PLACE_TOOLTIP))
                        .layer(cosmic::cosmic_theme::Layer::Background)
                        .padding(4.0),
                    widget::Id::new("sundog-tooltip"),
                ))
            },
            Message::Surface(cosmic::surface::action::destroy_popup(*TOOLTIP_WINDOW)),
            Message::Surface,
        )
        .delay(TOOLTIP_DELAY);

        let mut sized = autosize::autosize(tooltip, AUTOSIZE_ID.clone());
        let (max_width, max_height) = applet_window::size_caps(anchor, self.bound);
        if let Some(width) = max_width {
            sized = sized.max_width(width);
        }
        if let Some(height) = max_height {
            sized = sized.max_height(height);
        }
        sized.into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(applet_window::style())
    }
}

/// Pick the panel's suggested window size out of the window events. The
/// panel sends it as the bounds of a Wayland configure, which only the main
/// window receives.
fn suggested_bounds(event: Event, _status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::PlatformSpecific(PlatformSpecific::Wayland(wayland::Event::Window(
            wayland::WindowEvent::SuggestedBounds(bound),
        ))) => Some(Message::Bounds(bound)),
        _ => None,
    }
}

/// The text of the button in the style that fits the panel's size.
fn styled_text(style: TextStyle, text: &str) -> widget::Text<'_, cosmic::Theme> {
    match style {
        TextStyle::Body => widget::text::body(text),
        TextStyle::Title4 => widget::text::title4(text),
        TextStyle::Title3 => widget::text::title3(text),
        TextStyle::Title2 => widget::text::title2(text),
    }
}

/// Symbolic icons take the theme's colour for content on the background, as
/// the text does, so that both stay readable on a dark or light panel.
fn on_background_icon() -> theme::Svg {
    theme::Svg::Custom(Rc::new(|theme: &cosmic::Theme| {
        cosmic::iced::widget::svg::Style {
            color: Some(theme.cosmic().background(theme.transparent).on.into()),
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The panel button uses libcosmic's style for applet buttons.
    #[test]
    fn panel_button_has_the_applet_class() {
        assert!(matches!(button_class(), theme::Button::AppletIcon));
    }
}
