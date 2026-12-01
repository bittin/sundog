//! Tests of the presses on the two forecast cards of the open popup: where
//! a press expands or collapses a card, what the heading lines say in each
//! state, how long an expansion lasts, that a press or a drag in the strip
//! of the hours leaves its card expanded, and that an expansion keeps the
//! scroll position of the body.

use super::*;

use super::tests::{button, denver_applet, page_of, run_task, set_wall};
use cosmic::Application;
use cosmic::iced::core::widget::{Id, Operation, operation};
use cosmic::iced::core::{Font, Pixels, Point, Vector, clipboard, mouse};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};

/// The room a card is laid out in: the width of the popup's content, with
/// no limit on the height.
fn card_room() -> Size {
    Size::new(tests::CONTENT_WIDTH, 100_000.0)
}

/// The room the whole forecast page is laid out in: the popup's content at
/// the largest height of the popup.
fn page_room() -> Size {
    Size::new(tests::CONTENT_WIDTH, POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING)
}

/// What a walk of the widget tree finds: each text with the rectangle it is
/// drawn in, and the offset of each scrollable. A scrollable is given after
/// the widgets inside it, so the body of a page comes after the strip of
/// the hours that it holds.
#[derive(Default)]
struct Found {
    texts: Vec<(String, Rectangle)>,
    offsets: Vec<Vector>,
}

impl Operation for Found {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        self.texts.push((text.to_owned(), bounds));
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        self.offsets.push(translation);
    }
}

/// Walks the widget tree that `ui` holds.
fn walk(ui: &mut UserInterface<'_, Message, cosmic::Theme, cosmic::Renderer>) -> Found {
    let renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut found = Found::default();
    ui.operate(&renderer, &mut found);
    found
}

/// Each text of `element` laid out in `room`, with the rectangle that it is
/// drawn in, in the order of the widget tree.
fn texts_at(element: Element<'_, Message>, room: Size) -> Vec<(String, Rectangle)> {
    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut ui = UserInterface::build(element, room, Cache::default(), &mut renderer);
    walk(&mut ui).texts
}

/// The texts alone, in the order of `texts_at`.
fn words(texts: &[(String, Rectangle)]) -> Vec<&str> {
    texts.iter().map(|(text, _)| text.as_str()).collect()
}

/// The middle of the first place where `text` is drawn.
fn middle_of(texts: &[(String, Rectangle)], text: &str) -> Point {
    texts
        .iter()
        .find(|(drawn, _)| drawn == text)
        .unwrap_or_else(|| panic!("{text:?} is not drawn: {:?}", words(texts)))
        .1
        .center()
}

/// The mouse events of a left click at `point`.
pub(super) fn click(point: Point) -> Vec<Event> {
    vec![
        Event::Mouse(mouse::Event::CursorMoved { position: point }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]
}

/// The mouse events of a drag with the left button from `from` to `to`.
fn drag(from: Point, to: Point) -> Vec<Event> {
    vec![
        Event::Mouse(mouse::Event::CursorMoved { position: from }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0),
        }),
        Event::Mouse(mouse::Event::CursorMoved { position: to }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]
}

/// The messages that `events` send from `element` laid out in `room`, one
/// event at a time with the cursor where the last move left it, as the
/// event loop would hand them to `update`.
pub(super) fn send(element: Element<'_, Message>, room: Size, events: &[Event]) -> Vec<String> {
    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut ui = UserInterface::build(element, room, Cache::default(), &mut renderer);
    let mut cursor = mouse::Cursor::Unavailable;
    let mut messages = Vec::new();
    for event in events {
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            cursor = mouse::Cursor::Available(*position);
        }
        let _ = ui.update(
            std::slice::from_ref(event),
            cursor,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
    }
    messages
        .into_iter()
        .map(|message| format!("{message:?}"))
        .collect()
}

/// The message of a press on `card`, as `send` writes it.
fn press_of(card: popup::ForecastCard) -> Vec<String> {
    vec![format!("{:?}", Message::Expand(card))]
}

/// The card of the current conditions of `shown`, as drawn.
fn conditions(shown: &ForecastView) -> Element<'static, Message> {
    forecast::conditions_card(shown.current.as_ref().unwrap(), shown)
}

/// An applet with the Denver forecast and its popup open.
fn open_applet() -> Sundog {
    let (mut applet, _) = denver_applet();
    let _ = applet.update(Message::Pressed(button()));
    assert!(applet.popup.is_some());
    applet
}

/// Sends each of `messages` to `applet`.
fn apply(applet: &mut Sundog, messages: &[Message]) {
    for message in messages {
        let _ = applet.update(message.clone());
    }
}

// A press anywhere on the collapsed card of the current conditions, on its
// condition text or on its padding, expands it; the expanded card then has
// the heading line `NEXT 24 HOURS` with `Less`, and a press on `Less` or a
// second press on the card collapses it. The card of the days says `Full
// forecast` when collapsed and `Less` when expanded, and a press on its row
// or on either button changes it. The two cards expand each on its own, and
// both can be expanded at once.
#[test]
fn a_press_on_each_card_expands_it_and_a_second_press_or_less_collapses_it() {
    use popup::ForecastCard::{Conditions, Days};

    let mut applet = open_applet();
    let shown = page_of(&applet);
    assert!(!shown.current_expanded && !shown.daily_expanded);
    let texts = texts_at(conditions(&shown), card_room());
    assert!(
        !words(&texts).contains(&"NEXT 24 HOURS"),
        "{:?}",
        words(&texts)
    );
    assert!(!words(&texts).contains(&popup::LESS));
    let condition = &shown.current.as_ref().unwrap().condition;
    let on_condition = click(middle_of(&texts, condition));
    assert_eq!(
        send(conditions(&shown), card_room(), &on_condition),
        press_of(Conditions)
    );
    let on_padding = click(Point::new(3.0, 3.0));
    assert_eq!(
        send(conditions(&shown), card_room(), &on_padding),
        press_of(Conditions)
    );

    apply(&mut applet, &[Message::Expand(Conditions)]);
    let expanded = page_of(&applet);
    assert!(expanded.current_expanded && !expanded.daily_expanded);
    let texts = texts_at(conditions(&expanded), card_room());
    assert!(
        words(&texts).contains(&"NEXT 24 HOURS"),
        "{:?}",
        words(&texts)
    );
    let on_less = click(middle_of(&texts, popup::LESS));
    assert_eq!(
        send(conditions(&expanded), card_room(), &on_less),
        press_of(Conditions)
    );
    let on_condition = click(middle_of(&texts, condition));
    assert_eq!(
        send(conditions(&expanded), card_room(), &on_condition),
        press_of(Conditions)
    );

    let days = texts_at(forecast::days_card(&expanded), card_room());
    assert!(words(&days).contains(&"5 DAYS"), "{:?}", words(&days));
    assert!(words(&days).contains(&popup::FULL_FORECAST));
    assert!(!words(&days).contains(&popup::LESS));
    for text in [popup::FULL_FORECAST, expanded.daily[0].day.as_str()] {
        let press = click(middle_of(&days, text));
        assert_eq!(
            send(forecast::days_card(&expanded), card_room(), &press),
            press_of(Days),
            "{text}"
        );
    }

    apply(&mut applet, &[Message::Expand(Days)]);
    let both = page_of(&applet);
    assert!(both.current_expanded && both.daily_expanded);
    let days = texts_at(forecast::days_card(&both), card_room());
    assert!(words(&days).contains(&popup::LESS));
    assert!(!words(&days).contains(&popup::FULL_FORECAST));
    assert!(words(&days).contains(&both.daily_texts[0].day.as_str()));
    let on_less = click(middle_of(&days, popup::LESS));
    assert_eq!(
        send(forecast::days_card(&both), card_room(), &on_less),
        press_of(Days)
    );

    apply(&mut applet, &[Message::Expand(Conditions)]);
    let days_only = page_of(&applet);
    assert!(!days_only.current_expanded && days_only.daily_expanded);
    apply(&mut applet, &[Message::Expand(Days)]);
    let neither = page_of(&applet);
    assert!(!neither.current_expanded && !neither.daily_expanded);
}

// Both cards expanded stay expanded through the 30 s tick, through the
// next round's forecast and through a visit to the settings and the About
// page and back; after the popup closes and opens again both start
// collapsed. A press that reaches the applet while the popup is closed
// expands nothing.
#[test]
fn an_expansion_lasts_while_the_popup_is_open_and_is_gone_at_the_next_opening() {
    use popup::ForecastCard::{Conditions, Days};

    let mut applet = open_applet();
    apply(
        &mut applet,
        &[Message::Expand(Conditions), Message::Expand(Days)],
    );
    let both = |applet: &Sundog| {
        let shown = page_of(applet);
        shown.current_expanded && shown.daily_expanded
    };
    assert!(both(&applet));

    let now = crate::provider::sample_model().now;
    set_wall(now.plus(30));
    apply(&mut applet, &[Message::Tick]);
    assert!(both(&applet), "the tick collapsed a card");

    let read = Clocks::read();
    let hour = Duration::from_secs(3600);
    let due = Clocks {
        boot: read.boot + hour,
        monotonic: read.monotonic + hour,
    };
    let next = applet
        .refresh
        .poll(due)
        .expect("a round is due an hour later");
    apply(
        &mut applet,
        &[Message::Done(Box::new(next.run_at(now.plus(60))))],
    );
    assert!(both(&applet), "the new forecast collapsed a card");

    apply(
        &mut applet,
        &[
            Message::Show(Page::Settings),
            Message::Show(Page::Forecast),
            Message::Show(Page::About),
            Message::Show(Page::Forecast),
        ],
    );
    assert!(both(&applet), "a change of page collapsed a card");

    apply(&mut applet, &[Message::Pressed(button())]);
    assert_eq!(applet.popup, None);
    apply(&mut applet, &[Message::Expand(Conditions)]);
    apply(&mut applet, &[Message::Pressed(button())]);
    let reopened = page_of(&applet);
    assert!(!reopened.current_expanded && !reopened.daily_expanded);
}

// In the expanded card of the current conditions, a press on a column of
// the strip, a drag along the strip, and a drag that starts in the strip
// and ends on the card's large temperature send nothing, so the card stays
// expanded while its hours are scrolled. The strip is narrower than its
// columns, which scroll sideways.
#[test]
fn a_press_and_a_drag_inside_the_strip_leave_the_card_expanded() {
    let mut applet = open_applet();
    apply(
        &mut applet,
        &[Message::Expand(popup::ForecastCard::Conditions)],
    );
    let shown = page_of(&applet);
    let texts = texts_at(conditions(&shown), card_room());
    let column = middle_of(&texts, &shown.hourly[1].time);
    let hero = middle_of(&texts, &shown.current.as_ref().unwrap().temperature);
    let along = Point::new(column.x + 150.0, column.y);
    for events in [click(column), drag(along, column), drag(column, hero)] {
        assert_eq!(
            send(conditions(&shown), card_room(), &events),
            Vec::<String>::new()
        );
    }
    let hours = shown.hourly.len() as f32;
    let row = hours * forecast::HOUR_COLUMN + (hours - 1.0) * forecast::HOUR_GAP;
    assert!(
        row > tests::CONTENT_WIDTH,
        "the columns fit without a scroll"
    );
}

/// The offset of the body of the page that `ui` holds: the outermost
/// scrollable, which the walk gives last.
fn body_offset(ui: &mut UserInterface<'_, Message, cosmic::Theme, cosmic::Renderer>) -> Vector {
    *walk(ui)
        .offsets
        .last()
        .expect("the page has a body that scrolls")
}

// With the days expanded the body is taller than the popup. Scrolled down
// part of the way, the body keeps its offset when a press then expands the
// card of the current conditions: the press asks for no scroll, and the
// page drawn after it has the same offset as before.
#[test]
fn an_expansion_leaves_the_scroll_offset_as_it_was() {
    let mut applet = open_applet();
    apply(&mut applet, &[Message::Expand(popup::ForecastCard::Days)]);
    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let page = forecast::tests::forecast_page(page_of(&applet));
    let mut ui = UserInterface::build(page, page_room(), Cache::default(), &mut renderer);
    let inside = Point::new(tests::CONTENT_WIDTH / 2.0, 200.0);
    let wheel = [
        Event::Mouse(mouse::Event::CursorMoved { position: inside }),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -120.0 },
        }),
    ];
    let mut messages = Vec::new();
    let _ = ui.update(
        &wheel,
        mouse::Cursor::Available(inside),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let scrolled = body_offset(&mut ui);
    assert!(scrolled.y > 0.0, "the body did not scroll: {scrolled:?}");

    let task = applet.update(Message::Expand(popup::ForecastCard::Conditions));
    assert!(run_task(task).is_empty(), "the press asked for more");
    assert!(page_of(&applet).current_expanded);
    let cache = ui.into_cache();
    let page = forecast::tests::forecast_page(page_of(&applet));
    let mut ui = UserInterface::build(page, page_room(), cache, &mut renderer);
    assert_eq!(body_offset(&mut ui), scrolled);
}
