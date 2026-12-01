//! The forecast that the panel shows, and the work that keeps it current.
//!
//! `Refresh` holds the settings, the schedule, the memory cache and the
//! last model. It never waits: each change of the settings, each tick of
//! the clocks and each end of a background job is a quick change of memory
//! that may hand back a new job. A job, the start-up read of the disk cache
//! or one round of requests, carries the memory cache with it and gives it
//! back when it ends, so that the applet can run it on another thread while
//! the panel keeps answering. Only one job counts at a time: a change of
//! place abandons the job that runs, whose results are then dropped, and
//! starts the round of the new place at once.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::cache::MemoryCache;
use crate::config::Settings;
use crate::disk_cache::{self, DiskCache};
use crate::popup::{Clock, DecimalMark};
#[cfg(test)]
use crate::provider::alerts::Alert;
use crate::provider::{AlertList, Forecast, Place, Provider, ProviderError};
use crate::schedule::{Clocks, MAX_ERROR_WAIT_SECONDS, Outcome, Schedule};
use crate::system::System;
use crate::time::Time;
use crate::units::Unit;
use crate::view;
use crate::viewed::Viewed;

/// Work that touches the disk or the network, to run off the applet's
/// update and view.
#[derive(Clone)]
pub struct Job {
    work: Work,
    provider: Arc<dyn Provider>,
    disk: Option<DiskCache>,
    place: Place,
    cache: MemoryCache,
    /// The job's number, which its result carries back, so that the result
    /// of an abandoned job is known when it arrives.
    id: u64,
    /// Set when the place changed while the job ran. The job then writes
    /// none of its answers to disk; its requests may still be open, and
    /// are left to end.
    abandoned: Arc<AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    /// Read the usable cache files and make a model and an alert list from
    /// them.
    Load,
    /// Run the forecast requests of one round.
    Round,
    /// Run the alert request that ends a round, once its forecast is
    /// applied, so that a slow alert answer never holds back the forecast.
    Alerts,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Job")
            .field("work", &self.work)
            .field("place", &self.place.text)
            .finish()
    }
}

/// What a job gives back: the memory cache, and what the job made.
#[derive(Clone, Debug)]
pub struct Done {
    id: u64,
    place: Place,
    cache: MemoryCache,
    given: Given,
}

#[derive(Clone, Debug)]
enum Given {
    /// The model of the cached answers when they were enough, and the
    /// alert list of the cached alert answer when there was one.
    Load {
        model: Option<Forecast>,
        alerts: Option<AlertList>,
    },
    /// The model of a round, or its error.
    Round(Result<Forecast, ProviderError>),
    /// The alert list of a round, or the alert error.
    Alerts(Result<AlertList, ProviderError>),
}

impl Done {
    /// Whether the job was the start-up read of the disk cache.
    pub fn is_load(&self) -> bool {
        matches!(self.given, Given::Load { .. })
    }
}

impl Job {
    /// The job's number, which a job that ends without a result reports.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Runs the job at the current wall-clock time.
    pub fn run(self) -> Done {
        self.run_at(Time::now())
    }

    /// Runs the job with `now` as the wall-clock time of its requests and
    /// its model. A panic inside the provider is caught and taken as a
    /// failed round with an empty cache, so that the refresh goes on. In
    /// the tests the panic goes on instead: there it is a failed assertion
    /// or a request outside the test's scenario, and taken as a failed
    /// round it would let a test that expects a failed round pass.
    pub fn run_at(self, now: Time) -> Done {
        let Job {
            work,
            provider,
            disk,
            place,
            mut cache,
            id,
            abandoned,
        } = self;
        let provider = provider.as_ref();
        let ran = catch_unwind(AssertUnwindSafe(|| match work {
            Work::Load => {
                let model =
                    disk_cache::load_at_start(provider, disk.as_ref(), &place, now, &mut cache);
                Given::Load {
                    model,
                    alerts: disk_cache::alerts_at_start(provider, &place, &cache),
                }
            }
            Work::Round => Given::Round(disk_cache::round(
                provider,
                disk.as_ref(),
                &place,
                now,
                &mut cache,
                &abandoned,
            )),
            // The refresh makes this job only for a provider that gives
            // alerts; a provider that does not would get no request.
            Work::Alerts => Given::Alerts(match provider.alerts() {
                Some(alerts) => disk_cache::alerts_round(
                    alerts,
                    disk.as_ref(),
                    &place,
                    now,
                    &mut cache,
                    &abandoned,
                ),
                None => Err(ProviderError::Data("no alerts".to_owned())),
            }),
        }));
        match ran {
            Ok(given) => Done {
                id,
                place,
                cache,
                given,
            },
            Err(panic) => {
                if cfg!(test) {
                    std::panic::resume_unwind(panic);
                }
                crate::log("a round stopped on an internal error");
                let internal = || ProviderError::Data("internal error".to_owned());
                Done {
                    id,
                    place,
                    cache: MemoryCache::new(),
                    given: match work {
                        Work::Load => Given::Load {
                            model: None,
                            alerts: None,
                        },
                        Work::Round => Given::Round(Err(internal())),
                        Work::Alerts => Given::Alerts(Err(internal())),
                    },
                }
            }
        }
    }
}

/// The state of the forecast and of its refresh.
pub struct Refresh {
    provider: Arc<dyn Provider>,
    disk: Option<DiskCache>,
    /// The settings, once the first reading of them has arrived.
    settings: Option<Settings>,
    /// The unit, clock and decimal mark that the settings on "System
    /// settings" take.
    system: System,
    place: Option<Place>,
    schedule: Schedule,
    /// The memory cache, while no job holds it.
    cache: Option<MemoryCache>,
    model: Option<Forecast>,
    error: Option<ProviderError>,
    /// The alert list of the last alert answer that read, for the
    /// configured place.
    alerts: Option<AlertList>,
    /// The error of the last alert request, when it failed. It fails no
    /// round: the forecast alone decides how a round ended.
    alert_error: Option<ProviderError>,
    /// The boot time until which no alert request is made, because an
    /// alert error asked for that wait. It is kept apart from the
    /// schedule's wait, so that the rounds still ask for the forecast.
    alert_wait_until: Option<Duration>,
    /// How the forecast of the round ended, while the alert request that
    /// ends the round runs; the schedule hears of it only when both ended.
    round_outcome: Option<Outcome>,
    /// The number and the abandon flag of the job that runs, while one
    /// does.
    running: Option<(u64, Arc<AtomicBool>)>,
    /// The number of the last job started.
    last_job: u64,
    /// The alerts whose full statement the user opened, of every place.
    viewed: Viewed,
    /// The number of the last change of `viewed`, which the applet writes
    /// to disk; it numbers the writes so that the latest set is written
    /// last.
    viewed_changes: u64,
}

impl Refresh {
    /// A refresh that does nothing until the settings arrive.
    pub fn new(provider: Arc<dyn Provider>, disk: Option<DiskCache>) -> Refresh {
        Refresh {
            provider,
            disk,
            settings: None,
            system: System::default(),
            place: None,
            schedule: Schedule::new(crate::config::DEFAULT_REFRESH_MINUTES),
            cache: Some(MemoryCache::new()),
            model: None,
            error: None,
            alerts: None,
            alert_error: None,
            alert_wait_until: None,
            round_outcome: None,
            running: None,
            last_job: 0,
            viewed: Viewed::default(),
            viewed_changes: 0,
        }
    }

    /// The alert list of the configured place, active alerts or not, when
    /// an alert answer has read for it.
    pub fn alerts(&self) -> Option<&AlertList> {
        self.alerts.as_ref()
    }

    /// The alerts to show at `now`: the active ones, in the order in which
    /// they are shown. Computed again at each call, so that an alert that
    /// has ended goes at the next tick with no new answer.
    // The panel and the popup work the active alerts out from `alerts`
    // themselves, with the same rule, at the clock they are drawn at; only
    // the tests read this, so it is not built into the applet.
    #[cfg(test)]
    pub fn active_alerts(&self, now: Time) -> Vec<&Alert> {
        self.alerts
            .as_ref()
            .map_or(Vec::new(), |list| list.active(now))
    }

    /// Holds `alerts` and `error` as the alert list and the alert error, as
    /// the end of a round would, so that a test of what shows them needs no
    /// round.
    #[cfg(test)]
    pub fn hold_alerts(&mut self, alerts: Option<AlertList>, error: Option<ProviderError>) {
        match alerts {
            Some(list) => self.hold_list(list),
            None => self.alerts = None,
        }
        self.alert_error = error;
    }

    /// Holds `model` and `error` as the forecast and the error of the last
    /// round, as the end of a round would, so that a test of what shows
    /// them needs no round.
    #[cfg(test)]
    pub fn hold_forecast(&mut self, model: Option<Forecast>, error: Option<ProviderError>) {
        self.model = model;
        self.error = error;
    }

    /// Holds a new alert list of the configured place, and drops from the
    /// read alerts the IDs of this place that the list no longer holds.
    fn hold_list(&mut self, list: AlertList) {
        if let Some(place) = &self.place {
            let ids: Vec<&str> = list.alerts.iter().map(|a| a.id.as_str()).collect();
            if self.viewed.list(&place.text, &ids) {
                self.viewed_changes += 1;
            }
        }
        self.alerts = Some(list);
    }

    /// The alerts whose full statement the user opened.
    pub fn viewed(&self) -> &Viewed {
        &self.viewed
    }

    /// Takes the set read from disk at start, before any alert list is
    /// held. It counts as no change, since the disk holds it already.
    pub fn start_viewed(&mut self, viewed: Viewed) {
        self.viewed = viewed;
    }

    /// The number of the last change of the read alerts; 0 before any.
    pub fn viewed_changes(&self) -> u64 {
        self.viewed_changes
    }

    /// The user opened the full statement of the alert `id`. Only an
    /// alert that is active at `now` in the list of the configured place
    /// counts; it is then read, kept with that place. Gives whether the
    /// set changed.
    pub fn statement_opened(&mut self, id: &str, now: Time) -> bool {
        let (Some(place), Some(list)) = (&self.place, &self.alerts) else {
            return false;
        };
        if !list.active(now).iter().any(|alert| alert.id == id) {
            return false;
        }
        let changed = self.viewed.open(id, &place.text);
        if changed {
            self.viewed_changes += 1;
        }
        changed
    }

    /// The error of the last alert request, when it failed.
    pub fn alert_error(&self) -> Option<&ProviderError> {
        self.alert_error.as_ref()
    }

    /// The settings, once they have been read.
    pub fn settings(&self) -> Option<&Settings> {
        self.settings.as_ref()
    }

    /// The model to show, when there is one for the configured place.
    pub fn model(&self) -> Option<&Forecast> {
        self.model.as_ref()
    }

    /// How the forecast's provider names itself on the About page.
    pub fn source(&self) -> crate::about::Source {
        self.provider.source()
    }

    /// The error of the last round, when it failed.
    pub fn error(&self) -> Option<&ProviderError> {
        self.error.as_ref()
    }

    /// The configured place, when the settings hold a usable one.
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    /// Whether no job is running: a job holds the memory cache while it
    /// runs. Tests use it to see that an action started no round.
    #[cfg(test)]
    pub fn idle(&self) -> bool {
        self.cache.is_some()
    }

    /// The number of the job that runs, while one does.
    #[cfg(test)]
    pub fn running_job(&self) -> Option<u64> {
        self.running.as_ref().map(|(id, _)| *id)
    }

    /// The answer that the memory cache holds for `url`, while no job has
    /// the cache. Tests use it to see what a round kept or dropped.
    #[cfg(test)]
    pub fn kept(&self, url: &str) -> Option<&crate::cache::Cached> {
        self.cache.as_ref()?.get(url)
    }

    /// What the system gives the settings that follow it. A new value
    /// changes only what is shown, so it starts no round.
    pub fn set_system(&mut self, system: System) {
        self.system = system;
    }

    pub fn system(&self) -> &System {
        &self.system
    }

    /// One value of the settings as read, or of their defaults until the
    /// first reading.
    fn setting<T>(&self, value: impl Fn(&Settings) -> T) -> T {
        match &self.settings {
            Some(settings) => value(settings),
            None => value(&Settings::default()),
        }
    }

    /// The unit to show temperatures in.
    pub fn unit(&self) -> Unit {
        self.setting(|s| s.unit).applied(&self.system)
    }

    /// The clock that times are written on.
    pub fn clock(&self) -> Clock {
        self.setting(|s| s.clock).applied(&self.system)
    }

    /// The mark that snow amounts are written with.
    pub fn decimal_mark(&self) -> DecimalMark {
        self.setting(|s| s.decimal_mark).applied(&self.system)
    }

    /// What the panel shows, from memory only. Until the settings are read
    /// the applet counts as waiting for the forecast, not as having no
    /// place, since the place may be in the files not read yet. The refresh
    /// does not know the system's zone, which the applet holds; it gives no
    /// zone, and the applet sets it.
    pub fn view_state(&self) -> view::State<'_> {
        view::State {
            model: self.model(),
            error: self.error(),
            no_place: self.settings.is_some() && self.place.is_none(),
            unit: self.unit(),
            refresh_minutes: self
                .settings
                .as_ref()
                .map_or(crate::config::DEFAULT_REFRESH_MINUTES, |s| {
                    s.refresh_minutes
                }),
            alerts: self.alerts(),
            place: self.settings.as_ref().and_then(Settings::coordinates),
            viewed: Some(&self.viewed),
            alert_mark: self
                .settings
                .as_ref()
                .map_or_else(Default::default, |s| s.alert_mark),
            clock: self.clock(),
            system_zone: None,
        }
    }

    /// The boot time at which the next round is due, so that the applet
    /// can wake then.
    pub fn due(&self) -> Option<std::time::Duration> {
        self.schedule.due()
    }

    #[cfg(test)]
    pub fn failures(&self) -> u32 {
        self.schedule.failures()
    }

    /// New settings have been read. The first reading starts the applet:
    /// with a place, the disk cache is read before any request. Later, a
    /// new place drops the model and the answers of the old one and is
    /// asked at once, and a new interval applies from the next wait. A new
    /// unit only changes what the view shows.
    pub fn settings_changed(&mut self, settings: Settings, now: Clocks) -> Option<Job> {
        let first = self.settings.is_none();
        let old = self.settings.replace(settings.clone());
        if old.as_ref().map(|o| o.refresh_minutes) != Some(settings.refresh_minutes) {
            self.schedule.interval_changed(settings.refresh_minutes);
        }
        let place = settings.place();
        let place_changed = place.as_ref().map(|p| &p.text) != self.place.as_ref().map(|p| &p.text);
        self.place = place;
        if first {
            return match &self.place {
                Some(place) => self.job(Work::Load, place.clone()),
                None => None,
            };
        }
        if place_changed {
            self.model = None;
            self.error = None;
            // The alerts, their error and its wait were those of the old
            // place, and say nothing of the new one.
            self.alerts = None;
            self.alert_error = None;
            self.alert_wait_until = None;
            self.round_outcome = None;
            // The job of the old place is abandoned rather than waited for:
            // its requests may hang for up to the timeouts of the client,
            // and the new place should not wait behind them.
            if let Some((_, abandoned)) = self.running.take() {
                abandoned.store(true, Ordering::SeqCst);
                self.schedule.abandon();
            }
            self.cache = Some(MemoryCache::new());
            match self.place {
                Some(_) => self.schedule.place_changed(now),
                None => self.schedule.no_place(),
            }
        }
        self.poll(now)
    }

    /// Every setting went back to its default, which sets no place: the
    /// change applies as a change of the settings, and then the memory
    /// cache, the alert list and the set of read alerts are emptied, as on
    /// a new install. Gives the job that the change starts, if any, and the
    /// number of the change of the read alerts, which the removal of their
    /// file takes so that no older write lands after it.
    pub fn restore(&mut self, defaults: Settings, now: Clocks) -> (Option<Job>, u64) {
        let job = self.settings_changed(defaults, now);
        // The defaults have no place, so a job that still runs belongs to
        // no place now: its answers must not reach the emptied cache.
        if let Some((_, abandoned)) = self.running.take() {
            abandoned.store(true, Ordering::SeqCst);
            self.schedule.abandon();
        }
        self.cache = Some(MemoryCache::new());
        self.alerts = None;
        self.alert_error = None;
        self.alert_wait_until = None;
        self.viewed = Viewed::default();
        self.viewed_changes += 1;
        (job, self.viewed_changes)
    }

    /// The cache folder's files of the provider, when there is a folder.
    pub fn disk(&self) -> Option<&DiskCache> {
        self.disk.as_ref()
    }

    /// The kinds of answer that the provider keeps on disk.
    pub fn kinds(&self) -> &'static [&'static str] {
        self.provider.kinds()
    }

    /// The clocks are read every 30 s: a suspend since the last tick starts
    /// a round, and a round that came due while the system slept starts.
    pub fn tick(&mut self, now: Clocks) -> Option<Job> {
        self.schedule.tick(now);
        self.poll(now)
    }

    /// Starts a round when one is due and no job holds the cache.
    pub fn poll(&mut self, now: Clocks) -> Option<Job> {
        let place = self.place.clone()?;
        if self.cache.is_none() || !self.schedule.begin(now) {
            return None;
        }
        self.job(Work::Round, place)
    }

    fn job(&mut self, work: Work, place: Place) -> Option<Job> {
        let cache = self.cache.take()?;
        self.last_job += 1;
        let abandoned = Arc::new(AtomicBool::new(false));
        self.running = Some((self.last_job, abandoned.clone()));
        Some(Job {
            work,
            provider: self.provider.clone(),
            disk: self.disk.clone(),
            place,
            cache,
            id: self.last_job,
            abandoned,
        })
    }

    /// Whether `id` is the job that runs, and so the one whose end counts;
    /// it then no longer runs. The end of an abandoned job is no round at
    /// all: it changes neither the cache, the model nor the schedule.
    fn ended(&mut self, id: u64) -> bool {
        let current = self
            .running
            .as_ref()
            .is_some_and(|(running, _)| *running == id);
        if current {
            self.running = None;
        }
        current
    }

    /// Job `id` ended without giving the cache back. The refresh goes on
    /// with an empty cache, the lost job counting as a failed round, so
    /// that it never stops for good.
    pub fn lost(&mut self, id: u64, now: Clocks) -> Option<Job> {
        if !self.ended(id) {
            return self.poll(now);
        }
        self.cache = Some(MemoryCache::new());
        if let Some(outcome) = self.round_outcome.take() {
            // The lost job was the alert request: the round ends as its
            // forecast did.
            self.schedule.finished(now, outcome);
        } else if self.schedule.is_running() {
            self.schedule
                .finished(now, Outcome::Failure { wait_seconds: None });
        } else if self.place.is_some() {
            self.schedule.start(now);
        }
        self.poll(now)
    }

    /// A job ended. Its result counts only for the place that is still
    /// configured. A failed round leaves the model of an earlier round in
    /// place, so that the panel shows the last data with its age.
    pub fn finished(&mut self, done: Done, now: Clocks) -> Option<Job> {
        if !self.ended(done.id) {
            return self.poll(now);
        }
        let current = self
            .place
            .as_ref()
            .is_some_and(|p| p.text == done.place.text);
        self.cache = Some(if current {
            done.cache
        } else {
            MemoryCache::new()
        });
        match done.given {
            Given::Load { model, alerts } => {
                if current {
                    if model.is_some() {
                        self.model = model;
                    }
                    if let Some(list) = alerts {
                        self.hold_list(list);
                    }
                    self.schedule.start(now);
                }
            }
            Given::Round(_) if !current => self.schedule.finished(now, Outcome::Discarded),
            Given::Round(result) => {
                // The forecast is applied now, before the alert request,
                // and the view shows it while that request runs.
                let outcome = match result {
                    Ok(model) => {
                        self.model = Some(model);
                        self.error = None;
                        Outcome::Success
                    }
                    Err(error) => {
                        let wait_seconds = error.wait_seconds();
                        crate::log(&format!("round failed: {}", error.kind()));
                        self.error = Some(error);
                        Outcome::Failure { wait_seconds }
                    }
                };
                // An error that asks for a wait means that the service
                // asked for a pause, or does not cover the place: the
                // alerts are not asked either.
                let paused = matches!(
                    outcome,
                    Outcome::Failure {
                        wait_seconds: Some(_)
                    }
                );
                if !paused && self.alerts_may_be_asked(now) {
                    self.round_outcome = Some(outcome);
                    return self.job(Work::Alerts, done.place);
                }
                self.schedule.finished(now, outcome);
            }
            Given::Alerts(result) => {
                let outcome = self.round_outcome.take().unwrap_or(Outcome::Discarded);
                if current {
                    self.alerts_ended(result, now);
                }
                // Only now has the round ended, and a round queued while
                // it ran may start.
                self.schedule.finished(now, outcome);
            }
        }
        self.poll(now)
    }

    /// Whether the round that just asked for the forecast may also ask for
    /// the alerts: the provider gives alerts, and no wait of an alert
    /// error runs. A fresh alert answer needs no request; the provider
    /// then gives its list again from the cache.
    fn alerts_may_be_asked(&self, now: Clocks) -> bool {
        self.provider.alerts().is_some()
            && self.alert_wait_until.is_none_or(|until| now.boot >= until)
    }

    /// The alert request of the configured place ended. A list that reads
    /// replaces the one before it whole and ends the alert error; an error
    /// leaves the list as it was, and the wait it asks for holds back the
    /// alert requests alone, at most a day.
    fn alerts_ended(&mut self, result: Result<AlertList, ProviderError>, now: Clocks) {
        match result {
            Ok(list) => {
                self.hold_list(list);
                self.alert_error = None;
                self.alert_wait_until = None;
            }
            Err(error) => {
                crate::log(&format!("alerts failed: {}", error.kind()));
                self.alert_wait_until = error.wait_seconds().map(|seconds| {
                    let seconds = u64::try_from(seconds).unwrap_or(0);
                    now.boot + Duration::from_secs(seconds.min(MAX_ERROR_WAIT_SECONDS))
                });
                self.alert_error = Some(error);
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::time::Duration;

    /// A reading with no suspend so far: both clocks at `seconds`.
    pub fn at(seconds: u64) -> Clocks {
        Clocks {
            boot: Duration::from_secs(seconds),
            monotonic: Duration::from_secs(seconds),
        }
    }

    /// A provider that counts its rounds and answers each with the next
    /// result of its list, the last one again when the list runs out.
    pub struct Counting {
        pub rounds: std::sync::Mutex<u32>,
        pub results: Vec<Result<(), ProviderError>>,
        pub model: Forecast,
    }

    impl Provider for Counting {
        fn identity(&self) -> &'static str {
            "counting"
        }

        fn kinds(&self) -> &'static [&'static str] {
            &[]
        }

        fn source(&self) -> crate::about::Source {
            crate::about::TEST_SOURCE
        }

        fn fetch(
            &self,
            _place: &Place,
            now: Time,
            _cache: &mut MemoryCache,
        ) -> Result<Forecast, ProviderError> {
            let mut rounds = self.rounds.lock().unwrap();
            let result = self.results[(*rounds as usize).min(self.results.len() - 1)].clone();
            *rounds += 1;
            result.map(|()| Forecast {
                now,
                ..self.model.clone()
            })
        }

        fn reads_as(&self, _kind: &str, _body: &[u8]) -> bool {
            true
        }

        fn cached_model(&self, _: &Place, _: Time, _: &mut MemoryCache) -> Option<Forecast> {
            None
        }
    }

    pub fn denver_settings() -> Settings {
        Settings {
            latitude: Some(39.7392),
            longitude: Some(-104.9903),
            ..Settings::default()
        }
    }

    /// Runs `job` and every job that follows from it at boot time `second`,
    /// the wall clock being `wall` seconds past the epoch plus `second`.
    pub fn drive(refresh: &mut Refresh, mut job: Option<Job>, second: u64, wall: i64) -> u32 {
        let mut jobs = 0;
        while let Some(next) = job {
            jobs += 1;
            let done = next.run_at(Time::from_unix(wall + second as i64));
            job = refresh.finished(done, at(second));
        }
        jobs
    }

    fn counting(results: Vec<Result<(), ProviderError>>) -> Arc<Counting> {
        Arc::new(Counting {
            rounds: std::sync::Mutex::new(0),
            results,
            model: crate::provider::sample_model(),
        })
    }

    // With no place in the settings, no job ever starts: no cache file is
    // read and no request is made, whatever the clocks say.
    #[test]
    fn no_place_makes_no_job() {
        let provider = counting(vec![Ok(())]);
        let mut refresh = Refresh::new(provider.clone(), None);
        assert!(
            refresh
                .settings_changed(Settings::default(), at(0))
                .is_none()
        );
        for second in (0..100_000).step_by(30) {
            assert!(refresh.tick(at(second)).is_none());
        }
        assert_eq!(*provider.rounds.lock().unwrap(), 0);
        assert!(refresh.model().is_none());
    }

    // The first settings with a place start with the read of the disk
    // cache, and the first round follows it at once. While that round
    // runs, no second job starts; a tick with a suspend during it gives one
    // round right after it.
    #[test]
    fn the_disk_is_read_first_and_one_job_runs_at_a_time() {
        let provider = counting(vec![Ok(())]);
        let mut refresh = Refresh::new(provider.clone(), None);
        let load = refresh.settings_changed(denver_settings(), at(0)).unwrap();
        assert_eq!(load.work, Work::Load);
        assert!(refresh.tick(at(0)).is_none());
        let round = refresh
            .finished(load.run_at(Time::from_unix(0)), at(0))
            .unwrap();
        assert_eq!(round.work, Work::Round);
        assert!(refresh.poll(at(1)).is_none());

        refresh.tick(at(10));
        let woke = Clocks {
            boot: Duration::from_secs(100),
            monotonic: Duration::from_secs(40),
        };
        assert!(refresh.tick(woke).is_none());
        let again = refresh
            .finished(round.run_at(Time::from_unix(0)), woke)
            .unwrap();
        assert_eq!(again.work, Work::Round);
        assert_eq!(drive(&mut refresh, Some(again), 100, 0), 1);
        assert_eq!(*provider.rounds.lock().unwrap(), 2);
        assert!(refresh.model().is_some());
    }

    // A failed round leaves the model of the round before in place, with
    // the error beside it, and the next good round replaces both.
    #[test]
    fn a_failed_round_keeps_the_last_model() {
        let provider = counting(vec![Ok(()), Err(ProviderError::Network), Ok(())]);
        let mut refresh = Refresh::new(provider, None);
        let load = refresh.settings_changed(denver_settings(), at(0));
        drive(&mut refresh, load, 0, 1000);
        assert_eq!(refresh.model().unwrap().now, Time::from_unix(1000));

        let round = refresh.poll(at(900));
        drive(&mut refresh, round, 900, 1000);
        assert_eq!(refresh.model().unwrap().now, Time::from_unix(1000));
        assert_eq!(refresh.error(), Some(&ProviderError::Network));

        let round = refresh.poll(at(910));
        drive(&mut refresh, round, 910, 1000);
        assert_eq!(refresh.model().unwrap().now, Time::from_unix(1910));
        assert_eq!(refresh.error(), None);
    }

    // A new place drops the model of the old one and starts a round at
    // once, also during the wait of an error; the result of a round that
    // ran for the old place is not shown. A new unit starts nothing.
    #[test]
    fn a_new_place_starts_over_and_a_new_unit_only_changes_the_view() {
        let not_covered = ProviderError::NotCovered {
            wait_seconds: 86400,
        };
        let provider = counting(vec![Err(not_covered), Ok(())]);
        let mut refresh = Refresh::new(provider.clone(), None);
        let load = refresh.settings_changed(denver_settings(), at(0));
        drive(&mut refresh, load, 0, 0);
        assert!(refresh.model().is_none());
        assert!(refresh.poll(at(86399)).is_none());

        let celsius = Settings {
            unit: crate::config::UnitSetting::Celsius,
            ..denver_settings()
        };
        assert!(refresh.settings_changed(celsius.clone(), at(100)).is_none());
        assert_eq!(refresh.unit(), Unit::Celsius);

        let elsewhere = Settings {
            latitude: Some(40.0),
            ..celsius.clone()
        };
        let round = refresh
            .settings_changed(elsewhere.clone(), at(200))
            .unwrap();
        assert_eq!(round.place.text, "40.00,-104.99");

        // Back to the first place while the round of the second runs: the
        // round of the first starts at once, and the end of the other is
        // dropped.
        let back = refresh.settings_changed(celsius, at(201)).unwrap();
        assert_eq!(back.place.text, "39.74,-104.99");
        let dropped = refresh.finished(round.run_at(Time::from_unix(0)), at(202));
        assert!(dropped.is_none());
        assert!(refresh.model().is_none());
        drive(&mut refresh, Some(back), 202, 0);
        assert!(refresh.model().is_some());
    }
}
