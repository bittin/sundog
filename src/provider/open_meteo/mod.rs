//! The provider for the Open-Meteo forecast API, `api.open-meteo.com`.
//!
//! The service answers for any place on Earth with one request: the
//! current conditions, the hours and the days of a week, in the place's own
//! time zone. A round makes that request unless the kept answer is still
//! fresh. The service gives no alerts, no station and no text of its own.

mod answer;
mod request;
#[cfg(test)]
mod tests;

use super::{Answer, Daily, Forecast, Place, Provider, ProviderError, Series};
use crate::cache::MemoryCache;
use crate::http::Transport;
use crate::time::Time;
use answer::Body;
use request::KIND;

/// The Open-Meteo provider, with the transport its requests go through.
pub struct OpenMeteo {
    transport: Box<dyn Transport>,
}

impl OpenMeteo {
    pub fn new(transport: Box<dyn Transport>) -> OpenMeteo {
        OpenMeteo { transport }
    }
}

impl Provider for OpenMeteo {
    fn identity(&self) -> &'static str {
        "open-meteo"
    }

    fn kinds(&self) -> &'static [&'static str] {
        &[KIND]
    }

    fn source(&self) -> crate::about::Source {
        crate::about::Source {
            name: "Open-Meteo forecast API",
            address: Some("api.open-meteo.com"),
            attribution: "Weather data by Open-Meteo.com, licensed under CC BY 4.0. \
                          Units converted and values rounded by Sundog.",
        }
    }

    fn fetch(
        &self,
        place: &Place,
        now: Time,
        cache: &mut MemoryCache,
    ) -> Result<Forecast, ProviderError> {
        round(Some(self.transport.as_ref()), cache, place, now)
    }

    fn reads_as(&self, kind: &str, body: &[u8]) -> bool {
        kind == KIND && answer::read(body).is_ok()
    }

    fn cached_model(&self, place: &Place, now: Time, cache: &mut MemoryCache) -> Option<Forecast> {
        round(None, cache, place, now).ok()
    }
}

/// One round for a place: the forecast answer, kept or new, and the model
/// made from it at `now`. With no transport only the kept answer is used,
/// fresh or not.
fn round(
    transport: Option<&dyn Transport>,
    cache: &mut MemoryCache,
    place: &Place,
    now: Time,
) -> Result<Forecast, ProviderError> {
    let (answer, body) = request::get(transport, cache, place, now)?;
    Ok(model(&body, &answer, now))
}

/// The frame of the model of an answer: its time zone and its times, with
/// none of what the service never gives: no town near the place, no
/// station and no words for a day or a period. The current conditions and
/// the entries are not read into it yet, so this model shows no weather.
fn model(body: &Body, answer: &Answer, now: Time) -> Forecast {
    Forecast {
        now,
        time_zone: Some(body.time_zone.clone()),
        nearby: None,
        current: None,
        hourly: Series {
            issued_at: Some(answer.fetched_at),
            fetched_at: answer.fetched_at,
            fresh_until: answer.fresh_until,
            entries: Vec::new(),
        },
        daily: Daily {
            issued_at: Some(answer.fetched_at),
            fetched_at: answer.fetched_at,
            fresh_until: answer.fresh_until,
            entries: Vec::new(),
            periods: Vec::new(),
        },
    }
}
