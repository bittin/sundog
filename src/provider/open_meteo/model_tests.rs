//! Tests of the model made from Open-Meteo answers: the hours and the
//! current conditions, the days, the periods and the weather codes, each
//! against the expected models of the recorded and derived answers.

use super::answer;
use super::model::{day_flags, model};
use super::request::LIFETIME_SECONDS;
use super::wmo;
use crate::icons;
use crate::provider::{Answer, Condition, Forecast, Source};
use crate::testing::to_json;
use crate::testing::v02::{expected, read_tsv, recorded};
use crate::time::{OffsetTime, Time, parse_http_date, parse_iso};

/// The four recorded places and the UTC offset of each answer.
const PLACES: [(&str, i64); 4] = [
    ("denver", -25_200),
    ("leadville", -25_200),
    ("london", 0),
    ("wellington", 46_800),
];

/// The time of the `Date` header of a recorded answer, when it arrived.
fn date_of(file: &str) -> Time {
    parse_http_date(&recorded(file).meta["date"]).unwrap()
}

/// The model of a recorded answer at `now`, the answer fetched at its
/// `Date` and fresh for the provider's lifetime.
fn model_at(file: &str, now: Time) -> Forecast {
    let recorded = recorded(file);
    let body = answer::read(&recorded.body).unwrap();
    let fetched_at = date_of(file);
    let answer = Answer {
        body: recorded.body,
        fetched_at,
        fresh_until: fetched_at.plus(LIFETIME_SECONDS),
    };
    model(&body, &answer, now)
}

/// The model of a recorded answer at the moment it arrived.
fn model_of(file: &str) -> Forecast {
    model_at(file, date_of(file))
}

fn instant(text: &str) -> Time {
    parse_iso(text).unwrap().time
}

/// The models of the four recorded places at their own `Date`, with the
/// expected model of each.
fn places() -> Vec<(&'static str, i64, Forecast, serde_json::Value)> {
    PLACES
        .iter()
        .map(|&(place, offset)| {
            let model = model_of(&format!("om/{place}/forecast"));
            let want = expected(&format!("expected/om/{place}/model.json"));
            (place, offset, model, want)
        })
        .collect()
}

/// The Denver answer at 02:30 local of the next day, long after it was
/// fetched, with its expected model.
fn denver_later() -> (Forecast, serde_json::Value) {
    let model = model_at("om/denver/forecast", instant("2026-12-08T09:30:00Z"));
    (model, expected("expected/om/denver/model-later.json"))
}

/// The derived answers with absent values, each at the `Date` of its
/// answer, with its expected model.
fn derived() -> Vec<(&'static str, Forecast, serde_json::Value)> {
    [
        "null-values",
        "wrong-types",
        "no-is-day",
        "all-night",
        "summer-time-change",
    ]
    .into_iter()
    .map(|name| {
        let model = model_of(&format!("om/derived/{name}"));
        let want = expected(&format!("expected/om/derived/{name}.json"));
        (name, model, want)
    })
    .collect()
}

/// Fails unless the named parts of the model match those of the expected
/// model field by field.
fn assert_parts(case: &str, model: &Forecast, want: &serde_json::Value, parts: &[&str]) {
    let got = to_json(model);
    for part in parts {
        let mut path = part.split('.');
        let (mut g, mut w) = (&got, want);
        for key in path.by_ref() {
            g = &g[key];
            w = &w[key];
        }
        let mut out = Vec::new();
        crate::testing::differences(g, w, &format!("{case} {part}"), &mut out);
        assert!(out.is_empty(), "{}", out.join("\n"));
    }
}

/// The hourly entry of a model that starts at `start`.
fn hour_at<'a>(model: &'a Forecast, start: &str) -> &'a crate::provider::HourlyEntry {
    let start = instant(start);
    model
        .hourly
        .entries
        .iter()
        .find(|e| e.start == start)
        .unwrap_or_else(|| panic!("no hour at {start}"))
}

fn period_names(model: &Forecast) -> Vec<&str> {
    model
        .daily
        .periods
        .iter()
        .map(|p| p.name.as_deref().unwrap())
        .collect()
}

// Each recorded place, at the time its answer arrived, gives the hourly
// entries and the current conditions of its expected model field by field.
// The first hour is the one that holds now, its instant the local time less
// the answer's offset; the current conditions are a forecast with no
// station and take the chance and the snow of that hour; snow is ten times
// the service's cm; the forecast counts as made when it was fetched.
#[test]
fn each_recorded_place_gives_its_hours_and_current_conditions() {
    for (place, _, model, want) in places() {
        assert_parts(
            place,
            &model,
            &want,
            &["now", "time_zone", "nearby", "current", "hourly"],
        );
        let first = &model.hourly.entries[0];
        assert_eq!(first.start, instant("2026-12-08T02:00:00Z"), "{place}");
        assert!(first.start <= model.now && model.now < first.end, "{place}");
        let current = model.current.as_ref().unwrap();
        assert_eq!(current.source, Source::Forecast, "{place}");
        assert_eq!(current.station, None, "{place}");
        assert_eq!(current.precip_chance_pct, first.precip_chance_pct);
        assert_eq!(current.snow_mm, first.snow_mm, "{place}");
        assert_eq!(model.hourly.issued_at, Some(model.hourly.fetched_at));
        assert_eq!(model.daily.issued_at, Some(model.daily.fetched_at));
    }

    // Denver at 19:29 local: the current conditions are those of the
    // quarter hour from 19:15. In Leadville, the place with snow, an hour
    // of snow holds ten times the cm that the service gave.
    let mut places = places();
    let (_, _, denver, _) = places.remove(0);
    let current = denver.current.as_ref().unwrap();
    assert_eq!(current.time, instant("2026-12-07T19:15:00-07:00"));
    let (_, _, leadville, _) = places.remove(0);
    let body = answer::read(&recorded("om/leadville/forecast").body).unwrap();
    let snow = |row| body.hourly.number("snowfall", row);
    let hours = &leadville.hourly.entries;
    let snowy = (0..body.hourly.times.len())
        .find(|&row| {
            snow(row).is_some_and(|cm| cm > 0.0)
                && hours.iter().any(|e| e.start == body.hourly.times[row].time)
        })
        .expect("an hour with snow");
    let start = body.hourly.times[snowy].time;
    let entry = hours.iter().find(|e| e.start == start).unwrap();
    let cm = snow(snowy).unwrap();
    assert!((entry.snow_mm.unwrap() - cm * 10.0).abs() < 1e-9);
}

// Each hour of each recorded place takes its dew point and its amount of
// precipitation from its own row, the amount as the service gave it in mm
// of water and not scaled as the snowfall is, and the words of its code as
// the words of the hour. In `null-values` the hour that holds now has no
// dew point, no amount and no words. The current conditions of every
// model have none of the three.
#[test]
fn each_hour_has_the_dew_point_amount_and_words_of_its_row() {
    let mut wet = 0;
    for (place, _, model, _) in places() {
        let file = format!("om/{place}/forecast");
        let body = answer::read(&recorded(&file).body).unwrap();
        for entry in &model.hourly.entries {
            let row = body
                .hourly
                .times
                .iter()
                .position(|t| t.time == entry.start)
                .unwrap();
            assert_eq!(
                entry.dew_point_c,
                body.hourly.number("dew_point_2m", row),
                "{place}"
            );
            let amount = body.hourly.number("precipitation", row);
            assert_eq!(entry.precip_mm, amount, "{place} {}", entry.start);
            wet += usize::from(amount.is_some_and(|mm| mm > 0.0));
            assert_eq!(entry.short_text, entry.condition_text, "{place}");
        }
    }
    assert!(wet > 0);
    let (_, nulls, _) = derived()
        .into_iter()
        .find(|(name, ..)| *name == "null-values")
        .unwrap();
    let now = nulls
        .hourly
        .entries
        .iter()
        .find(|e| e.start <= nulls.now && nulls.now < e.end)
        .unwrap();
    assert_eq!(
        (now.dew_point_c, now.precip_mm, now.short_text.as_deref()),
        (None, None, None)
    );
    let models = places()
        .into_iter()
        .map(|p| p.2)
        .chain(derived().into_iter().map(|d| d.1));
    for model in models {
        let current = crate::testing::to_json(model.current.as_ref().unwrap());
        for key in ["dew_point_c", "precip_mm", "short_text"] {
            assert!(current.get(key).is_none(), "{key}: {current}");
        }
    }
}

// Wellington's answer is 13 hours ahead of UTC: its hour of 15:00 local on
// 8 December starts at 02:00 UTC that day, and Denver's hour of 19:00 local
// on 7 December, 7 hours behind, at 02:00 UTC on 8 December too.
#[test]
fn the_instant_of_a_local_hour_takes_away_the_offset() {
    let wellington = model_of("om/wellington/forecast");
    hour_at(&wellington, "2026-12-08T15:00:00+13:00");
    assert_eq!(
        instant("2026-12-08T15:00:00+13:00"),
        instant("2026-12-08T02:00:00Z")
    );
    let denver = model_of("om/denver/forecast");
    let hour = hour_at(&denver, "2026-12-07T19:00:00-07:00");
    assert_eq!(hour.start, instant("2026-12-08T02:00:00Z"));
    assert_eq!(hour.end, instant("2026-12-08T03:00:00Z"));
}

// The Denver answer read at 02:30 local of the next day gives the hours
// from 02:00 local, the current chance and snow of that hour, and an
// answer that is no longer fresh, all as its expected model has them.
#[test]
fn a_later_now_starts_the_hours_at_the_hour_that_holds_it() {
    let (model, want) = denver_later();
    assert_parts("later", &model, &want, &["now", "current", "hourly"]);
    let first = &model.hourly.entries[0];
    assert_eq!(first.start, instant("2026-12-08T02:00:00-07:00"));
    let current = model.current.as_ref().unwrap();
    assert_eq!(current.precip_chance_pct, first.precip_chance_pct);
    assert_eq!(current.snow_mm, first.snow_mm);
    assert!(model.hourly.fresh_until < model.now);
}

// Each derived answer with absent or odd values gives the hours and the
// current conditions of its expected model. An hour with no day flag takes
// that of the nearest hour before it that has one: in `null-values` the
// 08:00 hour of 8 December and in `wrong-types` the hours of 20:00 and
// 21:00 local are night. With no flag anywhere every hour and the current
// conditions are day; with every flag 0 they are night.
#[test]
fn each_derived_answer_gives_its_hours_and_current_conditions() {
    for (name, model, want) in derived() {
        assert_parts(name, &model, &want, &["now", "current", "hourly"]);
        match name {
            "null-values" => {
                assert!(!hour_at(&model, "2026-12-08T08:00:00-07:00").is_day);
                assert!(hour_at(&model, "2026-12-08T09:00:00-07:00").is_day);
            }
            "wrong-types" => {
                assert!(!hour_at(&model, "2026-12-07T20:00:00-07:00").is_day);
                assert!(!hour_at(&model, "2026-12-07T21:00:00-07:00").is_day);
            }
            "no-is-day" => {
                assert!(model.hourly.entries.iter().all(|e| e.is_day));
                assert!(model.current.as_ref().unwrap().is_day);
            }
            "all-night" => {
                assert!(model.hourly.entries.iter().all(|e| !e.is_day));
                assert!(!model.current.as_ref().unwrap().is_day);
            }
            _ => {}
        }
    }
}

// The Denver answer with the day flags of its first hours taken out, in
// memory: those hours have no hour with a flag before them, so each takes
// the flag of the first later hour that has one. That hour is at night
// both when only the first night hours lose their flag and when the
// flags of the whole first day up to the evening go, so those hours are
// night, not day; every later hour keeps its own flag.
#[test]
fn hours_with_no_day_flag_before_them_take_the_first_later_flag() {
    let recorded = recorded("om/denver/forecast");
    let whole = answer::read(&recorded.body).unwrap();
    let flags = day_flags(&whole.hourly);
    for blanked in [3, 20] {
        assert!(!flags[blanked], "the first later flag is not at night");
        let mut value: serde_json::Value = serde_json::from_slice(&recorded.body).unwrap();
        let is_day = value["hourly"]["is_day"].as_array_mut().unwrap();
        for flag in &mut is_day[..blanked] {
            *flag = serde_json::Value::Null;
        }
        let body = answer::read(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(body.hourly.is_day(0), None);
        let filled = day_flags(&body.hourly);
        assert_eq!(filled.len(), flags.len());
        assert!(filled[..blanked].iter().all(|day| !day), "{blanked}");
        assert_eq!(filled[blanked..], flags[blanked..], "{blanked}");
    }
}

// An answer across the change to summer time keeps its one offset: the
// local hours 02:00 and 03:00 of 14 March 2027, which the time zone's own
// rules would skip and shift, are 09:00 and 10:00 UTC, one hour apart, and
// every hour starts one hour after the one before it.
#[test]
fn the_hours_across_a_change_of_summer_time_keep_the_one_offset() {
    let model = model_of("om/derived/summer-time-change");
    let two = hour_at(&model, "2027-03-14T09:00:00Z");
    let three = hour_at(&model, "2027-03-14T10:00:00Z");
    assert_eq!(three.start.seconds_since(two.start), 3600);
    for pair in model.hourly.entries.windows(2) {
        assert_eq!(pair[1].start.seconds_since(pair[0].start), 3600);
    }
}

// Each recorded place and the later Denver model give the daily entries of
// their expected models field by field: each from local midnight to the
// next, with the day's code, maximum and minimum, the feels-like range and
// the mean humidity of all the hours of that date, and no wind direction.
// Today's entry stays while today lasts and is gone once the next local
// midnight has passed.
#[test]
fn each_answer_gives_its_daily_entries() {
    for (place, offset, model, want) in places() {
        assert_parts(place, &model, &want, &["daily.entries"]);
        let first = &model.daily.entries[0];
        let today = OffsetTime {
            time: model.now,
            offset_seconds: offset,
        }
        .local_date();
        assert_eq!(first.date, today, "{place}");
        assert_eq!(first.start, first.date.start_at_offset(offset), "{place}");
        assert_eq!(first.end.seconds_since(first.start), 86_400, "{place}");
        let days = &model.daily.entries;
        assert!(days.iter().all(|e| e.wind_direction_deg.is_none()));
    }
    let (model, want) = denver_later();
    assert_parts("later", &model, &want, &["daily.entries"]);
    assert_eq!(model.daily.entries[0].date.to_string(), "2026-12-08");

    // Denver's 7 December: the feels-like range and the humidity of all
    // 24 hours of that local date, the night hours with the day's.
    let denver = model_of("om/denver/forecast");
    let body = answer::read(&recorded("om/denver/forecast").body).unwrap();
    let hours: Vec<usize> = (0..24).collect();
    let feels: Vec<f64> = hours
        .iter()
        .filter_map(|&r| body.hourly.number("apparent_temperature", r))
        .collect();
    let day = &denver.daily.entries[0];
    assert_eq!(day.date.to_string(), "2026-12-07");
    let feels = || feels.iter().copied();
    assert_eq!(day.feels_like_high_c, feels().reduce(f64::max));
    assert_eq!(day.feels_like_low_c, feels().reduce(f64::min));
    assert_eq!(day.end, instant("2026-12-08T00:00:00-07:00"));
}

// Each recorded place, the later Denver model and each derived answer give
// the periods of their expected models field by field: runs of the day
// flag named by the local date of now, the most frequent code of the run
// and the highest code on a tie, and a day's highest or a night's lowest
// temperature.
#[test]
fn each_answer_gives_its_periods() {
    for (place, _, model, want) in places() {
        assert_parts(place, &model, &want, &["daily.periods"]);
    }
    for (name, model, want) in derived() {
        assert_parts(name, &model, &want, &["daily.periods"]);
    }
    let (model, want) = denver_later();
    assert_parts("later", &model, &want, &["daily.periods"]);
}

// The first period is named by where now falls: London's night, which the
// answer starts at its midnight, is `Overnight`; Denver in the evening is
// in `Tonight` and its next day is `Tuesday`, then `Tuesday Night`;
// Wellington in the afternoon is in `Today`.
#[test]
fn the_periods_are_named_by_the_local_date_of_now() {
    let names = |place: &str| -> Vec<String> {
        period_names(&model_of(&format!("om/{place}/forecast")))
            .into_iter()
            .take(3)
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(names("london"), ["Overnight", "Today", "Tonight"]);
    assert_eq!(names("denver"), ["Tonight", "Tuesday", "Tuesday Night"]);
    assert_eq!(names("wellington"), ["Today", "Tonight", "Wednesday"]);

    // At 02:30 local of the next day the night that began the evening
    // before is `Overnight`, and 8 December is `Today` and `Tonight`.
    let (later, _) = denver_later();
    assert_eq!(
        period_names(&later)[..4],
        ["Overnight", "Today", "Tonight", "Wednesday"]
    );
    let overnight = &later.daily.periods[0];
    assert_eq!(overnight.start, instant("2026-12-07T17:00:00-07:00"));
    assert_eq!(overnight.temperature_c, Some(-6.7));
}

// A tie of codes goes to the higher code: Wellington's Sunday, six hours
// of partly cloudy (2) and six of overcast (3), is overcast; Leadville's
// Saturday, three hours of overcast (3) and three of clear (0), is
// overcast.
#[test]
fn a_period_takes_the_most_frequent_code_and_the_highest_on_a_tie() {
    let period = |place: &str, name: &str| {
        model_of(&format!("om/{place}/forecast"))
            .daily
            .periods
            .into_iter()
            .find(|p| p.name.as_deref() == Some(name))
            .unwrap()
    };
    let sunday = period("wellington", "Sunday");
    assert_eq!(sunday.condition, Condition::Cloudy);
    assert_eq!(sunday.condition_text.as_deref(), Some("Overcast"));
    let saturday = period("leadville", "Saturday");
    assert_eq!(saturday.condition, Condition::Cloudy);
    assert_eq!(saturday.condition_text.as_deref(), Some("Overcast"));
}

// A night period takes its lowest temperature and not the daily minimum:
// in the night of `null-values` an hour with no day flag at 08:00 local
// joins the night, which then ends at 09:00 local. With no day flag at all
// the answer is one period `Today` with its highest temperature; with
// every flag 0 it is one period `Overnight` with its lowest.
#[test]
fn the_day_flag_cuts_the_periods_and_picks_the_temperature() {
    let model = model_of("om/derived/null-values");
    let night = &model.daily.periods[0];
    assert!(!night.is_day);
    assert_eq!(night.end, instant("2026-12-08T09:00:00-07:00"));

    let body = answer::read(&recorded("om/derived/no-is-day").body).unwrap();
    let temperatures: Vec<f64> = (0..body.hourly.times.len())
        .filter_map(|r| body.hourly.number("temperature_2m", r))
        .collect();
    let model = model_of("om/derived/no-is-day");
    assert_eq!(period_names(&model), ["Today"]);
    assert_eq!(
        model.daily.periods[0].temperature_c,
        temperatures.iter().copied().reduce(f64::max)
    );
    let model = model_of("om/derived/all-night");
    assert_eq!(period_names(&model), ["Overnight"]);
    assert_eq!(
        model.daily.periods[0].temperature_c,
        temperatures.iter().copied().reduce(f64::min)
    );
}

/// The code of a row of the code table: a number, or `null` for none.
fn code_of(text: &str) -> Option<i64> {
    (text != "null").then(|| text.parse().unwrap())
}

// Each row of the code table, by day and by night, gives its condition and
// its words; a code that is not in the table and a missing code give
// `unknown` and no words.
#[test]
fn each_code_gives_its_condition_and_words() {
    let rows = read_tsv("expected/om/wmo.tsv");
    assert_eq!(rows.len(), 68);
    for row in rows {
        let code = code_of(&row["code"]);
        let (condition, text) = wmo::condition(code);
        assert_eq!(condition.name(), row["condition"], "{code:?}");
        let want = (!row["condition_text"].is_empty()).then(|| row["condition_text"].clone());
        assert_eq!(text, want, "{code:?}");
    }
}

// Each row of the code table, by day and by night, gives the icon file of
// its condition: the day or night file of a sky that shows, the one file
// of a hidden sky, and the unknown file for a code with no condition.
#[test]
fn each_code_by_day_and_night_gives_its_icon_file() {
    for row in read_tsv("expected/om/wmo.tsv") {
        let (condition, _) = wmo::condition(code_of(&row["code"]));
        let is_day = row["is_day"] == "true";
        assert_eq!(
            icons::entry(condition, is_day),
            row["file"],
            "{} {}",
            row["code"],
            row["is_day"]
        );
    }
}

// Every code of the table names a weather of its own: none is unknown and
// none is the general severe condition, which reads as a warning.
#[test]
fn every_code_of_the_table_has_a_condition_that_is_neither_unknown_nor_severe() {
    let codes: Vec<i64> = wmo::codes().collect();
    assert_eq!(codes.len(), 29);
    for code in codes {
        let (condition, text) = wmo::condition(Some(code));
        assert_ne!(condition, Condition::Unknown, "{code}");
        assert_ne!(condition, Condition::Severe, "{code}");
        assert!(text.is_some(), "{code}");
    }
}

// The words of each entry, each period and the current conditions follow
// the code: London at the time of its answer is overcast now, has drizzle
// as the code of its first day, and an overcast night ahead.
#[test]
fn the_words_of_each_entry_come_from_its_code() {
    let london = model_of("om/london/forecast");
    let current = london.current.as_ref().unwrap();
    assert_eq!(current.condition, Condition::Cloudy);
    assert_eq!(current.condition_text.as_deref(), Some("Overcast"));
    assert_eq!(
        london.daily.entries[0].condition_text.as_deref(),
        Some("Drizzle")
    );
    let tonight = &london.daily.periods[2];
    assert_eq!(tonight.name.as_deref(), Some("Tonight"));
    assert_eq!(tonight.condition_text.as_deref(), Some("Overcast"));
}
