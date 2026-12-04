//! The WMO weather codes that Open-Meteo gives for an hour, the current
//! quarter hour and a day, and the condition and words of each.
//!
//! A code is a number from the WMO's table of present weather, such as 61
//! for slight rain. Several codes share one condition, and so one icon,
//! and keep their own words: 61, 63 and 65 are all `Rain`, and read
//! "Light rain", "Moderate rain" and "Heavy rain". Only the code decides:
//! no condition is made windy, hot or cold from the other values.

use crate::provider::Condition;

/// The codes that this provider maps, 29 of them, each with its condition
/// and words. The list is this table, not whatever the service may send:
/// a code that is not here gives an unknown condition. No code gives the
/// general severe condition: a heavy thunderstorm is a forecast, not a
/// warning, and the severe icon beside a service that has no alerts could
/// be taken for one.
const TABLE: [(i64, Condition, &str); 29] = [
    (0, Condition::Clear, "Clear"),
    (1, Condition::MostlyClear, "Mostly clear"),
    (2, Condition::PartlyCloudy, "Partly cloudy"),
    (3, Condition::Cloudy, "Overcast"),
    (45, Condition::Fog, "Fog"),
    (48, Condition::Fog, "Freezing fog"),
    (51, Condition::Drizzle, "Light drizzle"),
    (53, Condition::Drizzle, "Drizzle"),
    (55, Condition::Drizzle, "Heavy drizzle"),
    (56, Condition::FreezingRain, "Light freezing drizzle"),
    (57, Condition::FreezingRain, "Heavy freezing drizzle"),
    (61, Condition::Rain, "Light rain"),
    (63, Condition::Rain, "Moderate rain"),
    (65, Condition::Rain, "Heavy rain"),
    (66, Condition::FreezingRain, "Light freezing rain"),
    (67, Condition::FreezingRain, "Heavy freezing rain"),
    (71, Condition::Snow, "Light snow"),
    (73, Condition::Snow, "Moderate snow"),
    (75, Condition::Snow, "Heavy snow"),
    (77, Condition::SnowGrains, "Snow grains"),
    (80, Condition::Showers, "Light rain showers"),
    (81, Condition::Showers, "Rain showers"),
    (82, Condition::Showers, "Violent rain showers"),
    (85, Condition::SnowShowers, "Light snow showers"),
    (86, Condition::SnowShowers, "Heavy snow showers"),
    (95, Condition::Thunderstorm, "Thunderstorm"),
    (96, Condition::Hail, "Thunderstorm with hail"),
    (97, Condition::Thunderstorm, "Heavy thunderstorm"),
    (99, Condition::Hail, "Thunderstorm with heavy hail"),
];

/// The condition and the words of a code. A code that is not in the table,
/// and a missing one, give `Unknown` and no words, so that the view shows
/// its own words and icon for weather it cannot tell.
pub fn condition(code: Option<i64>) -> (Condition, Option<String>) {
    code.and_then(|code| TABLE.iter().find(|(c, _, _)| *c == code))
        .map_or((Condition::Unknown, None), |(_, condition, text)| {
            (*condition, Some((*text).to_owned()))
        })
}

/// The codes of the table, for the tests.
#[cfg(test)]
pub fn codes() -> impl Iterator<Item = i64> {
    TABLE.iter().map(|(code, _, _)| *code)
}
