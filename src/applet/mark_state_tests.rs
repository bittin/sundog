//! Tests of the states behind the panel's alert mark: the read alerts and
//! the events they follow, the writes of their file, and the cycle of the
//! blink. Each state is driven through every change it allows and every
//! one it must refuse, first by its own step function and then through the
//! applet, where the applet is the only source of its events.

use super::*;

use super::tests::{at, button, set_wall, show_tooltip, test_wall};
use crate::viewed::{Effect, Event, State};
use std::sync::Arc;

/// The place text of the alert lists of most cases.
const HERE: &str = "39.74,-104.99";

/// The place text of another place.
const THERE: &str = "40.02,-105.27";

/// A set of read alerts with `entries`, `[id, place]`, oldest first.
fn set_of(entries: &[(&str, &str)]) -> Viewed {
    let mut set = Viewed::default();
    for (id, place) in entries {
        set.open(id, place);
    }
    set
}

fn texts(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

fn opened(place: &str, ids: &[&str]) -> Event {
    Event::PopupOpened {
        place: place.to_owned(),
        ids: texts(ids),
    }
}

fn held(place: &str, ids: &[&str], shown: Option<&[&str]>) -> Event {
    Event::ListHeld {
        place: place.to_owned(),
        ids: texts(ids),
        shown: shown.map(texts),
    }
}

fn statement(id: &str, place: &str) -> Event {
    Event::StatementOpened {
        id: id.to_owned(),
        place: place.to_owned(),
    }
}

fn read(set: Viewed, change: u64) -> State {
    State::Read { set, change }
}

/// The state before the read at start with the events `kept`, as the
/// step function makes it from the start.
fn not_read(kept: Vec<Event>) -> State {
    kept.into_iter().fold(State::default(), |state, event| {
        let (state, effect) = state.step(event);
        assert_eq!(effect, None);
        state
    })
}

// Before the read at start each of the three events that change the set
// is kept, in its order, and nothing is written; the set they make of an
// empty one counts as read meanwhile.
#[test]
fn before_the_read_at_start_each_event_is_kept_and_nothing_is_written() {
    let mut state = State::default();
    let events = [
        opened(HERE, &["a"]),
        held(HERE, &["a", "b"], None),
        statement("b", HERE),
    ];
    for (n, event) in events.iter().enumerate() {
        let (next, effect) = state.step(event.clone());
        assert_eq!(effect, None, "event {n}");
        state = next;
    }
    assert_eq!(
        state,
        State::NotRead {
            kept: events.to_vec(),
            set: set_of(&[("a", HERE), ("b", HERE)]),
        }
    );
}

// A restore before the read at start drops the kept events and empties
// the set as its first change, which removes the file; a read at start
// after it changes nothing.
#[test]
fn a_restore_before_the_read_at_start_removes_the_file_as_change_one() {
    let state = not_read(vec![opened(HERE, &["a"]), statement("b", HERE)]);
    let (state, effect) = state.step(Event::Restore);
    assert_eq!(state, read(Viewed::default(), 1));
    assert_eq!(effect, Some(Effect::Remove(1)));

    let (state, effect) = state.step(Event::ReadAtStart(set_of(&[("x", HERE)])));
    assert_eq!(state, read(Viewed::default(), 1));
    assert_eq!(effect, None);
}

// The read at start finds `x` of here and `y` of there in the file. An
// open of the popup that showed `a` and then a list of here that holds
// only `a` came before it: they are made to the file's set in their order,
// so `a` is added and `x` is dropped, and the result is written as change
// one.
#[test]
fn the_read_at_start_makes_the_kept_events_to_the_file_and_writes_once() {
    let state = not_read(vec![opened(HERE, &["a"]), held(HERE, &["a"], None)]);
    let file = set_of(&[("x", HERE), ("y", THERE)]);
    let (state, effect) = state.step(Event::ReadAtStart(file));
    let expected = set_of(&[("y", THERE), ("a", HERE)]);
    assert_eq!(state, read(expected.clone(), 1));
    assert_eq!(effect, Some(Effect::Write(1, expected)));
}

// A read at start with no kept event, or with kept events that leave the
// file's set as it is, takes the set as change zero and writes nothing,
// since the file holds it already.
#[test]
fn a_read_at_start_that_nothing_changes_writes_nothing() {
    let file = set_of(&[("a", HERE), ("y", THERE)]);
    let (state, effect) = State::default().step(Event::ReadAtStart(file.clone()));
    assert_eq!(state, read(file.clone(), 0));
    assert_eq!(effect, None);

    let state = not_read(vec![statement("a", HERE), opened(HERE, &["a"])]);
    let (state, effect) = state.step(Event::ReadAtStart(file.clone()));
    assert_eq!(state, read(file, 0));
    assert_eq!(effect, None);
}

// Once the set is read, a second read at start of another set changes
// neither the set nor its number and writes nothing, so a late read never
// drops the alerts read since.
#[test]
fn a_second_read_at_start_changes_nothing() {
    let set = set_of(&[("a", HERE)]);
    let (state, effect) = read(set.clone(), 2).step(Event::ReadAtStart(set_of(&[("z", HERE)])));
    assert_eq!(state, read(set, 2));
    assert_eq!(effect, None);
}

// With 100 read alerts, an open of the popup that shows a new one adds it
// last and drops the oldest, as the next change, which is written.
#[test]
fn an_open_that_adds_past_the_bound_drops_the_oldest_and_writes() {
    let ids: Vec<String> = (0..100).map(|n| format!("id-{n}")).collect();
    let mut set = Viewed::default();
    for id in &ids {
        set.open(id, HERE);
    }
    let (state, effect) = read(set, 4).step(opened(HERE, &["new"]));
    let State::Read { set, change } = &state else {
        panic!("the state is read");
    };
    assert_eq!(*change, 5);
    assert_eq!(set.entries().len(), 100);
    assert!(!set.contains("id-0"));
    assert_eq!(set.entries()[99].id, "new");
    assert_eq!(effect, Some(Effect::Write(5, set.clone())));
}

// An open of the popup whose active alerts are all read, and one with no
// alert, change nothing and write nothing.
#[test]
fn an_open_with_every_alert_read_or_none_changes_nothing() {
    let set = set_of(&[("a", HERE), ("b", THERE)]);
    for ids in [&["a", "b"][..], &[]] {
        let (state, effect) = read(set.clone(), 3).step(opened(HERE, ids));
        assert_eq!(state, read(set.clone(), 3), "{ids:?}");
        assert_eq!(effect, None, "{ids:?}");
    }
}

// A list of here held while the popup is closed drops the IDs of here it
// no longer holds; one held while it is open also adds its active alerts.
// Each is one change and one write, also when it both drops and adds. A
// list that changes nothing writes nothing.
#[test]
fn a_list_held_is_one_change_and_one_write() {
    let start = set_of(&[("gone", HERE), ("kept", HERE), ("far", THERE)]);

    let (state, effect) = read(start.clone(), 1).step(held(HERE, &["kept"], None));
    let pruned = set_of(&[("kept", HERE), ("far", THERE)]);
    assert_eq!(state, read(pruned.clone(), 2));
    assert_eq!(effect, Some(Effect::Write(2, pruned)));

    let event = held(HERE, &["kept", "new"], Some(&["kept", "new"]));
    let (state, effect) = read(start.clone(), 1).step(event);
    let both = set_of(&[("kept", HERE), ("far", THERE), ("new", HERE)]);
    assert_eq!(state, read(both.clone(), 2));
    assert_eq!(effect, Some(Effect::Write(2, both)));

    let event = held(HERE, &["gone", "kept"], Some(&["kept"]));
    let (state, effect) = read(start.clone(), 1).step(event);
    assert_eq!(state, read(start.clone(), 1));
    assert_eq!(effect, None);

    // An ID of there that a list of here holds takes the place of here.
    let (state, effect) = read(start, 1).step(held(HERE, &["gone", "kept", "far"], None));
    let moved = set_of(&[("gone", HERE), ("kept", HERE), ("far", HERE)]);
    assert_eq!(state, read(moved.clone(), 2));
    assert_eq!(effect, Some(Effect::Write(2, moved)));
}

// An opened statement of an alert that is not read adds it, as the next
// change; one of an alert read already, at another place, keeps it where
// it is and writes nothing.
#[test]
fn an_opened_statement_adds_its_alert_once() {
    let set = set_of(&[("a", THERE)]);
    let (state, effect) = read(set.clone(), 6).step(statement("b", HERE));
    let added = set_of(&[("a", THERE), ("b", HERE)]);
    assert_eq!(state, read(added.clone(), 7));
    assert_eq!(effect, Some(Effect::Write(7, added)));

    let (state, effect) = read(set.clone(), 6).step(statement("a", HERE));
    assert_eq!(state, read(set, 6));
    assert_eq!(effect, None);
}

// A restore empties the set and removes the file as the next change, also
// when the set is empty already, and never writes an empty set.
#[test]
fn a_restore_removes_the_file_as_the_next_change() {
    for set in [set_of(&[("a", HERE)]), Viewed::default()] {
        let (state, effect) = read(set, 8).step(Event::Restore);
        assert_eq!(state, read(Viewed::default(), 9));
        assert_eq!(effect, Some(Effect::Remove(9)));
    }
}

// Before the read at start a statement of `a` is opened; the file lacks
// it. The read keeps `a`, with the file's alerts, and writes the result.
#[test]
fn an_event_before_the_read_at_start_is_not_lost() {
    let state = not_read(vec![statement("a", HERE)]);
    let (state, effect) = state.step(Event::ReadAtStart(set_of(&[("x", THERE)])));
    let expected = set_of(&[("x", THERE), ("a", HERE)]);
    assert_eq!(state, read(expected.clone(), 1));
    assert_eq!(effect, Some(Effect::Write(1, expected)));
}

// Each event that changes the read set, from change 7, gives the write or
// the removal of change 8, never an older number, and the restore gives
// the removal and never a write.
#[test]
fn every_change_after_the_read_is_numbered_one_above_the_last() {
    let start = set_of(&[("a", HERE)]);
    for event in [
        opened(HERE, &["b"]),
        held(HERE, &[], None),
        held(HERE, &["a", "b"], Some(&["b"])),
        statement("b", HERE),
        Event::Restore,
    ] {
        let (state, effect) = read(start.clone(), 7).step(event.clone());
        let number = match effect {
            Some(Effect::Write(number, set)) => {
                assert_ne!(event, Event::Restore);
                assert_eq!(&set, state.set(), "{event:?}");
                number
            }
            Some(Effect::Remove(number)) => {
                assert_eq!(event, Event::Restore);
                number
            }
            None => panic!("{event:?} changes the set"),
        };
        assert_eq!(number, 8, "{event:?}");
        assert_eq!(state.change(), Some(8), "{event:?}");
    }
}

/// The Dallas Freeze Warning of the recorded answers, active at the
/// moment it was fetched, which the test's wall clock is set to.
fn freeze_warning() -> crate::provider::alerts::AlertList {
    let fetched = at("2026-11-24T20:36:49Z");
    set_wall(fetched);
    crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", fetched)
}

/// An applet at the Denver place whose read at start has not answered:
/// the settings are applied straight to the refresh, as a test does, and
/// neither `Started` nor its stand-in has come.
fn unread_applet() -> Sundog {
    let model = crate::provider::sample_model();
    let provider = Arc::new(crate::refresh::tests::Counting {
        rounds: std::sync::Mutex::new(0),
        results: vec![Ok(())],
        model: model.clone(),
    });
    let mut core = Core::default();
    core.set_main_window_id(Some(window::Id::unique()));
    let refresh = Refresh::new(provider, None);
    let (mut applet, _) = Sundog::new(core, PanelInputs::default(), refresh);
    applet.wall = test_wall;
    set_wall(model.now);
    let load = applet
        .refresh
        .settings_changed(crate::refresh::tests::denver_settings(), Clocks::read())
        .unwrap();
    let round = applet
        .refresh
        .finished(load.run_at(model.now), Clocks::read())
        .expect("the first round follows the read of the disk");
    let _ = applet
        .refresh
        .finished(round.run_at(model.now), Clocks::read());
    assert_eq!(applet.refresh.viewed_state().change(), None);
    applet
}

// With the freeze warning held at Denver and read, the close of the
// popup, the tooltip, an alert error, a change of `alert_mark` and a
// change of place each leave the set as it is and write nothing.
#[test]
fn what_is_no_event_of_the_read_alerts_changes_nothing() {
    let (mut applet, _) = super::tests::denver_applet();
    let warning = freeze_warning();
    let id = warning.alerts[0].id.clone();
    applet.refresh.hold_alerts(Some(warning), None);
    let _ = applet.handle(Message::Pressed(button()));
    assert!(applet.refresh.viewed().contains(&id));
    let _ = applet.refresh.take_viewed_effects();
    let read = applet.refresh.viewed_state().clone();

    let unchanged = |applet: &mut Sundog, what: &str| {
        assert_eq!(applet.refresh.viewed_state(), &read, "{what}");
        assert!(applet.refresh.take_viewed_effects().is_empty(), "{what}");
    };
    let _ = applet.handle(Message::Pressed(button()));
    assert!(applet.popup.is_none());
    unchanged(&mut applet, "the close");
    assert!(!show_tooltip(&mut applet).is_empty());
    unchanged(&mut applet, "the tooltip");
    let error = crate::provider::ProviderError::Network;
    applet.refresh.hold_alerts(None, Some(error));
    unchanged(&mut applet, "an alert error");
    let steady = Settings {
        alert_mark: crate::config::AlertMark::Steady,
        ..crate::refresh::tests::denver_settings()
    };
    let _ = applet.handle(Message::Settings(steady));
    unchanged(&mut applet, "a change of alert_mark");
    let other = Settings {
        latitude: Some(40.02),
        longitude: Some(-105.27),
        ..crate::refresh::tests::denver_settings()
    };
    let _ = applet.handle(Message::Settings(other));
    unchanged(&mut applet, "a change of place");
}

// The refresh gives no event for the statement of an alert that the
// current list does not hold, nor for one that it holds but that has
// ended.
#[test]
fn a_statement_of_no_active_alert_of_the_list_is_no_event() {
    let (mut applet, _) = super::tests::denver_applet();
    let warning = freeze_warning();
    let id = warning.alerts[0].id.clone();
    applet.refresh.hold_alerts(Some(warning), None);
    let before = applet.refresh.viewed_state().clone();

    applet
        .refresh
        .statement_opened("urn:oid:no-such-alert", test_wall());
    let ended = at("2099-01-01T00:00:00Z");
    assert!(applet.refresh.active_alerts(ended).is_empty());
    applet.refresh.statement_opened(&id, ended);
    assert_eq!(applet.refresh.viewed_state(), &before);
    assert!(applet.refresh.take_viewed_effects().is_empty());
}

// Before the read at start, the freeze warning is held and the popup is
// opened. The mark then reads the set that these events make, so it no
// longer blinks. `Started` with a file that holds an alert of another
// place gives that alert and the warning, written once as change one.
#[test]
fn a_late_start_keeps_the_events_before_it_and_writes_once() {
    let mut applet = unread_applet();
    let warning = freeze_warning();
    let id = warning.alerts[0].id.clone();
    applet.refresh.hold_alerts(Some(warning), None);
    let now = test_wall();
    assert_eq!(applet.mark_frames(now), Some(Frames::Blink));
    let _ = applet.handle(Message::Pressed(button()));
    assert_eq!(applet.mark_frames(now), Some(Frames::Steady));
    assert!(applet.refresh.take_viewed_effects().is_empty());

    let file = set_of(&[("far", THERE)]);
    let settings = crate::refresh::tests::denver_settings();
    let _ = applet.handle(Message::Started(settings, file));
    let expected = set_of(&[("far", THERE), (id.as_str(), HERE)]);
    assert_eq!(applet.refresh.viewed(), &expected);
    assert_eq!(
        applet.refresh.take_viewed_effects(),
        vec![Effect::Write(1, expected)]
    );
}

// A restore before the read at start empties the set; a `Started` after
// it, with the warning in the file, leaves the set empty and writes
// nothing.
#[test]
fn a_start_after_a_restore_changes_nothing() {
    let mut applet = unread_applet();
    let warning = freeze_warning();
    let id = warning.alerts[0].id.clone();
    applet.refresh.hold_alerts(Some(warning), None);
    let _ = applet.restore_defaults();
    assert_eq!(applet.refresh.viewed_state(), &read(Viewed::default(), 1));

    let file = set_of(&[(id.as_str(), HERE)]);
    let _ = applet.handle(Message::Started(Settings::default(), file));
    assert_eq!(applet.refresh.viewed_state(), &read(Viewed::default(), 1));
    assert!(applet.refresh.take_viewed_effects().is_empty());
}

// When the thread of the read at start fails, the stand-in message with
// the default settings counts as the read of an empty set; the next open
// of the popup is then written.
#[test]
fn a_read_at_start_that_fails_counts_as_an_empty_set() {
    let mut applet = unread_applet();
    let _ = applet.handle(Message::Settings(crate::refresh::tests::denver_settings()));
    assert_eq!(applet.refresh.viewed_state(), &read(Viewed::default(), 0));

    let warning = freeze_warning();
    let id = warning.alerts[0].id.clone();
    applet.refresh.hold_alerts(Some(warning), None);
    let _ = applet.handle(Message::Pressed(button()));
    let expected = set_of(&[(id.as_str(), HERE)]);
    assert_eq!(
        applet.refresh.take_viewed_effects(),
        vec![Effect::Write(1, expected)]
    );
}
