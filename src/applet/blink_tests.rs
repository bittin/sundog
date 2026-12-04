//! Tests of the period of the alert mark's blink: the frames that the panel
//! button shows over time for each period, the timer that drives them, and
//! the list `Alert mark on the panel` that chooses the period.

use super::tests::{at, denver_applet, drawn_frame, run_task, set_wall, settings_files};
use super::*;
use crate::config::AlertMark;
use cosmic::Application;
use cosmic::iced::advanced::subscription::{Hasher, into_recipes};
use std::hash::Hasher as _;

/// The identities of the parts of a subscription.
fn identities(subscription: Subscription<Message>) -> Vec<u64> {
    into_recipes(subscription)
        .iter()
        .map(|recipe| {
            let mut hasher = Hasher::default();
            recipe.hash(&mut hasher);
            hasher.finish()
        })
        .collect()
}

/// The periods, in seconds, of the blink timers that the applet runs now.
/// Each period from 1 s to 10 s is looked for, so that a timer of a period
/// outside the setting's range shows too.
fn blink_timers(applet: &Sundog) -> Vec<i64> {
    let running = identities(applet.subscription());
    (1..=10)
        .filter(|&seconds| {
            identities(blink_timer(seconds))
                .iter()
                .all(|identity| running.contains(identity))
        })
        .collect()
}

/// The Denver applet with the Dallas Freeze Warning active and not read
/// from `start` on, with the alert mark `mark` applied as the settings
/// page applies a choice.
fn blinking_applet(mark: AlertMark, start: Time) -> Sundog {
    let (mut applet, _) = denver_applet();
    set_wall(start);
    let _ = applet.update(Message::AlertMark(mark));
    let alerts = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", start);
    applet.refresh.hold_alerts(Some(alerts), None);
    let _ = applet.update(Message::Blink);
    applet
}

/// The frame that the button shows `second` seconds after `start`, after
/// the tick of the timer that makes a new view.
fn frame_at(applet: &mut Sundog, start: Time, second: i64) -> Frame {
    set_wall(start.plus(second));
    let _ = applet.update(Message::Blink);
    drawn_frame(applet)
}

// With an unread alert, each period shows the badged frame for that many
// seconds from the moment the alert comes, then the plain frame for as
// many, then the badged one again: a blink of 2 s is badged at 0 s and
// still at 1 s, plain at 2 s and badged at 4 s; a blink of 5 s is badged at
// 0 s, plain at 5 s and badged at 10 s; a blink of 1 s is plain at 1 s and
// badged at 2 s. The one timer of the blink has the period of the setting.
// The test clock counts whole seconds, so 1 s is the last moment before
// the first change of a blink of 2 s.
#[test]
fn each_period_shows_each_frame_for_that_many_seconds() {
    let start = at("2026-11-24T20:36:49Z");
    let cases: [(u8, &[(i64, Frame)]); 3] = [
        (
            2,
            &[
                (0, Frame::Badged),
                (1, Frame::Badged),
                (2, Frame::Plain),
                (3, Frame::Plain),
                (4, Frame::Badged),
            ],
        ),
        (
            5,
            &[
                (0, Frame::Badged),
                (4, Frame::Badged),
                (5, Frame::Plain),
                (9, Frame::Plain),
                (10, Frame::Badged),
            ],
        ),
        (
            1,
            &[(0, Frame::Badged), (1, Frame::Plain), (2, Frame::Badged)],
        ),
    ];
    for (seconds, frames) in cases {
        let mut applet = blinking_applet(AlertMark::Blink(seconds), start);
        assert_eq!(blink_timers(&applet), [i64::from(seconds)], "{seconds} s");
        for &(second, frame) in frames {
            assert_eq!(
                frame_at(&mut applet, start, second),
                frame,
                "a blink of {seconds} s at {second} s"
            );
        }
    }
}

// Each period from 1 s to 5 s runs one blink timer of that period while an
// alert is unread. With the steady badge or no mark there is no blink
// timer, and once the alert is read the badge stays with no timer either,
// so that the applet is not woken with nothing to blink.
#[test]
fn the_timer_runs_at_the_period_and_only_while_the_mark_blinks() {
    let start = at("2026-11-24T20:36:49Z");
    for seconds in AlertMark::BLINK_PERIODS {
        let applet = blinking_applet(AlertMark::Blink(seconds), start);
        assert_eq!(blink_timers(&applet), [i64::from(seconds)], "{seconds} s");
    }
    for mark in [AlertMark::Steady, AlertMark::Off] {
        let mut applet = blinking_applet(mark, start);
        assert_eq!(blink_timers(&applet), Vec::<i64>::new(), "{mark:?}");
        let expected = if mark == AlertMark::Steady {
            Frame::Badged
        } else {
            Frame::Plain
        };
        for second in [0, 1, 2, 5] {
            assert_eq!(frame_at(&mut applet, start, second), expected, "{mark:?}");
        }
    }

    let mut applet = blinking_applet(AlertMark::Blink(3), start);
    let alerts = crate::provider::sample_alerts_v02("alerts/live/dallas-one.json", start);
    let _ = applet.update(Message::StatementOpened(alerts.alerts[0].id.clone()));
    assert_eq!(blink_timers(&applet), Vec::<i64>::new());
    assert_eq!(frame_at(&mut applet, start, 3), Frame::Badged);
}

// A blink of 2 s shows the plain frame at 3 s. Choosing a blink of 4 s
// then starts the cycle again: the badged frame at once, still at 7 s,
// where the old cycle would be plain, and the plain frame 4 s after the
// choice, with one timer, of 4 s.
#[test]
fn a_new_period_starts_the_blink_again_from_the_badged_frame() {
    let start = at("2026-11-24T20:36:49Z");
    let mut applet = blinking_applet(AlertMark::Blink(2), start);
    assert_eq!(frame_at(&mut applet, start, 3), Frame::Plain);

    set_wall(start.plus(3));
    let _ = applet.update(Message::AlertMark(AlertMark::Blink(4)));
    assert_eq!(drawn_frame(&applet), Frame::Badged);
    assert_eq!(blink_timers(&applet), [4]);
    assert_eq!(frame_at(&mut applet, start, 6), Frame::Badged);
    assert_eq!(frame_at(&mut applet, start, 7), Frame::Plain);
    assert_eq!(frame_at(&mut applet, start, 11), Frame::Badged);
}

// The list `Alert mark on the panel` has its seven entries in order. It
// shows `Blink every 2 s` with no file, for `Blink(2)` and for the
// `SlowBlink` of the older version, and `Steady (no blink)` for
// `Blink(0)`. Each entry, chosen with an alert unread, writes the name of
// its value to the key file, shows as chosen, and gives the frames of the
// table of marks: a blink at the period of the entry, the steady badge, or
// the plain icon.
#[test]
fn each_entry_of_the_alert_mark_list_writes_its_value_and_blinks_at_its_period() {
    let start = at("2026-11-24T20:36:49Z");
    let mut applet = blinking_applet(AlertMark::default(), start);
    let _ = applet.update(Message::Pressed(super::tests::button()));
    let _ = applet.update(Message::Show(Page::Settings));
    let files = settings_files(&applet);
    std::fs::create_dir_all(&files).unwrap();

    let shown_for = |applet: &mut Sundog, file: Option<&str>| {
        let key = files.join("alert_mark");
        match file {
            Some(text) => std::fs::write(&key, text).unwrap(),
            None => {
                let _ = std::fs::remove_file(&key);
            }
        }
        let (settings, _) = Settings::read(&files);
        let watched = Settings {
            alert_mark: settings.alert_mark,
            ..applet.refresh.settings().unwrap().clone()
        };
        let _ = applet.update(Message::Watched(watched));
        let _ = applet.update(Message::Settled(applet.last_watched));
        let choice = applet.settings_view().alert_mark;
        choice.entries[choice.shown].clone()
    };
    assert_eq!(shown_for(&mut applet, None), "Blink every 2 s");
    assert_eq!(shown_for(&mut applet, Some("Blink(2)")), "Blink every 2 s");
    assert_eq!(shown_for(&mut applet, Some("SlowBlink")), "Blink every 2 s");
    assert_eq!(
        shown_for(&mut applet, Some("Blink(0)")),
        "Steady (no blink)"
    );

    let table = [
        ("Blink every 1 s", "Blink(1)", "blink"),
        ("Blink every 2 s", "Blink(2)", "blink"),
        ("Blink every 3 s", "Blink(3)", "blink"),
        ("Blink every 4 s", "Blink(4)", "blink"),
        ("Blink every 5 s", "Blink(5)", "blink"),
        ("Steady (no blink)", "Steady", "steady"),
        ("Off", "Off", "plain"),
    ];
    let entries = applet.settings_view().alert_mark.entries;
    assert_eq!(
        entries,
        table.iter().map(|(entry, _, _)| *entry).collect::<Vec<_>>()
    );

    for (index, (entry, text, frames)) in table.into_iter().enumerate() {
        let chosen_at = start.plus(100 * (index as i64 + 1));
        set_wall(chosen_at);
        let value = page::ALERT_MARKS[index];
        run_task(applet.update(Message::AlertMark(value)));
        let written = std::fs::read_to_string(files.join("alert_mark")).unwrap();
        assert_eq!(written, text, "{entry}");
        let choice = applet.settings_view().alert_mark;
        assert_eq!(choice.entries[choice.shown], entry);
        let shown = applet.mark_frames(chosen_at).expect("an alert is active");
        assert_eq!(shown.name(), frames, "{entry}");

        let period = value.blink_seconds();
        assert_eq!(
            blink_timers(&applet),
            period.into_iter().collect::<Vec<_>>(),
            "{entry}"
        );
        if let Some(seconds) = period {
            let since = chosen_at.unix() - start.unix();
            assert_eq!(frame_at(&mut applet, start, since), Frame::Badged);
            assert_eq!(
                frame_at(&mut applet, start, since + seconds - 1),
                Frame::Badged,
                "{entry}"
            );
            assert_eq!(
                frame_at(&mut applet, start, since + seconds),
                Frame::Plain,
                "{entry}"
            );
        }
    }
}
