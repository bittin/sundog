//! The words of one hour of the hours card: the title and the text of the
//! card that opens under the hours card when the user presses an hour's
//! column, the accessible name of the column, and the words of its
//! tooltip.
//!
//! Everything here is built from the hour's own entry of the forecast and
//! nothing else, so that the same entry always reads the same, whatever
//! else the forecast holds. The values are written in the user's unit and
//! rounded as the strip of hours rounds them, so that the text never
//! contradicts the column it opens from.

use jiff::tz::TimeZone;
use serde::Serialize;

use crate::popup::{Clock, DecimalMark, chance, compass, date_in, percent, temperature, time_on};
use crate::provider::HourlyEntry;
use crate::time::Time;
use crate::units::{Unit, kmh_to_mph, liquid_text, snow_text, temperature_text, wind_text};
use crate::view;

/// The text of a card with an hour whose entry gives none of the values
/// that the sentences are made from, so that the card is never empty
/// under its title.
pub const NO_DETAILS: &str = "No details for this hour.";

/// The card of the selected hour, as plain data with no type of the
/// toolkit, so that a test can compare it with the expected texts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HourText {
    /// The start of the selected hour.
    pub start: Time,
    /// The index of the selected hour's column in the strip, which the
    /// card points at.
    pub under: usize,
    /// The weekday and the time of the hour, such as `Tuesday, 10 AM`.
    pub title: String,
    /// The sentences that describe the hour.
    pub text: String,
}

/// The title of an hour: the weekday in full of its start where the place
/// is, a comma, and its start on the user's clock, such as `Tuesday, 10
/// AM` or `Tuesday, 10:00`. An hour at midnight takes the weekday of its
/// own date, so that `Wednesday, 12 AM` is the first hour of Wednesday.
pub fn title(start: Time, zone: &TimeZone, clock: Clock) -> String {
    let weekday = date_in(start, zone).map_or("--", |date| date.weekday_name());
    format!("{weekday}, {}", time_on(start, zone, clock))
}

/// The name that a screen reader says for the column of an hour: the
/// title, the temperature with its unit, and the chance of precipitation
/// when the column shows one, such as `Tuesday, 10 AM, 36°F, 16% chance of
/// precipitation`. A chance that the column hides, because it is unknown
/// or rounds to 0, is left out here too.
pub fn name(entry: &HourlyEntry, zone: &TimeZone, clock: Clock, unit: Unit) -> String {
    let mut out = format!(
        "{}, {}",
        title(entry.start, zone, clock),
        temperature(entry.temperature_c, unit)
    );
    if let Some(chance) = chance(entry.precip_chance_pct) {
        out.push_str(&format!(", {chance} chance of precipitation"));
    }
    out
}

/// The words of the tooltip of an hour's column: the forecast's own short
/// words for the hour as the provider wrote them, only trimmed, such as
/// `Slight Chance Light Snow`. An hour without such words takes the words
/// of its condition, so that every column has a tooltip.
pub fn tooltip(entry: &HourlyEntry) -> String {
    match own_words(entry) {
        Some(words) => words.to_owned(),
        None => view::condition_words(entry.condition, entry.condition_text.as_deref()).to_owned(),
    }
}

/// The text of an hour: one short sentence each for the forecast's words,
/// the temperature, the wind, the chance of precipitation, and the
/// humidity with the dew point, in that order, each left out when the
/// entry lacks what it is made from.
pub fn text(entry: &HourlyEntry, unit: Unit, mark: DecimalMark) -> String {
    let sentences: Vec<String> = [
        own_words(entry).map(sentence_case),
        temperature_sentence(entry, unit),
        wind_sentence(entry, unit),
        chance_sentence(entry, unit, mark),
        humidity_sentence(entry, unit),
    ]
    .into_iter()
    .flatten()
    .map(|sentence| format!("{sentence}."))
    .collect();
    if sentences.is_empty() {
        NO_DETAILS.to_owned()
    } else {
        sentences.join(" ")
    }
}

/// The entry's short words with the white space at their ends removed, or
/// none when it has none or only white space.
fn own_words(entry: &HourlyEntry) -> Option<&str> {
    entry
        .short_text
        .as_deref()
        .map(str::trim)
        .filter(|words| !words.is_empty())
}

/// `words` in lower case with the first character in upper case, so that
/// the forecast's title case, `Slight Chance Light Snow`, reads as a
/// sentence: `Slight chance light snow`.
fn sentence_case(words: &str) -> String {
    let lower = words.to_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `Temperature 36°F`, with `, feels like 30°F` when the entry's own
/// feels-like is known and reads differently from the temperature. A
/// feels-like that rounds to the temperature would only repeat it.
fn temperature_sentence(entry: &HourlyEntry, unit: Unit) -> Option<String> {
    let celsius = entry.temperature_c?;
    let shown = temperature_text(celsius, unit);
    let mut out = format!("Temperature {shown}");
    if let Some(feels) = entry.feels_like_c.map(|c| temperature_text(c, unit))
        && feels != shown
    {
        out.push_str(&format!(", feels like {feels}"));
    }
    Some(out)
}

/// A wind speed in km/h as the whole number that the user's unit shows,
/// to compare a gust with the wind as the user reads them.
fn shown_speed(kmh: f64, unit: Unit) -> i64 {
    let value = match unit {
        Unit::Celsius => kmh,
        Unit::Fahrenheit => kmh_to_mph(kmh),
    };
    value.round() as i64
}

/// `South wind 3 mph`, `Wind 3 mph` with no direction, or `Calm wind` for
/// a speed that shows as 0, since a direction of no wind means nothing.
/// The gust follows, `, gusts 12 mph`, only when it shows stronger than
/// the wind: a gust no stronger would say nothing new.
fn wind_sentence(entry: &HourlyEntry, unit: Unit) -> Option<String> {
    let speed = entry.wind_speed_kmh?;
    let speed_shown = shown_speed(speed, unit);
    let mut out = if speed_shown == 0 {
        "Calm wind".to_owned()
    } else {
        match entry.wind_direction_deg {
            Some(degrees) => format!(
                "{} wind {}",
                direction_words(compass(degrees)),
                wind_text(speed, unit)
            ),
            None => format!("Wind {}", wind_text(speed, unit)),
        }
    };
    if let Some(gust) = entry.wind_gust_kmh
        && shown_speed(gust, unit) > speed_shown
    {
        out.push_str(&format!(", gusts {}", wind_text(gust, unit)));
    }
    Some(out)
}

/// The compass point written out in words, `SSW` as `South-southwest`.
fn direction_words(point: &str) -> &'static str {
    match point {
        "N" => "North",
        "NNE" => "North-northeast",
        "NE" => "Northeast",
        "ENE" => "East-northeast",
        "E" => "East",
        "ESE" => "East-southeast",
        "SE" => "Southeast",
        "SSE" => "South-southeast",
        "S" => "South",
        "SSW" => "South-southwest",
        "SW" => "Southwest",
        "WSW" => "West-southwest",
        "W" => "West",
        "WNW" => "West-northwest",
        "NW" => "Northwest",
        _ => "North-northwest",
    }
}

/// `Chance of snow 69%, 0.3 in`. The sentence is left out when the chance
/// is unknown or rounds to 0, whatever the amount: an amount with no
/// chance would contradict the column. The amount follows when it is
/// known and does not round to zero: the snow amount when the words speak
/// of snow alone, else the liquid amount.
fn chance_sentence(entry: &HourlyEntry, unit: Unit, mark: DecimalMark) -> Option<String> {
    let chance = chance(entry.precip_chance_pct)?;
    let word = precipitation_word(entry.short_text.as_deref());
    let mut out = format!("Chance of {word} {chance}");
    let amount = if word == "snow" {
        entry.snow_mm.map(|mm| snow_text(mm, unit))
    } else {
        entry.precip_mm.map(|mm| liquid_text(mm, unit))
    };
    if let Some(amount) = amount.filter(|text| !is_zero_amount(text)) {
        let amount = match mark {
            DecimalMark::Point => amount,
            DecimalMark::Comma => amount.replacen('.', ",", 1),
        };
        out.push_str(&format!(", {amount}"));
    }
    Some(out)
}

/// Whether the number of an amount's text is zero, such as `0.0 cm` or
/// `0.00 in`.
fn is_zero_amount(text: &str) -> bool {
    let number = text.split(' ').next().unwrap_or("");
    number.chars().all(|c| c == '0' || c == '.')
}

/// The word for what may fall, from the forecast's words for the hour:
/// `rain and snow`, `rain`, `snow`, or `precipitation` when the words name
/// neither or there are none.
fn precipitation_word(words: Option<&str>) -> &'static str {
    let lower = words.unwrap_or("").to_lowercase();
    match (has_word(&lower, "rain"), has_word(&lower, "snow")) {
        (true, true) => "rain and snow",
        (true, false) => "rain",
        (false, true) => "snow",
        (false, false) => "precipitation",
    }
}

/// Whether `word` stands in `text` as a whole word, not as part of a
/// longer one: `rain` is in `light rain` but not in `rainbow`. A letter, a
/// digit or `_` next to it makes it part of another word.
fn has_word(text: &str, word: &str) -> bool {
    let joins = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !joins(before) && !joins(after)
    })
}

/// `Humidity 93%, dew point 34°F`, or either part alone when the other is
/// unknown.
fn humidity_sentence(entry: &HourlyEntry, unit: Unit) -> Option<String> {
    let humidity = entry
        .humidity_pct
        .map(|pct| format!("Humidity {}", percent(pct)));
    let dew_point = entry.dew_point_c.map(|c| temperature_text(c, unit));
    match (humidity, dew_point) {
        (Some(humidity), Some(dew)) => Some(format!("{humidity}, dew point {dew}")),
        (Some(humidity), None) => Some(humidity),
        (None, Some(dew)) => Some(format!("Dew point {dew}")),
        (None, None) => None,
    }
}

#[cfg(test)]
#[path = "hour_text_tests.rs"]
mod tests;
