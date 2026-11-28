//! The sun and the moon as a place sees them, computed on the device with
//! no request, since the weather service gives neither.
//!
//! The sun times follow the General Solar Position Calculations, a short
//! method after Jean Meeus that is accurate to about a minute; the panel
//! only needs to know whether the sun is up, near the horizon or down. The moon's phase comes from the
//! mean length of the lunar month, counted from a known new moon. Both are
//! plain arithmetic on the moment and the coordinates, so the panel can
//! work them out again at every tick without waiting on anything.

use std::f64::consts::PI;

use crate::time::{Date, Time};

/// The sun's zenith angle at sunrise and sunset, in degrees. It is more than
/// 90° because the air bends the light over the horizon, and the sun counts
/// as risen when its upper edge shows, not its centre.
const ZENITH_DEGREES: f64 = 90.833;

/// How far a moment may be from a sunrise or a sunset, before or after,
/// and still show the sun at the horizon.
const WINDOW_SECONDS: f64 = 1800.0;

/// A new moon, 2000-01-06 18:14:00 UTC, as seconds since 1970.
const NEW_MOON_2000: i64 = 947_182_440;

/// The mean time from one new moon to the next, in days.
const SYNODIC_MONTH_DAYS: f64 = 29.530588853;

/// The sun on one date at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SunDay {
    /// The sun rises and sets. Both are in minutes after 00:00 UTC of the
    /// date, and may fall below 0 or above 1440 when the event is on the
    /// UTC day before or after.
    Normal { sunrise: f64, sunset: f64 },
    /// The sun stays below the horizon all day.
    PolarNight,
    /// The sun stays above the horizon all day.
    PolarDay,
}

impl SunDay {
    /// The name of the state, as the tests and the log write it.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            SunDay::Normal { .. } => "normal",
            SunDay::PolarNight => "polar_night",
            SunDay::PolarDay => "polar_day",
        }
    }
}

/// The date that a moment falls on by the sun of a place: the UTC date of
/// the moment moved by the longitude at 15° an hour. Each such date holds
/// one solar noon of the place, so a place far east, such as Guam, gets
/// the sunrise of a date on the UTC date before.
pub fn solar_date(moment: Time, longitude: f64) -> Date {
    let seconds = moment.unix() as f64 + longitude / 15.0 * 3600.0;
    Date::from_days((seconds / 86_400.0).floor() as i64)
}

/// The sunrise and sunset of `date` at the place, latitude and longitude in
/// degrees, north and east positive.
pub fn sun_day(latitude: f64, longitude: f64, date: Date) -> SunDay {
    // The fractional year, in radians, at the mean solar noon of the place.
    let gamma = 2.0 * PI / date.days_in_year() as f64
        * (date.day_of_year() as f64 - 1.0 - longitude / 360.0);
    // How far the sun runs ahead of or behind the clock, in minutes, and
    // its declination, in radians: the Fourier series of the method.
    let eqtime = 229.18
        * (0.000075 + 0.001868 * gamma.cos()
            - 0.032077 * gamma.sin()
            - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());
    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin()
        - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();
    let phi = latitude.to_radians();
    // The cosine of the hour angle at which the sun meets the horizon. Out
    // of range, the sun never meets it that day.
    let x = ZENITH_DEGREES.to_radians().cos() / (phi.cos() * decl.cos()) - phi.tan() * decl.tan();
    if x > 1.0 {
        return SunDay::PolarNight;
    }
    if x < -1.0 {
        return SunDay::PolarDay;
    }
    let ha = x.acos().to_degrees();
    SunDay::Normal {
        sunrise: 720.0 - 4.0 * (longitude + ha) - eqtime,
        sunset: 720.0 - 4.0 * (longitude - ha) - eqtime,
    }
}

/// Where the sun stands for the icon of the current conditions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeOfDay {
    Day,
    /// Within half an hour of a sunrise.
    Sunrise,
    /// Within half an hour of a sunset.
    Sunset,
    Night,
}

impl TimeOfDay {
    /// The name that the expected files use.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            TimeOfDay::Day => "day",
            TimeOfDay::Sunrise => "sunrise",
            TimeOfDay::Sunset => "sunset",
            TimeOfDay::Night => "night",
        }
    }
}

/// The time of day at `moment` at the place. The solar dates before and
/// after are looked at too, because the half hour around a sunrise or a
/// sunset can reach across the end of a date. A sunrise window comes before
/// a sunset window, which only matters where the two meet, near a polar
/// night.
pub fn time_of_day(moment: Time, latitude: f64, longitude: f64) -> TimeOfDay {
    let date = solar_date(moment, longitude);
    let at = moment.unix() as f64;
    let events: Vec<(f64, f64)> = [date.previous_day(), date, date.next_day()]
        .into_iter()
        .filter_map(|day| match sun_day(latitude, longitude, day) {
            SunDay::Normal { sunrise, sunset } => {
                let midnight = (day.to_days() * 86_400) as f64;
                Some((midnight + sunrise * 60.0, midnight + sunset * 60.0))
            }
            SunDay::PolarNight | SunDay::PolarDay => None,
        })
        .collect();
    let near = |event: f64| (at - event).abs() <= WINDOW_SECONDS;
    if events.iter().any(|&(sunrise, _)| near(sunrise)) {
        TimeOfDay::Sunrise
    } else if events.iter().any(|&(_, sunset)| near(sunset)) {
        TimeOfDay::Sunset
    } else if events
        .iter()
        .any(|&(sunrise, sunset)| sunrise + WINDOW_SECONDS < at && at < sunset - WINDOW_SECONDS)
        || sun_day(latitude, longitude, date) == SunDay::PolarDay
    {
        TimeOfDay::Day
    } else {
        TimeOfDay::Night
    }
}

/// The eight phases of the moon, from one new moon to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    New,
    WaxingCrescent,
    FirstQuarter,
    WaxingGibbous,
    Full,
    WaningGibbous,
    LastQuarter,
    WaningCrescent,
}

impl Phase {
    /// The phases in the order the moon goes through them.
    pub const ALL: [Phase; 8] = [
        Phase::New,
        Phase::WaxingCrescent,
        Phase::FirstQuarter,
        Phase::WaxingGibbous,
        Phase::Full,
        Phase::WaningGibbous,
        Phase::LastQuarter,
        Phase::WaningCrescent,
    ];

    /// The name that the icon files and the expected files use.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            Phase::New => "new",
            Phase::WaxingCrescent => "waxing-crescent",
            Phase::FirstQuarter => "first-quarter",
            Phase::WaxingGibbous => "waxing-gibbous",
            Phase::Full => "full",
            Phase::WaningGibbous => "waning-gibbous",
            Phase::LastQuarter => "last-quarter",
            Phase::WaningCrescent => "waning-crescent",
        }
    }

    /// The place of the phase in `ALL`.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The same moon seen from south of the equator, where it is turned
    /// round: a waxing crescent there looks like a waning one in the north.
    /// The new and the full moon look the same either way.
    fn mirrored(self) -> Phase {
        Phase::ALL[(8 - self.index()) % 8]
    }
}

/// The days since the last mean new moon, from 0 up to the length of the
/// month, also for a moment before the new moon that the count starts at.
pub fn moon_age_days(moment: Time) -> f64 {
    let days = (moment.unix() - NEW_MOON_2000) as f64 / 86_400.0;
    days.rem_euclid(SYNODIC_MONTH_DAYS)
}

/// The phase of the moon at `moment`, as the north sees it. Each phase
/// covers an eighth of the month centred on its own moment, hence the half
/// added before rounding down.
pub fn moon_phase(moment: Time) -> Phase {
    let eighths = (moon_age_days(moment) / SYNODIC_MONTH_DAYS * 8.0 + 0.5).floor() as i64;
    Phase::ALL[eighths.rem_euclid(8) as usize]
}

/// The phase of the moon at `moment` as a place at `latitude` sees it:
/// mirrored south of the equator, and as in the north on it.
pub fn phase_seen(moment: Time, latitude: f64) -> Phase {
    let phase = moon_phase(moment);
    if latitude < 0.0 {
        phase.mirrored()
    } else {
        phase
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // These tests compare the sky tables of 0.2 before its revision, which
    // this module still gives.
    use crate::testing::{close, first};
    use crate::time::parse_iso;

    fn moment(text: &str) -> Time {
        parse_iso(text).unwrap_or_else(|| panic!("{text}")).time
    }

    fn date(text: &str) -> Date {
        // The expected files write dates as `YYYY-MM-DD`; midnight UTC of
        // the date gives it back.
        let at = moment(&format!("{text}T00:00:00Z"));
        Date::from_days(at.unix().div_euclid(86_400))
    }

    fn number(text: &str) -> f64 {
        text.parse().unwrap_or_else(|_| panic!("{text}"))
    }

    fn minutes(text: &str) -> Option<f64> {
        (text != "null").then(|| number(text))
    }

    // Each date at Denver, Leadville, Utqiagvik, Pago Pago and Guam has the
    // state of the sun of the expected file, and when the sun rises and
    // sets, its sunrise and sunset in minutes after midnight UTC within the
    // bound of the expected files. A leap day and the last day of a leap
    // year are among the dates, and so are a polar night and a polar day.
    #[test]
    fn each_date_has_its_sunrise_and_sunset() {
        let rows = first::read_tsv("expected/sky/sun.tsv");
        assert!(rows.len() >= 20);
        for row in rows {
            let case = format!("{} {}", row["place"], row["date"]);
            let got = sun_day(
                number(&row["latitude"]),
                number(&row["longitude"]),
                date(&row["date"]),
            );
            assert_eq!(got.name(), row["state"], "{case}");
            let (sunrise, sunset) = match got {
                SunDay::Normal { sunrise, sunset } => (Some(sunrise), Some(sunset)),
                SunDay::PolarNight | SunDay::PolarDay => (None, None),
            };
            for (what, got, expected) in [
                ("sunrise", sunrise, minutes(&row["sunrise_min"])),
                ("sunset", sunset, minutes(&row["sunset_min"])),
            ] {
                match (got, expected) {
                    (Some(got), Some(expected)) => {
                        assert!(close(got, expected), "{case} {what}: {got} != {expected}")
                    }
                    (None, None) => {}
                    _ => panic!("{case} {what}: {got:?} != {expected:?}"),
                }
            }
        }
    }

    // On 2026-11-28 Denver sees the sun rise at 13:58:47Z and set at
    // 23:37:48Z, each cut to the whole second.
    #[test]
    fn denver_sees_the_sun_of_the_mocks_on_november_28() {
        let SunDay::Normal { sunrise, sunset } = sun_day(39.74, -104.99, date("2026-11-28")) else {
            panic!("Denver has a sunrise and a sunset in November");
        };
        let midnight = moment("2026-11-28T00:00:00Z");
        let text = |minutes: f64| midnight.plus((minutes * 60.0).floor() as i64).to_string();
        assert_eq!(text(sunrise), "2026-11-28T13:58:47Z");
        assert_eq!(text(sunset), "2026-11-28T23:37:48Z");
    }

    // Each moment of the expected file, at 29 and 31 minutes on each side
    // of a sunrise and of a sunset, at the events themselves, at solar noon
    // and at solar midnight, has its time of day, and the phase of the moon
    // as that place sees it: mirrored at Pago Pago, south of the equator.
    #[test]
    fn each_moment_has_its_time_of_day_and_the_phase_seen_there() {
        let rows = first::read_tsv("expected/sky/versions.tsv");
        assert!(rows.len() >= 200);
        let mut mirrored = 0;
        for row in rows {
            let case = format!("{} {}", row["place"], row["moment"]);
            let at = moment(&row["moment"]);
            let latitude = number(&row["latitude"]);
            let longitude = number(&row["longitude"]);
            assert_eq!(
                time_of_day(at, latitude, longitude).name(),
                row["version"],
                "{case}"
            );
            assert_eq!(phase_seen(at, latitude).name(), row["phase"], "{case}");
            if latitude < 0.0 && moon_phase(at) != phase_seen(at, latitude) {
                mirrored += 1;
            }
        }
        assert!(mirrored > 0, "no row shows a mirrored phase");
    }

    // Each moment of the expected file, from every midnight of the end of
    // 2026 to the minutes on each side of each phase boundary, has its age
    // of the moon within the bound of the expected files and its phase.
    #[test]
    fn each_moment_has_its_moon_age_and_phase() {
        let rows = first::read_tsv("expected/sky/moon.tsv");
        assert!(rows.len() >= 50);
        for row in rows {
            let at = moment(&row["moment"]);
            let age = moon_age_days(at);
            let expected = number(&row["age_days"]);
            assert!(
                close(age, expected),
                "{}: {age} != {expected}",
                row["moment"]
            );
            assert_eq!(moon_phase(at).name(), row["phase"], "{}", row["moment"]);
        }
    }

    // A moment before the new moon that the count starts from still has an
    // age between 0 and a month, so its phase is one of the eight.
    #[test]
    fn a_moment_before_2000_has_an_age_within_one_month() {
        let age = moon_age_days(moment("1999-12-31T00:00:00Z"));
        assert!((0.0..SYNODIC_MONTH_DAYS).contains(&age), "{age}");
    }

    // The mirror swaps each waxing phase with its waning twin and keeps the
    // new and the full moon; a place on the equator is not mirrored.
    #[test]
    fn the_south_sees_the_moon_turned_round() {
        let pairs = [
            (Phase::New, Phase::New),
            (Phase::WaxingCrescent, Phase::WaningCrescent),
            (Phase::FirstQuarter, Phase::LastQuarter),
            (Phase::WaxingGibbous, Phase::WaningGibbous),
            (Phase::Full, Phase::Full),
        ];
        for (north, south) in pairs {
            assert_eq!(north.mirrored(), south);
            assert_eq!(south.mirrored(), north);
        }
        let at = moment("2026-11-20T00:00:00Z");
        assert_eq!(phase_seen(at, 0.0), moon_phase(at));
    }
}
