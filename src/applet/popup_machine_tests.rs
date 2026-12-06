//! Tests of the pressed day of the popup: its transition function through
//! each event, and the applet that keeps it.

use super::expansion_tests::{apply, open_applet};
use super::tests::{button, page_of, set_wall};
use super::*;
use crate::popup::RowDay;
use crate::time::Date;

const NO_SCROLL: DayScrolls = DayScrolls {
    strip: None,
    body: None,
};

const TO_LEFT_END: DayScrolls = DayScrolls {
    strip: Some(StripScroll::ToLeftEnd),
    body: None,
};

const RETURN_TO_DAY: DayScrolls = DayScrolls {
    strip: Some(StripScroll::ToDay),
    body: Some(BodyScroll::ToKeptOffset),
};

const RETURN_WITH_NO_DAY: DayScrolls = DayScrolls {
    strip: None,
    body: Some(BodyScroll::ToKeptOffset),
};

/// The scrolls of a press that presses a day: the strip to that day, and
/// the body to its text when the day has words.
fn to_day(has_text: bool) -> DayScrolls {
    DayScrolls {
        strip: Some(StripScroll::ToDay),
        body: has_text.then_some(BodyScroll::TextIntoView),
    }
}

fn date(day: u32) -> Date {
    Date {
        year: 2026,
        month: 11,
        day,
    }
}

/// A row of five days from 24 November: the 24th, 26th and 28th have
/// words, the 25th and 27th none.
fn five_days() -> Vec<RowDay> {
    (24..29)
        .map(|day| RowDay {
            date: date(day),
            has_text: day % 2 == 0,
        })
        .collect()
}

/// Every state, with no day, a day of the row with and without words, and
/// a day that the row does not show.
fn every_state() -> [PressedDay; 4] {
    [
        PressedDay::NoDay,
        PressedDay::Day(date(24)),
        PressedDay::Day(date(25)),
        PressedDay::Day(date(30)),
    ]
}

// Each event, from each state that it can meet, with the row of five days
// and with the empty row of a page with no forecast, gives the next state
// and the scrolls that the table of the pressed day sets for it.
#[test]
fn each_event_gives_the_next_pressed_day_and_its_scrolls() {
    use DayEvent::{BackToNow, ColumnPressed as Press, PageReturned, RowComputed};
    use PressedDay::{Day, NoDay};
    let row = five_days();
    let empty: Vec<RowDay> = Vec::new();
    // Two days with words, two without, and one that the row lacks.
    let (words, plain, words2, plain2, gone) = (date(24), date(25), date(26), date(27), date(30));
    let cases: Vec<(PressedDay, DayEvent, &[RowDay], PressedDay, DayScrolls)> = vec![
        (NoDay, Press(words), &row, Day(words), to_day(true)),
        (NoDay, Press(plain), &row, Day(plain), to_day(false)),
        (Day(words), Press(words), &row, NoDay, TO_LEFT_END),
        (Day(plain), Press(plain), &row, NoDay, TO_LEFT_END),
        (Day(plain), Press(words2), &row, Day(words2), to_day(true)),
        (Day(words), Press(plain2), &row, Day(plain2), to_day(false)),
        (NoDay, Press(gone), &row, NoDay, NO_SCROLL),
        (Day(words), Press(gone), &row, Day(words), NO_SCROLL),
        (Day(gone), Press(gone), &row, Day(gone), NO_SCROLL),
        (NoDay, Press(words), &empty, NoDay, NO_SCROLL),
        (Day(words), BackToNow, &row, NoDay, TO_LEFT_END),
        (Day(words), BackToNow, &empty, NoDay, TO_LEFT_END),
        (NoDay, BackToNow, &row, NoDay, NO_SCROLL),
        (Day(plain), RowComputed, &row, Day(plain), NO_SCROLL),
        (Day(words), RowComputed, &row, Day(words), NO_SCROLL),
        (Day(gone), RowComputed, &row, NoDay, TO_LEFT_END),
        (Day(words), RowComputed, &empty, NoDay, TO_LEFT_END),
        (NoDay, RowComputed, &row, NoDay, NO_SCROLL),
        (NoDay, RowComputed, &empty, NoDay, NO_SCROLL),
        (Day(words), PageReturned, &row, Day(words), RETURN_TO_DAY),
        (Day(plain), PageReturned, &row, Day(plain), RETURN_TO_DAY),
        (NoDay, PageReturned, &row, NoDay, RETURN_WITH_NO_DAY),
    ];
    for (state, event, row, next, scrolls) in cases {
        assert_eq!(
            state.step(event, row),
            (next, scrolls),
            "{state:?} at {event:?} with {} days",
            row.len()
        );
    }
}

// A computation whose row no longer shows the pressed day drops it, and a
// later row that shows the date again finds no day pressed: the day does
// not come back.
#[test]
fn a_day_dropped_by_a_computation_does_not_come_back() {
    let row = five_days();
    let without: Vec<RowDay> = row[1..].to_vec();
    let (dropped, _) = PressedDay::Day(date(24)).step(DayEvent::RowComputed, &without);
    assert_eq!(dropped, PressedDay::NoDay);
    let (again, scrolls) = dropped.step(DayEvent::RowComputed, &row);
    assert_eq!((again, scrolls), (PressedDay::NoDay, NO_SCROLL));
}

// A press on a date that the row does not show changes nothing and scrolls
// nothing, from no day, from a pressed day of the row, and from a pressed
// day that is that very date.
#[test]
fn a_press_on_a_date_outside_the_row_changes_nothing() {
    let row = five_days();
    for state in every_state() {
        assert_eq!(
            state.step(DayEvent::ColumnPressed(date(30)), &row),
            (state, NO_SCROLL),
            "{state:?}"
        );
    }
}

// A computation never presses a day: from no day it gives no day, and from
// a pressed day it gives that day or none, whatever the row.
#[test]
fn a_computation_never_presses_a_day() {
    let row = five_days();
    let rows: [&[RowDay]; 3] = [&row, &row[1..], &[]];
    for state in every_state() {
        for row in rows {
            let (next, _) = state.step(DayEvent::RowComputed, row);
            assert!(
                next == PressedDay::NoDay || next == state,
                "{state:?} gave {next:?} with {} days",
                row.len()
            );
        }
    }
}

// A computation that keeps the state, whether a pressed day or none, moves
// neither the strip nor the body; the body moves at no computation.
#[test]
fn a_computation_that_keeps_the_day_scrolls_nothing() {
    let row = five_days();
    for state in every_state() {
        let (next, scrolls) = state.step(DayEvent::RowComputed, &row);
        if next == state {
            assert_eq!(scrolls, NO_SCROLL, "{state:?}");
        }
        assert_eq!(scrolls.body, None, "{state:?}");
    }
}

// A press on a day with no words, a second press on the pressed day, and
// `Back to now` leave the body where the user has it.
#[test]
fn only_a_press_that_opens_words_moves_the_body() {
    let row = five_days();
    let cases = [
        (PressedDay::NoDay, DayEvent::ColumnPressed(date(25))),
        (PressedDay::Day(date(24)), DayEvent::ColumnPressed(date(24))),
        (PressedDay::Day(date(24)), DayEvent::ColumnPressed(date(27))),
        (PressedDay::Day(date(24)), DayEvent::BackToNow),
        (PressedDay::NoDay, DayEvent::BackToNow),
    ];
    for (state, event) in cases {
        let (_, scrolls) = state.step(event, &row);
        assert_eq!(scrolls.body, None, "{state:?} at {event:?}");
    }
}

// The return of the forecast page keeps the state, puts the strip of a
// pressed day back at that day, and puts the body back at its offset, with
// or without a pressed day; with the empty row too, since the return reads
// no row.
#[test]
fn the_return_of_the_page_keeps_the_day_and_puts_back_the_strip_and_the_body() {
    let row = five_days();
    for state in every_state() {
        for row in [&row[..], &[]] {
            let (next, scrolls) = state.step(DayEvent::PageReturned, row);
            assert_eq!(next, state);
            assert_eq!(scrolls.body, Some(BodyScroll::ToKeptOffset), "{state:?}");
            let strip = (state != PressedDay::NoDay).then_some(StripScroll::ToDay);
            assert_eq!(scrolls.strip, strip, "{state:?}");
        }
    }
}

// The popup opens with no day pressed, also after a close with a day
// pressed.
#[test]
fn each_opening_starts_with_no_day_pressed() {
    assert_eq!(PressedDay::default(), PressedDay::NoDay);
    let mut applet = open_applet();
    let third = page_of(&applet).daily[2].date;
    apply(&mut applet, &[Message::DayPressed(third)]);
    assert_eq!(applet.pressed_day, PressedDay::Day(third));
    let press = Message::Pressed(button());
    apply(&mut applet, &[press.clone(), press]);
    assert_eq!(applet.pressed_day, PressedDay::NoDay);
    assert_eq!(page_of(&applet).pressed, None);
}

// The page is drawn from the pressed day as given: a day of the row marks
// its column alone and shows its hours, and a date that the row does not
// show is taken as it is, marks no column and opens no words.
#[test]
fn the_page_draws_the_pressed_day_as_given() {
    let mut applet = open_applet();
    let fourth = page_of(&applet).daily[3].date;
    applet.pressed_day = PressedDay::Day(fourth);
    let page = applet.forecast_view();
    let marked: Vec<Date> = page
        .daily
        .iter()
        .filter(|day| day.marked)
        .map(|day| day.date)
        .collect();
    assert_eq!(marked, vec![fourth]);
    assert!(page.hours_back);
    assert_eq!(page.hours_open_at, 6);
    assert_eq!(page.hourly[6].time, "6 AM");

    let outside = Date {
        year: 2030,
        month: 1,
        day: 1,
    };
    applet.pressed_day = PressedDay::Day(outside);
    let page = applet.forecast_view();
    assert_eq!(page.pressed, Some(outside));
    assert!(page.daily.iter().all(|day| !day.marked));
    assert_eq!(page.daily_text, None);
}

// With the fourth day pressed, the clock moves on until that day is today
// and leaves the row, then back until the row shows it again: no day is
// pressed then, since a day that the row dropped does not come back.
#[test]
fn a_day_that_left_the_row_is_not_pressed_when_the_row_shows_it_again() {
    let mut applet = open_applet();
    let fourth = page_of(&applet).daily[3].date;
    apply(&mut applet, &[Message::DayPressed(fourth)]);
    assert_eq!(page_of(&applet).pressed, Some(fourth));

    let now = crate::provider::sample_model().now;
    set_wall(now.plus(4 * 86_400));
    apply(&mut applet, &[Message::Tick]);
    let later = page_of(&applet);
    assert!(
        later.daily.iter().all(|day| day.date != fourth),
        "the row still shows the day"
    );
    assert_eq!(later.pressed, None);
    assert_eq!(applet.pressed_day, PressedDay::NoDay);

    set_wall(now);
    apply(&mut applet, &[Message::Tick]);
    let again = page_of(&applet);
    assert!(
        again.daily.iter().any(|day| day.date == fourth),
        "the row lacks the day"
    );
    assert_eq!(again.pressed, None);
    assert_eq!(applet.pressed_day, PressedDay::NoDay);
}

// With no day pressed and a page computed whose row lacks the fourth day,
// a press on that day's column, sent from the page drawn before, presses
// nothing and asks for no scroll of the strip or the body.
#[test]
fn a_press_on_a_column_that_the_last_page_lacks_presses_nothing() {
    let mut applet = open_applet();
    let fourth = page_of(&applet).daily[3].date;
    let now = crate::provider::sample_model().now;
    set_wall(now.plus(4 * 86_400));
    apply(&mut applet, &[Message::Tick]);
    assert!(page_of(&applet).daily.iter().all(|day| day.date != fourth));

    let _ = applet.handle(Message::DayPressed(fourth));
    assert_eq!(applet.pressed_day, PressedDay::NoDay);
    assert_eq!(applet.day_scrolls, vec![NO_SCROLL]);
    apply(&mut applet, &[Message::DayPressed(fourth)]);
    assert_eq!(page_of(&applet).pressed, None);
}
