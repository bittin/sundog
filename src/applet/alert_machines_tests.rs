//! Tests of the transition functions of the note under the mark of a place
//! that gets no alerts, driven through every pair of a state and an event,
//! and of the alert cards of an opening, driven through each of their
//! moves with one to four active alerts.

use super::*;

use MarkNote::{ByBoth, ByFocus, ByPress, Closed};
use NoteEvent::{Escape, FocusSeen, MarkGone, PlaceChanged, Pressed, PressedOutside};
use popup::CardState::{Collapsed, Expanded, Hidden};
use popup::{AlertCards, CardBlock, CardState, CardsEvent};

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

/// The IDs of up to four active alerts, in the order of their cards.
const IDS: [&str; 4] = ["a", "b", "c", "d"];

/// The alert cards with this block and these cards, by ID and in order.
fn cards_of(block: CardBlock, cards: &[(&str, CardState)]) -> AlertCards {
    AlertCards {
        block,
        cards: cards
            .iter()
            .map(|&(id, state)| (id.to_owned(), state))
            .collect(),
    }
}

/// The list computed with these IDs, in order.
fn listed(ids: &[&str]) -> CardsEvent {
    CardsEvent::ListComputed(ids.iter().map(|&id| id.to_owned()).collect())
}

fn press(id: &str) -> CardsEvent {
    CardsEvent::CardPressed(id.to_owned())
}

fn hide(id: &str) -> CardsEvent {
    CardsEvent::HidePressed(id.to_owned())
}

// With one, two, three and four active alerts, the list computed at the
// open shows the first two cards collapsed and hides the others. A press
// on a shown collapsed card expands it and opens its statement; a second
// press or `Hide full statement` collapses it and opens nothing. A press
// or a hide on a hidden card, on a collapsed card (the hide) or on an ID
// with no card changes nothing. The line shows every hidden card
// collapsed, keeps an expanded one, opens nothing, and a second press on
// it changes nothing; with every card shown each card still opens and
// closes.
#[test]
fn each_press_on_the_alert_cards_gives_its_next_state_and_effect() {
    use CardBlock::{AllShown, Stands};
    for n in 1..=4 {
        let ids = &IDS[..n];
        let shown: Vec<(&str, CardState)> = ids
            .iter()
            .enumerate()
            .map(|(index, &id)| (id, if index < 2 { Collapsed } else { Hidden }))
            .collect();
        let opened = AlertCards::START.step(listed(ids));
        assert_eq!(opened, (cards_of(Stands, &shown), None), "{n}");
        let opened = opened.0;
        let unchanged = (opened.clone(), None);
        for (index, &id) in ids.iter().enumerate() {
            if index < 2 {
                let mut cards = shown.clone();
                cards[index].1 = Expanded;
                let expanded = opened.step(press(id));
                let want = (cards_of(Stands, &cards), Some(id.to_owned()));
                assert_eq!(expanded, want, "{n} {id}");
                assert_eq!(expanded.0.step(press(id)), unchanged, "{n} {id}");
                assert_eq!(expanded.0.step(hide(id)), unchanged, "{n} {id}");
            } else {
                assert_eq!(opened.step(press(id)), unchanged, "{n} {id}");
            }
            assert_eq!(opened.step(hide(id)), unchanged, "{n} {id}");
        }
        assert_eq!(opened.step(press("e")), unchanged, "{n}");
        assert_eq!(opened.step(hide("e")), unchanged, "{n}");

        let first_open = opened.step(press("a")).0;
        let mut all: Vec<(&str, CardState)> = ids.iter().map(|&id| (id, Collapsed)).collect();
        all[0].1 = Expanded;
        let line = first_open.step(CardsEvent::LinePressed);
        assert_eq!(line, (cards_of(AllShown, &all), None), "{n}");
        let line = line.0;
        assert_eq!(
            line.step(CardsEvent::LinePressed),
            (line.clone(), None),
            "{n}"
        );
        for (index, &id) in ids.iter().enumerate() {
            let mut cards = all.clone();
            let flipped = if index == 0 { Collapsed } else { Expanded };
            cards[index].1 = flipped;
            let opened = (flipped == Expanded).then(|| id.to_owned());
            let next = line.step(press(id));
            assert_eq!(next, (cards_of(AllShown, &cards), opened), "{n} {id}");
            if index == 0 {
                assert_eq!(line.step(hide(id)), next, "{n} {id}");
            }
        }
    }
}

// Each list computed gives a card to each of its IDs and no other, in its
// order. With the line not pressed, a card at the first two positions keeps
// its state when it was shown and is collapsed when it was hidden or is
// new, and every card after them is hidden, an expanded one among them,
// which then forgets it. With the line pressed, every card is shown, keeps
// its state or is new and collapsed, with any count, also none, and the
// line stays pressed. An ID that a list leaves out is forgotten, and its
// card comes back collapsed.
#[test]
fn each_list_computed_gives_the_cards_of_its_ids() {
    use CardBlock::{AllShown, Stands};
    let stands = cards_of(
        Stands,
        &[
            ("a", Expanded),
            ("b", Collapsed),
            ("c", Hidden),
            ("d", Hidden),
        ],
    );
    for (ids, want) in [
        (
            vec!["c", "a", "b", "e"],
            vec![
                ("c", Collapsed),
                ("a", Expanded),
                ("b", Hidden),
                ("e", Hidden),
            ],
        ),
        (vec!["b"], vec![("b", Collapsed)]),
        (vec!["d", "a"], vec![("d", Collapsed), ("a", Expanded)]),
        (
            vec!["b", "c", "a"],
            vec![("b", Collapsed), ("c", Collapsed), ("a", Hidden)],
        ),
        (vec![], vec![]),
    ] {
        let next = stands.step(listed(&ids));
        assert_eq!(next, (cards_of(Stands, &want), None), "{ids:?}");
    }
    let hidden_once = stands.step(listed(&["b", "c", "a"])).0;
    assert_eq!(
        hidden_once.step(listed(&["a", "b"])).0.state("a"),
        Some(Collapsed)
    );

    let all = cards_of(
        AllShown,
        &[
            ("a", Expanded),
            ("b", Collapsed),
            ("c", Collapsed),
            ("d", Expanded),
        ],
    );
    for (ids, want) in [
        (
            vec!["d", "e", "a"],
            vec![("d", Expanded), ("e", Collapsed), ("a", Expanded)],
        ),
        (vec!["a"], vec![("a", Expanded)]),
        (
            vec!["d", "c", "b", "a"],
            vec![
                ("d", Expanded),
                ("c", Collapsed),
                ("b", Collapsed),
                ("a", Expanded),
            ],
        ),
        (vec![], vec![]),
    ] {
        let next = all.step(listed(&ids));
        assert_eq!(next, (cards_of(AllShown, &want), None), "{ids:?}");
    }
    let none = all.step(listed(&[])).0;
    let back = none.step(listed(&IDS)).0;
    assert_eq!(back, cards_of(AllShown, &IDS.map(|id| (id, Collapsed))));
    let without = all.step(listed(&["a", "b", "c"])).0;
    assert_eq!(without.state("d"), None);
    assert_eq!(without.step(listed(&IDS)).0.state("d"), Some(Collapsed));
}

// The moves the alert cards must never make. A card that an earlier list
// expanded and a new list moved behind the line, by a new order or by a
// new alert ahead of it, shows collapsed after a press on the line. A
// press and a hide on a hidden card or on an ID with no card change
// nothing and open nothing. A list with the same IDs, or with a new one
// after them, keeps every shown card as it was and the line pressed. An
// ID that a list leaves out comes back collapsed. A new opening has the
// line not pressed and no card, and its first list expands none. Then,
// from every state that up to four events reach: no card hidden by its
// position, no hidden or new card expanded, no statement opened but by the
// press that expands a collapsed card, no list that brings back the line,
// and no list that keeps a card of an ID it does not hold.
#[test]
fn the_alert_cards_make_none_of_the_moves_they_must_never_make() {
    use CardBlock::{AllShown, Stands};
    for later in [&["a", "b", "c", "d"][..], &["e", "a", "c", "b"]] {
        let expanded = AlertCards::START
            .step(listed(&["a", "c", "b", "d"]))
            .0
            .step(press("c"))
            .0;
        assert_eq!(expanded.state("c"), Some(Expanded));
        let moved = expanded.step(listed(later)).0;
        assert_eq!(moved.state("c"), Some(Hidden), "{later:?}");
        let (shown, opened) = moved.step(CardsEvent::LinePressed);
        assert_eq!(
            (shown.state("c"), opened),
            (Some(Collapsed), None),
            "{later:?}"
        );
    }

    let opened = AlertCards::START.step(listed(&IDS)).0;
    for event in [press("c"), hide("c"), press("e"), hide("e")] {
        assert_eq!(
            opened.step(event.clone()),
            (opened.clone(), None),
            "{event:?}"
        );
    }

    let all = cards_of(
        AllShown,
        &[("a", Expanded), ("b", Collapsed), ("c", Expanded)],
    );
    assert_eq!(all.step(listed(&["a", "b", "c"])), (all.clone(), None));
    let mut longer = all.cards.clone();
    longer.push(("d".to_owned(), Collapsed));
    let longer = AlertCards {
        block: AllShown,
        cards: longer,
    };
    assert_eq!(all.step(listed(&IDS)), (longer, None));
    let stands = cards_of(Stands, &[("a", Expanded), ("b", Collapsed)]);
    let added = cards_of(Stands, &[("a", Expanded), ("b", Collapsed), ("c", Hidden)]);
    assert_eq!(stands.step(listed(&["a", "b", "c"])), (added, None));

    let gone = all.step(listed(&["b", "c"])).0;
    assert_eq!(
        gone.step(listed(&["a", "b", "c"])).0.state("a"),
        Some(Collapsed)
    );

    assert_eq!(AlertCards::START, cards_of(Stands, &[]));
    let first = AlertCards::START.step(listed(&IDS)).0;
    assert!(first.cards.iter().all(|(_, state)| *state != Expanded));

    let lists: [&[&str]; 5] = [
        &["a", "b", "c", "d"],
        &["c", "a", "b", "d"],
        &["b", "c"],
        &[],
        &["d", "c", "b", "a"],
    ];
    let mut events = vec![press("a"), press("c"), press("e"), hide("a"), hide("c")];
    events.push(CardsEvent::LinePressed);
    events.extend(lists.iter().map(|ids| listed(ids)));
    let mut states = vec![AlertCards::START];
    for _ in 0..4 {
        let mut next_states = Vec::new();
        for state in &states {
            for event in &events {
                let next = state.step(event.clone());
                assert_never_moves(state, event, &next);
                next_states.push(next.0);
            }
        }
        next_states.dedup();
        states = next_states;
    }
}

/// Fails when the step from `state` by `event` to `next` makes a move that
/// the alert cards must never make.
fn assert_never_moves(state: &AlertCards, event: &CardsEvent, next: &(AlertCards, Option<String>)) {
    let (cards, opened) = next;
    let at = format!("{state:?} {event:?}");
    for (index, (id, card)) in cards.cards.iter().enumerate() {
        let behind = cards.block == CardBlock::Stands && index >= popup::CARDS_BEFORE_MORE;
        assert_eq!(*card == Hidden, behind, "{at}");
        if *card == Expanded {
            let before = state.state(id);
            assert!(matches!(before, Some(Collapsed | Expanded)), "{at}");
        }
    }
    let expands = match event {
        CardsEvent::CardPressed(id) => {
            state.state(id) == Some(Collapsed) && cards.state(id) == Some(Expanded)
        }
        _ => false,
    };
    let pressed = match event {
        CardsEvent::CardPressed(id) => Some(id.clone()),
        _ => None,
    };
    assert_eq!(*opened, pressed.filter(|_| expands), "{at}");
    if state.block == CardBlock::AllShown {
        assert_eq!(cards.block, CardBlock::AllShown, "{at}");
    }
    if let CardsEvent::ListComputed(ids) = event {
        let held: Vec<&String> = cards.cards.iter().map(|(id, _)| id).collect();
        assert_eq!(held, ids.iter().collect::<Vec<_>>(), "{at}");
    }
}
