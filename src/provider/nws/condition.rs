//! The condition of an NWS forecast period or observation.
//!
//! NWS gives two hints: an icon link, whose path holds a weather code and
//! whether it is day or night, and a short English text. The code is the
//! more exact of the two, so it is read first; the text is the fallback for
//! a link of another form or a code this table does not know.

use crate::provider::Condition;

/// The start of an icon link of the form the codes below apply to.
const ICON_PREFIX: &str = "https://api.weather.gov/icons/land/";

/// The condition of each NWS icon code. A code that is not here is
/// `Unknown`.
fn code_condition(code: &str) -> Condition {
    match code {
        "skc" | "wind_skc" | "hot" | "cold" => Condition::Clear,
        "few" | "sct" | "wind_few" | "wind_sct" => Condition::PartlyCloudy,
        "bkn" | "ovc" | "wind_bkn" | "wind_ovc" => Condition::Cloudy,
        "fog" | "haze" | "smoke" | "dust" => Condition::Fog,
        "rain_showers" | "rain_showers_hi" => Condition::Showers,
        "rain" => Condition::Rain,
        "snow" | "blizzard" => Condition::Snow,
        "rain_snow" | "rain_sleet" | "snow_sleet" | "fzra" | "rain_fzra" | "snow_fzra"
        | "sleet" => Condition::Sleet,
        "tsra" | "tsra_sct" | "tsra_hi" => Condition::Thunderstorm,
        "tornado" | "hurricane" | "tropical_storm" => Condition::Severe,
        _ => Condition::Unknown,
    }
}

/// Reads an icon link such as
/// `https://api.weather.gov/icons/land/night/snow,20/snow,30?size=medium`:
/// day or night, and the condition of its first code (`snow`). A link of
/// another form gives nothing.
pub fn from_icon(link: &str) -> Option<(Condition, bool)> {
    let rest = link.strip_prefix(ICON_PREFIX)?;
    let (is_day, rest) = if let Some(rest) = rest.strip_prefix("day/") {
        (true, rest)
    } else {
        (false, rest.strip_prefix("night/")?)
    };
    let code = rest.split(['/', ',', '?']).next().unwrap_or("");
    Some((code_condition(code), is_day))
}

/// The word rules for a forecast text, in order: the first rule with a
/// phrase that occurs in the lower-cased text wins. The order matters where
/// one text matches two rules: `snow showers` is snow, not showers, and
/// `freezing rain` is sleet, not rain.
///
/// NWS has no icon code for graupel, so a forecast gives it by its text
/// alone. Its rule comes after the storm rules, so that a thunderstorm or a
/// tornado with small hail stays what it is, and before the sleet and snow
/// rules, since `snow pellets` holds `snow` and `rain and snow pellets`
/// holds `rain and snow`.
const TEXT_RULES: [(&[&str], Condition); 11] = [
    (&["thunder"], Condition::Thunderstorm),
    (
        &["tornado", "hurricane", "tropical storm"],
        Condition::Severe,
    ),
    (
        &["graupel", "snow pellets", "small hail"],
        Condition::Graupel,
    ),
    (
        &[
            "freezing",
            "sleet",
            "ice pellets",
            "wintry mix",
            "rain and snow",
            "snow and rain",
        ],
        Condition::Sleet,
    ),
    (&["snow", "blizzard", "flurries"], Condition::Snow),
    (&["showers"], Condition::Showers),
    (&["rain", "drizzle"], Condition::Rain),
    (&["fog", "haze", "smoke", "dust", "mist"], Condition::Fog),
    (
        &["partly", "mostly sunny", "mostly clear", "few clouds"],
        Condition::PartlyCloudy,
    ),
    (&["cloudy", "overcast"], Condition::Cloudy),
    (&["sunny", "clear", "fair"], Condition::Clear),
];

/// The condition of a forecast text such as `Slight Chance Snow Showers`.
pub fn from_text(text: &str) -> Condition {
    let text = text.to_lowercase();
    TEXT_RULES
        .iter()
        .find(|(phrases, _)| phrases.iter().any(|phrase| text.contains(phrase)))
        .map_or(Condition::Unknown, |(_, condition)| *condition)
}

/// The condition from an icon link and a text, either of which may be
/// missing: the link's when it gives a known code, else the text's. Day or
/// night comes from the link alone, when it has the form to say.
pub fn condition(icon: Option<&str>, text: Option<&str>) -> (Condition, Option<bool>) {
    let from_link = icon.and_then(from_icon);
    let is_day = from_link.map(|(_, is_day)| is_day);
    match from_link {
        Some((condition, _)) if condition != Condition::Unknown => (condition, is_day),
        _ => (text.map_or(Condition::Unknown, from_text), is_day),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TWELVE_CONDITIONS;
    use crate::testing::first::{read_tsv, recorded};
    use serde_json::Value;

    // Each link and text of the expected condition table gives its
    // condition, and a link gives its day or night; a link of another form
    // gives nothing. The table holds the texts of graupel, alone, with rain
    // and with a thunderstorm or a tornado, so that the place of its rule
    // among the others is checked too.
    #[test]
    fn each_link_and_text_gives_its_condition_and_day() {
        let rows = read_tsv("expected/conditions.tsv");
        assert!(rows.len() >= 120);
        let graupel = rows.iter().filter(|r| r["condition"] == "graupel").count();
        assert!(graupel >= 3, "{graupel} graupel rows");
        for row in rows {
            let value = &row["value"];
            match row["input"].as_str() {
                "icon" => {
                    let got = from_icon(value);
                    if row["condition"] == "none" {
                        assert_eq!(got, None, "{value}");
                    } else {
                        let (condition, is_day) = got.unwrap_or_else(|| panic!("{value}"));
                        assert_eq!(condition.name(), row["condition"], "{value}");
                        assert_eq!(is_day.to_string(), row["is_day"], "{value}");
                    }
                }
                "text" => assert_eq!(from_text(value).name(), row["condition"], "{value:?}"),
                other => panic!("unknown input {other}"),
            }
        }
    }

    // Every code of the NWS icon list, by day and by night, every link and
    // text of the recorded forecasts and observations, and every row of the
    // condition table, and the condition that each recorded observation
    // gives by itself, present weather included, give one of the twelve
    // conditions, and graupel is among those given.
    #[test]
    fn every_condition_the_provider_gives_is_one_of_the_twelve() {
        let mut given = Vec::new();
        let icons: Value = serde_json::from_slice(&recorded("nws/docs/icons").body).unwrap();
        let codes = icons["icons"].as_object().unwrap();
        assert!(codes.len() >= 30);
        for code in codes.keys() {
            for time in ["day", "night"] {
                let link = format!("{ICON_PREFIX}{time}/{code}?size=medium");
                given.push((link.clone(), condition(Some(&link), None).0));
            }
        }
        for file in [
            "nws/denver/forecast",
            "nws/denver/forecast-legacy",
            "nws/denver/hourly",
            "nws/leadville/forecast",
            "nws/leadville/hourly",
        ] {
            let body: Value = serde_json::from_slice(&recorded(file).body).unwrap();
            for period in body["properties"]["periods"].as_array().unwrap() {
                let icon = period["icon"].as_str();
                let text = period["shortForecast"].as_str();
                given.push((format!("{file} {icon:?}"), condition(icon, text).0));
            }
        }
        for row in read_tsv("expected/conditions.tsv") {
            let value = row["value"].as_str();
            let got = match row["input"].as_str() {
                "icon" => condition(Some(value), None).0,
                _ => condition(None, Some(value)).0,
            };
            given.push((value.to_owned(), got));
        }
        for row in read_tsv("expected/weather/observations.tsv") {
            let file = format!("nws/{}", row["file"]);
            let body = recorded(&file).body;
            if let Some(own) = super::super::model::observation_condition(&body) {
                given.push((file, own));
            }
        }
        assert!(given.iter().any(|(_, c)| *c == Condition::Graupel));
        for (input, condition) in given {
            let json = serde_json::to_value(condition).unwrap();
            let name = json.as_str().unwrap();
            assert!(TWELVE_CONDITIONS.contains(&name), "{input}: {name}");
        }
    }

    // A link that gives an unknown code, or no link of the right form, falls
    // back to the text; the link still says whether it is day.
    #[test]
    fn an_unknown_or_foreign_link_falls_back_to_the_text() {
        let unknown = "https://api.weather.gov/icons/land/night/unheard_of?size=small";
        assert_eq!(
            condition(Some(unknown), Some("Light Snow")),
            (Condition::Snow, Some(false))
        );
        let marine = "https://api.weather.gov/icons/marine/day/skc";
        assert_eq!(
            condition(Some(marine), Some("Rain")),
            (Condition::Rain, None)
        );
        assert_eq!(condition(None, None), (Condition::Unknown, None));
        let known = "https://api.weather.gov/icons/land/day/skc";
        assert_eq!(
            condition(Some(known), Some("Rain")),
            (Condition::Clear, Some(true))
        );
    }
}
