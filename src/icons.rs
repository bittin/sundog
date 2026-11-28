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

use crate::provider::alerts::Level;
use crate::provider::{BroadCondition, Condition};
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

/// The small glyphs of the popup: one-colour SVG files of 24 by 24 in
/// `data/icons/glyphs/`, drawn with `currentColor` so that the view gives
/// them the colour of the text around them. They are built in for the same
/// reason as the weather icons: a theme's named icons differ from one icon
/// theme to the next.
pub mod glyphs {
    macro_rules! glyph {
        ($name:literal) => {
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/data/icons/glyphs/",
                $name,
                "-symbolic.svg"
            ))
        };
    }

    /// The warning triangle at the start of an alert card's top line.
    pub const WARNING: &[u8] = glyph!("warning");
    /// The chevron after a text that opens something below it.
    pub const CHEVRON_DOWN: &[u8] = glyph!("chevron-down");
    /// The chevron after a text that closes what is open above it.
    pub const CHEVRON_UP: &[u8] = glyph!("chevron-up");
}

/// The "!" badge that marks an active weather alert on the panel's icon: a
/// disc in the bottom right corner of the 64 by 64 box, with a white stroke
/// and dot drawn as shapes, so that no font is needed. `FILL` is the colour
/// of the alert's level and `RING` the colour of the panel behind the icon.
const BADGE: &str = concat!(
    r##"<g><circle cx="49" cy="49" r="13" fill="FILL" stroke="RING" stroke-width="4"/>"##,
    r##"<path d="M49 42v8" fill="none" stroke="#FFFFFF" stroke-width="5" stroke-linecap="round"/>"##,
    r##"<circle cx="49" cy="56" r="2.6" fill="#FFFFFF"/></g>"##,
);

/// The colour of the badge's disc for an alert of `level`. The colours are
/// fixed rather than the theme's, so that a level reads the same on every
/// panel: red for the levels that call for action, amber for `moderate`,
/// grey below that.
pub fn badge_fill(level: Level) -> &'static str {
    match level {
        Level::Extreme | Level::Severe => "#E5484D",
        Level::Moderate => "#E9A90F",
        Level::Minor | Level::Unknown => "#8A8A8A",
    }
}

/// A colour of the theme, with channels from 0 to 1, as `#RRGGBB`: each
/// channel times 255, rounded with halves up and held to 0 to 255.
pub fn hex_colour(red: f32, green: f32, blue: f32) -> String {
    let channel = |c: f32| (f64::from(c) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        channel(red),
        channel(green),
        channel(blue)
    )
}

/// The bytes of an icon file with the badge drawn over it, in the colour
/// `fill` with a ring of the colour `ring`, so that the badge stands out of
/// the icon as if cut out of it. The badge goes in right before the last
/// `</svg>`, so that it is drawn last, over everything else; a file with
/// no `</svg>` is given back as it is.
pub fn badged(file: &[u8], fill: &str, ring: &str) -> Vec<u8> {
    let Some(end) = file.windows(6).rposition(|w| w == b"</svg>") else {
        return file.to_vec();
    };
    let badge = BADGE.replace("FILL", fill).replace("RING", ring);
    let mut out = Vec::with_capacity(file.len() + badge.len() + 1);
    out.extend_from_slice(&file[..end]);
    out.extend_from_slice(badge.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(&file[end..]);
    out
}

/// The file of a condition that looks the same at every time of day,
/// because its cloud hides the sky; none for those that show the sky. The
/// files here were drawn for the coarser set of conditions, so each
/// condition takes the file of the broad condition it refines.
fn covered(condition: BroadCondition) -> Option<&'static str> {
    match condition {
        BroadCondition::Clear | BroadCondition::PartlyCloudy | BroadCondition::Showers => None,
        BroadCondition::Cloudy => Some("cloudy.svg"),
        BroadCondition::Fog => Some("fog.svg"),
        BroadCondition::Rain => Some("rain.svg"),
        BroadCondition::Snow => Some("snow.svg"),
        BroadCondition::Sleet => Some("sleet.svg"),
        BroadCondition::Graupel => Some("graupel.svg"),
        BroadCondition::Thunderstorm => Some("thunderstorm.svg"),
        BroadCondition::Severe => Some("severe.svg"),
        BroadCondition::Unknown => Some(UNKNOWN),
    }
}

/// The file of an hourly or a daily entry, by its condition and whether it
/// is of the day. A daily entry is of the day period, so it is always shown
/// by day. These night files show no moon: an hour ahead has its own moon,
/// which the strip of hours does not work out.
pub fn entry(condition: Condition, is_day: bool) -> &'static str {
    let condition = condition.broad();
    if let Some(file) = covered(condition) {
        return file;
    }
    match (condition, is_day) {
        (BroadCondition::Clear, true) => "clear-day.svg",
        (BroadCondition::Clear, false) => "clear-night.svg",
        (BroadCondition::PartlyCloudy, true) => "partly_cloudy-day.svg",
        (BroadCondition::PartlyCloudy, false) => "partly_cloudy-night.svg",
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
    let condition = condition.broad();
    if let Some(file) = covered(condition) {
        return file;
    }
    let moon = phase.index();
    match (condition, time) {
        (BroadCondition::Clear, TimeOfDay::Day) => "clear-day.svg",
        (BroadCondition::Clear, TimeOfDay::Sunrise) => "clear-sunrise.svg",
        (BroadCondition::Clear, TimeOfDay::Sunset) => "clear-sunset.svg",
        (BroadCondition::Clear, TimeOfDay::Night) => CLEAR_NIGHT[moon],
        (BroadCondition::PartlyCloudy, TimeOfDay::Day) => "partly_cloudy-day.svg",
        (BroadCondition::PartlyCloudy, TimeOfDay::Sunrise) => "partly_cloudy-sunrise.svg",
        (BroadCondition::PartlyCloudy, TimeOfDay::Sunset) => "partly_cloudy-sunset.svg",
        (BroadCondition::PartlyCloudy, TimeOfDay::Night) => PARTLY_CLOUDY_NIGHT[moon],
        (_, TimeOfDay::Night) => SHOWERS_NIGHT[moon],
        (_, TimeOfDay::Day | TimeOfDay::Sunrise | TimeOfDay::Sunset) => "showers-day.svg",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // These tests compare the icon set of 0.2 before its revision, which
    // the files and the functions of this module still give.
    use crate::testing::TWELVE_CONDITIONS;
    use crate::testing::first::{overlay, overlay_names, read_tsv};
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
        let current = read_tsv("expected/icons/current.tsv");
        let hourly = read_tsv("expected/icons/hourly.tsv");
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

    /// The one of the earlier twelve conditions that `condition` refines.
    fn earlier(condition: Condition) -> Condition {
        TWELVE_CONDITIONS
            .map(|name| Condition::from_name(name).unwrap())
            .into_iter()
            .find(|c| c.broad() == condition.broad())
            .unwrap()
    }

    // Each of the earlier twelve conditions by day and by night gives the
    // file of the expected table of the entries, for the strip of hours and
    // the row of days. Every other condition gives the file of the earlier
    // condition it refines, at every time of day and phase of the moon, so
    // the panel shows what it showed before the set grew.
    #[test]
    fn each_entry_gives_the_file_of_its_condition_by_day_or_night() {
        for condition in Condition::ALL {
            let before = earlier(condition);
            for is_day in [true, false] {
                assert_eq!(entry(condition, is_day), entry(before, is_day));
            }
            for time in [
                TimeOfDay::Day,
                TimeOfDay::Sunrise,
                TimeOfDay::Sunset,
                TimeOfDay::Night,
            ] {
                for phase in Phase::ALL {
                    assert_eq!(
                        current(condition, time, phase),
                        current(before, time, phase)
                    );
                }
            }
        }
        assert_eq!(entry(Condition::MostlyClear, true), "partly_cloudy-day.svg");
        assert_eq!(entry(Condition::Blizzard, false), "snow.svg");

        let rows = read_tsv("expected/icons/hourly.tsv");
        assert_eq!(rows.len(), 2 * TWELVE_CONDITIONS.len());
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
        let rows = read_tsv("expected/icons/current.tsv");
        assert_eq!(rows.len(), TWELVE_CONDITIONS.len() * 4 * 8);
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

    // Each row of the expected badge table: the icon file with the badge of
    // its level, ringed in a dark and a light panel background, gives the
    // expected file byte for byte, and the channels of the row give its
    // ring text. The background of libcosmic's default dark theme gives the
    // dark ring of the table. The levels share three fills: red above
    // `moderate`, amber for it, grey below.
    #[test]
    fn each_icon_with_the_badge_of_each_level_gives_its_file() {
        let rows = read_tsv("expected/icons/badges.tsv");
        assert_eq!(rows.len(), 30);
        let base = cosmic::Theme::dark().cosmic().bg_color();
        assert_eq!(hex_colour(base.red, base.green, base.blue), "#1B1B1B");
        let mut rings = BTreeSet::new();
        for row in &rows {
            let channel = |name: &str| row[name].parse::<f32>().unwrap();
            let channels = (
                channel("ring_red"),
                channel("ring_green"),
                channel("ring_blue"),
            );
            let ring = hex_colour(channels.0, channels.1, channels.2);
            assert_eq!(ring, row["ring"]);
            rings.insert(ring.clone());
            let level = Level::from_name(&row["level"]).unwrap();
            let got = badged(bytes(&row["icon"]).unwrap(), badge_fill(level), &ring);
            let expected =
                std::fs::read(overlay(&format!("expected/icons/badge/{}", row["file"]))).unwrap();
            assert!(got == expected, "{}", row["file"]);
        }
        assert_eq!(rings.len(), 2);
        let fills: BTreeSet<_> = Level::ALL.iter().map(|&l| badge_fill(l)).collect();
        assert_eq!(fills, BTreeSet::from(["#E5484D", "#E9A90F", "#8A8A8A"]));
        assert_eq!(badge_fill(Level::Moderate), "#E9A90F");
        assert_eq!(hex_colour(-0.5, 0.0, 2.0), "#0000FF");
    }
}
