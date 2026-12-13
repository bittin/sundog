//! Tests of the settings of the sources: the source list in each row of My
//! places, closed and open, and the presses on it; the item of the source
//! that new places start at; the switch that lets US places keep the US
//! alerts while their forecast comes from another provider; and the line
//! under the alert mark item that names the places the mark serves.
//!
//! The source of a place is the provider chosen for it, or the default,
//! which lets the place's area choose: the US service inside its area,
//! the other provider outside it, and none while the area is not known.

use super::*;

use super::tests::{CONTENT_WIDTH, layout_in, run_task, settings_files};
use crate::config::{AlertMark, PlaceEntry};
use crate::provider::Area;
use crate::refresh::tests::Counting;
use crate::settings::{NO_ALERTS_SUFFIX, SourceList};
use cosmic::Application;
use cosmic::iced::Point;
use cosmic::iced::core::layout::Node;
use serde_json::{Value, json};

/// The sequences of the expected source files.
const SEQUENCES: [&str; 6] = [
    "from-0.2-config",
    "area-answers",
    "choose-source",
    "new-places",
    "hand-edited",
    "broken-area",
];

/// The keys that a step of a sequence can write, in the order of a write.
const STEP_KEYS: [&str; 5] = [
    "places",
    "latitude",
    "longitude",
    "place_name",
    "new_place_source",
];

fn case(name: &str) -> Value {
    crate::testing::v02::expected(&format!("expected/settings/sources/{name}.json"))
}

/// The applet with `settings` applied and no job running, whose rounds
/// give the sample forecast, with its settings page open.
pub(super) fn applet_with(settings: Settings) -> Sundog {
    let model = crate::provider::sample_model();
    let provider = Arc::new(Counting {
        rounds: std::sync::Mutex::new(0),
        results: vec![Ok(())],
        model: model.clone(),
    });
    let mut core = Core::default();
    core.set_main_window_id(Some(window::Id::unique()));
    let (mut applet, _) = Sundog::new(core, PanelInputs::default(), Refresh::new(provider, None));
    let now = Clocks::read();
    let load = applet.refresh.settings_changed(settings, now);
    let second = now.boot.as_secs();
    let wall = model.now.unix() - second as i64;
    crate::refresh::tests::drive(&mut applet.refresh, load, second, wall);
    assert!(applet.refresh.idle());
    let _ = applet.update(Message::Pressed(Rectangle::new(
        Point::new(0.0, 0.0),
        Size::new(40.0, 30.0),
    )));
    let _ = applet.update(Message::Show(Page::Settings));
    applet
}

/// The settings of a sequence's start: its files written in a test config
/// folder, each as the sequence gives its text, then read as the applet
/// reads them.
fn start_of(name: &str, start: &Value) -> Settings {
    let folder = crate::testing::scratch(&format!("source-page-start-{name}"));
    let files = [
        ("places", start["places_file"].as_str().map(str::to_owned)),
        (
            "new_place_source",
            start["new_place_source_file"].as_str().map(str::to_owned),
        ),
        (
            "place_name",
            start["place_name"]
                .as_str()
                .map(|t| ron::to_string(&Some(t)).unwrap()),
        ),
    ];
    for (key, text) in files {
        if let Some(text) = text {
            std::fs::write(folder.join(key), text).unwrap();
        }
    }
    for key in ["latitude", "longitude"] {
        if let Some(value) = start[key].as_f64() {
            std::fs::write(folder.join(key), ron::to_string(&Some(value)).unwrap()).unwrap();
        }
    }
    Settings::read(&folder).0
}

/// The identity text of a source as the expected files give it.
fn source_of(value: &Value) -> Option<&'static str> {
    let text = value.as_str()?;
    crate::provider::SOURCES.into_iter().find(|s| *s == text)
}

/// The rows of My places as the expected files write them: each row's
/// title, second line and mark, with its source list closed and open.
fn rows_value(shown: &SettingsView) -> Value {
    let rows = shown.places.iter().zip(&shown.sources).map(|(row, list)| {
        let mut value = crate::testing::to_json(row);
        let source = crate::testing::to_json(list);
        for (key, field) in source.as_object().unwrap() {
            if key != "open" {
                value[key] = field.clone();
            }
        }
        value
    });
    Value::Array(rows.collect())
}

/// The layout node under `node` where it first splits into more than one
/// part: the row or column that holds the parts of a widget, under the
/// containers that wrap it.
fn split(node: &Node) -> &Node {
    let mut node = node;
    while node.children().len() == 1 {
        node = &node.children()[0];
    }
    node
}

/// What a left click at `point` on `element`, laid out at the width of the
/// popup's content, sends, and whether any widget took the press.
fn press(element: Element<'static, Message>, point: Point) -> (Vec<Message>, bool) {
    use cosmic::iced::core::{Font, Pixels, clipboard, event, mouse};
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
    let (_, statuses) = ui.update(
        &events,
        mouse::Cursor::Available(point),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let taken = statuses.contains(&event::Status::Captured);
    (messages, taken)
}

/// What a click on the closed source list of the row at `index` sends.
fn press_closed(list: &SourceList, index: usize) -> Vec<Message> {
    let node = layout_in(settings_ui::source_list(index, list), CONTENT_WIDTH);
    press(
        settings_ui::source_list(index, list),
        node.bounds().center(),
    )
    .0
}

/// What a click on the entry at `entry` of the open source list of the row
/// at `index` sends.
fn press_entry(list: &SourceList, index: usize, entry: usize) -> Vec<Message> {
    let menu = || settings_ui::source_menu(index, &list.entries);
    let node = layout_in(menu(), CONTENT_WIDTH);
    // The entries alternate with the dividers between them.
    let parts = split(&node).children();
    assert_eq!(parts.len(), 2 * list.entries.len() - 1);
    press(menu(), parts[2 * entry].bounds().center()).0
}

/// Sends the only message of `messages`, which must be `want`.
fn send_one(
    applet: &mut Sundog,
    messages: Vec<Message>,
    want: impl Fn(&Message) -> bool,
) -> Task<Message> {
    assert_eq!(messages.len(), 1, "{messages:?}");
    let message = messages.into_iter().next().unwrap();
    assert!(want(&message), "{message:?}");
    applet.update(message)
}

/// The rows whose source list is open.
fn open_rows(applet: &Sundog) -> Vec<usize> {
    let shown = applet.settings_view();
    (0..shown.sources.len())
        .filter(|i| shown.sources[*i].open)
        .collect()
}

/// The task of one step of a sequence of the sources, done as the user
/// does it on the page. A choice of a row's source presses the closed
/// list and then the entry, both where they are drawn: a greyed entry
/// sends nothing and leaves the list open, which a press outside then
/// closes; any other entry closes it. An answer of a place's area comes
/// from a round, and is applied as the applet applies one.
fn step_task(applet: &mut Sundog, step: &Value, label: &str) -> Task<Message> {
    let arg = &step["arg"];
    match step["action"].as_str().unwrap() {
        "set_source" => {
            let index = arg[0].as_u64().unwrap() as usize;
            let want = source_of(&arg[1]);
            assert!(open_rows(applet).is_empty(), "{label}");
            let list = applet.settings_view().sources[index].clone();
            let pressed = press_closed(&list, index);
            let _ = send_one(
                applet,
                pressed,
                |m| matches!(m, Message::SourcePressed(i) if *i == index),
            );
            assert_eq!(open_rows(applet), vec![index], "{label}");
            let list = applet.settings_view().sources[index].clone();
            let entry = list.entries.iter().position(|e| e.source == want).unwrap();
            let pressed = press_entry(&list, index, entry);
            if !list.entries[entry].enabled {
                assert!(pressed.is_empty(), "{label}: {pressed:?}");
                assert_eq!(open_rows(applet), vec![index], "{label}");
                let _ = applet.update(Message::SourceClosed);
                return Task::none();
            }
            let task = send_one(
                applet,
                pressed,
                |m| matches!(m, Message::SetSource(i, s) if *i == index && *s == want),
            );
            assert!(open_rows(applet).is_empty(), "{label}");
            task
        }
        "set_new_place_source" => applet.update(Message::NewPlaceSource(source_of(arg))),
        "add_result" => {
            let label = arg["label"].as_str().unwrap().to_owned();
            let result = geocoder::GeoResult {
                id: None,
                name: label.clone(),
                latitude: arg["latitude"].as_f64().unwrap(),
                longitude: arg["longitude"].as_f64().unwrap(),
                admin1: None,
                country: None,
                country_code: None,
                timezone: None,
                label,
                place: String::new(),
            };
            super::settings_tests::show_results(applet, vec![result]);
            applet.update(Message::Choose(0))
        }
        "add_typed" => {
            let _ = applet.update(Message::CoordinatesInput(arg.as_str().unwrap().to_owned()));
            applet.update(Message::AddCoordinates)
        }
        "choose" => applet.update(Message::ChoosePlace(arg.as_u64().unwrap() as usize)),
        "remove" => applet.update(Message::RemovePlace(arg.as_u64().unwrap() as usize)),
        "area" => {
            let settings = applet.refresh.settings().unwrap().clone();
            let list = places::my_places(&settings);
            let text = list[arg[0].as_u64().unwrap() as usize]
                .place()
                .unwrap()
                .text;
            let area = match arg[1].as_str().unwrap() {
                "inside" => Area::Inside,
                "outside" => Area::Outside,
                // A failed check changes nothing.
                _ => return Task::none(),
            };
            // The answer reaches the list as the refresh hands it over:
            // the write that the step of the place's source gives.
            let outcome = match places::answer_area(&applet.changed(|_| {}), &text, area) {
                Some((write, _)) => places::Outcome::Write(write),
                None => places::Outcome::Nothing,
            };
            let applied = applet.apply_places(outcome);
            applet.write_places(applied)
        }
        other => panic!("unknown action {other}"),
    }
}

// Each step of each sequence of the sources, from the files of its start,
// done by presses where the page draws them, with the task of each run to
// its end: the keys that the step writes, in one transaction; whether the
// place and the provider of the current place changed; and after it every
// row with its closed text and its muted part, the three entries of its
// open list with their notes, which is greyed and which is chosen, and the
// value of the item of the source of new places. A press on a greyed
// entry sends nothing and leaves the list open; a press on another entry
// closes the list, and writes `places` alone unless the entry is the
// place's own source. A place added starts at the source of new places.
#[test]
fn each_step_of_each_source_sequence_shows_its_rows_and_writes_its_keys() {
    crate::i18n::testing::english();
    for name in SEQUENCES {
        let case = case(name);
        let mut applet = applet_with(start_of(name, &case["start"]));
        let shown = applet.settings_view();
        assert_eq!(
            rows_value(&shown),
            case["initial"]["rows"],
            "{name} initial"
        );
        let folder = settings_files(&applet);
        for (index, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let label = format!("{name} step {index} {} {}", step["action"], step["arg"]);
            if let Ok(entries) = std::fs::read_dir(&folder) {
                for entry in entries {
                    std::fs::remove_file(entry.unwrap().path()).unwrap();
                }
            }
            let before = applet.refresh.settings().unwrap().clone();
            let task = step_task(&mut applet, step, &label);
            let _ = run_task(task);
            let keys: Vec<&str> = STEP_KEYS
                .into_iter()
                .filter(|k| folder.join(k).exists())
                .collect();
            assert_eq!(json!(keys), step["written"], "{label}");

            let after = applet.refresh.settings().unwrap().clone();
            let place_changed = after.place().map(|p| p.text) != before.place().map(|p| p.text);
            assert_eq!(json!(place_changed), step["place_changed"], "{label}");
            let (was, is) = (places::provider(&before), places::provider(&after));
            let provider_changed = !place_changed && was.is_some() && is != was;
            assert_eq!(json!(provider_changed), step["provider_changed"], "{label}");

            let shown = applet.settings_view();
            assert_eq!(rows_value(&shown), step["after"]["rows"], "{label}");
            let new_source = source_of(&step["after"]["new_place_source"]);
            let shown_at = crate::provider::SOURCE_CHOICES
                .iter()
                .position(|c| *c == new_source);
            assert_eq!(Some(shown.new_place_source.shown), shown_at, "{label}");
            assert!(open_rows(&applet).is_empty(), "{label}");
        }
    }
}

/// A place at the given coordinates with a name, a source and an area.
fn place(
    name: &str,
    latitude: f64,
    longitude: f64,
    source: Option<&str>,
    area: Area,
) -> PlaceEntry {
    PlaceEntry {
        name: Some(name.to_owned()),
        latitude,
        longitude,
        source: source.map(str::to_owned),
        area,
    }
}

/// Denver at the default and inside the US area, current, and London at
/// the default and outside it.
fn denver_and_london() -> Settings {
    Settings {
        latitude: Some(39.74),
        longitude: Some(-104.99),
        place_name: Some("Denver, CO".to_owned()),
        places: vec![
            place("Denver, CO", 39.74, -104.99, None, Area::Inside),
            place(
                "London, England, United Kingdom",
                51.51,
                -0.13,
                None,
                Area::Outside,
            ),
        ],
        ..Settings::default()
    }
}

// A press on the closed list of a row opens it and closes the list of any
// other row, since one list is open at a time. On the list of London,
// outside the US area, the US service is greyed: it has no press, a press
// on it sends nothing, and the list stays open with the default still
// chosen; a press outside then closes it. A press on the chosen entry
// writes nothing and closes the list.
#[test]
fn a_greyed_entry_takes_no_press_and_the_chosen_one_writes_nothing() {
    let mut applet = applet_with(denver_and_london());
    let folder = settings_files(&applet);
    let _ = applet.update(Message::SourcePressed(0));
    assert_eq!(open_rows(&applet), vec![0]);
    let london = applet.settings_view().sources[1].clone();
    let pressed = press_closed(&london, 1);
    let _ = send_one(&mut applet, pressed, |m| {
        matches!(m, Message::SourcePressed(1))
    });
    assert_eq!(open_rows(&applet), vec![1]);

    let london = applet.settings_view().sources[1].clone();
    // The open list has a width of its own, which each entry fills, so
    // that it is drawn with its texts on their lines and every entry
    // takes a press across the list.
    let node = layout_in(settings_ui::source_menu(1, &london.entries), CONTENT_WIDTH);
    let width = node.bounds().width;
    assert!(width >= 200.0, "{width}");
    for part in split(&node).children() {
        assert!(part.bounds().width >= width - 2.0, "{:?}", part.bounds());
    }
    let us = &london.entries[1];
    assert_eq!(us.source, Some(crate::provider::SOURCES[0]));
    assert!(!us.enabled);
    assert!(settings_ui::entry_press(1, us).is_none());
    assert!(press_entry(&london, 1, 1).is_empty());
    assert_eq!(open_rows(&applet), vec![1]);
    let shown = applet.settings_view();
    assert!(shown.sources[1].entries[0].chosen);
    assert!(!shown.sources[1].entries[1].chosen);
    let _ = applet.update(Message::SourceClosed);
    assert!(open_rows(&applet).is_empty());

    let _ = applet.update(Message::SourcePressed(1));
    let london = applet.settings_view().sources[1].clone();
    let pressed = press_entry(&london, 1, 0);
    let task = send_one(&mut applet, pressed, |m| {
        matches!(m, Message::SetSource(1, None))
    });
    let _ = run_task(task);
    assert!(open_rows(&applet).is_empty());
    assert!(!folder.join("places").exists());
}

// London is outside the US area, and its list is open. Should a press on
// its greyed US entry reach the applet anyway, it changes nothing: the
// list stays open, London keeps the default, and nothing is written.
#[test]
fn a_press_on_a_greyed_entry_that_arrives_anyway_writes_nothing() {
    let mut applet = applet_with(denver_and_london());
    let folder = settings_files(&applet);
    let _ = applet.update(Message::SourcePressed(1));
    let task = applet.update(Message::SetSource(1, Some(crate::provider::SOURCES[0])));
    let _ = run_task(task);
    assert_eq!(open_rows(&applet), vec![1]);
    let london = &applet.settings_view().sources[1];
    assert!(london.entries[0].chosen);
    assert_eq!(london.source, None);
    assert!(!folder.join("places").exists());
}

// The open list of London has the US service greyed. A press on that
// entry sends nothing, yet the list takes it: the popover that holds the
// list closes it at any press that no widget of the list took, so a press
// the list let through would close it as if it were a press outside.
#[test]
fn the_open_list_takes_a_press_on_a_greyed_entry_so_it_stays_open() {
    let mut applet = applet_with(denver_and_london());
    let _ = applet.update(Message::SourcePressed(1));
    let london = applet.settings_view().sources[1].clone();
    assert!(!london.entries[1].enabled);
    let menu = || settings_ui::source_menu(1, &london.entries);
    let node = layout_in(menu(), CONTENT_WIDTH);
    let greyed = split(&node).children()[2].bounds().center();
    let (sent, taken) = press(menu(), greyed);
    assert!(sent.is_empty(), "{sent:?}");
    assert!(taken, "the press on the greyed entry went through the list");
}

// Denver, current at the default with its area not known, has its source
// list open while its round runs. The round's point request answers that
// Denver is inside the US area, and the applet takes that change of the
// list from the round, as it does for every round. The row now holds
// another entry, so its list is closed, in the page's state as well as in
// the view: one press on the row opens the list again, rather than only
// closing a list that is no longer shown.
#[test]
fn an_area_answer_from_a_round_closes_the_list_of_its_row() {
    use crate::provider::recorded::{DENVER, DENVER_ALERTS, denver_now};
    let mut pairs = DENVER.to_vec();
    pairs.push(DENVER_ALERTS);
    let providers = crate::provider::Providers::over(
        Box::new(crate::testing::Scenario::new(&pairs)),
        Box::new(crate::testing::Scenario::new(&pairs)),
    );
    let mut core = Core::default();
    core.set_main_window_id(Some(window::Id::unique()));
    let refresh = Refresh::with_providers(providers, None);
    let (mut applet, _) = Sundog::new(core, PanelInputs::default(), refresh);
    let _ = applet.update(Message::Pressed(Rectangle::new(
        Point::new(0.0, 0.0),
        Size::new(40.0, 30.0),
    )));
    let _ = applet.update(Message::Show(Page::Settings));
    let denver = place("Denver, CO", 39.74, -104.99, None, Area::Unknown);
    let settings = Settings {
        latitude: Some(denver.latitude),
        longitude: Some(denver.longitude),
        place_name: denver.name.clone(),
        places: vec![denver],
        ..Settings::default()
    };
    let now = crate::refresh::tests::at(0);
    let load = applet.refresh.settings_changed(settings, now).unwrap();
    let round = applet
        .refresh
        .finished(load.run_at(denver_now()), now)
        .expect("a round follows the read of the disk");
    let _ = applet.update(Message::SourcePressed(0));
    assert_eq!(open_rows(&applet), vec![0]);

    let _ = applet.update(Message::Done(Box::new(round.run_at(denver_now()))));
    assert_eq!(
        applet.refresh.settings().unwrap().places[0].area,
        Area::Inside
    );
    assert!(open_rows(&applet).is_empty());
    assert_eq!(applet.popup.opening().unwrap().settings.open_row(), None);
    let _ = applet.update(Message::SourcePressed(0));
    assert_eq!(open_rows(&applet), vec![0]);
}

// The item of the source of new places lists the default and the two
// providers by their full names, none of them greyed, and shows the value
// of the key. A choice writes that key alone and changes no listed place;
// the source already chosen writes nothing.
#[test]
fn the_source_of_new_places_is_written_alone() {
    crate::i18n::testing::english();
    let mut applet = applet_with(denver_and_london());
    let folder = settings_files(&applet);
    let shown = applet.settings_view();
    // The full names, in order, as the expected files give the entries of
    // a row's open list.
    let entries = &case("choose-source")["initial"]["rows"][0]["entries"];
    let names: Vec<&str> = entries
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(shown.new_place_source.entries, names);
    assert_eq!(shown.new_place_source.shown, 0);
    let other = Some(crate::provider::SOURCES[1]);
    let _ = run_task(applet.update(Message::NewPlaceSource(other)));
    let keys: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(keys, ["new_place_source"]);
    assert_eq!(applet.settings_view().new_place_source.shown, 2);
    assert_eq!(
        applet.refresh.settings().unwrap().places,
        denver_and_london().places
    );

    std::fs::remove_file(folder.join("new_place_source")).unwrap();
    let _ = run_task(applet.update(Message::NewPlaceSource(other)));
    assert!(!folder.join("new_place_source").exists());
}

// The card of adding a place ends with the item of the source of new
// places, under the field of the coordinates: its label is the last text
// but the value of its list.
#[test]
fn new_places_use_is_the_last_row_of_add_a_place() {
    crate::i18n::testing::english();
    let applet = applet_with(denver_and_london());
    let shown = applet.settings_view();
    let texts: Vec<String> = alerts::tests::texts_in(settings_ui::add_place(&shown), CONTENT_WIDTH)
        .into_iter()
        .map(|t| t.content)
        .collect();
    let label = texts.iter().rposition(|t| t == "New places use");
    assert!(label.is_some_and(|at| at + 2 >= texts.len()), "{texts:?}");
}

/// A place of a case of the alert settings: `[name or null, latitude,
/// longitude, source or null, area]`.
fn case_place(value: &Value) -> PlaceEntry {
    let area = match value[4].as_str().unwrap() {
        "Inside" => Area::Inside,
        "Outside" => Area::Outside,
        _ => Area::Unknown,
    };
    PlaceEntry {
        name: value[0].as_str().map(str::to_owned),
        latitude: value[1].as_f64().unwrap(),
        longitude: value[2].as_f64().unwrap(),
        source: value[3].as_str().map(str::to_owned),
        area,
    }
}

/// The settings of a case of the alert settings with `current` as the
/// current place, or none.
fn case_settings(
    row: &std::collections::BTreeMap<String, String>,
    current: Option<usize>,
) -> Settings {
    let list: Value = serde_json::from_str(&row["places"]).unwrap();
    let places: Vec<PlaceEntry> = list.as_array().unwrap().iter().map(case_place).collect();
    let here = current.map(|i| places[i].clone());
    Settings {
        latitude: here.as_ref().map(|p| p.latitude),
        longitude: here.as_ref().map(|p| p.longitude),
        place_name: here.and_then(|p| p.name),
        alerts_with_other_sources: row["switch"] == "true",
        alert_mark: AlertMark::Steady,
        places,
        ..Settings::default()
    }
}

/// The titles of the rows whose closed source list says that the place
/// has no alerts.
fn unsupported_rows(shown: &SettingsView) -> Vec<String> {
    let rows = shown.places.iter().zip(&shown.sources);
    rows.filter(|(_, list)| list.closed_muted.ends_with(NO_ALERTS_SUFFIX))
        .map(|(row, _)| row.title.clone())
        .collect()
}

/// The parts of the item at `item` of the group `Alerts`: its texts, then
/// its control.
fn alerts_item(shown: &SettingsView, item: usize) -> (Element<'static, Message>, Node) {
    let element = || settings_ui::group_rows("Alerts", shown).swap_remove(item).0;
    (element(), layout_in(element(), CONTENT_WIDTH))
}

/// Where a click on the control of `node`, an item of a group, lands.
fn control_of(node: &Node) -> Point {
    split(node).children().last().unwrap().bounds().center()
}

// Each case of the alert settings, with each of its places as the current
// place in turn (with no current place for the empty list): the group
// `Alerts` has the switch first, with its line for its state, and a press
// on it toggles the key, also with no place in My places; then the item
// of the alert mark, enabled or greyed, with the line that names the
// places it serves and those with no alerts; and the rows whose closed
// source list ends with the note that alerts are not supported, the
// others without it. Which place is current changes none of it. A greyed
// item takes no press, so its list does not open, and keeps showing the
// value of the key; an enabled one opens.
#[test]
fn each_alert_case_gives_its_switch_line_mark_line_and_unsupported_rows() {
    crate::i18n::testing::english();
    let switch_label = crate::provider::ALERTS_WITH_OTHER_SOURCES;
    for row in crate::testing::v02::read_tsv("expected/settings/alerts.tsv") {
        let name = &row["case"];
        let count = serde_json::from_str::<Value>(&row["places"])
            .unwrap()
            .as_array()
            .unwrap()
            .len();
        let currents: Vec<Option<usize>> = match count {
            0 => vec![None],
            n => (0..n).map(Some).collect(),
        };
        for current in currents {
            let label = format!("{name} current {current:?}");
            let applet = applet_with(case_settings(&row, current));
            let shown = applet.settings_view();
            let on = row["switch"] == "true";
            assert_eq!(shown.alerts_switch.on, on, "{label}");
            assert_eq!(shown.alerts_switch.line, row["switch_line"], "{label}");
            assert_eq!(shown.alert_mark_item.line, row["mark_line"], "{label}");
            let enabled = row["mark_enabled"] == "true";
            assert_eq!(shown.alert_mark_item.enabled, enabled, "{label}");
            let want: Vec<String> = serde_json::from_str(&row["unsupported_rows"]).unwrap();
            assert_eq!(unsupported_rows(&shown), want, "{label}");

            // The switch comes first and its press toggles the key.
            let rows = settings_ui::group_rows("Alerts", &shown);
            assert_eq!(rows.len(), 2, "{label}");
            let texts: Vec<String> = rows
                .into_iter()
                .flat_map(|(e, _)| alerts::tests::texts_in(e, CONTENT_WIDTH))
                .map(|t| t.content)
                .collect();
            let mark_label = crate::settings::ALERT_MARK_ITEM;
            let mark_at = texts.iter().position(|t| t == mark_label);
            assert_eq!(texts[0], switch_label, "{label}");
            assert_eq!(texts[1], row["switch_line"], "{label}");
            assert_eq!(mark_at, Some(2), "{label}: {texts:?}");
            assert!(texts.contains(&row["mark_line"]), "{label}");
            // A greyed item draws the value itself; the drop-down of an
            // enabled one draws it from its entries.
            assert_eq!(
                shown.alert_mark.entries[shown.alert_mark.shown],
                "Steady (no blink)"
            );
            let value_drawn = texts.iter().any(|t| t == "Steady (no blink)");
            assert!(enabled || value_drawn, "{label}: {texts:?}");
            let (switch, node) = alerts_item(&shown, 0);
            let (sent, _) = press(switch, control_of(&node));
            assert!(
                matches!(sent.as_slice(), [Message::AlertsWithOtherSources(o)] if *o != on),
                "{label}: {sent:?}"
            );

            // A greyed item takes no press; an enabled one opens its list.
            let (mark, node) = alerts_item(&shown, 1);
            let (sent, taken) = press(mark, control_of(&node));
            assert!(sent.is_empty(), "{label}: {sent:?}");
            assert_eq!(taken, enabled, "{label}");
            assert_eq!(
                applet.refresh.settings().unwrap().alert_mark,
                AlertMark::Steady
            );
        }
    }
}

// With no file of the switch's key, as in every config written before it
// existed, the switch is on, and no problem is logged; a file that holds
// `false` turns it off.
#[test]
fn a_missing_switch_key_reads_as_on() {
    let folder = crate::testing::scratch("source-page-switch-missing");
    let (settings, problems) = Settings::read(&folder);
    assert!(settings.alerts_with_other_sources);
    assert!(
        !problems
            .iter()
            .any(|p| p.contains("alerts_with_other_sources")),
        "{problems:?}"
    );
    std::fs::write(folder.join("alerts_with_other_sources"), "false").unwrap();
    assert!(!Settings::read(&folder).0.alerts_with_other_sources);
}

// Denver at the default, Leadville at the other provider and London at
// the default, Denver current, with the switch on: a toggle off writes
// the switch's key alone, in one transaction, and at once, before the
// write has run, the switch shows its other line, the line of the alert
// mark moves Leadville to the places with no alerts, and Leadville's
// closed list says so. A toggle on puts every text back.
#[test]
fn a_toggle_of_the_switch_writes_its_key_alone_and_changes_the_lines_at_once() {
    crate::i18n::testing::english();
    let rows = crate::testing::v02::read_tsv("expected/settings/alerts.tsv");
    let row = |name: &str| rows.iter().find(|r| r["case"] == name).unwrap().clone();
    let (on, off) = (row("mock-switch-on"), row("mock-switch-off"));
    let mut applet = applet_with(case_settings(&on, Some(0)));
    let folder = settings_files(&applet);
    for (state, want) in [(false, &off), (true, &on)] {
        if let Ok(entries) = std::fs::read_dir(&folder) {
            for entry in entries {
                std::fs::remove_file(entry.unwrap().path()).unwrap();
            }
        }
        let task = applet.update(Message::AlertsWithOtherSources(state));
        let shown = applet.settings_view();
        assert_eq!(shown.alerts_switch.on, state);
        assert_eq!(shown.alerts_switch.line, want["switch_line"]);
        assert_eq!(shown.alert_mark_item.line, want["mark_line"]);
        let unsupported: Vec<String> = serde_json::from_str(&want["unsupported_rows"]).unwrap();
        assert_eq!(unsupported_rows(&shown), unsupported);
        assert_eq!(
            applet.refresh.settings().unwrap().alerts_with_other_sources,
            state
        );
        let _ = run_task(task);
        let keys: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(keys, ["alerts_with_other_sources"]);
        assert_eq!(Settings::read(&folder).0.alerts_with_other_sources, state);
    }
}
