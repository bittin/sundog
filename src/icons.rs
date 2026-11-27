//! sundog's own weather icons, and which of them a condition shows.
//!
//! The icons are colour SVG files of 64 by 64 in `data/icons/weather/`,
//! built into the binary so that no icon is read from the disk at run time
//! and the panel looks the same whatever icon theme the desktop uses. A
//! thin outline keeps a white cloud visible on a light panel, so one file
//! serves both the light and the dark theme.
//!
//! An hourly or a daily entry shows its condition by day or by night. The
//! current conditions also show where the sun stands: at sunrise and at
//! sunset the sun sits on the horizon, and at night the moon shows in its
//! phase. Conditions whose cloud hides the sky have one file for all times.

use crate::provider::Condition;
use crate::sky::{Phase, TimeOfDay};

/// The file shown when there is nothing to show: before the first forecast,
/// with no place, and for a forecast that has no current conditions.
pub const UNKNOWN: &str = "unknown.svg";

/// Each icon file: its name and its bytes.
macro_rules! weather_files {
    ($($name:literal),* $(,)?) => {
        const WEATHER: &[(&str, &[u8])] = &[
            $(($name, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons/weather/", $name)))),*
        ];
    };
}

weather_files![
    "clear-day.svg",
    "clear-night.svg",
    "clear-night-new.svg",
    "clear-night-waxing-crescent.svg",
    "clear-night-first-quarter.svg",
    "clear-night-waxing-gibbous.svg",
    "clear-night-full.svg",
    "clear-night-waning-gibbous.svg",
    "clear-night-last-quarter.svg",
    "clear-night-waning-crescent.svg",
    "clear-sunrise.svg",
    "clear-sunset.svg",
    "cloudy.svg",
    "fog.svg",
    "graupel.svg",
    "partly_cloudy-day.svg",
    "partly_cloudy-night.svg",
    "partly_cloudy-night-new.svg",
    "partly_cloudy-night-waxing-crescent.svg",
    "partly_cloudy-night-first-quarter.svg",
    "partly_cloudy-night-waxing-gibbous.svg",
    "partly_cloudy-night-full.svg",
    "partly_cloudy-night-waning-gibbous.svg",
    "partly_cloudy-night-last-quarter.svg",
    "partly_cloudy-night-waning-crescent.svg",
    "partly_cloudy-sunrise.svg",
    "partly_cloudy-sunset.svg",
    "rain.svg",
    "severe.svg",
    "showers-day.svg",
    "showers-night.svg",
    "showers-night-new.svg",
    "showers-night-waxing-crescent.svg",
    "showers-night-first-quarter.svg",
    "showers-night-waxing-gibbous.svg",
    "showers-night-full.svg",
    "showers-night-waning-gibbous.svg",
    "showers-night-last-quarter.svg",
    "showers-night-waning-crescent.svg",
    "sleet.svg",
    "snow.svg",
    "thunderstorm.svg",
    "unknown.svg",
];

/// The night files with the moon, in the order of `Phase::ALL`.
const CLEAR_NIGHT: [&str; 8] = [
    "clear-night-new.svg",
    "clear-night-waxing-crescent.svg",
    "clear-night-first-quarter.svg",
    "clear-night-waxing-gibbous.svg",
    "clear-night-full.svg",
    "clear-night-waning-gibbous.svg",
    "clear-night-last-quarter.svg",
    "clear-night-waning-crescent.svg",
];

const PARTLY_CLOUDY_NIGHT: [&str; 8] = [
    "partly_cloudy-night-new.svg",
    "partly_cloudy-night-waxing-crescent.svg",
    "partly_cloudy-night-first-quarter.svg",
    "partly_cloudy-night-waxing-gibbous.svg",
    "partly_cloudy-night-full.svg",
    "partly_cloudy-night-waning-gibbous.svg",
    "partly_cloudy-night-last-quarter.svg",
    "partly_cloudy-night-waning-crescent.svg",
];

const SHOWERS_NIGHT: [&str; 8] = [
    "showers-night-new.svg",
    "showers-night-waxing-crescent.svg",
    "showers-night-first-quarter.svg",
    "showers-night-waxing-gibbous.svg",
    "showers-night-full.svg",
    "showers-night-waning-gibbous.svg",
    "showers-night-last-quarter.svg",
    "showers-night-waning-crescent.svg",
];

/// The bytes of the icon file `name`, or none for a name that is not one
/// of sundog's icons.
pub fn bytes(name: &str) -> Option<&'static [u8]> {
    WEATHER
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, bytes)| *bytes)
}

/// The file of a condition that looks the same at every time of day,
/// because its cloud hides the sky; none for those that show the sky.
fn covered(condition: Condition) -> Option<&'static str> {
    match condition {
        Condition::Clear | Condition::PartlyCloudy | Condition::Showers => None,
        Condition::Cloudy => Some("cloudy.svg"),
        Condition::Fog => Some("fog.svg"),
        Condition::Rain => Some("rain.svg"),
        Condition::Snow => Some("snow.svg"),
        Condition::Sleet => Some("sleet.svg"),
        Condition::Graupel => Some("graupel.svg"),
        Condition::Thunderstorm => Some("thunderstorm.svg"),
        Condition::Severe => Some("severe.svg"),
        Condition::Unknown => Some(UNKNOWN),
    }
}

/// The file of an hourly or a daily entry, by its condition and whether it
/// is of the day. A daily entry is of the day period, so it is always shown
/// by day. These night files show no moon: an hour ahead has its own moon,
/// which the strip of hours does not work out.
pub fn entry(condition: Condition, is_day: bool) -> &'static str {
    if let Some(file) = covered(condition) {
        return file;
    }
    match (condition, is_day) {
        (Condition::Clear, true) => "clear-day.svg",
        (Condition::Clear, false) => "clear-night.svg",
        (Condition::PartlyCloudy, true) => "partly_cloudy-day.svg",
        (Condition::PartlyCloudy, false) => "partly_cloudy-night.svg",
        (_, true) => "showers-day.svg",
        (_, false) => "showers-night.svg",
    }
}

/// The file of the current conditions, by their condition, where the sun
/// stands at the place now, and the phase of the moon seen there. Showers
/// have no file with the sun at the horizon, and within half an hour of
/// sunrise or sunset the sun is up or nearly so, so they show their day
/// file then.
pub fn current(condition: Condition, time: TimeOfDay, phase: Phase) -> &'static str {
    if let Some(file) = covered(condition) {
        return file;
    }
    let moon = phase.index();
    match (condition, time) {
        (Condition::Clear, TimeOfDay::Day) => "clear-day.svg",
        (Condition::Clear, TimeOfDay::Sunrise) => "clear-sunrise.svg",
        (Condition::Clear, TimeOfDay::Sunset) => "clear-sunset.svg",
        (Condition::Clear, TimeOfDay::Night) => CLEAR_NIGHT[moon],
        (Condition::PartlyCloudy, TimeOfDay::Day) => "partly_cloudy-day.svg",
        (Condition::PartlyCloudy, TimeOfDay::Sunrise) => "partly_cloudy-sunrise.svg",
        (Condition::PartlyCloudy, TimeOfDay::Sunset) => "partly_cloudy-sunset.svg",
        (Condition::PartlyCloudy, TimeOfDay::Night) => PARTLY_CLOUDY_NIGHT[moon],
        (_, TimeOfDay::Night) => SHOWERS_NIGHT[moon],
        (_, TimeOfDay::Day | TimeOfDay::Sunrise | TimeOfDay::Sunset) => "showers-day.svg",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{overlay, overlay_names, v02};
    use std::collections::BTreeSet;

    fn condition(name: &str) -> Condition {
        *Condition::ALL
            .iter()
            .find(|c| c.name() == name)
            .unwrap_or_else(|| panic!("{name}"))
    }

    fn time_of_day(name: &str) -> TimeOfDay {
        [
            TimeOfDay::Day,
            TimeOfDay::Sunrise,
            TimeOfDay::Sunset,
            TimeOfDay::Night,
        ]
        .into_iter()
        .find(|t| t.name() == name)
        .unwrap_or_else(|| panic!("{name}"))
    }

    fn phase(name: &str) -> Phase {
        *Phase::ALL
            .iter()
            .find(|p| p.name() == name)
            .unwrap_or_else(|| panic!("{name}"))
    }

    /// The files that the expected tables of the current conditions and of
    /// the entries name.
    fn named_in_tables() -> BTreeSet<String> {
        let current = v02::read_tsv("expected/icons/current.tsv");
        let hourly = v02::read_tsv("expected/icons/hourly.tsv");
        current
            .iter()
            .chain(hourly.iter())
            .map(|row| row["file"].clone())
            .collect()
    }

    // The folder of the product's icons holds exactly the files of the
    // expected icon set, byte for byte. Each of them is built into the
    // binary with those same bytes, and nothing else is. Every file that
    // the expected tables name is one of them, and each of them is named
    // there, so no icon is missing and none is left over.
    #[test]
    fn the_icons_built_in_are_the_expected_files_byte_for_byte() {
        let expected = overlay_names("icons/weather");
        assert_eq!(expected.len(), 43);
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons/weather");
        let mut shipped: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        shipped.sort();
        assert_eq!(shipped, expected);

        let built: BTreeSet<&str> = WEATHER.iter().map(|(name, _)| *name).collect();
        assert_eq!(built.len(), WEATHER.len(), "a file is built in twice");
        assert_eq!(
            built,
            expected.iter().map(String::as_str).collect::<BTreeSet<_>>()
        );
        for name in &expected {
            let want = std::fs::read(overlay(&format!("icons/weather/{name}"))).unwrap();
            let on_disk = std::fs::read(format!("{folder}/{name}")).unwrap();
            assert!(
                on_disk == want,
                "{name} in data/ differs from the expected file"
            );
            assert!(
                bytes(name) == Some(want.as_slice()),
                "{name} built in differs from the expected file"
            );
        }

        let named = named_in_tables();
        assert_eq!(
            named,
            expected.iter().cloned().collect::<BTreeSet<_>>(),
            "the tables and the icon set name different files"
        );
    }

    // Each condition by day and by night gives the file of the expected
    // table of the entries, for the strip of hours and the row of days.
    #[test]
    fn each_entry_gives_the_file_of_its_condition_by_day_or_night() {
        let rows = v02::read_tsv("expected/icons/hourly.tsv");
        assert_eq!(rows.len(), 2 * Condition::ALL.len());
        for row in rows {
            let is_day = row["is_day"] == "true";
            assert_eq!(
                entry(condition(&row["condition"]), is_day),
                row["file"],
                "{} {}",
                row["condition"],
                row["is_day"]
            );
        }
    }

    // Each condition at each time of day and in each phase of the moon
    // gives the file of the expected table of the current conditions.
    #[test]
    fn each_current_condition_gives_its_file_by_time_of_day_and_moon() {
        let rows = v02::read_tsv("expected/icons/current.tsv");
        assert_eq!(rows.len(), Condition::ALL.len() * 4 * 8);
        for row in rows {
            assert_eq!(
                current(
                    condition(&row["condition"]),
                    time_of_day(&row["version"]),
                    phase(&row["phase"]),
                ),
                row["file"],
                "{} {} {}",
                row["condition"],
                row["version"],
                row["phase"]
            );
        }
    }
}
