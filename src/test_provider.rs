//! A second provider, used by the tests only, that shows the cache, the
//! refresh and the view work for any provider through the provider
//! interface alone.
//!
//! It has two kinds of answer of its own, `hourly` and `outlook`, with
//! lifetimes unlike those of the real service, and it keeps both on disk.
//! Its URLs carry no place: the place goes in a header, so that an answer
//! kept for one place would be served for another if the cache ever mixed
//! them up. An `outlook` answer may ask for the `hourly` answer to be
//! dropped, which the provider passes on to the cache.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::cache::MemoryCache;
use crate::http::{Response, Transport, TransportError};
use crate::provider::{
    Answer, Condition, Current, Forecast, Place, Provider, ProviderError, Series, Source,
};
use crate::time::Time;

pub const HOURLY_URL: &str = "https://almanac.test/hourly";
pub const OUTLOOK_URL: &str = "https://almanac.test/outlook";

/// How long each kind stays fresh, in seconds.
pub const HOURLY_LIFETIME: i64 = 120;
pub const OUTLOOK_LIFETIME: i64 = 7200;

/// The word in an `outlook` body that asks for the `hourly` answer to be
/// dropped.
const FORGET_HOURLY: &str = "forget-hourly";

/// The test provider. Its bodies are plain text: `hourly` is a temperature
/// in °C and a condition name, such as `21.5 rain`; `outlook` is a
/// temperature, optionally followed by `forget-hourly`.
pub struct Almanac {
    transport: Arc<dyn Transport>,
}

impl Almanac {
    pub fn new(transport: Arc<dyn Transport>) -> Almanac {
        Almanac { transport }
    }

    /// The answer of one kind: the kept one while it is fresh, else a new
    /// one, which goes to the cache with the kind's lifetime and to disk.
    /// Says whether the answer is new.
    fn answer(
        &self,
        place: &Place,
        now: Time,
        cache: &mut MemoryCache,
        (kind, url, lifetime): (&str, &str, i64),
    ) -> Result<(Answer, bool), ProviderError> {
        if let Some(kept) = cache.get(url)
            && kept.is_fresh(now)
        {
            return Ok((kept.answer(), false));
        }
        let response = self
            .transport
            .get(url, &[("x-place", &place.text)])
            .map_err(|_| ProviderError::Network)?;
        if response.status != 200 {
            return Err(ProviderError::Service {
                status: response.status,
                wait_seconds: None,
            });
        }
        let answer = cache.add(url, kind, &response, lifetime);
        cache.keep_on_disk(url);
        Ok((answer, true))
    }
}

const HOURLY: (&str, &str, i64) = ("hourly", HOURLY_URL, HOURLY_LIFETIME);
const OUTLOOK: (&str, &str, i64) = ("outlook", OUTLOOK_URL, OUTLOOK_LIFETIME);

fn read_hourly(body: &[u8]) -> Option<(f64, Condition)> {
    let text = std::str::from_utf8(body).ok()?;
    let mut words = text.split(' ');
    let celsius = words.next()?.parse().ok()?;
    let name = words.next()?;
    let condition = Condition::ALL.into_iter().find(|c| c.name() == name)?;
    words.next().is_none().then_some((celsius, condition))
}

/// Whether the outlook reads, and whether it asks to drop `hourly`.
fn read_outlook(body: &[u8]) -> Option<bool> {
    let text = std::str::from_utf8(body).ok()?;
    let mut words = text.split(' ');
    words.next()?.parse::<f64>().ok()?;
    match (words.next(), words.next()) {
        (None, _) => Some(false),
        (Some(FORGET_HOURLY), None) => Some(true),
        _ => None,
    }
}

fn model(now: Time, hourly: &Answer, outlook: &Answer) -> Option<Forecast> {
    let (celsius, condition) = read_hourly(&hourly.body)?;
    read_outlook(&outlook.body)?;
    Some(Forecast {
        now,
        time_zone: None,
        nearby: Some("Testville".to_owned()),
        current: Some(Current {
            source: Source::Forecast,
            station: None,
            time: hourly.fetched_at,
            fetched_at: hourly.fetched_at,
            fresh_until: hourly.fresh_until,
            is_day: true,
            condition,
            temperature_c: Some(celsius),
            feels_like_c: None,
            wind_speed_kmh: None,
            wind_direction_deg: None,
            wind_gust_kmh: None,
            humidity_pct: None,
            precip_chance_pct: None,
            snow_mm: None,
        }),
        hourly: Series {
            issued_at: None,
            fetched_at: hourly.fetched_at,
            fresh_until: hourly.fresh_until,
            entries: Vec::new(),
        },
        daily: Series {
            issued_at: None,
            fetched_at: outlook.fetched_at,
            fresh_until: outlook.fresh_until,
            entries: Vec::new(),
        },
    })
}

impl Provider for Almanac {
    fn identity(&self) -> &'static str {
        "almanac"
    }

    fn fetch(
        &self,
        place: &Place,
        now: Time,
        cache: &mut MemoryCache,
    ) -> Result<Forecast, ProviderError> {
        let (hourly, _) = self.answer(place, now, cache, HOURLY)?;
        let (outlook, new) = self.answer(place, now, cache, OUTLOOK)?;
        let unreadable = || ProviderError::Data("unreadable body".to_owned());
        // The request to drop is acted on when the outlook arrives, not
        // again at each round that reuses it.
        if read_outlook(&outlook.body).ok_or_else(unreadable)? && new {
            cache.drop_kind("hourly");
        }
        model(now, &hourly, &outlook).ok_or_else(unreadable)
    }

    fn reads_as(&self, kind: &str, body: &[u8]) -> bool {
        match kind {
            "hourly" => read_hourly(body).is_some(),
            "outlook" => read_outlook(body).is_some(),
            _ => false,
        }
    }

    fn cached_model(&self, _place: &Place, now: Time, cache: &mut MemoryCache) -> Option<Forecast> {
        let hourly = cache.get(HOURLY_URL)?.answer();
        let outlook = cache.get(OUTLOOK_URL)?.answer();
        model(now, &hourly, &outlook)
    }
}

/// A transport that answers each URL for each place with the body that the
/// test set, stamped with the test's clock, and keeps every request.
pub struct Canned {
    clock: Mutex<Time>,
    bodies: Mutex<BTreeMap<(String, String), String>>,
    asked: Mutex<Vec<(String, String)>>,
}

impl Canned {
    pub fn new() -> Arc<Canned> {
        Arc::new(Canned {
            clock: Mutex::new(Time::from_unix(0)),
            bodies: Mutex::new(BTreeMap::new()),
            asked: Mutex::new(Vec::new()),
        })
    }

    /// Sets the body that answers `url` for the place `place`.
    pub fn answer(&self, url: &str, place: &str, body: &str) {
        self.bodies
            .lock()
            .unwrap()
            .insert((url.to_owned(), place.to_owned()), body.to_owned());
    }

    /// Sets the time at which the next answers arrive.
    pub fn set_clock(&self, now: Time) {
        *self.clock.lock().unwrap() = now;
    }

    /// Every request so far as (URL, place), in order.
    pub fn asked(&self) -> Vec<(String, String)> {
        self.asked.lock().unwrap().clone()
    }
}

impl Transport for Canned {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, TransportError> {
        let place = headers
            .iter()
            .find(|(name, _)| *name == "x-place")
            .map_or("", |(_, value)| value)
            .to_owned();
        let key = (url.to_owned(), place);
        self.asked.lock().unwrap().push(key.clone());
        let body = self.bodies.lock().unwrap().get(&key).cloned();
        let body = body.ok_or_else(|| TransportError::Network("no answer set".to_owned()))?;
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: body.into_bytes(),
            received_at: *self.clock.lock().unwrap(),
        })
    }
}

/// A transport whose requests never end, like a connection that hangs.
pub struct Silent;

impl Transport for Silent {
    fn get(&self, _url: &str, _headers: &[(&str, &str)]) -> Result<Response, TransportError> {
        loop {
            std::thread::park();
        }
    }
}

mod tests {
    use super::*;
    use crate::config::Settings;
    use crate::disk_cache::DiskCache;
    use crate::refresh::tests::at;
    use crate::refresh::{Job, Refresh};
    use crate::testing::scratch;
    use crate::units::Unit;
    use crate::view;
    use serde_json::Value;
    use std::fs;
    use std::path::Path;

    const START: i64 = 1_800_000_000;
    const HERE: &str = "39.74,-104.99";
    const THERE: &str = "40.00,-104.99";

    fn here() -> Settings {
        Settings {
            latitude: Some(39.7392),
            longitude: Some(-104.9903),
            ..Settings::default()
        }
    }

    fn there() -> Settings {
        Settings {
            latitude: Some(40.0),
            ..here()
        }
    }

    fn refresh(transport: &Arc<Canned>, disk: Option<&Path>) -> Refresh {
        let provider = Arc::new(Almanac::new(transport.clone()));
        Refresh::new(
            provider,
            disk.map(|f| DiskCache::new(f.to_owned(), "almanac")),
        )
    }

    /// Runs `job`, and every job that follows from it, `second` seconds
    /// after the start on both the boot clock and the wall clock.
    fn run(refresh: &mut Refresh, transport: &Canned, job: Option<Job>, second: u64) {
        let now = Time::from_unix(START + second as i64);
        transport.set_clock(now);
        let mut job = job;
        while let Some(next) = job {
            job = refresh.finished(next.run_at(now), at(second));
        }
    }

    fn shown(refresh: &Refresh, second: u64) -> view::Panel {
        view::panel(
            &refresh.view_state(),
            Time::from_unix(START + second as i64),
        )
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn fresh_until(folder: &Path, name: &str) -> String {
        let file: Value = serde_json::from_slice(&fs::read(folder.join(name)).unwrap()).unwrap();
        file["fresh_until"].as_str().unwrap().to_owned()
    }

    fn asked(urls: &[(&str, &str)]) -> Vec<(String, String)> {
        urls.iter()
            .map(|(u, p)| ((*u).to_owned(), (*p).to_owned()))
            .collect()
    }

    // A provider with two kinds of its own goes through the common code
    // unchanged. Its first round asks both kinds; each is kept in memory
    // with its own lifetime and written to disk, and the panel shows its
    // model. A round 15 min later asks only the kind that is no longer
    // fresh. After a restart the files give the model before any request.
    // When an outlook asks for it, the hourly answer is dropped from memory
    // and disk, and the next round asks for it again.
    #[test]
    fn a_second_provider_goes_through_the_cache_the_disk_the_refresh_and_the_view() {
        let folder = scratch("second-provider");
        let transport = Canned::new();
        transport.answer(HOURLY_URL, HERE, "21.5 rain");
        transport.answer(OUTLOOK_URL, HERE, "28.0");
        let mut first = refresh(&transport, Some(&folder));
        let load = first.settings_changed(here(), at(0));
        run(&mut first, &transport, load, 0);
        assert_eq!(
            transport.asked(),
            asked(&[(HOURLY_URL, HERE), (OUTLOOK_URL, HERE)])
        );
        let model = first.model().unwrap();
        let current = model.current.as_ref().unwrap();
        assert_eq!(
            current.fresh_until,
            Time::from_unix(START + HOURLY_LIFETIME)
        );
        assert_eq!(
            model.daily.fresh_until,
            Time::from_unix(START + OUTLOOK_LIFETIME)
        );
        assert_eq!(
            names(&folder),
            ["almanac-hourly.json", "almanac-outlook.json"]
        );
        let hourly_until = Time::from_unix(START + HOURLY_LIFETIME).to_string();
        let outlook_until = Time::from_unix(START + OUTLOOK_LIFETIME).to_string();
        assert_eq!(fresh_until(&folder, "almanac-hourly.json"), hourly_until);
        assert_eq!(fresh_until(&folder, "almanac-outlook.json"), outlook_until);
        let panel = shown(&first, 0);
        assert_eq!(panel.icon, "weather-showers-symbolic");
        assert_eq!(panel.text, "71°F");
        assert_eq!(panel.tooltip, ["Testville", "Updated just now ago"]);

        let round = first.poll(at(900));
        assert!(round.is_some());
        run(&mut first, &transport, round, 900);
        assert_eq!(transport.asked().len(), 3);
        assert_eq!(transport.asked()[2], asked(&[(HOURLY_URL, HERE)])[0]);

        let restarted = Canned::new();
        restarted.answer(HOURLY_URL, HERE, "19.0 cloudy");
        restarted.answer(OUTLOOK_URL, HERE, "27.0 forget-hourly");
        let mut second = refresh(&restarted, Some(&folder));
        let load = second.settings_changed(here(), at(0)).unwrap();
        restarted.set_clock(Time::from_unix(START + 1200));
        let round = second.finished(load.run_at(Time::from_unix(START + 1200)), at(0));
        assert!(restarted.asked().is_empty());
        let panel = shown(&second, 1200);
        assert_eq!(panel.text, "71°F");
        assert_eq!(panel.tooltip, ["Testville", "Updated 5 min ago"]);

        // The restarted run's first round asks again only for the hourly
        // answer, whose two minutes are over; the outlook from disk is
        // still fresh, so its request to drop the hourly answer is not
        // seen until it is asked again, after its two hours.
        run(&mut second, &restarted, round, 1200);
        assert_eq!(restarted.asked(), asked(&[(HOURLY_URL, HERE)]));
        assert_eq!(shown(&second, 1200).text, "66°F");
        let round = second.poll(at(7300));
        run(&mut second, &restarted, round, 7300);
        assert_eq!(
            restarted.asked()[1..],
            asked(&[(HOURLY_URL, HERE), (OUTLOOK_URL, HERE)])
        );
        assert_eq!(names(&folder), ["almanac-outlook.json"]);
        // The dropped answer is gone from memory too, not from the file
        // alone, while the outlook that asked for the drop stays.
        assert!(second.kept(HOURLY_URL).is_none());
        assert!(second.kept(OUTLOOK_URL).is_some());
        let round = second.poll(at(8200));
        run(&mut second, &restarted, round, 8200);
        assert_eq!(restarted.asked()[3..], asked(&[(HOURLY_URL, HERE)]));
        assert_eq!(
            names(&folder),
            ["almanac-hourly.json", "almanac-outlook.json"]
        );
    }

    // With no place, no job starts for a day of ticks, no request is made
    // and the cache folder is not read: a file there that would be refused
    // is still in place. A place starts the rounds. A new unit changes the
    // text at once and starts nothing. A new place shows the waiting view,
    // starts a round at once, and that round asks both kinds again for the
    // new place although the answers of the old one are still fresh.
    #[test]
    fn a_new_place_starts_a_round_a_new_unit_only_the_view_and_no_place_nothing() {
        let folder = scratch("second-provider-settings");
        fs::write(folder.join("almanac-hourly.json"), "not a cache file").unwrap();
        let transport = Canned::new();
        transport.answer(HOURLY_URL, HERE, "21.5 rain");
        transport.answer(OUTLOOK_URL, HERE, "28.0");
        transport.answer(HOURLY_URL, THERE, "-3.0 snow");
        transport.answer(OUTLOOK_URL, THERE, "1.0");
        let mut refresh = refresh(&transport, Some(&folder));

        assert!(
            refresh
                .settings_changed(Settings::default(), at(0))
                .is_none()
        );
        for second in (30..86_400).step_by(30) {
            assert!(refresh.tick(at(second)).is_none());
        }
        assert!(transport.asked().is_empty());
        assert_eq!(names(&folder), ["almanac-hourly.json"]);
        let panel = shown(&refresh, 0);
        assert_eq!(panel.tooltip, ["No place set"]);
        assert_eq!(panel.text, "--°F");

        let load = refresh.settings_changed(here(), at(86_400));
        run(&mut refresh, &transport, load, 86_400);
        assert_eq!(transport.asked().len(), 2);
        assert_eq!(shown(&refresh, 86_400).text, "71°F");

        let celsius = Settings {
            unit: Unit::Celsius,
            ..here()
        };
        assert!(refresh.settings_changed(celsius, at(86_410)).is_none());
        assert_eq!(shown(&refresh, 86_410).text, "22°C");
        assert_eq!(transport.asked().len(), 2);

        let elsewhere = Settings {
            unit: Unit::Celsius,
            ..there()
        };
        let round = refresh.settings_changed(elsewhere, at(86_420));
        assert!(round.is_some());
        assert_eq!(
            shown(&refresh, 86_420),
            view::Panel {
                icon: "weather-symbolic",
                text: "--°C".to_owned(),
                tooltip: vec!["Waiting for the forecast".to_owned()],
            }
        );
        run(&mut refresh, &transport, round, 86_420);
        assert_eq!(
            transport.asked()[2..],
            asked(&[(HOURLY_URL, THERE), (OUTLOOK_URL, THERE)])
        );
        assert_eq!(shown(&refresh, 86_420).text, "-3°C");

        assert!(
            refresh
                .settings_changed(Settings::default(), at(86_430))
                .is_none()
        );
        assert_eq!(shown(&refresh, 86_430).tooltip, ["No place set"]);
        for second in (86_460..172_800).step_by(30) {
            assert!(refresh.tick(at(second)).is_none());
        }
        assert_eq!(transport.asked().len(), 4);
    }
}
