//! Tests of the presses on the forecast page of the open popup: that the
//! card of the current conditions and the card of the days take no press
//! and never expand, that a column of the row of the days presses its day
//! and `Back to now` lets it go, how long a pressed day lasts, and where a
//! press leaves the strip of the hours.

use super::*;

use super::tests::{button, denver_applet, page_of, set_wall};
use cosmic::Application;
use cosmic::iced::core::widget::{Id, Operation, operation};
use cosmic::iced::core::{Font, Pixels, Point, Vector, clipboard, mouse};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};

/// The room a card is laid out in: the width of the popup's content, with
/// no limit on the height.
pub(super) fn card_room() -> Size {
    Size::new(tests::CONTENT_WIDTH, 100_000.0)
}

/// The room the whole forecast page is laid out in: the popup's content at
/// half the largest height of the popup, so that the body of the Denver
/// forecast is taller than its room and scrolls.
fn page_room() -> Size {
    Size::new(
        tests::CONTENT_WIDTH,
        (POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING) / 2.0,
    )
}

/// What a walk of the widget tree finds: each text with the rectangle it is
/// drawn in, the offset of each scrollable, and the offset of the strip of
/// the hours on its own. A scrollable is given after the widgets inside
/// it, so the body of a page comes after the strip of the hours that it
/// holds.
#[derive(Default)]
struct Found {
    texts: Vec<(String, Rectangle)>,
    offsets: Vec<Vector>,
    strip: Option<Vector>,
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
        id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        if id == Some(&*forecast::HOURS_STRIP) {
            self.strip = Some(translation);
        }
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
pub(super) fn texts_at(element: Element<'_, Message>, room: Size) -> Vec<(String, Rectangle)> {
    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut ui = UserInterface::build(element, room, Cache::default(), &mut renderer);
    walk(&mut ui).texts
}

/// The texts alone, in the order of `texts_at`.
pub(super) fn words(texts: &[(String, Rectangle)]) -> Vec<&str> {
    texts.iter().map(|(text, _)| text.as_str()).collect()
}

/// The middle of the first place where `text` is drawn.
pub(super) fn middle_of(texts: &[(String, Rectangle)], text: &str) -> Point {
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
pub(super) fn drag(from: Point, to: Point) -> Vec<Event> {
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

/// `message` as `send` writes it, alone.
fn sent(message: Message) -> Vec<String> {
    vec![format!("{message:?}")]
}

/// The card of the current conditions of `shown`, as drawn.
fn conditions(shown: &ForecastView) -> Element<'static, Message> {
    forecast::conditions_card(shown.current.as_ref().unwrap())
}

/// An applet with the Denver forecast and its popup open.
pub(super) fn open_applet() -> Sundog {
    let (mut applet, _) = denver_applet();
    let _ = applet.update(Message::Pressed(button()));
    assert!(applet.popup.opening().is_some());
    applet
}

/// Sends each of `messages` to `applet`.
pub(super) fn apply(applet: &mut Sundog, messages: &[Message]) {
    for message in messages {
        let _ = applet.update(message.clone());
    }
}

/// The messages that a click in the middle of the name of the day at
/// `index` sends from the card of the days of `shown`.
fn press_on_day(shown: &ForecastView, index: usize) -> Vec<String> {
    let days = texts_at(forecast::days_card(shown), card_room());
    let at = middle_of(&days, &shown.daily[index].day);
    send(forecast::days_card(shown), card_room(), &click(at))
}

// Neither forecast card expands or has a heading button. A press on the
// condition text or the padding of the conditions card sends nothing. The
// card of the days has the heading `5 DAYS` alone, with no `Full
// forecast` or `Less`, and a press on its heading, on its padding or in
// the gap between two columns sends nothing, with no day pressed and with
// one pressed; a press on a column sends only the press of its own day.
#[test]
fn no_card_expands_and_only_a_column_of_the_days_takes_a_press() {
    crate::i18n::testing::english();
    let mut applet = open_applet();
    let shown = page_of(&applet);
    let condition = &shown.current.as_ref().unwrap().condition;
    let texts = texts_at(conditions(&shown), card_room());
    for at in [middle_of(&texts, condition), Point::new(3.0, 3.0)] {
        assert_eq!(
            send(conditions(&shown), card_room(), &click(at)),
            Vec::<String>::new()
        );
    }

    let first = shown.daily[1].date;
    apply(&mut applet, &[Message::DayPressed(first)]);
    let pressed = page_of(&applet);
    assert_eq!(pressed.pressed, Some(first));
    for page in [&shown, &pressed] {
        let days = texts_at(forecast::days_card(page), card_room());
        let shown_words = words(&days);
        assert_eq!(shown_words.first(), Some(&"5 DAYS"), "{shown_words:?}");
        for label in [popup::FULL_FORECAST, popup::LESS, popup::BACK_TO_NOW] {
            assert!(!shown_words.contains(&label), "{shown_words:?}");
        }
        let left = middle_of(&days, &page.daily[0].day);
        let right = middle_of(&days, &page.daily[1].day);
        let gap = Point::new((left.x + right.x) / 2.0, left.y);
        for at in [middle_of(&days, "5 DAYS"), Point::new(3.0, 3.0), gap] {
            assert_eq!(
                send(forecast::days_card(page), card_room(), &click(at)),
                Vec::<String>::new(),
                "{at:?}"
            );
        }
        for (index, day) in page.daily.iter().enumerate() {
            assert_eq!(
                press_on_day(page, index),
                sent(Message::DayPressed(day.date))
            );
        }
    }
}

// A press on the third column presses its day: its column alone is
// marked, the hours card shows the day under its date with `Back to now`.
// A second press on that column lets it go, and so does a press on `Back
// to now`, each back to `Next 24 hours` with no mark. A press on the first
// column and then on the second leaves the second pressed, not none.
#[test]
fn a_press_on_a_day_presses_it_and_a_second_press_or_back_to_now_lets_it_go() {
    crate::i18n::testing::english();
    let mut applet = open_applet();
    let shown = page_of(&applet);
    let third = shown.daily[2].date;
    let marks = |page: &ForecastView| page.daily.iter().map(|d| d.marked).collect::<Vec<_>>();
    let hours_words = |page: &ForecastView| {
        let texts = texts_at(forecast::hours_card(page), card_room());
        words(&texts)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let none = |page: &ForecastView| {
        assert_eq!(page.pressed, None);
        assert_eq!(marks(page), [false; 5]);
        let words = hours_words(page);
        assert_eq!(words[0], popup::HOURS_TITLE.to_uppercase());
        assert!(!words.contains(&popup::BACK_TO_NOW.to_owned()), "{words:?}");
    };
    none(&shown);

    for message in press_on_day(&shown, 2) {
        assert_eq!(message, format!("{:?}", Message::DayPressed(third)));
    }
    apply(&mut applet, &[Message::DayPressed(third)]);
    let pressed = page_of(&applet);
    assert_eq!(pressed.pressed, Some(third));
    assert_eq!(marks(&pressed), [false, false, true, false, false]);
    let words = hours_words(&pressed);
    assert_eq!(words[0], pressed.hours_title.to_uppercase());
    assert_eq!(words[1], popup::BACK_TO_NOW);

    assert_eq!(press_on_day(&pressed, 2), sent(Message::DayPressed(third)));
    apply(&mut applet, &[Message::DayPressed(third)]);
    none(&page_of(&applet));

    apply(&mut applet, &[Message::DayPressed(third)]);
    let pressed = page_of(&applet);
    let texts = texts_at(forecast::hours_card(&pressed), card_room());
    let on_back = click(middle_of(&texts, popup::BACK_TO_NOW));
    assert_eq!(
        send(forecast::hours_card(&pressed), card_room(), &on_back),
        sent(Message::BackToNow)
    );
    apply(&mut applet, &[Message::BackToNow]);
    none(&page_of(&applet));

    let (first, second) = (shown.daily[0].date, shown.daily[1].date);
    apply(
        &mut applet,
        &[Message::DayPressed(first), Message::DayPressed(second)],
    );
    let moved = page_of(&applet);
    assert_eq!(moved.pressed, Some(second));
    assert_eq!(marks(&moved), [false, true, false, false, false]);
}

/// Each quad that `element`, laid out in `room` and drawn in `theme`,
/// fills with a plain colour: its rectangle, its colour and its border.
fn quads_at(
    element: Element<'_, Message>,
    room: Size,
    theme: &cosmic::Theme,
) -> Vec<(Rectangle, Color, cosmic::iced::Border)> {
    use cosmic::iced::core::{Background, renderer};

    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut ui = UserInterface::build(element, room, Cache::default(), &mut renderer);
    let style = renderer::Style {
        icon_color: Color::BLACK,
        text_color: Color::BLACK,
        scale_factor: 1.0,
    };
    ui.draw(&mut renderer, theme, &style, mouse::Cursor::Unavailable);
    renderer
        .layers()
        .iter()
        .flat_map(|layer| layer.quads.iter())
        .filter_map(|(quad, background)| match background {
            Background::Color(colour) => Some((quad.bounds, *colour, quad.border)),
            Background::Gradient(_) => None,
        })
        .collect()
}

// The card of the days, drawn with libcosmic's dark and light themes:
// with no day pressed, nothing in it has the accent border of a pressed
// day. With the third day pressed, exactly one quad has it, with the
// style of a pressed day, and that quad lies under the third day's name
// and under no other day's name.
#[test]
fn only_the_column_of_the_pressed_day_is_drawn_marked() {
    let mut applet = open_applet();
    let shown = page_of(&applet);
    apply(&mut applet, &[Message::DayPressed(shown.daily[2].date)]);
    let pressed = page_of(&applet);
    for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
        let accent = forecast::accent(&theme);
        let marked = |page: &ForecastView| {
            quads_at(forecast::days_card(page), card_room(), &theme)
                .into_iter()
                .filter(|(_, _, border)| border.color == accent)
                .collect::<Vec<_>>()
        };
        assert_eq!(marked(&shown), []);

        let marks = marked(&pressed);
        assert_eq!(marks.len(), 1, "{marks:?}");
        let (bounds, colour, border) = marks[0];
        let style = forecast::pressed_day_style(&theme, true);
        assert_eq!(
            style.background,
            Some(cosmic::iced::Background::Color(colour))
        );
        assert_eq!(border, style.border);
        let texts = texts_at(forecast::days_card(&pressed), card_room());
        for (index, day) in pressed.daily.iter().enumerate() {
            let under = bounds.contains(middle_of(&texts, &day.day));
            assert_eq!(under, index == 2, "{}: {bounds:?}", day.day);
        }
    }
}

// The third day pressed stays pressed through the 30 s tick, the next
// round's forecast, a change of the unit, and a visit to the settings and
// the About page and back. After the popup closes and opens again no day
// is pressed, also when a press reached the applet while it was closed.
// The first day pressed, a tick just past the place's midnight, when that
// day has become today and left the row, lets it go for good: the applet
// keeps no date that the row no longer shows. Restore of the settings
// leaves no place, and so no row, and the day pressed before it goes with
// the row.
#[test]
fn a_pressed_day_lasts_while_the_popup_is_open_and_the_row_shows_it() {
    let mut applet = open_applet();
    let third = page_of(&applet).daily[2].date;
    apply(&mut applet, &[Message::DayPressed(third)]);
    let kept = |applet: &Sundog| page_of(applet).pressed == Some(third);
    assert!(kept(&applet));

    let now = crate::provider::sample_model().now;
    set_wall(now.plus(30));
    apply(&mut applet, &[Message::Tick]);
    assert!(kept(&applet), "the tick let the day go");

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
    assert!(kept(&applet), "the new forecast let the day go");

    let celsius = Settings {
        unit: crate::config::UnitSetting::Celsius,
        ..crate::refresh::tests::denver_settings()
    };
    apply(&mut applet, &[Message::Settings(celsius)]);
    assert!(kept(&applet), "the change of unit let the day go");
    assert!(page_of(&applet).hourly[0].temperature.ends_with('°'));

    apply(
        &mut applet,
        &[
            Message::Show(Page::Settings),
            Message::Show(Page::Forecast),
            Message::Show(Page::About),
            Message::Show(Page::Forecast),
        ],
    );
    assert!(kept(&applet), "a change of page let the day go");

    apply(&mut applet, &[Message::Pressed(button())]);
    assert_eq!(applet.popup, Popup::Closed);
    apply(&mut applet, &[Message::DayPressed(third)]);
    apply(&mut applet, &[Message::Pressed(button())]);
    assert_eq!(page_of(&applet).pressed, None);

    let first = page_of(&applet).daily[0].date;
    apply(&mut applet, &[Message::DayPressed(first)]);
    assert_eq!(page_of(&applet).pressed, Some(first));
    // The tick comes 30 s after midnight in the forecast's own zone, the
    // first moment at which the pressed day is today.
    let model = crate::provider::sample_model();
    let zone = popup::place_zone(model.time_zone.as_deref(), None);
    assert_ne!(zone, jiff::tz::TimeZone::UTC, "the model has no zone");
    let midnight = jiff::civil::date(
        i16::try_from(first.year).unwrap(),
        i8::try_from(first.month).unwrap(),
        i8::try_from(first.day).unwrap(),
    )
    .to_zoned_datetime(zone)
    .unwrap()
    .timestamp()
    .as_second();
    set_wall(crate::time::Time::from_unix(midnight).plus(30));
    apply(&mut applet, &[Message::Tick]);
    let today = page_of(&applet);
    assert_ne!(today.daily[0].date, first, "the day is still in the row");
    assert_eq!(today.pressed, None);
    assert_eq!(
        applet.popup.opening().unwrap().pressed_day,
        PressedDay::NoDay
    );
    assert!(!today.hours_back);

    let second = today.daily[1].date;
    apply(&mut applet, &[Message::DayPressed(second)]);
    assert_eq!(page_of(&applet).pressed, Some(second));
    apply(
        &mut applet,
        &[
            Message::Show(Page::Settings),
            Message::RestoreAsked,
            Message::Restore,
            Message::Show(Page::Forecast),
        ],
    );
    let restored = page_of(&applet);
    assert!(restored.daily.is_empty(), "Restore kept a place");
    assert_eq!(restored.pressed, None);
    assert_eq!(
        applet.popup.opening().unwrap().pressed_day,
        PressedDay::NoDay
    );
}

/// Runs the widget operations that `task` asks for, such as a scroll, on
/// the widget tree that `ui` holds, and gives how many there were.
fn operate(
    task: Task<Message>,
    ui: &mut UserInterface<'_, Message, cosmic::Theme, cosmic::Renderer>,
) -> usize {
    use cosmic::iced::futures::StreamExt;

    let Some(stream) = cosmic::iced::runtime::task::into_stream(task) else {
        return 0;
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let actions: Vec<_> = runtime.block_on(stream.collect());
    let renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut count = 0;
    for action in actions {
        if let cosmic::iced::runtime::Action::Widget(mut operation) = action {
            ui.operate(&renderer, operation.as_mut());
            count += 1;
        }
    }
    count
}

/// The offsets of the strip of the hours and of the body of the page that
/// `ui` holds; the body is the outermost scrollable, which the walk gives
/// last.
fn offsets(
    ui: &mut UserInterface<'_, Message, cosmic::Theme, cosmic::Renderer>,
) -> (Vector, Vector) {
    let found = walk(ui);
    let body = *found
        .offsets
        .last()
        .expect("the page has a body that scrolls");
    (
        found.strip.expect("the page has the strip of the hours"),
        body,
    )
}

// The body of the page scrolled down part of the way. A press on the
// third day scrolls the strip of the hours so that the day's column of
// 6 AM is at its left end. The strip moved
// by hand then stays where it was through the 30 s tick, which asks for
// no scroll. A press on the fourth day scrolls the strip to that day's
// 6 AM again; `Back to now` and a second press on the pressed day each
// put it back at its left end. Where a press leaves the body is tested
// with the body's own scroll.
#[test]
fn a_press_on_a_day_scrolls_the_strip_of_the_hours() {
    let mut applet = open_applet();
    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let page = forecast::tests::forecast_page(page_of(&applet));
    let mut ui = UserInterface::build(page, page_room(), Cache::default(), &mut renderer);
    let inside = Point::new(tests::CONTENT_WIDTH / 2.0, 120.0);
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
    let (strip, body) = offsets(&mut ui);
    assert!(body.y > 0.0, "the body did not scroll: {body:?}");
    assert_eq!(strip, Vector::ZERO);

    let column = forecast::hour_column_width(&page_of(&applet)) + forecast::HOUR_GAP;
    let mut step = |applet: &mut Sundog, message: Message, ui| {
        let task = applet.update(message);
        let cache = UserInterface::into_cache(ui);
        let page = forecast::tests::forecast_page(page_of(applet));
        let mut ui = UserInterface::build(page, page_room(), cache, &mut renderer);
        let scrolls = operate(task, &mut ui);
        let (strip, _) = offsets(&mut ui);
        (ui, strip, scrolls)
    };

    let shown = page_of(&applet);
    let (third, fourth) = (shown.daily[2].date, shown.daily[3].date);
    let (mut ui, strip, _) = step(&mut applet, Message::DayPressed(third), ui);
    let open_at = page_of(&applet).hours_open_at;
    assert!(open_at > 0);
    // The strip stands at a whole pixel, and a measured column need not.
    let expected = open_at as f32 * column;
    assert!((strip.x - expected).abs() <= 0.5, "{strip:?} {expected}");

    let renderer_of_hand = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut by_hand = operation::scrollable::scroll_to(
        forecast::HOURS_STRIP.clone(),
        operation::scrollable::AbsoluteOffset {
            x: Some(100.0),
            y: None,
        },
    );
    ui.operate(&renderer_of_hand, &mut by_hand);
    set_wall(crate::provider::sample_model().now.plus(30));
    let (ui, strip, scrolls) = step(&mut applet, Message::Tick, ui);
    assert_eq!(scrolls, 0);
    assert_eq!(strip.x, 100.0);
    assert_eq!(page_of(&applet).pressed, Some(third));

    let (ui, strip, _) = step(&mut applet, Message::DayPressed(fourth), ui);
    let expected = page_of(&applet).hours_open_at as f32 * column;
    assert!((strip.x - expected).abs() <= 0.5, "{strip:?} {expected}");
    assert_ne!(strip.x, 100.0);
    let (ui, strip, _) = step(&mut applet, Message::BackToNow, ui);
    assert_eq!(strip, Vector::ZERO);
    let (ui, _, _) = step(&mut applet, Message::DayPressed(fourth), ui);
    let (_, strip, _) = step(&mut applet, Message::DayPressed(fourth), ui);
    assert_eq!(strip, Vector::ZERO);
    assert_eq!(page_of(&applet).pressed, None);
}
