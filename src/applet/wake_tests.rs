//! Tests of the wake-up for the next round: the applet sleeps until the
//! time at which the refresh says that a round is due, with one sleep for
//! each due time, and never wakes in a loop for a due time that the poll
//! after a wake-up could not start.

use super::alert_source_tests::{
    ONE_ALERT, OTHER, UNAVAILABLE, applet_over, denver, other_forecast,
};
use super::tests::run_task;
use super::*;
use crate::provider::Area;
use crate::provider::recorded::DENVER_ALERTS;
use crate::refresh::tests::{at, drive};
use crate::schedule::{Sleep, Wake};
use crate::testing::dated;
use cosmic::Application;
use std::cell::Cell;

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// The due time `due` at `now`, both in seconds, as the end of a message
/// gives it to the wake-up.
fn due_at(due: Option<u64>, now: u64) -> WakeEvent {
    WakeEvent::Due {
        due: due.map(secs),
        now: secs(now),
    }
}

fn sleep(number: u64, length: u64) -> Option<Sleep> {
    Some(Sleep {
        number,
        length: secs(length),
    })
}

fn armed(due: u64, number: u64) -> Wake {
    Wake::Armed {
        due: secs(due),
        number,
    }
}

/// A wake-up whose sleep 1 for 1300 s ended, at 1300 s, with the due
/// time still 1300 s after the poll.
fn spent() -> WakeUp {
    let mut wake = WakeUp::default();
    wake.step(due_at(Some(1300), 1000));
    wake.step(WakeEvent::Ended(1));
    assert_eq!(wake.step(due_at(Some(1300), 1300)), None);
    assert_eq!(wake.state(), Wake::Spent(secs(1300)));
    wake
}

// Each transition of the wake-up timer, which sleeps until the next due
// time: from Idle, no due time starts no
// sleep, and a due time starts sleep 1, of zero length when it is not
// later than now; while armed, the same due time starts nothing, another
// starts the next sleep, and no due time leaves Idle; the end of the armed
// sleep spends it, and the end of another changes nothing; once spent, a
// later due time starts the next sleep, one not later than now none, and
// no due time leaves Idle.
#[test]
fn each_event_of_the_wake_up_gives_the_state_of_its_row() {
    let mut idle = WakeUp::default();
    assert_eq!(idle.step(due_at(None, 1000)), None);
    assert_eq!(idle.state(), Wake::Idle);
    assert_eq!(idle.step(WakeEvent::Ended(1)), None);
    assert_eq!(idle.state(), Wake::Idle);

    let mut wake = WakeUp::default();
    assert_eq!(wake.step(due_at(Some(1300), 1000)), sleep(1, 300));
    assert_eq!(wake.state(), armed(1300, 1));
    for past in [900, 1000] {
        let mut wake = WakeUp::default();
        assert_eq!(wake.step(due_at(Some(past), 1000)), sleep(1, 0));
        assert_eq!(wake.state(), armed(past, 1));
    }

    assert_eq!(wake.step(due_at(Some(1300), 1100)), None);
    assert_eq!(wake.state(), armed(1300, 1));
    assert_eq!(wake.step(due_at(Some(1500), 1100)), sleep(2, 400));
    assert_eq!(wake.state(), armed(1500, 2));
    assert_eq!(wake.step(due_at(Some(1000), 1100)), sleep(3, 0));
    assert_eq!(wake.state(), armed(1000, 3));
    assert_eq!(wake.step(due_at(None, 1100)), None);
    assert_eq!(wake.state(), Wake::Idle);

    let mut wake = WakeUp::default();
    wake.step(due_at(Some(1300), 1000));
    for older in [0, 2, 7] {
        assert_eq!(wake.step(WakeEvent::Ended(older)), None);
        assert_eq!(wake.state(), armed(1300, 1));
    }
    assert_eq!(wake.step(WakeEvent::Ended(1)), None);
    assert_eq!(wake.state(), Wake::Spent(secs(1300)));
    assert_eq!(wake.step(WakeEvent::Ended(1)), None);
    assert_eq!(wake.state(), Wake::Spent(secs(1300)));

    let mut wake = spent();
    assert_eq!(wake.step(due_at(None, 1400)), None);
    assert_eq!(wake.state(), Wake::Idle);
    let mut wake = spent();
    assert_eq!(wake.step(due_at(Some(1600), 1400)), sleep(2, 200));
    assert_eq!(wake.state(), armed(1600, 2));
    for (due, now) in [(1300, 1400), (1350, 1400), (1400, 1400)] {
        let mut wake = spent();
        assert_eq!(wake.step(due_at(Some(due), now)), None);
        assert_eq!(wake.state(), Wake::Spent(secs(due)));
    }
}

// Each forbidden move of the wake-up. Once spent, the same due time and
// one earlier than now start no sleep. The end of an older sleep leaves
// the armed one as it was: after three changes of the due time, the ends
// of the three older sleeps, each followed by the poll's due time, start
// nothing, and only the end of the last sleep counts. The same due time
// given twice starts one sleep.
#[test]
fn no_event_makes_a_forbidden_move_of_the_wake_up() {
    let mut wake = spent();
    for (due, now) in [(1300, 1300), (1300, 1500), (1200, 1500), (1500, 1500)] {
        assert_eq!(wake.step(due_at(Some(due), now)), None, "{due} at {now}");
    }

    let mut wake = WakeUp::default();
    let mut sleeps = Vec::new();
    for due in [1300, 1400, 1500, 1600] {
        sleeps.extend(wake.step(due_at(Some(due), 1000)));
    }
    assert_eq!(sleeps.len(), 4);
    for (older, now) in [(1, 1300), (2, 1400), (3, 1500)] {
        assert_eq!(wake.step(WakeEvent::Ended(older)), None);
        assert_eq!(wake.state(), armed(1600, 4));
        assert_eq!(wake.step(due_at(Some(1600), now)), None);
    }
    wake.step(WakeEvent::Ended(4));
    assert_eq!(wake.state(), Wake::Spent(secs(1600)));

    let mut wake = WakeUp::default();
    assert_eq!(wake.step(due_at(Some(1300), 1000)), sleep(1, 300));
    assert_eq!(wake.step(due_at(Some(1300), 1001)), None);
}

thread_local! {
    /// The boot time, in seconds, of the clocks of `test_clocks`.
    static BOOT: Cell<u64> = const { Cell::new(0) };
}

/// The clocks of the test applet: both at the boot time that the test set.
fn test_clocks() -> Clocks {
    at(BOOT.with(Cell::get))
}

fn set_boot(seconds: u64) {
    BOOT.with(|boot| boot.set(seconds));
}

/// The sleeps that ended among `messages`: when each ended, after the
/// start of its task, and its number.
fn wakes(messages: &[(Duration, Message)]) -> Vec<(Duration, u64)> {
    messages
        .iter()
        .filter_map(|(after, message)| match message {
            Message::Wake(number) => Some((*after, *number)),
            _ => None,
        })
        .collect()
}

/// The end of the job among `messages`.
fn done(messages: &[(Duration, Message)]) -> Message {
    messages
        .iter()
        .find(|(_, message)| matches!(message, Message::Done(_)))
        .map(|(_, message)| message.clone())
        .expect("a job ran")
}

/// The applet over Denver at the provider without alerts, with the alerts
/// of the US provider and an interval of 5 minutes, on the clocks of the
/// test. Its first round started at 0 s; its forecast answered 503 with a
/// wait of 300 s and its alerts came at 8 s, so the wait of the forecast's
/// error ends at 308 s, when the next round is due, and a round of the
/// alerts alone is due at 300 s. The first sleep is armed for that round.
fn paused_applet() -> (Sundog, Arc<crate::testing::Scenario>) {
    let forecast = other_forecast();
    let pairs = [
        (forecast.0.as_str(), UNAVAILABLE),
        (DENVER_ALERTS.0, ONE_ALERT),
    ];
    let (mut applet, scenario) = applet_over(&pairs, None);
    applet.clocks = test_clocks;
    let wall = dated(UNAVAILABLE);
    let settings = Settings {
        refresh_minutes: 5,
        ..denver(Some(OTHER), Area::Inside, true, vec![])
    };
    let refresh = &mut applet.refresh;
    let load = refresh.settings_changed(settings, at(0));
    let now = Time::from_unix(wall);
    let round = refresh.finished(load.unwrap().run_at(now), at(0));
    let alerts = refresh.finished(round.unwrap().run_at(now), at(8));
    drive(refresh, alerts, 8, wall - 8);
    assert_eq!(refresh.failures(), 1);
    assert_eq!(refresh.due(at(8)), Some(secs(300)));
    set_boot(8);
    assert_eq!(wakes(&run_task(applet.after(None))), [(secs(292), 1)]);
    (applet, scenario)
}

// The place's alerts come from another provider than its forecast, whose
// error asked for a wait. The wake-up at 300 s asks the alerts alone and
// sets one sleep, of 8 s, for the end of the wait; once that round has
// ended, the wake-up at 308 s, with the wait over, starts the round of the
// forecast and the alerts, and sets no sleep of zero length. Each due
// time had one wake-up, and the ticks after it wake nothing.
#[test]
fn the_end_of_the_wait_gives_one_wake_up_and_no_sleep_of_zero_length() {
    let (mut applet, scenario) = paused_applet();
    let forecast = other_forecast().0;

    set_boot(300);
    let messages = run_task(applet.update(Message::Wake(1)));
    assert_eq!(scenario.urls()[2..], [DENVER_ALERTS.0]);
    assert_eq!(wakes(&messages), [(secs(8), 2)]);
    set_boot(301);
    let ended = run_task(applet.update(done(&messages)));
    assert_eq!(wakes(&ended), []);

    set_boot(308);
    let messages = run_task(applet.update(Message::Wake(2)));
    assert_eq!(scenario.urls()[3..], [forecast.as_str()]);
    assert_eq!(wakes(&messages), []);
    for second in [330, 360, 600] {
        set_boot(second);
        assert_eq!(wakes(&run_task(applet.update(Message::Tick))), []);
    }
    assert_eq!(scenario.urls().len(), 4);
}

// A round of the alerts alone starts at 300 s and still holds the cache
// when the wait of the forecast's error ends at 308 s and the round of the
// schedule comes due. The wake-up at 308 s cannot start that round, and
// no sleep of zero length follows it, nor any tick, until the job ends;
// its end then starts the round of the forecast.
#[test]
fn a_due_round_that_a_job_holds_back_sets_no_sleep_until_the_job_ends() {
    let (mut applet, scenario) = paused_applet();
    let forecast = other_forecast().0;

    set_boot(300);
    let messages = run_task(applet.update(Message::Wake(1)));
    assert_eq!(wakes(&messages), [(secs(8), 2)]);
    let held = done(&messages);

    set_boot(308);
    assert_eq!(wakes(&run_task(applet.update(Message::Wake(2)))), []);
    assert_eq!(applet.wake.state(), Wake::Spent(secs(308)));
    for second in [330, 360] {
        set_boot(second);
        assert_eq!(wakes(&run_task(applet.update(Message::Tick))), []);
    }
    assert_eq!(scenario.urls().len(), 3);

    set_boot(370);
    let messages = run_task(applet.update(held));
    assert_eq!(scenario.urls()[3..], [forecast.as_str()]);
    assert_eq!(wakes(&messages), []);
}
