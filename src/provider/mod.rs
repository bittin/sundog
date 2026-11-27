//! The provider layer: the forecast model and the alert model that the
//! rest of the applet reads, and the interface through which a weather
//! service fills them.
//!
//! Each weather service is a provider with its own folder under
//! `src/provider/`. This file is the only place outside those folders that
//! names a provider; the cache, the refresh and the view see only the
//! interface and the model, so that a second service can be added without
//! changing them.
//!
//! Every quantity of the model is held in one unit whatever the service
//! sent (°C, km/h, degrees, percent, mm), and a value the service did not
//! give is `None`, never 0. The view converts to the units the user picked.

pub mod alerts;
pub mod nws;

pub use alerts::AlertList;

use crate::cache::MemoryCache;
use crate::http::RealTransport;
use crate::time::{Date, Time};
use serde::Serialize;
use std::sync::Arc;

/// The weather of one place, as one provider gave it at one moment.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Forecast {
    /// The moment the model was made for.
    pub now: Time,
    /// The IANA time zone of the place, such as `America/Denver`.
    pub time_zone: Option<String>,
    /// A short name of a town near the place, such as `Denver, CO`.
    pub nearby: Option<String>,
    pub current: Option<Current>,
    pub hourly: Series<HourlyEntry>,
    pub daily: Series<DailyEntry>,
}

/// A list of forecast entries in time order, with the times of the answer
/// they came from.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Series<E> {
    /// When the service made the forecast, if it said.
    pub issued_at: Option<Time>,
    /// When the applet received the answer.
    pub fetched_at: Time,
    /// Until when the cache counts that answer as fresh.
    pub fresh_until: Time,
    pub entries: Vec<E>,
}

/// Whether the current conditions were measured at a station or taken from
/// the forecast of the current hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Observation,
    Forecast,
}

/// The weather right now.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Current {
    pub source: Source,
    /// The ID of the station that measured the values, for an observation.
    pub station: Option<String>,
    /// When the values were measured, or the start of the forecast hour.
    pub time: Time,
    pub fetched_at: Time,
    pub fresh_until: Time,
    pub is_day: bool,
    pub condition: Condition,
    pub temperature_c: Option<f64>,
    pub feels_like_c: Option<f64>,
    pub wind_speed_kmh: Option<f64>,
    /// The direction the wind comes from, in degrees clockwise from north.
    pub wind_direction_deg: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
    pub humidity_pct: Option<f64>,
    pub precip_chance_pct: Option<f64>,
    /// Snow depth that falls in the hour, in mm.
    pub snow_mm: Option<f64>,
}

/// The forecast of one hour.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HourlyEntry {
    pub start: Time,
    pub end: Time,
    pub is_day: bool,
    pub condition: Condition,
    pub temperature_c: Option<f64>,
    pub feels_like_c: Option<f64>,
    pub wind_speed_kmh: Option<f64>,
    pub wind_direction_deg: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
    pub humidity_pct: Option<f64>,
    pub precip_chance_pct: Option<f64>,
    pub snow_mm: Option<f64>,
}

/// The forecast of one day, from the start of its daytime to the end of
/// the night that follows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DailyEntry {
    /// The local date of the place.
    pub date: Date,
    pub start: Time,
    pub end: Time,
    pub condition: Condition,
    pub temp_high_c: Option<f64>,
    pub temp_low_c: Option<f64>,
    pub feels_like_high_c: Option<f64>,
    pub feels_like_low_c: Option<f64>,
    pub wind_speed_kmh: Option<f64>,
    pub wind_direction_deg: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
    pub humidity_pct: Option<f64>,
    pub precip_chance_pct: Option<f64>,
    pub snow_mm: Option<f64>,
    /// The provider's text forecast of the day, as it gives it.
    pub day_text: Option<String>,
    /// The text forecast of the night after the day.
    pub night_text: Option<String>,
    /// The name that the provider gives that night, such as `Tuesday
    /// Night`.
    pub night_name: Option<String>,
}

/// The kind of weather, which together with day or night picks the icon.
/// A provider maps its own codes to these twelve; nothing else reaches the
/// view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Showers,
    Rain,
    Snow,
    Sleet,
    /// Soft pellets of snow, also called snow pellets or small hail. Hail
    /// itself is no condition of its own.
    Graupel,
    Thunderstorm,
    Severe,
    Unknown,
}

// The list and the names are for the tests, which compare conditions with
// the expected files by name.
#[cfg(test)]
impl Condition {
    pub const ALL: [Condition; 12] = [
        Condition::Clear,
        Condition::PartlyCloudy,
        Condition::Cloudy,
        Condition::Fog,
        Condition::Showers,
        Condition::Rain,
        Condition::Snow,
        Condition::Sleet,
        Condition::Graupel,
        Condition::Thunderstorm,
        Condition::Severe,
        Condition::Unknown,
    ];

    /// The name of the condition as the expected files write it.
    pub fn name(self) -> &'static str {
        match self {
            Condition::Clear => "clear",
            Condition::PartlyCloudy => "partly_cloudy",
            Condition::Cloudy => "cloudy",
            Condition::Fog => "fog",
            Condition::Showers => "showers",
            Condition::Rain => "rain",
            Condition::Snow => "snow",
            Condition::Sleet => "sleet",
            Condition::Graupel => "graupel",
            Condition::Thunderstorm => "thunderstorm",
            Condition::Severe => "severe",
            Condition::Unknown => "unknown",
        }
    }
}

impl Forecast {
    /// The answer that the panel's data comes from: the current conditions
    /// when there are any, else the hourly forecast. Both the age and the
    /// freshness come from this one answer, so that they never disagree.
    fn panel_times(&self) -> (Time, Time) {
        match &self.current {
            Some(current) => (current.fetched_at, current.fresh_until),
            None => (self.hourly.fetched_at, self.hourly.fresh_until),
        }
    }

    /// The age of the panel's data at `now`, in seconds. A clock that moved
    /// back gives an age of 0 rather than a negative one.
    pub fn age_seconds(&self, now: Time) -> i64 {
        now.seconds_since(self.panel_times().0).max(0)
    }

    /// Until when the panel's data is fresh.
    pub fn fresh_until(&self) -> Time {
        self.panel_times().1
    }
}

/// Why a provider gave no forecast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderError {
    /// No answer arrived: no connection, no name resolution, a TLS failure
    /// or a timeout.
    Network,
    /// An answer arrived with a status that is not a success, or with a
    /// redirect that cannot be followed. `wait_seconds` is the service's
    /// own request to wait, when it sent one.
    Service {
        status: u16,
        wait_seconds: Option<i64>,
    },
    /// The provider has no forecast for this place; ask again only after
    /// the wait.
    NotCovered { wait_seconds: i64 },
    /// An answer arrived but could not be read. The detail is for the log
    /// only; the view shows one fixed message for every data error.
    Data(String),
}

impl ProviderError {
    /// The name of the kind of error, as the expected files write it.
    pub fn kind(&self) -> &'static str {
        match self {
            ProviderError::Network => "network",
            ProviderError::Service { .. } => "service",
            ProviderError::NotCovered { .. } => "not_covered",
            ProviderError::Data(_) => "data",
        }
    }

    /// The wait that the error asks for before the place is asked again,
    /// in seconds, when it asks for one.
    pub fn wait_seconds(&self) -> Option<i64> {
        match self {
            ProviderError::Service { wait_seconds, .. } => *wait_seconds,
            ProviderError::NotCovered { wait_seconds } => Some(*wait_seconds),
            ProviderError::Network | ProviderError::Data(_) => None,
        }
    }
}

/// A place as providers receive it: the configured coordinates rounded to 2
/// decimals, once, here. Rounding before any request keeps the precise
/// location of the user from reaching any service, and gives the cache one
/// stable name for the place.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Latitude and longitude, comma-joined, such as `39.74,-104.99`.
    pub text: String,
    /// The latitude that the text reads as.
    pub latitude: f64,
    /// The longitude that the text reads as.
    pub longitude: f64,
}

impl Place {
    pub fn new(latitude: f64, longitude: f64) -> Place {
        let latitude = two_decimals(latitude);
        let longitude = two_decimals(longitude);
        Place {
            text: format!("{latitude},{longitude}"),
            latitude: latitude.parse().unwrap_or(0.0),
            longitude: longitude.parse().unwrap_or(0.0),
        }
    }
}

/// The nearest 2-decimal text of the exact value, as C's `%.2f` writes it,
/// with a trailing zero kept and no sign on zero: a value just below zero
/// rounds to `0.00`, not `-0.00`.
fn two_decimals(value: f64) -> String {
    let text = format!("{value:.2}");
    if text == "-0.00" {
        "0.00".to_owned()
    } else {
        text
    }
}

/// One answer as the provider reads it: the body as received, and the two
/// times the cache gives it.
#[derive(Clone, Debug)]
pub struct Answer {
    pub body: Vec<u8>,
    pub fetched_at: Time,
    pub fresh_until: Time,
}

/// What every provider gives the rest of the applet. A provider is shared
/// with the background task that runs a round, so it is safe to send to
/// another thread.
pub trait Provider: Send + Sync {
    /// A short fixed text that names the provider in the cache file.
    fn identity(&self) -> &'static str;

    /// Makes the model of a place at `now`, using the answers of the cache
    /// that are still fresh, asking for the others, and keeping the new
    /// answers in the cache.
    fn fetch(
        &self,
        place: &Place,
        now: Time,
        cache: &mut MemoryCache,
    ) -> Result<Forecast, ProviderError>;

    /// Whether a body read back from the disk still reads as an answer of
    /// its kind, so that a damaged file is never used.
    fn reads_as(&self, kind: &str, body: &[u8]) -> bool;

    /// Makes the model of a place at `now` from the answers in the cache
    /// alone, fresh or not, with no request. Gives nothing when they are
    /// not enough for a model.
    fn cached_model(&self, place: &Place, now: Time, cache: &mut MemoryCache) -> Option<Forecast>;

    /// The provider's alerts, when it gives any. A provider that gives
    /// none is never asked for alerts, and no alert file is kept for it.
    fn alerts(&self) -> Option<&dyn AlertProvider> {
        None
    }
}

/// What a provider that gives alerts adds to the interface. Its alert
/// answer goes through the same cache as its forecast answers.
pub trait AlertProvider: Send + Sync {
    /// The kind of the alert answer in the cache and its file name, a text
    /// of the provider's own like the kinds of its forecast answers.
    // The cache and the disk take the kind from the kept answer itself, so
    // only the tests, which check that kind, read it here.
    #[cfg_attr(not(test), allow(dead_code))]
    fn alert_kind(&self) -> &'static str;

    /// Gives the alerts of a place at `now`: the kept alert answer while it
    /// is fresh, else a new one, which is kept when it reads.
    fn fetch_alerts(
        &self,
        place: &Place,
        now: Time,
        cache: &mut MemoryCache,
    ) -> Result<AlertList, ProviderError>;

    /// Makes the alert list of a place from the kept alert answer alone,
    /// fresh or not, with no request. Gives nothing when there is no kept
    /// answer, or when its body does not read as an alert answer.
    fn cached_alerts(&self, place: &Place, cache: &MemoryCache) -> Option<AlertList>;
}

/// The provider that the applet uses, sending its requests through the
/// real HTTP client.
pub fn provider() -> Arc<dyn Provider> {
    Arc::new(nws::Nws::new(Box::new(RealTransport::new())))
}

/// A complete model, for the tests of the code that holds or shows one.
#[cfg(test)]
pub fn sample_model() -> Forecast {
    nws::denver_model()
}

/// A second complete model, of a place in the mountains with snow, for the
/// tests that compare what the popup shows of two places.
#[cfg(test)]
pub fn second_sample_model() -> Forecast {
    nws::leadville_model()
}

/// The alert list of a recorded alert answer, a path under the test data,
/// as if it had arrived at `fetched_at`, for the tests of what the panel
/// and the popup show of the alerts.
#[cfg(test)]
pub fn sample_alerts(file: &str, fetched_at: Time) -> AlertList {
    nws::recorded_alerts(file, fetched_at)
}

/// The same for a test of version 0.2, read through the overlay of the
/// test data.
#[cfg(test)]
pub fn sample_alerts_v02(file: &str, fetched_at: Time) -> AlertList {
    nws::recorded_alerts_v02(file, fetched_at)
}

/// Fetches the model of a place. The cache first forgets the answers of any
/// other place, so that a provider never reads an answer of the wrong one.
pub fn fetch(
    provider: &dyn Provider,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
) -> Result<Forecast, ProviderError> {
    cache.set_place(&place.text);
    provider.fetch(place, now, cache)
}

/// Fetches the alerts of a place, after the cache has forgotten the answers
/// of any other place, as `fetch` does for the forecast.
pub fn fetch_alerts(
    provider: &dyn AlertProvider,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
) -> Result<AlertList, ProviderError> {
    cache.set_place(&place.text);
    provider.fetch_alerts(place, now, cache)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, read_tsv};

    // Each coordinate pair of the expected table gives its place text, with
    // 2 decimals, a trailing zero kept and no `-0.00`; the two numbers read
    // back from the text.
    #[test]
    fn each_coordinate_pair_gives_its_place_text() {
        let rows = read_tsv("expected/coordinates.tsv");
        assert!(rows.len() >= 12);
        for row in rows {
            let latitude: f64 = row["latitude"].parse().unwrap();
            let longitude: f64 = row["longitude"].parse().unwrap();
            let place = Place::new(latitude, longitude);
            assert_eq!(place.text, row["path"], "{latitude},{longitude}");
            let (lat_text, lon_text) = row["path"].split_once(',').unwrap();
            assert_eq!(place.latitude, lat_text.parse::<f64>().unwrap());
            assert_eq!(place.longitude, lon_text.parse::<f64>().unwrap());
        }
    }

    // The condition set has exactly the twelve names, each once, graupel
    // among them.
    #[test]
    fn the_condition_set_has_exactly_twelve_values() {
        let names: Vec<&str> = Condition::ALL.iter().map(|c| c.name()).collect();
        assert_eq!(names, testing::TWELVE_CONDITIONS);
        assert!(names.contains(&"graupel"));
        for condition in Condition::ALL {
            let json = serde_json::to_value(condition).unwrap();
            assert_eq!(json, condition.name());
        }
    }

    fn model_with(current: bool) -> Forecast {
        let mut model = nws::denver_model();
        if !current {
            model.current = None;
        }
        model
    }

    // The age of the panel's data counts from the fetch of the current
    // conditions when there are any, is 0 when the clock is behind that
    // fetch, and counts from the hourly answer when there are no current
    // conditions; the freshness follows the same choice.
    #[test]
    fn age_and_freshness_come_from_the_current_conditions_else_the_hourly_answer() {
        let model = model_with(true);
        let current = model.current.clone().unwrap();
        assert_ne!(current.fetched_at, model.hourly.fetched_at);
        assert_ne!(current.fresh_until, model.hourly.fresh_until);
        let later = current.fetched_at.plus(125);
        assert_eq!(model.age_seconds(later), 125);
        assert_eq!(model.age_seconds(current.fetched_at.plus(-30)), 0);
        assert_eq!(model.fresh_until(), current.fresh_until);

        let model = model_with(false);
        assert_eq!(
            model.age_seconds(later),
            later.seconds_since(model.hourly.fetched_at)
        );
        assert_eq!(model.age_seconds(model.hourly.fetched_at.plus(-1)), 0);
        assert_eq!(model.fresh_until(), model.hourly.fresh_until);
    }

    // The provider in use names itself with its fixed identity text.
    #[test]
    fn the_provider_in_use_has_its_identity() {
        assert_eq!(provider().identity(), "nws");
    }
}
