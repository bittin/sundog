//! Tests of the two states of the popup, whether it is open with what one
//! opening holds, and its pressed day: each transition function through
//! its events, and the applet that keeps them.

use super::expansion_tests::{apply, open_applet};
use super::tests::{button, page_of, set_wall};
use super::*;
use crate::popup::RowDay;
use crate::time::Date;
use cosmic::Application;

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

/// The pressed day of the open popup.
fn day_of(applet: &Sundog) -> PressedDay {
    applet
        .popup
        .opening()
        .expect("the popup is open")
        .pressed_day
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
    assert_eq!(day_of(&applet), PressedDay::Day(third));
    let press = Message::Pressed(button());
    apply(&mut applet, &[press.clone(), press]);
    assert_eq!(day_of(&applet), PressedDay::NoDay);
    assert_eq!(page_of(&applet).pressed, None);
}

// The page is drawn from the pressed day as given: a day of the row marks
// its column alone and shows its hours, and a date that the row does not
// show is taken as it is, marks no column and opens no words.
#[test]
fn the_page_draws_the_pressed_day_as_given() {
    let mut applet = open_applet();
    let fourth = page_of(&applet).daily[3].date;
    applet.popup.opening_mut().unwrap().pressed_day = PressedDay::Day(fourth);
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
    applet.popup.opening_mut().unwrap().pressed_day = PressedDay::Day(outside);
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
    assert_eq!(day_of(&applet), PressedDay::NoDay);

    set_wall(now);
    apply(&mut applet, &[Message::Tick]);
    let again = page_of(&applet);
    assert!(
        again.daily.iter().any(|day| day.date == fourth),
        "the row lacks the day"
    );
    assert_eq!(again.pressed, None);
    assert_eq!(day_of(&applet), PressedDay::NoDay);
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
    assert_eq!(day_of(&applet), PressedDay::NoDay);
    assert_eq!(applet.day_scrolls, vec![NO_SCROLL]);
    apply(&mut applet, &[Message::DayPressed(fourth)]);
    assert_eq!(page_of(&applet).pressed, None);
}

/// What each way of opening asks for.
const OPENED: [PopupEffect; 3] = [
    PopupEffect::TooltipGone,
    PopupEffect::OpenSurface,
    PopupEffect::PopupOpened,
];

fn surface_of(popup: &Popup) -> Surface {
    popup.surface().expect("the popup is open")
}

/// Every event that changes nothing with no popup open.
fn events_with_no_opening(other: window::Id) -> Vec<PopupEvent> {
    vec![
        PopupEvent::SurfaceShown(other),
        PopupEvent::Escape(other),
        PopupEvent::SurfaceClosed(other),
        PopupEvent::PageChosen(Page::Settings),
        PopupEvent::LinkPressed("https://example.org".to_owned()),
        PopupEvent::Act(PageAct::SearchInput("Lead".to_owned())),
        PopupEvent::Act(PageAct::DayPressed(date(3))),
        PopupEvent::Part(PartEvent::SearchAnswered(
            1,
            "Lead".to_owned(),
            Ok(Vec::new()),
        )),
        PopupEvent::Part(PartEvent::PlacesChanged(Vec::new())),
    ]
}

// The start option opens its page with no grab once the panel window is
// shown, and no page leaves the popup closed. A press before the window is
// shown opens the forecast page with the grab, drops the start page, and
// the window shown then opens nothing. A press with the popup closed opens
// the forecast page with the grab. Each opening reads the alerts. Every
// other event, before the start or with the popup closed, changes nothing.
#[test]
fn the_popup_opens_once_from_the_start_and_from_a_press() {
    let mut popup = Popup::Starting(Some(Page::Settings));
    assert_eq!(popup.step(PopupEvent::MainWindowShown), OPENED);
    let shown = surface_of(&popup);
    assert_eq!((shown.page, shown.grab), (Page::Settings, false));

    let mut popup = Popup::Starting(None);
    assert!(popup.step(PopupEvent::MainWindowShown).is_empty());
    assert_eq!(popup, Popup::Closed);

    let mut popup = Popup::Starting(Some(Page::About));
    assert_eq!(popup.step(PopupEvent::ButtonPressed), OPENED);
    let pressed = surface_of(&popup);
    assert_eq!((pressed.page, pressed.grab), (Page::Forecast, true));
    assert!(popup.step(PopupEvent::MainWindowShown).is_empty());
    assert_eq!(surface_of(&popup), pressed);

    let mut popup = Popup::Closed;
    assert_eq!(popup.step(PopupEvent::ButtonPressed), OPENED);
    let pressed = surface_of(&popup);
    assert_eq!((pressed.page, pressed.grab), (Page::Forecast, true));

    for state in [Popup::Starting(Some(Page::About)), Popup::Closed] {
        for event in events_with_no_opening(pressed.id) {
            let mut popup = state.clone();
            assert!(popup.step(event.clone()).is_empty(), "{event:?}");
            assert_eq!(popup, state, "{event:?}");
        }
    }
}

// In an open popup: Escape closes an open source list on the settings
// page, then the note on the forecast page, and only then the popup. A
// press, a link and the compositor's close close it; a close, an Escape or
// a first showing of another surface, and the panel window shown, change
// nothing. Its own first showing logs its page.
#[test]
fn escape_closes_the_innermost_part_and_another_surface_changes_nothing() {
    let mut popup = Popup::Closed;
    popup.step(PopupEvent::ButtonPressed);
    let id = surface_of(&popup).id;
    let other = window::Id::unique();
    let kept = popup.clone();
    for event in [
        PopupEvent::Escape(other),
        PopupEvent::SurfaceClosed(other),
        PopupEvent::SurfaceShown(other),
        PopupEvent::MainWindowShown,
    ] {
        assert!(popup.step(event.clone()).is_empty(), "{event:?}");
        assert_eq!(popup, kept, "{event:?}");
    }
    assert_eq!(
        popup.step(PopupEvent::SurfaceShown(id)),
        [PopupEffect::LogShown(Page::Forecast)]
    );

    popup.step(PopupEvent::Act(PageAct::MarkPressed));
    assert!(popup.step(PopupEvent::Escape(id)).is_empty());
    assert!(!popup.opening().unwrap().note.is_open());

    popup.step(PopupEvent::PageChosen(Page::Settings));
    let entry = PlaceEntry::default();
    popup.step(PopupEvent::Act(PageAct::SourcePressed(0, entry)));
    assert_eq!(popup.opening().unwrap().settings.source_open, Some(0));
    assert!(popup.step(PopupEvent::Escape(id)).is_empty());
    assert_eq!(popup.opening().unwrap().settings.source_open, None);
    assert_eq!(
        popup.step(PopupEvent::Escape(id)),
        [PopupEffect::DestroySurface(id)]
    );
    assert_eq!(popup, Popup::Closed);

    popup.step(PopupEvent::ButtonPressed);
    let id = surface_of(&popup).id;
    let link = "https://example.org".to_owned();
    assert_eq!(
        popup.step(PopupEvent::LinkPressed(link.clone())),
        [PopupEffect::DestroySurface(id), PopupEffect::OpenLink(link)]
    );
    popup.step(PopupEvent::ButtonPressed);
    let id = surface_of(&popup).id;
    assert!(popup.step(PopupEvent::SurfaceClosed(id)).is_empty());
    assert_eq!(popup, Popup::Closed);
}

// A new opening after a close keeps nothing of the last one: not the
// pressed day, an expanded card, the line of the others, the body offset,
// a typed text, an open note, nor the page it was closed on.
#[test]
fn a_new_opening_keeps_nothing_of_the_last() {
    let mut popup = Popup::Closed;
    popup.step(PopupEvent::ButtonPressed);
    let open = popup.opening_mut().unwrap();
    open.pressed_day = PressedDay::Day(date(3));
    open.expanded_alerts.insert("alert".to_owned());
    open.all_alerts = true;
    open.body_offset = 120.0;
    open.note.press();
    open.settings.search_field = "Lead".to_owned();
    popup.step(PopupEvent::PageChosen(Page::About));
    popup.step(PopupEvent::ButtonPressed);
    popup.step(PopupEvent::ButtonPressed);
    let open = popup.opening().unwrap();
    let start = Opening {
        id: open.id,
        ..Opening::new(Page::Forecast, true)
    };
    assert_eq!(*open, start);
}

// Through the applet: with the start option waiting, a press before the
// panel window is shown opens one popup on the forecast page with the
// grab, and the window shown then opens none. A search typed with the
// popup closed is not in the field of the next opening.
#[test]
fn a_press_before_the_start_opens_one_popup_and_a_closed_popup_takes_no_text() {
    let mut applet = open_applet();
    let _ = applet.update(Message::Pressed(button()));
    applet.popup = Popup::Starting(Some(Page::Settings));
    let _ = applet.update(Message::Pressed(button()));
    let pressed = surface_of(&applet.popup);
    assert_eq!((pressed.page, pressed.grab), (Page::Forecast, true));
    let main = applet.core.main_window_id().unwrap();
    let _ = applet.update(Message::Opened(main, cosmic::iced::Size::new(40.0, 30.0)));
    assert_eq!(surface_of(&applet.popup), pressed);

    let _ = applet.update(Message::Pressed(button()));
    let _ = applet.update(Message::SearchInput("Leadville".to_owned()));
    let _ = applet.update(Message::Pressed(button()));
    assert_eq!(applet.popup.opening().unwrap().settings.search_field, "");
}
