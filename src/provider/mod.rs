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
    pub daily: Daily,
}

/// The daily entries in date order, with the times of the answer they came
/// from, and the periods of that answer that are still to come.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Daily {
    /// When the service made the forecast, if it said.
    pub issued_at: Option<Time>,
    /// When the applet received the answer.
    pub fetched_at: Time,
    /// Until when the cache counts that answer as fresh.
    pub fresh_until: Time,
    pub entries: Vec<DailyEntry>,
    /// Each half-day period of the forecast that ends after now, in the
    /// order of the answer. A daily entry joins a day to its night, so a
    /// night before the first day, such as tonight in the evening, is in
    /// no entry; it is here, for the line of the next period.
    pub periods: Vec<ForecastPeriod>,
}

/// One half-day period of the forecast as the service names and words it,
/// such as `Tonight` or `Tuesday`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ForecastPeriod {
    pub name: Option<String>,
    pub start: Time,
    pub end: Time,
    pub is_day: bool,
    pub condition: Condition,
    /// The service's short words for the period, such as `Mostly Sunny`.
    pub short_text: Option<String>,
    pub temperature_c: Option<f64>,
    pub precip_chance_pct: Option<f64>,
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
/// A provider maps its own codes to these 37; nothing else reaches the
/// view. The sky words follow the share of the sky that cloud covers:
/// mostly clear is up to about three eighths, partly cloudy three to five,
/// mostly cloudy five to seven, cloudy the whole sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Clear,
    MostlyClear,
    PartlyCloudy,
    MostlyCloudy,
    Cloudy,
    /// The sky conditions above with a wind of about 20 mph or more.
    WindyClear,
    WindyMostlyClear,
    WindyPartlyCloudy,
    WindyMostlyCloudy,
    WindyCloudy,
    Fog,
    Haze,
    Smoke,
    /// Dust or sand in the air.
    Dust,
    Showers,
    /// Showers here and there, with a mostly clear sky between them.
    ShowersMostlyClear,
    Rain,
    /// Rain that freezes on the ground into a glaze of ice.
    FreezingRain,
    RainFreezingRain,
    Snow,
    RainSnow,
    Blizzard,
    /// Ice pellets: frozen raindrops that bounce.
    Sleet,
    RainSleet,
    SnowSleet,
    SnowFreezingRain,
    /// Soft pellets of snow, also called snow pellets or small hail. Hail
    /// itself is no condition of its own.
    Graupel,
    Thunderstorm,
    /// Scattered thunderstorms, with a partly cloudy sky between them.
    ThunderstormPartlyCloudy,
    /// Isolated thunderstorms, with a mostly clear sky between them.
    ThunderstormMostlyClear,
    Tornado,
    Hurricane,
    TropicalStorm,
    Hot,
    Cold,
    /// Severe weather of no named kind, for a provider that gives only a
    /// general class of it. The NWS provider names each kind, so nothing
    /// builds this yet; it stays so that a second provider has it and its
    /// icon keeps its meaning.
    #[allow(dead_code)]
    Severe,
    Unknown,
}

/// The coarser set of twelve conditions that the popup's icons and words
/// cover, and that the panel's icon files were first drawn for. Each
/// condition maps to the one of these that its weather code gave before
/// the set grew, so that those parts show what they showed then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BroadCondition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Showers,
    Rain,
    Snow,
    /// Any mix of rain, snow and ice, and ice pellets alone.
    Sleet,
    Graupel,
    Thunderstorm,
    Severe,
    Unknown,
}

impl Condition {
    /// The condition of the coarser set that this one refines: the heat,
    /// the cold and a windy clear sky are clear; the windy skies, haze,
    /// smoke and dust, a blizzard and the shower and storm forms take the
    /// sky or weather they hold; every mix with ice is sleet; the named
    /// storms are severe weather.
    pub fn broad(self) -> BroadCondition {
        use BroadCondition as B;
        match self {
            Condition::Clear | Condition::WindyClear | Condition::Hot | Condition::Cold => B::Clear,
            Condition::MostlyClear
            | Condition::PartlyCloudy
            | Condition::WindyMostlyClear
            | Condition::WindyPartlyCloudy => B::PartlyCloudy,
            Condition::MostlyCloudy
            | Condition::Cloudy
            | Condition::WindyMostlyCloudy
            | Condition::WindyCloudy => B::Cloudy,
            Condition::Fog | Condition::Haze | Condition::Smoke | Condition::Dust => B::Fog,
            Condition::Showers | Condition::ShowersMostlyClear => B::Showers,
            Condition::Rain => B::Rain,
            Condition::Snow | Condition::Blizzard => B::Snow,
            Condition::Sleet
            | Condition::RainSnow
            | Condition::RainSleet
            | Condition::SnowSleet
            | Condition::FreezingRain
            | Condition::RainFreezingRain
            | Condition::SnowFreezingRain => B::Sleet,
            Condition::Graupel => B::Graupel,
            Condition::Thunderstorm
            | Condition::ThunderstormPartlyCloudy
            | Condition::ThunderstormMostlyClear => B::Thunderstorm,
            Condition::Tornado
            | Condition::Hurricane
            | Condition::TropicalStorm
            | Condition::Severe => B::Severe,
            Condition::Unknown => B::Unknown,
        }
    }
}

// The list is for the tests, which go through every condition.
#[cfg(test)]
impl Condition {
    pub const ALL: [Condition; 37] = [
        Condition::Clear,
        Condition::MostlyClear,
        Condition::PartlyCloudy,
        Condition::MostlyCloudy,
        Condition::Cloudy,
        Condition::WindyClear,
        Condition::WindyMostlyClear,
        Condition::WindyPartlyCloudy,
        Condition::WindyMostlyCloudy,
        Condition::WindyCloudy,
        Condition::Fog,
        Condition::Haze,
        Condition::Smoke,
        Condition::Dust,
        Condition::Showers,
        Condition::ShowersMostlyClear,
        Condition::Rain,
        Condition::FreezingRain,
        Condition::RainFreezingRain,
        Condition::Snow,
        Condition::RainSnow,
        Condition::Blizzard,
        Condition::Sleet,
        Condition::RainSleet,
        Condition::SnowSleet,
        Condition::SnowFreezingRain,
        Condition::Graupel,
        Condition::Thunderstorm,
        Condition::ThunderstormPartlyCloudy,
        Condition::ThunderstormMostlyClear,
        Condition::Tornado,
        Condition::Hurricane,
        Condition::TropicalStorm,
        Condition::Hot,
        Condition::Cold,
        Condition::Severe,
        Condition::Unknown,
    ];
}

impl Condition {
    /// The words for the condition in the tooltip. Each condition has its
    /// own words, so that the words alone tell every icon from the others:
    /// graupel, sleet and each mix with ice are named apart, and a windy
    /// sky names both its sky and the wind.
    pub fn text(self) -> &'static str {
        match self {
            Condition::Clear => "Clear",
            Condition::MostlyClear => "Mostly clear",
            Condition::PartlyCloudy => "Partly cloudy",
            Condition::MostlyCloudy => "Mostly cloudy",
            Condition::Cloudy => "Cloudy",
            Condition::WindyClear => "Clear and windy",
            Condition::WindyMostlyClear => "Mostly clear and windy",
            Condition::WindyPartlyCloudy => "Partly cloudy and windy",
            Condition::WindyMostlyCloudy => "Mostly cloudy and windy",
            Condition::WindyCloudy => "Cloudy and windy",
            Condition::Fog => "Fog",
            Condition::Haze => "Haze",
            Condition::Smoke => "Smoke",
            Condition::Dust => "Dust",
            Condition::Showers => "Showers",
            Condition::ShowersMostlyClear => "Showers, mostly clear",
            Condition::Hot => "Hot",
            Condition::Cold => "Cold",
            Condition::Rain => "Rain",
            Condition::FreezingRain => "Freezing rain",
            Condition::RainFreezingRain => "Rain and freezing rain",
            Condition::Snow => "Snow",
            Condition::RainSnow => "Rain and snow",
            Condition::Blizzard => "Blizzard",
            Condition::Sleet => "Sleet",
            Condition::RainSleet => "Rain and sleet",
            Condition::SnowSleet => "Snow and sleet",
            Condition::SnowFreezingRain => "Snow and freezing rain",
            Condition::Graupel => "Graupel",
            Condition::Thunderstorm => "Thunderstorm",
            Condition::ThunderstormPartlyCloudy => "Thunderstorm, partly cloudy",
            Condition::ThunderstormMostlyClear => "Thunderstorm, mostly clear",
            Condition::Tornado => "Tornado",
            Condition::Hurricane => "Hurricane",
            Condition::TropicalStorm => "Tropical storm",
            Condition::Severe => "Severe weather",
            Condition::Unknown => "Unknown",
        }
    }

    /// The name of the condition as the expected files write it, which is
    /// also how its icon files are named.
    pub fn name(self) -> &'static str {
        match self {
            Condition::Clear => "clear",
            Condition::MostlyClear => "mostly_clear",
            Condition::PartlyCloudy => "partly_cloudy",
            Condition::MostlyCloudy => "mostly_cloudy",
            Condition::Cloudy => "cloudy",
            Condition::WindyClear => "windy_clear",
            Condition::WindyMostlyClear => "windy_mostly_clear",
            Condition::WindyPartlyCloudy => "windy_partly_cloudy",
            Condition::WindyMostlyCloudy => "windy_mostly_cloudy",
            Condition::WindyCloudy => "windy_cloudy",
            Condition::Fog => "fog",
            Condition::Haze => "haze",
            Condition::Smoke => "smoke",
            Condition::Dust => "dust",
            Condition::Showers => "showers",
            Condition::ShowersMostlyClear => "showers_mostly_clear",
            Condition::Rain => "rain",
            Condition::FreezingRain => "freezing_rain",
            Condition::RainFreezingRain => "rain_freezing_rain",
            Condition::Snow => "snow",
            Condition::RainSnow => "rain_snow",
            Condition::Blizzard => "blizzard",
            Condition::Sleet => "sleet",
            Condition::RainSleet => "rain_sleet",
            Condition::SnowSleet => "snow_sleet",
            Condition::SnowFreezingRain => "snow_freezing_rain",
            Condition::Graupel => "graupel",
            Condition::Thunderstorm => "thunderstorm",
            Condition::ThunderstormPartlyCloudy => "thunderstorm_partly_cloudy",
            Condition::ThunderstormMostlyClear => "thunderstorm_mostly_clear",
            Condition::Tornado => "tornado",
            Condition::Hurricane => "hurricane",
            Condition::TropicalStorm => "tropical_storm",
            Condition::Hot => "hot",
            Condition::Cold => "cold",
            Condition::Severe => "severe",
            Condition::Unknown => "unknown",
        }
    }

    /// The condition of a name of the expected files.
    #[cfg(test)]
    pub fn from_name(name: &str) -> Option<Condition> {
        Condition::ALL.into_iter().find(|c| c.name() == name)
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

/// The alert list of a recorded alert answer, a path under the test data
/// read through the overlay of version 0.2, as if it had arrived at
/// `fetched_at`, for the tests of what the panel and the popup show of the
/// alerts.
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

    // The condition set has exactly the 37 names, each once, graupel and
    // the earlier twelve among them, and each is written by its name.
    #[test]
    fn the_condition_set_has_exactly_its_values() {
        let names: Vec<&str> = Condition::ALL.iter().map(|c| c.name()).collect();
        assert_eq!(names, testing::CONDITIONS);
        assert!(names.contains(&"graupel"));
        assert!(testing::TWELVE_CONDITIONS.iter().all(|n| names.contains(n)));
        for condition in Condition::ALL {
            let json = serde_json::to_value(condition).unwrap();
            assert_eq!(json, condition.name());
            assert_eq!(Condition::from_name(condition.name()), Some(condition));
        }
    }

    // Each condition maps to the one of the earlier twelve that its weather
    // code gave before the set grew; each of the twelve maps to itself.
    #[test]
    fn each_condition_maps_to_the_earlier_condition_of_its_code() {
        let earlier = [
            ("clear", &["windy_clear", "hot", "cold"][..]),
            (
                "partly_cloudy",
                &["mostly_clear", "windy_mostly_clear", "windy_partly_cloudy"],
            ),
            (
                "cloudy",
                &["mostly_cloudy", "windy_mostly_cloudy", "windy_cloudy"],
            ),
            ("fog", &["haze", "smoke", "dust"]),
            ("showers", &["showers_mostly_clear"]),
            ("snow", &["blizzard"]),
            (
                "sleet",
                &[
                    "rain_snow",
                    "rain_sleet",
                    "snow_sleet",
                    "freezing_rain",
                    "rain_freezing_rain",
                    "snow_freezing_rain",
                ],
            ),
            (
                "thunderstorm",
                &["thunderstorm_partly_cloudy", "thunderstorm_mostly_clear"],
            ),
            ("severe", &["tornado", "hurricane", "tropical_storm"]),
        ];
        let broad_of = |name: &str| Condition::from_name(name).unwrap().broad();
        let mut mapped = 0;
        for (to, from) in earlier {
            for name in from {
                assert_eq!(broad_of(name), broad_of(to), "{name}");
                mapped += 1;
            }
        }
        assert_eq!(mapped, 25);
        let twelve: std::collections::BTreeSet<_> = testing::TWELVE_CONDITIONS
            .iter()
            .map(|name| format!("{:?}", broad_of(name)))
            .collect();
        assert_eq!(
            twelve.len(),
            12,
            "two of the twelve share a broad condition"
        );
        for name in testing::TWELVE_CONDITIONS {
            let words = format!("{:?}", broad_of(name)).to_lowercase();
            assert_eq!(words, name.replace('_', ""), "{name}");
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
