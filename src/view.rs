//! What the panel button shows: one of sundog's weather icons, a short text
//! beside it, a mark while a weather alert is active, and a tooltip, all
//! worked out from the forecast, the alerts, the place and the state of
//! their refresh.
//!
//! This is kept apart from the drawing so that every text can be tested
//! without a window, and so that the view reads only the provider-neutral
//! model: the condition, the temperature and the times, and each alert's
//! title and level. Whether the sun is up comes from the place and the
//! clock, not from the model, so that the icon follows sunrise and sunset
//! between two rounds.

use crate::icons;
use crate::provider::alerts::{Alert, Level};
use crate::provider::{AlertList, Current, Forecast, ProviderError};
use crate::schedule;
use crate::sky;
use crate::time::Time;
use crate::units::{Unit, temperature_text};

/// The icon of the theme when a round has failed and there is no earlier
/// forecast to show instead. It is the only theme icon the panel uses for
/// the weather part, because it tells of a problem, not of the weather.
pub const ERROR_ICON: &str = "dialog-warning-symbolic";

/// The icon of the mark that tells of an active weather alert. It is the
/// same warning icon as the one for a failed round with no forecast; the
/// two stand in different places on the button, so with no forecast and
/// an active alert the button shows it twice, each with its own meaning.
pub const ALERT_ICON: &str = "dialog-warning-symbolic";

/// The tooltip before the first forecast arrives.
pub const WAITING: &str = "Waiting for the forecast";

/// The tooltip while no place is configured, so that no request is made.
pub const NO_PLACE: &str = "No place set";

/// Data stays unmarked for at least this long past the moment it stopped
/// being fresh, so that one late round does not mark it.
const MIN_GRACE_SECONDS: i64 = 3600;

/// What the view needs from the refresh.
#[derive(Clone, Copy, Debug)]
pub struct State<'a> {
    /// The forecast to show, when there is one for the configured place.
    pub model: Option<&'a Forecast>,
    /// The error of the last round, when it failed.
    pub error: Option<&'a ProviderError>,
    /// Whether the settings have been read and hold no usable place.
    pub no_place: bool,
    pub unit: Unit,
    /// The configured refresh interval, before it is held to its bounds.
    pub refresh_minutes: u32,
    /// The latitude and longitude of the configured place, in degrees, as
    /// the settings hold them, for where the sun and the moon stand there.
    pub place: Option<(f64, f64)>,
    /// The alerts of the configured place, ended or not, once an alert
    /// answer has been read for it. Which of them are active is worked out
    /// at each view, so that an alert leaves the panel when it ends even
    /// though no new answer came.
    pub alerts: Option<&'a AlertList>,
}

/// The weather icon of the panel button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// One of sundog's own icon files, by its name, drawn in its colours.
    File(&'static str),
    /// The name of a symbolic icon of the theme, drawn in the panel's
    /// colour for content.
    Theme(&'static str),
}

impl Icon {
    /// The icon as the log writes it: the file's name, or the theme
    /// icon's name with where it comes from.
    pub fn describe(self) -> String {
        match self {
            Icon::File(name) => format!("{name}, built in"),
            Icon::Theme(name) => format!("{name}, from the theme"),
        }
    }
}

/// The content of the panel button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub icon: Icon,
    /// The text beside the icon: the temperature, and the age of the data
    /// when it is too old.
    pub text: String,
    /// The second icon, drawn between the weather icon and the text while
    /// at least one alert is active; none otherwise.
    pub mark: Option<Mark>,
    /// The tooltip, one line each: the name of a town near the place when
    /// the forecast gives one, then what state the data is in, then the
    /// alerts while any is active.
    pub tooltip: Vec<String>,
}

/// The mark of the active alerts: an icon of the theme, coloured by the
/// most serious of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The name of a symbolic icon of the theme.
    pub icon: &'static str,
    /// The highest level among the active alerts.
    pub level: Level,
    pub color: MarkColor,
}

/// Which colour of the theme the mark is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkColor {
    /// The theme's colour for danger, for an extreme or severe alert.
    Destructive,
    /// The theme's warning colour, for a moderate alert.
    Warning,
    /// The colour of the panel's other icons, for a minor alert or one of
    /// no known level, so that it does not look more urgent than it is.
    Default,
}

impl MarkColor {
    /// The name of the colour, for the log.
    pub fn name(self) -> &'static str {
        match self {
            MarkColor::Destructive => "destructive",
            MarkColor::Warning => "warning",
            MarkColor::Default => "default",
        }
    }
}

/// The content of the panel button at `now`. The alerts add to what the
/// forecast part shows and change none of it, in every state of the panel:
/// the weather icon and the text stay as they are.
pub fn panel(state: &State, now: Time) -> Panel {
    let mut shown = forecast_panel(state, now);
    let active = state.alerts.map_or_else(Vec::new, |list| list.active(now));
    if let Some(first) = active.first() {
        shown.mark = Some(mark(first.level));
        shown.tooltip.push(alert_line(first, active.len() - 1));
    }
    shown
}

/// The mark for alerts whose highest level is `level`. Only the levels that
/// call for action get a colour of their own.
pub fn mark(level: Level) -> Mark {
    let color = match level {
        Level::Extreme | Level::Severe => MarkColor::Destructive,
        Level::Moderate => MarkColor::Warning,
        Level::Minor | Level::Unknown => MarkColor::Default,
    };
    Mark {
        icon: ALERT_ICON,
        level,
        color,
    }
}

/// The tooltip line of the alerts: the title of the one shown first, and
/// how many more are active, `Coastal Flood Warning and 4 more`.
fn alert_line(first: &Alert, more: usize) -> String {
    if more == 0 {
        first.title.clone()
    } else {
        format!("{} and {more} more", first.title)
    }
}

/// What the panel shows of the forecast and its refresh, with no mark and
/// no alert line.
fn forecast_panel(state: &State, now: Time) -> Panel {
    let unknown = no_temperature(state.unit);
    if state.no_place {
        return Panel {
            icon: Icon::File(icons::UNKNOWN),
            text: unknown,
            mark: None,
            tooltip: vec![NO_PLACE.to_owned()],
        };
    }
    let Some(model) = state.model else {
        return match state.error {
            Some(error) => Panel {
                icon: Icon::Theme(ERROR_ICON),
                text: unknown,
                mark: None,
                tooltip: vec![error_message(error)],
            },
            None => Panel {
                icon: Icon::File(icons::UNKNOWN),
                text: unknown,
                mark: None,
                tooltip: vec![WAITING.to_owned()],
            },
        };
    };

    // A failed round leaves the last forecast in place: its temperature,
    // icon and age are still shown, and only the tooltip tells of the error.
    let age = model.age_seconds(now);
    let current = model.current.as_ref();
    let mut text = current
        .and_then(|c| c.temperature_c)
        .map_or(unknown, |celsius| temperature_text(celsius, state.unit));
    if too_old(model, now, state.refresh_minutes) {
        text = format!("{text} \u{b7} {}", short_age(age));
    }
    let mut tooltip = Vec::with_capacity(3);
    if let Some(nearby) = &model.nearby {
        tooltip.push(nearby.clone());
    }
    tooltip.push(match state.error {
        Some(error) => error_message(error),
        None if age < 60 => "Updated just now".to_owned(),
        None => format!("Updated {} ago", long_age(age)),
    });
    Panel {
        icon: Icon::File(current_icon(current, state.place, now)),
        text,
        mark: None,
        tooltip,
    }
}

/// The icon file of the current conditions at `now`, by their condition,
/// where the sun stands at the place and the phase of the moon seen there.
/// It is worked out at each view rather than kept, so that it changes at
/// sunrise and sunset with no new round. With no current conditions it is
/// the file for nothing to show.
pub fn current_icon(
    current: Option<&Current>,
    place: Option<(f64, f64)>,
    now: Time,
) -> &'static str {
    let Some(current) = current else {
        return icons::UNKNOWN;
    };
    match place {
        Some((latitude, longitude)) => icons::current(
            current.condition,
            sky::time_of_day(now, latitude, longitude),
            sky::phase_seen(now, latitude),
        ),
        // A forecast is only ever shown for a configured place, so this is
        // not reached; without coordinates the day or night of the data is
        // the best there is.
        None => icons::entry(current.condition, current.is_day),
    }
}

/// The temperature text when there is no temperature: `--°C` or `--°F`.
fn no_temperature(unit: Unit) -> String {
    match unit {
        Unit::Celsius => "--°C".to_owned(),
        Unit::Fahrenheit => "--°F".to_owned(),
    }
}

/// Whether the data is old enough to be marked on the panel: later than the
/// end of its freshness plus an hour, or plus two refresh intervals when
/// that is longer. The limit counts from the end of the freshness, not from
/// the fetch, because an answer that the service keeps fresh for a long
/// time is rightly not asked again, and must not be marked while every
/// round succeeds.
pub fn too_old(model: &Forecast, now: Time, refresh_minutes: u32) -> bool {
    let interval = schedule::interval(refresh_minutes).as_secs() as i64;
    let grace = MIN_GRACE_SECONDS.max(2 * interval);
    now > model.fresh_until().plus(grace)
}

/// The age on the panel, rounded down: `45m` under an hour, `5h` under two
/// days, else `3d`.
pub fn short_age(seconds: i64) -> String {
    let (count, unit) = age_steps(seconds);
    let letter = match unit {
        AgeUnit::Minutes => "m",
        AgeUnit::Hours => "h",
        AgeUnit::Days => "d",
    };
    format!("{count}{letter}")
}

/// The age in the tooltip, rounded down: `just now` under a minute, then
/// `12 min`, `5 h` or `3 d` by the steps of the panel's age.
pub fn long_age(seconds: i64) -> String {
    if seconds < 60 {
        return "just now".to_owned();
    }
    let (count, unit) = age_steps(seconds);
    let word = match unit {
        AgeUnit::Minutes => "min",
        AgeUnit::Hours => "h",
        AgeUnit::Days => "d",
    };
    format!("{count} {word}")
}

enum AgeUnit {
    Minutes,
    Hours,
    Days,
}

/// An age as a whole count of minutes under an hour, of hours under 48
/// hours, else of days.
fn age_steps(seconds: i64) -> (i64, AgeUnit) {
    let seconds = seconds.max(0);
    if seconds < 3600 {
        (seconds / 60, AgeUnit::Minutes)
    } else if seconds < 48 * 3600 {
        (seconds / 3600, AgeUnit::Hours)
    } else {
        (seconds / 86400, AgeUnit::Days)
    }
}

/// The tooltip line for the error of the last round. A data error has one
/// fixed text: its detail is for the log, not for the user.
pub fn error_message(error: &ProviderError) -> String {
    match error {
        ProviderError::Network => "No connection to the weather service".to_owned(),
        ProviderError::Service { status, .. } => {
            format!("The weather service did not answer (HTTP {status})")
        }
        ProviderError::NotCovered { .. } => {
            "The weather service has no forecast for this place".to_owned()
        }
        ProviderError::Data(_) => {
            "The weather service sent an answer that could not be read".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Condition;
    use crate::provider::{Source, sample_alerts, sample_model};
    use crate::testing::{data, expected, v02};
    use crate::time::parse_iso;
    use serde_json::{Value, json};

    /// The recorded Denver forecast: a clear night at -2 °C, 28 °F, near
    /// `Denver, CO`.
    fn denver() -> Forecast {
        sample_model()
    }

    fn state<'a>(model: Option<&'a Forecast>, error: Option<&'a ProviderError>) -> State<'a> {
        State {
            model,
            error,
            no_place: false,
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            alerts: None,
            place: Some(DENVER),
        }
    }

    /// The place of the recorded Denver forecast.
    const DENVER: (f64, f64) = (39.74, -104.99);

    fn lines(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|l| (*l).to_owned()).collect()
    }

    /// The file that the expected table of the current conditions gives
    /// for a condition, a time of day and a phase of the moon.
    fn current_file(condition: &str, time_of_day: &str, phase: &str) -> String {
        v02::read_tsv("expected/icons/current.tsv")
            .into_iter()
            .find(|row| {
                row["condition"] == condition
                    && row["version"] == time_of_day
                    && row["phase"] == phase
            })
            .unwrap_or_else(|| panic!("{condition} {time_of_day} {phase}"))["file"]
            .clone()
    }

    // The recorded Denver forecast, a clear evening at -2 °C under a full
    // moon, shows the clear night file with the full moon beside `28°F`.
    // Each condition at that moment shows the night file that the expected
    // table gives it, whatever day or night the data itself says, because
    // where the sun stands comes from the place and the clock. Without a
    // temperature the text is `--°F`; a forecast with no current conditions
    // shows the file for nothing to show, not the warning icon of the
    // theme, and no theme icon at all.
    #[test]
    fn the_panel_shows_the_file_of_the_current_conditions_beside_the_temperature() {
        let recorded = denver();
        let now = recorded.now;
        let shown = panel(&state(Some(&recorded), None), now);
        let night = current_file("clear", "night", "full");
        assert_eq!(night, "clear-night-full.svg");
        assert_eq!(shown.icon, Icon::File("clear-night-full.svg"));
        assert_eq!(shown.text, "28°F");
        let celsius = State {
            unit: Unit::Celsius,
            ..state(Some(&recorded), None)
        };
        assert_eq!(panel(&celsius, now).text, "-2°C");

        for &condition in &Condition::ALL {
            let expected = current_file(condition.name(), "night", "full");
            for is_day in [true, false] {
                let mut model = denver();
                let current = model.current.as_mut().unwrap();
                current.condition = condition;
                current.is_day = is_day;
                let shown = panel(&state(Some(&model), None), now);
                let case = format!("{}, day {is_day}", condition.name());
                assert_eq!(file_of(&shown), expected, "{case}");
                assert_eq!(shown.text, "28°F", "{case}");
            }
        }

        let mut no_temperature = denver();
        no_temperature.current.as_mut().unwrap().temperature_c = None;
        let shown = panel(&state(Some(&no_temperature), None), now);
        assert_eq!(shown.icon, Icon::File("clear-night-full.svg"));
        assert_eq!(shown.text, "--°F");

        let mut no_current = denver();
        no_current.current = None;
        let shown = panel(&state(Some(&no_current), None), now);
        assert_eq!(shown.icon, Icon::File("unknown.svg"));
        assert_eq!(shown.text, "--°F");
    }

    /// The name of the icon file that the panel shows; a theme icon fails
    /// the test.
    fn file_of(shown: &Panel) -> &'static str {
        match shown.icon {
            Icon::File(name) => name,
            Icon::Theme(name) => panic!("the theme icon {name} in place of a file"),
        }
    }

    /// The Denver forecast with its current conditions fetched at `fetched`
    /// and fresh for an hour after it.
    fn fetched_at(fetched: Time) -> Forecast {
        let mut model = denver();
        let current = model.current.as_mut().unwrap();
        current.fetched_at = fetched;
        current.fresh_until = fetched.plus(3600);
        model
    }

    // With data fresh for an hour after its fetch, the mark appears once the
    // data is past its freshness by an hour at an interval of 15 min, and by
    // two intervals at 120 min. Current conditions taken from an hourly
    // forecast 61 min old, whose freshness ended a minute ago, are not
    // marked. The ages read in whole minutes, hours and days, rounded down,
    // on the panel and in the tooltip.
    #[test]
    fn old_data_is_marked_from_the_end_of_its_freshness_with_its_age() {
        let fetched = Time::from_unix(1_800_000_000);
        let model = fetched_at(fetched);
        let at = |minutes: i64, refresh_minutes: u32| {
            let state = State {
                refresh_minutes,
                ..state(Some(&model), None)
            };
            panel(&state, fetched.plus(minutes * 60)).text
        };
        assert_eq!(at(119, 15), "28°F");
        assert_eq!(at(121, 15), "28°F \u{b7} 2h");
        assert_eq!(at(299, 120), "28°F");
        assert_eq!(at(301, 120), "28°F \u{b7} 5h");
        assert_eq!(at(49 * 60, 15), "28°F \u{b7} 2d");

        let now = fetched.plus(61 * 60);
        let mut from_hourly = denver();
        from_hourly.hourly.fetched_at = fetched;
        from_hourly.hourly.fresh_until = fetched.plus(3600);
        let current = from_hourly.current.as_mut().unwrap();
        current.source = Source::Forecast;
        current.station = None;
        current.fetched_at = fetched;
        current.fresh_until = fetched.plus(3600);
        let shown = panel(&state(Some(&from_hourly), None), now);
        assert_eq!(shown.text, "28°F");
        assert_eq!(shown.tooltip, lines(&["Denver, CO", "Updated 1 h ago"]));

        let ages = [
            (59 * 60, "59m", "59 min"),
            (61 * 60, "1h", "1 h"),
            (47 * 3600, "47h", "47 h"),
            (49 * 3600, "2d", "2 d"),
        ];
        for (seconds, short, long) in ages {
            assert_eq!(short_age(seconds), short);
            assert_eq!(long_age(seconds), long);
            let shown = panel(&state(Some(&model), None), fetched.plus(seconds));
            assert_eq!(shown.tooltip[1], format!("Updated {long} ago"));
        }
        assert_eq!(long_age(59), "just now");
        let shown = panel(&state(Some(&model), None), fetched.plus(30));
        assert_eq!(shown.tooltip, lines(&["Denver, CO", "Updated just now"]));
        let mut unnamed = model.clone();
        unnamed.nearby = None;
        let shown = panel(&state(Some(&unnamed), None), fetched.plus(120));
        assert_eq!(shown.tooltip, lines(&["Updated 2 min ago"]));
    }

    // Before the first answer the panel shows sundog's file for nothing to
    // show, no temperature and that it is waiting; with no place it shows
    // the same and says so. After a failed round with no forecast it shows
    // the warning icon of the theme and the message of the error's kind;
    // with a forecast from before, it keeps that forecast's temperature and
    // icon file, and only the tooltip changes.
    #[test]
    fn the_view_before_any_data_and_after_each_kind_of_error() {
        let now = denver().now;
        let waiting = panel(&state(None, None), now);
        assert_eq!(
            waiting,
            Panel {
                icon: Icon::File("unknown.svg"),
                text: "--°F".to_owned(),
                mark: None,
                tooltip: lines(&["Waiting for the forecast"]),
            }
        );
        let celsius = State {
            unit: Unit::Celsius,
            ..state(None, None)
        };
        assert_eq!(panel(&celsius, now).text, "--°C");
        let no_place = State {
            no_place: true,
            place: None,
            ..state(None, None)
        };
        assert_eq!(
            panel(&no_place, now),
            Panel {
                icon: Icon::File("unknown.svg"),
                text: "--°F".to_owned(),
                mark: None,
                tooltip: lines(&["No place set"]),
            }
        );

        let errors = [
            (
                ProviderError::Network,
                "No connection to the weather service",
            ),
            (
                ProviderError::Service {
                    status: 503,
                    wait_seconds: Some(120),
                },
                "The weather service did not answer (HTTP 503)",
            ),
            (
                ProviderError::NotCovered {
                    wait_seconds: 86400,
                },
                "The weather service has no forecast for this place",
            ),
            (
                ProviderError::Data("unexpected end of the body".to_owned()),
                "The weather service sent an answer that could not be read",
            ),
        ];
        let model = fetched_at(now.plus(-600));
        for (error, message) in errors {
            let alone = panel(&state(None, Some(&error)), now);
            assert_eq!(
                alone,
                Panel {
                    icon: Icon::Theme("dialog-warning-symbolic"),
                    text: "--°F".to_owned(),
                    mark: None,
                    tooltip: lines(&[message]),
                },
                "{error:?}"
            );
            let kept = panel(&state(Some(&model), Some(&error)), now);
            assert_eq!(
                kept,
                Panel {
                    icon: Icon::File("clear-night-full.svg"),
                    text: "28°F".to_owned(),
                    mark: None,
                    tooltip: lines(&["Denver, CO", message]),
                },
                "{error:?}"
            );
        }
    }

    /// The view cases of the alerts, each with its file name: the input of
    /// the case and what the panel shows for it.
    fn alert_cases() -> Vec<(String, Value)> {
        let mut names: Vec<String> = std::fs::read_dir(data("expected/alerts/view"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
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

    fn time(text: &str) -> Time {
        parse_iso(text).unwrap().time
    }

    /// The alert list of a case, read from its answer as it arrived at its
    /// `fetched_at`; none when the case has no answer.
    fn case_alerts(input: &Value) -> Option<AlertList> {
        let file = input["answer"].as_str()?;
        Some(sample_alerts(file, time(input["fetched_at"].as_str()?)))
    }

    /// The mark as a case writes it, or null for no mark.
    fn mark_value(mark: Option<Mark>) -> Value {
        mark.map_or(Value::Null, |mark| {
            json!({"icon": mark.icon, "level": mark.level.name(), "color": mark.color.name()})
        })
    }

    /// For each view case, the panel at the case's now with its alert list
    /// and the same panel without it, in each state that the forecast part
    /// can be in for the case's place: no place; or with no forecast yet,
    /// with none after a failed round, with the recorded Denver forecast
    /// (which is too old at the case's now, so its age shows), and with
    /// that forecast after a failed round.
    fn each_case_and_state(mut check: impl FnMut(&str, &Value, &Panel, &Panel)) {
        let model = denver();
        let errors = [
            ProviderError::Network,
            ProviderError::Data("cut".to_owned()),
        ];
        for (name, case) in alert_cases() {
            let input = &case["input"];
            let now = time(input["now"].as_str().unwrap());
            assert!(too_old(&model, now, 15), "{name}");
            let list = case_alerts(input);
            let states = if input["place"].is_null() {
                vec![State {
                    no_place: true,
                    ..state(None, None)
                }]
            } else {
                vec![
                    state(None, None),
                    state(None, Some(&errors[0])),
                    state(Some(&model), None),
                    state(Some(&model), Some(&errors[1])),
                ]
            };
            for plain in states {
                let with = State {
                    alerts: list.as_ref(),
                    ..plain
                };
                let shown = panel(&with, now);
                let without = panel(&plain, now);
                check(&name, &case["panel"], &shown, &without);
            }
        }
    }

    // Each of the 17 view cases, in every state of the panel, has the mark
    // of its expected file: the warning icon in the colour of the highest
    // level among the alerts active at the case's now, which is the level
    // of the first of them in their order, and no mark when none is active.
    // The mark is the only change: the weather icon and the text are those
    // of the same panel without alerts.
    #[test]
    fn each_view_case_has_its_mark_in_every_state_of_the_panel() {
        let mut marked = 0;
        each_case_and_state(|name, expected, shown, without| {
            assert_eq!(mark_value(shown.mark), expected["mark"], "{name}");
            assert_eq!(shown.icon, without.icon, "{name}");
            assert_eq!(shown.text, without.text, "{name}");
            assert_eq!(without.mark, None, "{name}");
            marked += usize::from(shown.mark.is_some());
        });
        // Eight cases have an active alert, each in four states.
        assert_eq!(marked, 8 * 4);
    }

    // Each level gives its colour to the mark: the destructive colour for
    // the two highest levels, the warning colour for `moderate`, and the
    // colour of the panel's other icons below that.
    #[test]
    fn each_level_gives_the_mark_its_colour() {
        let table = [
            (Level::Extreme, MarkColor::Destructive),
            (Level::Severe, MarkColor::Destructive),
            (Level::Moderate, MarkColor::Warning),
            (Level::Minor, MarkColor::Default),
            (Level::Unknown, MarkColor::Default),
        ];
        assert_eq!(table.len(), Level::ALL.len());
        for (level, color) in table {
            assert_eq!(
                mark(level),
                Mark {
                    icon: "dialog-warning-symbolic",
                    level,
                    color
                }
            );
        }
    }

    // Each of the 17 view cases, in every state of the panel, has the
    // tooltip of the same panel without alerts and then, when an alert is
    // active, one more line: the expected title of the first active alert,
    // with the count of the other active ones.
    #[test]
    fn each_view_case_has_its_alert_line_last_in_the_tooltip() {
        let mut lined = 0;
        each_case_and_state(|name, expected, shown, without| {
            let mut tooltip = without.tooltip.clone();
            if let Some(line) = expected["tooltip_line"].as_str() {
                tooltip.push(line.to_owned());
                lined += 1;
            } else {
                assert!(expected["tooltip_line"].is_null(), "{name}");
            }
            assert_eq!(shown.tooltip, tooltip, "{name}");
        });
        assert_eq!(lined, 8 * 4);
    }
}
