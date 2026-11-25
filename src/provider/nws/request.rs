//! One request to NWS: its headers, the redirects it follows, how long its
//! answer stays fresh, and what its status means.

use super::model::check;
use crate::cache::MemoryCache;
use crate::http::{Response, Transport, TransportError};
use crate::provider::{Answer, ProviderError};
use crate::time::{Time, parse_http_date};

/// The one server that the provider sends requests to. A URL that an
/// answer names, or a redirect points to, is used only on this server.
pub const ORIGIN: &str = "https://api.weather.gov";

/// Whether a URL is on the NWS server, as a whole host: a URL such as
/// `https://api.weather.gov.example.com/` is not.
pub fn on_origin(url: &str) -> bool {
    url.strip_prefix(ORIGIN)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The User-Agent that NWS asks every client to send, naming the
/// application and where to reach its authors.
const USER_AGENT: &str = concat!(
    "sundog/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/elalonde/sundog)"
);

const ACCEPT: (&str, &str) = ("Accept", "application/geo+json");

/// Without this header the two forecasts give temperatures and wind
/// speeds as bare numbers and texts such as `10 mph`; with it they give
/// quantities with a unit code, as every other answer does.
const FEATURE_FLAGS: (&str, &str) = (
    "Feature-Flags",
    "forecast_temperature_qv, forecast_wind_speed_qv",
);

/// The statuses of a redirect that is followed.
const REDIRECTS: [u16; 4] = [301, 302, 307, 308];

/// How many redirects in a row a request follows. NWS sends one for a
/// place with too many decimals; a longer chain is a fault of the server,
/// and following it without end would hold the round.
const MAX_REDIRECTS: usize = 3;

/// What an answer holds, by the request that asked for it. The name of a
/// kind is the one that the cache and the expected files use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The grid point of the place, with the URLs of the other answers.
    Points,
    /// The forecast in 12-hour periods.
    Forecast,
    /// The forecast hour by hour.
    Hourly,
    /// The raw grid layers, for what the two forecasts lack.
    Griddata,
    /// The observation stations near the grid point.
    Stations,
    /// The latest observation of one station.
    Observation,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Points,
        Kind::Forecast,
        Kind::Hourly,
        Kind::Griddata,
        Kind::Stations,
        Kind::Observation,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Points => "points",
            Kind::Forecast => "forecast",
            Kind::Hourly => "hourly",
            Kind::Griddata => "griddata",
            Kind::Stations => "stations",
            Kind::Observation => "observation",
        }
    }

    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }

    /// How long an answer of this kind stays fresh when its headers do not
    /// say: a grid point and its stations change rarely, a forecast is
    /// issued about every hour, and an observation every few minutes.
    fn default_lifetime(self) -> i64 {
        match self {
            Kind::Points | Kind::Stations => 86400,
            Kind::Forecast | Kind::Hourly | Kind::Griddata => 3600,
            Kind::Observation => 600,
        }
    }

    /// The headers of a request of this kind, and no others.
    pub fn headers(self) -> &'static [(&'static str, &'static str)] {
        const PLAIN: [(&str, &str); 2] = [("User-Agent", USER_AGENT), ACCEPT];
        const FORECASTS: [(&str, &str); 3] = [("User-Agent", USER_AGENT), ACCEPT, FEATURE_FLAGS];
        match self {
            Kind::Forecast | Kind::Hourly => &FORECASTS,
            _ => &PLAIN,
        }
    }
}

/// How long an answer stays fresh, in seconds, from its headers: no time at
/// all when `Cache-Control` forbids keeping it, else its `max-age`, else
/// the time from its `Date` to its `Expires`, else the default of its kind.
pub fn lifetime(kind: Kind, response: &Response) -> i64 {
    if let Some(control) = response.header("cache-control") {
        let directives: Vec<(String, Option<&str>)> = control
            .split(',')
            .map(|d| match d.split_once('=') {
                Some((name, value)) => (name.trim().to_ascii_lowercase(), Some(value.trim())),
                None => (d.trim().to_ascii_lowercase(), None),
            })
            .collect();
        if directives
            .iter()
            .any(|(name, _)| name == "no-store" || name == "no-cache")
        {
            return 0;
        }
        let max_age = directives.iter().find_map(|(name, value)| {
            let digits = value.filter(|_| name == "max-age")?.trim_matches('"');
            digits.parse::<u32>().ok()
        });
        if let Some(seconds) = max_age {
            return i64::from(seconds);
        }
    }
    let date = |name: &str| response.header(name).and_then(parse_http_date);
    if let (Some(expires), Some(date)) = (date("expires"), date("date")) {
        return expires.seconds_since(date).max(0);
    }
    kind.default_lifetime()
}

/// The wait that an answer asks for in its `Retry-After` header: a number
/// of seconds, or an HTTP date, read against the answer's own `Date` so
/// that a wrong local clock does not change the wait.
fn retry_after(response: &Response) -> Option<i64> {
    let value = response.header("retry-after")?.trim();
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        return value.parse::<u32>().ok().map(i64::from);
    }
    let until = parse_http_date(value)?;
    let date = parse_http_date(response.header("date")?)?;
    Some(until.seconds_since(date).max(0))
}

/// The error of an answer whose status the provider does not accept.
fn service(response: &Response) -> ProviderError {
    ProviderError::Service {
        status: response.status,
        wait_seconds: retry_after(response),
    }
}

/// The URL that a `Location` header names, with a path read against the
/// NWS server.
pub fn location_target(location: &str) -> String {
    if location.starts_with('/') && !location.starts_with("//") {
        format!("{ORIGIN}{location}")
    } else {
        location.to_owned()
    }
}

/// The requests of one round: what the cache gives a provider, and the
/// transport for what it does not.
pub struct Requests<'a> {
    /// Where new answers come from; with none, only kept answers are used,
    /// fresh or not, as at start before any request.
    pub transport: Option<&'a dyn Transport>,
    pub cache: &'a mut MemoryCache,
    /// The time the round runs at, which decides what is still fresh.
    pub now: Time,
}

impl Requests<'_> {
    /// The answer of `url`: the kept one while it is fresh, else a new one,
    /// which is kept when it reads as an answer of its kind. A body that
    /// does not read is not kept, so that it cannot replace a good answer
    /// that a failed round could still show. Every new answer but an
    /// observation goes to disk; the round decides which observation does.
    pub fn get(&mut self, kind: Kind, url: &str) -> Result<Answer, ProviderError> {
        let Some(transport) = self.transport else {
            return match self.cache.get(url) {
                Some(cached) => Ok(cached.answer()),
                None => Err(ProviderError::Network),
            };
        };
        if let Some(cached) = self.cache.get(url).filter(|c| c.is_fresh(self.now)) {
            return Ok(cached.answer());
        }
        let response = follow(transport, kind, url)?;
        match response.status {
            200 => {
                check(kind, &response.body)?;
                let lifetime = lifetime(kind, &response);
                let answer = self.cache.add(url, kind.name(), &response, lifetime);
                if kind != Kind::Observation {
                    self.cache.keep_on_disk(url);
                }
                Ok(answer)
            }
            // NWS answers 404 for a place outside the area it covers, and
            // says how long that answer holds.
            404 if kind == Kind::Points => Err(ProviderError::NotCovered {
                wait_seconds: lifetime(kind, &response),
            }),
            // A grid point that NWS no longer knows means that the grid of
            // the place has moved, so the next round asks for the point
            // again instead of reusing the URLs of the old one.
            404 if matches!(kind, Kind::Forecast | Kind::Hourly | Kind::Griddata) => {
                self.cache.drop_kind(Kind::Points.name());
                Err(service(&response))
            }
            _ => Err(service(&response)),
        }
    }
}

/// Asks for `url`, following redirects on the NWS server, and gives the
/// first answer that is not a redirect.
fn follow(transport: &dyn Transport, kind: Kind, first: &str) -> Result<Response, ProviderError> {
    let mut url = first.to_owned();
    let mut redirects = 0;
    loop {
        let response = transport.get(&url, kind.headers()).map_err(|e| match e {
            TransportError::Network(_) => ProviderError::Network,
            TransportError::TooLarge => ProviderError::Data(format!("{}: too large", kind.name())),
        })?;
        if !REDIRECTS.contains(&response.status) {
            return Ok(response);
        }
        redirects += 1;
        let target = response.header("location").map(location_target);
        match target {
            Some(target) if redirects <= MAX_REDIRECTS && on_origin(&target) => url = target,
            _ => return Err(service(&response)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{read_tsv, response};

    // Each recorded answer, read with the kind of its request, has the
    // lifetime of the expected freshness table: no-cache gives 0, max-age
    // wins over Expires, and s-maxage is not read.
    #[test]
    fn each_recorded_answer_has_its_expected_lifetime() {
        let rows = read_tsv("expected/freshness.tsv");
        assert!(rows.len() >= 27);
        for row in rows {
            let name = row["file"].strip_suffix(".json").unwrap();
            let kind = Kind::from_name(&row["kind"]).unwrap();
            let answer = response(name).unwrap();
            assert_eq!(answer.status.to_string(), row["status"], "{name}");
            assert_eq!(
                lifetime(kind, &answer).to_string(),
                row["lifetime_s"],
                "{name}"
            );
        }
    }

    /// A transport that gives the same result to every URL and counts the
    /// requests, for answers that no recorded file has as it stands.
    struct Always {
        result: Result<Response, TransportError>,
        asked: std::sync::Mutex<usize>,
    }

    impl Transport for Always {
        fn get(&self, _url: &str, _headers: &[(&str, &str)]) -> Result<Response, TransportError> {
            *self.asked.lock().unwrap() += 1;
            self.result.clone()
        }
    }

    /// The error that `result` gives to a request of `kind`, and the number
    /// of requests made for it.
    fn error_of(kind: Kind, result: Result<Response, TransportError>) -> (ProviderError, usize) {
        let transport = Always {
            result,
            asked: std::sync::Mutex::new(0),
        };
        let mut cache = MemoryCache::new();
        let mut requests = Requests {
            transport: Some(&transport),
            cache: &mut cache,
            now: Time::from_unix(1_795_483_945),
        };
        let error = requests
            .get(kind, "https://api.weather.gov/points/39.74,-104.99")
            .unwrap_err();
        let asked = *transport.asked.lock().unwrap();
        (error, asked)
    }

    /// A recorded answer with one header taken away, and one other header
    /// given a new value when `set` names one.
    fn without(name: &str, header: &str, set: Option<(&str, &str)>) -> Response {
        let mut answer = response(name).unwrap();
        answer.headers.retain(|(n, _)| n != header);
        if let Some((header, value)) = set {
            answer.headers.retain(|(n, _)| n != header);
            answer.headers.push((header.to_owned(), value.to_owned()));
        }
        answer
    }

    // A redirect without a Location cannot be followed: it is a service
    // error with the redirect's status, after that one request. A 503 whose
    // Retry-After is a date, on an answer without a Date of its own, gives
    // no wait, since the local clock is never used for it; the date is far
    // ahead, so a wait read against the local clock would show. A body that
    // the transport refuses as too large is a data error, not a network
    // error.
    #[test]
    fn answers_that_cannot_be_used_give_their_error() {
        let no_location = without("nws/errors/points-five-decimals", "location", None);
        assert_eq!(no_location.status, 301);
        let (error, asked) = error_of(Kind::Points, Ok(no_location));
        assert_eq!(
            error,
            ProviderError::Service {
                status: 301,
                wait_seconds: None
            }
        );
        assert_eq!(asked, 1);

        let far_ahead = ("retry-after", "Wed, 01 Jan 2098 00:00:00 GMT");
        assert!(parse_http_date(far_ahead.1).is_some());
        let no_date = without("nws/hand/unavailable-503", "date", Some(far_ahead));
        let (error, _) = error_of(Kind::Hourly, Ok(no_date));
        assert_eq!(
            error,
            ProviderError::Service {
                status: 503,
                wait_seconds: None
            }
        );

        let (error, asked) = error_of(Kind::Forecast, Err(TransportError::TooLarge));
        assert_eq!(error.kind(), "data");
        assert_eq!(asked, 1);
    }

    // Only a URL on the NWS server as a whole host counts as on it.
    #[test]
    fn only_urls_on_the_nws_server_are_on_its_origin() {
        assert!(on_origin("https://api.weather.gov/points/39.74,-104.99"));
        assert!(!on_origin("https://api.weather.gov"));
        assert!(!on_origin("https://api.weather.gov.example.com/points"));
        assert!(!on_origin("http://api.weather.gov/points"));
        assert!(!on_origin("https://example.com/points/39.74,-104.99"));
        assert_eq!(
            location_target("/points/39.75,-104.99"),
            "https://api.weather.gov/points/39.75,-104.99"
        );
        assert_eq!(
            location_target("//example.com/points"),
            "//example.com/points"
        );
    }
}
