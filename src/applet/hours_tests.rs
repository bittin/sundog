//! Tests of the forecast page as it is drawn with the card of the hours:
//! that the body holds the conditions, the hours and the days in that
//! order, that the hours are drawn in their own card and nowhere else, that
//! the first hour of a new day is marked in the accent colour with a line
//! at its left edge, that the strip's scroll bar has a row of its own under
//! the hours, and that the popup's largest height lets the page with
//! no alert fit while a page with an alert card stops there and scrolls.

use super::expansion_tests::{card_room, click, drag, middle_of, send, texts_at, words};
use super::font_tests::{FAMILIES, assert_close, in_family};
use super::forecast::SCROLLBAR_GAP;
use super::forecast::{
    BodyPart, CHANCE_COLOUR, DAY_MARK_LINE, HOUR_COLUMN, HOUR_GAP, body_line, body_parts,
    conditions_card, hour_column, hour_column_width, hours_card,
};
use super::tests::{
    CONTENT_WIDTH, colours_in, denver_page, layout_in, layout_under, page_with_alerts,
};
use super::*;
use crate::applet::alerts::tests::texts_in;
use crate::popup::{ForecastView, HourView};
use crate::time::Time;
use cosmic::iced::core::{Background, Point};
use cosmic::iced::font::Weight;

/// The forecast page of one expected forecast file of version 0.2, such as
/// `london-fahrenheit`, from the model, the moment, the place and the last
/// failed round that the file names. Only the Fahrenheit files with the
/// 12-hour clock are read here.
fn page_of_case(case: &str) -> ForecastView {
    let file = crate::testing::v02::expected(&format!("expected/forecast/{case}.json"));
    let input = &file["input"];
    assert_eq!(input["unit"], "fahrenheit", "{case}");
    assert_eq!(input["clock"], "12", "{case}");
    let model = match input["model"].as_str().unwrap() {
        "denver/model.json" => crate::provider::sample_model(),
        "om/london/model.json" => {
            crate::provider::sample_model_with_own_words("om/london/forecast")
        }
        other => panic!("no model for {other}"),
    };
    let error = match input["last_error"]["kind"].as_str() {
        None => None,
        Some("network") => Some(crate::provider::ProviderError::Network),
        Some(other) => panic!("no error for {other}"),
    };
    let now: jiff::Timestamp = input["now"].as_str().unwrap().parse().unwrap();
    let zone = popup::place_zone(model.time_zone.as_deref(), None);
    popup::forecast_view(&popup::Inputs {
        model: Some(&model),
        now: Time::from_unix(now.as_second()),
        unit: Unit::Fahrenheit,
        refresh_minutes: input["refresh_minutes"].as_u64().unwrap() as u32,
        place_name: input["place_name"].as_str(),
        place: input["place"].as_str(),
        error: error.as_ref(),
        zone: &zone,
        alerts: None,
        alert_error: None,
        cards: &popup::AlertCards::START,
        clock: popup::Clock::Twelve,
        decimal_mark: popup::DecimalMark::Point,
        coordinates: None,
        expansions: popup::Expansions::default(),
        alert_source: &popup::NO_ALERT_SOURCE,
        forecast_provider: None,
    })
}

/// The texts of a drawn element, in the order of the widget tree. The
/// words of a tooltip that does not show are in the tree too, but the
/// layout never reaches them, so they take no room at all, while even an
/// empty text that is laid out takes the height of its line; those are
/// left out.
fn drawn(element: Element<'static, Message>) -> Vec<String> {
    texts_in(element, CONTENT_WIDTH)
        .into_iter()
        .filter(|text| text.needs != Size::ZERO)
        .map(|text| text.content)
        .collect()
}

/// The first column of `shown` that starts a new day.
fn marked_column(shown: &ForecastView) -> &HourView {
    shown
        .hourly
        .iter()
        .find(|hour| hour.day_start)
        .expect("the next 24 hours cross a midnight")
}

/// The rectangles that `element`, laid out at most `width` wide, fills
/// with the accent colour of `theme`.
fn accent_fills(
    element: Element<'_, Message>,
    width: f32,
    theme: &cosmic::Theme,
) -> Vec<Rectangle> {
    use cosmic::iced::core::widget::Tree;
    use cosmic::iced::core::{Font, Pixels, layout::Layout, layout::Limits, mouse, renderer};

    let mut element = element;
    let mut tree = Tree::new(element.as_widget());
    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let limits = Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits);
    let style = renderer::Style {
        icon_color: on_background(theme),
        text_color: on_background(theme),
        scale_factor: 1.0,
    };
    element.as_widget().draw(
        &tree,
        &mut renderer,
        theme,
        &style,
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &Rectangle::with_size(node.size()),
    );
    let accent = Background::Color(theme.cosmic().accent_color().into());
    let mut out = Vec::new();
    for layer in renderer.layers() {
        for (quad, background) in &layer.quads {
            if *background == accent {
                out.push(quad.bounds);
            }
        }
    }
    out
}

// The forecast page of the recorded Denver forecast, of London from the
// second forecast provider, and of Denver with five alerts has a body of
// the conditions
// card, then the hours card, then the card of the days, after the alerts
// when there are some; the page drawn says so too: the condition comes
// before the title `NEXT 24 HOURS`, which comes before every hour and
// before `5 DAYS`. A page with no forecast has no card of the hours.
#[test]
fn the_body_has_the_conditions_then_the_hours_then_the_days() {
    use BodyPart::{Alerts, Conditions, Days, Hours, Message as Note};

    let model = crate::provider::sample_model();
    let cases = [
        ("denver", denver_page()),
        ("london", page_of_case("london-fahrenheit")),
        ("alerts", page_with_alerts(Some(&model))),
    ];
    for (name, shown) in cases {
        let parts = body_parts(&shown);
        let alerts = usize::from(shown.alerts.shown);
        assert_eq!(parts[..alerts], [Alerts][..alerts], "{name}");
        assert_eq!(parts[alerts..], [Conditions, Hours, Days], "{name}");

        let texts = drawn(forecast::tests::forecast_page(shown.clone()));
        let at = |text: &str| texts.iter().position(|t| t == text);
        let condition = at(&shown.current.as_ref().unwrap().condition);
        let hours = at("NEXT 24 HOURS");
        let days = at("5 DAYS");
        assert!(condition.is_some() && hours.is_some(), "{name}: {texts:?}");
        assert!(condition < hours && hours < days, "{name}: {texts:?}");
        let first_hour = at(&shown.hourly[1].time);
        assert!(hours < first_hour && first_hour < days, "{name}: {texts:?}");
    }
    assert_eq!(
        body_line(&page_with_alerts(Some(&model))),
        "Alerts (5 active), conditions, hours, days"
    );
    assert_eq!(body_parts(&page_with_alerts(None)), [Alerts, Note]);
}

// Each hour is drawn once on the page, in the card of the hours, and
// never in the card of the current conditions: that card draws its hero
// row, tiles and source line alone, with no heading line, and a press
// anywhere on it sends nothing.
#[test]
fn the_hours_are_drawn_in_their_own_card_and_not_in_the_conditions() {
    for shown in [denver_page(), page_of_case("london-fahrenheit")] {
        let current = shown.current.clone().unwrap();
        let card = drawn(conditions_card(&current));
        let hours = drawn(hours_card(&shown));
        let page = drawn(forecast::tests::forecast_page(shown.clone()));
        // A weekday that marks a new day can also name a column of the
        // days, so only the times on the clock are counted on the page.
        for hour in shown.hourly[1..].iter().filter(|hour| !hour.day_start) {
            assert!(!card.contains(&hour.time), "{}: {card:?}", hour.time);
            assert!(hours.contains(&hour.time), "{}: {hours:?}", hour.time);
            let times = page.iter().filter(|text| **text == hour.time).count();
            assert_eq!(times, 1, "{}: {page:?}", hour.time);
        }
        assert!(!card.contains(&"NEXT 24 HOURS".to_owned()), "{card:?}");
        assert!(!card.contains(&popup::LESS.to_owned()), "{card:?}");

        let texts = texts_at(conditions_card(&current), card_room());
        for at in [middle_of(&texts, &current.condition), Point::new(3.0, 3.0)] {
            let sent = send(conditions_card(&current), card_room(), &click(at));
            assert_eq!(sent, Vec::<String>::new());
        }
    }
}

// The card of the hours of the Denver forecast has the heading line with
// the title of the view state in capitals and no button, then one column
// for each hour with its time, temperature and chance, in time order, the
// chance an empty text for an hour that has none. The columns are wider
// than the card, so the strip scrolls sideways. A press on a column sends
// that column's hour and nothing else, while a drag along the strip and a
// drag out of it send nothing.
// With no hour left the card holds the title and the note in place of the
// columns.
#[test]
fn the_hours_card_has_its_title_and_a_column_for_each_hour() {
    let shown = denver_page();
    let texts = drawn(hours_card(&shown));
    assert_eq!(texts[0], shown.hours_title.to_uppercase());
    assert_eq!(texts[0], "NEXT 24 HOURS");
    let mut expected = Vec::new();
    for hour in &shown.hourly {
        expected.push(hour.time.clone());
        expected.push(hour.temperature.clone());
        expected.push(hour.precipitation.clone().unwrap_or_default());
    }
    assert_eq!(texts[1..], expected);

    let hours = shown.hourly.len() as f32;
    let row = hours * HOUR_COLUMN + (hours - 1.0) * HOUR_GAP;
    assert!(row > CONTENT_WIDTH, "the columns fit without a scroll");
    let placed = texts_at(hours_card(&shown), card_room());
    let column = middle_of(&placed, &shown.hourly[1].time);
    let along = Point::new(column.x + 150.0, column.y);
    let below = Point::new(column.x, column.y + 400.0);
    assert_eq!(
        send(hours_card(&shown), card_room(), &click(column)),
        [format!("{:?}", Message::HourPressed(shown.hourly[1].start))]
    );
    for events in [drag(along, column), drag(column, below)] {
        assert_eq!(
            send(hours_card(&shown), card_room(), &events),
            Vec::<String>::new()
        );
    }
    let words_of_card = words(&placed);
    assert!(!words_of_card.contains(&popup::LESS), "{words_of_card:?}");

    let mut none_left = shown.clone();
    none_left.hourly.clear();
    none_left.hourly_note = Some(popup::NO_HOURLY);
    assert_eq!(
        drawn(hours_card(&none_left)),
        ["NEXT 24 HOURS", popup::NO_HOURLY]
    );
}

// In the dark and the light theme, the column of the first hour of a new
// day in the Denver forecast draws its weekday and its temperature in the
// accent colour, the weekday bold, and a line of 1 px in the accent colour
// down its whole left edge, inside the width that every column of the
// strip has, measured from the texts a column can show; a
// chance in such a column keeps its blue. A column that is not marked,
// such as `Now`, has its texts in the text colour of the card it stands
// on, though its button's class would paint them in the accent colour, its
// time at the regular weight, and no line.
#[test]
fn the_first_hour_of_a_day_is_marked_in_the_accent_colour() {
    let shown = denver_page();
    let marked = HourView {
        precipitation: Some("40%".to_owned()),
        ..marked_column(&shown).clone()
    };
    let plain = shown.hourly[0].clone();
    assert!(!plain.day_start);
    assert_eq!(plain.time, popup::NOW);

    let width = hour_column_width(&shown);
    assert!(width >= HOUR_COLUMN, "{width}");
    for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
        let accent: Color = theme.cosmic().accent_color().into();
        let text = crate::applet::on_card(&theme);
        assert_ne!(accent, text);

        let (texts, _) = colours_in(hour_column(&marked), width, &theme);
        let expected = [
            (marked.time.clone(), accent),
            (marked.temperature.clone(), accent),
            ("40%".to_owned(), CHANCE_COLOUR),
        ];
        assert_eq!(texts, expected);
        let node = layout_in(hour_column(&marked), width);
        assert_eq!(node.bounds().width, width);
        let lines = accent_fills(hour_column(&marked), width, &theme);
        let edge = Rectangle {
            x: 0.0,
            y: 0.0,
            width: DAY_MARK_LINE,
            height: node.bounds().height,
        };
        assert_eq!(lines, [edge]);
        assert_eq!(DAY_MARK_LINE, 1.0);

        let (texts, _) = colours_in(hour_column(&plain), width, &theme);
        assert_eq!(texts[0], (plain.time.clone(), text));
        assert_eq!(texts[1], (plain.temperature.clone(), text));
        assert!(accent_fills(hour_column(&plain), width, &theme).is_empty());
        assert_eq!(layout_in(hour_column(&plain), width).bounds().width, width);
    }

    let weight = |hour: &HourView| texts_in(hour_column(hour), 1000.0)[0].font.weight;
    assert_eq!(weight(&marked), Weight::Bold);
    assert_eq!(weight(&plain), Weight::Normal);
}

// The strip of the hours as the card lays it out at the width of the
// popup's content: the scrollable's node, the columns inside it, and the
// whole card's height.
fn strip_layout(shown: &ForecastView) -> (Size, Size, f32) {
    let card = layout_in(hours_card(shown), CONTENT_WIDTH);
    let column = &card.children()[0];
    let strip = &column.children()[1];
    let columns = &strip.children()[0];
    (strip.size(), columns.size(), card.size().height)
}

// The 24 hours of the recorded Denver forecast are wider than the card, so
// the strip scrolls and its bar takes a row of its own under the columns:
// the scrollable is 111 px tall, the columns 99 px, and the 12 px between
// are the gap of 4 px and the bar's 8 px, so the bar never covers the
// chance line at the bottom of the columns. The card is then 172 px tall.
// The last hours of a forecast that fit the card, as many as its columns
// of the measured width leave room for, have no bar and take no room for
// one: the scrollable is as tall as its columns and the card is 12 px
// shorter.
#[test]
fn the_strip_scroll_bar_has_a_row_of_its_own_under_the_hours() {
    let shown = page_of_case("denver-fahrenheit");
    assert!(shown.hourly.len() >= 24, "{}", shown.hourly.len());
    let (strip, columns, card) = strip_layout(&shown);
    assert!(columns.width > CONTENT_WIDTH, "{columns:?}");
    assert_eq!(columns.height, 99.0);
    assert_eq!(strip.height, 111.0);
    assert_eq!(strip.height - columns.height, forecast::SCROLLBAR_GAP + 8.0);
    assert_eq!(card, 172.0);

    let mut short = shown.clone();
    let room = CONTENT_WIDTH - 2.0 * forecast::CARD_PADDING;
    let step = hour_column_width(&shown) + HOUR_GAP;
    short.hourly.truncate(((room + HOUR_GAP) / step) as usize);
    let (strip, columns, card) = strip_layout(&short);
    assert!(columns.width <= CONTENT_WIDTH, "{columns:?}");
    assert_eq!(strip.height, columns.height);
    assert_eq!(strip.height, 99.0);
    assert_eq!(card, 160.0);
}

/// The forecast page `shown` drawn whole in the popup's width for it, with
/// no most height, and the popup's padding: the height that the popup's
/// most height is expected to follow.
pub(super) fn whole_height(shown: &ForecastView) -> f32 {
    let width = forecast::popup_width(shown) - 2.0 * POPUP_PADDING;
    let page = forecast::forecast_page_with(shown.clone(), MarkNote::START, 0.0, f32::INFINITY);
    layout_in(page, width).size().height + 2.0 * POPUP_PADDING
}

/// The forecast page `shown` in the popup that is drawn for it: the
/// popup's most height, the popup's height, and whether the page's body
/// scrolls, which it does when its content is taller than its view.
pub(super) fn in_popup(shown: &ForecastView) -> (f32, f32, bool) {
    let width = forecast::popup_width(shown) - 2.0 * POPUP_PADDING;
    let cap = forecast::tests::cap_of(shown);
    let page = forecast::tests::forecast_page(shown.clone());
    let node = layout_under(page, width, cap);
    let body = &node.children()[0].children()[0].children()[1];
    let content = &body.children()[0];
    let scrolls = content.size().height > body.size().height + 0.5;
    (cap, node.size().height + 2.0 * POPUP_PADDING, scrolls)
}

// In each family of the tests, the popup's most height is computed from
// that family's layout: the recorded Denver page drawn whole with the
// warning line of a failed round under its place, or 816 px when that is
// shorter. The Denver page, and the later Denver page whose header has
// that warning line, each with the row of the strip's scroll bar under
// its hours, are no taller than it, so their bodies do not scroll. The
// Denver page with five alert cards stops at the most height of its page
// without them and scrolls. In the second family, whose lines are taller,
// the most height is that of the page with the warning line, past 816 px.
#[test]
fn the_page_with_the_hours_and_no_alert_fits_and_one_with_alerts_stops() {
    for (index, family) in FAMILIES.iter().enumerate() {
        in_family(
            family,
            "applet::hours_tests::the_page_with_the_hours_and_no_alert_fits_and_one_with_alerts_stops",
            || {
                let least = crate::window::popup_cap(None);
                let denver = page_of_case("denver-fahrenheit");
                let later = page_of_case("denver-later-fahrenheit");
                assert!(denver.header.warning.is_none());
                assert!(later.header.warning.is_some());
                let with_warning = |shown: &ForecastView| {
                    let mut shown = shown.clone();
                    shown.alerts.shown = false;
                    if shown.header.warning.is_none() {
                        shown.header.warning = later.header.warning.clone();
                    }
                    shown
                };
                for (name, shown) in [("denver", &denver), ("later", &later)] {
                    let (strip, columns, _) = strip_layout(shown);
                    assert_close(strip.height - columns.height, SCROLLBAR_GAP + 8.0);
                    let expected = whole_height(&with_warning(shown)).max(least);
                    let (cap, height, scrolls) = in_popup(shown);
                    assert_close(cap, expected);
                    assert!(height <= cap + 0.5, "{name}: {height} over {cap}");
                    assert!(!scrolls, "{name} scrolls");
                    if index > 0 {
                        assert!(cap > least, "{name}: {cap}");
                    }
                }

                let model = crate::provider::sample_model();
                let alerts = page_with_alerts(Some(&model));
                assert!(alerts.alerts.shown);
                let expected = whole_height(&with_warning(&alerts)).max(least);
                let (cap, height, scrolls) = in_popup(&alerts);
                assert_close(cap, expected);
                assert_close(height, cap);
                assert!(scrolls, "the page with alert cards does not scroll");
            },
        );
    }
}

/// Gives the keyboard focus to the first widget that can take it, as Tab
/// does from nothing focused, and takes it from every other.
struct FocusFirst(bool);

impl cosmic::iced::core::widget::Operation for FocusFirst {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn cosmic::iced::core::widget::Operation),
    ) {
        operate(self);
    }

    fn focusable(
        &mut self,
        _id: Option<&cosmic::iced::core::widget::Id>,
        _bounds: cosmic::iced::Rectangle,
        state: &mut dyn cosmic::iced::core::widget::operation::Focusable,
    ) {
        if self.0 {
            state.unfocus();
        } else {
            state.focus();
            self.0 = true;
        }
    }
}

/// The messages that the key `key` pressed once sends from `ui`.
fn key_on(
    ui: &mut cosmic::iced::runtime::user_interface::UserInterface<
        '_,
        Message,
        cosmic::Theme,
        cosmic::Renderer,
    >,
    renderer: &mut cosmic::Renderer,
    key: cosmic::iced::keyboard::Key,
) -> Vec<Message> {
    use cosmic::iced::keyboard::{self, key};
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::default(),
        text: None,
        repeat: false,
    });
    let mut messages = Vec::new();
    let _ = ui.update(
        &[event],
        cosmic::iced::mouse::Cursor::Unavailable,
        renderer,
        &mut cosmic::iced::core::clipboard::Null,
        &mut messages,
    );
    messages
}

// A keyboard user presses Space with no column focused, which sends
// nothing; then moves the focus to the first column of the strip, as Tab
// does, and presses Enter and then Space. Each of the two sends that
// column's hour, as a press of the pointer does.
#[test]
fn enter_and_space_on_the_focused_column_send_its_hour() {
    use cosmic::iced::keyboard::{Key, key::Named};
    use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
    let shown = denver_page();
    assert!(!shown.hours_back);
    let mut renderer =
        cosmic::Renderer::new(cosmic::iced::Font::default(), cosmic::iced::Pixels(14.0));
    let mut ui = UserInterface::build(
        hours_card(&shown),
        card_room(),
        Cache::default(),
        &mut renderer,
    );
    let space = Key::Character(" ".into());
    assert!(key_on(&mut ui, &mut renderer, space.clone()).is_empty());
    ui.operate(&renderer, &mut FocusFirst(false));
    let first = Message::HourPressed(shown.hourly[0].start);
    for key in [Key::Named(Named::Enter), space] {
        let sent = key_on(&mut ui, &mut renderer, key.clone());
        assert_eq!(
            sent.iter().map(|m| format!("{m:?}")).collect::<Vec<_>>(),
            [format!("{first:?}")],
            "{key:?}"
        );
    }
}
