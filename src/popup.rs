//! What the popup shows, worked out from the forecast without the toolkit.
//!
//! The popup opens from the panel button and has two pages: the forecast
//! page and the settings page. The forecast page is drawn from a plain value,
//! `ForecastView`, which this module computes from memory only: the forecast
//! (when there is one), the clock, the user's settings, the last error, the
//! time zone of the place, and the alerts with the rows the user opened. Keeping it apart from the drawing lets the
//! tests compare every text with the expected files, and keeps the work of
//! drawing small enough that it never makes the panel wait.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::tz::{TimeZone, TimeZoneDatabase};
use serde::Serialize;

use crate::provider::alerts::{Alert, AlertList, Level};
use crate::provider::{
    Condition, Current, DailyEntry, Forecast, HourlyEntry, ProviderError, Source,
};
use crate::time::{Date, Time};
use crate::units::{Unit, snow_text, temperature_text, whole, wind_text};
use crate::view;

/// The headings of the forecast page's body, from top to bottom: the
/// current conditions, the hours ahead and the days ahead.
pub const SECTIONS: [&str; 3] = ["Now", "Next 24 hours", "Next 7 days"];

/// The text in place of the condition when the forecast has no current
/// conditions.
pub const NO_CURRENT: &str = "No current conditions";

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

/// The heading of the alert section, the first section of the body.
pub const ALERTS: &str = "Alerts";

/// The text of the alert section when the alert list holds no alert that
/// is still active.
pub const NO_ACTIVE_ALERTS: &str = "No active alerts";

/// The end line of an alert whose event has no end. The message's expiry is
/// not shown in its place: it says when the service stops sending the
/// message, not when the weather ends.
pub const UNTIL_FURTHER_NOTICE: &str = "Until further notice";

/// The label of an alert row's button while its full text is hidden.
pub const SHOW_TEXT: &str = "Show full text";

/// The label of an alert row's button while its full text is shown.
pub const HIDE_TEXT: &str = "Hide full text";

/// The label of the button that shows the settings page.
pub const SETTINGS: &str = "Settings";

/// The label of the button that goes back to the forecast page.
pub const BACK: &str = "Back";

/// The two pages of the popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Forecast,
    Settings,
}

impl Page {
    /// The page's name in the log line that says the popup is shown.
    pub fn name(self) -> &'static str {
        match self {
            Page::Forecast => "forecast",
            Page::Settings => "settings",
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
    /// The IDs of the alerts whose full text the user has opened while the
    /// popup is open.
    pub expanded: &'a BTreeSet<String>,
}

/// The forecast page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForecastView {
    pub header: Header,
    /// The alert section, which comes before the rest of the body whether
    /// there is a forecast or not.
    pub alerts: AlertsView,
    /// The headings of the body in order. They are shown only with a
    /// forecast; without one the body says why there is none.
    pub sections: Vec<&'static str>,
    /// The current conditions, with a forecast.
    pub current: Option<CurrentView>,
    /// The hours ahead, the hour under way first.
    pub hourly: Vec<HourView>,
    /// With a forecast that has no hour left ahead, the note that says so.
    pub hourly_note: Option<&'static str>,
    /// The days ahead, the earliest first.
    pub daily: Vec<DayView>,
    /// With a forecast that has no day left ahead, the note that says so.
    pub daily_note: Option<&'static str>,
    /// Without a forecast, the one text of the body: why there is none.
    pub message: Option<String>,
    /// Whether the bottom row has the button to the settings page. Every
    /// forecast page has it, so that a user with no place set, or whose
    /// forecast fails, can always reach the place to fix it.
    pub settings_button: bool,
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

/// The top of the forecast page: which place, and how current the data is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Header {
    pub place: String,
    /// With a forecast: its age, and the error of the last round when that
    /// round failed. Without one: nothing.
    pub status: Vec<String>,
}

/// The texts of the current conditions. A forecast with no current
/// conditions shows only an icon, an unknown temperature and a note, and
/// leaves every other line out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CurrentView {
    pub icon: &'static str,
    pub temperature: String,
    pub condition: String,
    pub feels_like: Option<String>,
    pub wind: Option<String>,
    pub humidity: Option<String>,
    pub precipitation: Option<String>,
    pub snow: Option<String>,
    /// Where the values come from: a station's measurement or the forecast
    /// of the hour, with its time.
    pub source: Option<String>,
}

/// The alert section of the forecast page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AlertsView {
    /// Whether the section is shown: with a place, once an alert answer has
    /// been read for it or an alert request has failed. Before that nothing
    /// is known of the alerts, and the body is as it is without them.
    pub shown: bool,
    /// The active alerts, the most serious first.
    pub rows: Vec<AlertRow>,
    /// With an alert list that holds no active alert, the text that says so.
    pub note: Option<&'static str>,
    /// After a failed alert request, the line that says why, under the rows
    /// of the alert list kept from before.
    pub error: Option<String>,
}

/// One active alert, its texts from top to bottom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AlertRow {
    /// The service's ID of the alert, which keeps a row open or closed
    /// across new alert lists.
    pub id: String,
    pub title: String,
    pub level: &'static str,
    /// `From <time>`, when the alert gives its start.
    pub start: Option<String>,
    /// `Until <time>`, or `Until further notice` when the event has no end.
    pub end: String,
    /// The paragraphs of the full text, shown when the row is expanded.
    pub text: Vec<String>,
    pub expanded: bool,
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
                sections: SECTIONS.to_vec(),
                current: Some(current_view(
                    model.current.as_ref(),
                    inputs.unit,
                    inputs.zone,
                )),
                hourly_note: hourly.is_empty().then_some(NO_HOURLY),
                hourly,
                daily_note: daily.is_empty().then_some(NO_DAILY),
                daily,
                message: None,
                settings_button: true,
            }
        }
        None => ForecastView {
            header,
            alerts,
            sections: Vec::new(),
            current: None,
            hourly: Vec::new(),
            hourly_note: None,
            daily: Vec::new(),
            daily_note: None,
            message: Some(no_forecast_message(inputs)),
            settings_button: true,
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

/// The alert section: the rows of the alerts active at `now`, or the note
/// that none is, and then the line of a failed alert request. After an
/// error with no alert list to fall back on, the section is that line
/// alone: with nothing known of the alerts, saying there are none would be
/// wrong.
fn alerts_view(inputs: &Inputs) -> AlertsView {
    if inputs.place.is_none() || (inputs.alerts.is_none() && inputs.alert_error.is_none()) {
        return AlertsView::default();
    }
    let rows: Vec<AlertRow> = inputs.alerts.map_or(Vec::new(), |list| {
        list.active(inputs.now)
            .into_iter()
            .map(|alert| alert_row(alert, inputs.zone, inputs.expanded))
            .collect()
    });
    let note = (inputs.alerts.is_some() && rows.is_empty()).then_some(NO_ACTIVE_ALERTS);
    AlertsView {
        shown: true,
        rows,
        note,
        error: inputs.alert_error.map(alert_error_line),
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

fn alert_row(alert: &Alert, zone: &TimeZone, expanded: &BTreeSet<String>) -> AlertRow {
    AlertRow {
        id: alert.id.clone(),
        title: alert.title.clone(),
        level: level_text(alert.level),
        start: alert
            .start
            .map(|start| format!("From {}", alert_time(start, zone))),
        end: alert.end.map_or_else(
            || UNTIL_FURTHER_NOTICE.to_owned(),
            |end| format!("Until {}", alert_time(end, zone)),
        ),
        text: full_text(alert),
        expanded: expanded.contains(&alert.id),
    }
}

/// The label of an alert row's button: what a press on it will do.
pub fn toggle_label(row: &AlertRow) -> &'static str {
    if row.expanded { HIDE_TEXT } else { SHOW_TEXT }
}

/// The words for a level on an alert row.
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
/// 11 PM`: an alert can span several days or have started days ago, so the
/// clock alone would be ambiguous.
pub fn alert_time(time: Time, zone: &TimeZone) -> String {
    match date_in(time, zone) {
        Some(date) => format!(
            "{} {} {}, {}",
            WEEKDAYS[date.weekday_from_monday()],
            MONTHS[date.month as usize - 1],
            date.day,
            clock(time, zone)
        ),
        // A time this far from the present cannot come from an alert.
        None => "--".to_owned(),
    }
}

/// The paragraphs of an alert's full text, each one only when the alert has
/// it: the headline, the description, the instructions, the area and the
/// sender.
pub fn full_text(alert: &Alert) -> Vec<String> {
    let mut text = Vec::with_capacity(4 + alert.description.len() + alert.instruction.len());
    text.extend(alert.headline.iter().cloned());
    text.extend(alert.description.iter().cloned());
    text.extend(alert.instruction.iter().cloned());
    text.extend(alert.area.iter().map(|area| format!("Area: {area}")));
    text.extend(
        alert
            .sender
            .iter()
            .map(|sender| format!("Issued by {sender}")),
    );
    text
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
/// town the forecast names, then the bare coordinates.
fn header(inputs: &Inputs) -> Header {
    let place = place_line(inputs.place_name, inputs.model, inputs.place);
    let mut status = Vec::with_capacity(2);
    if let Some(model) = inputs.model {
        status.push(updated_line(
            model.age_seconds(inputs.now),
            view::too_old(model, inputs.now, inputs.refresh_minutes),
        ));
        if let Some(error) = inputs.error {
            status.push(view::error_message(error));
        }
    }
    Header { place, status }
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

/// The first status line: `Updated 12 min ago`, or `Out of date, updated 12
/// min ago` when the data is too old by the panel's rule.
pub fn updated_line(age_seconds: i64, too_old: bool) -> String {
    if too_old {
        format!("Out of date, updated {}", age_words(age_seconds))
    } else {
        format!("Updated {}", age_words(age_seconds))
    }
}

/// The age after the word "updated": `just now` under a minute, else
/// `12 min ago`, `5 h ago` or `3 d ago`, so that the line never reads
/// "just now ago".
fn age_words(seconds: i64) -> String {
    if seconds < 60 {
        "just now".to_owned()
    } else {
        format!("{} ago", view::long_age(seconds))
    }
}

/// The current conditions as the section `Now` shows them.
fn current_view(current: Option<&Current>, unit: Unit, zone: &TimeZone) -> CurrentView {
    let Some(current) = current else {
        return CurrentView {
            icon: NO_DATA_ICON,
            temperature: temperature(None, unit),
            condition: NO_CURRENT.to_owned(),
            feels_like: None,
            wind: None,
            humidity: None,
            precipitation: None,
            snow: None,
            source: None,
        };
    };
    let time = clock(current.time, zone);
    let source = match (current.source, &current.station) {
        (Source::Observation, Some(station)) => format!("Measured at {station} at {time}"),
        // A measurement always names its station; without one, the time is
        // still worth showing.
        (Source::Observation, None) => format!("Measured at {time}"),
        (Source::Forecast, _) => format!("From the forecast for {time}"),
    };
    CurrentView {
        icon: theme_icon(current.condition, current.is_day),
        temperature: temperature(current.temperature_c, unit),
        condition: condition_text(current.condition).to_owned(),
        feels_like: Some(feels_like(current.feels_like_c, unit)),
        wind: Some(wind(
            current.wind_speed_kmh,
            current.wind_direction_deg,
            current.wind_gust_kmh,
            unit,
        )),
        humidity: Some(labelled_percent("Humidity", current.humidity_pct)),
        precipitation: Some(labelled_percent("Precipitation", current.precip_chance_pct)),
        snow: Some(snow(current.snow_mm, unit)),
        source: Some(source),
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
/// look does not change after dark share one icon for day and night.
pub fn theme_icon(condition: Condition, day: bool) -> &'static str {
    match condition {
        Condition::Clear if day => "weather-clear-symbolic",
        Condition::Clear => "weather-clear-night-symbolic",
        Condition::PartlyCloudy if day => "weather-few-clouds-symbolic",
        Condition::PartlyCloudy => "weather-few-clouds-night-symbolic",
        Condition::Cloudy => "weather-overcast-symbolic",
        Condition::Fog => "weather-fog-symbolic",
        Condition::Showers => "weather-showers-scattered-symbolic",
        Condition::Rain => "weather-showers-symbolic",
        // The theme has no icon for graupel, and snow is the nearest.
        Condition::Snow | Condition::Sleet | Condition::Graupel => "weather-snow-symbolic",
        Condition::Thunderstorm => "weather-storm-symbolic",
        Condition::Severe => "weather-severe-alert-symbolic",
        Condition::Unknown => NO_DATA_ICON,
    }
}

/// The words for a condition of the forecast.
pub fn condition_text(condition: Condition) -> &'static str {
    match condition {
        Condition::Clear => "Clear",
        Condition::PartlyCloudy => "Partly cloudy",
        Condition::Cloudy => "Cloudy",
        Condition::Fog => "Fog",
        Condition::Showers => "Showers",
        Condition::Rain => "Rain",
        Condition::Snow => "Snow",
        Condition::Sleet => "Sleet",
        Condition::Graupel => "Graupel",
        Condition::Thunderstorm => "Thunderstorm",
        Condition::Severe => "Severe weather",
        Condition::Unknown => "Unknown",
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
    use crate::testing::{expected, read_tsv, to_json};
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

    // For each recorded case in both units, the header and the current
    // conditions of the forecast page equal the expected file text for
    // text, with `null` for each line that a forecast with no current
    // conditions leaves out; and the body has its three headings in order.
    #[test]
    fn header_and_current_conditions_match_the_expected_popup() {
        for case in CASES {
            for unit in ["fahrenheit", "celsius"] {
                let name = format!("{case}-{unit}");
                let (view, expected) = view_of(&name);
                assert_eq!(to_json(&view.header), expected["header"], "{name}");
                assert_eq!(to_json(&view.current), expected["current"], "{name}");
                assert_eq!(view.sections, ["Now", "Next 24 hours", "Next 7 days"]);
            }
        }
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
        })
    }

    // With no forecast, the body is one text: no place set asks for one
    // (even after a failed round), a place waiting for its first answer
    // says it waits, and a place whose round failed names the error's
    // kind. The header has its place line and no status line, no section
    // is shown, and the button to the settings is there in every case.
    #[test]
    fn with_no_forecast_the_body_says_why_beside_the_settings_button() {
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
            assert!(view.header.status.is_empty(), "{error:?}");
            assert!(view.sections.is_empty());
            assert_eq!(view.current, None);
            assert!(view.hourly.is_empty());
            assert_eq!(view.hourly_note, None);
            assert!(view.settings_button);
        }
    }

    // A forecast fetched hours or a week ago, with a failed round or none,
    // keeps its header of the expected files: the age, `Out of date` once
    // past the limit of the interval, and the error's line.
    #[test]
    fn the_header_of_old_data_and_of_failed_rounds_matches_the_expected_popup() {
        for case in [
            "denver-later",
            "denver-later-interval-120",
            "denver-week-later",
        ] {
            for unit in ["fahrenheit", "celsius"] {
                let name = format!("{case}-{unit}");
                let (view, expected) = view_of(&name);
                assert_eq!(to_json(&view.header), expected["header"], "{name}");
                assert_eq!(view.message, None, "{name}");
                assert!(view.settings_button, "{name}");
            }
        }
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
            };
            forecast_view(&inputs).header.status
        };
        assert_eq!(at(150 * 60), ["Updated 2 h ago"]);
        assert_eq!(at(181 * 60), ["Out of date, updated 3 h ago"]);
    }

    // Each age row of the expected texts is the popup's status line, and
    // the tooltip's state line, for data of that age: under a minute both
    // read `Updated just now`, never "just now ago". The tooltip never says
    // `Out of date`, even for data days old.
    #[test]
    fn age_texts_of_the_popup_and_the_tooltip_match_the_expected_texts() {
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
            assert_eq!(updated_line(age, false), row["text"], "{age}");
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
        };
        let tooltip = view::panel(&state, fetched.plus(30)).tooltip;
        assert_eq!(tooltip, ["Denver, CO", "Updated just now"]);
        assert_eq!(updated_line(30, true), "Out of date, updated just now");
    }

    // A chosen name comes before the town of the forecast, which comes
    // before the coordinates; with no place at all the line says so, and
    // with no forecast there is no status line and no heading.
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
        assert!(view.header.status.is_empty());
        assert!(view.sections.is_empty());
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

    // Every condition of the forecast, taken in the order of
    // `Condition::ALL`, gives the English text that the popup shows for
    // it, and no two conditions share a text.
    #[test]
    fn each_condition_has_its_words() {
        let words: Vec<&str> = Condition::ALL.into_iter().map(condition_text).collect();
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

    /// A zone name of the expected texts, where `-` stands for none.
    fn present(name: &str) -> Option<&str> {
        (name != "-").then_some(name)
    }

    /// The expected alert view cases, by file name, in name order.
    fn alert_cases() -> Vec<(String, Value)> {
        let mut names: Vec<String> =
            std::fs::read_dir(crate::testing::data("expected/alerts/view"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
        names.sort();
        assert_eq!(names.len(), 17);
        names
            .into_iter()
            .map(|name| {
                let case = expected(&format!("expected/alerts/view/{name}"));
                (name, case)
            })
            .collect()
    }

    /// The forecast page of an alert case, with the forecast `model` or
    /// none, and the alert rows of `expanded` open.
    fn alert_page(
        input: &Value,
        model: Option<&Forecast>,
        expanded: &BTreeSet<String>,
    ) -> ForecastView {
        let alerts = input["answer"].as_str().map(|file| {
            crate::provider::sample_alerts(file, time_of(input["fetched_at"].as_str().unwrap()))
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
        })
    }

    // For each alert case, with no forecast and with the Denver forecast,
    // the alert section equals the case field by field: whether it is
    // shown, its rows with every text in order, the note and the error
    // line. Every row is closed, as when the popup opens. The rest of the
    // page is the page of the same inputs without alerts, so the section
    // changes nothing else.
    #[test]
    fn each_alert_case_has_its_alert_section() {
        let denver = sample_model();
        for (name, case) in alert_cases() {
            let input = &case["input"];
            for model in [None, Some(&denver)] {
                let page = alert_page(input, model, &BTreeSet::new());
                let got = to_json(&page.alerts);
                let mut out = Vec::new();
                crate::testing::differences(&got, &case["alerts"], "$", &mut out);
                assert!(
                    out.is_empty(),
                    "{name}, forecast {}: {out:?}",
                    model.is_some()
                );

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
    }

    // A row is open exactly when its alert's ID is in the set of open
    // rows: with the second row of the Ocean Shores case open, only that
    // row says so, and an ID of no shown alert opens nothing.
    #[test]
    fn only_the_rows_in_the_open_set_are_expanded() {
        let case = expected("expected/alerts/view/several.json");
        let ids: Vec<String> = case["alerts"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_owned())
            .collect();
        assert!(ids.len() >= 2);
        let open = BTreeSet::from([ids[1].clone(), "urn:oid:no-such-alert".to_owned()]);
        let page = alert_page(&case["input"], None, &open);
        let expanded: Vec<bool> = page.alerts.rows.iter().map(|row| row.expanded).collect();
        let mut want = vec![false; ids.len()];
        want[1] = true;
        assert_eq!(expanded, want);
    }

    // Each `when` row of the expected texts gives its text in its zone,
    // with the weekday, the month and the day, also across midnight and
    // the turn of a year: never the time in UTC.
    #[test]
    fn alert_times_match_the_expected_texts() {
        let mut rows = 0;
        for row in read_tsv("expected/alerts/texts.tsv") {
            let Some(zone) = row["rule"].strip_prefix("when ") else {
                continue;
            };
            let zone = place_zone(Some(zone), None);
            assert_eq!(
                alert_time(time_of(&row["input"]), &zone),
                row["output"],
                "{row:?}"
            );
            rows += 1;
        }
        assert_eq!(rows, 6);
    }
}
