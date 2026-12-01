//! Tests of what each forecast provider keeps in memory for the About
//! page: the events of a run reach the refresh in order, through the
//! function that ends each job, and the card of data sources and the
//! copied details then show the state that those events leave.
//!
//! Each provider keeps the time of its newest answer, the result of its
//! newest forecast round and the result of its newest alert request, so
//! that an answer of one kind never hides the failure of the other. A
//! request that fails no round, such as the latest observation of a
//! station or the area check of a place that is not shown, changes none
//! of them.
//!
//! The expected About pages are picked by what their input holds: several
//! are named after the services, which no file outside the provider layer
//! may name.

use super::tests::at;
use super::*;
use crate::about::tests::{Case, case, cases, expected, providers};
use crate::about::{AboutView, Inputs, SourceState, about_view};
use crate::http::{Response, Transport, TransportError};
use crate::provider::recorded::{DENVER, DENVER_ALERTS, denver_now};
use crate::testing::{Scenario, assert_matches_expected, to_json};
use serde_json::Value;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The recorded alert answer of a service that is unavailable, HTTP 503.
const ALERTS_UNAVAILABLE: &str = "alerts/hand/unavailable-503";

/// The network of a test: it answers the recorded requests it was given,
/// and fails every other request, and every request while it is down, as
/// a request that no answer ever reached.
struct Network {
    answers: Scenario,
    known: Vec<String>,
    down: AtomicBool,
    /// Every request asked, answered or not, in order.
    asked: Mutex<Vec<String>>,
}

impl Network {
    fn new(pairs: &[(&str, &str)]) -> Arc<Network> {
        Arc::new(Network {
            answers: Scenario::new(pairs),
            known: pairs.iter().map(|(url, _)| url.to_string()).collect(),
            down: AtomicBool::new(false),
            asked: Mutex::new(Vec::new()),
        })
    }

    fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::SeqCst);
    }

    /// The requests that were asked and got no answer.
    fn unanswered(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        let down = self.down.load(Ordering::SeqCst);
        asked
            .iter()
            .filter(|url| down || !self.known.contains(url))
            .cloned()
            .collect()
    }
}

/// One provider's way into the shared network.
struct Link(Arc<Network>);

impl Transport for Link {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, TransportError> {
        let network = &self.0;
        network.asked.lock().unwrap().push(url.to_owned());
        if network.down.load(Ordering::SeqCst) || !network.known.iter().any(|k| k == url) {
            return Err(TransportError::Network(format!("{url}: no answer")));
        }
        network.answers.get(url, headers)
    }
}

/// A refresh whose two providers both reach `network`, with no cache
/// files.
fn refresh_over(network: &Arc<Network>) -> Refresh {
    let providers = Providers::over(
        Box::new(Link(network.clone())),
        Box::new(Link(network.clone())),
    );
    Refresh::with_providers(providers, None)
}

/// The index of the provider that checks the area of a place, the US
/// service, among the providers in their fixed order.
fn area_checker() -> usize {
    providers().area_checker().unwrap()
}

/// The one expected About page whose input `wanted` accepts, given the
/// whole input and the state of the provider that checks the area.
fn case_where(wanted: impl Fn(&Value, &Value) -> bool) -> String {
    let identity = providers().all()[area_checker()].identity();
    let found: Vec<String> = cases()
        .into_iter()
        .filter(|name| {
            let input = &expected(name)["input"];
            wanted(input, &input["providers"][identity])
        })
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

/// The age of the newest answer of the provider that checks the area in
/// the input of `name`, in seconds, when it has answered.
fn age_in(name: &str) -> Option<i64> {
    let identity = providers().all()[area_checker()].identity();
    expected(name)["input"]["providers"][identity]["age_s"].as_i64()
}

/// The settings of the input of a page: its list, with its first place
/// shown, its source for new places and its switch of the alerts.
fn settings_of(input: &Case) -> Settings {
    let first = &input.places[0];
    Settings {
        latitude: Some(first.latitude),
        longitude: Some(first.longitude),
        place_name: first.name.clone(),
        places: input.places.clone(),
        new_place_source: input.new_place_source.clone(),
        alerts_with_other_sources: input.alerts_with_other_sources,
        ..Settings::default()
    }
}

/// The About page of the input of `name`, with the states that a refresh
/// kept in place of the input's own, at `now`.
fn view_with(name: &str, states: &[SourceState], now: Time) -> AboutView {
    let input = case(name);
    let providers = providers();
    about_view(&Inputs {
        version: &input.version,
        package: input.package.as_deref(),
        places: &input.places,
        new_place_source: input.new_place_source.as_deref(),
        alerts_with_other_sources: input.alerts_with_other_sources,
        providers: &providers,
        states,
        now,
        search: input.search.clone(),
        search_source: crate::geocoder::geocoder().source(),
    })
}

/// The card of data sources and the copied details of `name`, from the
/// states that a refresh kept, beside those of its expected page.
fn assert_page(name: &str, states: &[SourceState], now: Time) {
    let view = view_with(name, states, now);
    let page = &expected(name)["view"];
    assert_matches_expected(&to_json(&view.sources), &page["sources"]);
    assert_eq!(view.copy, page["copy"].as_str().unwrap(), "{name}");
}

/// Hands the next job to the refresh as it ended at boot second
/// `second`, with the wall clock at `wall`, and gives the job that
/// follows it.
fn finish(refresh: &mut Refresh, job: Job, second: u64, wall: i64) -> Option<Job> {
    let done = job.run_at(Time::from_unix(wall));
    refresh.finished(done, at(second))
}

/// Runs `job` and every job that follows it at boot second `second`.
fn drive(refresh: &mut Refresh, mut job: Option<Job>, second: u64, wall: i64) -> Vec<Work> {
    let mut ran = Vec::new();
    while let Some(next) = job {
        ran.push(next.work);
        job = finish(refresh, next, second, wall);
    }
    ran
}

// A place inside the US service's area whose forecast round fails with
// no answer, then whose alert request is answered a second later: the
// provider keeps the error of the round, and the alert answer only
// becomes its newest answer. The card gives the error line, not "In use
// for" with an age of just now, and so do the copied details.
#[test]
fn an_alert_answer_after_a_failed_round_keeps_the_round_error() {
    let name = case_where(|_, us| {
        us["alert_error"].is_null() && us.get("alert_error").is_some() && !us["error"].is_null()
    });
    let input = case(&name);
    let network = Network::new(&[DENVER_ALERTS]);
    let mut refresh = refresh_over(&network);
    let wall = denver_now().unix();

    let load = refresh
        .settings_changed(settings_of(&input), at(0))
        .unwrap();
    let round = finish(&mut refresh, load, 0, wall).unwrap();
    assert_eq!(round.work, Work::Round);
    network.set_down(true);
    let alerts = finish(&mut refresh, round, 0, wall).unwrap();
    assert_eq!(alerts.work, Work::Alerts);
    assert!(!network.unanswered().is_empty());
    assert_eq!(
        refresh.source_states()[area_checker()].forecast_error,
        Some(ProviderError::Network)
    );

    network.set_down(false);
    drive(&mut refresh, Some(alerts), 1, wall + 1);
    let list = refresh.alerts().expect("the alert answer is held");
    let state = &refresh.source_states()[area_checker()];
    assert_eq!(state.forecast_error, Some(ProviderError::Network));
    assert_eq!(state.alert_error, None);
    assert_eq!(state.answered_at, Some(list.fetched_at));
    let now = list.fetched_at.plus(age_in(&name).unwrap());
    assert_page(&name, refresh.source_states(), now);
}

// A place inside the US service's area whose forecast round is answered,
// then whose alert request gets the service's 503: the provider keeps
// the success of the round and the error of the alert request, and the
// card and the copied details give the line of that error.
#[test]
fn a_failed_alert_request_after_an_answered_round_gives_its_error() {
    let name = case_where(|_, us| us["alert_error"].is_object());
    let input = case(&name);
    let mut pairs = DENVER.to_vec();
    pairs.push((DENVER_ALERTS.0, ALERTS_UNAVAILABLE));
    let network = Network::new(&pairs);
    let mut refresh = refresh_over(&network);
    let wall = denver_now().unix();

    let load = refresh.settings_changed(settings_of(&input), at(0));
    let ran = drive(&mut refresh, load, 0, wall);
    assert_eq!(ran, [Work::Load, Work::Round, Work::Alerts]);
    assert!(network.unanswered().is_empty());
    let model = refresh.model().expect("the round gave a model");
    let state = &refresh.source_states()[area_checker()];
    assert_eq!(state.forecast_error, None);
    assert!(matches!(
        state.alert_error,
        Some(ProviderError::Service { status: 503, .. })
    ));
    assert_eq!(state.answered_at, Some(model.fetched_at()));
    let now = model.fetched_at().plus(age_in(&name).unwrap());
    assert_page(&name, refresh.source_states(), now);
}

// The only place, at the default source with its area not known, whose
// area check gets no answer: the check is the point request of the US
// service's own round, so that provider keeps a failed round. The card
// has the one row of that provider with the error line, not the row of
// the source for new places waiting for its first answer.
#[test]
fn a_failed_area_check_of_the_shown_place_is_a_failed_round() {
    let name = case_where(|input, us| {
        !us["error"].is_null()
            && input["places"]
                .as_array()
                .unwrap()
                .iter()
                .all(|place| place[4] == "Unknown")
    });
    let input = case(&name);
    assert_eq!(input.places[0].source, None);
    assert_ne!(input.new_place_source, None);
    let network = Network::new(&[]);
    let mut refresh = refresh_over(&network);

    let load = refresh.settings_changed(settings_of(&input), at(0));
    let ran = drive(&mut refresh, load, 0, denver_now().unix());
    assert_eq!(ran, [Work::Load, Work::Round]);
    assert_eq!(network.unanswered().len(), 1);
    let states = refresh.source_states();
    assert_eq!(
        states[area_checker()],
        SourceState {
            answered_at: None,
            forecast_error: Some(ProviderError::Network),
            alert_error: None,
        }
    );
    for (index, state) in states.iter().enumerate() {
        if index != area_checker() {
            assert_eq!(*state, SourceState::default(), "provider {index}");
        }
    }
    assert_page(&name, states, crate::about::tests::NOW);
}

// A round of a place inside the US service's area whose stations give no
// latest observation at all, and whose other requests are answered: a
// failed observation fails no round, so the provider keeps a round that
// succeeded and no error of either kind, and the card says the provider
// is in use, with no error line.
#[test]
fn a_failed_observation_sets_no_error() {
    let observations: Vec<&str> = DENVER
        .iter()
        .filter(|(_, file)| file.contains("observation"))
        .map(|(url, _)| *url)
        .collect();
    assert!(!observations.is_empty());
    let mut pairs: Vec<(&str, &str)> = DENVER
        .iter()
        .filter(|(url, _)| !observations.contains(url))
        .copied()
        .collect();
    pairs.push(DENVER_ALERTS);
    let network = Network::new(&pairs);
    let mut refresh = refresh_over(&network);
    let name = case_where(|_, us| us["alert_error"].is_object());
    let settings = settings_of(&case(&name));

    let load = refresh.settings_changed(settings, at(0));
    let ran = drive(&mut refresh, load, 0, denver_now().unix());
    assert_eq!(ran, [Work::Load, Work::Round, Work::Alerts]);
    assert_eq!(network.unanswered(), observations);
    assert!(refresh.model().is_some());
    let state = &refresh.source_states()[area_checker()];
    assert_eq!(state.forecast_error, None);
    assert_eq!(state.alert_error, None);
    assert!(state.answered_at.is_some());
    let view = view_with(&name, refresh.source_states(), state.answered_at.unwrap());
    assert!(view.sources[0].ok);
    assert!(
        view.sources[0].state.starts_with("In use for "),
        "{}",
        view.sources[0].state
    );
}

// The shown place inside the US service's area is answered in full; then
// the area of a second place, not shown and at the default source, is
// asked and gets no answer. That check fails no round of the shown
// place, so every provider keeps the state it had before it.
#[test]
fn a_failed_area_check_of_a_place_not_shown_leaves_the_state() {
    let mut pairs = DENVER.to_vec();
    pairs.push(DENVER_ALERTS);
    let network = Network::new(&pairs);
    let mut refresh = refresh_over(&network);
    let name = case_where(|_, us| us["alert_error"].is_object());
    let mut settings = settings_of(&case(&name));
    settings.places.push(PlaceEntry {
        name: Some("Boulder, CO".to_owned()),
        latitude: 40.01,
        longitude: -105.27,
        source: None,
        area: Area::Unknown,
    });
    let wall = denver_now().unix();

    let mut job = refresh.settings_changed(settings, at(0));
    let mut checks = 0;
    while let Some(next) = job {
        if next.work != Work::Check {
            job = finish(&mut refresh, next, 0, wall);
            continue;
        }
        checks += 1;
        let before = refresh.source_states().to_vec();
        assert_eq!(before[area_checker()].forecast_error, None);
        assert!(before[area_checker()].answered_at.is_some());
        let done = next.run_at(Time::from_unix(wall));
        assert!(matches!(
            done.given,
            Given::Check(Err(ProviderError::Network))
        ));
        job = refresh.finished(done, at(0));
        assert_eq!(refresh.source_states(), before.as_slice());
    }
    assert_eq!(checks, 1);
    assert_eq!(network.unanswered().len(), 1);
}
