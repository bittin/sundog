//! Tests of the transition functions of the note under the mark of a place
//! that gets no alerts, driven through every pair of a state and an event.

use super::*;

use MarkNote::{ByBoth, ByFocus, ByPress, Closed};
use NoteEvent::{Escape, FocusSeen, MarkGone, PlaceChanged, Pressed, PressedOutside};

/// Every state of the note.
const NOTES: [MarkNote; 6] = [
    Closed { focused: false },
    Closed { focused: true },
    ByPress { focused: false },
    ByPress { focused: true },
    ByFocus,
    ByBoth,
];

/// Every event of the note.
const NOTE_EVENTS: [NoteEvent; 7] = [
    Pressed,
    FocusSeen(true),
    FocusSeen(false),
    PressedOutside,
    Escape,
    PlaceChanged,
    MarkGone,
];

const CLOSED_NO: MarkNote = Closed { focused: false };
const CLOSED_YES: MarkNote = Closed { focused: true };
const PRESS_NO: MarkNote = ByPress { focused: false };
const PRESS_YES: MarkNote = ByPress { focused: true };

/// The note after each event from each state, in the order of `NOTE_EVENTS`.
fn note_table() -> Vec<(MarkNote, [MarkNote; 7])> {
    vec![
        (
            CLOSED_NO,
            [
                PRESS_NO, ByFocus, CLOSED_NO, CLOSED_NO, CLOSED_NO, CLOSED_NO, CLOSED_NO,
            ],
        ),
        (
            CLOSED_YES,
            [
                PRESS_YES, CLOSED_YES, CLOSED_NO, CLOSED_YES, CLOSED_YES, CLOSED_YES, CLOSED_NO,
            ],
        ),
        (
            PRESS_NO,
            [
                CLOSED_NO, ByBoth, PRESS_NO, CLOSED_NO, CLOSED_NO, CLOSED_NO, CLOSED_NO,
            ],
        ),
        (
            PRESS_YES,
            [
                CLOSED_YES, PRESS_YES, CLOSED_NO, CLOSED_YES, CLOSED_YES, CLOSED_YES, CLOSED_NO,
            ],
        ),
        (
            ByFocus,
            [
                ByBoth, ByFocus, CLOSED_NO, CLOSED_YES, CLOSED_YES, CLOSED_YES, CLOSED_NO,
            ],
        ),
        (
            ByBoth,
            [
                CLOSED_YES, ByBoth, CLOSED_NO, CLOSED_YES, CLOSED_YES, CLOSED_YES, CLOSED_NO,
            ],
        ),
    ]
}

// Each state of the note meets each event once, and goes to the state of
// the table: a press opens a closed note and closes one that a press
// opened, while the first press after the focus keeps it open; the focus
// that comes to the mark opens a note only when the mark had no focus;
// the loss of the focus closes a note whose mark had it and leaves one
// that a click without the focus opened; a press outside, Escape and a
// change of place close the note and keep the focus as it was; a mark
// that is gone leaves the note closed with no focus. The note is shown in
// every state but a closed one.
#[test]
fn each_event_moves_the_note_as_its_table_says() {
    let table = note_table();
    assert_eq!(
        table.iter().map(|(from, _)| *from).collect::<Vec<_>>(),
        NOTES
    );
    for (from, nexts) in table {
        for (event, next) in NOTE_EVENTS.into_iter().zip(nexts) {
            let got = from.step(event);
            assert_eq!(got, next, "{from:?} {event:?}");
            assert_eq!(
                got.is_open(),
                !matches!(next, Closed { .. }),
                "{from:?} {event:?}"
            );
        }
    }
    assert_eq!(MarkNote::START, CLOSED_NO);
    assert!(!MarkNote::START.is_open());
    for note in NOTES {
        let focused = matches!(note, CLOSED_YES | PRESS_YES | ByFocus | ByBoth);
        assert_eq!(note.focused(), focused, "{note:?}");
    }
}

// The moves the note must never make, one case each. The focus seen again
// on a mark that had it changes nothing, so a closed note stays closed. A
// second press, a press outside, Escape and a change of place keep the
// focus of a mark that had it, so that the next look opens nothing. The
// first press after the focus keeps the note open. A press closes a note
// that a press opened, and opens a closed one. The loss of the focus
// closes the note. A change of place closes a shown note and opens no
// closed one. A mark that is gone closes the note and keeps no focus.
// Escape closes a shown note and keeps the focus. The loss of a focus that
// a click never brought leaves the note open.
#[test]
fn the_note_makes_none_of_the_moves_it_must_never_make() {
    let shown = [PRESS_NO, PRESS_YES, ByFocus, ByBoth];
    let with_focus = [CLOSED_YES, PRESS_YES, ByFocus, ByBoth];

    for note in with_focus {
        assert_eq!(note.step(FocusSeen(true)), note, "{note:?}");
    }
    for (note, event) in [
        (ByBoth, Pressed),
        (ByFocus, PressedOutside),
        (ByBoth, PressedOutside),
        (ByFocus, Escape),
        (ByBoth, Escape),
        (ByFocus, PlaceChanged),
        (ByBoth, PlaceChanged),
    ] {
        let next = note.step(event);
        assert_eq!(next, CLOSED_YES, "{note:?} {event:?}");
        assert_eq!(next.step(FocusSeen(true)), CLOSED_YES, "{note:?} {event:?}");
    }
    assert_eq!(ByFocus.step(Pressed), ByBoth);
    for (note, next) in [
        (PRESS_NO, CLOSED_NO),
        (PRESS_YES, CLOSED_YES),
        (ByBoth, CLOSED_YES),
        (CLOSED_NO, PRESS_NO),
        (CLOSED_YES, PRESS_YES),
    ] {
        assert_eq!(note.step(Pressed), next, "{note:?}");
    }
    for note in with_focus {
        assert_eq!(note.step(FocusSeen(false)), CLOSED_NO, "{note:?}");
    }
    for note in shown {
        let next = note.step(PlaceChanged);
        assert_eq!(
            next,
            Closed {
                focused: note.focused()
            },
            "{note:?}"
        );
    }
    for note in [CLOSED_NO, CLOSED_YES] {
        assert_eq!(note.step(PlaceChanged), note, "{note:?}");
    }
    for note in NOTES {
        assert_eq!(note.step(MarkGone), CLOSED_NO, "{note:?}");
    }
    for note in shown {
        let next = note.step(Escape);
        assert_eq!(
            next,
            Closed {
                focused: note.focused()
            },
            "{note:?}"
        );
    }
    assert_eq!(PRESS_NO.step(FocusSeen(false)), PRESS_NO);
}
