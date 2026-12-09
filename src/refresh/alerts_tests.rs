//! Tests of the state of the alerts of the place: each row of its
//! transitions and each transition it must never make, through the
//! transition function alone.

use super::{AlertEffect, AlertEvent, AlertsFrom, PlaceAlerts, Unsupported};
use crate::provider::ProviderError;
use crate::provider::alerts::AlertList;
use crate::time::Time;
use std::time::Duration;

/// The number that the state holds in these tests, before any step.
const N: u64 = 7;

/// A list told apart from the others by its time.
fn list(seconds: i64) -> AlertList {
    AlertList {
        fetched_at: Time::from_unix(seconds),
        fresh_until: Time::from_unix(seconds + 600),
        source: "test",
        alerts: Vec::new(),
    }
}

fn unsupported() -> Unsupported {
    Unsupported {
        statement: "No alerts here. Ask elsewhere.".to_owned(),
        tooltip_line: "No alerts here".to_owned(),
    }
}

fn wait(seconds: u64) -> Option<Duration> {
    Some(Duration::from_secs(seconds))
}

/// One state of each kind, and the failed one twice: with a list and a
/// wait, and with neither.
fn every_state() -> Vec<PlaceAlerts> {
    vec![
        PlaceAlerts::NoPlace,
        PlaceAlerts::NoAlertProvider,
        PlaceAlerts::NotSupported(unsupported()),
        PlaceAlerts::NotAsked,
        PlaceAlerts::Listed(list(1)),
        PlaceAlerts::Failed(Some(list(1)), ProviderError::Network, wait(900)),
        PlaceAlerts::Failed(None, ProviderError::Network, None),
    ]
}

fn every_source() -> Vec<AlertsFrom> {
    vec![
        AlertsFrom::Provider(0),
        AlertsFrom::NotSupported(unsupported()),
        AlertsFrom::NoForecast,
    ]
}

/// The step of `event` from `state` with the number at `N`: the next
/// state, the number after it and the effect.
fn step(state: PlaceAlerts, event: AlertEvent) -> (PlaceAlerts, u64, Option<AlertEffect>) {
    let mut number = N;
    let (next, effect) = state.step(event, &mut number);
    (next, number, effect)
}

fn answer(number: u64, seconds: i64) -> AlertEvent {
    AlertEvent::Answer {
        number,
        list: list(seconds),
    }
}

fn error(number: u64, error: ProviderError, wait: Option<Duration>) -> AlertEvent {
    AlertEvent::Error {
        number,
        error,
        wait,
    }
}

fn load(number: u64, list: Option<AlertList>, area: Option<AlertsFrom>) -> AlertEvent {
    AlertEvent::LoadDone { number, list, area }
}

/// No place, from any state, drops the list, the error and the wait and
/// raises the number; a change of place starts the new place in the state
/// that its source gives, with the number raised.
#[test]
fn no_place_and_a_change_of_place_start_over_from_any_state() {
    for state in every_state() {
        assert_eq!(
            step(state.clone(), AlertEvent::NoPlace),
            (PlaceAlerts::NoPlace, N + 1, None),
            "{state:?}"
        );
        let expected = [
            PlaceAlerts::NotAsked,
            PlaceAlerts::NotSupported(unsupported()),
            PlaceAlerts::NoAlertProvider,
        ];
        for (from, next) in every_source().into_iter().zip(expected) {
            let event = AlertEvent::PlaceChanged(from);
            assert_eq!(step(state.clone(), event), (next, N + 1, None), "{state:?}");
        }
    }
}

/// A change of the alert provider of a place drops what the old provider
/// gave, raises the number and abandons its request; only the switch that
/// gives the place alerts asks them at once. With no place nothing
/// changes.
#[test]
fn a_change_of_the_alert_provider_starts_over_for_a_place() {
    for state in every_state().into_iter().skip(1) {
        for switch in [true, false] {
            let to_provider = AlertEvent::ProviderChanged {
                to: AlertsFrom::Provider(1),
                switch,
            };
            assert_eq!(
                step(state.clone(), to_provider),
                (
                    PlaceAlerts::NotAsked,
                    N + 1,
                    Some(AlertEffect::ProviderChanged { ask: switch })
                ),
                "{state:?}"
            );
            let to_none = AlertEvent::ProviderChanged {
                to: AlertsFrom::NotSupported(unsupported()),
                switch,
            };
            assert_eq!(
                step(state.clone(), to_none),
                (
                    PlaceAlerts::NotSupported(unsupported()),
                    N + 1,
                    Some(AlertEffect::ProviderChanged { ask: false })
                ),
                "{state:?}"
            );
        }
    }
    let event = AlertEvent::ProviderChanged {
        to: AlertsFrom::Provider(0),
        switch: true,
    };
    assert_eq!(
        step(PlaceAlerts::NoPlace, event),
        (PlaceAlerts::NoPlace, N, None)
    );
}

/// Settings read with the same source change nothing, also the wait of a
/// failed request, which only an answer that reads or a change ends.
#[test]
fn settings_with_the_same_source_keep_the_state_and_its_wait() {
    for state in every_state() {
        assert_eq!(
            step(state.clone(), AlertEvent::SettingsSame),
            (state.clone(), N, None)
        );
    }
    let failed = PlaceAlerts::Failed(Some(list(1)), ProviderError::Network, wait(900));
    let (next, ..) = step(failed, AlertEvent::SettingsSame);
    assert_eq!(next.wait(), wait(900));
}

/// An answer that reads replaces the list whole and ends the error and its
/// wait, for a place with an alert provider; the set of viewed alerts
/// hears the new list.
#[test]
fn an_answer_replaces_the_list_and_ends_the_error() {
    for state in [
        PlaceAlerts::NotAsked,
        PlaceAlerts::Listed(list(1)),
        PlaceAlerts::Failed(Some(list(1)), ProviderError::Network, wait(900)),
        PlaceAlerts::Failed(None, ProviderError::Network, None),
    ] {
        let (next, number, effect) = step(state.clone(), answer(N, 2));
        assert_eq!(next, PlaceAlerts::Listed(list(2)), "{state:?}");
        assert_eq!((number, effect), (N, Some(AlertEffect::Listed)));
        assert_eq!((next.error(), next.wait()), (None, None));
    }
}

/// An alert error never drops the list: a failed request with no list
/// before it holds none, one after a list keeps it, and a second error
/// replaces the first with its own wait.
#[test]
fn an_error_keeps_the_list_and_takes_its_own_wait() {
    let service = ProviderError::Service {
        status: 503,
        wait_seconds: Some(60),
    };
    let cases = [
        (
            PlaceAlerts::NotAsked,
            PlaceAlerts::Failed(None, service.clone(), wait(60)),
        ),
        (
            PlaceAlerts::Listed(list(1)),
            PlaceAlerts::Failed(Some(list(1)), service.clone(), wait(60)),
        ),
        (
            PlaceAlerts::Failed(Some(list(1)), ProviderError::Network, wait(900)),
            PlaceAlerts::Failed(Some(list(1)), service.clone(), wait(60)),
        ),
        (
            PlaceAlerts::Failed(None, ProviderError::Network, wait(900)),
            PlaceAlerts::Failed(None, service.clone(), wait(60)),
        ),
    ];
    for (state, expected) in cases {
        let event = error(N, service.clone(), wait(60));
        assert_eq!(step(state.clone(), event), (expected, N, None), "{state:?}");
    }
}

/// The read of the cache files at start: its list shows at once for a
/// place with an alert provider, and a place whose area the read found
/// gets the alert provider of that area with the list of the read, the
/// number raised only after the read's own number was checked.
#[test]
fn the_read_of_the_files_holds_its_list_and_applies_its_area_after_the_check() {
    let listed = (PlaceAlerts::Listed(list(3)), N, Some(AlertEffect::Listed));
    assert_eq!(
        step(PlaceAlerts::NotAsked, load(N, Some(list(3)), None)),
        listed
    );

    let gives = Some(AlertsFrom::Provider(0));
    assert_eq!(
        step(
            PlaceAlerts::NoAlertProvider,
            load(N, Some(list(3)), gives.clone())
        ),
        (
            PlaceAlerts::Listed(list(3)),
            N + 1,
            Some(AlertEffect::Listed)
        )
    );
    assert_eq!(
        step(PlaceAlerts::NoAlertProvider, load(N, None, gives)),
        (PlaceAlerts::NotAsked, N + 1, None)
    );
    // An area that gives a forecast provider with no alert provider is a
    // change to a place without alerts: the state says so at once, with
    // the number raised, and a list that the load read is not held.
    let not_supported = Some(AlertsFrom::NotSupported(unsupported()));
    for read in [None, Some(list(3))] {
        assert_eq!(
            step(
                PlaceAlerts::NoAlertProvider,
                load(N, read.clone(), not_supported.clone())
            ),
            (PlaceAlerts::NotSupported(unsupported()), N + 1, None),
            "{read:?}"
        );
    }

    // No list and no area that gives alerts, or a state that reads no
    // file or already has a list or an error: nothing changes.
    for (state, area) in [
        (PlaceAlerts::NoAlertProvider, None),
        (PlaceAlerts::NoAlertProvider, Some(AlertsFrom::NoForecast)),
        (PlaceAlerts::NotAsked, None),
    ] {
        let unchanged = (state.clone(), N, None);
        assert_eq!(step(state, load(N, None, area)), unchanged);
    }
    for state in [
        PlaceAlerts::NoPlace,
        PlaceAlerts::NotSupported(unsupported()),
        PlaceAlerts::Listed(list(1)),
        PlaceAlerts::Failed(Some(list(1)), ProviderError::Network, wait(900)),
    ] {
        let unchanged = (state.clone(), N, None);
        assert_eq!(step(state, load(N, Some(list(3)), None)), unchanged);
    }
}

/// A place without alerts makes no alert request, so an answer or an
/// error that still comes changes nothing.
#[test]
fn a_place_without_alerts_takes_no_answer() {
    for state in [
        PlaceAlerts::NoPlace,
        PlaceAlerts::NoAlertProvider,
        PlaceAlerts::NotSupported(unsupported()),
    ] {
        let unchanged = (state.clone(), N, None);
        assert_eq!(step(state.clone(), answer(N, 2)), unchanged);
        let failed = error(N, ProviderError::Network, wait(60));
        assert_eq!(step(state, failed), unchanged);
    }
}

/// A read of the files, an answer or an error that a job started under
/// another number belongs to an earlier place or provider: in every state
/// it changes nothing and starts no wait, also when its area would give
/// the place alerts.
#[test]
fn an_answer_of_another_number_changes_nothing() {
    for state in every_state() {
        for other in [N - 1, N + 1] {
            let events = [
                load(other, Some(list(3)), None),
                load(other, Some(list(3)), Some(AlertsFrom::Provider(0))),
                answer(other, 2),
                error(other, ProviderError::Network, wait(60)),
            ];
            for event in events {
                let unchanged = (state.clone(), N, None);
                assert_eq!(step(state.clone(), event), unchanged, "{state:?}");
            }
        }
    }
}

/// Every event in a state without a place or without alerts leaves no
/// list and no error, so that the panel and the popup never show alerts
/// or an error line for such a place.
#[test]
fn a_state_without_alerts_never_gets_a_list_or_an_error() {
    let without = [
        PlaceAlerts::NoPlace,
        PlaceAlerts::NoAlertProvider,
        PlaceAlerts::NotSupported(unsupported()),
    ];
    let mut events = vec![AlertEvent::NoPlace, AlertEvent::SettingsSame];
    for from in every_source() {
        events.push(AlertEvent::PlaceChanged(from.clone()));
        events.push(AlertEvent::ProviderChanged {
            to: from,
            switch: true,
        });
    }
    events.extend([
        load(N, Some(list(3)), None),
        load(
            N,
            Some(list(3)),
            Some(AlertsFrom::NotSupported(unsupported())),
        ),
        answer(N, 2),
        error(N, ProviderError::Network, wait(60)),
    ]);
    for state in without {
        for event in events.clone() {
            let (next, ..) = step(state.clone(), event.clone());
            assert!(
                next.list().is_none() && next.error().is_none(),
                "{state:?} {event:?}"
            );
        }
    }
}

/// From a failed request with a list and a wait, no place, each change of
/// place and each change of the alert provider leave no list, no error and
/// no wait, with a higher number.
#[test]
fn every_change_from_a_failed_request_drops_everything_and_raises_the_number() {
    let failed = PlaceAlerts::Failed(Some(list(1)), ProviderError::Network, wait(900));
    let mut events = vec![AlertEvent::NoPlace];
    for from in every_source() {
        events.push(AlertEvent::PlaceChanged(from.clone()));
        for switch in [true, false] {
            events.push(AlertEvent::ProviderChanged {
                to: from.clone(),
                switch,
            });
        }
    }
    for event in events {
        let (next, number, _) = step(failed.clone(), event.clone());
        assert!(number > N, "{event:?}");
        assert_eq!(
            (next.list(), next.error(), next.wait()),
            (None, None, None),
            "{event:?}"
        );
    }
}

/// The state holds the error and the wait of an alert request apart from
/// the forecast: no effect of any step is one for the schedule, so an
/// alert error never fails a round or starts its backoff. Every effect
/// that a step can give passes today, so this test guards the type: it
/// fails once a step returns a new kind of effect.
#[test]
fn no_step_gives_the_schedule_anything() {
    let mut events = vec![AlertEvent::NoPlace, AlertEvent::SettingsSame];
    for from in every_source() {
        events.push(AlertEvent::PlaceChanged(from.clone()));
        events.push(AlertEvent::ProviderChanged {
            to: from,
            switch: true,
        });
    }
    events.extend([
        load(N, Some(list(3)), Some(AlertsFrom::Provider(0))),
        answer(N, 2),
        error(N, ProviderError::Network, wait(60)),
    ]);
    for state in every_state() {
        for event in events.clone() {
            let (_, _, effect) = step(state.clone(), event);
            assert!(
                matches!(
                    effect,
                    None | Some(AlertEffect::Listed | AlertEffect::ProviderChanged { .. })
                ),
                "{state:?}"
            );
        }
    }
}
