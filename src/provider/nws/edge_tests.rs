//! Tests of the rare forms that an NWS answer or a place can take: a
//! `max-age` whose value is not a number, a `Retry-After` number too large
//! for an integer, a coordinate that lies exactly halfway between two
//! texts of 2 decimals, and the gaps of the hourly forecast and of the grid
//! data that the hourly entries fill from each other.

use super::Nws;
use super::place_change::LEADVILLE;
use super::request::{Kind, Requests};
use super::round::round;
use super::round::tests::{DENVER, DENVER_ALERTS, FORECAST, HOURLY, denver_now};
use crate::cache::MemoryCache;
use crate::http::{Response, Transport, TransportError};
use crate::provider::{Place, ProviderError};
use crate::refresh::Refresh;
use crate::refresh::tests::{at, denver_settings, drive};
use crate::testing::{Scenario, assert_matches_expected, read_tsv, to_json, v02};
use crate::time::parse_http_date;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The transport that the provider owns, sharing the test's scenario so
/// that the test can still see which URLs were asked.
struct Shared(Arc<Scenario>);

impl Transport for Shared {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, TransportError> {
        self.0.get(url, headers)
    }
}

// Each forecast answer whose `max-age` is a word, empty or negative reads,
// is kept for the disk, and stays fresh for the 1800 s from its `Date` to
// its `Expires`: the directive counts as absent, so it gives neither a
// lifetime of 0 nor the 3600 s that a forecast has without any header. A
// second request within that time is answered from memory.
#[test]
fn a_max_age_that_is_not_digits_leaves_the_lifetime_to_expires() {
    for file in [
        "nws/derived/forecast-max-age-word",
        "nws/derived/forecast-max-age-empty",
        "nws/derived/forecast-max-age-negative",
    ] {
        let scenario = Scenario::new(&[(FORECAST, file)]);
        // Bound to a place, as a job binds it: an unbound cache keeps
        // nothing.
        let mut cache = MemoryCache::new();
        cache.set_place("39.74,-104.99");
        let mut requests = Requests {
            transport: Some(&scenario),
            cache: &mut cache,
            now: denver_now(),
        };
        let answer = requests.get(Kind::Forecast, FORECAST).expect(file);
        assert_eq!(
            answer.fresh_until.seconds_since(answer.fetched_at),
            1800,
            "{file}"
        );

        requests.now = answer.fetched_at.plus(1799);
        let again = requests.get(Kind::Forecast, FORECAST).expect(file);
        assert_eq!(again.fetched_at, answer.fetched_at, "{file}");
        assert_eq!(scenario.urls().len(), 1, "{file}");

        let kept = cache.take_disk_changes();
        assert_eq!(kept.len(), 1, "{file}");
    }
}

// Each forecast answer whose `max-age` is more than one day, 2 days or a
// number too large for any integer, reads, is kept for the disk, and stays
// fresh for exactly one day, not for the 1800 s of its `Expires`, not for
// good and not for no time at all. A second request a second before the day
// ends is answered from memory, and one at the end of the day asks again.
#[test]
fn a_max_age_above_one_day_is_cut_to_one_day() {
    for file in [
        "nws/derived/forecast-max-age-2-days",
        "nws/derived/forecast-max-age-2e64",
    ] {
        let scenario = Scenario::new(&[(FORECAST, file)]);
        let mut cache = MemoryCache::new();
        cache.set_place("39.74,-104.99");
        let mut requests = Requests {
            transport: Some(&scenario),
            cache: &mut cache,
            now: denver_now(),
        };
        let answer = requests.get(Kind::Forecast, FORECAST).expect(file);
        assert_eq!(
            answer.fresh_until.seconds_since(answer.fetched_at),
            86400,
            "{file}"
        );

        requests.now = answer.fetched_at.plus(86399);
        let again = requests.get(Kind::Forecast, FORECAST).expect(file);
        assert_eq!(again.fetched_at, answer.fetched_at, "{file}");
        assert_eq!(scenario.urls().len(), 1, "{file}");

        requests.now = answer.fetched_at.plus(86400);
        requests.get(Kind::Forecast, FORECAST).expect(file);
        assert_eq!(scenario.urls().len(), 2, "{file}");

        let kept = cache.take_disk_changes();
        assert_eq!(kept.len(), 1, "{file}");
    }
}

// An answer whose `Expires` is two days after its `Date`, with no
// `max-age`, stays fresh for one day too: the cap holds whichever header
// gives the lifetime. The answer is built in memory, since no recorded
// answer of the service lives that long.
#[test]
fn an_expires_two_days_away_is_cut_to_one_day() {
    let response = Response {
        status: 200,
        headers: vec![
            ("date".into(), "Sat, 06 Dec 2025 12:00:00 GMT".into()),
            ("expires".into(), "Mon, 08 Dec 2025 12:00:00 GMT".into()),
        ],
        body: Vec::new(),
        received_at: denver_now(),
    };
    assert_eq!(super::request::lifetime(Kind::Forecast, &response), 86400);
}

// A 503 to the hourly forecast of the Denver round whose `Retry-After` is a
// number too large for a 32-bit or a 64-bit integer is a service error with
// the wait of one day, the longest wait the applet keeps to. The next round
// comes exactly one day later: no wait at all, or a number cut to fit an
// integer (4294967296 cut to 32 bits is 0), would start it at once.
#[test]
fn a_retry_after_too_large_for_an_integer_waits_one_day() {
    for file in [
        "nws/derived/unavailable-503-retry-2e32",
        "nws/derived/unavailable-503-retry-2e64",
    ] {
        let mut pairs = DENVER.to_vec();
        let hourly = pairs.iter_mut().find(|(url, _)| *url == HOURLY).unwrap();
        hourly.1 = file;
        pairs.push(DENVER_ALERTS);
        let scenario = Arc::new(Scenario::new(&pairs));
        let provider = Arc::new(Nws::new(Box::new(Shared(scenario.clone()))));
        let mut refresh = Refresh::new(provider, None);
        let wall = denver_now().unix();

        let load = refresh.settings_changed(denver_settings(), at(0));
        drive(&mut refresh, load, 0, wall);
        assert!(scenario.urls().iter().any(|url| url == HOURLY), "{file}");
        let error = refresh.error().expect(file);
        assert!(
            matches!(error, ProviderError::Service { status: 503, .. }),
            "{file}"
        );
        assert_eq!(error.wait_seconds(), Some(86400), "{file}");

        let asked = scenario.urls().len();
        for second in 1..86400 {
            assert!(refresh.poll(at(second)).is_none(), "{file} at {second}");
        }
        assert_eq!(scenario.urls().len(), asked, "{file}");
        assert!(refresh.poll(at(86400)).is_some(), "{file}");
    }
}

// A coordinate whose binary value lies exactly halfway between two texts of
// 2 decimals goes to the text whose last digit is even: 39.125 gives 39.12
// and 39.375 gives 39.38. The decimal 39.745 is no such tie, since its
// binary value lies a little below it, so it gives 39.74. The pairs and
// their texts come from the expected table of coordinates.
#[test]
fn an_exact_tie_of_the_coordinates_rounds_to_the_even_digit() {
    let rows = read_tsv("expected/coordinates.tsv");
    for latitude in ["39.125", "39.375", "39.745"] {
        let row = rows
            .iter()
            .find(|row| row["latitude"] == latitude)
            .unwrap_or_else(|| panic!("no row for {latitude}"));
        let place = Place::new(
            row["latitude"].parse().unwrap(),
            row["longitude"].parse().unwrap(),
        );
        assert_eq!(place.text, row["path"], "{latitude}");
    }
}

/// The hourly forecast of Leadville in which one period has no dew point of
/// its own and the words of the next period are only white space.
const HOURLY_GAPS: &str = "nws/derived/leadville-hourly-gaps";

/// The Leadville grid without its layers of dew point and of all
/// precipitation.
const GRID_NO_LAYERS: &str = "nws/derived/leadville-griddata-no-layers";

/// The URLs of the Leadville hourly forecast and grid data.
const LEADVILLE_HOURLY: &str = LEADVILLE[2].0;
const LEADVILLE_GRIDDATA: &str = LEADVILLE[3].0;

/// The hourly part of a Leadville round with nothing kept, with some URLs
/// answered by other files, at the time of the expected Leadville model:
/// the Date of the last observation that the round reads. Fails unless the
/// round succeeds.
fn leadville_hourly(changes: &[(&str, &str)]) -> Value {
    let pairs: Vec<(&str, &str)> = LEADVILLE
        .iter()
        .map(|&(url, file)| {
            let changed = changes.iter().find(|(changed, _)| *changed == url);
            (url, changed.map_or(file, |(_, other)| *other))
        })
        .collect();
    let scenario = v02::scenario(&pairs);
    let place = Place::new(39.25, -106.29);
    let mut cache = MemoryCache::new();
    cache.set_place(&place.text);
    let observation = v02::recorded("nws/leadville/observation-klxv");
    let now = parse_http_date(&observation.meta["date"]).unwrap();
    let model = round(&scenario, &mut cache, &place, now).expect("the round succeeds");
    to_json(&model.hourly)
}

/// Each field of the hourly entries that `got` lacks and `full` has, with
/// the number of entries that lack it. Fails if the two differ in anything
/// else: the number of entries, the times of the answer, or a field that
/// holds another value instead of none. A gap in the answers may only take
/// a field away, never change one or drop an hour.
fn fields_taken_away(got: &Value, full: &Value) -> BTreeMap<String, usize> {
    for time in ["issued_at", "fetched_at", "fresh_until"] {
        assert_eq!(got[time], full[time], "{time}");
    }
    let got = got["entries"].as_array().unwrap();
    let full = full["entries"].as_array().unwrap();
    assert_eq!(got.len(), full.len(), "the number of hourly entries");
    let mut taken = BTreeMap::new();
    for (entry, before) in got.iter().zip(full) {
        let before = before.as_object().unwrap();
        for (field, value) in entry.as_object().unwrap() {
            let mut one = Vec::new();
            differences(value, &before[field], &mut one);
            if one.is_empty() {
                continue;
            }
            assert!(
                value.is_null(),
                "{} {field}: got {value}, expected {} or none",
                entry["start"],
                before[field]
            );
            *taken.entry(field.clone()).or_insert(0) += 1;
        }
    }
    taken
}

/// The differences of two values, with the tolerance of the expected files
/// for numbers.
fn differences(got: &Value, expected: &Value, out: &mut Vec<String>) {
    crate::testing::differences(got, expected, "", out);
}

/// A map of field names to counts, for comparing with `fields_taken_away`.
fn counts(pairs: &[(&str, usize)]) -> BTreeMap<String, usize> {
    pairs.iter().map(|&(f, n)| (f.to_string(), n)).collect()
}

// The Leadville round, with an hourly forecast in which the period from
// 20:00 local has no dew point of its own and the period from 21:00 has
// words of only white space, gives the expected hourly entries: the hour
// from 20:00 takes the dew point of the grid at its start, and the hour
// from 21:00 is still an entry, with no short text. Every other field of
// every hour is as with the full forecast.
#[test]
fn an_hour_without_dew_point_or_words_keeps_its_entry_and_its_other_fields() {
    let full = leadville_hourly(&[]);
    let got = leadville_hourly(&[(LEADVILLE_HOURLY, HOURLY_GAPS)]);
    assert_matches_expected(&got, &v02::expected("expected/leadville/hourly-gaps.json"));
    assert_eq!(fields_taken_away(&got, &full), counts(&[("short_text", 1)]));

    // Find the two periods in the answer and the entries made from them;
    // the periods that have ended before now come first and make no entry.
    let answer: Value = serde_json::from_slice(&v02::recorded(HOURLY_GAPS).body).unwrap();
    let periods = answer["properties"]["periods"].as_array().unwrap();
    let entries = got["entries"].as_array().unwrap();
    let ended = periods.len() - entries.len();
    let without_dew_point: Vec<usize> = (ended..periods.len())
        .filter(|&i| periods[i]["dewpoint"].is_null())
        .collect();
    let blank_words: Vec<usize> = (ended..periods.len())
        .filter(|&i| {
            periods[i]["shortForecast"]
                .as_str()
                .unwrap()
                .trim()
                .is_empty()
        })
        .collect();
    assert_eq!(without_dew_point.len(), 1);
    assert_eq!(blank_words.len(), 1);
    let hour = &entries[without_dew_point[0] - ended];
    assert_eq!(
        hour["start"],
        full["entries"][without_dew_point[0] - ended]["start"]
    );
    assert!(hour["dew_point_c"].is_number(), "{hour}");
    let hour = &entries[blank_words[0] - ended];
    assert!(hour["short_text"].is_null(), "{hour}");
    assert!(hour["temperature_c"].is_number(), "{hour}");
}

// The same round with a grid that lacks the layers of dew point and of all
// precipitation succeeds and gives the expected hourly entries: the hour
// without a dew point of its own now has none, and no hour has an amount of
// precipitation, not even 0. The snow amounts and every other field are as
// with the full grid.
#[test]
fn a_grid_without_the_dew_point_and_precipitation_layers_leaves_only_those_absent() {
    let gaps = leadville_hourly(&[(LEADVILLE_HOURLY, HOURLY_GAPS)]);
    let got = leadville_hourly(&[
        (LEADVILLE_HOURLY, HOURLY_GAPS),
        (LEADVILLE_GRIDDATA, GRID_NO_LAYERS),
    ]);
    assert_matches_expected(
        &got,
        &v02::expected("expected/leadville/hourly-no-layers.json"),
    );
    let hours = got["entries"].as_array().unwrap().len();
    assert_eq!(
        fields_taken_away(&got, &gaps),
        counts(&[("dew_point_c", 1), ("precip_mm", hours)])
    );
    assert!(
        got["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["snow_mm"].as_f64() > Some(0.0))
    );
}

// The Leadville round with an unknown grid point, and again with a timeout,
// in answer to its grid data succeeds and gives the expected hourly
// entries. Only what comes from the grid is absent: the feels-like
// temperature, the amounts of snow and of precipitation, and the gusts that
// the periods lack. The dew point, the words, the humidity and the gusts of
// the periods themselves stay.
#[test]
fn a_failed_grid_answer_leaves_only_the_fields_of_the_grid_absent() {
    let full = leadville_hourly(&[]);
    let want = v02::expected("expected/leadville/hourly-no-grid.json");
    for failed in ["nws/errors/gridpoint-unknown", "nws/hand/timeout"] {
        let got = leadville_hourly(&[(LEADVILLE_GRIDDATA, failed)]);
        assert_matches_expected(&got, &want);
        let taken = fields_taken_away(&got, &full);
        let hours = got["entries"].as_array().unwrap().len();
        for field in ["feels_like_c", "snow_mm", "precip_mm"] {
            assert_eq!(taken.get(field), Some(&hours), "{failed}: {field}");
        }
        let of_the_grid = ["feels_like_c", "snow_mm", "precip_mm", "wind_gust_kmh"];
        for field in taken.keys() {
            assert!(of_the_grid.contains(&field.as_str()), "{failed}: {field}");
        }
        let entries = got["entries"].as_array().unwrap();
        for field in ["dew_point_c", "humidity_pct", "short_text"] {
            assert!(
                entries.iter().all(|e| !e[field].is_null()),
                "{failed}: {field}"
            );
        }
    }
}
