//! What the popup shows, worked out from the forecast without the toolkit.
//!
//! The popup opens from the panel button and has two pages: the forecast
//! page and the settings page. The forecast page is drawn from a plain value,
//! `ForecastView`, which this module computes from memory only: the forecast
//! (when there is one), the clock, the user's settings, the last error and
//! the time zone of the place. Keeping it apart from the drawing lets the
//! tests compare every text with the expected files, and keeps the work of
//! drawing small enough that it never makes the panel wait.

use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::tz::{TimeZone, TimeZoneDatabase};
use serde::Serialize;

use crate::provider::{Condition, Current, Forecast, ProviderError, Source};
use crate::time::Time;
use crate::units::{Unit, snow_text, temperature_text, whole, wind_text};
use crate::view;

/// The headings of the forecast page's body, from top to bottom: the
/// current conditions, the hours ahead and the days ahead.
pub const SECTIONS: [&str; 3] = ["Now", "Next 24 hours", "Next 7 days"];

/// The text in place of the condition when the forecast has no current
/// conditions.
pub const NO_CURRENT: &str = "No current conditions";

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
}

/// The forecast page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForecastView {
    pub header: Header,
    /// The headings of the body in order. They are shown only with a
    /// forecast; without one the body says why there is none.
    pub sections: Vec<&'static str>,
    /// The current conditions, with a forecast.
    pub current: Option<CurrentView>,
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

/// The forecast page for these inputs.
pub fn forecast_view(inputs: &Inputs) -> ForecastView {
    let header = header(inputs);
    match inputs.model {
        Some(model) => ForecastView {
            header,
            sections: SECTIONS.to_vec(),
            current: Some(current_view(
                model.current.as_ref(),
                inputs.unit,
                inputs.zone,
            )),
        },
        None => ForecastView {
            header,
            sections: Vec::new(),
            current: None,
        },
    }
}

/// The header. The place line prefers the name the user chose, then the
/// town the forecast names, then the bare coordinates.
fn header(inputs: &Inputs) -> Header {
    let place = inputs
        .place_name
        .map(str::to_owned)
        .or_else(|| inputs.model.and_then(|m| m.nearby.clone()))
        .or_else(|| inputs.place.map(str::to_owned))
        .unwrap_or_else(|| view::NO_PLACE.to_owned());
    let mut status = Vec::with_capacity(2);
    if let Some(model) = inputs.model {
        let age = model.age_seconds(inputs.now);
        if view::too_old(model, inputs.now, inputs.refresh_minutes) {
            status.push(format!("Out of date, updated {}", age_words(age)));
        } else {
            status.push(format!("Updated {}", age_words(age)));
        }
        if let Some(error) = inputs.error {
            status.push(view::error_message(error));
        }
    }
    Header { place, status }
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
            icon: view::NO_DATA_ICON,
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
        icon: view::icon(current),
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

    // Each condition has its words.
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
}
