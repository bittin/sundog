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
use crate::config::{PlaceEntry, PlacesWrite};
use crate::disk_cache::{self, DiskCache};
use crate::places;
use crate::popup::{Clock, DecimalMark};
#[cfg(test)]
use crate::provider::Provider;
#[cfg(test)]
use crate::provider::alerts::Alert;
use crate::provider::{AlertList, Area, Forecast, Place, ProviderError, Providers, Through};
use crate::schedule::{
    Clocks, Effect, Event, MAX_ERROR_WAIT_SECONDS, Outcome, Pause, PauseEffect, PauseEvent,
    PollFacts, Schedule,
};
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
    providers: Providers,
    /// The cache files of each provider, in the order of the providers.
    disks: Vec<Option<DiskCache>>,
    /// The provider of the place when the job was made, by its index, or
    /// none while the default waits for the area.
    provider: Option<usize>,
    /// The provider whose alerts the place gets when the job was made, by
    /// its index, or none when it gets no alerts. It may differ from
    /// `provider`: its alert file and alert request are then its own.
    alert_provider: Option<usize>,
    /// The number of the alert provider of the place when the job was
    /// made, which the result carries back, so that an alert answer of an
    /// alert provider that the place no longer has is dropped.
    alert_epoch: u64,
    /// The source of the place, which says what an answer of its area
    /// gives.
    source: Option<String>,
    /// Whether the round asks the area of the place first.
    ask_area: bool,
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
    /// Ask the area of a place other than the current one, after a round
    /// ended, with a request of its own that no cache keeps.
    Check,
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
    alert_epoch: u64,
    place: Place,
    cache: MemoryCache,
    given: Given,
    /// The wall-clock time at which the job ran.
    ran_at: Time,
}

#[derive(Clone, Debug)]
enum Given {
    /// The model of the cached answers when they were enough, and the
    /// alert list of the cached alert answer when there was one.
    Load {
        model: Option<Forecast>,
        alerts: Option<AlertList>,
        /// The area that a usable point file on disk gave a place whose
        /// area was not known.
        area: Option<Area>,
    },
    /// What a round gave.
    Round {
        /// The answer of the area check that the round made first, when
        /// it made one.
        area: Option<Result<Area, ProviderError>>,
        /// The model of the round, or its error; none when the round
        /// stopped after the area check, because the check failed or gave
        /// the place another provider.
        forecast: Option<Result<Forecast, ProviderError>>,
        /// The provider that the round asked, by its index.
        used: Option<usize>,
    },
    /// The alert list of a round, or the alert error.
    Alerts(Result<AlertList, ProviderError>),
    /// The answer of the area check of a place other than the current one.
    Check(Result<Area, ProviderError>),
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
            providers,
            disks,
            provider,
            alert_provider,
            alert_epoch,
            source,
            ask_area,
            place,
            mut cache,
            id,
            abandoned,
        } = self;
        let disk = |index: usize| disks.get(index).cloned().flatten();
        let ran = catch_unwind(AssertUnwindSafe(|| match work {
            Work::Load => match provider {
                Some(index) => {
                    // The alert file of another provider that gives the
                    // place its alerts stays for that provider to read;
                    // every other file of another provider goes.
                    let lender = alert_provider.filter(|a| *a != index);
                    let kept: Vec<String> = lender
                        .and_then(|a| {
                            let alerts = providers.all()[a].alerts()?;
                            Some(disk(a)?.file_name(alerts.alert_kind()))
                        })
                        .into_iter()
                        .collect();
                    let provider = providers.all()[index].as_ref();
                    let model = disk_cache::load_keeping(
                        provider,
                        disk(index).as_ref(),
                        &place,
                        now,
                        &mut cache,
                        &kept,
                    );
                    let alerts = match lender {
                        Some(a) => disk_cache::lent_alerts_at_start(
                            providers.all()[a].as_ref(),
                            disk(a).as_ref(),
                            &place,
                            now,
                            &mut cache,
                        ),
                        None if alert_provider.is_some() => {
                            disk_cache::alerts_at_start(provider, &place, &cache)
                        }
                        None => None,
                    };
                    Given::Load {
                        model,
                        alerts,
                        area: None,
                    }
                }
                None => load_area_not_known(&providers, &disk, &place, now, &mut cache),
            },
            Work::Round => round(
                &providers,
                &disk,
                (provider, source.as_deref(), ask_area),
                &place,
                now,
                &mut cache,
                &abandoned,
            ),
            // The refresh makes this job only for a place with an alert
            // provider; a provider that gives no alerts gets no request.
            Work::Alerts => Given::Alerts(
                match alert_provider.and_then(|i| providers.all()[i].alerts()) {
                    Some(alerts) => disk_cache::alerts_round(
                        alerts,
                        alert_provider.and_then(disk).as_ref(),
                        &place,
                        now,
                        &mut cache,
                        &abandoned,
                    ),
                    None => Err(ProviderError::Data("no alerts".to_owned())),
                },
            ),
            Work::Check => Given::Check(providers.area(&place, now, Through::Own)),
        }));
        match ran {
            Ok(given) => Done {
                id,
                alert_epoch,
                place,
                cache,
                given,
                ran_at: now,
            },
            Err(panic) => {
                if cfg!(test) {
                    std::panic::resume_unwind(panic);
                }
                crate::log("a round stopped on an internal error");
                let internal = || ProviderError::Data("internal error".to_owned());
                Done {
                    id,
                    alert_epoch,
                    place,
                    cache: MemoryCache::new(),
                    given: match work {
                        Work::Load => Given::Load {
                            model: None,
                            alerts: None,
                            area: None,
                        },
                        Work::Round => Given::Round {
                            area: None,
                            forecast: Some(Err(internal())),
                            used: provider,
                        },
                        Work::Alerts => Given::Alerts(Err(internal())),
                        Work::Check => Given::Check(Err(internal())),
                    },
                    ran_at: now,
                }
            }
        }
    }
}

/// The start from the disk of a place at the default whose area is not
/// known. A usable point file of the place, kept by the provider whose
/// point request decides the area, says that the place is inside that
/// area: the files of that provider then give the model and the alerts, as
/// before the place had a source. With none, the place has no provider
/// yet: every cache file goes, and the first round asks the area.
fn load_area_not_known(
    providers: &Providers,
    disk: &dyn Fn(usize) -> Option<DiskCache>,
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
) -> Given {
    let nothing = Given::Load {
        model: None,
        alerts: None,
        area: None,
    };
    let Some(index) = providers.of(None, Area::Inside) else {
        return nothing;
    };
    let provider = providers.all()[index].as_ref();
    let files = disk(index);
    let model = disk_cache::load_at_start(provider, files.as_ref(), place, now, cache);
    if providers.area(place, now, Through::Kept(cache)) == Ok(Area::Inside) {
        return Given::Load {
            model,
            alerts: disk_cache::alerts_at_start(provider, place, cache),
            area: Some(Area::Inside),
        };
    }
    // Loading has removed the files of every other provider and every
    // file that cannot be used; the usable files of this provider go too.
    if let Some(files) = files {
        files.remove_kinds(provider.kinds());
    }
    *cache = MemoryCache::new();
    nothing
}

/// One round of the current place. When its area is not known and may be
/// asked, the round asks it first: for a place at the default, or at the
/// provider whose point request is the check, that request goes through
/// the cache as the first request of the round, and its failure fails the
/// round; for a place at another source it is a request of its own, whose
/// failure the round passes over. Then the round asks the forecast of the
/// provider that the source and the area give.
fn round(
    providers: &Providers,
    disk: &dyn Fn(usize) -> Option<DiskCache>,
    (provider, source, ask_area): (Option<usize>, Option<&str>, bool),
    place: &Place,
    now: Time,
    cache: &mut MemoryCache,
    abandoned: &AtomicBool,
) -> Given {
    let mut used = provider;
    let mut area = None;
    if ask_area {
        let through_round = providers.checks_through_round(source);
        let answer = if through_round {
            providers.area(place, now, Through::Cache(cache))
        } else {
            providers.area(place, now, Through::Own)
        };
        match &answer {
            Ok(known) => {
                // A place at the provider whose point request is the check
                // goes back to the default when that request says outside,
                // since that provider cannot serve it. Asking its forecast
                // anyway would send the same point request again for the
                // same 404.
                let source = if through_round && *known == Area::Outside {
                    None
                } else {
                    source
                };
                used = providers.of(source, *known);
                // A place that had a provider and gets another one by
                // this answer changes provider, which starts a round of
                // its own; this round stops here.
                if provider.is_some() && used != provider {
                    return Given::Round {
                        area: Some(answer),
                        forecast: None,
                        used,
                    };
                }
            }
            Err(_) if through_round => {
                return Given::Round {
                    area: Some(answer),
                    forecast: None,
                    used,
                };
            }
            Err(_) => {}
        }
        area = Some(answer);
    }
    let forecast = used.map(|index| {
        disk_cache::round(
            providers.all()[index].as_ref(),
            disk(index).as_ref(),
            place,
            now,
            cache,
            abandoned,
        )
    });
    Given::Round {
        area,
        forecast,
        used,
    }
}

/// The state of the forecast and of its refresh.
pub struct Refresh {
    providers: Providers,
    /// The cache files of each provider, in the order of the providers.
    disks: Vec<Option<DiskCache>>,
    /// The boot time until which no area check of any place is made,
    /// because the service that answers the area asked for that wait, in a
    /// check or in a forecast round of the current place.
    area_wait_until: Option<Duration>,
    /// The number and the abandon flag of the check of another place's
    /// area that runs, while one does.
    checking: Option<(u64, Arc<AtomicBool>)>,
    /// The place texts of the other places whose area the end of the last
    /// round asks, in order, not yet asked.
    to_check: Vec<String>,
    /// The changes of the list of places that area answers made, which
    /// the applet has not taken to write yet.
    writes: Vec<PlacesWrite>,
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
    /// The number of the alert provider of the current place, which goes
    /// up at each change of it; each job carries the number of its time.
    alert_epoch: u64,
    /// The plan of the rounds that ask the alerts alone while the
    /// forecast's service asked for a pause.
    pause: Pause,
    /// The number of the last alert job started, so that a change of the
    /// alert provider can stop the writes of the one that runs.
    alert_job: Option<u64>,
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
    /// What each provider did in this run, in the order of the providers,
    /// for the About page. A change of place keeps it, since it tells of
    /// the provider and not of one place.
    sources: Vec<crate::about::SourceState>,
    /// When the first read of the disk cache in this run ran. Every copy it
    /// read was kept by an earlier run, so an answer older than this time
    /// is no answer of this run.
    loaded_at: Option<Time>,
}

impl Refresh {
    /// A refresh that does nothing until the settings arrive.
    #[cfg(test)]
    pub fn new(provider: Arc<dyn Provider>, disk: Option<DiskCache>) -> Refresh {
        Refresh::over(Providers::single(provider), vec![disk])
    }

    /// A refresh that chooses among `providers` by the source and the area
    /// of the current place, with the cache files of each in `folder`.
    pub fn with_providers(providers: Providers, folder: Option<std::path::PathBuf>) -> Refresh {
        let disks = providers
            .all()
            .iter()
            .map(|p| folder.clone().map(|f| DiskCache::new(f, p.identity())))
            .collect();
        Refresh::over(providers, disks)
    }

    fn over(providers: Providers, disks: Vec<Option<DiskCache>>) -> Refresh {
        Refresh {
            disks,
            area_wait_until: None,
            checking: None,
            to_check: Vec::new(),
            writes: Vec::new(),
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
            alert_epoch: 0,
            pause: Pause::NoPause,
            alert_job: None,
            round_outcome: None,
            running: None,
            last_job: 0,
            viewed: Viewed::default(),
            viewed_changes: 0,
            sources: vec![Default::default(); providers.all().len()],
            loaded_at: None,
            providers,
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

    /// The providers that places can choose from.
    pub fn providers(&self) -> &Providers {
        &self.providers
    }

    /// What each provider did in this run, in the order of the providers.
    pub fn source_states(&self) -> &[crate::about::SourceState] {
        &self.sources
    }

    /// Sets what the provider at `index` did, for the tests of the About
    /// page, which start from a state rather than from the rounds.
    #[cfg(test)]
    pub fn set_source_state(&mut self, index: usize, state: crate::about::SourceState) {
        self.sources[index] = state;
    }

    /// The time of an answer, when a request of this run got it. The read
    /// of the disk cache at start puts the copies of an earlier run into
    /// the memory cache with that run's times. A round that finds them
    /// still fresh asks nothing, yet its model carries their time; counted
    /// as an answer, it would make the About page say that the provider
    /// answered in this run when it never did.
    fn of_this_run(&self, at: Time) -> Option<Time> {
        match self.loaded_at {
            Some(start) if at < start => None,
            _ => Some(at),
        }
    }

    /// The index of the provider of the current place, or none with no
    /// place or while the default waits for the area.
    fn current_provider(&self) -> Option<usize> {
        let entry = self.settings.as_ref().and_then(places::current_entry);
        match entry {
            Some(entry) => self.providers.of(entry.source.as_deref(), entry.area),
            None => self.providers.of(None, Area::Unknown),
        }
    }

    /// The index of the provider whose alerts the current place gets, or
    /// none with no place, with no forecast provider, or when the place
    /// gets no alerts.
    fn current_alert_provider(&self) -> Option<usize> {
        let with_others = self.setting(|s| s.alerts_with_other_sources);
        match self.current_entry() {
            Some(entry) => {
                self.providers
                    .alerts_of(entry.source.as_deref(), entry.area, with_others)
            }
            None => self.providers.alerts_of(None, Area::Unknown, with_others),
        }
    }

    /// Where the alerts of the current place come from, for the popup:
    /// none of it with no place. It follows the settings at once, so a
    /// toggle of the switch or a new area shows before any round ends.
    pub fn alert_source(&self) -> crate::provider::AlertSource {
        if self.place.is_none() {
            return Default::default();
        }
        let with_others = self.setting(|s| s.alerts_with_other_sources);
        match self.current_entry() {
            Some(entry) => {
                self.providers
                    .alert_source(entry.source.as_deref(), entry.area, with_others)
            }
            None => self
                .providers
                .alert_source(None, Area::Unknown, with_others),
        }
    }

    /// The alert provider of the current place changed while the place and
    /// its forecast provider stayed: as on a change of place, the alerts,
    /// their error and its wait belonged to the old one, and an alert
    /// answer of the old one that comes later is dropped and written
    /// nowhere.
    fn alert_provider_changed(&mut self) {
        self.alerts = None;
        self.alert_error = None;
        self.alert_wait_until = None;
        self.alert_epoch += 1;
        if let Some((id, abandoned)) = &self.running
            && self.alert_job == Some(*id)
        {
            abandoned.store(true, Ordering::SeqCst);
        }
    }

    /// The entry of the current place in the list, as the settings hold it.
    fn current_entry(&self) -> Option<PlaceEntry> {
        self.settings.as_ref().and_then(places::current_entry)
    }

    /// Takes the changes of the list of places that area answers made,
    /// for the applet to write in the order they were made.
    pub fn take_writes(&mut self) -> Vec<PlacesWrite> {
        std::mem::take(&mut self.writes)
    }

    /// The cache files of every provider with the kinds each keeps, which
    /// a restore of the defaults removes.
    pub fn removals(&self) -> Vec<(DiskCache, &'static [&'static str])> {
        self.providers
            .all()
            .iter()
            .zip(&self.disks)
            .filter_map(|(p, d)| d.clone().map(|d| (d, p.kinds())))
            .collect()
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
    pub fn due(&self, now: Clocks) -> Option<std::time::Duration> {
        // While the forecast waits, a round of the alerts alone may come
        // first.
        let alerts = self.pause.due(
            &self.schedule,
            now.boot,
            self.alerts_from_another_provider(),
        );
        match (self.schedule.due(), alerts) {
            (Some(round), Some(alerts)) => Some(round.min(alerts)),
            (round, alerts) => round.or(alerts),
        }
    }

    #[cfg(test)]
    pub fn failures(&self) -> u32 {
        self.schedule.failures()
    }

    #[cfg(test)]
    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    /// New settings have been read. The first reading starts the applet:
    /// with a place, the disk cache is read before any request. Later, a
    /// new place drops the model and the answers of the old one and is
    /// asked at once, and a new interval applies from the next wait. A new
    /// unit only changes what the view shows.
    pub fn settings_changed(&mut self, settings: Settings, now: Clocks) -> Option<Job> {
        let first = self.settings.is_none();
        let old_provider = self.current_provider();
        let old_alert_provider = self.current_alert_provider();
        let old = self.settings.replace(settings.clone());
        if old.as_ref().map(|o| o.refresh_minutes) != Some(settings.refresh_minutes) {
            self.schedule
                .step(now, Event::IntervalChanged(settings.refresh_minutes));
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
        // A new source of the current place that gives it another
        // provider is a new place for the refresh: nothing of the old
        // provider's answers may make the model of the new one.
        if place_changed || self.current_provider() != old_provider {
            self.start_over(now);
        } else if self.current_alert_provider() != old_alert_provider {
            // Only the switch for the alerts of another provider changes
            // the alert provider of the same place and forecast provider.
            // A switch that gives the place alerts asks them at once
            // rather than at the next interval; the forecast of that round
            // comes from the cache while it is fresh.
            self.alert_provider_changed();
            let event = if self.current_alert_provider().is_some() && self.place.is_some() {
                self.schedule.step(now, Event::Asked);
                PauseEvent::AlertsGiven
            } else {
                PauseEvent::AlertProviderChanged
            };
            self.pause_step(now, event);
        }
        self.poll(now)
    }

    /// The current place, or its provider, changed: the model, the alerts,
    /// the errors and their waits belonged to the old one, the round that
    /// runs and the area checks are abandoned, and the new one is asked at
    /// once.
    fn start_over(&mut self, now: Clocks) {
        self.model = None;
        self.error = None;
        // The alerts, their error and its wait were those of the old
        // place, and say nothing of the new one.
        self.alerts = None;
        self.alert_error = None;
        self.alert_wait_until = None;
        self.alert_epoch += 1;
        self.pause_step(now, PauseEvent::PlaceChanged);
        self.area_wait_until = None;
        self.round_outcome = None;
        // The job of the old place is abandoned rather than waited for:
        // its requests may hang for up to the timeouts of the client,
        // and the new place should not wait behind them.
        if let Some((_, abandoned)) = self.running.take() {
            abandoned.store(true, Ordering::SeqCst);
        }
        self.abandon_check();
        self.cache = Some(MemoryCache::new());
        let event = match self.place {
            Some(_) => Event::PlaceChanged,
            None => Event::NoPlace,
        };
        // The schedule abandons the round that ran: its job was abandoned
        // above, whatever it was, so its effect asks nothing more here.
        let _ = self.schedule.step(now, event);
    }

    /// Hands one event to the plan of the rounds of the alerts alone.
    fn pause_step(&mut self, now: Clocks, event: PauseEvent) -> Option<PauseEffect> {
        let (pause, effect) = self.pause.step(&self.schedule, now.boot, event);
        self.pause = pause;
        effect
    }

    /// Whether the alerts of the current place come from another provider
    /// than its forecast, one that has alerts: then a pause that the
    /// forecast's service asked for does not hold the alerts back.
    fn alerts_from_another_provider(&self) -> bool {
        let alerts = self.current_alert_provider();
        alerts.is_some_and(|i| self.providers.all()[i].alerts().is_some())
            && alerts != self.current_provider()
    }

    /// Abandons the check of another place's area that runs, if any; its
    /// answer is dropped when it arrives, and the next round asks again.
    fn abandon_check(&mut self) {
        self.to_check.clear();
        if let Some((_, abandoned)) = self.checking.take() {
            abandoned.store(true, Ordering::SeqCst);
        }
    }

    /// Whether a wait that holds back the area checks still runs at `now`.
    fn area_waits(&self, now: Clocks) -> bool {
        self.area_wait_until.is_some_and(|until| now.boot < until)
    }

    /// Applies an answer of the area of the place with place text `text`.
    /// An answer that changes the area of an entry changes the list, which
    /// the applet then writes. Gives whether the current place now has
    /// another provider than before; a place that had none and gets one
    /// does not count, since its round goes on with that provider.
    fn answer_area(&mut self, text: &str, area: Area) -> bool {
        let Some(settings) = self.settings.clone() else {
            return false;
        };
        let before = self.current_provider();
        let alerts_before = self.current_alert_provider();
        let places::Outcome::Write(write) =
            places::act(&settings, places::Action::Area(text.to_owned(), area))
        else {
            return false;
        };
        self.settings = Some(write.applied_to(&settings));
        self.writes.push(write);
        let after = self.current_provider();
        let changed = before.is_some() && after != before;
        // An area that changes only where the alerts come from starts no
        // round: the answer came in a round, which asks the alerts of the
        // new alert provider itself.
        if !changed && self.current_alert_provider() != alerts_before {
            self.alert_provider_changed();
        }
        changed
    }

    /// An error of the service that answers the area, of an area check or
    /// of a forecast round of the current place, whose answer asks for a
    /// wait in its `Retry-After` holds back every area check until the
    /// wait ends, at most a day. A change of place ends the hold.
    ///
    /// Only that service error counts: a place that the service does not
    /// cover also carries a wait, but it is how long that answer holds for
    /// that one place, not a pause of the service, and it must not stop
    /// the checks of the other places for a day.
    fn area_failed(&mut self, error: &ProviderError, now: Clocks) {
        if let ProviderError::Service {
            wait_seconds: Some(seconds),
            ..
        } = error
        {
            let seconds = u64::try_from(*seconds).unwrap_or(0);
            self.area_wait_until =
                Some(now.boot + Duration::from_secs(seconds.min(MAX_ERROR_WAIT_SECONDS)));
        }
    }

    /// The check of the area of the next place of the list, other than the
    /// current one, whose area is not known, when checks may be made.
    fn next_check(&mut self, now: Clocks) -> Option<Job> {
        if !self.providers.checks_area()
            || self.running.is_some()
            || self.checking.is_some()
            || self.area_waits(now)
        {
            return None;
        }
        // A place that left the list, or whose area became known, since
        // the end of the round is passed over.
        let settings = self.settings.as_ref()?;
        let asks = places::area_asks(settings);
        let place = loop {
            if self.to_check.is_empty() {
                return None;
            }
            let text = self.to_check.remove(0);
            if asks.contains(&text) {
                let entry = places::my_places(settings)
                    .into_iter()
                    .find(|e| e.place().is_some_and(|p| p.text == text));
                if let Some(place) = entry.and_then(|e| e.place()) {
                    break place;
                }
            }
        };
        self.last_job += 1;
        let abandoned = Arc::new(AtomicBool::new(false));
        self.checking = Some((self.last_job, abandoned.clone()));
        Some(Job {
            work: Work::Check,
            providers: self.providers.clone(),
            disks: Vec::new(),
            provider: None,
            alert_provider: None,
            alert_epoch: self.alert_epoch,
            source: None,
            ask_area: false,
            place,
            cache: MemoryCache::new(),
            id: self.last_job,
            abandoned,
        })
    }

    /// Every setting went back to its default, which sets no place: the
    /// change applies as a change of the settings, and then the memory
    /// cache, the alert list and the set of read alerts are emptied, as on
    /// a new install. Gives the job that the change starts, if any, and the
    /// number of the change of the read alerts, which the removal of their
    /// file takes so that no older write lands after it.
    pub fn restore(&mut self, defaults: Settings, now: Clocks) -> (Option<Job>, u64) {
        // A round runs only for a place, and the defaults have none, so the
        // change of place abandons any round that still runs: its answers
        // never reach the emptied cache.
        let job = self.settings_changed(defaults, now);
        self.cache = Some(MemoryCache::new());
        self.alerts = None;
        self.alert_error = None;
        self.alert_wait_until = None;
        self.viewed = Viewed::default();
        self.viewed_changes += 1;
        (job, self.viewed_changes)
    }

    /// The clocks are read every 30 s: a suspend since the last tick starts
    /// a round, and a round that came due while the system slept starts.
    pub fn tick(&mut self, now: Clocks) -> Option<Job> {
        self.schedule.step(now, Event::Tick);
        self.poll(now)
    }

    /// Starts a round when one is due and no job holds the cache: a round
    /// of the schedule, or else a round that asks the alerts alone.
    pub fn poll(&mut self, now: Clocks) -> Option<Job> {
        let place = self.place.clone()?;
        let started =
            self.cache.is_some() && self.schedule.step(now, Event::Poll) == Some(Effect::Start);
        // The plan of the alerts alone hears every poll, also one in which
        // a job holds the cache, so that a round it must skip moves on to
        // the next interval rather than staying due in the past. A round of
        // the schedule starts only once the forecast's wait is over, which
        // ends the pause.
        let facts = PollFacts {
            from_another_provider: self.alerts_from_another_provider(),
            cache_held: started || self.cache.is_none(),
            alert_wait_runs: self.alert_wait_until.is_some_and(|until| now.boot < until),
        };
        let alerts_alone = self.pause_step(now, PauseEvent::Poll(facts));
        if started {
            return self.round(place, now);
        }
        alerts_alone?;
        // Such a round makes no forecast request and has no result for the
        // schedule.
        self.round_outcome = None;
        self.job(Work::Alerts, place)
    }

    /// The round of the schedule that just started.
    fn round(&mut self, place: Place, now: Clocks) -> Option<Job> {
        // A round that starts abandons the checks of the other places; the
        // end of the round asks them again.
        self.abandon_check();
        if self.current_provider().is_none() && !self.may_ask_area(now) {
            // The default waits for an area that no check may ask yet: the
            // round can ask nothing, and waits as long as the checks do.
            let left = self
                .area_wait_until
                .map_or(0, |until| until.saturating_sub(now.boot).as_secs());
            let wait_seconds = Some(i64::try_from(left).unwrap_or(i64::MAX));
            self.schedule
                .step(now, Event::Ended(Outcome::Failure { wait_seconds }));
            return None;
        }
        let ask_area = self.may_ask_area(now);
        let mut job = self.job(Work::Round, place)?;
        job.ask_area = ask_area;
        Some(job)
    }

    /// Whether the round of the current place asks its area first: the
    /// area is not known, the providers tell places apart by it, and no
    /// wait holds the checks back.
    fn may_ask_area(&self, now: Clocks) -> bool {
        self.providers.checks_area()
            && self
                .current_entry()
                .is_some_and(|e| e.area == Area::Unknown)
            && !self.area_waits(now)
    }

    fn job(&mut self, work: Work, place: Place) -> Option<Job> {
        let cache = self.cache.take()?;
        self.last_job += 1;
        let abandoned = Arc::new(AtomicBool::new(false));
        self.running = Some((self.last_job, abandoned.clone()));
        if work == Work::Alerts {
            self.alert_job = Some(self.last_job);
        }
        Some(Job {
            work,
            providers: self.providers.clone(),
            disks: self.disks.clone(),
            provider: self.current_provider(),
            alert_provider: self.current_alert_provider(),
            alert_epoch: self.alert_epoch,
            source: self.current_entry().and_then(|e| e.source),
            ask_area: false,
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
        if self.checking.as_ref().is_some_and(|(c, _)| *c == id) {
            // A lost check is asked again by the end of the next round.
            self.checking = None;
            return self.poll(now);
        }
        if !self.ended(id) {
            return self.poll(now);
        }
        self.cache = Some(MemoryCache::new());
        if let Some(outcome) = self.round_outcome.take() {
            // The lost job was the alert request: the round ends as its
            // forecast did.
            self.schedule.step(now, Event::Ended(outcome));
        } else if self.schedule.running_since().is_some() {
            self.schedule
                .step(now, Event::Ended(Outcome::Failure { wait_seconds: None }));
        } else if self.place.is_some() {
            // A lost load, or a lost round of the alerts alone: a round is
            // asked so that the refresh never stops for good. The wait of
            // the forecast's error, if one runs, still holds it back.
            self.schedule.step(now, Event::Asked);
        }
        self.poll(now)
    }

    /// A job ended. Its result counts only for the place that is still
    /// configured. A failed round leaves the model of an earlier round in
    /// place, so that the panel shows the last data with its age.
    pub fn finished(&mut self, done: Done, now: Clocks) -> Option<Job> {
        if let Given::Check(answer) = &done.given {
            return self.check_ended(done.id, &done.place, answer.clone(), now);
        }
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
            Given::Load {
                model,
                alerts,
                area,
            } => {
                self.loaded_at.get_or_insert(done.ran_at);
                if current {
                    if let Some(area) = area {
                        // A place that had no provider gets one: that is
                        // no change of provider, so nothing starts over.
                        self.answer_area(&done.place.text, area);
                    }
                    if model.is_some() {
                        self.model = model;
                    }
                    if let Some(list) = alerts {
                        self.hold_list(list);
                    }
                    self.schedule.step(now, Event::Asked);
                }
            }
            // A round of a place that is no longer the current one was
            // abandoned when the place changed, and the schedule no longer
            // counts it: its result says nothing about the new place.
            Given::Round { .. } if !current => {}
            Given::Round {
                area,
                forecast,
                used,
            } => {
                let changed = match &area {
                    Some(Ok(known)) => self.answer_area(&done.place.text, *known),
                    Some(Err(error)) => {
                        self.area_failed(error, now);
                        false
                    }
                    None => false,
                };
                // The point request of a round of the provider that decides
                // the area answers the area as a check does: a place it
                // does not cover takes the other provider, and the error
                // never reaches the view.
                let answered = match (&forecast, used) {
                    (Some(Err(ProviderError::NotCovered { .. })), Some(index))
                        if self.providers.answers_area(index) =>
                    {
                        self.answer_area(&done.place.text, Area::Outside)
                    }
                    (Some(Ok(_)), Some(index)) if self.providers.answers_area(index) => {
                        self.answer_area(&done.place.text, Area::Inside)
                    }
                    _ => false,
                };
                if changed || answered {
                    self.start_over(now);
                    return self.poll(now);
                }
                // The provider that the round asked: the forecast's, or the
                // one whose point request failed before any forecast was
                // asked, which fails the round as its own.
                let asked = match (&forecast, &area) {
                    (Some(_), _) => used,
                    (None, Some(Err(_))) => self.providers.area_checker(),
                    _ => None,
                };
                let result = match (forecast, area) {
                    (Some(result), _) => result,
                    (None, Some(Err(error))) => Err(error),
                    // No provider and no check that could be made: the
                    // round fails with the error that the view already
                    // shows, if any.
                    (None, _) => Err(self.error.clone().unwrap_or(ProviderError::Network)),
                };
                // The forecast is applied now, before the alert request,
                // and the view shows it while that request runs.
                let answered = result
                    .as_ref()
                    .map(|model| self.of_this_run(model.fetched_at()));
                if let Some(state) = asked.and_then(|index| self.sources.get_mut(index)) {
                    state.round_ended(answered);
                }
                let outcome = match result {
                    Ok(model) => {
                        self.model = Some(model);
                        self.error = None;
                        Outcome::Success
                    }
                    Err(error) => {
                        let wait_seconds = error.wait_seconds();
                        crate::log(&format!("round failed: {}", error.kind()));
                        // Every area check is a point request to the
                        // service that answers the area, so a pause that
                        // this service asks for in its own round holds the
                        // checks of the other places back too. A pause of
                        // another provider says nothing of this service.
                        if asked.is_some_and(|index| self.providers.answers_area(index)) {
                            self.area_failed(&error, now);
                        }
                        self.error = Some(error);
                        Outcome::Failure { wait_seconds }
                    }
                };
                // An error that asks for a wait means that the service
                // asked for a pause, or does not cover the place: its
                // alerts are not asked either. Alerts from another
                // provider are, since that service asked for nothing, and
                // during the wait they are asked alone once an interval.
                let with_wait = matches!(
                    outcome,
                    Outcome::Failure {
                        wait_seconds: Some(_)
                    }
                );
                let started = self.schedule.running_since().unwrap_or(now.boot);
                self.pause_step(now, PauseEvent::ForecastEnded { started, with_wait });
                let paused = with_wait && self.current_alert_provider() == used;
                if !paused && self.alerts_may_be_asked(now) {
                    self.round_outcome = Some(outcome);
                    return self.job(Work::Alerts, done.place);
                }
                self.schedule.step(now, Event::Ended(outcome));
            }
            Given::Alerts(result) => {
                // A round of the alerts alone has no forecast, and so no
                // result for the schedule: only the alert request of a
                // round of the schedule ends that round.
                let outcome = self.round_outcome.take();
                // An answer of an alert provider that the place no longer
                // has says nothing of the alerts it has now.
                if current && done.alert_epoch == self.alert_epoch {
                    let asked = self.current_alert_provider();
                    let answered = result
                        .as_ref()
                        .map(|list| self.of_this_run(list.fetched_at));
                    if let Some(state) = asked.and_then(|index| self.sources.get_mut(index)) {
                        state.alerts_ended(answered);
                    }
                    self.alerts_ended(result, now);
                }
                // Only now has the round ended, and a round queued while
                // it ran may start.
                if let Some(outcome) = outcome {
                    self.schedule.step(now, Event::Ended(outcome));
                }
            }
            Given::Check(_) => {}
        }
        // A round queued while this one ran starts now; only with none do
        // the areas of the other places get asked, one at a time.
        if let Some(job) = self.poll(now) {
            return Some(job);
        }
        if self.running.is_none() && self.checking.is_none() {
            let current = self.place.as_ref().map(|p| p.text.clone());
            self.to_check = self
                .settings
                .as_ref()
                .map(places::area_asks)
                .unwrap_or_default()
                .into_iter()
                .filter(|text| Some(text) != current.as_ref())
                .collect();
        }
        self.next_check(now)
    }

    /// The check of another place's area ended. An answer of a check that
    /// was abandoned is dropped; one that says the area is kept with the
    /// place; a failure writes nothing, and its wait holds back every
    /// check. Then the next place is asked, unless a round is due.
    fn check_ended(
        &mut self,
        id: u64,
        place: &Place,
        answer: Result<Area, ProviderError>,
        now: Clocks,
    ) -> Option<Job> {
        if self.checking.as_ref().is_none_or(|(c, _)| *c != id) {
            return self.poll(now);
        }
        self.checking = None;
        match answer {
            Ok(area) => {
                // The current place is never checked this way, so its
                // provider stays as it is.
                self.answer_area(&place.text, area);
            }
            Err(error) => {
                // The place stays to be asked by the end of the next round.
                crate::log(&format!("area check failed: {}", error.kind()));
                self.area_failed(&error, now);
            }
        }
        self.poll(now).or_else(|| self.next_check(now))
    }

    /// Whether the round that just asked for the forecast may also ask for
    /// the alerts: the place has an alert provider, and no wait of an
    /// alert error runs. A fresh alert answer needs no request; the
    /// provider then gives its list again from the cache.
    fn alerts_may_be_asked(&self, now: Clocks) -> bool {
        self.current_alert_provider()
            .is_some_and(|i| self.providers.all()[i].alerts().is_some())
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

// The tests of the source and the area of each place see the jobs that
// the refresh hands out, so they sit inside it.
#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;

// The tests of what each provider keeps for the About page hand the
// refresh the results of its own jobs, so they sit inside it too.
#[cfg(test)]
#[path = "about_state_tests.rs"]
mod about_state_tests;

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

    /// Two ticks between which the boot clock moved 100 s and the
    /// monotonic clock 30 s, as across a suspend; gives the second.
    fn resume(refresh: &mut Refresh, from: u64) -> (Clocks, Option<Job>) {
        assert!(refresh.tick(at(from)).is_none());
        let woke = Clocks {
            boot: Duration::from_secs(from + 100),
            monotonic: Duration::from_secs(from + 30),
        };
        (woke, refresh.tick(woke))
    }

    // With no place, a resume makes no round due, so the applet has no due
    // time to wake for. With a place, a resume while a round runs queues
    // one more; when that round fails with an error that asks for 300 s,
    // the queued round waits for the end of that wait, not for the resume.
    #[test]
    fn a_resume_makes_nothing_due_with_no_place_and_waits_for_an_error() {
        let not_covered = ProviderError::NotCovered { wait_seconds: 300 };
        let provider = counting(vec![Err(not_covered), Ok(())]);
        let mut refresh = Refresh::new(provider.clone(), None);
        assert!(
            refresh
                .settings_changed(Settings::default(), at(0))
                .is_none()
        );
        let (woke, job) = resume(&mut refresh, 100);
        assert!(job.is_none());
        assert_eq!(refresh.due(woke), None);

        let mut refresh = Refresh::new(provider.clone(), None);
        let load = refresh
            .settings_changed(denver_settings(), at(300))
            .unwrap();
        assert_eq!(load.work, Work::Load);
        let round = refresh
            .finished(load.run_at(Time::from_unix(0)), at(300))
            .unwrap();
        let (woke, job) = resume(&mut refresh, 310);
        assert!(job.is_none(), "a round runs already");
        let end = woke.boot.as_secs();
        assert!(
            refresh
                .finished(round.run_at(Time::from_unix(0)), woke)
                .is_none()
        );
        assert_eq!(refresh.due(woke), Some(Duration::from_secs(end + 300)));
        assert!(refresh.poll(at(end + 299)).is_none());
        let queued = refresh.poll(at(end + 300)).unwrap();
        assert_eq!(queued.work, Work::Round);
        assert_eq!(*provider.rounds.lock().unwrap(), 1);
    }
}
