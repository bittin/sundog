//! The WMO weather codes that Open-Meteo gives for an hour, the current
//! quarter hour and a day, and the condition and words of each.
//!
//! A code is a number from the WMO's table of present weather, such as 61
//! for slight rain. Several codes share one condition, and so one icon,
//! and keep their own words: 61, 63 and 65 are all `Rain`, and read
//! "Light rain", "Moderate rain" and "Heavy rain". Only the code decides:
//! no condition is made windy, hot or cold from the other values.

use crate::i18n::fl;
use crate::provider::Condition;

/// The codes that this provider maps, 29 of them, each with its condition
/// and words. The list is this table, not whatever the service may send:
/// a code that is not here gives an unknown condition. No code gives the
/// general severe condition: a heavy thunderstorm is a forecast, not a
/// warning, and the severe icon beside a service that has no alerts could
/// be taken for one.
///
/// The English words go into the model, which stays in English so that it
/// compares with the expected files. Beside them, each row gives the
/// message of its words, which the view shows in the language in use.
const TABLE: [Row; 29] = [
    (0, Condition::Clear, "Clear", || fl!("cond-clear")),
    (1, Condition::MostlyClear, "Mostly clear", || {
        fl!("cond-mostly-clear")
    }),
    (2, Condition::PartlyCloudy, "Partly cloudy", || {
        fl!("cond-partly-cloudy")
    }),
    (3, Condition::Cloudy, "Overcast", || fl!("cond-overcast")),
    (45, Condition::Fog, "Fog", || fl!("cond-fog")),
    (48, Condition::Fog, "Freezing fog", || {
        fl!("cond-freezing-fog")
    }),
    (51, Condition::Drizzle, "Light drizzle", || {
        fl!("cond-light-drizzle")
    }),
    (53, Condition::Drizzle, "Drizzle", || fl!("cond-drizzle")),
    (55, Condition::Drizzle, "Heavy drizzle", || {
        fl!("cond-heavy-drizzle")
    }),
    (
        56,
        Condition::FreezingRain,
        "Light freezing drizzle",
        || fl!("cond-light-freezing-drizzle"),
    ),
    (
        57,
        Condition::FreezingRain,
        "Heavy freezing drizzle",
        || fl!("cond-heavy-freezing-drizzle"),
    ),
    (61, Condition::Rain, "Light rain", || fl!("cond-light-rain")),
    (63, Condition::Rain, "Moderate rain", || {
        fl!("cond-moderate-rain")
    }),
    (65, Condition::Rain, "Heavy rain", || fl!("cond-heavy-rain")),
    (66, Condition::FreezingRain, "Light freezing rain", || {
        fl!("cond-light-freezing-rain")
    }),
    (67, Condition::FreezingRain, "Heavy freezing rain", || {
        fl!("cond-heavy-freezing-rain")
    }),
    (71, Condition::Snow, "Light snow", || fl!("cond-light-snow")),
    (73, Condition::Snow, "Moderate snow", || {
        fl!("cond-moderate-snow")
    }),
    (75, Condition::Snow, "Heavy snow", || fl!("cond-heavy-snow")),
    (77, Condition::SnowGrains, "Snow grains", || {
        fl!("cond-snow-grains")
    }),
    (80, Condition::Showers, "Light rain showers", || {
        fl!("cond-light-rain-showers")
    }),
    (81, Condition::Showers, "Rain showers", || {
        fl!("cond-rain-showers")
    }),
    (82, Condition::Showers, "Violent rain showers", || {
        fl!("cond-violent-rain-showers")
    }),
    (85, Condition::SnowShowers, "Light snow showers", || {
        fl!("cond-light-snow-showers")
    }),
    (86, Condition::SnowShowers, "Heavy snow showers", || {
        fl!("cond-heavy-snow-showers")
    }),
    (95, Condition::Thunderstorm, "Thunderstorm", || {
        fl!("cond-thunderstorm")
    }),
    (96, Condition::Hail, "Thunderstorm with hail", || {
        fl!("cond-thunderstorm-with-hail")
    }),
    (97, Condition::Thunderstorm, "Heavy thunderstorm", || {
        fl!("cond-heavy-thunderstorm")
    }),
    (99, Condition::Hail, "Thunderstorm with heavy hail", || {
        fl!("cond-thunderstorm-with-heavy-hail")
    }),
];

/// A row of the table: the code, its condition, its English words, and the
/// message of those words in the language in use.
type Row = (i64, Condition, &'static str, fn() -> String);

/// The condition and the words of a code. A code that is not in the table,
/// and a missing one, give `Unknown` and no words, so that the view shows
/// its own words and icon for weather it cannot tell.
pub fn condition(code: Option<i64>) -> (Condition, Option<String>) {
    code.and_then(|code| TABLE.iter().find(|row| row.0 == code))
        .map_or((Condition::Unknown, None), |(_, condition, text, _)| {
            (*condition, Some((*text).to_owned()))
        })
}

/// The words of the table, `text` as this provider put them in the model,
/// in the language in use; `None` for words that are not of the table.
pub fn words(text: &str) -> Option<String> {
    TABLE.iter().find(|row| row.2 == text).map(|row| (row.3)())
}

/// The codes of the table, for the tests.
#[cfg(test)]
pub fn codes() -> impl Iterator<Item = i64> {
    TABLE.iter().map(|row| row.0)
}
