//! The panel button: the libcosmic application that the panel embeds.

use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Duration;

use cosmic::app::{Core, Task};
use cosmic::iced::event::{self, PlatformSpecific, wayland};
use cosmic::iced::{Alignment, Event, Limits, Rectangle, Size, Subscription, window};
use cosmic::widget::wayland::tooltip::widget::Tooltip;
use cosmic::widget::{self, autosize};
use cosmic::{Element, theme};

use crate::config::Settings;
use crate::disk_cache::{self, DiskCache};
use crate::panel::{PanelInputs, TextStyle};
use crate::refresh::{Done, Job, Refresh};
use crate::schedule::{Clocks, TICK};
use crate::time::Time;
use crate::view;
use crate::window::{self as applet_window, Layout, SPACING};

/// The application ID. libcosmic uses it as the window's app ID, which is
/// how the panel and the compositor know the window, and later as the name
/// of the config and cache folders.
pub const APP_ID: &str = "io.github.elalonde.sundog";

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
    /// The forecast and the state of its refresh.
    refresh: Refresh,
    /// The boot time for which a wake-up is already set, so that each due
    /// round gets one wake-up, not one per message.
    wake_at: Option<Duration>,
}

#[derive(Clone, Debug)]
pub enum Message {
    /// The panel suggested a new largest size for the window.
    Bounds(Option<Size>),
    /// The settings were read, at start or after a change of their files.
    Settings(Settings),
    /// A background job ended. The result holds the whole memory cache, so
    /// it is boxed to keep the other messages small.
    Done(Box<Done>),
    /// A background job ended without a result, which happens only when
    /// the runtime shuts its thread down.
    Lost,
    /// The clocks are read every 30 s, to see a resume and to update the
    /// age of the data.
    Tick,
    /// The time set for the next round has come.
    Wake,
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

    fn init(core: Core, panel: Self::Flags) -> (Self, Task<Message>) {
        let provider = crate::provider::provider();
        let disk = disk_cache::account_folder().map(|f| DiskCache::new(f, provider.identity()));
        if disk.is_none() {
            crate::log("no cache folder: neither XDG_CACHE_HOME nor HOME is an absolute path");
        }
        let (applet, resizable) = Self::new(core, panel, Refresh::new(provider, disk));
        // The settings are read once here rather than taken only from the
        // watcher, which sends nothing when it cannot start. The reading
        // is on a thread of its own, like every other use of the disk.
        let settings = cosmic::task::future(async {
            let settings = tokio::task::spawn_blocking(crate::config::read_at_start).await;
            Message::Settings(settings.unwrap_or_default())
        });
        (applet, cosmic::task::batch([resizable, settings]))
    }

    // Every arm changes memory only and returns at once: the disk and the
    // network are reached only by the jobs that `after` starts on other
    // threads, so the panel answers while a request hangs.
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Settings(settings) => {
                let job = self.refresh.settings_changed(settings, Clocks::read());
                return self.after(job);
            }
            Message::Done(done) => {
                let from_disk = done.is_load();
                let job = self.refresh.finished(*done, Clocks::read());
                // One line at start tells whether the panel could show the
                // saved forecast before any request, which is otherwise
                // hard to tell from a panel that shows data either way.
                if from_disk && self.refresh.model().is_some() {
                    let shown = view::panel(&self.refresh.view_state(), Time::now());
                    crate::log(&format!("at start the saved forecast shows {}", shown.text));
                }
                return self.after(job);
            }
            Message::Lost => {
                let job = self.refresh.lost(Clocks::read());
                return self.after(job);
            }
            Message::Tick => {
                let job = self.refresh.tick(Clocks::read());
                return self.after(job);
            }
            Message::Wake => {
                self.wake_at = None;
                let job = self.refresh.poll(Clocks::read());
                return self.after(job);
            }
            Message::Bounds(bound) => self.bound = bound,
            Message::Pressed => {}
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            event::listen_with(suggested_bounds),
            self.core
                .watch_config::<Settings>(APP_ID)
                .map(|update| Message::Settings(update.config)),
            cosmic::iced::time::every(TICK).map(|_| Message::Tick),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let anchor = self.panel.anchor;
        let metrics = self.panel.size.metrics();
        // The age shown is worked out again at each view; the tick every
        // 30 s makes a view even while no round ends.
        let shown = view::panel(&self.refresh.view_state(), Time::now());
        let icon = widget::icon::from_name(shown.icon)
            .symbolic(true)
            .size(metrics.icon)
            .icon()
            .class(on_background_icon());
        let text = styled_text(metrics.text, shown.text);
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
        let lines = shown.tooltip;
        let tooltip = Tooltip::new(
            button,
            Some(move |button: Rectangle| {
                applet_window::tooltip_settings(anchor, parent, *TOOLTIP_WINDOW, button)
            }),
            move || {
                let column = lines.iter().fold(
                    widget::column::with_capacity(lines.len()),
                    |column, line| column.push(widget::text(line.clone())),
                );
                Element::from(autosize::autosize(
                    widget::layer_container(column)
                        .layer(cosmic::cosmic_theme::Layer::Background)
                        .padding(4.0),
                    widget::Id::new("sundog-tooltip"),
                ))
            },
            Message::Surface(cosmic::surface::action::destroy_popup(*TOOLTIP_WINDOW)),
            Message::Surface,
        )
        .delay(TOOLTIP_DELAY);

        autosize::autosize(tooltip, AUTOSIZE_ID.clone())
            .limits(self.window_limits())
            .into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(applet_window::style())
    }
}

impl Sundog {
    /// The applet with the refresh it shows, which the tests give a
    /// provider of their own.
    fn new(mut core: Core, panel: PanelInputs, refresh: Refresh) -> (Self, Task<Message>) {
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
            refresh,
            wake_at: None,
        };
        (applet, task)
    }

    /// The limits that `view` gives the widget that sizes the window, from
    /// the last bound that the panel suggested.
    fn window_limits(&self) -> Limits {
        applet_window::window_limits(self.bound)
    }

    /// The tasks that follow a change of the refresh: the job it handed
    /// back, run on a thread of its own, and a wake-up at the time of the
    /// next round when that time has changed.
    fn after(&mut self, job: Option<Job>) -> Task<Message> {
        let mut tasks: Vec<cosmic::Task<Message>> = Vec::new();
        if let Some(job) = job {
            tasks.push(cosmic::task::future(async move {
                match tokio::task::spawn_blocking(move || job.run()).await {
                    Ok(done) => Message::Done(Box::new(done)),
                    Err(_) => Message::Lost,
                }
            }));
        }
        let due = self.refresh.due();
        if due != self.wake_at {
            self.wake_at = due;
            if let Some(due) = due {
                // The sleep runs on the monotonic clock, which stops during a
                // suspend; the tick every 30 s catches a round that came due
                // while the system slept.
                let wait = due.saturating_sub(Clocks::read().boot);
                tasks.push(cosmic::task::future(async move {
                    tokio::time::sleep(wait).await;
                    Message::Wake
                }));
            }
        }
        cosmic::task::batch(tasks)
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
fn styled_text(style: TextStyle, text: String) -> widget::Text<'static, cosmic::Theme> {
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

    use crate::panel::Anchor;
    use crate::test_provider::{Almanac, Silent};
    use crate::units::Unit;
    use cosmic::Application;
    use std::sync::Arc;
    use std::time::Instant;

    // The panel button uses libcosmic's style for applet buttons.
    #[test]
    fn panel_button_has_the_applet_class() {
        assert!(matches!(button_class(), theme::Button::AppletIcon));
    }

    /// The message that the applet's event subscription makes of a bound
    /// that the panel sends in a Wayland configure.
    fn bound_message(bound: Option<Size>) -> Option<Message> {
        let event = Event::PlatformSpecific(PlatformSpecific::Wayland(wayland::Event::Window(
            wayland::WindowEvent::SuggestedBounds(bound),
        )));
        suggested_bounds(event, event::Status::Ignored, window::Id::RESERVED)
    }

    // The panel's bound goes from the Wayland event through `update` to the
    // limits of the window's sizing widget, on each axis on its own: on a
    // top panel (0, 30) caps the height and (40, 30) also the width along
    // the panel; on a left panel (30, 0) caps the width and (30, 40) also
    // the height. A bound of (0, 0), or the panel taking its bound back,
    // caps nothing, and other window events make no message.
    #[test]
    fn panel_bound_from_the_wayland_event_caps_the_window() {
        let free = f32::INFINITY;
        let cases = [
            (
                Anchor::Top,
                Some(Size::new(0.0, 30.0)),
                Size::new(free, 30.0),
            ),
            (
                Anchor::Top,
                Some(Size::new(40.0, 30.0)),
                Size::new(40.0, 30.0),
            ),
            (
                Anchor::Left,
                Some(Size::new(30.0, 0.0)),
                Size::new(30.0, free),
            ),
            (
                Anchor::Left,
                Some(Size::new(30.0, 40.0)),
                Size::new(30.0, 40.0),
            ),
            (
                Anchor::Top,
                Some(Size::new(0.0, 0.0)),
                Size::new(free, free),
            ),
        ];
        for (anchor, bound, expected) in cases {
            let panel = PanelInputs {
                anchor,
                ..PanelInputs::default()
            };
            let provider = Arc::new(Almanac::new(Arc::new(Silent)));
            let (mut applet, _) = Sundog::new(Core::default(), panel, Refresh::new(provider, None));
            assert_eq!(applet.window_limits().max(), Size::new(free, free));
            let message = bound_message(bound).expect("the bound makes a message");
            let _ = applet.update(message);
            assert_eq!(
                applet.window_limits().max(),
                expected,
                "{anchor:?} {bound:?}"
            );
            let _ = applet.update(bound_message(None).unwrap());
            assert_eq!(applet.window_limits().max(), Size::new(free, free));
        }
        let focus = Event::Window(window::Event::Focused);
        assert!(suggested_bounds(focus, event::Status::Ignored, window::Id::RESERVED).is_none());
    }

    // With a transport whose requests never end, a round is started and
    // then the clocks tick, the wake-up comes, the unit changes and the
    // panel is drawn: each update and each view returns within 100 ms,
    // since the round runs on a thread of its own and the messages change
    // memory only. The applet runs on a thread of its own here, so that a
    // view or update that waits on the round fails the test instead of
    // hanging it.
    #[test]
    fn update_and_view_return_at_once_while_a_request_hangs() {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let provider = Arc::new(Almanac::new(Arc::new(Silent)));
            let refresh = Refresh::new(provider, None);
            let (mut applet, _) = Sundog::new(Core::default(), PanelInputs::default(), refresh);
            let place = crate::refresh::tests::denver_settings();
            let load = applet
                .refresh
                .settings_changed(place.clone(), Clocks::read())
                .unwrap();
            let done = load.run();
            let celsius = Settings {
                unit: Unit::Celsius,
                ..place
            };
            let messages = [
                Message::Done(Box::new(done)),
                Message::Tick,
                Message::Wake,
                Message::Settings(celsius),
                Message::Pressed,
            ];
            let mut longest = Duration::ZERO;
            for message in messages {
                let start = Instant::now();
                let _ = applet.update(message);
                let _ = applet.view();
                longest = longest.max(start.elapsed());
            }
            sender.send(longest).unwrap();
        });
        let longest = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("update or view waited on the round");
        assert!(longest < Duration::from_millis(100), "{longest:?}");
    }
}
