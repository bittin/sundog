//! The WMO weather codes that Open-Meteo gives for an hour, the current
//! quarter hour and a day, and the condition and words of each.
//!
//! A code is a number from the WMO's table of present weather, such as 61
//! for slight rain. Several codes share one condition, and so one icon,
//! and keep their own words: 61, 63 and 65 are all `Rain`, and read
//! "Light rain", "Moderate rain" and "Heavy rain".
//!
//! The code decides, with one exception: rain and snow together. No code
//! means both, and the service gives the code of snow to nearly every hour
//! in which both fall, so the code alone would hide the rain. The amounts
//! of precipitation tell the two apart, and `of_hour`, `of_now` and
//! `of_hours` read them. Nothing else is made from the other values: no
//! condition is windy, hot or cold because of the wind or the temperature.

use super::answer::Table;
use crate::i18n::fl;
use crate::provider::Condition;
use crate::time::OffsetTime;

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

/// The codes of rain that turn into rain and snow when snow falls too:
/// drizzle, rain and rain showers. Freezing rain is not among them, since
/// "Rain and snow" would hide the ice.
const RAIN_CODES: [i64; 9] = [51, 53, 55, 61, 63, 65, 80, 81, 82];

/// The codes of snow that turn into rain and snow when rain falls too:
/// snowfall and snow showers.
const SNOW_CODES: [i64; 5] = [71, 73, 75, 85, 86];

/// The codes of freezing drizzle and freezing rain. The water of such an
/// hour is ice on the ground and does not count as rain.
const FREEZING_CODES: [i64; 4] = [56, 57, 66, 67];

/// The English words of rain and snow together, which no code has.
const RAIN_AND_SNOW: &str = "Rain and snow";

/// The cm of fresh snow that hold 1 mm of water: the service makes 7 cm of
/// snow from 10 mm of water.
const SNOW_CM_PER_WATER_MM: f64 = 0.7;

/// The least rain of an hour, in mm, that counts. The service rounds the
/// precipitation to 0.1 mm and the snow to 0.07 cm, each alone, so an hour
/// of snow alone can seem to hold 0.1 mm of rain; a long snowfall would
/// then show rain that nobody forecasts. The bound is halfway between that
/// rest and the next step, 0.2 mm, so that no rounding error of a
/// subtraction crosses it.
const LEAST_RAIN_OF_HOUR_MM: f64 = 0.15;

/// The least snow of an hour, in cm, that counts: one step of the service,
/// the snow of 0.1 mm of water. Some weather models give finer amounts,
/// which are only a trace.
const LEAST_SNOW_OF_HOUR_CM: f64 = 0.07;

/// The least rain, in mm, that a day or a period with a code of snow needs
/// to show both. One light hour of rain must not take the icon of a
/// clearly snowy day, so the rain has to reach 0.5 mm. The bound is halfway
/// between 0.4 and 0.5 mm, so that a sum of tenths, which is never exact,
/// does not fall on the wrong side.
const LEAST_RAIN_OF_SNOWY_DAY_MM: f64 = 0.45;

/// The least snow, in cm, that a day or a period with a code of rain needs
/// to show both: the snow of the same 0.45 mm of water.
const LEAST_SNOW_OF_RAINY_DAY_CM: f64 = 0.315;

/// What falls in one hourly row: its code, its precipitation in mm of
/// water, rain and snow together, and its snowfall in cm of fresh snow.
pub struct Hour {
    pub code: Option<i64>,
    pub precipitation_mm: Option<f64>,
    pub snowfall_cm: Option<f64>,
}

impl Hour {
    pub fn of_row(hourly: &Table<OffsetTime>, row: usize) -> Hour {
        Hour {
            code: hourly.integer("weather_code", row),
            precipitation_mm: hourly.number("precipitation", row),
            snowfall_cm: hourly.number("snowfall", row),
        }
    }

    /// The rain of the hour in mm: the precipitation less the water of the
    /// snow. It is 0 for a rest too small to count, for freezing rain, and
    /// when either amount is missing, since the two cannot be told apart
    /// then.
    fn rain_mm(&self) -> f64 {
        if self.code.is_some_and(|code| FREEZING_CODES.contains(&code)) {
            return 0.0;
        }
        self.precipitation_mm
            .zip(self.snowfall_cm)
            .map(|(water, snow)| water - snow / SNOW_CM_PER_WATER_MM)
            .filter(|&rain| rain >= LEAST_RAIN_OF_HOUR_MM)
            .unwrap_or(0.0)
    }

    /// The snow of the hour in cm, 0 for a trace and for a missing amount.
    fn snow_cm(&self) -> f64 {
        self.snowfall_cm
            .filter(|&snow| snow >= LEAST_SNOW_OF_HOUR_CM)
            .unwrap_or(0.0)
    }
}

/// The condition and the words of one hour: rain and snow when the code is
/// one of rain or of snow and both fall in the hour, else those of the
/// code.
pub fn of_hour(hour: &Hour) -> (Condition, Option<String>) {
    let both = hour.rain_mm() > 0.0 && hour.snow_cm() > 0.0;
    mixed_or_code(hour.code, both)
}

/// The condition and the words of the current conditions, from their code
/// and the condition of the hour that holds now. The service gives no
/// amounts for the current quarter hour, so the hour says whether both
/// fall. A code of other weather wins over the hour: when it is dry at
/// this quarter hour, the panel says so.
pub fn of_now(code: Option<i64>, hour: Option<Condition>) -> (Condition, Option<String>) {
    mixed_or_code(code, hour == Some(Condition::RainSnow))
}

/// The condition and the words of a day or a period, from its code and all
/// its hours. The two need not fall in the same hour: rain in the morning
/// and snow in the evening are a day of both. The kind that the code names
/// counts from the least amount of an hour, as the service already calls
/// the day by it; the other kind needs more, so that a trace does not
/// change the icon.
pub fn of_hours(
    code: Option<i64>,
    hours: impl IntoIterator<Item = Hour>,
) -> (Condition, Option<String>) {
    let (rain, snow) = hours.into_iter().fold((0.0, 0.0), |(rain, snow), hour| {
        (rain + hour.rain_mm(), snow + hour.snow_cm())
    });
    let both = if code.is_some_and(|code| SNOW_CODES.contains(&code)) {
        rain >= LEAST_RAIN_OF_SNOWY_DAY_MM && snow > 0.0
    } else {
        snow >= LEAST_SNOW_OF_RAINY_DAY_CM && rain > 0.0
    };
    mixed_or_code(code, both)
}

/// Rain and snow when `both` fall and the code is one of rain or of snow,
/// else the condition and the words of the code. The condition and the
/// words come from this one choice, so that an icon never stands beside
/// the words of another.
fn mixed_or_code(code: Option<i64>, both: bool) -> (Condition, Option<String>) {
    let can_mix = code.is_some_and(|code| RAIN_CODES.contains(&code) || SNOW_CODES.contains(&code));
    if both && can_mix {
        (Condition::RainSnow, Some(RAIN_AND_SNOW.to_owned()))
    } else {
        condition(code)
    }
}

/// The words of this provider, `text` as it put them in the model, in the
/// language in use: those of the table, and those of rain and snow
/// together. `None` for other words.
pub fn words(text: &str) -> Option<String> {
    if text == RAIN_AND_SNOW {
        return Some(fl!("cond-rain-and-snow"));
    }
    TABLE.iter().find(|row| row.2 == text).map(|row| (row.3)())
}

/// The codes of the table, for the tests.
#[cfg(test)]
pub fn codes() -> impl Iterator<Item = i64> {
    TABLE.iter().map(|row| row.0)
}
