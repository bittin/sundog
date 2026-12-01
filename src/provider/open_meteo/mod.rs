//! The provider for the Open-Meteo forecast API, `api.open-meteo.com`.
//!
//! The service answers for any place on Earth with one request: the
//! current conditions, the hours and the days of a week, in the place's own
//! time zone. A round makes that request unless the kept answer is still
//! fresh. The service gives no alerts, no station and no text of its own.

mod answer;
mod model;
#[cfg(test)]
mod model_tests;
mod periods;
mod request;
#[cfg(test)]
mod tests;
mod wmo;

use super::{Forecast, Place, Provider, ProviderError};
use crate::cache::MemoryCache;
use crate::http::Transport;
use crate::time::Time;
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
    Ok(model::model(&body, &answer, now))
}
