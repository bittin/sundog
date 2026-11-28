//! The panel button: the libcosmic application that the panel embeds.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use cosmic::app::{Core, Task};
use cosmic::iced::event::{self, PlatformSpecific, wayland};
use cosmic::iced::keyboard::{self, key::Named};
use cosmic::iced::runtime::platform_specific::wayland::popup::SctkPopupSettings;
use cosmic::iced::widget::text::{LineHeight, Wrapping};
use cosmic::iced::{
    Alignment, Color, Event, Length, Limits, Rectangle, Size, Subscription, window,
};
use cosmic::widget::wayland::tooltip::widget::Tooltip;
use cosmic::widget::{self, autosize};
use cosmic::{Element, theme};

use crate::config::{Folder, KeyWrite, PlaceWrite, Settings};
use crate::disk_cache::{self, DiskCache};
use crate::geocoder::{self, Geocoder};
use crate::panel::{Metrics, PanelInputs, TextStyle};
use crate::popup::{self, CurrentView, DayView, ForecastView, HourView, Page};
use crate::provider::alerts::Level;
use crate::refresh::{Done, Job, Refresh};
use crate::schedule::{Clocks, TICK};
use crate::settings::{self as page, SettingsPage, SettingsView};
use crate::time::Time;
use crate::units::Unit;
use crate::view::{self, Frames};
use crate::viewed::{self, Viewed};
use crate::window::{self as applet_window, Layout, POPUP_MAX_HEIGHT, SPACING};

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

/// The ID of the widget that sizes the forecast popup to its content.
static POPUP_AUTOSIZE_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("sundog-popup-autosize"));

/// The space between the popup's frame and its content, in logical pixels.
const POPUP_PADDING: f32 = 12.0;

/// The space between the parts of the popup, in logical pixels.
const POPUP_SPACING: f32 = 8.0;

/// The line height of the popup's header texts, in logical pixels: a
/// header text that wraps takes this much for each of its lines.
const HEADER_LINE: f32 = 24.0;

/// The height of the popup's bottom row, which holds one button.
const BOTTOM_ROW: f32 = 40.0;

/// The size of the icon of the current conditions, larger than the panel's.
const CURRENT_ICON: u16 = 48;

/// The size of the weather icon in an hourly or a daily row, in logical
/// pixels.
const HOUR_ICON: u16 = 20;

/// The gap between the items of one line of an hourly or a daily row.
const ITEM_SPACING: u16 = 8;

/// What the applet learns at start, outside the toolkit.
pub struct Start {
    pub panel: PanelInputs,
    /// The page that the start option, the `SUNDOG_OPEN` variable
    /// (`popup::OPEN_VARIABLE`), opens once the panel window is shown.
    pub open: Option<Page>,
    /// The name of the system's time zone, when it is known.
    pub system_zone: Option<String>,
}

/// The popup while it is open: its surface and the page it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OpenPopup {
    id: window::Id,
    page: Page,
    /// Whether it took the pointer grab, which only a press can give.
    grab: bool,
}

/// How long the watch of the settings waits with no further change before
/// it applies what it read. A transaction writes its keys one file at a
/// time, and an editor may save them one by one; applied at once, each key
/// would make a place that was never set, and a change of place starts a
/// round.
const WATCH_QUIET: Duration = Duration::from_millis(300);

/// One place search, to run off the applet's update.
struct SearchJob {
    id: u64,
    text: String,
    geocoder: Arc<dyn Geocoder>,
}

impl SearchJob {
    /// Sends the search and waits for its answer.
    fn run(self) -> Message {
        let outcome = self.geocoder.search(&self.text);
        Message::Found(self.id, self.text, outcome)
    }
}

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
    /// The popup, while it is open. There is at most one.
    popup: Option<OpenPopup>,
    /// The forecast page of the open popup, computed when it opens and again
    /// after each message while it stays open, so that its age, its `Now`
    /// row and the hours that ended follow the clock, the forecast and the
    /// settings without a reopening. It is dropped when the popup closes.
    forecast_page: Option<ForecastView>,
    /// The wall clock that the panel and the forecast page are computed at;
    /// the tests set a clock of their own to move time past the end of an
    /// hour or across a sunrise.
    wall: fn() -> Time,
    /// The weather icon that the panel showed last, so that the log tells
    /// of each change once.
    shown_icon: std::cell::Cell<Option<view::Icon>>,
    /// The page that the start option asks for, until the panel window is
    /// shown and the popup can open from it.
    open_at_start: Option<Page>,
    /// The panel button's rectangle in the window, as last seen, which the
    /// popup is placed against.
    button: Rectangle,
    /// The name of the system's time zone, read once at start.
    system_zone: Option<String>,
    /// The place search that the settings page uses.
    geocoder: Arc<dyn Geocoder>,
    /// The settings page's typed texts and last search, while the popup is
    /// open.
    settings_page: SettingsPage,
    /// The number of the last search sent, which tells its answer from
    /// those of earlier searches.
    last_search: u64,
    /// Where a place chosen on the settings page is written.
    config_folder: Folder,
    /// What the watch of the settings read last, until it has seen no
    /// further change for `WATCH_QUIET`.
    watched: Option<Settings>,
    /// The number of the last change that the watch saw.
    last_watched: u64,
    /// The IDs of the alerts whose card the user expanded, to show its full
    /// statement, in the popup that is open now. Only alerts whose card is
    /// still drawn are kept, and the set is emptied when the popup opens,
    /// so that each opening starts with every card collapsed.
    expanded_alerts: BTreeSet<String>,
    /// Whether the line that stands for the alert cards after the second
    /// was pressed in the popup that is open now. It holds through every
    /// new computation and change of page, and the popup opens again with
    /// the line in place.
    all_alerts: bool,
    /// The order of the forecast page's body as last logged, while the
    /// popup is open, so that each change is logged once.
    logged_body: Option<String>,
    /// Where the alerts that the user has read are kept across a restart;
    /// none with no cache folder, and then they live in memory only.
    viewed_store: Option<viewed::Store>,
    /// The moment the alert mark began to blink, while it blinks. The
    /// badged frame shows in the first 5 s from then, the plain one in the
    /// next 5 s, and so on, so that a new alert shows its "!" at once and
    /// a change of the icon or the level keeps the cycle where it is.
    blink_since: Option<Time>,
    /// The badged frame of the icon as last made, so that it is made again
    /// only when its file, its level or the panel's colour changes, not at
    /// each blink.
    badged: std::cell::RefCell<Option<Badged>>,
    /// The frame that the button showed last, so that a test can tell.
    #[cfg(test)]
    shown_frame: std::cell::Cell<Option<Frame>>,
    /// The tooltip text of the last view, so that a test can tell.
    #[cfg(test)]
    shown_tooltip: std::cell::RefCell<String>,
    /// How many times the badged frame was made, so that a test can tell
    /// that a blink reuses the kept one.
    #[cfg(test)]
    badged_made: std::cell::Cell<u32>,
    /// The number of the last change of the read alerts that was handed to
    /// a write.
    viewed_sent: u64,
}

#[derive(Clone, Debug)]
pub enum Message {
    /// The panel suggested a new largest size for the window.
    Bounds(Option<Size>),
    /// The settings to use when the read at start gave no answer, because
    /// the thread that read them failed: the defaults.
    Settings(Settings),
    /// The settings and the alerts that the user has read were read at
    /// start, the second before any alert list is held.
    Started(Settings, Viewed),
    /// The watch of the settings read them after a change of their files.
    Watched(Settings),
    /// The quiet time after change `n` that the watch saw has passed.
    Settled(u64),
    /// A background job ended. The result holds the whole memory cache, so
    /// it is boxed to keep the other messages small.
    Done(Box<Done>),
    /// The background job of this number ended without a result, which
    /// happens only when the runtime shuts its thread down.
    Lost(u64),
    /// The text of the search field changed.
    SearchInput(String),
    /// Enter in the search field, or its button: send a search.
    Search,
    /// The search of this number, for this text, ended.
    Found(u64, String, geocoder::Outcome),
    /// A result of the list was pressed, by its place in the list.
    Choose(usize),
    /// The text of the coordinates field changed.
    CoordinatesInput(String),
    /// Enter in the coordinates field, or its button: use the coordinates.
    UseCoordinates,
    /// A unit was chosen on the settings page.
    Unit(Unit),
    /// A refresh interval, in minutes, was chosen on the settings page.
    RefreshMinutes(u32),
    /// The clocks are read every 30 s, to see a resume and to update the
    /// age of the data.
    Tick,
    /// The time set for the next round has come.
    Wake,
    /// The button was pressed, at this rectangle in the window. A press
    /// opens the popup when it is closed and closes it when it is open.
    Pressed(Rectangle),
    /// The compositor showed a window or a popup for the first time, at
    /// this size.
    Opened(window::Id, Size),
    /// Escape was pressed in a window or popup that has the keyboard.
    Escape(window::Id),
    /// A window or popup was closed, by the applet or by the compositor.
    Closed(window::Id),
    /// A button of the popup asks for one of its pages.
    Show(Page),
    /// The alert card with this ID was pressed: anywhere on it while it is
    /// collapsed, which opens its full statement, or on its top line while
    /// it is expanded, which closes it.
    CardPressed(String),
    /// The button `Hide full statement` of the alert card with this ID was
    /// pressed.
    HideStatement(String),
    /// The line that stands for the alert cards after the second was
    /// pressed: every card is shown until the popup closes.
    ShowAllAlerts,
    /// The user opened the full statement of the alert with this ID. The
    /// press that expands a card sends it, once per press, and it is the
    /// only thing that makes an alert count as read and stops its blink:
    /// opening the popup, showing the tooltip, closing a card or showing
    /// the hidden cards do not, so that a glance silences no warning.
    StatementOpened(String),
    /// A popup to open or close, passed on to libcosmic.
    Surface(cosmic::surface::Action<Message>),
    /// The 5 s of one frame of the blinking alert mark have passed. It
    /// only makes a new view, which shows the other frame.
    Blink,
}

/// How long each frame of the blinking alert mark shows.
const BLINK_SECONDS: i64 = 5;

/// The timer of the blinking alert mark.
const BLINK: Duration = Duration::from_secs(BLINK_SECONDS as u64);

/// Which of the two frames of the icon the button shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    /// The weather icon as it is.
    Plain,
    /// The weather icon with the alert badge.
    Badged,
}

/// The badged frame of the icon, kept as one handle, with what it was made
/// from. The toolkit knows an icon by its handle, so a handle kept across
/// views is drawn from the toolkit's cache rather than parsed again.
struct Badged {
    file: &'static str,
    level: Level,
    ring: String,
    handle: widget::icon::Handle,
}

/// The background colour of `theme` as `#RRGGBB`, which rings the badge so
/// that it stands out of the icon as if cut out of it.
fn ring_colour(theme: &cosmic::Theme) -> String {
    let base = theme.cosmic().bg_color();
    crate::icons::hex_colour(base.red, base.green, base.blue)
}

impl cosmic::Application for Sundog {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = Start;
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, start: Self::Flags) -> (Self, Task<Message>) {
        let provider = crate::provider::provider();
        let folder = disk_cache::account_folder();
        let disk = folder
            .clone()
            .map(|f| DiskCache::new(f, provider.identity()));
        if disk.is_none() {
            crate::log("no cache folder: neither XDG_CACHE_HOME nor HOME is an absolute path");
        }
        let (mut applet, resizable) = Self::new(core, start.panel, Refresh::new(provider, disk));
        applet.open_at_start = start.open;
        applet.system_zone = start.system_zone;
        applet.viewed_store = folder.map(viewed::Store::new);
        // The settings are read once here rather than taken only from the
        // watcher, which sends nothing when it cannot start. The reading
        // is on a thread of its own, like every other use of the disk. The
        // read alerts come with them, whether or not a place is set, so
        // that they are known before the read of the disk cache, which
        // waits for the settings, shows the first alert.
        let store = applet.viewed_store.clone();
        let settings = cosmic::task::future(async move {
            let read = tokio::task::spawn_blocking(move || {
                let viewed = viewed::read_at_start(store.as_ref());
                (crate::config::read_at_start(), viewed)
            })
            .await;
            match read {
                Ok((settings, viewed)) => Message::Started(settings, viewed),
                Err(_) => Message::Settings(Settings::default()),
            }
        });
        (applet, cosmic::task::batch([resizable, settings]))
    }

    // The open popup's forecast page is computed again after every message,
    // not only after the ones known to change it today (the tick, the end
    // of a round, a change of the settings), so that no future message can
    // leave a stale page on the screen. It costs a few dozen short texts.
    fn update(&mut self, message: Message) -> Task<Message> {
        let mut task = self.handle(message);
        if let Some(written) = self.write_viewed() {
            task = cosmic::task::batch([task, written]);
        }
        // The blink starts with the badged frame at the moment the mark
        // begins to blink, and ends, with its timer, when it no longer does.
        let now = (self.wall)();
        let blinking = self.mark_frames(now) == Some(Frames::Blink);
        match (blinking, self.blink_since) {
            (true, None) => self.blink_since = Some(now),
            (false, Some(_)) => self.blink_since = None,
            _ => {}
        }
        self.forecast_page = self.popup.map(|_| self.forecast_view());
        // An alert whose card is gone, because it ended or a new list left
        // it out, is forgotten: should it come back, its card starts
        // collapsed. So is one whose card a new list moved behind the line
        // of the others, since a hidden card is never expanded: a press on
        // the line then shows it collapsed, and opens no statement.
        match &self.forecast_page {
            Some(page) => self.expanded_alerts.retain(|id| {
                page.alerts
                    .cards
                    .iter()
                    .any(|card| card.id == *id && !card.hidden)
            }),
            None => self.expanded_alerts.clear(),
        }
        self.log_body();
        task
    }

    // libcosmic asks this for every window it closes, the popup among them,
    // also when the compositor ended it after a click outside it.
    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        Some(Message::Closed(id))
    }

    fn view_window(&self, id: window::Id) -> Element<'_, Message> {
        match self.popup.filter(|p| p.id == id) {
            Some(open) => self.popup_view(open.page),
            None => widget::text::body("").into(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            event::listen_with(window_events),
            self.core
                .watch_config::<Settings>(APP_ID)
                .map(|update| Message::Watched(update.config)),
            cosmic::iced::time::every(TICK).map(|_| Message::Tick),
        ];
        // The timer of the blink exists only while the mark blinks, so that
        // the applet is not woken every 5 s with nothing to blink.
        if self.blink_since.is_some() {
            subscriptions.push(cosmic::iced::time::every(BLINK).map(|_| Message::Blink));
        }
        Subscription::batch(subscriptions)
    }

    fn view(&self) -> Element<'_, Message> {
        let anchor = self.panel.anchor;
        let metrics = self.panel.size.metrics();
        // The age and the icon's time of day are worked out again at each
        // view; the tick every 30 s makes a view even while no round ends.
        let now = (self.wall)();
        let shown = self.panel_view(now);
        // One line each time the weather icon changes, since the log is the
        // only way to see which icon a headless panel shows.
        if self.shown_icon.replace(Some(shown.icon)) != Some(shown.icon) {
            crate::log(&format!("panel icon: {}", shown.icon.describe()));
        }
        let frame = self.frame(shown.mark.as_ref(), now);
        #[cfg(test)]
        self.shown_frame.set(Some(frame));
        let badged = match (frame, &shown.mark) {
            (Frame::Badged, Some(mark)) => Some(self.badged_handle(
                view::badged_file(shown.icon),
                mark.level,
                ring_colour(&cosmic::theme::active()),
            )),
            _ => None,
        };
        let content = button_content(applet_window::layout(anchor), metrics, &shown, badged);
        let (horizontal, vertical) = applet_window::button_padding(anchor, metrics);
        let button = widget::button::custom(
            widget::container(content)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding([vertical, horizontal])
        .class(button_class())
        // The popup toggles on the press, not on the release.
        .on_press_down_with_rectange(|_, bounds| Message::Pressed(bounds));

        let parent = self.core.main_window_id().unwrap_or(window::Id::RESERVED);
        // The lines are one text, so that the tooltip reads as one block
        // and is sized by the text itself, the same in the panel and the
        // dock.
        let text = shown.tooltip.join("\n");
        #[cfg(test)]
        self.shown_tooltip.replace(text.clone());
        // While the popup is open the tooltip has no settings, which keeps
        // it from showing over the popup.
        let tooltip_settings = self.popup.is_none().then_some(move |button: Rectangle| {
            applet_window::tooltip_settings(anchor, parent, *TOOLTIP_WINDOW, button)
        });
        let tooltip = Tooltip::new(
            button,
            tooltip_settings,
            move || {
                Element::from(autosize::autosize(
                    widget::layer_container(widget::text(text.clone()))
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
            popup: None,
            open_at_start: None,
            button: Rectangle::default(),
            system_zone: None,
            forecast_page: None,
            wall: Time::now,
            shown_icon: std::cell::Cell::new(None),
            geocoder: geocoder::geocoder(),
            settings_page: SettingsPage::default(),
            last_search: 0,
            #[cfg(not(test))]
            config_folder: Folder::Account,
            // A test that runs a write lands it in a folder of its own,
            // never in the settings of the account that runs the tests.
            #[cfg(test)]
            config_folder: tests::scratch_folder(),
            watched: None,
            last_watched: 0,
            expanded_alerts: BTreeSet::new(),
            all_alerts: false,
            logged_body: None,
            viewed_store: None,
            viewed_sent: 0,
            blink_since: None,
            badged: std::cell::RefCell::new(None),
            #[cfg(test)]
            shown_frame: std::cell::Cell::new(None),
            #[cfg(test)]
            shown_tooltip: std::cell::RefCell::new(String::new()),
            #[cfg(test)]
            badged_made: std::cell::Cell::new(0),
        };
        (applet, task)
    }

    // Every arm changes memory only and returns at once: the disk and the
    // network are reached only by the jobs that `after` starts on other
    // threads, so the panel answers while a request hangs.
    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Settings(settings) => {
                let job = self.apply_settings(settings);
                return self.after(job);
            }
            Message::Started(settings, viewed) => {
                self.refresh.start_viewed(viewed);
                let job = self.apply_settings(settings);
                return self.after(job);
            }
            Message::Watched(settings) => {
                self.watched = Some(settings);
                self.last_watched += 1;
                let change = self.last_watched;
                return cosmic::task::future(async move {
                    tokio::time::sleep(WATCH_QUIET).await;
                    Message::Settled(change)
                });
            }
            Message::Settled(change) => {
                // Only the quiet time after the last change applies what
                // the watch read; an earlier one finds a later change.
                if change == self.last_watched
                    && let Some(settings) = self.watched.take()
                {
                    // New coordinates from another writer replace what is
                    // in the coordinates field, even within the same place
                    // text (the place as requests send it, such as
                    // `39.74,-104.99`), so that the open page shows the
                    // config. A change of another key leaves a half-typed
                    // text alone.
                    let moved = self.refresh.settings().is_none_or(|s| {
                        (s.latitude, s.longitude) != (settings.latitude, settings.longitude)
                    });
                    let job = self.apply_settings(settings);
                    if moved {
                        self.fill_coordinates();
                    }
                    return self.after(job);
                }
            }
            Message::SearchInput(text) => self.settings_page.search_field = text,
            Message::CoordinatesInput(text) => self.settings_page.coordinates_field = text,
            Message::Search => {
                if let Some(search) = self.search() {
                    // A search whose thread the runtime shut down ends as
                    // one that got no answer, so that the page does not
                    // show `Searching…` for ever.
                    let (id, text) = (search.id, search.text.clone());
                    return cosmic::task::future(async move {
                        tokio::task::spawn_blocking(move || search.run())
                            .await
                            .unwrap_or(Message::Found(
                                id,
                                text,
                                Err(geocoder::SearchError::Network),
                            ))
                    });
                }
            }
            Message::Found(id, text, outcome) => self.settings_page.found(id, &text, outcome),
            Message::Choose(index) => {
                if let Some((write, job)) = self.choose(index) {
                    let written = self.write(move |folder| write.run(folder));
                    return cosmic::task::batch([written, self.after(job)]);
                }
            }
            Message::UseCoordinates => {
                if let Some((write, job)) = self.use_coordinates() {
                    let written = self.write(move |folder| write.run(folder));
                    return cosmic::task::batch([written, self.after(job)]);
                }
            }
            Message::Unit(unit) => {
                let (write, job) = self.set_key(KeyWrite::Unit(unit));
                let written = self.write(move |folder| write.run(folder));
                return cosmic::task::batch([written, self.after(job)]);
            }
            Message::RefreshMinutes(minutes) => {
                let (write, job) = self.set_key(KeyWrite::RefreshMinutes(minutes));
                let written = self.write(move |folder| write.run(folder));
                return cosmic::task::batch([written, self.after(job)]);
            }
            Message::Done(done) => {
                let from_disk = done.is_load();
                let job = self.refresh.finished(*done, Clocks::read());
                // One line at start tells whether the panel could show the
                // saved forecast before any request, which is otherwise
                // hard to tell from a panel that shows data either way.
                if from_disk {
                    let shown = self.panel_view((self.wall)());
                    if self.refresh.model().is_some() {
                        crate::log(&format!("at start the saved forecast shows {}", shown.text));
                    }
                    // The same for the saved alerts, which the panel shows
                    // as a mark whether or not there is a forecast.
                    crate::log(&match shown.mark {
                        Some(mark) => format!(
                            "at start the panel shows the alert mark: {}, {}, {}",
                            mark.level.name(),
                            mark.badge,
                            mark.frames.name()
                        ),
                        None => "at start the panel shows no alert mark".to_owned(),
                    });
                }
                return self.after(job);
            }
            Message::Lost(id) => {
                let job = self.refresh.lost(id, Clocks::read());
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
            // The popup's messages touch neither the refresh nor the disk:
            // opening, closing and changing its page start no round.
            Message::Pressed(button) => {
                self.button = button;
                return match self.popup {
                    Some(_) => self.close_popup(),
                    None => self.open_popup(Page::Forecast, true),
                };
            }
            Message::Opened(id, size) => {
                if Some(id) == self.core.main_window_id() {
                    // The window holds only the button, so the window's
                    // rectangle is the button's until a press tells more.
                    if self.button.width <= 0.0 {
                        self.button = Rectangle::with_size(size);
                    }
                    if let Some(page) = self.open_at_start.take() {
                        return self.open_popup(page, false);
                    }
                } else if let Some(open) = self.popup.filter(|p| p.id == id) {
                    // The sway check reads this line to see that the popup
                    // reached the screen, since sway's tree lists no popups.
                    crate::log(&format!("popup shown: {}", open.page.name()));
                }
            }
            Message::Escape(id) => {
                if self.popup.is_some_and(|p| p.id == id) {
                    return self.close_popup();
                }
            }
            Message::Closed(id) => {
                // A close of an earlier popup, which can arrive after a new
                // one opened, leaves the new one open.
                if self.popup.is_some_and(|p| p.id == id) {
                    self.popup = None;
                    self.settings_page = SettingsPage::default();
                }
            }
            Message::Show(page) => {
                if let Some(open) = self.popup.as_mut() {
                    open.page = page;
                    if page == Page::Settings {
                        self.fill_coordinates();
                    }
                }
            }
            Message::CardPressed(id) => {
                // A card that is not drawn takes no press: a hidden card is
                // never expanded, and the press of a card whose alert has
                // just ended opens nothing.
                let drawn = self.forecast_page.as_ref().is_some_and(|page| {
                    page.alerts
                        .cards
                        .iter()
                        .any(|card| card.id == id && !card.hidden)
                });
                if !self.expanded_alerts.remove(&id) && drawn {
                    self.expanded_alerts.insert(id.clone());
                    return cosmic::task::message(cosmic::Action::App(Message::StatementOpened(
                        id,
                    )));
                }
            }
            Message::HideStatement(id) => {
                self.expanded_alerts.remove(&id);
            }
            Message::ShowAllAlerts => {
                if self.popup.is_some() {
                    self.all_alerts = true;
                }
            }
            Message::StatementOpened(id) => {
                self.refresh.statement_opened(&id, (self.wall)());
            }
            Message::Blink => {}
            Message::Surface(action) => {
                return surface_task(action);
            }
        }
        Task::none()
    }

    /// Opens the popup on `page`, with the pointer grab when a press opened
    /// it. The tooltip goes away first, so that it never covers the popup.
    fn open_popup(&mut self, page: Page, grab: bool) -> Task<Message> {
        self.popup = Some(OpenPopup {
            id: window::Id::unique(),
            page,
            grab,
        });
        self.expanded_alerts.clear();
        self.all_alerts = false;
        self.fill_coordinates();
        let Some(settings) = self.popup_settings() else {
            return Task::none();
        };
        let open = cosmic::surface::action::app_popup::<Sundog>(
            |_| cosmic::surface::action::LiveSettings::default(),
            move |_| settings.clone(),
            None,
        );
        cosmic::task::batch([
            surface_task(cosmic::surface::action::destroy_popup(*TOOLTIP_WINDOW)),
            surface_task(open),
        ])
    }

    /// Closes the popup. It opens on the forecast page the next time,
    /// whatever page it showed.
    fn close_popup(&mut self) -> Task<Message> {
        self.settings_page = SettingsPage::default();
        match self.popup.take() {
            Some(open) => surface_task(cosmic::surface::action::destroy_popup(open.id)),
            None => Task::none(),
        }
    }

    /// The settings of the open popup's surface: placed against the button
    /// on the side away from the panel, and as wide and as tall as the
    /// popup may be.
    fn popup_settings(&self) -> Option<SctkPopupSettings> {
        let open = self.popup?;
        let parent = self.core.main_window_id().unwrap_or(window::Id::RESERVED);
        Some(applet_window::forecast_popup_settings(
            self.panel.anchor,
            parent,
            open.id,
            self.button,
            open.grab,
        ))
    }

    /// Applies settings read from the files or chosen on the settings page,
    /// as one change. A change of place fills the coordinates field with
    /// the new place.
    fn apply_settings(&mut self, settings: Settings) -> Option<Job> {
        let before = self.refresh.place().map(|p| p.text.clone());
        let job = self.refresh.settings_changed(settings, Clocks::read());
        if self.refresh.place().map(|p| &p.text) != before.as_ref() {
            self.fill_coordinates();
        }
        job
    }

    /// Fills the coordinates field with the configured place.
    fn fill_coordinates(&mut self) {
        self.settings_page.fill_coordinates(self.refresh.place());
    }

    /// What the panel button shows at `now`, with the system's zone for a
    /// forecast that names none. There is no setting for the clock yet, so
    /// the sunrise and sunset times of the tooltip are on the 12-hour
    /// clock, as the times of the popup are.
    fn panel_view(&self, now: Time) -> view::Panel {
        let state = view::State {
            clock: popup::Clock::Twelve,
            system_zone: self.system_zone.as_deref(),
            ..self.refresh.view_state()
        };
        view::panel(&state, now)
    }

    /// Which frames the alert mark shows at `now`; none with no active
    /// alert.
    fn mark_frames(&self, now: Time) -> Option<Frames> {
        let state = self.refresh.view_state();
        let active = state.alerts.map_or_else(Vec::new, |list| list.active(now));
        view::mark(&state, &active).map(|mark| mark.frames)
    }

    /// The frame that the button shows at `now` for `mark`. While it
    /// blinks, the badged frame comes first: in the first 5 s from the
    /// start of the blink, then every other 5 s.
    fn frame(&self, mark: Option<&view::Mark>, now: Time) -> Frame {
        match mark.map(|mark| mark.frames) {
            None | Some(Frames::Plain) => Frame::Plain,
            Some(Frames::Steady) => Frame::Badged,
            Some(Frames::Blink) => {
                let since = self.blink_since.unwrap_or(now);
                let periods = now.seconds_since(since).div_euclid(BLINK_SECONDS);
                if periods.rem_euclid(2) == 0 {
                    Frame::Badged
                } else {
                    Frame::Plain
                }
            }
        }
    }

    /// The badged frame of the icon file `file` for an alert of `level`,
    /// ringed in `ring`: the kept one when it was made from the same three,
    /// else a new one, which is then kept.
    fn badged_handle(
        &self,
        file: &'static str,
        level: Level,
        ring: String,
    ) -> widget::icon::Handle {
        let mut kept = self.badged.borrow_mut();
        if let Some(badged) = kept.as_ref()
            && badged.file == file
            && badged.level == level
            && badged.ring == ring
        {
            return badged.handle.clone();
        }
        // Every file the view names is built in, which a test checks; an
        // empty image is still better than a panic in the panel.
        let bytes = crate::icons::bytes(file).unwrap_or_default();
        let bytes = crate::icons::badged(bytes, crate::icons::badge_fill(level), &ring);
        let handle = widget::icon::from_svg_bytes(bytes);
        #[cfg(test)]
        self.badged_made.set(self.badged_made.get() + 1);
        *kept = Some(Badged {
            file,
            level,
            ring,
            handle: handle.clone(),
        });
        handle
    }

    /// The write of the read alerts after their last change, when that
    /// change has not been handed to a write yet. It runs on a blocking
    /// thread; the store's numbers keep an older set from landing last.
    fn write_viewed(&mut self) -> Option<Task<Message>> {
        let change = self.refresh.viewed_changes();
        if change <= self.viewed_sent {
            return None;
        }
        self.viewed_sent = change;
        let store = self.viewed_store.clone()?;
        let viewed = self.refresh.viewed().clone();
        Some(
            cosmic::Task::future(async move {
                let _ = tokio::task::spawn_blocking(move || store.write(change, &viewed)).await;
            })
            .discard(),
        )
    }

    /// Runs a write of the settings on a blocking thread, since it touches
    /// the disk and the update must return at once.
    fn write(&self, write: impl FnOnce(&Folder) + Send + 'static) -> Task<Message> {
        let folder = self.config_folder.clone();
        cosmic::Task::future(async move {
            let _ = tokio::task::spawn_blocking(move || write(&folder)).await;
        })
        .discard()
    }

    /// The settings as the applet holds them, with one change made.
    fn changed(&self, change: impl FnOnce(&mut Settings)) -> Settings {
        let mut settings = self.refresh.settings().cloned().unwrap_or_default();
        change(&mut settings);
        settings
    }

    /// Uses the text of the coordinates field. Coordinates of another
    /// place are applied at once with no name, since a name found by the
    /// search belongs to the old place, and handed back to be written; the
    /// job is the round of the new place. A refused text, or one of the
    /// current place, gives nothing to write.
    fn use_coordinates(&mut self) -> Option<(PlaceWrite, Option<Job>)> {
        let (latitude, longitude) = self.settings_page.use_coordinates(self.refresh.place())?;
        let write = PlaceWrite {
            latitude,
            longitude,
            place_name: None,
        };
        let settings = self.changed(|s| {
            s.latitude = Some(latitude);
            s.longitude = Some(longitude);
            s.place_name = None;
        });
        let job = self.apply_settings(settings);
        Some((write, job))
    }

    /// Applies a unit or a refresh interval chosen on the settings page at
    /// once and hands it back to be written. A new unit only changes the
    /// texts; a new interval moves the next round, as from the config.
    fn set_key(&mut self, write: KeyWrite) -> (KeyWrite, Option<Job>) {
        let settings = self.changed(|s| match write {
            KeyWrite::Unit(unit) => s.unit = unit,
            KeyWrite::RefreshMinutes(minutes) => s.refresh_minutes = minutes,
        });
        (write, self.apply_settings(settings))
    }

    /// Starts a search of the search field's text, unless it is too short.
    /// Only the last search's answer is shown.
    fn search(&mut self) -> Option<SearchJob> {
        self.popup?;
        self.last_search += 1;
        let text = self.settings_page.begin_search(self.last_search)?;
        Some(SearchJob {
            id: self.last_search,
            text,
            geocoder: self.geocoder.clone(),
        })
    }

    /// Chooses the result at `index` of the list. The place and its name
    /// are applied at once, as one change, and handed back to be written;
    /// the job is the round of the new place.
    fn choose(&mut self, index: usize) -> Option<(PlaceWrite, Option<Job>)> {
        let chosen = self.settings_page.choose(index)?;
        let write = PlaceWrite {
            latitude: chosen.latitude,
            longitude: chosen.longitude,
            place_name: Some(chosen.label),
        };
        let settings = self.changed(|s| {
            s.latitude = Some(write.latitude);
            s.longitude = Some(write.longitude);
            s.place_name = write.place_name.clone();
        });
        let job = self.apply_settings(settings);
        Some((write, job))
    }

    /// The settings page as it is drawn now, from memory only.
    fn settings_view(&self) -> SettingsView {
        let settings = self.refresh.settings();
        let place = self.refresh.place();
        page::settings_view(
            &self.settings_page,
            page::Inputs {
                place_line: popup::place_line(
                    settings.and_then(Settings::place_name),
                    self.refresh.model(),
                    place.map(|p| p.text.as_str()),
                ),
                place,
                attribution: self.geocoder.attribution(),
                unit: settings.map_or(Settings::default().unit, |s| s.unit),
                refresh_minutes: settings
                    .map_or(Settings::default().refresh_minutes, |s| s.refresh_minutes),
            },
        )
    }

    /// The forecast page at the time of the wall clock, from memory only.
    fn forecast_view(&self) -> ForecastView {
        let state = self.refresh.view_state();
        let zone = popup::place_zone(
            state.model.and_then(|m| m.time_zone.as_deref()),
            self.system_zone.as_deref(),
        );
        popup::forecast_view(&popup::Inputs {
            model: state.model,
            now: (self.wall)(),
            unit: state.unit,
            refresh_minutes: state.refresh_minutes,
            place_name: self.refresh.settings().and_then(Settings::place_name),
            place: self.refresh.place().map(|p| p.text.as_str()),
            error: state.error,
            zone: &zone,
            alerts: state.alerts,
            alert_error: self.refresh.alert_error(),
            expanded: &self.expanded_alerts,
            all_alerts: self.all_alerts,
            // There is no setting for the clock yet; the times of the
            // alerts are on the 12-hour clock, as every other time of the
            // popup.
            clock: popup::Clock::Twelve,
        })
    }

    /// Logs the order of the forecast page's body when the popup opens and
    /// each time the order changes while it is open. The sway check reads
    /// these lines to see that the alert section comes first, since it
    /// cannot look into the popup.
    fn log_body(&mut self) {
        let body = self.forecast_page.as_ref().map(body_line);
        if body != self.logged_body {
            if let Some(line) = &body {
                crate::log(&format!("popup body: {line}"));
            }
            self.logged_body = body;
        }
    }

    /// The page that the popup shows, without its frame.
    fn popup_content(&self, page: Page) -> Element<'_, Message> {
        // The alert block is the same on every page: the forecast page's,
        // computed once for the open popup.
        let forecast = self
            .forecast_page
            .clone()
            .unwrap_or_else(|| self.forecast_view());
        match page {
            Page::Forecast => forecast_page(forecast),
            Page::Settings => settings_page(self.settings_view(), &forecast.alerts),
        }
    }

    /// The popup with its frame, sized to its content.
    fn popup_view(&self, page: Page) -> Element<'_, Message> {
        let frame = widget::container(self.popup_content(page))
            .padding(POPUP_PADDING)
            .width(Length::Fixed(applet_window::POPUP_WIDTH))
            .class(theme::Container::custom(applet_window::popup_frame));
        autosize::autosize(frame, POPUP_AUTOSIZE_ID.clone())
            .limits(applet_window::forecast_popup_limits())
            .into()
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
            let id = job.id();
            tasks.push(cosmic::task::future(async move {
                match tokio::task::spawn_blocking(move || job.run()).await {
                    Ok(done) => Message::Done(Box::new(done)),
                    Err(_) => Message::Lost(id),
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

/// Hands a surface action to libcosmic, which opens or closes the surface.
fn surface_task(action: cosmic::surface::Action<Message>) -> Task<Message> {
    cosmic::task::message(cosmic::Action::Surface(action))
}

/// The forecast page: the header, the body, and a bottom row with the
/// button to the settings.
fn forecast_page(shown: ForecastView) -> Element<'static, Message> {
    let header_lines = 1 + shown.header.status.len();
    let mut header = widget::column::with_capacity(header_lines).push(
        widget::text::heading(shown.header.place.clone())
            .line_height(LineHeight::Absolute(HEADER_LINE.into())),
    );
    for line in &shown.header.status {
        header = header.push(
            widget::text::body(line.clone()).line_height(LineHeight::Absolute(HEADER_LINE.into())),
        );
    }

    let parts = body_parts(&shown);
    let mut body = widget::column::with_capacity(2 * parts.len()).spacing(POPUP_SPACING);
    for part in parts {
        match part {
            BodyPart::Alerts => {
                body = body.push(alerts::alert_block(&shown.alerts));
            }
            // Without a forecast the rest of the body is the one text that
            // says why.
            BodyPart::Message => {
                if let Some(message) = &shown.message {
                    body = body.push(widget::text::body(message.clone()));
                }
            }
            BodyPart::Section(heading) => {
                body = body.push(widget::text::heading(heading));
                if heading == popup::SECTIONS[0]
                    && let Some(current) = &shown.current
                {
                    body = body.push(current_section(current));
                }
                if heading == popup::SECTIONS[1] {
                    body = body.push(hourly_section(&shown.hourly, shown.hourly_note));
                }
                if heading == popup::SECTIONS[2] {
                    body = body.push(daily_section(&shown.daily, shown.daily_note));
                }
            }
        }
    }

    let mut bottom = widget::row::with_capacity(2)
        .push(widget::space::horizontal())
        .align_y(Alignment::Center)
        .height(Length::Fixed(BOTTOM_ROW));
    if shown.settings_button {
        bottom = bottom.push(
            widget::button::standard(popup::SETTINGS).on_press(Message::Show(Page::Settings)),
        );
    }

    forecast_layout(header.into(), body.into(), bottom.into())
}

/// One part of the forecast page's body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BodyPart {
    /// The block of alert cards, which has no heading of its own.
    Alerts,
    /// The text that says why there is no forecast.
    Message,
    /// A section of the forecast, by its heading.
    Section(&'static str),
}

/// The parts of the body in the order they are drawn. The alert section
/// comes first, before the forecast or the text in its place, so that a
/// warning is the first thing read and never needs a scroll to be found.
fn body_parts(shown: &ForecastView) -> Vec<BodyPart> {
    let mut parts = Vec::with_capacity(2 + shown.sections.len());
    if shown.alerts.shown {
        parts.push(BodyPart::Alerts);
    }
    if shown.message.is_some() {
        parts.push(BodyPart::Message);
    }
    parts.extend(
        shown
            .sections
            .iter()
            .map(|&heading| BodyPart::Section(heading)),
    );
    parts
}

/// The order of the body as one log line, such as `Alerts (1 active),
/// message`.
fn body_line(shown: &ForecastView) -> String {
    body_parts(shown)
        .into_iter()
        .map(|part| match part {
            BodyPart::Alerts => format!("Alerts ({} active)", shown.alerts.cards.len()),
            BodyPart::Message => "message".to_owned(),
            BodyPart::Section(heading) => heading.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The opacity of the muted style, in which secondary texts such as the
/// line of a failed alert request are drawn: low enough to set them apart
/// from the texts they follow, high enough to stay readable.
const MUTED_ALPHA: f32 = 0.7;

/// The muted style: the theme's colour for text on the background at a
/// reduced opacity, so that it follows a dark and a light theme.
fn muted_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(muted(theme)),
        ..Default::default()
    }
}

fn muted(theme: &cosmic::Theme) -> Color {
    Color {
        a: MUTED_ALPHA,
        ..on_background(theme)
    }
}

/// Puts the header, the body and the bottom row of the forecast page one
/// above the other, so that the bottom row stays in view however long the
/// body is and however many lines the header's texts wrap to.
///
/// The header and the body share the popup's largest height less the
/// bottom row. Within that, the header is laid out first at its full
/// height, and the body scrolls in the room that is left. A room worked
/// out beforehand from the count of header texts would be too large when
/// a long place name or error line wraps, and the body would then push
/// the bottom row out of the popup. A short body leaves the popup as tall
/// as its content.
fn forecast_layout<'a>(
    header: Element<'a, Message>,
    body: Element<'a, Message>,
    bottom: Element<'a, Message>,
) -> Element<'a, Message> {
    let body = widget::scrollable(body)
        .height(Length::Shrink)
        .width(Length::Fill);
    let above_bottom = widget::container(
        widget::column::with_capacity(2)
            .push(header)
            .push(body)
            .spacing(POPUP_SPACING),
    )
    .max_height(POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING - BOTTOM_ROW - POPUP_SPACING);

    widget::column::with_capacity(2)
        .push(above_bottom)
        .push(bottom)
        .spacing(POPUP_SPACING)
        .into()
}

/// The section `Now`: the icon of the weather beside the temperature and
/// the condition, then one line for each value.
fn current_section(current: &CurrentView) -> Element<'static, Message> {
    let icon = widget::icon::from_name(current.icon)
        .symbolic(true)
        .size(CURRENT_ICON)
        .icon()
        .class(on_background_icon());
    let summary = widget::column::with_capacity(2)
        .push(widget::text::title3(current.temperature.clone()))
        .push(widget::text::body(current.condition.clone()));
    let top = widget::row::with_capacity(2)
        .push(icon)
        .push(summary)
        .spacing(POPUP_PADDING)
        .align_y(Alignment::Center);
    let lines = [
        &current.feels_like,
        &current.wind,
        &current.humidity,
        &current.precipitation,
        &current.snow,
        &current.source,
    ];
    lines
        .into_iter()
        .flatten()
        .fold(
            widget::column::with_capacity(7).push(top),
            |column, line| column.push(widget::text::body(line.clone())),
        )
        .spacing(SPACING)
        .into()
}

/// The section `Next 24 hours`: one row for each hour ahead, or the note
/// that there is none.
fn hourly_section(rows: &[HourView], note: Option<&'static str>) -> Element<'static, Message> {
    let mut column = widget::column::with_capacity(rows.len() + 1).spacing(POPUP_SPACING);
    if let Some(note) = note {
        column = column.push(widget::text::body(note));
    }
    for row in rows {
        column = column.push(hour_row(row));
    }
    column.into()
}

/// One hour in three lines: the time, the icon, the temperature and the
/// feels-like text; the wind; then humidity, precipitation and snow. A line
/// that does not fit the popup's width wraps between its items, never
/// inside one, so that no value is split across two lines.
fn hour_row(row: &HourView) -> Element<'static, Message> {
    let icon = widget::icon::from_name(row.icon)
        .symbolic(true)
        .size(HOUR_ICON)
        .icon()
        .class(on_background_icon());
    let first = item_line(vec![
        unbroken(row.time.clone()),
        icon.into(),
        unbroken(row.temperature.clone()),
        unbroken(row.feels_like.clone()),
    ]);
    let third = item_line(vec![
        unbroken(row.humidity.clone()),
        unbroken(row.precipitation.clone()),
        unbroken(row.snow.clone()),
    ]);
    widget::column::with_capacity(3)
        .push(first)
        .push(item_line(vec![unbroken(row.wind.clone())]))
        .push(third)
        .spacing(SPACING)
        .into()
}

/// The section `Next 7 days`: one row for each day ahead, or the note that
/// there is none.
fn daily_section(rows: &[DayView], note: Option<&'static str>) -> Element<'static, Message> {
    let mut column = widget::column::with_capacity(rows.len() + 1).spacing(POPUP_SPACING);
    if let Some(note) = note {
        column = column.push(widget::text::body(note));
    }
    for row in rows {
        column = column.push(day_row(row));
    }
    column.into()
}

/// One day in four lines: the day, the icon and the condition; the high,
/// the low and the feels-like text; the wind; then humidity, precipitation
/// and snow. Each line wraps between its items as an hourly row does.
fn day_row(row: &DayView) -> Element<'static, Message> {
    let icon = widget::icon::from_name(row.icon)
        .symbolic(true)
        .size(HOUR_ICON)
        .icon()
        .class(on_background_icon());
    let first = item_line(vec![
        unbroken(row.day.clone()),
        icon.into(),
        unbroken(row.condition.clone()),
    ]);
    let second = item_line(vec![
        unbroken(row.high.clone()),
        unbroken(row.low.clone()),
        unbroken(row.feels_like.clone()),
    ]);
    let fourth = item_line(vec![
        unbroken(row.humidity.clone()),
        unbroken(row.precipitation.clone()),
        unbroken(row.snow.clone()),
    ]);
    widget::column::with_capacity(4)
        .push(first)
        .push(second)
        .push(item_line(vec![unbroken(row.wind.clone())]))
        .push(fourth)
        .spacing(SPACING)
        .into()
}

/// A line of items 8 px apart that wraps between items when too wide.
fn item_line(items: Vec<Element<'static, Message>>) -> Element<'static, Message> {
    widget::flex_row(items)
        .column_spacing(ITEM_SPACING)
        .row_spacing(SPACING)
        .align_items(Alignment::Center)
        .width(Length::Fill)
        .into()
}

/// A body text that is never broken across lines.
fn unbroken(text: String) -> Element<'static, Message> {
    widget::text::body(text).wrapping(Wrapping::None).into()
}

/// The settings page: a top row with the way back and the title, then the
/// alert block of the open popup when it is shown, then the sections
/// `Place`, `Units` and `Refresh`. Every change on the page
/// applies at once; there is nothing to save.
fn settings_page(shown: SettingsView, alerts: &popup::AlertsView) -> Element<'static, Message> {
    let back = widget::button::text(popup::BACK)
        .leading_icon(widget::icon::from_name(page::BACK_ICON))
        .on_press(Message::Show(Page::Forecast));
    let top = widget::row::with_capacity(2)
        .push(back)
        .push(widget::text::heading(popup::SETTINGS))
        .spacing(POPUP_SPACING)
        .height(Length::Fixed(BOTTOM_ROW))
        .align_y(Alignment::Center);

    let mut body = widget::column::with_capacity(9).spacing(POPUP_SPACING);
    // The alert cards come first here too, in the same state as on the
    // forecast page, so that a warning never needs the way back to be read.
    if alerts.shown {
        body = body.push(alerts::alert_block(alerts));
    }
    let contents = [place_section, units_section, refresh_section];
    for (heading, content) in shown.sections.iter().zip(contents) {
        body = body.push(widget::text::heading(*heading));
        body = body.push(content(&shown));
    }
    // As on the forecast page, a long list of results scrolls inside the
    // popup's largest height, below the top row.
    let room = POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING - BOTTOM_ROW - POPUP_SPACING;
    let body = widget::container(
        widget::scrollable(body)
            .height(Length::Shrink)
            .width(Length::Fill),
    )
    .max_height(room);

    widget::column::with_capacity(2)
        .push(top)
        .push(body)
        .spacing(POPUP_SPACING)
        .into()
}

/// The section `Place`: the current place, the search with its message or
/// its results and the credit line of the search, then the coordinates.
fn place_section(shown: &SettingsView) -> Element<'static, Message> {
    let mut section = widget::column::with_capacity(8).spacing(SPACING);
    for line in &shown.place {
        section = section.push(widget::text::body(line.clone()));
    }
    let search = widget::row::with_capacity(2)
        .push(
            widget::text_input(page::SEARCH_PLACEHOLDER, shown.search_field.clone())
                .on_input(Message::SearchInput)
                .on_submit(|_| Message::Search)
                .width(Length::Fill),
        )
        .push(widget::button::standard(page::SEARCH).on_press(Message::Search))
        .spacing(SPACING)
        .align_y(Alignment::Center);
    section = section.push(search);
    if let Some(message) = &shown.search_message {
        section = section.push(widget::text::body(message.clone()));
    }
    for (index, (label, place)) in shown.results.iter().enumerate() {
        let lines = widget::column::with_capacity(2)
            .push(widget::text::body(label.clone()))
            .push(widget::text::caption(place.clone()));
        section = section.push(
            widget::button::custom(lines)
                .on_press(Message::Choose(index))
                .class(theme::Button::MenuItem)
                .width(Length::Fill),
        );
    }
    section = section.push(widget::text::caption(shown.attribution));
    let coordinates = widget::row::with_capacity(2)
        .push(
            widget::text_input(
                page::COORDINATES_PLACEHOLDER,
                shown.coordinates_field.clone(),
            )
            .on_input(Message::CoordinatesInput)
            .on_submit(|_| Message::UseCoordinates)
            .width(Length::Fill),
        )
        .push(widget::button::standard(page::USE).on_press(Message::UseCoordinates))
        .spacing(SPACING)
        .align_y(Alignment::Center);
    section = section.push(coordinates);
    if let Some(message) = shown.coordinates_message {
        section = section.push(widget::text::body(message));
    }
    section.into()
}

/// The section `Units`: one choice of the two sets of units.
fn units_section(shown: &SettingsView) -> Element<'static, Message> {
    let mut section = widget::column::with_capacity(2).spacing(SPACING);
    for (unit, label) in page::UNITS {
        section = section.push(widget::radio(
            widget::text::body(label),
            unit,
            Some(shown.unit),
            Message::Unit,
        ));
    }
    section.into()
}

/// The section `Refresh`: the list of refresh intervals, with the one in
/// use chosen.
fn refresh_section(shown: &SettingsView) -> Element<'static, Message> {
    let minutes = shown.refresh_choices.clone();
    let texts: Vec<String> = minutes.iter().map(|m| page::minutes_text(*m)).collect();
    let chosen = minutes.iter().position(|m| *m == shown.refresh_shown);
    let list = widget::dropdown(texts, chosen, move |index| {
        Message::RefreshMinutes(minutes[index])
    });
    widget::settings::item(page::REFRESH_EVERY, list).into()
}

/// Picks the events the applet acts on out of all window events: the
/// panel's suggested size, which it sends as the bounds of a Wayland
/// configure of the main window; the first showing of a window or popup;
/// and Escape.
fn window_events(event: Event, _status: event::Status, window: window::Id) -> Option<Message> {
    match event {
        Event::PlatformSpecific(PlatformSpecific::Wayland(wayland::Event::Window(
            wayland::WindowEvent::SuggestedBounds(bound),
        ))) => Some(Message::Bounds(bound)),
        Event::Window(window::Event::Opened { size, .. }) => Some(Message::Opened(window, size)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Escape),
            ..
        }) => Some(Message::Escape(window)),
        _ => None,
    }
}

/// One part of the panel button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ButtonPart {
    WeatherIcon,
    Text,
}

/// The parts of the panel button in the order they are drawn: the weather
/// icon and the text. An active alert adds no part: it is a badge on the
/// weather icon, so the button keeps its size and its layout.
fn button_parts(_shown: &view::Panel) -> Vec<ButtonPart> {
    vec![ButtonPart::WeatherIcon, ButtonPart::Text]
}

/// What the panel button holds: its parts, 4 px apart. On a panel along the
/// top or bottom they stand in a row; on a panel at the side, in a column,
/// each under the one before. With `badged`, the weather icon is drawn from
/// that handle, its frame with the alert badge, at the same size.
fn button_content(
    layout: Layout,
    metrics: Metrics,
    shown: &view::Panel,
    badged: Option<widget::icon::Handle>,
) -> Element<'static, Message> {
    let weather_icon = || match (&badged, shown.icon) {
        (Some(handle), _) => widget::icon::icon(handle.clone()).size(metrics.icon).into(),
        (None, view::Icon::File(name)) => file_icon(name, metrics.icon),
        (None, view::Icon::Theme(name)) => widget::icon::from_name(name)
            .symbolic(true)
            .size(metrics.icon)
            .icon()
            .class(on_background_icon())
            .into(),
    };
    let items: Vec<Element<'static, Message>> = button_parts(shown)
        .into_iter()
        .map(|part| match part {
            ButtonPart::WeatherIcon => weather_icon(),
            ButtonPart::Text => styled_text(metrics.text, shown.text.clone()).into(),
        })
        .collect();
    match layout {
        Layout::Row => widget::row::with_children(items)
            .spacing(SPACING)
            .align_y(Alignment::Center)
            .into(),
        Layout::Column => widget::column::with_children(items)
            .spacing(SPACING)
            .align_x(Alignment::Center)
            .into(),
    }
}

/// One of sundog's icon files at `size` pixels, from the bytes built into
/// the binary. It is drawn as a colour icon, with no colour of the theme
/// laid over it, so that its own colours stay on a light and a dark panel.
fn file_icon(name: &'static str, size: u16) -> Element<'static, Message> {
    // Every name the view gives is one of the built-in files, which a test
    // checks; an empty image is still better than a panic in the panel.
    let bytes = crate::icons::bytes(name).unwrap_or_default();
    widget::icon::icon(widget::icon::from_svg_bytes(bytes))
        .size(size)
        .into()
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
            color: Some(on_background(theme)),
        }
    }))
}

/// The theme's colour for content on the background, which the button's
/// text and icons are drawn in.
fn on_background(theme: &cosmic::Theme) -> Color {
    theme.cosmic().background(theme.transparent).on.into()
}

mod alerts;

#[cfg(test)]
mod alert_steps_tests;
#[cfg(test)]
mod settings_tests;

#[cfg(test)]
mod tests {
    use super::*;

    use crate::panel::{Anchor, PanelSize};
    use crate::test_provider::{Almanac, Silent};
    use crate::units::Unit;
    use cosmic::Application;
    use cosmic::cctk::sctk::reexports::protocols::xdg::shell::client::xdg_positioner::{
        Anchor as EdgeAnchor, Gravity,
    };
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
        window_events(event, event::Status::Ignored, window::Id::RESERVED)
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
        assert!(window_events(focus, event::Status::Ignored, window::Id::RESERVED).is_none());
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
                Message::Pressed(button()),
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

    /// The button's rectangle in the window, as a press reports it.
    pub(super) fn button() -> Rectangle {
        Rectangle::new(cosmic::iced::Point::new(2.0, 0.0), Size::new(60.0, 36.0))
    }

    /// An applet on `anchor` with the Denver place and a transport that
    /// never answers, whose first rounds were lost: no job runs and the
    /// next round waits for its backoff. Any round that an action starts
    /// then shows as a running job.
    fn idle_applet(anchor: Anchor) -> Sundog {
        let provider = Arc::new(Almanac::new(Arc::new(Silent)));
        let mut core = Core::default();
        core.set_main_window_id(Some(window::Id::unique()));
        let panel = PanelInputs {
            anchor,
            ..PanelInputs::default()
        };
        let (mut applet, _) = Sundog::new(core, panel, Refresh::new(provider, None));
        let place = crate::refresh::tests::denver_settings();
        let _ = applet.update(Message::Settings(place));
        for _ in 0..3 {
            if applet.refresh.idle() {
                break;
            }
            let job = applet.refresh.running_job().unwrap();
            let _ = applet.update(Message::Lost(job));
        }
        assert!(applet.refresh.idle());
        applet
    }

    /// Ends the surface `id` as the compositor does after a click outside
    /// the popup. The applet learns of it only when libcosmic asks it for
    /// the message of a closing surface, so the tests go the same way
    /// rather than sending the message themselves.
    pub(super) fn close_surface(applet: &mut Sundog, id: window::Id) {
        if let Some(message) = applet.on_close_requested(id) {
            let _ = applet.update(message);
        }
    }

    /// Presses a key in the window `id` the way the event loop does: the
    /// keyboard event goes through the applet's event filter, and the
    /// message it makes, if any, goes to `update`. A filter that drops the
    /// key then shows as a popup that stays open.
    fn key_press(applet: &mut Sundog, key: Named, id: window::Id) {
        let event = Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modified_key: keyboard::Key::Named(key),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        });
        if let Some(message) = window_events(event, event::Status::Ignored, id) {
            let _ = applet.update(message);
        }
    }

    /// A config root of its own for each test applet.
    pub(super) fn scratch_folder() -> Folder {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Folder::Root(crate::testing::scratch(&format!("applet-config-{n}")))
    }

    /// The folder of the key files that the applet writes, under its
    /// config root.
    pub(super) fn settings_files(applet: &Sundog) -> std::path::PathBuf {
        let Folder::Root(root) = &applet.config_folder else {
            panic!("a test applet writes to the account's settings");
        };
        root.join("cosmic").join(APP_ID).join("v1")
    }

    /// Runs `task`, as the toolkit would after an update, to its end, and
    /// gives each message it sends with the time since the start at which
    /// it came. The clock is paused: it jumps to the end of a sleep once
    /// nothing else can run, so that a wait of minutes costs no time and
    /// the times given are exact.
    pub(super) fn run_task(task: Task<Message>) -> Vec<(Duration, Message)> {
        use cosmic::iced::futures::StreamExt;

        let Some(stream) = cosmic::iced::runtime::task::into_stream(task) else {
            return Vec::new();
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        runtime.block_on(async move {
            let start = tokio::time::Instant::now();
            stream
                .filter_map(|action| async move {
                    match action {
                        cosmic::iced::runtime::Action::Output(cosmic::Action::App(message)) => {
                            Some((start.elapsed(), message))
                        }
                        _ => None,
                    }
                })
                .collect()
                .await
        })
    }

    // A press opens the popup on the forecast page with the grab, and a
    // second press closes it. The compositor's close and the Escape key in
    // the popup, sent as a keyboard event through the event filter, close
    // it; another key, Escape elsewhere and a late close of an earlier
    // popup do not. A popup closed on the settings page opens again on the
    // forecast page, and none of this starts a round.
    #[test]
    fn a_press_toggles_the_popup_and_each_close_leaves_it_closed() {
        let mut applet = idle_applet(Anchor::Top);
        let due = applet.refresh.due();
        let press = |applet: &mut Sundog| {
            let _ = applet.update(Message::Pressed(button()));
            applet.popup
        };

        let first = press(&mut applet).expect("a press opens the popup");
        assert_eq!(first.page, Page::Forecast);
        assert!(first.grab);
        assert_eq!(press(&mut applet), None);

        let second = press(&mut applet).unwrap();
        assert_ne!(second.id, first.id);
        close_surface(&mut applet, first.id);
        assert_eq!(applet.popup, Some(second));
        close_surface(&mut applet, second.id);
        assert_eq!(applet.popup, None);

        let third = press(&mut applet).unwrap();
        let main = applet.core.main_window_id().unwrap();
        key_press(&mut applet, Named::Tab, third.id);
        assert_eq!(applet.popup, Some(third));
        key_press(&mut applet, Named::Escape, main);
        assert_eq!(applet.popup, Some(third));
        key_press(&mut applet, Named::Escape, third.id);
        assert_eq!(applet.popup, None);

        press(&mut applet).unwrap();
        let _ = applet.update(Message::Show(Page::Settings));
        assert_eq!(applet.popup.unwrap().page, Page::Settings);
        assert_eq!(press(&mut applet), None);
        assert_eq!(press(&mut applet).unwrap().page, Page::Forecast);
        let _ = applet.update(Message::Show(Page::Settings));
        let fourth = applet.popup.unwrap();
        close_surface(&mut applet, fourth.id);
        assert_eq!(press(&mut applet).unwrap().page, Page::Forecast);
        let _ = applet.update(Message::Show(Page::Forecast));
        assert_eq!(applet.popup.unwrap().page, Page::Forecast);

        assert!(applet.refresh.idle(), "a popup action started a round");
        assert_eq!(applet.refresh.due(), due);
    }

    // With a transport that never answers, opening the popup, drawing it,
    // showing the settings page, drawing that and closing the popup each
    // return within 100 ms and start no round. The applet runs on a thread
    // of its own, so that a step that waits fails the test instead of
    // hanging it.
    #[test]
    fn opening_the_popup_and_its_settings_never_waits() {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut applet = idle_applet(Anchor::Top);
            let mut longest = Duration::ZERO;
            let mut step = |applet: &mut Sundog, message: Message| {
                let start = Instant::now();
                let _ = applet.update(message);
                if let Some(open) = applet.popup {
                    let _ = applet.view_window(open.id);
                }
                let _ = applet.view();
                longest = longest.max(start.elapsed());
            };
            step(&mut applet, Message::Pressed(button()));
            step(&mut applet, Message::Show(Page::Settings));
            step(&mut applet, Message::Show(Page::Forecast));
            step(&mut applet, Message::Pressed(button()));
            sender.send((longest, applet.refresh.idle())).unwrap();
        });
        let (longest, idle) = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("the popup waited on the network");
        assert!(longest < Duration::from_millis(100), "{longest:?}");
        assert!(idle, "opening the popup started a round");
    }

    thread_local! {
        /// The wall clock of `test_wall`, in seconds since the epoch. Each
        /// test thread has its own, so tests that move it do not meet.
        static WALL: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
    }

    pub(super) fn test_wall() -> Time {
        Time::from_unix(WALL.with(std::cell::Cell::get))
    }

    pub(super) fn set_wall(time: Time) {
        WALL.with(|wall| wall.set(time.unix()));
    }

    /// The forecast page of the open popup, as it would be drawn now.
    pub(super) fn page_of(applet: &Sundog) -> ForecastView {
        applet
            .forecast_page
            .clone()
            .expect("the open popup has a forecast page")
    }

    // The popup opens while the first round of the Denver place runs, and
    // stays open throughout. The end of that round shows its forecast with
    // the hour under way as `Now`. The tick 30 s after the end of that hour
    // drops its row: the next hour becomes `Now` and every later row moves
    // up one. A change of the unit to Celsius rewrites the texts. Each
    // change shows with the same popup, never by a reopening, and a
    // reopening computes the page afresh.
    #[test]
    fn the_open_popup_follows_the_clock_the_forecast_and_the_unit() {
        let model = crate::provider::sample_model();
        let first = model.hourly.entries[0].clone();
        assert!(first.start <= model.now && model.now < first.end);
        let provider = Arc::new(crate::refresh::tests::Counting {
            rounds: std::sync::Mutex::new(0),
            results: vec![Ok(())],
            model: model.clone(),
        });
        let mut core = Core::default();
        core.set_main_window_id(Some(window::Id::unique()));
        let refresh = Refresh::new(provider, None);
        let (mut applet, _) = Sundog::new(core, PanelInputs::default(), refresh);
        applet.wall = test_wall;
        set_wall(model.now);

        // The start-up read of the disk finds nothing, so the first round
        // starts; the test holds it while the popup opens.
        let place = crate::refresh::tests::denver_settings();
        let load = applet
            .refresh
            .settings_changed(place.clone(), Clocks::read())
            .unwrap();
        let round = applet
            .refresh
            .finished(load.run_at(model.now), Clocks::read())
            .expect("the first round follows the read of the disk");
        let _ = applet.update(Message::Pressed(button()));
        let open = applet.popup.expect("a press opens the popup");
        let waiting = page_of(&applet);
        assert_eq!(waiting.message.as_deref(), Some(view::WAITING));
        assert!(waiting.hourly.is_empty());

        // The round ends: its forecast shows in the open popup.
        let _ = applet.update(Message::Done(Box::new(round.run_at(model.now))));
        let before = page_of(&applet);
        assert_eq!(before.message, None);
        assert_eq!(before.hourly.len(), 24);
        assert_eq!(before.hourly[0].time, popup::NOW);
        assert_eq!(before.daily.len(), 7);

        // The tick past the end of the first hour.
        set_wall(first.end.plus(30));
        let _ = applet.update(Message::Tick);
        let after = page_of(&applet);
        assert_eq!(after.hourly.len(), 24);
        assert_eq!(after.hourly[0].time, popup::NOW);
        let moved = |row: &HourView| HourView {
            time: String::new(),
            ..row.clone()
        };
        assert_eq!(moved(&after.hourly[0]), moved(&before.hourly[1]));
        assert_eq!(after.hourly[1..23], before.hourly[2..24]);
        assert_ne!(after.header.status, before.header.status);

        // A change of the unit, which starts no round.
        let celsius = Settings {
            unit: Unit::Celsius,
            ..place
        };
        let _ = applet.update(Message::Settings(celsius));
        let in_celsius = page_of(&applet);
        assert!(in_celsius.hourly[0].temperature.ends_with("°C"));
        assert!(after.hourly[0].temperature.ends_with("°F"));
        assert_eq!(in_celsius.hourly[0].time, popup::NOW);
        assert!(in_celsius.daily[0].high.ends_with("°C"));
        assert_eq!(applet.popup, Some(open), "the popup was reopened");

        // Closed, the popup keeps no page; opened again a day later, its
        // page is computed at that time.
        let _ = applet.update(Message::Pressed(button()));
        assert_eq!(applet.forecast_page, None);
        set_wall(first.end.plus(86_400));
        let _ = applet.update(Message::Pressed(button()));
        let reopened = page_of(&applet);
        assert_ne!(reopened.hourly[0], in_celsius.hourly[0]);
        assert_eq!(reopened.hourly[0].time, popup::NOW);
    }

    // On a top panel the popup opens under the button and on a left panel
    // to its right, 4 px off it, against the rectangle that the press gave,
    // with the grab; opened by the start option once the panel window is
    // shown, it takes no grab and is placed against the whole window. It is
    // 360 px wide and at most 640 px tall, and the compositor's close of its
    // surface leaves it closed.
    #[test]
    fn the_popup_opens_away_from_the_panel_with_the_right_size() {
        let cases = [
            (Anchor::Top, EdgeAnchor::Bottom, Gravity::Bottom, (0, 4)),
            (Anchor::Left, EdgeAnchor::Right, Gravity::Right, (4, 0)),
        ];
        for (anchor, edge, gravity, offset) in cases {
            let mut applet = idle_applet(anchor);
            let _ = applet.update(Message::Pressed(button()));
            let open = applet.popup.unwrap();
            let settings = applet.popup_settings().unwrap();
            assert_eq!(settings.id, open.id);
            assert_eq!(settings.parent, applet.core.main_window_id().unwrap());
            assert!(settings.grab);
            let positioner = &settings.positioner;
            assert_eq!(positioner.anchor, edge, "{anchor:?}");
            assert_eq!(positioner.gravity, gravity, "{anchor:?}");
            assert_eq!(positioner.offset, offset, "{anchor:?}");
            assert_eq!(positioner.constraint_adjustment, 15);
            let anchor_rect = positioner.anchor_rect;
            assert_eq!(
                (
                    anchor_rect.x,
                    anchor_rect.y,
                    anchor_rect.width,
                    anchor_rect.height
                ),
                (2, 0, 60, 36)
            );
            assert_eq!(positioner.size_limits.min().width, 360.0);
            assert_eq!(positioner.size_limits.max().width, 360.0);
            assert_eq!(positioner.size_limits.max().height, 640.0);
            close_surface(&mut applet, open.id);
            assert_eq!(applet.popup, None);

            let mut started = idle_applet(anchor);
            started.open_at_start = Some(Page::Settings);
            let main = started.core.main_window_id().unwrap();
            let _ = started.update(Message::Opened(main, Size::new(40.0, 36.0)));
            let open = started.popup.expect("the start option opens the popup");
            assert_eq!(open.page, Page::Settings);
            assert!(!open.grab);
            let settings = started.popup_settings().unwrap();
            assert!(!settings.grab);
            let anchor_rect = settings.positioner.anchor_rect;
            assert_eq!(
                (
                    anchor_rect.x,
                    anchor_rect.y,
                    anchor_rect.width,
                    anchor_rect.height
                ),
                (0, 0, 40, 36)
            );
            // The option opens the popup once only, not at each showing.
            close_surface(&mut started, open.id);
            let _ = started.update(Message::Opened(main, Size::new(40.0, 36.0)));
            assert_eq!(started.popup, None);
        }
    }

    /// Lays out `page` in the popup's frame and size limits, with the
    /// renderer that the applet draws with, and gives the frame's layout
    /// and the bottom edge of the page's bottom row within it.
    pub(super) fn popup_layout(page: Element<'_, Message>) -> (Size, Rectangle) {
        use cosmic::iced::core::widget::Tree;
        use cosmic::iced::core::{Font, Pixels};

        let mut frame: Element<'_, Message> = widget::container(page)
            .padding(POPUP_PADDING)
            .width(Length::Fixed(applet_window::POPUP_WIDTH))
            .into();
        let mut tree = Tree::new(frame.as_widget());
        let renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
        let limits = applet_window::forecast_popup_limits();
        let node = frame.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let page = &node.children()[0];
        let bottom = page.children().last().unwrap().bounds();
        let origin = page.bounds().position();
        let bottom = Rectangle {
            x: origin.x + bottom.x,
            y: origin.y + bottom.y,
            ..bottom
        };
        (node.size(), bottom)
    }

    // A header taller than its count of texts, as when a long place name
    // or error line wraps, stands in fixed spaces above a body far taller
    // than the popup: the popup is 640 px tall, and the bottom row is laid
    // out whole and ends inside the padding. With a short body the popup
    // is as tall as its parts.
    #[test]
    fn a_wrapped_header_keeps_the_bottom_row_in_view() {
        let space = |height: f32| -> Element<'static, Message> {
            widget::Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(height))
                .into()
        };
        let header = 5.0 * HEADER_LINE;
        for body in [2000.0, 100.0] {
            let page = forecast_layout(space(header), space(body), space(BOTTOM_ROW));
            let (size, bottom) = popup_layout(page);
            assert_eq!(bottom.height, BOTTOM_ROW, "{body}");
            assert_eq!(
                bottom.y + bottom.height,
                size.height - POPUP_PADDING,
                "{body}"
            );
            let content = header + body + BOTTOM_ROW + 2.0 * POPUP_SPACING + 2.0 * POPUP_PADDING;
            assert_eq!(size.height, content.min(POPUP_MAX_HEIGHT), "{body}");
        }
    }

    // The forecast page with a model, after a round whose answer could not
    // be read, for a place with a long name: the error line and the place
    // line are long enough to wrap in the popup's width, and the bottom
    // row with `Settings` is still laid out whole within the popup's
    // largest height.
    #[test]
    fn the_settings_button_stays_in_view_with_the_error_line() {
        let model = crate::provider::sample_model();
        let error = crate::provider::ProviderError::Data("unreadable".to_owned());
        let shown = popup::forecast_view(&popup::Inputs {
            model: Some(&model),
            now: model.now,
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            place_name: Some("Llanfairpwllgwyngyll, Isle of Anglesey, Wales, United Kingdom"),
            place: Some("53.22,-4.20"),
            error: Some(&error),
            zone: &jiff::tz::TimeZone::UTC,
            alerts: None,
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: popup::Clock::Twelve,
        });
        assert!(shown.settings_button);
        let error_line = "The weather service sent an answer that could not be read";
        assert!(shown.header.status.iter().any(|line| line == error_line));
        let (size, bottom) = popup_layout(forecast_page(shown));
        assert_eq!(size.height, POPUP_MAX_HEIGHT);
        assert_eq!(bottom.height, BOTTOM_ROW);
        assert_eq!(bottom.y + bottom.height, POPUP_MAX_HEIGHT - POPUP_PADDING);
    }

    /// The width inside the popup's padding, which the pages are laid out
    /// in.
    pub(super) const CONTENT_WIDTH: f32 = applet_window::POPUP_WIDTH - 2.0 * POPUP_PADDING;

    /// Lays out `element` with the renderer that the applet draws with, at
    /// most `width` wide and with no limit on its height.
    pub(super) fn layout_in(
        element: Element<'_, Message>,
        width: f32,
    ) -> cosmic::iced::core::layout::Node {
        use cosmic::iced::core::widget::Tree;
        use cosmic::iced::core::{Font, Pixels};

        let mut element = element;
        let mut tree = Tree::new(element.as_widget());
        let renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
        let limits = Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits)
    }

    /// The bounds of the innermost parts of a layout, the texts and icons,
    /// in the order they were added and in the coordinates of `node`'s
    /// parent.
    pub(super) fn leaves(node: &cosmic::iced::core::layout::Node) -> Vec<Rectangle> {
        fn collect(
            node: &cosmic::iced::core::layout::Node,
            x: f32,
            y: f32,
            out: &mut Vec<Rectangle>,
        ) {
            let bounds = node.bounds();
            let (x, y) = (x + bounds.x, y + bounds.y);
            if node.children().is_empty() {
                out.push(Rectangle { x, y, ..bounds });
            }
            for child in node.children() {
                collect(child, x, y, out);
            }
        }
        let mut out = Vec::new();
        collect(node, 0.0, 0.0, &mut out);
        out
    }

    /// How wide a text of a forecast row is when nothing limits it.
    fn natural_width(text: &str) -> f32 {
        layout_in(unbroken(text.to_owned()), f32::INFINITY)
            .bounds()
            .width
    }

    /// The forecast page of the recorded Denver forecast, at the time of
    /// its making, in the forecast's own time zone.
    fn denver_page() -> ForecastView {
        let model = crate::provider::sample_model();
        let zone = popup::place_zone(model.time_zone.as_deref(), None);
        popup::forecast_view(&popup::Inputs {
            model: Some(&model),
            now: model.now,
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            place_name: None,
            place: Some("39.74,-104.99"),
            error: None,
            zone: &zone,
            alerts: None,
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: popup::Clock::Twelve,
        })
    }

    /// The items of an hourly row in the order they are drawn, with `None`
    /// for the icon.
    fn hour_items(row: &HourView) -> Vec<Option<&str>> {
        vec![
            Some(&row.time),
            None,
            Some(&row.temperature),
            Some(&row.feels_like),
            Some(&row.wind),
            Some(&row.humidity),
            Some(&row.precipitation),
            Some(&row.snow),
        ]
    }

    /// The items of a daily row in the order they are drawn, with `None`
    /// for the icon.
    fn day_items(row: &DayView) -> Vec<Option<&str>> {
        vec![
            Some(&row.day),
            None,
            Some(&row.condition),
            Some(&row.high),
            Some(&row.low),
            Some(&row.feels_like),
            Some(&row.wind),
            Some(&row.humidity),
            Some(&row.precipitation),
            Some(&row.snow),
        ]
    }

    /// Lays out a forecast row in `width` and checks that each item is
    /// drawn whole: a text as wide as it is alone and one line tall, the
    /// icon at its size, each item within `width` and below or beside the
    /// one before. Gives the number of lines the row was drawn in.
    fn whole_items(row: Element<'_, Message>, items: &[Option<&str>], width: f32) -> usize {
        let line = layout_in(unbroken("Now".to_owned()), f32::INFINITY)
            .bounds()
            .height;
        let icon = f32::from(HOUR_ICON);
        let drawn = leaves(&layout_in(row, width));
        assert_eq!(drawn.len(), items.len());
        let mut lines = 1;
        for (index, (part, item)) in drawn.iter().zip(items).enumerate() {
            let expected = item.map_or(icon, natural_width);
            assert!((part.width - expected).abs() < 0.01, "{item:?} {part:?}");
            assert!(part.height <= line.max(icon), "{item:?} {part:?}");
            assert!(part.x + part.width <= width + 0.01, "{item:?} {part:?}");
            if index > 0 {
                let before = drawn[index - 1];
                assert!(part.y + line / 2.0 >= before.y, "{item:?} {part:?}");
                if part.y > before.y + line / 2.0 {
                    lines += 1;
                }
            }
        }
        lines
    }

    // Every hourly and daily row of the recorded Denver forecast, drawn in
    // the popup's width, shows each of its items whole: each text as wide
    // as it is alone and on one line, the icons at their size, and no item
    // past the right edge.
    #[test]
    fn every_forecast_row_fits_the_popup_with_its_items_whole() {
        let shown = denver_page();
        assert_eq!(shown.hourly.len(), 24);
        assert_eq!(shown.daily.len(), 7);
        for row in &shown.hourly {
            whole_items(hour_row(row), &hour_items(row), CONTENT_WIDTH);
        }
        for row in &shown.daily {
            whole_items(day_row(row), &day_items(row), CONTENT_WIDTH);
        }
    }

    // A row drawn only as wide as its widest item has lines too long for
    // that width: they wrap between their items, so the row takes more
    // lines than its three or four, and every item stays whole and inside
    // the width. Narrower still than its widest item, that item is not
    // broken: it stays one line tall.
    #[test]
    fn a_forecast_row_wraps_between_its_items_never_inside_one() {
        let shown = denver_page();
        let hour = &shown.hourly[0];
        let day = &shown.daily[0];
        let widest = |items: &[Option<&str>]| {
            items
                .iter()
                .flatten()
                .map(|text| natural_width(text))
                .fold(0.0, f32::max)
        };

        let hour_width = widest(&hour_items(hour)).ceil();
        assert!(hour_width < CONTENT_WIDTH);
        assert!(whole_items(hour_row(hour), &hour_items(hour), hour_width) > 3);
        let day_width = widest(&day_items(day)).ceil();
        assert!(whole_items(day_row(day), &day_items(day), day_width) > 4);

        let line = layout_in(unbroken("Now".to_owned()), f32::INFINITY)
            .bounds()
            .height;
        let narrow = leaves(&layout_in(hour_row(hour), hour_width / 2.0));
        assert!(
            narrow
                .iter()
                .all(|part| part.height <= line.max(f32::from(HOUR_ICON)))
        );
    }

    // The popup's frame takes its colours and corners from the theme, dark
    // or light: the background colour, a 1 px border in the divider colour,
    // the medium radius, and the colour for content on the background.
    #[test]
    fn the_popup_frame_follows_the_theme() {
        for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
            let colours = theme.cosmic();
            let style = applet_window::popup_frame(&theme);
            assert_eq!(
                style.background,
                Some(cosmic::iced::Background::Color(colours.bg_color().into()))
            );
            assert_eq!(style.border.color, colours.bg_divider().into());
            assert_eq!(style.border.width, 1.0);
            assert_eq!(style.border.radius, colours.corner_radii.radius_m.into());
            assert_eq!(style.text_color, Some(colours.on_bg_color().into()));
            assert_eq!(style.icon_color, Some(colours.on_bg_color().into()));
        }
    }

    /// The panel of the recorded Dallas answer with its one Freeze Warning,
    /// at the time of the answer: with the Denver forecast or with none,
    /// and after a failed round or not.
    fn alert_panels() -> Vec<view::Panel> {
        let fetched = crate::time::parse_iso("2026-11-24T20:36:49Z").unwrap().time;
        let alerts = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", fetched);
        let model = crate::provider::sample_model();
        let error = crate::provider::ProviderError::Network;
        let states = [
            (Some(&model), None),
            (None, Some(&error)),
            (Some(&model), Some(&error)),
        ];
        states
            .into_iter()
            .map(|(model, error)| {
                let state = view::State {
                    model,
                    error,
                    no_place: false,
                    unit: Unit::Fahrenheit,
                    refresh_minutes: 15,
                    alerts: Some(&alerts),
                    place: Some((39.74, -104.99)),
                    viewed: None,
                    alert_mark: crate::config::AlertMark::SlowBlink,
                    clock: popup::Clock::Twelve,
                    system_zone: None,
                };
                view::panel(&state, fetched)
            })
            .collect()
    }

    /// The bounds of the parts of the button's content, in the order they
    /// are drawn, laid out for `layout` at the panel size `size`.
    fn laid_out_parts(layout: Layout, size: PanelSize, shown: &view::Panel) -> Vec<Rectangle> {
        leaves(&layout_in(
            button_content(layout, size.metrics(), shown, None),
            f32::INFINITY,
        ))
    }

    /// The bounds of the parts of the button's content with the weather
    /// icon drawn in its badged frame.
    fn laid_out_badged(layout: Layout, size: PanelSize, shown: &view::Panel) -> Vec<Rectangle> {
        let file = view::badged_file(shown.icon);
        let bytes = crate::icons::badged(crate::icons::bytes(file).unwrap(), "#E5484D", "#1B1B1B");
        let handle = widget::icon::from_svg_bytes(bytes);
        leaves(&layout_in(
            button_content(layout, size.metrics(), shown, Some(handle)),
            f32::INFINITY,
        ))
    }

    // With the Dallas Freeze Warning active, the panel button holds the
    // weather icon and the text only, on a top panel in a row and on a left
    // panel in a column: with a forecast, with no forecast after a failed
    // round (where the weather icon is the theme's warning icon), and with
    // a forecast after a failed round. No second icon stands beside the
    // weather icon, in either frame: the badged frame takes the icon's
    // place at its size, and the parts sit where they sit with no alert.
    #[test]
    fn with_an_active_alert_the_button_holds_one_icon_and_the_text() {
        let panels = alert_panels();
        assert_eq!(panels[1].icon, view::Icon::Theme("dialog-warning-symbolic"));
        for shown in &panels {
            assert!(shown.mark.is_some(), "an active alert");
            assert_eq!(
                button_parts(shown),
                [ButtonPart::WeatherIcon, ButtonPart::Text]
            );
        }
        for anchor in [Anchor::Top, Anchor::Left] {
            let layout = applet_window::layout(anchor);
            for size in [PanelSize::S, PanelSize::XL] {
                let side = f32::from(size.metrics().icon);
                for shown in &panels {
                    let unmarked = view::Panel {
                        mark: None,
                        ..shown.clone()
                    };
                    let before = laid_out_parts(layout, size, &unmarked);
                    for parts in [
                        laid_out_parts(layout, size, shown),
                        laid_out_badged(layout, size, shown),
                    ] {
                        assert_eq!(parts.len(), 2, "{anchor:?} {shown:?}");
                        assert_eq!(parts, before, "{anchor:?} {shown:?}");
                        assert_eq!((parts[0].width, parts[0].height), (side, side));
                    }
                }
            }
        }
        assert_eq!(applet_window::layout(Anchor::Top), Layout::Row);
        assert_eq!(applet_window::layout(Anchor::Left), Layout::Column);
    }

    // A symbolic icon of the button, such as the theme's warning icon of a
    // panel with no forecast, is drawn in the theme's colour for content on
    // the background, in a dark and a light theme alike.
    #[test]
    fn a_symbolic_icon_takes_the_colour_for_content_of_the_theme() {
        for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
            let drawn = match on_background_icon() {
                theme::Svg::Custom(style) => style(&theme).color,
                theme::Svg::Default => None,
            };
            assert_eq!(
                drawn,
                Some(theme.cosmic().background(theme.transparent).on.into())
            );
        }
    }

    /// The badged frame as last made: its file, level and ring.
    fn kept_badge(applet: &Sundog) -> Option<(&'static str, Level, String)> {
        let kept = applet.badged.borrow();
        kept.as_ref().map(|b| (b.file, b.level, b.ring.clone()))
    }

    /// The frame that the button draws now.
    fn drawn_frame(applet: &Sundog) -> Frame {
        let _ = applet.view();
        applet.shown_frame.get().expect("the view sets the frame")
    }

    // With the Dallas Freeze Warning active and the clear Denver forecast,
    // the badged frame is made once from the icon file, the level and the
    // theme's background, and not again over 30 s of blinking frames. It
    // is made again only when one of the three changes: another ring,
    // another level, another file. With no forecast after a failed round,
    // whose weather icon is the theme's warning icon, the badged frame is
    // the file for nothing to show with the badge.
    #[test]
    fn the_badged_frame_is_made_once_for_each_file_level_and_ring() {
        let (mut applet, _) = denver_applet();
        let fetched = at("2026-11-24T20:36:49Z");
        set_wall(fetched);
        let alerts = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", fetched);
        applet.refresh.hold_alerts(Some(alerts.clone()), None);
        let _ = applet.update(Message::Blink);
        assert_eq!(drawn_frame(&applet), Frame::Badged);
        let view::Icon::File(file) = drawn_icon(&applet) else {
            panic!("a theme icon with a forecast");
        };
        let ring = ring_colour(&cosmic::theme::active());
        assert_eq!(
            kept_badge(&applet),
            Some((file, Level::Severe, ring.clone()))
        );
        assert_eq!(applet.badged_made.get(), 1);
        let mut frames = BTreeSet::new();
        for second in 1..=30 {
            set_wall(fetched.plus(second));
            let _ = applet.update(Message::Blink);
            frames.insert(format!("{:?}", drawn_frame(&applet)));
        }
        assert_eq!(frames.len(), 2);
        assert_eq!(applet.badged_made.get(), 1);

        let _ = applet.badged_handle(file, Level::Severe, "#E9E9E9".to_owned());
        assert_eq!(applet.badged_made.get(), 2);
        let _ = applet.badged_handle(file, Level::Severe, "#E9E9E9".to_owned());
        let _ = applet.badged_handle(file, Level::Moderate, "#E9E9E9".to_owned());
        assert_eq!(applet.badged_made.get(), 3);
        let _ = applet.badged_handle("snow.svg", Level::Moderate, "#E9E9E9".to_owned());
        assert_eq!(applet.badged_made.get(), 4);

        let (mut failed, _) = failed_applet();
        set_wall(fetched);
        failed.refresh.hold_alerts(Some(alerts), None);
        let _ = failed.update(Message::Blink);
        assert_eq!(
            drawn_icon(&failed),
            view::Icon::Theme("dialog-warning-symbolic")
        );
        assert_eq!(drawn_frame(&failed), Frame::Badged);
        assert_eq!(
            kept_badge(&failed),
            Some(("unknown.svg", Level::Severe, ring))
        );
    }

    /// How many subscriptions the applet holds now.
    fn subscriptions(applet: &Sundog) -> usize {
        cosmic::iced::advanced::subscription::into_recipes(applet.subscription()).len()
    }

    // With the Dallas Freeze Warning not read and the setting `SlowBlink`,
    // the button shows the badged frame from the moment the alert comes,
    // the plain one 5 s later and the badged one 10 s later, on a test
    // clock, with the timer of the blink as one more subscription. A new
    // level keeps the cycle where it is. Opening the popup and a press on
    // the warning's `Hide full statement` leave it unread and blinking;
    // the event of its opened
    // statement makes it read, and the badge then stays with no timer. An
    // update of the warning, with a new ID, blinks again from the badged
    // frame; the settings `Steady` and `Off`, applied with no restart, show
    // the badge alone or the plain icon, with no timer.
    #[test]
    fn the_mark_blinks_from_the_badged_frame_only_while_an_alert_is_unread() {
        let (mut applet, _) = denver_applet();
        let without = subscriptions(&applet);
        let t0 = at("2026-11-24T20:36:49Z");
        set_wall(t0);
        let _ = applet.update(Message::Blink);
        assert_eq!(drawn_frame(&applet), Frame::Plain);
        assert_eq!(subscriptions(&applet), without);

        let alerts = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", t0);
        let id = alerts.alerts[0].id.clone();
        applet.refresh.hold_alerts(Some(alerts.clone()), None);
        let _ = applet.update(Message::Blink);
        assert_eq!(subscriptions(&applet), without + 1);
        let at_second = |applet: &mut Sundog, second: i64| {
            set_wall(t0.plus(second));
            let _ = applet.update(Message::Blink);
            drawn_frame(applet)
        };
        assert_eq!(at_second(&mut applet, 0), Frame::Badged);
        assert_eq!(at_second(&mut applet, 4), Frame::Badged);
        assert_eq!(at_second(&mut applet, 5), Frame::Plain);
        assert_eq!(at_second(&mut applet, 9), Frame::Plain);
        assert_eq!(at_second(&mut applet, 10), Frame::Badged);

        let mut moderate = alerts.clone();
        moderate.alerts[0].level = Level::Moderate;
        set_wall(t0.plus(15));
        applet.refresh.hold_alerts(Some(moderate.clone()), None);
        let _ = applet.update(Message::Blink);
        assert_eq!(drawn_frame(&applet), Frame::Plain);
        assert_eq!(at_second(&mut applet, 20), Frame::Badged);

        let _ = applet.update(Message::Pressed(button()));
        let _ = applet.update(Message::HideStatement(id.clone()));
        assert_eq!(at_second(&mut applet, 25), Frame::Plain);
        assert_eq!(subscriptions(&applet), without + 1);
        let _ = applet.update(Message::StatementOpened(id.clone()));
        assert!(applet.refresh.viewed().contains(&id));
        assert_eq!(subscriptions(&applet), without);
        assert_eq!(at_second(&mut applet, 26), Frame::Badged);
        assert_eq!(at_second(&mut applet, 31), Frame::Badged);
        let _ = applet.update(Message::Pressed(button()));

        let mut update = moderate;
        update.alerts[0].id = format!("{id}.update");
        // The new blink starts at second 36, when a cycle kept from second
        // 0 would show the plain frame, so only a new cycle shows the
        // badged frame there and the plain one 5 s later.
        set_wall(t0.plus(36));
        applet.refresh.hold_alerts(Some(update), None);
        let _ = applet.update(Message::Blink);
        assert!(!applet.refresh.viewed().contains(&id));
        assert_eq!(subscriptions(&applet), without + 1);
        assert_eq!(at_second(&mut applet, 36), Frame::Badged);
        assert_eq!(at_second(&mut applet, 41), Frame::Plain);

        for (mark, frame) in [
            (crate::config::AlertMark::Steady, Frame::Badged),
            (crate::config::AlertMark::Off, Frame::Plain),
        ] {
            let settings = Settings {
                alert_mark: mark,
                ..crate::refresh::tests::denver_settings()
            };
            let _ = applet.update(Message::Watched(settings));
            let _ = applet.update(Message::Settled(applet.last_watched));
            assert_eq!(applet.refresh.settings().unwrap().alert_mark, mark);
            assert_eq!(subscriptions(&applet), without, "{mark:?}");
            for second in [40, 43, 46] {
                assert_eq!(at_second(&mut applet, second), frame, "{mark:?}");
            }
        }
    }

    pub(super) fn at(text: &str) -> Time {
        crate::time::parse_iso(text).unwrap().time
    }

    /// The forecast page of the Denver forecast, or of no forecast, with the
    /// Ocean Shores alerts of the time of their answer.
    pub(super) fn page_with_alerts(model: Option<&crate::provider::Forecast>) -> ForecastView {
        let fetched = at("2026-11-24T20:36:49Z");
        let alerts =
            crate::provider::sample_alerts_v02("alerts/live/ocean-shores-several.json", fetched);
        let zone = popup::place_zone(Some("America/Los_Angeles"), None);
        popup::forecast_view(&popup::Inputs {
            model,
            now: fetched,
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            place_name: None,
            place: Some("46.97,-124.16"),
            error: None,
            zone: &zone,
            alerts: Some(&alerts),
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: popup::Clock::Twelve,
        })
    }

    // The muted style of the error line under the alert cards is the
    // theme's colour for text on the background at alpha 0.7, in a dark and
    // in a light theme.
    #[test]
    fn the_muted_style_is_the_text_colour_at_reduced_opacity() {
        for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
            let text = on_background(&theme);
            let got = muted(&theme);
            assert_eq!((got.r, got.g, got.b), (text.r, text.g, text.b));
            assert_eq!(got.a, 0.7);
            assert_eq!(muted_text(&theme).color, Some(got));
        }
    }

    // The alert block is drawn first in the body: before `Now` with a
    // forecast, and before the text that says why there is none without
    // one. With no alert block the body is as it was.
    #[test]
    fn the_alert_block_comes_first_in_the_body() {
        let model = crate::provider::sample_model();
        let sections = popup::SECTIONS.map(BodyPart::Section);
        let with_model = body_parts(&page_with_alerts(Some(&model)));
        assert_eq!(with_model[0], BodyPart::Alerts);
        assert_eq!(with_model[1..], sections);
        assert_eq!(
            body_parts(&page_with_alerts(None)),
            [BodyPart::Alerts, BodyPart::Message]
        );
        assert_eq!(body_parts(&denver_page()), sections);
        assert_eq!(
            body_line(&page_with_alerts(Some(&model))),
            "Alerts (5 active), Now, Next 24 hours, Next 7 days"
        );
    }

    // An open alert card of the longest full statement, laid out at the
    // width of the popup's content: every text and the button stay inside
    // that width, a long paragraph wraps onto more lines than a short one,
    // and the open card has one text more for each part of its statement
    // than the closed one: the headline, each label and paragraph, both
    // texts of each time and the sender.
    #[test]
    fn an_open_alert_card_wraps_its_full_statement_to_the_popup() {
        let page = page_with_alerts(None);
        let card = page
            .alerts
            .cards
            .iter()
            .max_by_key(|card| {
                let statement = &card.statement;
                statement
                    .description
                    .iter()
                    .chain(&statement.instruction)
                    .map(String::len)
                    .sum::<usize>()
            })
            .unwrap();
        let width = applet_window::POPUP_WIDTH - 2.0 * POPUP_PADDING;
        let open = popup::AlertCard {
            expanded: true,
            button: popup::HIDE_STATEMENT.to_owned(),
            ..card.clone()
        };
        let statement = &card.statement;
        assert!(statement.headline.is_some() && statement.area.is_some());
        assert!(statement.issued_by.is_some());
        assert!(!statement.description.is_empty() && !statement.instruction.is_empty());
        let parts = 1
            + 1
            + statement.description.len()
            + 1
            + statement.instruction.len()
            + 1
            + 2 * statement.times.len()
            + 2
            + 1;
        let closed = leaves(&layout_in(alerts::alert_card(card), width));
        let opened = leaves(&layout_in(alerts::alert_card(&open), width));
        // The divider over the statement is one part more.
        assert_eq!(opened.len(), closed.len() + parts + 1);
        for leaf in &opened {
            assert!(
                leaf.x >= 0.0 && leaf.x + leaf.width <= width + 0.5,
                "{leaf:?}"
            );
        }
        let tallest = opened.iter().map(|leaf| leaf.height).fold(0.0, f32::max);
        let shortest = opened
            .iter()
            .map(|leaf| leaf.height)
            .fold(f32::MAX, f32::min);
        assert!(tallest >= 2.0 * shortest, "{tallest} {shortest}");
    }

    // The popup opens on a place with the five Ocean Shores alerts, every
    // card collapsed. A press on the first card's button opens that card
    // only and its button reads `Hide full statement`; a press on the
    // second card opens it too. Both stay open through a tick and through a
    // new alert list that still holds them. The tick past the end of the
    // first alert removes its card while the popup stays open, and the
    // second card stays open. A list without the second alert forgets it:
    // when it comes back, its card is collapsed. A second press closes a
    // card. Closed and opened again, the popup has every card collapsed. No
    // press starts a round.
    #[test]
    fn an_alert_card_opens_alone_and_every_card_is_closed_at_the_next_opening() {
        let mut applet = idle_applet(Anchor::Top);
        applet.wall = test_wall;
        let fetched = at("2026-11-24T20:36:49Z");
        set_wall(fetched);
        let ocean_shores = |fetched_at: Time| {
            crate::provider::sample_alerts_v02("alerts/live/ocean-shores-several.json", fetched_at)
        };
        applet
            .refresh
            .hold_alerts(Some(ocean_shores(fetched)), None);
        let _ = applet.update(Message::Pressed(button()));
        let open = applet.popup.expect("a press opens the popup");

        let rows = |applet: &Sundog| -> Vec<(String, bool)> {
            page_of(applet)
                .alerts
                .cards
                .iter()
                .map(|card| (card.id.clone(), card.expanded))
                .collect()
        };
        let first = rows(&applet);
        assert_eq!(first.len(), 5);
        assert!(first.iter().all(|(_, expanded)| !expanded));
        let (warning, last) = (first[0].0.clone(), first[1].0.clone());
        let opened = |applet: &Sundog| -> Vec<String> {
            rows(applet)
                .into_iter()
                .filter_map(|(id, expanded)| expanded.then_some(id))
                .collect()
        };
        let press = |applet: &mut Sundog, id: &str| {
            let job = applet.refresh.running_job();
            let _ = applet.update(Message::CardPressed(id.to_owned()));
            assert_eq!(applet.refresh.running_job(), job, "a press started a round");
        };

        press(&mut applet, &warning);
        assert_eq!(opened(&applet), std::slice::from_ref(&warning));
        let page = page_of(&applet);
        assert_eq!(page.alerts.cards[0].button, popup::HIDE_STATEMENT);
        assert_eq!(
            page.alerts.cards[1].button,
            popup::show_statement(applet.refresh.alerts().unwrap().source)
        );
        press(&mut applet, &last);
        assert_eq!(opened(&applet), [warning.clone(), last.clone()]);

        set_wall(fetched.plus(30));
        let _ = applet.update(Message::Tick);
        assert_eq!(opened(&applet), [warning.clone(), last.clone()]);
        applet
            .refresh
            .hold_alerts(Some(ocean_shores(fetched.plus(600))), None);
        let _ = applet.update(Message::Tick);
        assert_eq!(opened(&applet), [warning.clone(), last.clone()]);

        // The Coastal Flood Warning ends at 23:00 UTC.
        set_wall(at("2026-11-24T23:00:30Z"));
        let _ = applet.update(Message::Tick);
        let ids: Vec<String> = rows(&applet).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids.len(), 4);
        assert!(!ids.contains(&warning));
        assert_eq!(opened(&applet), std::slice::from_ref(&last));
        assert!(!applet.expanded_alerts.contains(&warning));

        let dallas = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", fetched);
        applet.refresh.hold_alerts(Some(dallas), None);
        let _ = applet.update(Message::Tick);
        assert!(opened(&applet).is_empty());
        applet
            .refresh
            .hold_alerts(Some(ocean_shores(fetched.plus(600))), None);
        let _ = applet.update(Message::Tick);
        assert!(rows(&applet).iter().any(|(id, _)| *id == last));
        assert!(opened(&applet).is_empty());

        press(&mut applet, &last);
        assert_eq!(opened(&applet), std::slice::from_ref(&last));
        press(&mut applet, &last);
        assert!(opened(&applet).is_empty());
        press(&mut applet, &last);
        assert_eq!(applet.popup, Some(open), "the popup was reopened");

        let _ = applet.update(Message::Pressed(button()));
        assert_eq!(applet.forecast_page, None);
        let _ = applet.update(Message::Pressed(button()));
        assert!(rows(&applet).iter().all(|(_, expanded)| !expanded));
        assert_eq!(rows(&applet).len(), 4);
    }

    /// An applet that shows the recorded clear Denver forecast after one
    /// round, with the test's wall clock, and the provider that counts its
    /// rounds.
    pub(super) fn denver_applet() -> (Sundog, Arc<crate::refresh::tests::Counting>) {
        let model = crate::provider::sample_model();
        let provider = Arc::new(crate::refresh::tests::Counting {
            rounds: std::sync::Mutex::new(0),
            results: vec![Ok(())],
            model: model.clone(),
        });
        let mut core = Core::default();
        core.set_main_window_id(Some(window::Id::unique()));
        let refresh = Refresh::new(provider.clone(), None);
        let (mut applet, _) = Sundog::new(core, PanelInputs::default(), refresh);
        applet.wall = test_wall;
        set_wall(model.now);
        let load = applet
            .refresh
            .settings_changed(crate::refresh::tests::denver_settings(), Clocks::read())
            .unwrap();
        let round = applet
            .refresh
            .finished(load.run_at(model.now), Clocks::read())
            .expect("the first round follows the read of the disk");
        let _ = applet.update(Message::Done(Box::new(round.run_at(model.now))));
        assert!(applet.refresh.model().is_some());
        assert_eq!(applet.refresh.running_job(), None);
        (applet, provider)
    }

    // With the Dallas Freeze Warning held at the Denver place, opening the
    // popup, a press on the line of the others and on `Hide full statement`
    // of the warning, and closing the popup leave the read alerts empty, so
    // a glance silences nothing. The event of its
    // opened statement makes the warning read, kept with the place, and
    // hands one write to the store; a second event changes nothing, and
    // neither does the event of an alert that is not in the list.
    #[test]
    fn only_the_event_of_an_opened_statement_makes_an_alert_read() {
        let (mut applet, _) = denver_applet();
        let fetched = at("2026-11-24T20:36:49Z");
        set_wall(fetched);
        let alerts = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", fetched);
        let id = alerts.alerts[0].id.clone();
        applet.refresh.hold_alerts(Some(alerts), None);
        applet.viewed_store = Some(viewed::Store::new(
            crate::testing::scratch("applet-viewed").join("cache"),
        ));
        let changes = applet.refresh.viewed_changes();

        let _ = applet.update(Message::Pressed(button()));
        let _ = applet.update(Message::ShowAllAlerts);
        let _ = applet.update(Message::HideStatement(id.clone()));
        let _ = applet.update(Message::Pressed(button()));
        let _ = applet.view();
        assert_eq!(applet.refresh.viewed(), &Viewed::default());
        assert_eq!(applet.refresh.viewed_changes(), changes);
        assert!(applet.write_viewed().is_none());

        let _ = applet.update(Message::StatementOpened(id.clone()));
        assert!(applet.refresh.viewed().contains(&id));
        assert_eq!(applet.refresh.viewed().entries()[0].place, "39.74,-104.99");
        assert_eq!(applet.viewed_sent, changes + 1);
        let _ = applet.update(Message::StatementOpened(id.clone()));
        let _ = applet.update(Message::StatementOpened("urn:oid:no-such-alert".to_owned()));
        assert_eq!(applet.refresh.viewed().entries().len(), 1);
        assert_eq!(applet.viewed_sent, changes + 1);
    }

    // With no cache folder the applet has no store: the event of an opened
    // statement still makes the alert read in memory, but hands no write
    // to the disk.
    #[test]
    fn with_no_cache_folder_a_read_alert_starts_no_write() {
        let (mut applet, _) = denver_applet();
        let fetched = at("2026-11-24T20:36:49Z");
        set_wall(fetched);
        let alerts = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", fetched);
        let id = alerts.alerts[0].id.clone();
        applet.refresh.hold_alerts(Some(alerts), None);
        applet.viewed_store = None;
        let changes = applet.refresh.viewed_changes();

        let _ = applet.update(Message::Pressed(button()));
        // `handle` rather than `update`, which would hand the change to the
        // write itself before the test could look.
        let _ = applet.handle(Message::StatementOpened(id.clone()));
        assert!(applet.refresh.viewed().contains(&id));
        assert_eq!(applet.refresh.viewed_changes(), changes + 1);
        assert!(applet.write_viewed().is_none());
    }

    /// An applet at the Denver place whose first round failed on the
    /// network, with no forecast to show, and the test's wall clock.
    fn failed_applet() -> (Sundog, Arc<crate::refresh::tests::Counting>) {
        let model = crate::provider::sample_model();
        let provider = Arc::new(crate::refresh::tests::Counting {
            rounds: std::sync::Mutex::new(0),
            results: vec![Err(crate::provider::ProviderError::Network)],
            model: model.clone(),
        });
        let mut core = Core::default();
        core.set_main_window_id(Some(window::Id::unique()));
        let refresh = Refresh::new(provider.clone(), None);
        let (mut applet, _) = Sundog::new(core, PanelInputs::default(), refresh);
        applet.wall = test_wall;
        set_wall(model.now);
        let load = applet
            .refresh
            .settings_changed(crate::refresh::tests::denver_settings(), Clocks::read())
            .unwrap();
        let round = applet
            .refresh
            .finished(load.run_at(model.now), Clocks::read())
            .expect("the first round follows the read of the disk");
        let _ = applet.update(Message::Done(Box::new(round.run_at(model.now))));
        assert!(applet.refresh.model().is_none());
        assert!(applet.refresh.error().is_some());
        (applet, provider)
    }

    /// The weather icon that the panel draws now: the one its view gives.
    fn drawn_icon(applet: &Sundog) -> view::Icon {
        let _ = applet.view();
        applet.shown_icon.get().expect("the view sets the icon")
    }

    /// The file that the expected table gives clear current conditions at
    /// the time of day, the sun, the phase and the moon of a row of the
    /// expected sky table.
    fn clear_file(sky: &std::collections::BTreeMap<String, String>) -> String {
        let columns = ["version", "sun_up", "phase", "moon_up"];
        crate::testing::v02::read_tsv("expected/icons/current.tsv")
            .into_iter()
            .find(|row| row["condition"] == "clear" && columns.iter().all(|c| row[*c] == sky[*c]))
            .unwrap_or_else(|| panic!("clear {:?}", columns.map(|c| &sky[c])))["file"]
            .clone()
    }

    // With the clear Denver forecast at the Denver place, the panel shows
    // at each moment of the expected Denver times of day the file of that
    // time of day and of the moon seen then: the sun at the horizon in the
    // half hours around sunrise and sunset, the day file between them, and
    // at night the moon of the moment while it is up, else the night with
    // the moon down. The clock moves at each tick and no tick starts a
    // round.
    #[test]
    fn the_panel_shows_the_sun_and_moon_of_the_moment_at_the_place() {
        let (mut applet, provider) = denver_applet();
        let rows: Vec<_> = crate::testing::v02::read_tsv("expected/sky/versions.tsv")
            .into_iter()
            .filter(|row| row["place"] == "denver")
            .collect();
        assert!(rows.len() >= 100);
        let mut seen = std::collections::BTreeSet::new();
        for row in &rows {
            set_wall(at(&row["moment"]));
            let _ = applet.update(Message::Tick);
            let expected = clear_file(row);
            let view::Icon::File(file) = drawn_icon(&applet) else {
                panic!("{}: a theme icon", row["moment"]);
            };
            assert_eq!(file, expected, "{} {}", row["moment"], row["version"]);
            seen.insert(row["version"].clone());
        }
        assert_eq!(seen.len(), 4, "{seen:?}");
        assert_eq!(*provider.rounds.lock().unwrap(), 1);
        assert_eq!(applet.refresh.running_job(), None);
    }

    // The clear Denver forecast is shown 15 s before the half hour ahead of
    // the sunset of November 24 begins, with the day file. The clock moves
    // 30 s, past that edge, with no new round: the tick that follows makes
    // the panel show the sunset file, and starts no request.
    #[test]
    fn the_icon_changes_at_the_next_tick_across_the_edge_of_a_window() {
        let (mut applet, provider) = denver_applet();
        // Sunset at Denver on 2026-11-24 is at 23:39:35Z, so its window
        // begins at 23:09:35Z.
        set_wall(at("2026-11-24T23:09:20Z"));
        let _ = applet.update(Message::Tick);
        assert_eq!(drawn_icon(&applet), view::Icon::File("clear-day.svg"));
        set_wall(at("2026-11-24T23:09:50Z"));
        let _ = applet.update(Message::Tick);
        assert_eq!(drawn_icon(&applet), view::Icon::File("clear-sunset.svg"));
        assert_eq!(*provider.rounds.lock().unwrap(), 1);
        assert_eq!(applet.refresh.running_job(), None);
    }

    // The clear Denver forecast at the Denver place, a minute before and a
    // minute after each moonrise of the expected moon table that falls in
    // the night: before it the panel shows the clear night with the moon
    // down and its tooltip says `Clear` alone, and at the tick after it the
    // clear night in the phase of the moment, with the tooltip naming that
    // moon, all with no new round.
    #[test]
    fn the_moon_appears_at_the_tick_after_it_rises() {
        let (mut applet, provider) = denver_applet();
        let rows: Vec<_> = crate::testing::v02::read_tsv("expected/sky/moon-altitude.tsv")
            .into_iter()
            .filter(|row| row["place"] == "denver")
            .collect();
        let mut rises = 0;
        for pair in rows.windows(2) {
            let (before, after) = (at(&pair[0]["moment"]), at(&pair[1]["moment"]));
            let rising = pair[0]["moon_up"] == "false" && pair[1]["moon_up"] == "true";
            let dark =
                |t| crate::sky::sun(t, 39.74, -104.99).time_of_day == crate::sky::TimeOfDay::Night;
            if !(rising && after.seconds_since(before) == 120 && dark(before) && dark(after)) {
                continue;
            }
            set_wall(before);
            let _ = applet.update(Message::Tick);
            assert_eq!(
                drawn_icon(&applet),
                view::Icon::File("clear-night-moondown.svg"),
                "{}",
                pair[0]["moment"]
            );
            let dark_sky = applet.shown_tooltip.borrow().clone();
            assert!(dark_sky.contains("\nClear\n"), "{dark_sky}");
            set_wall(after);
            let _ = applet.update(Message::Tick);
            let phase = crate::sky::phase_seen(after, 39.74).name();
            let view::Icon::File(file) = drawn_icon(&applet) else {
                panic!("a theme icon");
            };
            assert_eq!(
                file,
                format!("clear-night-{phase}.svg"),
                "{}",
                pair[1]["moment"]
            );
            let moonlit = applet.shown_tooltip.borrow().clone();
            let words = format!("\nClear, {} moon\n", phase.replace('-', " "));
            assert!(moonlit.contains(&words), "{moonlit}");
            rises += 1;
        }
        assert!(rises > 0, "no moonrise at night in the table");
        assert_eq!(*provider.rounds.lock().unwrap(), 1);
        assert_eq!(applet.refresh.running_job(), None);
    }
}
