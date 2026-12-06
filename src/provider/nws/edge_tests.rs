//! Tests of the rare forms that an NWS answer or a place can take: a
//! `max-age` whose value is not a number, a `Retry-After` number too large
//! for an integer, and a coordinate that lies exactly halfway between two
//! texts of 2 decimals.

use super::Nws;
use super::request::{Kind, Requests};
use super::round::tests::{DENVER, DENVER_ALERTS, FORECAST, HOURLY, denver_now};
use crate::cache::MemoryCache;
use crate::http::{Response, Transport, TransportError};
use crate::provider::{Place, ProviderError};
use crate::refresh::Refresh;
use crate::refresh::tests::{at, denver_settings, drive};
use crate::testing::{Scenario, read_tsv};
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
