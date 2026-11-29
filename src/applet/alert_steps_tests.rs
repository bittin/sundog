//! Tests of the presses on the alert cards of the open popup: where a
//! press on a card acts, the recorded sequences of popup events with the
//! cards, the line of the others and the opened statements after each
//! step, and the alert block on the settings page.

use super::*;

use super::tests::{
    CONTENT_WIDTH, SCROLLING_WIDTH, at, button, denver_applet, layout_in, leaves, page_of,
    run_task, set_wall, test_wall,
};
use cosmic::Application;
use cosmic::iced::Point;

/// The messages that a left click at `point` sends from `element`, laid
/// out at the width of the popup's content, as the event loop would hand
/// them to `update`.
pub(super) fn click(element: Element<'_, Message>, point: Point) -> Vec<Message> {
    use cosmic::iced::core::{Font, Pixels, clipboard, mouse};
    use cosmic::iced::runtime::user_interface::{Cache, UserInterface};

    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let mut ui = UserInterface::build(
        element,
        Size::new(CONTENT_WIDTH, 100_000.0),
        Cache::default(),
        &mut renderer,
    );
    let events = [
        Event::Mouse(mouse::Event::CursorMoved { position: point }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ];
    let mut messages = Vec::new();
    let _ = ui.update(
        &events,
        mouse::Cursor::Available(point),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    messages
}

/// The middle of a part of a layout.
pub(super) fn middle(part: &Rectangle) -> Point {
    part.center()
}

/// The parts of `card` as drawn at the width of the popup's content.
fn card_parts(card: &popup::AlertCard) -> Vec<Rectangle> {
    leaves(&layout_in(alerts::alert_card(card), CONTENT_WIDTH))
}

/// What a click at `point` on `card` sends.
fn click_card(card: &popup::AlertCard, point: Point) -> Vec<Message> {
    click(alerts::alert_card(card), point)
}

/// The IDs of the messages of a press on a card, by kind.
fn pressed(messages: &[Message]) -> Vec<(&'static str, String)> {
    messages
        .iter()
        .map(|message| match message {
            Message::CardPressed(id) => ("card", id.clone()),
            Message::HideStatement(id) => ("hide", id.clone()),
            other => panic!("a card sent {other:?}"),
        })
        .collect()
}

// A collapsed card takes a press anywhere on it, on each of its texts and
// glyphs and on its padding, as the press that opens it. An expanded card
// closes from a press on its top line (the triangle, the title, the chip)
// or on `Hide full statement` and its chevron; a press on its line of what
// the alert is, its time line, the divider, any text of the statement or the
// padding sends nothing, so that it stays open while it is read.
#[test]
fn a_press_on_a_collapsed_card_anywhere_opens_it_and_an_open_card_closes_only_from_two_places() {
    let card = page_with_alerts_of_tint(popup::Tint::Destructive);
    let id = card.id.clone();
    let parts = card_parts(&card);
    let corner = Point::new(2.0, 2.0);
    for point in parts.iter().map(middle).chain([corner]) {
        assert_eq!(
            pressed(&click_card(&card, point)),
            [("card", id.clone())],
            "{point:?}"
        );
    }

    let open = popup::AlertCard {
        expanded: true,
        button: popup::HIDE_STATEMENT.to_owned(),
        ..card
    };
    let parts = card_parts(&open);
    let count = parts.len();
    for (index, part) in parts.iter().enumerate() {
        let want = match index {
            0..=2 => vec![("card", id.clone())],
            _ if index >= count - 2 => vec![("hide", id.clone())],
            _ => Vec::new(),
        };
        assert_eq!(
            pressed(&click_card(&open, middle(part))),
            want,
            "part {index} of {count}: {part:?}"
        );
    }
    assert!(click_card(&open, corner).is_empty());
}

/// The first Ocean Shores card of `tint`.
fn page_with_alerts_of_tint(tint: popup::Tint) -> popup::AlertCard {
    super::tests::page_with_alerts(None)
        .alerts
        .cards
        .into_iter()
        .find(|card| card.tint == tint)
        .unwrap()
}

// A press on the line of the others sends the message that shows every
// card.
#[test]
fn a_press_on_the_line_of_the_others_shows_every_card() {
    let line = alerts::more_line("and 3 more alerts".to_owned());
    let parts = leaves(&layout_in(
        alerts::more_line("and 3 more alerts".to_owned()),
        CONTENT_WIDTH,
    ));
    let sent = click(line, middle(&parts[0]));
    assert!(matches!(sent[..], [Message::ShowAllAlerts]), "{sent:?}");
}

/// One step of a recorded sequence of popup events, with the state after
/// it.
#[derive(Debug)]
struct Step {
    step: String,
    event: String,
    page: String,
    visible: Vec<String>,
    expanded: Vec<String>,
    more: bool,
    opened: Vec<String>,
}

/// The steps of the recorded sequence `name`, in order.
fn steps(name: &str) -> Vec<Step> {
    let path = crate::testing::overlay("expected/alerts/steps.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next().unwrap(),
        "sequence\tstep\tevent\tpage\tvisible\texpanded\tmore\topened"
    );
    let ids = |text: &str| -> Vec<String> { serde_json::from_str(text).unwrap() };
    let found: Vec<Step> = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|fields| fields[0] == name)
        .map(|fields| Step {
            step: fields[1].to_owned(),
            event: fields[2].to_owned(),
            page: fields[3].to_owned(),
            visible: ids(fields[4]),
            expanded: ids(fields[5]),
            more: fields[6] == "true",
            opened: ids(fields[7]),
        })
        .collect();
    assert!(!found.is_empty(), "no sequence {name}");
    found
}

/// The applet at the Denver place, with the alert answer of the view case
/// `case` held as if just received, the wall clock at the time of that
/// answer, and a store for the read alerts in a folder of its own.
///
/// The store of read alerts goes in a scratch folder named by `test` as
/// well as by the case. The tests run as threads of one process, and a
/// folder shared by two of them would be removed by the start of one while
/// the other writes into it.
fn applet_with_case(case: &str, test: &str) -> Sundog {
    let (mut applet, _) = denver_applet();
    let input =
        crate::testing::v02::expected(&format!("expected/alerts/view/{case}.json"))["input"]
            .clone();
    let fetched = at(input["fetched_at"].as_str().unwrap());
    set_wall(at(input["now"].as_str().unwrap()));
    let alerts = crate::provider::sample_alerts_v02(input["answer"].as_str().unwrap(), fetched);
    applet.refresh.hold_alerts(Some(alerts), None);
    applet.viewed_store = Some(viewed::Store::new(
        crate::testing::scratch(&format!("alert-steps-{test}-{case}")).join("cache"),
    ));
    let _ = applet.update(Message::Tick);
    applet
}

/// The cards drawn now, in order.
fn drawn_cards(applet: &Sundog) -> Vec<popup::AlertCard> {
    match applet.popup {
        Some(_) => page_of(applet)
            .alerts
            .cards
            .into_iter()
            .filter(|card| !card.hidden)
            .collect(),
        None => Vec::new(),
    }
}

/// The `n`-th card drawn, counted from 1.
fn nth_card(applet: &Sundog, n: &str) -> popup::AlertCard {
    let n: usize = n.parse().unwrap();
    drawn_cards(applet).remove(n - 1)
}

/// Hands `message` to the applet, runs the tasks it gives back as the
/// event loop would, and hands back to the applet each statement that
/// they say was opened, which it gives in order.
fn send(applet: &mut Sundog, message: Message) -> Vec<String> {
    let task = applet.update(message);
    let mut opened = Vec::new();
    for (_, message) in run_task(task) {
        if let Message::StatementOpened(id) = &message {
            opened.push(id.clone());
            let _ = applet.update(message);
        }
    }
    opened
}

/// Plays one step on the applet the way a user would: a press on a card
/// or on the line of the others goes through the widget that is drawn,
/// and gives back the statements that the step opened.
fn play(applet: &mut Sundog, step: &Step) -> Vec<String> {
    let (event, argument) = step
        .event
        .split_once(' ')
        .unwrap_or((step.event.as_str(), ""));
    let job = applet.refresh.running_job();
    match event {
        "open" => {
            assert!(applet.popup.is_none(), "step {}", step.step);
            send(applet, Message::Pressed(button()))
        }
        "close" => {
            assert!(applet.popup.is_some(), "step {}", step.step);
            send(applet, Message::Pressed(button()))
        }
        "press" | "hide" => {
            let card = nth_card(applet, argument);
            let parts = card_parts(&card);
            // The title on the top line, or the text of `Hide full
            // statement`, which is the last text of an expanded card.
            let target = match event {
                "press" => parts[1],
                _ => {
                    assert!(card.expanded, "step {}", step.step);
                    parts[parts.len() - 2]
                }
            };
            let sent = click_card(&card, middle(&target));
            assert_eq!(sent.len(), 1, "step {}: {sent:?}", step.step);
            let opened = send(applet, sent.into_iter().next().unwrap());
            assert_eq!(applet.refresh.running_job(), job, "a press started a round");
            opened
        }
        "more" => {
            let more = page_of(applet).alerts.more.expect("the line is shown");
            let parts = leaves(&layout_in(alerts::more_line(more.clone()), CONTENT_WIDTH));
            let sent = click(alerts::more_line(more), middle(&parts[0]));
            assert_eq!(sent.len(), 1, "step {}: {sent:?}", step.step);
            let opened = send(applet, sent.into_iter().next().unwrap());
            assert_eq!(applet.refresh.running_job(), job, "a press started a round");
            opened
        }
        "settings" => send(applet, Message::Show(Page::Settings)),
        "about" => send(applet, Message::Show(Page::About)),
        "back" => send(applet, Message::Show(Page::Forecast)),
        "now" => {
            set_wall(at(argument));
            send(applet, Message::Tick)
        }
        other => panic!("no event {other} in this version"),
    }
}

/// Checks the state of the applet after `step` against the step's
/// columns.
fn assert_step(applet: &Sundog, step: &Step, opened: &[String]) {
    let page = applet.popup.map_or("closed", |open| open.page.name());
    assert_eq!(page, step.page, "step {}", step.step);
    let cards = drawn_cards(applet);
    let visible: Vec<String> = cards.iter().map(|card| card.id.clone()).collect();
    assert_eq!(visible, step.visible, "visible, step {}", step.step);
    let expanded: Vec<String> = cards
        .iter()
        .filter(|card| card.expanded)
        .map(|card| card.id.clone())
        .collect();
    assert_eq!(expanded, step.expanded, "expanded, step {}", step.step);
    let more = applet.popup.is_some() && page_of(applet).alerts.more.is_some();
    assert_eq!(more, step.more, "more, step {}", step.step);
    assert_eq!(opened, step.opened, "opened, step {}", step.step);
}

/// Plays the steps of sequence `name` on the applet of view case `case`
/// until the first step with the event `until`, checks the state after
/// each, and gives back the applet and the steps played.
fn run_sequence(name: &str, case: &str, until: Option<&str>) -> (Sundog, usize) {
    let mut applet = applet_with_case(case, &format!("sequence-{name}"));
    let mut played = 0;
    for step in steps(name) {
        if until.is_some_and(|event| step.event == event) {
            break;
        }
        let opened = play(&mut applet, &step);
        assert_step(&applet, &step, &opened);
        played += 1;
    }
    (applet, played)
}

// The sequence `forecast-page` on the Ocean Shores alerts: each step, a
// card opened, closed and opened again, a second card opened and hidden,
// the line of the others pressed, the third card opened, the end of the
// Coastal Flood Warning passed while its card is open, the popup closed
// and opened again, leaves the page, the cards drawn and the expanded
// ones of the recorded step. The popup opened again has every card
// collapsed, and no press starts a round.
#[test]
fn each_step_of_the_forecast_page_sequence_has_its_cards() {
    let (_, played) = run_sequence("forecast-page", "several", None);
    assert_eq!(played, 11);
}

// In the steps of `forecast-page` the line of the others shows from the
// opening, a press on it draws all five cards and the line goes, it stays
// pressed through the end of an alert, and it is back at the next
// opening, with two cards drawn.
#[test]
fn the_line_of_the_others_shows_every_card_until_the_popup_closes() {
    let mut applet = applet_with_case("several", "line-of-the-others");
    let steps = steps("forecast-page");
    for step in &steps {
        let opened = play(&mut applet, step);
        assert_step(&applet, step, &opened);
        if step.event == "more" {
            assert_eq!(drawn_cards(&applet).len(), 5);
            assert!(!step.more);
        }
    }
    let last = steps.last().unwrap();
    assert_eq!((last.event.as_str(), last.more), ("open", true));
    assert_eq!(drawn_cards(&applet).len(), 2);
    assert!(!applet.all_alerts);
}

// In the three sequences, each step whose press turns a card from
// collapsed to expanded gives the event of an opened statement with that
// card's ID, once, on the forecast and on the settings page; no other step
// gives one: not the opening, not a collapse, not the line of the others,
// not a change of page or of the clock. After such a press the ID is in
// the read alerts, kept in the store, and the panel's mark no longer
// counts the alert as unread; the Dallas alert, the only one, stops its
// blink, and a second opening of its statement in a later popup changes
// nothing more.
#[test]
fn only_a_press_that_expands_a_card_opens_its_statement() {
    for (name, case, until) in [
        ("forecast-page", "several", None),
        ("settings-page", "several", Some("about")),
        ("one-alert", "one", None),
    ] {
        let mut applet = applet_with_case(case, &format!("press-{name}"));
        let mut total = 0;
        for step in steps(name) {
            if until.is_some_and(|event| step.event == event) {
                break;
            }
            let before = view::panel(&applet.refresh.view_state(), test_wall());
            let opened = play(&mut applet, &step);
            assert_step(&applet, &step, &opened);
            let mark = view::panel(&applet.refresh.view_state(), test_wall())
                .mark
                .expect("an alert is active");
            for id in &opened {
                assert!(step.event.starts_with("press"), "{name} step {}", step.step);
                assert!(applet.refresh.viewed().contains(id), "{name} {id}");
                assert!(!mark.unviewed.contains(id), "{name} {id}");
            }
            if opened.is_empty() {
                let unviewed = before.mark.map(|mark| mark.unviewed);
                if !step.event.starts_with("now") {
                    assert_eq!(
                        unviewed,
                        Some(mark.unviewed.clone()),
                        "{name} {}",
                        step.step
                    );
                }
            }
            total += opened.len();
        }
        let viewed = applet.refresh.viewed().entries().len();
        match name {
            "forecast-page" => assert_eq!((total, viewed), (4, 3)),
            "settings-page" => assert_eq!((total, viewed), (1, 1)),
            _ => {
                assert_eq!((total, viewed), (2, 1));
                let mark = view::panel(&applet.refresh.view_state(), test_wall()).mark;
                assert_eq!(mark.map(|mark| mark.frames), Some(view::Frames::Steady));
            }
        }
        // The store was handed each change: a write of the read alerts
        // follows the last change.
        assert!(applet.write_viewed().is_none(), "{name}");
    }
}

// The steps of `settings-page` before the About page: the settings page
// draws the alert block first, right under its top row, with the cards of
// the forecast page in the same state; a press there opens a card and
// counts as opened, and the card stays open through `Back`.
#[test]
fn the_settings_page_draws_the_alert_block_first_with_the_same_cards() {
    let mut applet = applet_with_case("several", "settings-page");
    let mut on_settings = 0;
    for step in steps("settings-page") {
        if step.event == "about" {
            break;
        }
        let opened = play(&mut applet, &step);
        assert_step(&applet, &step, &opened);
        if step.page == "settings" {
            on_settings += 1;
            let shown = page_of(&applet).alerts;
            assert!(shown.shown);
            // The page with the block scrolls, so its content is as wide as
            // a scrolling body leaves it.
            let block = leaves(&layout_in(alerts::alert_block(&shown), SCROLLING_WIDTH));
            // The page that the applet itself hands to the popup, so that a
            // settings page built without the forecast page's alerts fails.
            let page = leaves(&layout_in(
                applet.popup_content(Page::Settings),
                CONTENT_WIDTH,
            ));
            let without = leaves(&layout_in(
                settings_page(applet.settings_view(), &popup::AlertsView::default()),
                CONTENT_WIDTH,
            ));
            assert_eq!(page.len(), without.len() + block.len());
            // The top row holds the way back, its glyph and the title, and
            // the divider under it follows.
            let top = 4;
            assert_eq!(page[..top], without[..top]);
            let first = page[top];
            assert!(first.y >= without[top - 1].y + without[top - 1].height);
            for (drawn, alone) in page[top..top + block.len()].iter().zip(&block) {
                assert_eq!(drawn.size(), alone.size());
                assert_eq!(drawn.y - first.y, alone.y - block[0].y);
            }
            assert_eq!(
                page[top + block.len()..]
                    .iter()
                    .map(|r| r.size())
                    .collect::<Vec<_>>(),
                without[top..].iter().map(|r| r.size()).collect::<Vec<_>>()
            );
        }
    }
    // The page itself, then the press on it.
    assert_eq!(on_settings, 2);
}

// The whole sequence `settings-page`, and from its first `about` on the
// About page: a card expanded on the settings page is still expanded when
// the About page opens, `hide` there collapses it, and a press on the line
// of the others there shows every card, each step with the page, the
// cards, the expanded ones, the line and the opened statements of the
// recorded step. On the About page the alert block is drawn first, right
// under the top row, with the cards in the state of the forecast page,
// and the page's own content follows unchanged.
#[test]
fn the_about_page_draws_the_alert_block_first_with_the_same_cards() {
    let mut applet = applet_with_case("several", "about-page");
    let mut on_about = Vec::new();
    for step in steps("settings-page") {
        let opened = play(&mut applet, &step);
        assert_step(&applet, &step, &opened);
        if step.page != "about" {
            continue;
        }
        on_about.push(step.event.clone());
        let shown = page_of(&applet).alerts;
        assert!(shown.shown);
        // The page with the block scrolls, so its content is as wide as a
        // scrolling body leaves it.
        let block = leaves(&layout_in(alerts::alert_block(&shown), SCROLLING_WIDTH));
        let page = leaves(&layout_in(applet.popup_content(Page::About), CONTENT_WIDTH));
        let without = leaves(&layout_in(
            about_ui::about_page(applet.about_view(), &popup::AlertsView::default()),
            CONTENT_WIDTH,
        ));
        assert_eq!(page.len(), without.len() + block.len());
        // The top row holds the way back, its glyph and the title, and the
        // divider under it follows.
        let top = 4;
        assert_eq!(page[..top], without[..top]);
        let first = page[top];
        assert!(first.y >= without[top - 1].y + without[top - 1].height);
        for (drawn, alone) in page[top..top + block.len()].iter().zip(&block) {
            assert_eq!(drawn.size(), alone.size());
            assert_eq!(drawn.y - first.y, alone.y - block[0].y);
        }
        assert_eq!(
            page[top + block.len()..]
                .iter()
                .map(|r| r.size())
                .collect::<Vec<_>>(),
            without[top..].iter().map(|r| r.size()).collect::<Vec<_>>()
        );
    }
    assert_eq!(on_about, ["about", "hide 1", "more"]);
}

// A card that was expanded and that a new list then moved behind the line
// of the others: the test sets up that state by marking the first hidden
// card as expanded. The next update forgets it, and the press on the line
// then shows that card collapsed and opens no statement.
#[test]
fn a_card_moved_behind_the_line_shows_collapsed_with_the_others() {
    let mut applet = applet_with_case("several", "moved-behind-the-line");
    let _ = send(&mut applet, Message::Pressed(button()));
    let hidden = page_of(&applet)
        .alerts
        .cards
        .into_iter()
        .find(|card| card.hidden)
        .expect("the case has hidden cards")
        .id;
    applet.expanded_alerts.insert(hidden.clone());

    assert!(send(&mut applet, Message::Tick).is_empty());
    assert!(!applet.expanded_alerts.contains(&hidden));
    let opened = send(&mut applet, Message::ShowAllAlerts);
    let card = drawn_cards(&applet)
        .into_iter()
        .find(|card| card.id == hidden)
        .expect("the line shows every card");
    assert!(!card.expanded);
    assert!(opened.is_empty());
}
