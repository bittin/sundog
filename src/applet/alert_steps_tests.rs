//! Tests of the presses on the alert cards of the open popup: where a
//! press on a card acts, the recorded sequences of popup events with the
//! cards, the line of the others and the opened statements after each
//! step, and the settings and About pages, which show no alert card while
//! the popup keeps the cards' state for the forecast page.

use super::*;

use super::tests::{
    CONTENT_WIDTH, at, button, denver_applet, layout_in, leaves, page_of, run_task, set_wall,
    show_tooltip, sizes_in, test_wall,
};
use crate::provider::ProviderError;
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
pub(super) fn card_parts(card: &popup::AlertCard) -> Vec<Rectangle> {
    leaves(&layout_in(alerts::alert_card(card), CONTENT_WIDTH))
}

/// What a click at `point` on `card` sends.
pub(super) fn click_card(card: &popup::AlertCard, point: Point) -> Vec<Message> {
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
/// `case` held as if just received, if it has one, and the error of its
/// last alert request, if any; the wall clock at the time of the case, and
/// a store for the read alerts in a folder of its own.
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
    set_wall(at(input["now"].as_str().unwrap()));
    let alerts = input["answer"].as_str().map(|answer| {
        let fetched = at(input["fetched_at"].as_str().unwrap());
        crate::provider::sample_alerts_v02(answer, fetched)
    });
    let failed = &input["last_error"];
    let error = failed["kind"].as_str().map(|kind| match kind {
        "network" => ProviderError::Network,
        "service" => ProviderError::Service {
            status: u16::try_from(failed["status"].as_u64().unwrap()).unwrap(),
            wait_seconds: None,
        },
        other => panic!("unknown error kind {other}"),
    });
    applet.refresh.hold_alerts(alerts, error);
    applet.viewed_store = Some(viewed::Store::new(
        crate::testing::scratch(&format!("alert-steps-{test}-{case}")).join("cache"),
    ));
    let _ = applet.update(Message::Tick);
    applet
}

/// The cards drawn now, in order. Only the forecast page draws cards; that
/// the settings and the About page draw none is checked on the drawn page
/// by `assert_no_alert_block`.
pub(super) fn drawn_cards(applet: &Sundog) -> Vec<popup::AlertCard> {
    match applet.popup.surface() {
        Some(open) if open.page == Page::Forecast => page_of(applet)
            .alerts
            .cards
            .into_iter()
            .filter(|card| !card.hidden)
            .collect(),
        _ => Vec::new(),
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
            assert!(applet.popup.opening().is_none(), "step {}", step.step);
            send(applet, Message::Pressed(button()))
        }
        "close" => {
            assert!(applet.popup.opening().is_some(), "step {}", step.step);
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
/// columns. The expanded cards are those that the popup keeps for the
/// forecast page, also while another page is shown; the line of the
/// others counts only where it is drawn, on the forecast page. On the
/// settings and the About page the drawn page must hold no part of the
/// alert block.
fn assert_step(applet: &Sundog, step: &Step, opened: &[String]) {
    let page = applet
        .popup
        .surface()
        .map_or("closed", |open| open.page.name());
    assert_eq!(page, step.page, "step {}", step.step);
    let visible: Vec<String> = drawn_cards(applet)
        .iter()
        .map(|card| card.id.clone())
        .collect();
    assert_eq!(visible, step.visible, "visible, step {}", step.step);
    let kept = match applet.popup.surface() {
        Some(_) => page_of(applet).alerts.cards,
        None => Vec::new(),
    };
    let expanded: Vec<String> = kept
        .iter()
        .filter(|card| card.expanded)
        .map(|card| card.id.clone())
        .collect();
    assert_eq!(expanded, step.expanded, "expanded, step {}", step.step);
    // The page computed above prunes the cards against the alerts of its
    // own moment, so the ids that the popup itself keeps are checked too:
    // an ended alert must leave them at once, on any page.
    let held: Vec<String> = match (applet.popup.surface(), applet.popup.opening()) {
        (Some(_), Some(open)) => open
            .cards
            .cards
            .iter()
            .filter(|(_, state)| matches!(state, popup::CardState::Expanded))
            .map(|(id, _)| id.clone())
            .collect(),
        _ => Vec::new(),
    };
    assert_eq!(held, step.expanded, "held expanded, step {}", step.step);
    let on_forecast = applet
        .popup
        .surface()
        .is_some_and(|open| open.page == Page::Forecast);
    let more = on_forecast && page_of(applet).alerts.more.is_some();
    assert_eq!(more, step.more, "more, step {}", step.step);
    assert_eq!(opened, step.opened, "opened, step {}", step.step);
    if let Some(open) = applet.popup.surface().filter(|_| !on_forecast) {
        assert_no_alert_block(applet, open.page, &format!("step {}", step.step));
    }
}

/// Every text that the alert block of `shown` can draw: each card, hidden
/// or not, both collapsed and expanded, then the line of the others and
/// the error line when the block has them.
fn alert_texts(shown: &popup::AlertsView) -> Vec<String> {
    let mut texts = Vec::new();
    for expanded in [false, true] {
        let mut every = shown.clone();
        for card in &mut every.cards {
            card.hidden = false;
            card.expanded = expanded;
        }
        texts.extend(
            sizes_in(alerts::alert_block(&every), CONTENT_WIDTH)
                .into_iter()
                .map(|(text, _)| text),
        );
    }
    texts.sort();
    texts.dedup();
    texts
}

/// Checks that `page`, the settings or the About page as the applet draws
/// it now, holds no text of the alert block that the forecast page holds,
/// and that the page's own content starts right under its top row.
fn assert_no_alert_block(applet: &Sundog, page: Page, label: &str) {
    let (title, first) = match page {
        Page::Settings => (popup::SETTINGS, "My places"),
        Page::About => (popup::ABOUT_TITLE, "Sundog"),
        Page::Forecast => panic!("{label}: the forecast page has the alert block"),
    };
    let drawn: Vec<String> = sizes_in(applet.popup_content(page), CONTENT_WIDTH)
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert_eq!(drawn[..3], ["Back", title, first], "{label}: {drawn:?}");
    for text in alert_texts(&page_of(applet).alerts) {
        assert!(!drawn.contains(&text), "{label}: {text:?} on {title}");
    }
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
    assert!(
        applet
            .popup
            .opening()
            .is_none_or(|open| open.cards.block == popup::CardBlock::Stands)
    );
}

/// The IDs of the alerts that are active now, in the order the popup
/// shows them.
fn active_ids(applet: &Sundog) -> Vec<String> {
    applet
        .refresh
        .alerts()
        .map_or(Vec::new(), |list| list.active(test_wall()))
        .iter()
        .map(|alert| alert.id.clone())
        .collect()
}

// In the three sequences, each step whose press turns a card from
// collapsed to expanded gives the event of an opened statement with that
// card's ID, once, on the forecast page; no other step gives one: not the
// opening, not a collapse, not the line of the others, not a change of
// page or of the clock. The store is empty at the start, and the tooltip
// shown before the first opening leaves it empty. Each opening makes every
// active alert read, also the ones behind the line of the others, and the
// panel's mark then counts none as unread, before any press; a press finds
// its ID read already. No other step changes the read alerts, neither the
// close nor a step while the popup is closed. The Dallas alert, the only
// one, stops its blink at the first opening.
#[test]
fn opening_the_popup_reads_every_active_alert_and_a_press_still_opens_its_statement() {
    crate::i18n::testing::english();
    for name in ["forecast-page", "settings-page", "one-alert"] {
        let case = if name == "one-alert" {
            "one"
        } else {
            "several"
        };
        let mut applet = applet_with_case(case, &format!("press-{name}"));
        assert!(applet.refresh.viewed().entries().is_empty(), "{name}");
        show_tooltip(&mut applet);
        assert!(applet.refresh.viewed().entries().is_empty(), "{name}");
        let blinks = view::panel(&applet.refresh.view_state(), test_wall()).mark;
        assert!(
            blinks.is_some_and(|mark| !mark.unviewed.is_empty()),
            "{name}"
        );

        let mut total = 0;
        let mut behind_the_line = 0;
        for step in steps(name) {
            let before = applet.refresh.viewed().clone();
            let opened = play(&mut applet, &step);
            assert_step(&applet, &step, &opened);
            let label = format!("{name} step {}", step.step);
            for id in &opened {
                assert!(step.event.starts_with("press"), "{label}");
                assert!(before.contains(id), "{label} {id}");
            }
            if step.event == "open" {
                let drawn: Vec<String> = drawn_cards(&applet).into_iter().map(|c| c.id).collect();
                for id in active_ids(&applet) {
                    assert!(applet.refresh.viewed().contains(&id), "{label} {id}");
                    behind_the_line += usize::from(!drawn.contains(&id));
                }
                let mark = view::panel(&applet.refresh.view_state(), test_wall()).mark;
                let mark = mark.expect("an alert is active");
                assert!(mark.unviewed.is_empty(), "{label}");
                assert_eq!(mark.frames, view::Frames::Steady, "{label}");
            } else {
                assert_eq!(applet.refresh.viewed(), &before, "{label}");
            }
            total += opened.len();
        }
        let expected = match name {
            "forecast-page" => (4, true),
            "settings-page" => (2, true),
            _ => (2, false),
        };
        assert_eq!((total, behind_the_line > 0), expected, "{name}");
        // The store was handed each change: a write of the read alerts
        // follows the last change.
        assert!(applet.write_viewed().is_none(), "{name}");
    }
}

// The whole sequence `settings-page` on the Ocean Shores alerts: the
// settings page and the About page, shown with no card expanded, with the
// first card expanded on the forecast page, and after the line of the
// others was pressed there, draw no alert card and no line of the others,
// and their own content starts right under the top row. Meanwhile the
// popup keeps the expanded card and the pressed line, so that each `Back`
// shows the forecast page's cards as the user left them. Each step has
// the page, the cards, the expanded ones, the line and the opened
// statements of the recorded step; a change of page opens no statement,
// and the popup opened again has every card collapsed. At the end, the
// Coastal Flood Warning's card is expanded, the settings page is shown,
// and the warning ends there: the expanded cards that the popup keeps
// lose it at once, and `Back` draws the forecast page without its card.
#[test]
fn the_settings_and_about_pages_show_no_card_and_back_finds_the_cards_as_left() {
    crate::i18n::testing::english();
    let recorded = steps("settings-page");
    assert_eq!(recorded.len(), 20);
    for page in ["settings", "about"] {
        assert!(recorded.iter().any(|step| step.page == page), "{page}");
    }
    let ended = &recorded[17];
    assert_eq!(
        (ended.event.as_str(), ended.page.as_str()),
        ("settings", "settings")
    );
    assert_eq!(ended.expanded.len(), 1);
    let warning = ended.expanded[0].clone();
    let passed = &recorded[18];
    assert!(passed.event.starts_with("now "), "{}", passed.event);
    assert_eq!(passed.page, "settings");
    assert!(passed.expanded.is_empty());
    let back = &recorded[19];
    assert_eq!(
        (back.event.as_str(), back.page.as_str()),
        ("back", "forecast")
    );
    assert!(!back.visible.contains(&warning));

    let (_, played) = run_sequence("settings-page", "several", None);
    assert_eq!(played, recorded.len());
}

// With an alert error, the forecast page shows the error line under the
// cards kept from before (`several-after-network-error`) or alone
// (`no-answer-service-error`). The settings page and the About page show
// neither the cards nor the error line, each with its own content right
// under its top row, and `Back` finds the forecast page's alert block as
// it was.
#[test]
fn with_an_alert_error_the_settings_and_about_pages_show_no_error_line() {
    crate::i18n::testing::english();
    for (case, with_cards) in [
        ("several-after-network-error", true),
        ("no-answer-service-error", false),
    ] {
        let mut applet = applet_with_case(case, "error-pages");
        let _ = send(&mut applet, Message::Pressed(button()));
        let shown = page_of(&applet).alerts;
        assert!(shown.shown && shown.error.is_some(), "{case}");
        assert_eq!(!shown.cards.is_empty(), with_cards, "{case}");
        for page in [Page::Settings, Page::About] {
            let _ = send(&mut applet, Message::Show(page));
            assert_no_alert_block(&applet, page, case);
            let _ = send(&mut applet, Message::Show(Page::Forecast));
            assert_eq!(page_of(&applet).alerts, shown, "{case}");
        }
    }
}

// A card that was expanded and that a new list then moved behind the line
// of the others: the test sets up the cards as an earlier list would have
// left them, with the first hidden card second and expanded. The next
// update moves it behind the line and forgets that it was expanded, and
// the press on the line then shows it collapsed and opens no statement.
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
    let open = applet.popup.opening_mut().expect("the popup is open");
    let at = open
        .cards
        .cards
        .iter()
        .position(|(id, _)| *id == hidden)
        .expect("the hidden card has a state");
    let card = open.cards.cards.remove(at);
    open.cards
        .cards
        .insert(1, (card.0, popup::CardState::Expanded));

    assert!(send(&mut applet, Message::Tick).is_empty());
    let open = applet.popup.opening().expect("the popup is open");
    assert_eq!(open.cards.state(&hidden), Some(popup::CardState::Hidden));
    let opened = send(&mut applet, Message::ShowAllAlerts);
    let card = drawn_cards(&applet)
        .into_iter()
        .find(|card| card.id == hidden)
        .expect("the line shows every card");
    assert!(!card.expanded);
    assert!(opened.is_empty());
}

// A press on a card, on `Hide full statement` or on the line of the others
// that arrives while the settings page is shown, after the user left the
// forecast page, changes no card and opens no statement. Back on the
// forecast page the first card is still collapsed and the line still
// stands.
#[test]
fn a_press_on_the_cards_while_another_page_is_shown_changes_nothing() {
    let mut applet = applet_with_case("several", "late-press");
    let _ = send(&mut applet, Message::Pressed(button()));
    let first = active_ids(&applet)[0].clone();
    let before = applet
        .popup
        .opening()
        .expect("the popup is open")
        .cards
        .clone();
    let _ = send(&mut applet, Message::Show(Page::Settings));
    for message in [
        Message::CardPressed(first.clone()),
        Message::HideStatement(first.clone()),
        Message::ShowAllAlerts,
    ] {
        assert!(send(&mut applet, message).is_empty());
    }
    let open = applet.popup.opening().expect("the popup is open");
    assert_eq!(open.cards, before);
    let _ = send(&mut applet, Message::Show(Page::Forecast));
    assert!(!drawn_cards(&applet)[0].expanded);
    assert!(page_of(&applet).alerts.more.is_some());
}

// With four active alerts, the second card expanded and the line of the
// others pressed, the end of the first alert moves the expanded card to
// the top, still expanded, and the line does not come back for the three
// cards that are left.
#[test]
fn the_end_of_the_first_alert_keeps_the_expanded_card_and_the_pressed_line() {
    let mut applet = applet_with_case("several", "first-ends");
    let fetched = at("2026-11-24T20:36:49Z");
    let mut alerts =
        crate::provider::sample_alerts_v02("alerts/live/ocean-shores-several.json", fetched);
    let last = active_ids(&applet).pop().expect("the case has alerts");
    alerts.alerts.retain(|alert| alert.id != last);
    applet.refresh.hold_alerts(Some(alerts), None);
    let _ = send(&mut applet, Message::Pressed(button()));
    let ids = active_ids(&applet);
    assert_eq!(ids.len(), 4);
    let second = ids[1].clone();
    assert_eq!(
        send(&mut applet, Message::CardPressed(second.clone())),
        std::slice::from_ref(&second)
    );
    assert!(send(&mut applet, Message::ShowAllAlerts).is_empty());

    // The first alert, a Coastal Flood Warning, ends at 23:00 UTC.
    set_wall(at("2026-11-24T23:00:30Z"));
    let _ = send(&mut applet, Message::Tick);
    assert!(!active_ids(&applet).contains(&ids[0]));
    let drawn = drawn_cards(&applet);
    assert_eq!(drawn.len(), 3);
    assert_eq!(
        (drawn[0].id.as_str(), drawn[0].expanded),
        (second.as_str(), true)
    );
    assert_eq!(page_of(&applet).alerts.more, None);
}
