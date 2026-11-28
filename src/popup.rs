//! What the popup shows, worked out from the forecast without the toolkit.
//!
//! The popup opens from the panel button and has three pages: the forecast
//! page, the settings page and the About page. The forecast page is drawn
//! from a plain value, `ForecastView`, which this module computes from
//! memory only: the forecast (when there is one), the clock, the user's
//! settings, the last error, the time zone and the coordinates of the
//! place, and the alerts with the cards the user opened. Keeping it apart
//! from the drawing lets the tests compare every text with the expected
//! files, and keeps the work of drawing small enough that it never makes
//! the panel wait.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::tz::{TimeZone, TimeZoneDatabase};
use serde::Serialize;

use crate::icons;
use crate::provider::alerts::{Alert, AlertList, Level};
use crate::provider::{
    BroadCondition, Condition, DailyEntry, Forecast, HourlyEntry, ProviderError, Source,
};
use crate::time::{Date, Time};
use crate::units::{Unit, snow_text, temperature_text, whole, wind_text};
use crate::view;

/// The text in place of the condition when the forecast has no current
/// conditions.
pub const NO_CURRENT: &str = "No current conditions";

/// The title of the card of the days ahead. The heading line of a card
/// draws its title in capitals.
pub const DAYS_TITLE: &str = "5 days";

/// The body of the forecast page when no place is set.
pub const CHOOSE_PLACE: &str = "Choose a place in the settings";

/// The time of the hourly row for the hour that is under way.
pub const NOW: &str = "Now";

/// The note in place of the hourly rows when no hour of the forecast is
/// still ahead, as with a forecast fetched long ago.
pub const NO_HOURLY: &str = "No hourly forecast";

/// The most hourly rows the forecast page shows: one day ahead.
const HOURLY_ROWS: usize = 24;

/// The note in place of the daily rows when no day of the forecast is
/// still ahead.
pub const NO_DAILY: &str = "No daily forecast";

/// The most daily rows the forecast page shows: one week ahead.
const DAILY_ROWS: usize = 7;

/// The day of a daily row whose date is the place's date of now.
pub const TODAY: &str = "Today";

/// The day of a daily row whose date is the day after the place's date of
/// now.
pub const TOMORROW: &str = "Tomorrow";

/// The short weekday names, Monday first, for the days after tomorrow.
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// The short month names, January first, for the times of an alert.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The end of an alert whose event has no end, after `Until`. The message's
/// expiry is not shown in its place: it says when the service stops
/// sending the message, not when the weather ends.
pub const FURTHER_NOTICE: &str = "further notice";

/// Between the start and the end on the time line of an alert that has not
/// started yet.
const TIME_SEPARATOR: &str = " \u{b7} ";

/// The button text of an alert card while its full statement is hidden,
/// with the short name of the service that wrote the statement.
pub fn show_statement(source: &str) -> String {
    format!("Show the full {source} statement")
}

/// The button text of an alert card while its full statement is shown.
pub const HIDE_STATEMENT: &str = "Hide full statement";

/// The label of the description in an alert's full statement, with the
/// short name of the service.
fn source_says(source: &str) -> String {
    format!("What {source} says")
}

/// The other labels of the parts of an alert's full statement. The card
/// draws every label in capitals.
pub const WHAT_TO_DO: &str = "What to do";
pub const WHEN: &str = "When";
pub const AREA: &str = "Area";

/// How many alert cards are shown before the line that stands for the
/// others, so that a long list of alerts does not push the forecast out of
/// the popup.
pub const CARDS_BEFORE_MORE: usize = 2;

/// The label of the button that shows the settings page.
pub const SETTINGS: &str = "Settings";

/// The label of the button that goes back to the forecast page.
pub const BACK: &str = "Back";

/// The menu entry that shows the About page.
pub const ABOUT: &str = "About sundog";

/// The title of the About page, in its top row beside `Back`.
pub const ABOUT_TITLE: &str = "About";

/// The entries of the menu at the bottom of the forecast page, from top to
/// bottom: each label, the glyph before it, and the page it shows.
pub const MENU: [(&str, &str, Page); 2] = [
    (SETTINGS, "gear", Page::Settings),
    (ABOUT, "info", Page::About),
];

/// The three pages of the popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Forecast,
    Settings,
    About,
}

impl Page {
    /// The page's name in the log line that says the popup is shown.
    pub fn name(self) -> &'static str {
        match self {
            Page::Forecast => "forecast",
            Page::Settings => "settings",
            Page::About => "about",
        }
    }
}

/// The environment variable that opens the popup by itself at start, on
/// the forecast page (`popup`) or the settings page (`settings`). It is a
/// test aid: a headless compositor has no pointer to press the button with.
pub const OPEN_VARIABLE: &str = "SUNDOG_OPEN";

/// The page that the start option asks for: none when the variable is
/// unset, and an error with the line to log for a value it does not know.
pub fn start_page(value: Option<&std::ffi::OsStr>) -> Result<Option<Page>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    match value.to_str() {
        Some("popup") => Ok(Some(Page::Forecast)),
        Some("settings") => Ok(Some(Page::Settings)),
        _ => Err(format!(
            "{OPEN_VARIABLE} is neither popup nor settings and is ignored: {value:?}"
        )),
    }
}

/// Everything the forecast page is computed from.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// The forecast to show, when there is one for the configured place.
    pub model: Option<&'a Forecast>,
    pub now: Time,
    pub unit: Unit,
    /// The configured refresh interval, before it is held to its bounds.
    pub refresh_minutes: u32,
    /// The name that the user chose for the place, when there is one.
    pub place_name: Option<&'a str>,
    /// The coordinates of the place as the applet writes them, such as
    /// `39.74,-104.99`, when a place is set.
    pub place: Option<&'a str>,
    /// The error of the last round, when it failed.
    pub error: Option<&'a ProviderError>,
    /// The zone that times and dates are shown in, from `place_zone`.
    pub zone: &'a TimeZone,
    /// The alert list of the place, active alerts or not, once an alert
    /// answer has been read for it.
    pub alerts: Option<&'a AlertList>,
    /// The error of the last alert request, when it failed. It is apart
    /// from `error`, since the forecast and the alerts fail on their own.
    pub alert_error: Option<&'a ProviderError>,
    /// The IDs of the alerts whose full statement the user has opened while
    /// the popup is open.
    pub expanded: &'a BTreeSet<String>,
    /// Whether the user pressed the line that stands for the alerts after
    /// the first two, which then shows every card, while the popup is open.
    pub all_alerts: bool,
    /// The clock that the times of the page are written on.
    pub clock: Clock,
    /// The mark between the whole part and the decimals of a snow amount.
    pub decimal_mark: DecimalMark,
    /// The latitude and the longitude of the place, from which the icon of
    /// the current conditions draws the sun and the moon where they stand.
    pub coordinates: Option<(f64, f64)>,
    /// Which of the two forecast cards the user has opened while the popup
    /// is open.
    pub expansions: Expansions,
}

/// Which of the forecast cards are expanded. Both start collapsed at each
/// opening of the popup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Expansions {
    /// The card of the current conditions, which then shows the hours
    /// ahead.
    pub current: bool,
    /// The card of the days ahead.
    pub daily: bool,
}

/// The mark between the whole part and the decimals of an amount of snow.
/// Only snow amounts take it: coordinates keep the point everywhere, since
/// they are typed and read back in that form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecimalMark {
    /// `0.6 in`.
    #[default]
    Point,
    /// `0,6 in`. No setting picks this mark yet, so only the tests
    /// construct it.
    #[cfg_attr(not(test), allow(dead_code))]
    Comma,
}

/// The clock that a time of day is written on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clock {
    /// `11 PM`, `5:30 PM`.
    #[default]
    Twelve,
    /// `23:00`, `17:30`. No setting picks this clock yet, so only the tests
    /// construct it.
    #[cfg_attr(not(test), allow(dead_code))]
    TwentyFour,
}

/// The forecast page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForecastView {
    pub header: Header,
    /// The alert section, which comes before the rest of the body whether
    /// there is a forecast or not.
    pub alerts: AlertsView,
    /// The card of the current conditions, with a forecast.
    pub current: Option<CurrentView>,
    /// The hours ahead, the hour under way first.
    pub hourly: Vec<HourView>,
    /// With a forecast that has no hour left ahead, the note that says so.
    pub hourly_note: Option<&'static str>,
    /// The days ahead, the earliest first.
    pub daily: Vec<DayView>,
    /// With a forecast that has no day left ahead, the note that says so.
    pub daily_note: Option<&'static str>,
    /// Without a forecast, the text of the one card of the body: why there
    /// is none.
    pub message: Option<String>,
    /// Whether the menu with the entries of `MENU` ends the page. Every
    /// forecast page has it, so that a user with no place set, or whose
    /// forecast fails, can always reach the place to fix it.
    pub menu: bool,
    /// Whether the card of the current conditions is expanded.
    pub current_expanded: bool,
    /// Whether the card of the days ahead is expanded.
    pub daily_expanded: bool,
}

/// One hour of the section `Next 24 hours`, its texts in the order shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HourView {
    /// `Now` for the hour under way, else its start on the clock.
    pub time: String,
    pub icon: &'static str,
    pub temperature: String,
    pub feels_like: String,
    pub wind: String,
    pub humidity: String,
    pub precipitation: String,
    pub snow: String,
}

/// One day of the section `Next 7 days`, its texts in the order shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DayView {
    /// `Today`, `Tomorrow`, or the short weekday name of a later date.
    pub day: String,
    pub icon: &'static str,
    pub condition: String,
    pub high: String,
    pub low: String,
    /// The feels-like high and low, as `Feels like 51°F / 23°F`.
    pub feels_like: String,
    pub wind: String,
    pub humidity: String,
    pub precipitation: String,
    pub snow: String,
}

/// The top of the forecast page: which place, and whether its data needs a
/// warning.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Header {
    pub place: String,
    /// With a forecast whose last round failed or whose data is too old,
    /// the one line that says so. Fresh data, and a page with no forecast,
    /// have none: the age is in the tile `Updated`, and the card of a page
    /// with no forecast says why.
    pub warning: Option<String>,
}

/// The card of the current conditions: the large icon with the temperature
/// and the condition, today's high and low, the tiles of the values and
/// the line that says where the values come from. A forecast with no
/// current conditions has the icon of an unknown condition, an unknown
/// temperature, a note in place of the condition and the tile `Updated`
/// alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CurrentView {
    /// The icon file of the conditions at now, with the sun and the moon
    /// where they stand at the place.
    pub icon: &'static str,
    pub temperature: String,
    pub condition: String,
    /// `High 52°` and `Low 26°`, from the forecast of today at the place.
    /// In the evening the first day of the forecast is tomorrow, and both
    /// are left out, so that tomorrow's values never read as today's.
    pub high: Option<String>,
    pub low: Option<String>,
    pub tiles: Vec<Tile>,
    /// Where the values come from: a station's measurement or the forecast
    /// of the hour, with its time.
    pub source: Option<String>,
}

/// One tile of the card of the current conditions: a small glyph and a
/// label over the value, and a second line under it where there is one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tile {
    /// The name of the glyph, as `icons::glyphs::bytes` takes it.
    pub glyph: &'static str,
    pub label: &'static str,
    pub value: String,
    /// The gust under the wind's speed.
    pub sub: Option<String>,
}

/// The alert block, first in the body of the forecast page. It has no
/// heading, since each card says what it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AlertsView {
    /// Whether the block is shown: with a place, while at least one alert
    /// is active or the last alert request failed. With no active alert
    /// there is nothing in its place, not even a note that says so.
    pub shown: bool,
    /// A card for each active alert, the most serious first, the hidden
    /// ones among them.
    pub cards: Vec<AlertCard>,
    /// The line under the first cards that stands for the hidden ones,
    /// such as `and 3 more alerts`, while some are hidden.
    pub more: Option<String>,
    /// After a failed alert request, the line that says why, under the
    /// cards of the alert list kept from before, or alone.
    pub error: Option<String>,
}

/// One active alert, as its card shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AlertCard {
    /// The service's ID of the alert, which keeps a card open or closed
    /// across new alert lists.
    pub id: String,
    pub title: String,
    /// The level in words, in the chip on the right of the title.
    pub level: &'static str,
    pub tint: Tint,
    /// The line under the title that says what the alert is.
    pub what: Option<String>,
    /// `Until <time>`, with `From <time> · ` before it while the alert has
    /// not started yet.
    pub when: String,
    /// Whether the full statement is shown below the time line.
    pub expanded: bool,
    /// Whether the card waits behind the line of the others.
    pub hidden: bool,
    /// The text of the button: what a press on it will do.
    pub button: String,
    pub statement: Statement,
}

/// The colours of an alert card, by its level: the two most serious levels
/// share one and the middle level has its own, so that the colour alone
/// tells how urgent a card is; the two lowest look like the other cards of
/// the popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tint {
    Destructive,
    Warning,
    Plain,
}

/// The full statement of an alert, each part empty or `None` when the alert
/// does not give it, and left out of the card then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Statement {
    /// The label of the description, which names the service.
    #[serde(skip)]
    pub description_label: String,
    pub headline: Option<String>,
    /// What the service says, one text per paragraph.
    pub description: Vec<String>,
    /// What to do, one text per paragraph.
    pub instruction: Vec<String>,
    /// The table of times: `From` with the start when there is one, `Until`
    /// always, `Issued` when the alert was sent at a known time.
    pub times: Vec<(&'static str, String)>,
    pub area: Option<String>,
    /// `Issued by <sender>`, when the alert names its sender.
    pub issued_by: Option<String>,
}

/// The forecast page for these inputs.
pub fn forecast_view(inputs: &Inputs) -> ForecastView {
    let header = header(inputs);
    let alerts = alerts_view(inputs);
    match inputs.model {
        Some(model) => {
            let hourly = hourly_rows(model, inputs.now, inputs.unit, inputs.zone);
            let daily = daily_rows(model, inputs.now, inputs.unit, inputs.zone);
            ForecastView {
                header,
                alerts,
                current: Some(current_view(model, inputs)),
                hourly_note: hourly.is_empty().then_some(NO_HOURLY),
                hourly,
                daily_note: daily.is_empty().then_some(NO_DAILY),
                daily,
                message: None,
                menu: true,
                current_expanded: inputs.expansions.current,
                daily_expanded: inputs.expansions.daily,
            }
        }
        // The card of the page with no forecast does not expand.
        None => ForecastView {
            header,
            alerts,
            current: None,
            hourly: Vec::new(),
            hourly_note: None,
            daily: Vec::new(),
            daily_note: None,
            message: Some(no_forecast_message(inputs)),
            menu: true,
            current_expanded: false,
            daily_expanded: false,
        },
    }
}

/// Why there is no forecast to show: no place is set, the first round has
/// not ended yet, or the last round failed.
fn no_forecast_message(inputs: &Inputs) -> String {
    if inputs.place.is_none() {
        CHOOSE_PLACE.to_owned()
    } else if let Some(error) = inputs.error {
        view::error_message(error)
    } else {
        view::WAITING.to_owned()
    }
}

/// The alert block: a card for each alert active at `now`, the line that
/// stands for the cards after the first two, and then the line of a failed
/// alert request. With an error and no active alert, the block is that line
/// alone; with neither, there is no block.
fn alerts_view(inputs: &Inputs) -> AlertsView {
    if inputs.place.is_none() {
        return AlertsView::default();
    }
    let active = inputs
        .alerts
        .map_or_else(Vec::new, |list| list.active(inputs.now));
    let error = inputs.alert_error.map(alert_error_line);
    if active.is_empty() && error.is_none() {
        return AlertsView::default();
    }
    let source = inputs.alerts.map_or("", |list| list.source);
    let others = active.len().saturating_sub(CARDS_BEFORE_MORE);
    let hiding = others > 0 && !inputs.all_alerts;
    let cards = active
        .into_iter()
        .enumerate()
        .map(|(index, alert)| {
            let hidden = hiding && index >= CARDS_BEFORE_MORE;
            alert_card(alert, source, hidden, inputs)
        })
        .collect();
    AlertsView {
        shown: true,
        cards,
        more: hiding.then(|| more_line(others)),
        error,
    }
}

/// The line that stands for the hidden cards.
pub fn more_line(others: usize) -> String {
    match others {
        1 => "and 1 more alert".to_owned(),
        n => format!("and {n} more alerts"),
    }
}

/// The line of a failed alert request, which names the error as the
/// forecast's error lines do.
pub fn alert_error_line(error: &ProviderError) -> String {
    format!(
        "Alerts could not be updated: {}",
        view::error_message(error)
    )
}

/// The card of an active alert, from the service named `source`. A hidden
/// card is never expanded, so that showing the hidden cards never opens a
/// statement at once.
fn alert_card(alert: &Alert, source: &str, hidden: bool, inputs: &Inputs) -> AlertCard {
    let time = |at: Time| alert_time(at, inputs.zone, inputs.clock);
    let until = alert.end.map_or_else(|| FURTHER_NOTICE.to_owned(), time);
    // The start is shown only before the alert starts: once it is under
    // way, only its end still matters to the reader.
    let when = match alert.start {
        Some(start) if start > inputs.now => {
            format!("From {}{TIME_SEPARATOR}Until {until}", time(start))
        }
        _ => format!("Until {until}"),
    };
    let expanded = !hidden && inputs.expanded.contains(&alert.id);
    let mut times = Vec::with_capacity(3);
    times.extend(alert.start.map(|start| ("From", time(start))));
    times.push(("Until", until));
    times.extend(alert.sent.map(|sent| ("Issued", time(sent))));
    AlertCard {
        id: alert.id.clone(),
        title: alert.title.clone(),
        level: level_text(alert.level),
        tint: tint(alert.level),
        what: alert.what.clone(),
        when,
        expanded,
        hidden,
        button: if expanded {
            HIDE_STATEMENT.to_owned()
        } else {
            show_statement(source)
        },
        statement: Statement {
            description_label: source_says(source),
            headline: alert.headline.clone(),
            description: alert.description.clone(),
            instruction: alert.instruction.clone(),
            times,
            area: alert.area.clone(),
            issued_by: alert.sender.as_ref().map(|s| format!("Issued by {s}")),
        },
    }
}

/// The tint of a card of this level.
pub fn tint(level: Level) -> Tint {
    match level {
        Level::Extreme | Level::Severe => Tint::Destructive,
        Level::Moderate => Tint::Warning,
        Level::Minor | Level::Unknown => Tint::Plain,
    }
}

/// The words for a level in the chip of an alert card.
pub fn level_text(level: Level) -> &'static str {
    match level {
        Level::Extreme => "Extreme",
        Level::Severe => "Severe",
        Level::Moderate => "Moderate",
        Level::Minor => "Minor",
        Level::Unknown => "Unknown severity",
    }
}

/// A time of an alert in `zone`, always with its date, such as `Tue Nov 24,
/// 11 PM` or `Tue Nov 24, 23:00`: an alert can span several days or have
/// started days ago, so the clock alone would be ambiguous.
pub fn alert_time(time: Time, zone: &TimeZone, on: Clock) -> String {
    let Some(date) = date_in(time, zone) else {
        // A time this far from the present cannot come from an alert.
        return "--".to_owned();
    };
    format!(
        "{} {} {}, {}",
        WEEKDAYS[date.weekday_from_monday()],
        MONTHS[date.month as usize - 1],
        date.day,
        time_on(time, zone, on),
    )
}

/// A time of day in `zone` on the clock `on`, with its seconds dropped:
/// `6:54 AM` or `06:54`.
pub fn time_on(time: Time, zone: &TimeZone, on: Clock) -> String {
    match on {
        Clock::Twelve => clock(time, zone),
        Clock::TwentyFour => clock_24(time, zone),
    }
}

/// A time on the 24-hour clock in `zone`, the hour and the minute in two
/// digits each: `23:00`, `07:42`.
fn clock_24(time: Time, zone: &TimeZone) -> String {
    let Ok(instant) = Timestamp::from_second(time.unix()) else {
        return "--".to_owned();
    };
    let local = zone.to_datetime(instant);
    format!("{:02}:{:02}", local.hour(), local.minute())
}

/// The rows of the section `Next 24 hours`: the first hours, in time order,
/// that have not ended at `now`. Hours that ended are left out, so that a
/// forecast kept from long ago shows fewer rows rather than stale ones.
fn hourly_rows(model: &Forecast, now: Time, unit: Unit, zone: &TimeZone) -> Vec<HourView> {
    let mut ahead: Vec<&HourlyEntry> = model
        .hourly
        .entries
        .iter()
        .filter(|entry| entry.end > now)
        .collect();
    ahead.sort_by_key(|entry| entry.start);
    ahead.truncate(HOURLY_ROWS);
    ahead
        .into_iter()
        .map(|entry| hour_view(entry, now, unit, zone))
        .collect()
}

/// The texts of one hourly row. The values are the hour's own, not those of
/// the current conditions.
fn hour_view(entry: &HourlyEntry, now: Time, unit: Unit, zone: &TimeZone) -> HourView {
    let time = if entry.start <= now {
        NOW.to_owned()
    } else {
        clock(entry.start, zone)
    };
    HourView {
        time,
        icon: theme_icon(entry.condition, entry.is_day),
        temperature: temperature(entry.temperature_c, unit),
        feels_like: feels_like(entry.feels_like_c, unit),
        wind: wind(
            entry.wind_speed_kmh,
            entry.wind_direction_deg,
            entry.wind_gust_kmh,
            unit,
        ),
        humidity: labelled_percent("Humidity", entry.humidity_pct),
        precipitation: labelled_percent("Precipitation", entry.precip_chance_pct),
        snow: snow(entry.snow_mm, unit),
    }
}

/// The rows of the section `Next 7 days`: the first days, in date order,
/// that have not ended at `now`. As with the hours, a day that ended is
/// left out rather than shown as if it were still ahead.
fn daily_rows(model: &Forecast, now: Time, unit: Unit, zone: &TimeZone) -> Vec<DayView> {
    let mut ahead: Vec<&DailyEntry> = model
        .daily
        .entries
        .iter()
        .filter(|entry| entry.end > now)
        .collect();
    ahead.sort_by_key(|entry| entry.date);
    ahead.truncate(DAILY_ROWS);
    // The place's date of now, not the UTC date: in the evening west of
    // Greenwich the UTC date is already tomorrow's.
    let today = date_in(now, zone);
    ahead
        .into_iter()
        .map(|entry| day_view(entry, today, unit))
        .collect()
}

/// The texts of one daily row. `today` is the place's date of now, when
/// the clock is within the range of dates the zone database can convert.
fn day_view(entry: &DailyEntry, today: Option<Date>, unit: Unit) -> DayView {
    DayView {
        day: day_name(entry.date, today),
        // A day's icon is always the daytime one: the row stands for the
        // whole day, not for the hour that is under way.
        icon: theme_icon(entry.condition, true),
        condition: condition_text(entry.condition).to_owned(),
        high: format!("High {}", temperature(entry.temp_high_c, unit)),
        low: format!("Low {}", temperature(entry.temp_low_c, unit)),
        feels_like: format!(
            "Feels like {} / {}",
            temperature(entry.feels_like_high_c, unit),
            temperature(entry.feels_like_low_c, unit)
        ),
        wind: wind(
            entry.wind_speed_kmh,
            entry.wind_direction_deg,
            entry.wind_gust_kmh,
            unit,
        ),
        humidity: labelled_percent("Humidity", entry.humidity_pct),
        precipitation: labelled_percent("Precipitation", entry.precip_chance_pct),
        snow: snow(entry.snow_mm, unit),
    }
}

/// `Today`, `Tomorrow` or the short weekday name of `date`, counted from
/// the place's date of now.
pub fn day_name(date: Date, today: Option<Date>) -> String {
    match today {
        Some(today) if date == today => TODAY.to_owned(),
        Some(today) if date == today.next_day() => TOMORROW.to_owned(),
        _ => WEEKDAYS[date.weekday_from_monday()].to_owned(),
    }
}

/// The calendar date of `time` in `zone`. A time too far from the present
/// for the zone database has none.
pub fn date_in(time: Time, zone: &TimeZone) -> Option<Date> {
    let instant = Timestamp::from_second(time.unix()).ok()?;
    let date = zone.to_datetime(instant).date();
    Some(Date {
        year: i64::from(date.year()),
        month: date.month().unsigned_abs().into(),
        day: date.day().unsigned_abs().into(),
    })
}

/// The header. The place line prefers the name the user chose, then the
/// town the forecast names, then the bare coordinates. The warning line
/// joins a failed round and data too old into one line, so that the header
/// never grows by more than one line.
fn header(inputs: &Inputs) -> Header {
    let place = place_line(inputs.place_name, inputs.model, inputs.place);
    let warning = inputs.model.and_then(|model| {
        let too_old = view::too_old(model, inputs.now, inputs.refresh_minutes);
        match (inputs.error, too_old) {
            (Some(error), true) => Some(format!("Out of date: {}", view::error_message(error))),
            (Some(error), false) => Some(view::error_message(error)),
            (None, true) => Some(format!(
                "Out of date, updated {}",
                age_words(model.age_seconds(inputs.now))
            )),
            (None, false) => None,
        }
    });
    Header { place, warning }
}

/// The line that names the place, on the forecast page and the settings
/// page: the name the user chose, else the town the forecast names, else
/// the coordinates, else `No place set`.
pub fn place_line(
    place_name: Option<&str>,
    model: Option<&Forecast>,
    place: Option<&str>,
) -> String {
    place_name
        .map(str::to_owned)
        .or_else(|| model.and_then(|m| m.nearby.clone()))
        .or_else(|| place.map(str::to_owned))
        .unwrap_or_else(|| view::NO_PLACE.to_owned())
}

/// The age of the data with the word that follows it: `just now` under a
/// minute, else `12 min ago`, `5 h ago` or `3 d ago`, so that no text
/// reads "just now ago".
pub fn age_words(seconds: i64) -> String {
    if seconds < 60 {
        "just now".to_owned()
    } else {
        format!("{} ago", view::long_age(seconds))
    }
}

/// The card of the current conditions of `model` at the inputs' now.
fn current_view(model: &Forecast, inputs: &Inputs) -> CurrentView {
    let unit = inputs.unit;
    let (high, low) = todays_range(model, inputs);
    let updated = Tile {
        glyph: "clock",
        label: "Updated",
        value: age_words(model.age_seconds(inputs.now)),
        sub: None,
    };
    let Some(current) = model.current.as_ref() else {
        return CurrentView {
            icon: icons::UNKNOWN,
            temperature: temperature(None, unit),
            condition: NO_CURRENT.to_owned(),
            high,
            low,
            tiles: vec![updated],
            source: None,
        };
    };
    let time = time_on(current.time, inputs.zone, inputs.clock);
    let source = match (current.source, &current.station) {
        (Source::Observation, Some(station)) => format!("Measured at {station} at {time}"),
        // A measurement always names its station; without one, the time is
        // still worth showing.
        (Source::Observation, None) => format!("Measured at {time}"),
        (Source::Forecast, _) => format!("From the forecast for {time}"),
    };
    let tile = |glyph, label, value| Tile {
        glyph,
        label,
        value,
        sub: None,
    };
    let wind = Tile {
        sub: current
            .wind_speed_kmh
            .and(current.wind_gust_kmh)
            .map(|gust| format!("gusts {}", wind_text(gust, unit))),
        ..tile(
            "wind",
            "Wind",
            wind_value(current.wind_speed_kmh, current.wind_direction_deg, unit),
        )
    };
    CurrentView {
        // The same file as the panel's at the same moment, so that the
        // popup and the panel never show two skies.
        icon: view::current_file(current, inputs.coordinates, inputs.now),
        temperature: temperature(current.temperature_c, unit),
        // The tooltip's words for the condition, without the moon's phase
        // or the sunrise that the tooltip adds: the icon beside it shows
        // those.
        condition: current.condition.text().to_owned(),
        high,
        low,
        tiles: vec![
            tile(
                "thermometer",
                "Feels like",
                temperature(current.feels_like_c, unit),
            ),
            wind,
            tile("drop", "Humidity", percent_value(current.humidity_pct)),
            tile(
                "umbrella",
                "Precipitation",
                percent_value(current.precip_chance_pct),
            ),
            tile(
                "snowflake",
                "Snow",
                snow_value(current.snow_mm, unit, inputs.decimal_mark),
            ),
            updated,
        ],
        source: Some(source),
    }
}

/// `High <t>` and `Low <t>` of the day of the forecast whose date is today
/// at the place, or neither when the forecast has no such day.
fn todays_range(model: &Forecast, inputs: &Inputs) -> (Option<String>, Option<String>) {
    let today = date_in(inputs.now, inputs.zone);
    let Some(day) = model
        .daily
        .entries
        .iter()
        .find(|day| Some(day.date) == today)
    else {
        return (None, None);
    };
    (
        Some(format!("High {}", degrees(day.temp_high_c, inputs.unit))),
        Some(format!("Low {}", degrees(day.temp_low_c, inputs.unit))),
    )
}

/// A temperature in °C in the user's unit without the unit's letter, for
/// the places where the unit is plain from the large temperature: `22°`,
/// `-3°`, or `--°` when the forecast has none.
pub fn degrees(celsius: Option<f64>, unit: Unit) -> String {
    match celsius {
        Some(celsius) => {
            let text = temperature_text(celsius, unit);
            text.trim_end_matches(['C', 'F']).to_owned()
        }
        None => "--°".to_owned(),
    }
}

/// The value of the wind's tile: the compass point and a space when the
/// direction is known, then the speed, as `NNE 24 mph`; `--` with no
/// speed, since a direction alone says little.
pub fn wind_value(speed_kmh: Option<f64>, direction: Option<f64>, unit: Unit) -> String {
    match (speed_kmh, direction) {
        (None, _) => "--".to_owned(),
        (Some(speed), Some(direction)) => {
            format!("{} {}", compass(direction), wind_text(speed, unit))
        }
        (Some(speed), None) => wind_text(speed, unit),
    }
}

/// A whole percent as a tile shows it, `88%`, or `--` when unknown.
pub fn percent_value(value: Option<f64>) -> String {
    value.map_or_else(|| "--".to_owned(), percent)
}

/// The chance of precipitation in the hours and the days ahead: `90%`, or
/// no text for a chance that rounds to 0 or is unknown, so that a dry row
/// stays calm. Only the tests call it until the rows of the hours and the
/// days ahead show their chance.
#[cfg_attr(not(test), allow(dead_code))]
pub fn chance(value: Option<f64>) -> Option<String> {
    value.map(percent).filter(|text| text != "0%")
}

/// An amount of snow in mm as a tile shows it, in the user's unit with the
/// user's decimal mark: `0.6 in`, `1,5 cm`, or `--` when unknown. No snow
/// is `0.0 in`, so that the tile says that none is expected.
pub fn snow_value(mm: Option<f64>, unit: Unit, mark: DecimalMark) -> String {
    let Some(mm) = mm else {
        return "--".to_owned();
    };
    let text = snow_text(mm, unit);
    match mark {
        DecimalMark::Point => text,
        DecimalMark::Comma => text.replacen('.', ",", 1),
    }
}

/// A temperature in °C in the user's unit, or `--°F` (`--°C`) when the
/// forecast has none.
pub fn temperature(celsius: Option<f64>, unit: Unit) -> String {
    match (celsius, unit) {
        (Some(celsius), unit) => temperature_text(celsius, unit),
        (None, Unit::Celsius) => "--°C".to_owned(),
        (None, Unit::Fahrenheit) => "--°F".to_owned(),
    }
}

/// The feels-like line: `Feels like 33°F`.
pub fn feels_like(celsius: Option<f64>, unit: Unit) -> String {
    format!("Feels like {}", temperature(celsius, unit))
}

/// The wind line: `Wind NNE 5 mph, gusts 7 mph`. The direction and the
/// gust are left out when unknown; without a speed the line is `Wind --`,
/// since a direction or a gust alone says little.
pub fn wind(
    speed_kmh: Option<f64>,
    direction: Option<f64>,
    gust_kmh: Option<f64>,
    unit: Unit,
) -> String {
    let Some(speed) = speed_kmh else {
        return "Wind --".to_owned();
    };
    let mut text = "Wind ".to_owned();
    if let Some(direction) = direction {
        text.push_str(compass(direction));
        text.push(' ');
    }
    text.push_str(&wind_text(speed, unit));
    if let Some(gust) = gust_kmh {
        text.push_str(", gusts ");
        text.push_str(&wind_text(gust, unit));
    }
    text
}

/// The sixteen points of the compass, clockwise from north.
const POINTS: [&str; 16] = [
    "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW",
    "NNW",
];

/// The compass point nearest to a direction in degrees. Each point covers
/// 22.5°, centred on its own direction, so north runs from 348.75° up to
/// but not including 11.25°. Any angle works, negative or past a full turn.
pub fn compass(degrees: f64) -> &'static str {
    let turned = degrees.rem_euclid(360.0);
    let point = ((turned + 11.25) / 22.5).floor() as usize % 16;
    POINTS[point]
}

/// A whole percent, rounded half away from zero: `64%`, and `0%` with no
/// sign for a small negative value.
pub fn percent(value: f64) -> String {
    format!("{}%", whole(value))
}

/// A percent line such as `Humidity 64%`, or `Humidity --` when unknown.
fn labelled_percent(label: &str, value: Option<f64>) -> String {
    match value {
        Some(value) => format!("{label} {}", percent(value)),
        None => format!("{label} --"),
    }
}

/// The snow line: `Snow 0.3 in` or `Snow 0.8 cm`. No snow is written as
/// `0.0`, not left out, so that the line says that none is expected.
pub fn snow(mm: Option<f64>, unit: Unit) -> String {
    match mm {
        Some(mm) => format!("Snow {}", snow_text(mm, unit)),
        None => "Snow --".to_owned(),
    }
}

/// The theme icon of the popup while there is nothing to show, and for a
/// forecast that has no current conditions.
pub const NO_DATA_ICON: &str = "weather-symbolic";

/// The theme icon that the popup shows for a condition by day (`day` true)
/// or by night. The panel draws sundog's own icon files instead; the popup
/// keeps the theme's icons until its new pages replace it. Conditions whose
/// look does not change after dark share one icon for day and night. The
/// theme has icons for the coarser set of conditions only, so each
/// condition shows the icon of the broad condition it refines.
pub fn theme_icon(condition: Condition, day: bool) -> &'static str {
    match condition.broad() {
        BroadCondition::Clear if day => "weather-clear-symbolic",
        BroadCondition::Clear => "weather-clear-night-symbolic",
        BroadCondition::PartlyCloudy if day => "weather-few-clouds-symbolic",
        BroadCondition::PartlyCloudy => "weather-few-clouds-night-symbolic",
        BroadCondition::Cloudy => "weather-overcast-symbolic",
        BroadCondition::Fog => "weather-fog-symbolic",
        BroadCondition::Showers => "weather-showers-scattered-symbolic",
        BroadCondition::Rain => "weather-showers-symbolic",
        // The theme has no icon for graupel, and snow is the nearest.
        BroadCondition::Snow | BroadCondition::Sleet | BroadCondition::Graupel => {
            "weather-snow-symbolic"
        }
        BroadCondition::Thunderstorm => "weather-storm-symbolic",
        BroadCondition::Severe => "weather-severe-alert-symbolic",
        BroadCondition::Unknown => NO_DATA_ICON,
    }
}

/// The words for a condition of the forecast: those of the broad condition
/// it refines, so that the words agree with the theme's icon beside them.
pub fn condition_text(condition: Condition) -> &'static str {
    match condition.broad() {
        BroadCondition::Clear => "Clear",
        BroadCondition::PartlyCloudy => "Partly cloudy",
        BroadCondition::Cloudy => "Cloudy",
        BroadCondition::Fog => "Fog",
        BroadCondition::Showers => "Showers",
        BroadCondition::Rain => "Rain",
        BroadCondition::Snow => "Snow",
        BroadCondition::Sleet => "Sleet",
        BroadCondition::Graupel => "Graupel",
        BroadCondition::Thunderstorm => "Thunderstorm",
        BroadCondition::Severe => "Severe weather",
        BroadCondition::Unknown => "Unknown",
    }
}

/// A time on the 12-hour clock in `zone`: `6 PM` on the hour, `6:10 PM`
/// otherwise, `12 AM` at midnight and `12 PM` at noon.
pub fn clock(time: Time, zone: &TimeZone) -> String {
    // A time this far from the present cannot come from a forecast; the
    // dashes say so instead of a wrong hour.
    let Ok(instant) = Timestamp::from_second(time.unix()) else {
        return "--".to_owned();
    };
    let local = zone.to_datetime(instant);
    let hour = local.hour();
    let half = if hour < 12 { "AM" } else { "PM" };
    let on_clock = match hour % 12 {
        0 => 12,
        other => other,
    };
    match local.minute() {
        0 => format!("{on_clock} {half}"),
        minute => format!("{on_clock}:{minute:02} {half}"),
    }
}

/// The zone database, built into the binary: a lookup reads no file and
/// gives the same answer on every machine.
static ZONES: LazyLock<TimeZoneDatabase> = LazyLock::new(TimeZoneDatabase::bundled);

/// The zone to show the place's times in: the forecast's zone when the
/// database knows it, else the system's zone when the database knows it,
/// else UTC. Both names are passed in, so that the choice depends on
/// nothing else; the applet reads the system's zone once, at start.
pub fn place_zone(model_zone: Option<&str>, system_zone: Option<&str>) -> TimeZone {
    model_zone
        .and_then(known_zone)
        .or_else(|| system_zone.and_then(known_zone))
        .unwrap_or(TimeZone::UTC)
}

/// The zone of this name, when the database has it. The database answers a
/// placeholder zone for the name `Etc/Unknown`, which is no real place.
fn known_zone(name: &str) -> Option<TimeZone> {
    ZONES.get(name).ok().filter(|zone| !zone.is_unknown())
}

/// The name of the system's time zone, as the system is set now: from the
/// `TZ` variable or the zone that `/etc/localtime` names. It reads the
/// environment and the disk, so the applet calls it once, at start.
pub fn system_zone_name() -> Option<String> {
    let zone = TimeZone::try_system().ok()?;
    zone.iana_name().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{sample_model, second_sample_model};
    use crate::testing::{expected, read_tsv, to_json, v02};
    use serde_json::Value;

    /// The model that an expected popup file names, from the same recorded
    /// answers as the expected model files.
    fn model_of(name: &str) -> Forecast {
        match name {
            "denver/model.json" => sample_model(),
            "leadville/model.json" => second_sample_model(),
            "denver/model.json with current null" => Forecast {
                current: None,
                ..sample_model()
            },
            other => panic!("no model for {other}"),
        }
    }

    fn error_of(value: &Value) -> Option<ProviderError> {
        let kind = value.get("kind")?.as_str()?;
        Some(match kind {
            "network" => ProviderError::Network,
            "service" => ProviderError::Service {
                status: value["status"].as_u64().unwrap() as u16,
                wait_seconds: None,
            },
            "not_covered" => ProviderError::NotCovered { wait_seconds: 0 },
            "data" => ProviderError::Data("unreadable".to_owned()),
            other => panic!("unknown error kind {other}"),
        })
    }

    fn time_of(text: &str) -> Time {
        let instant: Timestamp = text.parse().unwrap();
        Time::from_unix(instant.as_second())
    }

    /// The forecast page of one expected popup file, from its inputs.
    fn view_of(case: &str) -> (ForecastView, Value) {
        let file = expected(&format!("expected/popup/{case}.json"));
        let input = &file["input"];
        let model = input["model"].as_str().map(model_of);
        let error = error_of(&input["last_error"]);
        let zone = place_zone(model.as_ref().and_then(|m| m.time_zone.as_deref()), None);
        let inputs = Inputs {
            model: model.as_ref(),
            now: time_of(input["now"].as_str().unwrap()),
            unit: match input["unit"].as_str().unwrap() {
                "celsius" => Unit::Celsius,
                _ => Unit::Fahrenheit,
            },
            refresh_minutes: input["refresh_minutes"].as_u64().unwrap() as u32,
            place_name: input["place_name"].as_str(),
            place: input["place"].as_str(),
            error: error.as_ref(),
            zone: &zone,
            alerts: None,
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: Clock::Twelve,
            decimal_mark: DecimalMark::Point,
            coordinates: None,
            expansions: Expansions::default(),
        };
        (forecast_view(&inputs), file["view"].clone())
    }

    const CASES: [&str; 7] = [
        "denver",
        "leadville",
        "denver-named",
        "denver-no-current",
        "denver-later",
        "denver-later-interval-120",
        "denver-week-later",
    ];

    /// The cases of the expected forecast pages of version 0.2.
    const FORECAST_CASES: [&str; 10] = [
        "denver",
        "leadville",
        "denver-named",
        "denver-later",
        "denver-later-interval-120",
        "denver-no-current",
        "denver-week-later",
        "denver-24h-comma",
        "denver-morning",
        "denver-morning-failed",
    ];

    /// The forecast page of one expected forecast file of version 0.2, in
    /// its revised form, from its inputs, with the expected file.
    fn forecast_of(case: &str) -> (ForecastView, Value) {
        let file = v02::expected(&format!("expected/forecast/{case}.json"));
        let input = &file["input"];
        let model = input["model"].as_str().map(model_of);
        let error = error_of(&input["last_error"]);
        let zone = place_zone(model.as_ref().and_then(|m| m.time_zone.as_deref()), None);
        let inputs = Inputs {
            model: model.as_ref(),
            now: time_of(input["now"].as_str().unwrap()),
            unit: match input["unit"].as_str().unwrap() {
                "celsius" => Unit::Celsius,
                _ => Unit::Fahrenheit,
            },
            refresh_minutes: input["refresh_minutes"].as_u64().unwrap() as u32,
            place_name: input["place_name"].as_str(),
            place: input["place"].as_str(),
            error: error.as_ref(),
            zone: &zone,
            alerts: None,
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: match input["clock"].as_str().unwrap() {
                "24" => Clock::TwentyFour,
                _ => Clock::Twelve,
            },
            decimal_mark: match input["decimal_mark"].as_str().unwrap() {
                "comma" => DecimalMark::Comma,
                _ => DecimalMark::Point,
            },
            coordinates: Some((
                input["latitude"].as_f64().unwrap(),
                input["longitude"].as_f64().unwrap(),
            )),
            expansions: Expansions::default(),
        };
        (forecast_view(&inputs), file["view"].clone())
    }

    /// Each case of the expected forecast pages in both units, by its file
    /// name.
    fn each_forecast_case(cases: &[&str], mut check: impl FnMut(&str, ForecastView, Value)) {
        for case in cases {
            for unit in ["fahrenheit", "celsius"] {
                let name = format!("{case}-{unit}");
                let (view, expected) = forecast_of(&name);
                check(&name, view, expected);
            }
        }
    }

    // For the recorded Denver and Leadville forecasts, a chosen name and a
    // forecast with no current conditions, in both units, the header and
    // the card of the current conditions equal the expected pages of 0.2:
    // the place line takes the chosen name before the town of the
    // forecast, and the tiles hold the values of the current conditions,
    // not those of the hour under way.
    #[test]
    fn the_header_and_the_conditions_card_match_the_expected_forecast() {
        let cases = ["denver", "leadville", "denver-named", "denver-no-current"];
        each_forecast_case(&cases, |name, view, expected| {
            assert_eq!(to_json(&view.header), expected["header"], "{name}");
            assert_eq!(to_json(&view.current), expected["current"], "{name}");
            assert!(view.menu, "{name}");
        });
    }

    // For every case of the expected pages of 0.2 in both units, the
    // header has the place line and the one warning line of the case, or
    // none: none for fresh data, the error alone after a failed round,
    // `Out of date, updated ...` for old data, and `Out of date: <error>`
    // when both hold.
    #[test]
    fn every_header_has_its_place_and_its_warning_or_none() {
        let mut warnings = BTreeSet::new();
        each_forecast_case(&FORECAST_CASES, |name, view, expected| {
            assert_eq!(view.header.place, expected["header"]["place"], "{name}");
            assert_eq!(
                to_json(&view.header.warning),
                expected["header"]["warning"],
                "{name}"
            );
            warnings.insert(view.header.warning.is_some());
        });
        assert_eq!(warnings.len(), 2, "both a warning and none occur");
    }

    // For every case of the expected pages of 0.2 in both units, the card
    // of the current conditions equals the expected one: the icon of the
    // sky of now at the place (a full moon in the evening, the sunrise in
    // the morning, a moon below the horizon a week later), the texts, the
    // high and low of today or none in the evening, the six tiles in order
    // with glyph, label, value and second line, and the source line.
    #[test]
    fn every_conditions_card_matches_the_expected_forecast() {
        each_forecast_case(&FORECAST_CASES, |name, view, expected| {
            assert_eq!(to_json(&view.current), expected["current"], "{name}");
        });
    }

    // For each recorded case in both units, the hourly rows and the note
    // equal the expected file: the hour under way is `Now` and comes first,
    // hours that ended are left out, at most 24 rows are shown, and a
    // forecast from a week ago has no row and the note instead.
    #[test]
    fn hourly_rows_match_the_expected_popup() {
        for case in CASES {
            for unit in ["fahrenheit", "celsius"] {
                let name = format!("{case}-{unit}");
                let (view, expected) = view_of(&name);
                assert_eq!(to_json(&view.hourly), expected["hourly"], "{name}");
                assert_eq!(
                    to_json(&view.hourly_note),
                    expected["hourly_note"],
                    "{name}"
                );
            }
        }
    }

    // Rows come in time order whatever the order of the forecast's entries,
    // and an hour that ends exactly now is over: the next hour is `Now`.
    #[test]
    fn hourly_rows_are_in_time_order_and_drop_an_hour_that_just_ended() {
        let mut model = sample_model();
        let first = model.hourly.entries[0].clone();
        let now = first.end;
        model.hourly.entries.reverse();
        let zone = place_zone(model.time_zone.as_deref(), None);
        let rows = hourly_rows(&model, now, Unit::Celsius, &zone);
        assert_eq!(rows.len(), 24);
        assert_eq!(rows[0].time, "Now");
        assert!(rows[1..].iter().all(|row| row.time != "Now"));
        let mut starts: Vec<Time> = model
            .hourly
            .entries
            .iter()
            .filter(|entry| entry.end > now)
            .map(|entry| entry.start)
            .collect();
        starts.sort();
        let times: Vec<String> = starts[1..24].iter().map(|t| clock(*t, &zone)).collect();
        let shown: Vec<String> = rows[1..].iter().map(|row| row.time.clone()).collect();
        assert_eq!(shown, times);
    }

    // For each recorded case in both units, the daily rows and the note
    // equal the expected file: in the evening at the place the first row is
    // `Tomorrow` although the UTC date is already that day, later rows carry
    // the weekday, at most 7 rows are shown, and a forecast from a week ago
    // has no row and the note instead.
    #[test]
    fn daily_rows_match_the_expected_popup() {
        for case in CASES {
            for unit in ["fahrenheit", "celsius"] {
                let name = format!("{case}-{unit}");
                let (view, expected) = view_of(&name);
                assert_eq!(to_json(&view.daily), expected["daily"], "{name}");
                assert_eq!(to_json(&view.daily_note), expected["daily_note"], "{name}");
            }
        }
    }

    // Rows come in date order whatever the order of the forecast's entries,
    // and a day that ends exactly now is over: the next day becomes the
    // first row, and it is `Today` since now is the start of its date at
    // the place.
    #[test]
    fn daily_rows_are_in_date_order_and_drop_a_day_that_just_ended() {
        let mut model = sample_model();
        let first = model.daily.entries[0].clone();
        let second = model.daily.entries[1].clone();
        let now = first.end;
        model.daily.entries.reverse();
        let zone = place_zone(model.time_zone.as_deref(), None);
        let rows = daily_rows(&model, now, Unit::Fahrenheit, &zone);
        assert_eq!(date_in(now, &zone), Some(second.date));
        let days: Vec<&str> = rows.iter().map(|row| row.day.as_str()).collect();
        assert_eq!(days[..2], ["Today", "Tomorrow"]);
        let mut dates: Vec<Date> = model
            .daily
            .entries
            .iter()
            .filter(|entry| entry.end > now)
            .map(|entry| entry.date)
            .collect();
        dates.sort();
        let later: Vec<String> = dates[2..rows.len()]
            .iter()
            .map(|date| day_name(*date, None))
            .collect();
        assert_eq!(days[2..], later);
    }

    // The day of a row is counted from the place's date, not from the UTC
    // date: at 6 PM in Denver on Monday 23 November 2026 (Tuesday in UTC),
    // the 23rd is Today and the 24th Tomorrow; the 25th is a Wednesday and
    // each later date has its own weekday, across the end of a month and a
    // leap day.
    #[test]
    fn day_names_follow_the_date_of_the_place() {
        let zone = place_zone(Some("America/Denver"), None);
        let evening = time_of("2026-11-24T01:00:00Z");
        let today = date_in(evening, &zone);
        let date = |year, month, day| Date { year, month, day };
        assert_eq!(today, Some(date(2026, 11, 23)));
        assert_eq!(date_in(evening, &TimeZone::UTC), Some(date(2026, 11, 24)));
        assert_eq!(day_name(date(2026, 11, 23), today), "Today");
        assert_eq!(day_name(date(2026, 11, 24), today), "Tomorrow");
        let weekdays = [
            (date(2026, 11, 25), "Wed"),
            (date(2026, 11, 30), "Mon"),
            (date(2026, 12, 1), "Tue"),
            (date(2028, 2, 29), "Tue"),
            (date(2028, 3, 5), "Sun"),
            (date(1970, 1, 1), "Thu"),
            (date(1969, 12, 31), "Wed"),
        ];
        for (day, name) in weekdays {
            assert_eq!(day_name(day, today), name, "{day}");
        }
    }

    /// The forecast page with no forecast, for a place (or none) and the
    /// error of the last round (or none).
    fn without_forecast(place: Option<&str>, error: Option<&ProviderError>) -> ForecastView {
        let zone = TimeZone::UTC;
        forecast_view(&Inputs {
            model: None,
            now: Time::from_unix(1_800_000_000),
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            place_name: None,
            place,
            error,
            zone: &zone,
            alerts: None,
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: Clock::Twelve,
            decimal_mark: DecimalMark::Point,
            coordinates: None,
            expansions: Expansions::default(),
        })
    }

    // With no forecast, the body is one card with one text: no place set
    // asks for one (even after a failed round), a place waiting for its
    // first answer says it waits, and a place whose round failed names the
    // error's kind. The header has its place line and no warning line,
    // there is no card of the conditions, so no tile and no source line,
    // and the menu is there in every case.
    #[test]
    fn with_no_forecast_the_one_card_says_why_above_the_menu() {
        let place = Some("39.74,-104.99");
        let cases = [
            (None, None, "No place set", "Choose a place in the settings"),
            (
                None,
                Some(ProviderError::Network),
                "No place set",
                "Choose a place in the settings",
            ),
            (place, None, "39.74,-104.99", "Waiting for the forecast"),
            (
                place,
                Some(ProviderError::Network),
                "39.74,-104.99",
                "No connection to the weather service",
            ),
            (
                place,
                Some(ProviderError::Service {
                    status: 503,
                    wait_seconds: Some(30),
                }),
                "39.74,-104.99",
                "The weather service did not answer (HTTP 503)",
            ),
            (
                place,
                Some(ProviderError::NotCovered { wait_seconds: 0 }),
                "39.74,-104.99",
                "The weather service has no forecast for this place",
            ),
            (
                place,
                Some(ProviderError::Data("unexpected end of input".to_owned())),
                "39.74,-104.99",
                "The weather service sent an answer that could not be read",
            ),
        ];
        for (place, error, place_line, message) in cases {
            let view = without_forecast(place, error.as_ref());
            assert_eq!(view.message.as_deref(), Some(message), "{error:?}");
            assert_eq!(view.header.place, place_line);
            assert_eq!(view.header.warning, None, "{error:?}");
            assert_eq!(view.current, None);
            assert!(view.hourly.is_empty());
            assert_eq!(view.hourly_note, None);
            assert!(view.daily.is_empty());
            assert!(view.menu, "{error:?}");
            assert!(!view.current_expanded && !view.daily_expanded);
        }
    }

    // A forecast fetched hours or a week ago, with a failed round or none,
    // has the warning line of the expected pages of 0.2 in both units: the
    // error alone while the data is not too old for an interval of 120
    // min, `Out of date: <error>` past the limit of 15 min, and `Out of
    // date, updated 8 d ago` a week later with no error. No other card
    // takes the place of the forecast.
    #[test]
    fn the_warning_of_old_data_and_of_failed_rounds_matches_the_expected_forecast() {
        let cases = [
            "denver-later",
            "denver-later-interval-120",
            "denver-week-later",
        ];
        each_forecast_case(&cases, |name, view, expected| {
            assert_eq!(
                to_json(&view.header.warning),
                expected["header"]["warning"],
                "{name}"
            );
            assert_eq!(view.message, None, "{name}");
            assert!(view.menu, "{name}");
        });
    }

    // Data fresh for two hours after its fetch is not out of date 2.5 hours
    // after the fetch at an interval of 15 min: the hour of grace counts
    // from the end of the freshness, not from the fetch. Past that hour, it
    // is.
    #[test]
    fn out_of_date_counts_from_the_end_of_the_freshness() {
        let mut model = sample_model();
        let fetched = Time::from_unix(1_800_000_000);
        let current = model.current.as_mut().unwrap();
        current.fetched_at = fetched;
        current.fresh_until = fetched.plus(2 * 3600);
        let zone = TimeZone::UTC;
        let at = |seconds: i64| {
            let inputs = Inputs {
                model: Some(&model),
                now: fetched.plus(seconds),
                unit: Unit::Celsius,
                refresh_minutes: 15,
                place_name: None,
                place: Some("39.74,-104.99"),
                error: None,
                zone: &zone,
                alerts: None,
                alert_error: None,
                expanded: &BTreeSet::new(),
                all_alerts: false,
                clock: Clock::Twelve,
                decimal_mark: DecimalMark::Point,
                coordinates: None,
                expansions: Expansions::default(),
            };
            forecast_view(&inputs).header.warning
        };
        assert_eq!(at(150 * 60), None);
        assert_eq!(
            at(181 * 60).as_deref(),
            Some("Out of date, updated 3 h ago")
        );
    }

    // Each age row of the expected texts is the tooltip's state line for
    // data of that age: under a minute it reads `Updated just now`, never
    // "just now ago". The tooltip never says `Out of date`, even for data
    // days old. With no alert the state line is the tooltip's last. Data
    // too old 30 s after its fetch has the warning `Out of date, updated
    // just now`.
    #[test]
    fn age_texts_of_the_tooltip_match_the_expected_texts() {
        let fetched = Time::from_unix(1_800_000_000);
        let mut model = sample_model();
        let current = model.current.as_mut().unwrap();
        current.fetched_at = fetched;
        current.fresh_until = fetched.plus(3600);
        let mut rows = 0;
        for row in read_tsv("expected/popup/texts.tsv") {
            if row["rule"] != "age" {
                continue;
            }
            let age: i64 = row["input"].parse().unwrap();
            let state = view::State {
                model: Some(&model),
                error: None,
                no_place: false,
                unit: Unit::Fahrenheit,
                refresh_minutes: 15,
                alerts: None,
                place: Some((39.74, -104.99)),
                viewed: None,
                alert_mark: Default::default(),
                clock: Clock::Twelve,
                system_zone: None,
            };
            let tooltip = view::panel(&state, fetched.plus(age)).tooltip;
            assert_eq!(tooltip.last(), Some(&row["text"]), "{age}");
            rows += 1;
        }
        assert_eq!(rows, 9);
        let state = view::State {
            model: Some(&model),
            error: None,
            no_place: false,
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            alerts: None,
            place: Some((39.74, -104.99)),
            viewed: None,
            alert_mark: Default::default(),
            clock: Clock::Twelve,
            system_zone: None,
        };
        let tooltip = view::panel(&state, fetched.plus(30)).tooltip;
        assert_eq!(tooltip.first().map(String::as_str), Some("Denver, CO"));
        assert_eq!(tooltip.last().map(String::as_str), Some("Updated just now"));
        let mut old = model.clone();
        let current = old.current.as_mut().unwrap();
        current.fresh_until = fetched.plus(-3 * 3600);
        old.hourly.fresh_until = current.fresh_until;
        old.daily.fresh_until = current.fresh_until;
        let zone = TimeZone::UTC;
        let page = forecast_view(&Inputs {
            model: Some(&old),
            now: fetched.plus(30),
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
            clock: Clock::Twelve,
            decimal_mark: DecimalMark::Point,
            coordinates: None,
            expansions: Expansions::default(),
        });
        assert_eq!(
            page.header.warning.as_deref(),
            Some("Out of date, updated just now")
        );
    }

    // A chosen name comes before the town of the forecast, which comes
    // before the coordinates; with no place at all the line says so, and
    // with no forecast there is no warning line and no card of the
    // conditions.
    #[test]
    fn the_place_line_prefers_the_chosen_name() {
        let model = sample_model();
        let zone = TimeZone::UTC;
        let now = model.now;
        let inputs = Inputs {
            model: Some(&model),
            now,
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            place_name: Some("Home"),
            place: Some("39.74,-104.99"),
            error: None,
            zone: &zone,
            alerts: None,
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: Clock::Twelve,
            decimal_mark: DecimalMark::Point,
            coordinates: None,
            expansions: Expansions::default(),
        };
        assert_eq!(forecast_view(&inputs).header.place, "Home");
        let unnamed = Inputs {
            place_name: None,
            ..inputs
        };
        assert_eq!(forecast_view(&unnamed).header.place, "Denver, CO");
        let no_model = Inputs {
            model: None,
            ..unnamed
        };
        let view = forecast_view(&no_model);
        assert_eq!(view.header.place, "39.74,-104.99");
        assert_eq!(view.header.warning, None);
        assert_eq!(view.current, None);
        let nowhere = Inputs {
            place: None,
            ..no_model
        };
        assert_eq!(forecast_view(&nowhere).header.place, "No place set");
    }

    // The start option opens the forecast page with `popup` and the settings
    // page with `settings`; unset it opens nothing, and any other value is
    // refused with a line that names the variable and the value.
    #[test]
    fn the_start_option_names_a_page_or_is_ignored() {
        use std::ffi::OsStr;
        assert_eq!(start_page(None), Ok(None));
        assert_eq!(
            start_page(Some(OsStr::new("popup"))),
            Ok(Some(Page::Forecast))
        );
        assert_eq!(
            start_page(Some(OsStr::new("settings"))),
            Ok(Some(Page::Settings))
        );
        for other in ["", "Popup", "forecast", "settings "] {
            let line = start_page(Some(OsStr::new(other))).unwrap_err();
            assert!(line.starts_with("SUNDOG_OPEN is neither"), "{line}");
            assert!(line.ends_with(&format!("{other:?}")), "{line}");
        }
    }

    // Each compass and percent row of the expected texts gives its text.
    #[test]
    fn compass_points_and_percents_match_the_expected_texts() {
        let mut rows = 0;
        for row in read_tsv("expected/popup/texts.tsv") {
            let input = &row["input"];
            let got = match row["rule"].as_str() {
                "compass" => compass(input.parse().unwrap()).to_owned(),
                "percent" => percent(input.parse().unwrap()),
                _ => continue,
            };
            assert_eq!(got, row["text"], "{} {input}", row["rule"]);
            rows += 1;
        }
        assert_eq!(rows, 26);
    }

    // The wind line with direction and gusts, with neither, and with no
    // speed; and the line of each unknown value in both units.
    #[test]
    fn wind_lines_and_unknown_values() {
        let f = Unit::Fahrenheit;
        let c = Unit::Celsius;
        let mph = crate::units::mph_to_kmh;
        assert_eq!(
            wind(Some(mph(5.0)), Some(20.0), Some(mph(7.0)), f),
            "Wind NNE 5 mph, gusts 7 mph"
        );
        assert_eq!(wind(Some(11.0), Some(45.0), None, c), "Wind NE 11 km/h");
        assert_eq!(wind(Some(11.0), None, None, c), "Wind 11 km/h");
        assert_eq!(
            wind(Some(11.0), None, Some(20.0), c),
            "Wind 11 km/h, gusts 20 km/h"
        );
        assert_eq!(wind(None, Some(45.0), Some(20.0), f), "Wind --");
        assert_eq!(temperature(None, f), "--°F");
        assert_eq!(temperature(None, c), "--°C");
        assert_eq!(feels_like(None, f), "Feels like --°F");
        assert_eq!(labelled_percent("Humidity", None), "Humidity --");
        assert_eq!(labelled_percent("Precipitation", None), "Precipitation --");
        assert_eq!(snow(None, c), "Snow --");
        assert_eq!(snow(Some(0.0), f), "Snow 0.0 in");
        assert_eq!(snow(Some(0.0), c), "Snow 0.0 cm");
    }

    // Each of the earlier twelve conditions, in their order, gives the
    // English text that the popup shows for it, and no two of them share a
    // text. Every other condition shows the text and the theme's icon, by
    // day and by night, of the earlier condition that its weather code gave,
    // so the popup shows what it showed before the set grew.
    #[test]
    fn each_condition_has_its_words() {
        let twelve = crate::testing::TWELVE_CONDITIONS.map(|n| Condition::from_name(n).unwrap());
        for condition in Condition::ALL {
            let earlier = twelve
                .into_iter()
                .find(|c| c.broad() == condition.broad())
                .unwrap();
            assert_eq!(condition_text(condition), condition_text(earlier));
            for day in [true, false] {
                assert_eq!(theme_icon(condition, day), theme_icon(earlier, day));
            }
        }
        assert_eq!(condition_text(Condition::MostlyClear), "Partly cloudy");
        assert_eq!(
            theme_icon(Condition::MostlyClear, true),
            "weather-few-clouds-symbolic"
        );
        assert_eq!(condition_text(Condition::SnowSleet), "Sleet");
        assert_eq!(condition_text(Condition::Tornado), "Severe weather");
        let words: Vec<&str> = twelve.into_iter().map(condition_text).collect();
        assert_eq!(
            words,
            [
                "Clear",
                "Partly cloudy",
                "Cloudy",
                "Fog",
                "Showers",
                "Rain",
                "Snow",
                "Sleet",
                "Graupel",
                "Thunderstorm",
                "Severe weather",
                "Unknown",
            ]
        );
    }

    // Each clock row gives its text in Denver's zone, and each zone row
    // picks its zone from the two names that the test gives, among them a
    // name that the database does not know. The choice reads no variable
    // and no file: the same rows pass whatever zone the machine is in.
    #[test]
    fn clock_texts_and_the_choice_of_zone_match_the_expected_texts() {
        let mut clocks = 0;
        let mut zones = 0;
        for row in read_tsv("expected/popup/texts.tsv") {
            let input = &row["input"];
            match row["rule"].as_str() {
                "clock America/Denver" => {
                    let zone = place_zone(Some("America/Denver"), None);
                    assert_eq!(clock(time_of(input), &zone), row["text"], "{input}");
                    clocks += 1;
                }
                "zone" => {
                    let (model, system) = input.split_once('|').unwrap();
                    let zone = place_zone(present(model), present(system));
                    assert_eq!(zone.iana_name(), Some(row["text"].as_str()), "{input}");
                    zones += 1;
                }
                _ => {}
            }
        }
        assert_eq!((clocks, zones), (6, 7));
    }

    /// A number of the expected texts, where `null` stands for none.
    fn number(text: &str) -> Option<f64> {
        (text != "null").then(|| text.parse().unwrap())
    }

    // Each row of the expected texts of 0.2 is the text of its value: a
    // time in Denver on the 24-hour clock with two digits of the hour also
    // in the morning, a temperature without its unit in both units, a
    // chance that is no text when it rounds to 0, snow in both units with
    // the point and with the comma, and the age of the tile `Updated`.
    // Each clock row of the texts of 0.1 still holds on the 12-hour clock.
    #[test]
    fn value_texts_and_both_clocks_match_the_expected_texts() {
        let denver = place_zone(Some("America/Denver"), None);
        let mut rules = BTreeSet::new();
        let mut rows = 0;
        for row in v02::read_tsv("expected/forecast/texts.tsv") {
            let (rule, input) = (row["rule"].as_str(), row["input"].as_str());
            let got = match rule.split(' ').collect::<Vec<_>>()[..] {
                ["clock24", "America/Denver"] => {
                    Some(time_on(time_of(input), &denver, Clock::TwentyFour))
                }
                ["degrees", unit] => Some(degrees(number(input), unit_named(unit))),
                ["chance"] => chance(number(input)),
                ["snow", unit, mark] => Some(snow_value(
                    number(input),
                    unit_named(unit),
                    match mark {
                        "comma" => DecimalMark::Comma,
                        _ => DecimalMark::Point,
                    },
                )),
                ["updated"] => Some(age_words(input.parse().unwrap())),
                _ => panic!("unknown rule {rule}"),
            };
            let want = (row["text"] != "null").then(|| row["text"].clone());
            assert_eq!(got, want, "{rule} {input}");
            rules.insert(rule.to_owned());
            rows += 1;
        }
        assert_eq!((rules.len(), rows), (9, 48));
        let mut clocks = 0;
        for row in read_tsv("expected/popup/texts.tsv") {
            if row["rule"] == "clock America/Denver" {
                let at = time_of(&row["input"]);
                assert_eq!(time_on(at, &denver, Clock::Twelve), row["text"]);
                clocks += 1;
            }
        }
        assert_eq!(clocks, 6);
    }

    fn unit_named(name: &str) -> Unit {
        match name {
            "celsius" => Unit::Celsius,
            "fahrenheit" => Unit::Fahrenheit,
            other => panic!("unknown unit {other}"),
        }
    }

    // With the comma as the decimal mark, a page with no forecast and no
    // chosen name shows the place's coordinates with the point, as they
    // are typed and read back, and the snow of the recorded forecast with
    // the comma.
    #[test]
    fn coordinates_keep_the_point_with_the_comma_mark() {
        let model = Forecast {
            nearby: None,
            ..sample_model()
        };
        let zone = place_zone(model.time_zone.as_deref(), None);
        let inputs = Inputs {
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
            clock: Clock::Twelve,
            decimal_mark: DecimalMark::Comma,
            coordinates: Some((39.74, -104.99)),
            expansions: Expansions::default(),
        };
        let page = forecast_view(&inputs);
        assert_eq!(page.header.place, "39.74,-104.99");
        let snow = &page.current.unwrap().tiles[4];
        assert_eq!((snow.label, snow.value.as_str()), ("Snow", "0,0 in"));
        let page = forecast_view(&Inputs {
            model: None,
            ..inputs
        });
        assert_eq!(page.header.place, "39.74,-104.99");
    }

    // For every case of the revised expected pages in both units, the
    // large icon is the file of the sky of now that the panel shows, and
    // the condition is the tooltip's words alone, with no moon phase or
    // sunrise after them. For each of the 37 conditions, by day and at a
    // night with the moon up, the card's words are those of the tooltip's
    // condition line, which may add the phase after a comma.
    #[test]
    fn the_large_icon_and_the_condition_are_those_of_the_panel() {
        each_forecast_case(&FORECAST_CASES, |name, view, expected| {
            let current = view.current.unwrap();
            assert_eq!(current.icon, expected["current"]["icon"], "{name}");
            assert_eq!(
                current.condition, expected["current"]["condition"],
                "{name}"
            );
        });
        let zone = place_zone(Some("America/Denver"), None);
        // Noon and the evening of the recorded forecast, in Denver, with a
        // full moon above the horizon in the evening.
        let base = sample_model();
        for now in [time_of("2026-11-24T19:00:00Z"), base.now] {
            for condition in Condition::ALL {
                let mut model = base.clone();
                model.current.as_mut().unwrap().condition = condition;
                let page = forecast_view(&Inputs {
                    model: Some(&model),
                    now,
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
                    clock: Clock::Twelve,
                    decimal_mark: DecimalMark::Point,
                    coordinates: Some((39.74, -104.99)),
                    expansions: Expansions::default(),
                });
                let words = page.current.unwrap().condition;
                assert_eq!(words, condition.text(), "{condition:?}");
                let state = view::State {
                    model: Some(&model),
                    error: None,
                    no_place: false,
                    unit: Unit::Fahrenheit,
                    refresh_minutes: 15,
                    alerts: None,
                    place: Some((39.74, -104.99)),
                    viewed: None,
                    alert_mark: Default::default(),
                    clock: Clock::Twelve,
                    system_zone: None,
                };
                let tooltip = view::panel(&state, now).tooltip;
                assert!(
                    tooltip
                        .iter()
                        .any(|line| *line == words || line.starts_with(&format!("{words}, "))),
                    "{condition:?}: {tooltip:?}"
                );
            }
        }
    }

    /// A zone name of the expected texts, where `-` stands for none.
    fn present(name: &str) -> Option<&str> {
        (name != "-").then_some(name)
    }

    /// The 21 view cases of the alerts in their 0.2 form, by file name, in
    /// name order.
    fn alert_cases() -> Vec<(String, Value)> {
        let names = crate::testing::overlay_names("expected/alerts/view");
        assert_eq!(names.len(), 21);
        names
            .into_iter()
            .map(|name| {
                let case = v02::expected(&format!("expected/alerts/view/{name}"));
                (name, case)
            })
            .collect()
    }

    /// The clock of a view case, as its input names it.
    fn clock_of(input: &Value) -> Clock {
        match input["clock"].as_str().unwrap() {
            "12" => Clock::Twelve,
            "24" => Clock::TwentyFour,
            other => panic!("unknown clock {other}"),
        }
    }

    /// The forecast page of an alert case, with the forecast `model` or
    /// none, the cards of `expanded` open, and every card shown when
    /// `all_alerts` is set.
    fn alert_page(
        input: &Value,
        model: Option<&Forecast>,
        expanded: &BTreeSet<String>,
        all_alerts: bool,
    ) -> ForecastView {
        let alerts = input["answer"].as_str().map(|file| {
            crate::provider::sample_alerts_v02(file, time_of(input["fetched_at"].as_str().unwrap()))
        });
        let alert_error = error_of(&input["last_error"]);
        let zone = place_zone(input["time_zone"].as_str(), None);
        forecast_view(&Inputs {
            model,
            now: time_of(input["now"].as_str().unwrap()),
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            place_name: None,
            place: input["place"].as_str(),
            error: None,
            zone: &zone,
            alerts: alerts.as_ref(),
            alert_error: alert_error.as_ref(),
            expanded,
            all_alerts,
            clock: clock_of(input),
            decimal_mark: DecimalMark::Point,
            coordinates: None,
            expansions: Expansions::default(),
        })
    }

    // For each alert case, with no forecast and with the Denver forecast,
    // the alert block equals the case field by field: whether it is shown,
    // its cards with every text in order (the line under the title, the
    // time line on the clock of the case, the button and the statement),
    // the line of the hidden cards and the error line. Every card is
    // collapsed, as when the popup opens. The block holds no note and no
    // heading, and with an error and no active alert the error line is
    // alone. The rest of the page is the page of the same inputs without
    // alerts, so the block changes nothing else.
    #[test]
    fn each_alert_case_has_its_alert_block() {
        let denver = sample_model();
        let mut alone = 0;
        for (name, case) in alert_cases() {
            let input = &case["input"];
            for model in [None, Some(&denver)] {
                let page = alert_page(input, model, &BTreeSet::new(), false);
                let got = to_json(&page.alerts);
                let mut out = Vec::new();
                crate::testing::differences(&got, &case["alerts"], "$", &mut out);
                assert!(
                    out.is_empty(),
                    "{name}, forecast {}: {out:?}",
                    model.is_some()
                );
                let fields: Vec<&String> = got.as_object().unwrap().keys().collect();
                assert_eq!(fields, ["shown", "cards", "more", "error"], "{name}");
                if page.alerts.cards.is_empty() && page.alerts.error.is_some() {
                    assert!(page.alerts.shown && page.alerts.more.is_none(), "{name}");
                    alone += 1;
                }

                let without = forecast_view(&Inputs {
                    model,
                    now: time_of(input["now"].as_str().unwrap()),
                    unit: Unit::Fahrenheit,
                    refresh_minutes: 15,
                    place_name: None,
                    place: input["place"].as_str(),
                    error: None,
                    zone: &place_zone(input["time_zone"].as_str(), None),
                    alerts: None,
                    alert_error: None,
                    expanded: &BTreeSet::new(),
                    all_alerts: false,
                    clock: clock_of(input),
                    decimal_mark: DecimalMark::Point,
                    coordinates: None,
                    expansions: Expansions::default(),
                });
                assert_eq!(without.alerts, AlertsView::default(), "{name}");
                assert_eq!(
                    ForecastView {
                        alerts: AlertsView::default(),
                        ..page
                    },
                    without,
                    "{name}"
                );
            }
        }
        // Three cases have an error and no active alert, each with and
        // without a forecast.
        assert_eq!(alone, 6);
    }

    // Each card of each alert case has the tint of the case, and the tint
    // follows the level alone: red for an extreme or severe alert, the
    // warning colour for a moderate one, and none below that. The cases
    // hold all three tints.
    #[test]
    fn each_card_of_each_case_has_the_tint_of_its_level() {
        let mut seen = BTreeSet::new();
        for (name, case) in alert_cases() {
            let page = alert_page(&case["input"], None, &BTreeSet::new(), false);
            let expected = case["alerts"]["cards"].as_array().unwrap();
            assert_eq!(page.alerts.cards.len(), expected.len(), "{name}");
            for (card, want) in page.alerts.cards.iter().zip(expected) {
                assert_eq!(to_json(&card.tint), want["tint"], "{name} {}", card.id);
                let by_level = match card.level {
                    "Extreme" | "Severe" => Tint::Destructive,
                    "Moderate" => Tint::Warning,
                    _ => Tint::Plain,
                };
                assert_eq!(card.tint, by_level, "{name} {}", card.id);
                seen.insert(format!("{:?}", card.tint));
            }
        }
        assert_eq!(seen.len(), 3);
    }

    // Each alert case has the line of the others and the hidden cards of
    // the case: the first two cards shown and every later one hidden behind
    // `and <n> more alerts`, or `and 1 more alert` for one, and no line
    // with two cards or fewer.
    #[test]
    fn each_case_has_its_line_of_the_others_and_its_hidden_cards() {
        let mut with_line = 0;
        for (name, case) in alert_cases() {
            let page = alert_page(&case["input"], None, &BTreeSet::new(), false);
            assert_eq!(to_json(&page.alerts.more), case["alerts"]["more"], "{name}");
            let hidden: Vec<bool> = page.alerts.cards.iter().map(|card| card.hidden).collect();
            let want: Vec<bool> = case["alerts"]["cards"]
                .as_array()
                .unwrap()
                .iter()
                .map(|card| card["hidden"].as_bool().unwrap())
                .collect();
            assert_eq!(hidden, want, "{name}");
            let shown = hidden.iter().filter(|hidden| !**hidden).count();
            assert_eq!(shown, hidden.len().min(CARDS_BEFORE_MORE), "{name}");
            if let Some(more) = &page.alerts.more {
                assert_eq!(*more, more_line(hidden.len() - shown), "{name}");
                with_line += 1;
            }
        }
        assert!(with_line > 0);
        assert_eq!(more_line(1), "and 1 more alert");
        assert_eq!(more_line(3), "and 3 more alerts");
    }

    /// The IDs of the cards of an expected view case, in order.
    fn card_ids(case: &Value) -> Vec<String> {
        case["alerts"]["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| card["id"].as_str().unwrap().to_owned())
            .collect()
    }

    // A card is expanded exactly when its alert's ID is in the set of open
    // cards and the card is not hidden: with the second and the fourth
    // card of the Ocean Shores case open, only the second says so and has
    // the button that hides the statement; the fourth waits hidden behind
    // the line of the others, and an ID of no shown alert opens nothing.
    #[test]
    fn only_shown_cards_in_the_open_set_are_expanded() {
        let case = v02::expected("expected/alerts/view/several.json");
        let ids = card_ids(&case);
        assert_eq!(ids.len(), 5);
        let open = BTreeSet::from([
            ids[1].clone(),
            ids[3].clone(),
            "urn:oid:no-such-alert".to_owned(),
        ]);
        let page = alert_page(&case["input"], None, &open, false);
        let state: Vec<(bool, bool, &str)> = page
            .alerts
            .cards
            .iter()
            .map(|card| (card.expanded, card.hidden, card.button.as_str()))
            .collect();
        let show = case["alerts"]["cards"][0]["button"].as_str().unwrap();
        let shut = (false, false, show);
        let hidden = (false, true, show);
        assert_eq!(
            state,
            [shut, (true, false, HIDE_STATEMENT), hidden, hidden, hidden]
        );
    }

    // A card behind the line of the others is not expanded, even when its
    // id is among the open ones. With the line pressed, every card of the
    // Ocean Shores case is shown in the same order and the line goes. With
    // two active alerts or fewer the line is never shown, and with three it
    // counts one alert.
    #[test]
    fn the_line_of_the_others_hides_every_card_after_the_second() {
        let case = v02::expected("expected/alerts/view/several.json");
        let ids = card_ids(&case);
        let open = BTreeSet::from([ids[3].clone()]);
        let page = alert_page(&case["input"], None, &open, false);
        assert!(page.alerts.cards[3].hidden);
        assert!(!page.alerts.cards[3].expanded);
        let page = alert_page(&case["input"], None, &BTreeSet::new(), true);
        let got: Vec<&str> = page.alerts.cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(got, ids);
        assert!(page.alerts.cards.iter().all(|card| !card.hidden));
        assert_eq!(page.alerts.more, None);

        for (name, case) in alert_cases() {
            let cards = card_ids(&case).len();
            let page = alert_page(&case["input"], None, &BTreeSet::new(), false);
            assert_eq!(page.alerts.more.is_some(), cards > 2, "{name}");
        }
        assert_eq!(more_line(1), "and 1 more alert");
        assert_eq!(more_line(3), "and 3 more alerts");
    }

    // Each row of the rule for the 12-hour clock in the expected texts gives
    // its text in its zone, and each row of the rule for the 24-hour clock
    // its text on that clock, with
    // the weekday, the month and the day, also across midnight and the
    // turn of a year: never the time in UTC.
    #[test]
    fn alert_times_match_the_expected_texts() {
        let mut rows = [0, 0];
        for row in v02::read_tsv("expected/alerts/texts.tsv") {
            let (zone, clock, count) = if let Some(zone) = row["rule"].strip_prefix("when24 ") {
                (zone, Clock::TwentyFour, &mut rows[1])
            } else if let Some(zone) = row["rule"].strip_prefix("when ") {
                (zone, Clock::Twelve, &mut rows[0])
            } else {
                continue;
            };
            let zone = place_zone(Some(zone), None);
            assert_eq!(
                alert_time(time_of(&row["input"]), &zone, clock),
                row["output"],
                "{row:?}"
            );
            *count += 1;
        }
        assert_eq!(rows, [6, 6]);
    }

    // With no forecast the times of the cards are in the system's zone
    // when the database knows it, and in UTC when it does not: the Dallas
    // case with the system in Chicago has the time line of its expected
    // file, and with no system zone the same instants in UTC.
    #[test]
    fn with_no_forecast_the_alert_times_are_in_the_system_zone() {
        let case = v02::expected("expected/alerts/view/one.json");
        let input = &case["input"];
        let alerts = crate::provider::sample_alerts_v02(
            input["answer"].as_str().unwrap(),
            time_of(input["fetched_at"].as_str().unwrap()),
        );
        let when = |system: Option<&str>| {
            let zone = place_zone(None, system);
            let page = forecast_view(&Inputs {
                model: None,
                now: time_of(input["now"].as_str().unwrap()),
                unit: Unit::Fahrenheit,
                refresh_minutes: 15,
                place_name: None,
                place: input["place"].as_str(),
                error: None,
                zone: &zone,
                alerts: Some(&alerts),
                alert_error: None,
                expanded: &BTreeSet::new(),
                all_alerts: false,
                clock: Clock::Twelve,
                decimal_mark: DecimalMark::Point,
                coordinates: None,
                expansions: Expansions::default(),
            });
            page.alerts.cards[0].when.clone()
        };
        assert_eq!(input["time_zone"], "America/Chicago");
        assert_eq!(
            when(Some("America/Chicago")),
            case["alerts"]["cards"][0]["when"].as_str().unwrap()
        );
        assert_eq!(
            when(None),
            "From Wed Nov 25, 5 AM \u{b7} Until Wed Nov 25, 3 PM"
        );
        assert_eq!(when(Some("Etc/Unknown")), when(None));
    }
}
