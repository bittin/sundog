//! Tests of the settings page: its sections, the current place, the place
//! search and the choice of a result, and how a new place is applied and
//! written.

use super::*;

use super::tests::{
    CONTENT_WIDTH, close_surface, layout_in, leaves, popup_layout, run_task, settings_files,
};
use crate::refresh::tests::{Counting, denver_settings};
use crate::test_provider::Silent;
use crate::testing::{Scenario, expected};
use cosmic::Application;
use std::time::Instant;

/// The URL of the search that a recorded answer answers.
fn search_url(file: &str) -> String {
    crate::testing::recorded(file).meta["url"].clone()
}

/// The applet with the Denver place applied and no job running, whose
/// rounds are counted, and whose geocoder serves `pairs`.
fn applet_with(settings: Settings, pairs: &[(&str, &str)]) -> Sundog {
    let mut applet = applet_showing(crate::provider::sample_model(), settings);
    applet.geocoder = geocoder::recorded(Box::new(Scenario::new(pairs)));
    applet
}

/// The applet with `settings` applied and no job running, whose rounds are
/// counted and give `model`.
fn applet_showing(model: crate::provider::Forecast, settings: Settings) -> Sundog {
    let provider = Arc::new(Counting {
        rounds: std::sync::Mutex::new(0),
        results: vec![Ok(())],
        model: model.clone(),
    });
    let mut core = Core::default();
    core.set_main_window_id(Some(window::Id::unique()));
    let (mut applet, _) = Sundog::new(core, PanelInputs::default(), Refresh::new(provider, None));
    // The applet reads the system's clocks, so the first rounds run at the
    // boot time of now, and the next one is due a whole interval later.
    let now = Clocks::read();
    let load = applet.refresh.settings_changed(settings, now);
    let second = now.boot.as_secs();
    let wall = model.now.unix() - second as i64;
    crate::refresh::tests::drive(&mut applet.refresh, load, second, wall);
    assert!(applet.refresh.idle());
    applet
}

/// Presses the panel button and shows the settings page.
fn open_settings(applet: &mut Sundog) {
    let _ = applet.update(Message::Pressed(Rectangle::new(
        cosmic::iced::Point::new(0.0, 0.0),
        Size::new(40.0, 30.0),
    )));
    let _ = applet.update(Message::Show(Page::Settings));
    assert_eq!(applet.popup.map(|p| p.page), Some(Page::Settings));
}

/// Sends a search of `typed` and gives the job that runs it.
fn search_for(applet: &mut Sundog, typed: &str) -> SearchJob {
    let _ = applet.update(Message::SearchInput(typed.to_owned()));
    applet.search().expect("a search was sent")
}

// The button `Settings` shows the settings page with the sections Place,
// Units and Refresh in order, and `Back` shows the forecast page. With a
// named place the page shows its name and its place text (the place as
// requests send it, such as `39.74,-104.99`), and the coordinates field
// holds the place; with no place it shows `No place set` and an empty
// field. The credit line of the search is shown on the page.
// Typed texts and a search message are gone once the popup closes, by
// Escape, by a press or by the compositor.
#[test]
fn the_settings_page_shows_its_sections_and_the_current_place() {
    let named = Settings {
        place_name: Some("Home".to_owned()),
        ..denver_settings()
    };
    let mut applet = applet_with(named, &[]);
    open_settings(&mut applet);
    let shown = applet.settings_view();
    assert_eq!(shown.sections, ["Place", "Units", "Refresh"]);
    assert_eq!(shown.place, ["Home", "39.74,-104.99"]);
    assert_eq!(shown.coordinates_field, "39.74, -104.99");
    assert_eq!(shown.attribution, applet.geocoder.attribution());
    assert!(shown.attribution.ends_with("(CC BY 4.0)"));
    assert_eq!(shown.search_message, None);

    let _ = applet.update(Message::Show(Page::Forecast));
    assert_eq!(applet.popup.map(|p| p.page), Some(Page::Forecast));

    let mut nowhere = applet_with(Settings::default(), &[]);
    open_settings(&mut nowhere);
    let shown = nowhere.settings_view();
    assert_eq!(shown.place, [view::NO_PLACE]);
    assert_eq!(shown.coordinates_field, "");

    // Typed texts and a message, then a close and a reopening, for each
    // way the popup closes: Escape, a press of the panel button, and the
    // compositor ending the popup after a click outside it.
    for close in Close::ALL {
        let _ = applet.update(Message::Show(Page::Settings));
        let _ = applet.update(Message::SearchInput("D".to_owned()));
        let _ = applet.update(Message::CoordinatesInput("1, 2".to_owned()));
        let _ = applet.update(Message::Search);
        assert_eq!(
            applet.settings_view().search_message.as_deref(),
            Some(page::TOO_SHORT)
        );
        close.apply(&mut applet);
        assert!(applet.popup.is_none(), "{close:?}");
        open_settings(&mut applet);
        let shown = applet.settings_view();
        assert_eq!(shown.search_field, "", "{close:?}");
        assert_eq!(shown.search_message, None, "{close:?}");
        assert_eq!(shown.coordinates_field, "39.74, -104.99", "{close:?}");
    }
}

/// The ways the open popup closes.
#[derive(Clone, Copy, Debug)]
enum Close {
    Escape,
    Press,
    Compositor,
}

impl Close {
    const ALL: [Close; 3] = [Close::Escape, Close::Press, Close::Compositor];

    /// Closes the open popup this way.
    fn apply(self, applet: &mut Sundog) {
        let id = applet.popup.expect("the popup is open").id;
        match self {
            Close::Escape => {
                let _ = applet.update(Message::Escape(id));
            }
            Close::Press => {
                let _ = applet.update(Message::Pressed(Rectangle::default()));
            }
            Close::Compositor => close_surface(applet, id),
        }
    }
}

// `Denver` with the recorded Denver answer lists its 10 results in the
// order of the answer, each with its label and place text. Choosing the
// first applies the name `Denver, Colorado, United States` with the
// coordinates as received, in one change that starts one round; the list
// and the search field are cleared and the page shows the new place. The
// task of the choice writes that place to the files.
#[test]
fn a_chosen_result_becomes_the_place_with_its_name() {
    let denver = search_url("geo/live/denver");
    let mut applet = applet_with(denver_settings(), &[(denver.as_str(), "geo/live/denver")]);
    open_settings(&mut applet);
    let search = search_for(&mut applet, "Denver");
    assert_eq!(
        applet.settings_view().search_message.as_deref(),
        Some(geocoder::SEARCHING)
    );
    let _ = applet.update(search.run());

    let want = expected("expected/geo/outcomes/denver.json");
    let want: Vec<(String, String)> = want["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let text = |k: &str| r[k].as_str().unwrap().to_owned();
            (text("label"), text("place"))
        })
        .collect();
    let shown = applet.settings_view();
    assert_eq!(shown.results.len(), 10);
    assert_eq!(shown.results, want);
    assert_eq!(shown.search_message, None);

    let task = applet.update(Message::Choose(0));
    assert!(!applet.refresh.idle(), "the new place started no round");
    let settings = applet.refresh.settings().unwrap();
    assert_eq!(settings.latitude, Some(39.73915));
    assert_eq!(settings.longitude, Some(-104.9847));
    let shown = applet.settings_view();
    assert_eq!(shown.results, []);
    assert_eq!(shown.search_field, "");
    assert_eq!(shown.search_message, None);
    assert_eq!(
        shown.place,
        ["Denver, Colorado, United States", "39.74,-104.98"]
    );
    assert_eq!(shown.coordinates_field, "39.74, -104.98");
    assert_eq!(
        applet.forecast_view().header.place,
        "Denver, Colorado, United States"
    );

    // The task that the choice returned writes the place to the files and
    // runs the one round of the new place.
    let sent = run_task(task);
    assert_eq!(rounds_in(&sent), 1);
    let written = written(&applet);
    assert_eq!(written.latitude, Some(39.73915));
    assert_eq!(written.longitude, Some(-104.9847));
    assert_eq!(
        written.place_name(),
        Some("Denver, Colorado, United States")
    );
}

/// The settings as the files of the applet's config folder hold them.
fn written(applet: &Sundog) -> Settings {
    Settings::read(&settings_files(applet)).0
}

/// How many rounds ended among the messages that a task sent.
fn rounds_in(sent: &[(Duration, Message)]) -> usize {
    sent.iter()
        .filter(|(_, message)| matches!(message, Message::Done(_)))
        .count()
}

// Two searches sent in a row: whatever order their answers arrive in,
// only the answer of the second is shown, and the first is dropped. An
// answer that arrives after the popup closed, by a press or by the
// compositor, is dropped too.
#[test]
fn only_the_last_search_is_shown() {
    let (denver, paris) = (search_url("geo/live/denver"), search_url("geo/live/paris"));
    let pairs = [
        (denver.as_str(), "geo/live/denver"),
        (paris.as_str(), "geo/live/paris"),
    ];
    for second_first in [false, true] {
        let mut applet = applet_with(denver_settings(), &pairs);
        open_settings(&mut applet);
        let first = search_for(&mut applet, "Denver").run();
        let second = search_for(&mut applet, "Paris").run();
        let answers = if second_first {
            [second, first]
        } else {
            [first, second]
        };
        for answer in answers {
            let _ = applet.update(answer);
        }
        let shown = applet.settings_view();
        assert!(
            shown.results[0].0.starts_with("Paris"),
            "{second_first}: {:?}",
            shown.results[0]
        );
    }

    for close in [Close::Press, Close::Compositor] {
        let mut applet = applet_with(denver_settings(), &pairs);
        open_settings(&mut applet);
        let late = search_for(&mut applet, "Denver").run();
        close.apply(&mut applet);
        open_settings(&mut applet);
        let _ = applet.update(late);
        let shown = applet.settings_view();
        assert_eq!(shown.results, [], "{close:?}");
        assert_eq!(shown.search_message, None, "{close:?}");
    }
}

// With a place search that never answers, sending a search returns at
// once: the request runs off the update, which only shows `Searching…`.
#[test]
fn sending_a_search_never_waits() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut applet = applet_with(denver_settings(), &[]);
        applet.geocoder = geocoder::recorded(Box::new(Silent));
        open_settings(&mut applet);
        let _ = applet.update(Message::SearchInput("Denver".to_owned()));
        let start = Instant::now();
        let _ = applet.update(Message::Search);
        let _ = applet.view_window(applet.popup.unwrap().id);
        let took = start.elapsed();
        sender
            .send((took, applet.settings_view().search_message))
            .unwrap();
    });
    let (took, message) = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("sending a search waited on the network");
    assert!(took < Duration::from_millis(100), "{took:?}");
    assert_eq!(message.as_deref(), Some(geocoder::SEARCHING));
}

// A new place text starts one round; the same place text with other
// decimals, or a new name alone, starts none, keeps the forecast already
// shown and changes only the place line.
#[test]
fn only_a_new_place_text_starts_a_round() {
    let mut applet = applet_with(denver_settings(), &[]);
    let shown = applet.refresh.model().map(|model| model.now);
    assert!(shown.is_some(), "the first rounds made a model");
    let same_text = Settings {
        latitude: Some(39.741),
        place_name: Some("Home".to_owned()),
        ..denver_settings()
    };
    let job = applet.apply_settings(same_text);
    assert!(job.is_none() && applet.refresh.idle());
    assert_eq!(applet.forecast_view().header.place, "Home");
    assert_eq!(applet.refresh.model().map(|model| model.now), shown);

    let elsewhere = Settings {
        latitude: Some(39.25),
        longitude: Some(-106.29),
        ..denver_settings()
    };
    let job = applet.apply_settings(elsewhere);
    assert!(job.is_some());
}

// Keys written one by one by another writer reach the applet as one
// reading of the watch each, within 300 ms. Nothing is applied until the
// watch has seen no change for that time: each reading's wait, run on a
// paused clock, ends 300 ms after it. Then the last reading is applied
// once, with one round, and the waits of the earlier readings apply
// nothing. A reading equal to the applet's state is no change.
#[test]
fn keys_written_one_by_one_are_applied_once() {
    let mut applet = applet_with(denver_settings(), &[]);
    let leadville = Settings {
        latitude: Some(39.25),
        longitude: Some(-106.29),
        place_name: Some("Leadville".to_owned()),
        ..denver_settings()
    };
    let readings = [
        Settings {
            latitude: leadville.latitude,
            ..denver_settings()
        },
        Settings {
            latitude: leadville.latitude,
            longitude: leadville.longitude,
            ..denver_settings()
        },
        leadville.clone(),
    ];
    // Each reading gives a task that waits out the quiet time and then
    // sends the message that applies it, which says which reading it ends.
    let mut settled = Vec::new();
    for reading in readings {
        let task = applet.update(Message::Watched(reading));
        assert_eq!(applet.refresh.settings(), Some(&denver_settings()));
        settled.push(quiet_time_of(task));
    }
    let last = settled.pop().unwrap();
    for message in settled {
        let _ = applet.update(message);
        assert_eq!(applet.refresh.settings(), Some(&denver_settings()));
        assert!(applet.refresh.idle());
    }
    let _ = applet.update(last);
    assert_eq!(applet.refresh.settings(), Some(&leadville));
    assert!(!applet.refresh.idle(), "the new place started no round");
    let job = applet.refresh.running_job();

    // The same values again, as the watch reads the applet's own write.
    let task = applet.update(Message::Watched(leadville.clone()));
    let _ = applet.update(quiet_time_of(task));
    assert_eq!(applet.refresh.running_job(), job);
}

/// Runs the task that a reading of the watch gave, and gives the one
/// message it sends, after checking that it came 300 ms after the
/// reading and not before.
fn quiet_time_of(task: Task<Message>) -> Message {
    let mut sent = run_task(task);
    assert_eq!(sent.len(), 1, "{sent:?}");
    let (after, message) = sent.remove(0);
    assert_eq!(after, Duration::from_millis(300), "{message:?}");
    assert!(matches!(message, Message::Settled(_)), "{message:?}");
    message
}

// A place chosen while the settings folder cannot be written: the applet
// keeps the place it applied, the write gives one log line that names the
// transaction, and neither page shows a message. A plain file stands where
// the folder belongs, so the folder can be neither made nor written. A
// folder without write permission would not do: the offline build of the
// source archive runs as root of a user namespace, which may write there.
#[test]
fn a_write_that_fails_keeps_the_applied_place() {
    let denver = search_url("geo/live/denver");
    let mut applet = applet_with(denver_settings(), &[(denver.as_str(), "geo/live/denver")]);
    let folder = settings_files(&applet);
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    std::fs::write(&folder, "").unwrap();

    open_settings(&mut applet);
    let search = search_for(&mut applet, "Denver");
    let _ = applet.update(search.run());
    let _ = run_task(applet.update(Message::Choose(0)));
    // The log of a test is kept per thread, and the task wrote on a thread
    // of its own, so the same write runs once more here to count its lines.
    crate::take_logged();
    PlaceWrite {
        latitude: 39.73915,
        longitude: -104.9847,
        place_name: Some("Denver, Colorado, United States".to_owned()),
    }
    .run(&applet.config_folder);
    let logged = crate::take_logged();

    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(logged[0].contains("transaction"), "{logged:?}");
    assert_eq!(std::fs::read(&folder).unwrap(), b"");
    let settings = applet.refresh.settings().unwrap();
    assert_eq!(
        settings.place_name(),
        Some("Denver, Colorado, United States")
    );
    assert_eq!(applet.settings_view().search_message, None);
    assert_eq!(
        applet.forecast_view().message.as_deref(),
        Some(view::WAITING)
    );
}

/// Writes a named Denver to the applet's config folder as its earlier
/// place, and gives the folder of the key files.
fn write_denver(applet: &Sundog) -> std::path::PathBuf {
    PlaceWrite {
        latitude: 39.7392,
        longitude: -104.9903,
        place_name: Some("Denver, Colorado, United States".to_owned()),
    }
    .run(&applet.config_folder);
    settings_files(applet)
}

/// Denver with the name that the search gives it.
fn named_denver() -> Settings {
    Settings {
        place_name: Some("Denver, Colorado, United States".to_owned()),
        ..denver_settings()
    }
}

// Coordinates of another place, typed with a Unicode minus sign, are
// applied at once with no name and start one round: the page shows the
// new place and fills the field from it. The task of `Use` writes the two
// coordinates as typed and a name of `None`, which replaces the old name
// in the files.
#[test]
fn typed_coordinates_of_a_new_place_are_written_without_a_name() {
    let mut applet = applet_with(named_denver(), &[]);
    let files = write_denver(&applet);
    open_settings(&mut applet);
    let _ = applet.update(Message::CoordinatesInput(
        "39.2508, \u{2212}106.2925".to_owned(),
    ));
    let task = applet.update(Message::UseCoordinates);
    assert!(!applet.refresh.idle(), "the new place started no round");
    let settings = applet.refresh.settings().unwrap();
    assert_eq!(settings.latitude, Some(39.2508));
    assert_eq!(settings.longitude, Some(-106.2925));
    assert_eq!(settings.place_name, None);
    let shown = applet.settings_view();
    assert_eq!(shown.place[1], "39.25,-106.29");
    assert_eq!(shown.coordinates_field, "39.25, -106.29");
    assert_eq!(shown.coordinates_message, None);

    let sent = run_task(task);
    assert_eq!(rounds_in(&sent), 1);
    let read = written(&applet);
    assert_eq!(read.latitude, Some(39.2508));
    assert_eq!(read.longitude, Some(-106.2925));
    assert_eq!(read.place_name, None);
    assert_eq!(
        std::fs::read_to_string(files.join("place_name")).unwrap(),
        "None"
    );
}

// `Use` on the field as the page filled it, or on any text with the
// current place text, changes nothing: no write, no round, and the name
// found by the search stays. A refused text shows its message under the
// field and changes nothing either; the next text that reads clears it.
#[test]
fn coordinates_of_the_current_place_write_nothing() {
    let mut applet = applet_with(named_denver(), &[]);
    open_settings(&mut applet);
    assert_eq!(applet.settings_view().coordinates_field, "39.74, -104.99");
    assert!(applet.use_coordinates().is_none());
    let sent = run_task(applet.update(Message::UseCoordinates));
    assert_eq!(rounds_in(&sent), 0);
    assert!(!settings_files(&applet).exists(), "`Use` wrote the files");

    for typed in ["1e1, 2", "39.74, 181", "39.7449,-104.9851"] {
        let _ = applet.update(Message::CoordinatesInput(typed.to_owned()));
        assert!(applet.use_coordinates().is_none(), "{typed}");
        assert_eq!(applet.refresh.settings(), Some(&named_denver()), "{typed}");
        assert!(applet.refresh.idle(), "{typed}");
    }
    let _ = applet.update(Message::CoordinatesInput("1e1, 2".to_owned()));
    let _ = applet.update(Message::UseCoordinates);
    assert_eq!(
        applet.settings_view().coordinates_message,
        Some(page::COORDINATES_FORM)
    );
    let _ = applet.update(Message::CoordinatesInput("39.74,-104.99".to_owned()));
    let _ = applet.update(Message::UseCoordinates);
    let shown = applet.settings_view();
    assert_eq!(shown.coordinates_message, None);
    assert_eq!(shown.place[0], "Denver, Colorado, United States");
    assert_eq!(applet.refresh.settings(), Some(&named_denver()));
}

// Each entry of the unit's list, the system's among them, is applied at
// once and its task writes the key `unit` with the entry's value: the
// panel text and the forecast page change to the unit that applies, the
// list shows the entry, and no round starts. The system gives Celsius
// here, so that its entry changes the texts after the Fahrenheit one.
#[test]
fn each_unit_choice_is_written_and_changes_the_texts_at_once() {
    let mut applet = applet_with(denver_settings(), &[]);
    applet.refresh.set_system(System {
        unit: Unit::Celsius,
        ..System::default()
    });
    applet.wall = || crate::provider::sample_model().now;
    open_settings(&mut applet);
    let now = crate::provider::sample_model().now;
    let files = write_denver(&applet);

    for (index, suffix, file) in [
        (2, "°C", "Celsius"),
        (1, "°F", "Fahrenheit"),
        (0, "°C", "System"),
    ] {
        let unit = page::UNIT_SETTINGS[index];
        let task = applet.update(Message::Unit(unit));
        assert!(applet.refresh.idle(), "{unit:?} started a round");
        assert_eq!(applet.refresh.settings().unwrap().unit, unit);
        assert_eq!(applet.settings_view().unit.shown, index);
        let panel = view::panel(&applet.refresh.view_state(), now);
        assert!(panel.text.ends_with(suffix), "{}", panel.text);
        // The large temperature is the one text of the page with the
        // unit's letter; the strip and the days leave it out.
        let forecast = applet.forecast_view();
        let current = forecast.current.expect("the page has a forecast");
        assert!(current.temperature.ends_with(suffix));
        let sent = run_task(task);
        assert_eq!(rounds_in(&sent), 0, "{unit:?} started a round");
        assert_eq!(std::fs::read_to_string(files.join("unit")).unwrap(), file);
    }
}

// A choice of interval is applied at once and its task writes the key
// `refresh_minutes`; the list then shows it as chosen. A value
// written by hand between the usual choices is listed among them.
#[test]
fn a_refresh_choice_is_written_and_shown() {
    let mut applet = applet_with(denver_settings(), &[]);
    open_settings(&mut applet);
    let shown = applet.settings_view();
    assert_eq!(shown.refresh_choices, page::REFRESH_CHOICES);
    assert_eq!(shown.refresh_shown, 15);

    let files = write_denver(&applet);
    let task = applet.update(Message::RefreshMinutes(60));
    assert_eq!(applet.refresh.settings().unwrap().refresh_minutes, 60);
    assert_eq!(applet.settings_view().refresh_shown, 60);
    let _ = run_task(task);
    assert_eq!(
        std::fs::read_to_string(files.join("refresh_minutes")).unwrap(),
        "60"
    );

    let _ = applet.apply_settings(Settings {
        refresh_minutes: 90,
        ..denver_settings()
    });
    let shown = applet.settings_view();
    assert_eq!(shown.refresh_choices, [5, 10, 15, 30, 60, 90, 120]);
    assert_eq!(shown.refresh_shown, 90);
    let _ = applet.update(Message::RefreshMinutes(5));
    assert_eq!(applet.settings_view().refresh_shown, 5);
}

// While the settings page is shown with a typed search and its results,
// another writer changes the place, its name, the unit and the interval.
// After the watch's quiet time the page shows the new place, the field
// holds its coordinates, and the unit and interval are the new ones; the
// search field and the results stay. A later change of the unit alone
// keeps a text typed in the coordinates field.
#[test]
fn a_change_by_another_writer_updates_the_open_page() {
    let denver = search_url("geo/live/denver");
    let mut applet = applet_with(named_denver(), &[(denver.as_str(), "geo/live/denver")]);
    open_settings(&mut applet);
    let search = search_for(&mut applet, "Denver");
    let _ = applet.update(search.run());
    assert_eq!(applet.settings_view().results.len(), 10);

    let leadville = Settings {
        latitude: Some(39.2508),
        longitude: Some(-106.2925),
        unit: UnitSetting::Celsius,
        refresh_minutes: 60,
        place_name: Some("Leadville, Colorado, United States".to_owned()),
        ..Settings::default()
    };
    let _ = applet.update(Message::Watched(leadville.clone()));
    let _ = applet.update(Message::Settled(applet.last_watched));
    let shown = applet.settings_view();
    assert_eq!(
        shown.place,
        ["Leadville, Colorado, United States", "39.25,-106.29"]
    );
    assert_eq!(shown.coordinates_field, "39.25, -106.29");
    assert_eq!(shown.unit.shown, 2);
    assert_eq!(shown.refresh_shown, 60);
    assert_eq!(shown.search_field, "Denver");
    assert_eq!(shown.results.len(), 10);
    assert_eq!(applet.popup.map(|p| p.page), Some(Page::Settings));

    let _ = applet.update(Message::CoordinatesInput("39.5, -106".to_owned()));
    let fahrenheit = Settings {
        unit: UnitSetting::Fahrenheit,
        ..leadville
    };
    let _ = applet.update(Message::Watched(fahrenheit));
    let _ = applet.update(Message::Settled(applet.last_watched));
    let shown = applet.settings_view();
    assert_eq!(shown.unit.shown, 1);
    assert_eq!(shown.coordinates_field, "39.5, -106");
}

// After a search for Denver the settings page is drawn with its 10
// results. In the section Place each result is one button as wide as the
// page, holding two lines, its label above its place text, between the
// search row and the credit line of the search. In the popup the page
// takes the popup's largest height: the top row with `Back` stays whole
// at the top, and the list scrolls in the room below it, inside the
// padding.
#[test]
fn the_result_list_is_drawn_as_one_wide_button_for_each_place() {
    let denver = search_url("geo/live/denver");
    let mut applet = applet_with(denver_settings(), &[(denver.as_str(), "geo/live/denver")]);
    open_settings(&mut applet);
    let answer = search_for(&mut applet, "Denver").run();
    let _ = applet.update(answer);
    let _ = applet.view_window(applet.popup.unwrap().id);
    let shown = applet.settings_view();
    assert_eq!(shown.results.len(), 10);

    let section = layout_in(place_section(&shown), CONTENT_WIDTH);
    let parts = section.children();
    let first = shown.place.len() + 1;
    assert_eq!(parts.len(), first + shown.results.len() + 2);
    for result in &parts[first..first + shown.results.len()] {
        assert_eq!(result.bounds().width, CONTENT_WIDTH);
        let lines = leaves(result);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].y >= lines[0].y + lines[0].height, "{lines:?}");
        assert!(
            lines
                .iter()
                .all(|line| line.x + line.width <= CONTENT_WIDTH)
        );
    }

    let (size, list) = popup_layout(settings_page(shown, &popup::AlertsView::default()));
    assert_eq!(size.height, POPUP_MAX_HEIGHT);
    assert_eq!(list.y, POPUP_PADDING + TOP_ROW + POPUP_SPACING);
    assert!(list.y + list.height <= POPUP_MAX_HEIGHT - POPUP_PADDING);
}

/// The Denver forecast at the place of the tooltip's cases, with clear
/// skies and 0.6 in of snow, so that its tooltip holds a sunrise time and
/// its snow amount a decimal mark.
fn clear_denver() -> (crate::provider::Forecast, Settings) {
    let mut model = crate::provider::sample_model();
    let current = model.current.as_mut().unwrap();
    current.condition = crate::provider::Condition::from_name("clear").unwrap();
    current.snow_mm = Some(15.24);
    let settings = Settings {
        latitude: Some(39.74),
        longitude: Some(-104.99),
        ..Settings::default()
    };
    (model, settings)
}

/// The tooltip case of the expected table that is named `name`.
fn tooltip_case(name: &str) -> serde_json::Value {
    let cases = crate::testing::v02::expected("expected/panel/tooltip.json");
    let case = cases.as_array().unwrap().iter().find(|c| c["case"] == name);
    case.expect("the case is in the table").clone()
}

/// The times of the hours of the forecast page, `Now` left out.
fn hour_times(applet: &Sundog) -> Vec<String> {
    let page = applet.forecast_view();
    let times = page.hourly.iter().map(|hour| hour.time.clone());
    times.filter(|time| time != popup::NOW).collect()
}

/// The value of the snow tile of the forecast page.
fn snow_tile(applet: &Sundog) -> String {
    let page = applet.forecast_view();
    let current = page.current.expect("the page has a forecast");
    let tile = current.tiles.iter().find(|tile| tile.label == "Snow");
    tile.expect("the page has a snow tile").value.clone()
}

// Each row of the table of choices for the unit, the clock and the
// decimal mark, with the system value of the row and the key's value set
// as another writer would: the settings page shows the row's entries in
// order, the first saying what the system gives, and the row's entry as
// chosen, and the value that applies is the row's. Each configured value
// of the table of intervals gives its list in `Refresh every`. A choice
// of the clock and of the decimal mark then writes its key with its value
// and changes the times and the snow amount of the forecast page and the
// tooltip's sunrise at once, with no round; so does a choice of interval
// on the page.
#[test]
fn each_choice_shows_its_entries_and_applies_at_once() {
    let (model, settings) = clear_denver();
    let mut applet = applet_showing(model, settings.clone());
    applet.wall = super::tests::test_wall;
    let now = super::tests::at(
        tooltip_case("denver-clear-sunrise")["input"]["now"]
            .as_str()
            .unwrap(),
    );
    super::tests::set_wall(now);
    open_settings(&mut applet);

    for row in crate::testing::v02::read_tsv("expected/settings/choices.tsv") {
        let (key, config, system) = (&row["setting"], &row["config"], &row["system"]);
        let mut values = System::default();
        let mut changed = settings.clone();
        let (shown, applied) = match key.as_str() {
            "unit" => {
                values.unit = if system == "celsius" {
                    Unit::Celsius
                } else {
                    Unit::Fahrenheit
                };
                changed.unit = ron::from_str(config).unwrap();
                applet.refresh.set_system(values);
                let _ = applet.apply_settings(changed);
                let applied = match applet.refresh.unit() {
                    Unit::Fahrenheit => "fahrenheit",
                    Unit::Celsius => "celsius",
                };
                (applet.settings_view().unit, applied)
            }
            "clock" => {
                values.clock = if system == "24" {
                    popup::Clock::TwentyFour
                } else {
                    popup::Clock::Twelve
                };
                changed.clock = ron::from_str(config).unwrap();
                applet.refresh.set_system(values);
                let _ = applet.apply_settings(changed);
                let applied = match applet.refresh.clock() {
                    popup::Clock::Twelve => "12",
                    popup::Clock::TwentyFour => "24",
                };
                (applet.settings_view().clock, applied)
            }
            "decimal_mark" => {
                values.decimal_mark = if system == "comma" {
                    popup::DecimalMark::Comma
                } else {
                    popup::DecimalMark::Point
                };
                changed.decimal_mark = ron::from_str(config).unwrap();
                applet.refresh.set_system(values);
                let _ = applet.apply_settings(changed);
                let applied = match applet.refresh.decimal_mark() {
                    popup::DecimalMark::Point => "point",
                    popup::DecimalMark::Comma => "comma",
                };
                (applet.settings_view().decimal_mark, applied)
            }
            other => panic!("unknown setting {other}"),
        };
        let name = format!("{key} {config} {system}");
        assert_eq!(shown.entries.join(" | "), row["entries"], "{name}");
        assert_eq!(shown.shown.to_string(), row["shown"], "{name}");
        assert_eq!(applied, row["applied"], "{name}");
    }

    for row in crate::testing::v02::read_tsv("expected/settings/intervals.tsv") {
        let minutes: u32 = row["config"].parse().unwrap();
        let _ = applet.apply_settings(Settings {
            refresh_minutes: minutes,
            ..settings.clone()
        });
        let shown = applet.settings_view();
        let texts: Vec<String> = shown
            .refresh_choices
            .iter()
            .map(|m| page::minutes_text(*m))
            .collect();
        assert_eq!(texts.join(", "), row["options"], "{minutes}");
        assert_eq!(
            page::minutes_text(shown.refresh_shown),
            row["selected"],
            "{minutes}"
        );
    }

    let _ = applet.apply_settings(settings.clone());
    applet.refresh.set_system(System::default());
    let files = write_denver(&applet);
    let twelve = (hour_times(&applet), applet.panel_view(now).tooltip);
    assert!(
        twelve.0.iter().all(|time| time.ends_with('M')),
        "{twelve:?}"
    );
    assert_eq!(snow_tile(&applet), "0.6 in");

    let steps = [
        (
            Message::Clock(ClockSetting::TwentyFourHour),
            "clock",
            "TwentyFourHour",
        ),
        (
            Message::DecimalMark(DecimalMarkSetting::Comma),
            "decimal_mark",
            "Comma",
        ),
        (Message::RefreshMinutes(30), "refresh_minutes", "30"),
    ];
    for (message, key, file) in steps {
        let task = applet.update(message);
        assert!(applet.refresh.idle(), "{key} started a round");
        let sent = run_task(task);
        assert_eq!(rounds_in(&sent), 0, "{key} started a round");
        assert_eq!(std::fs::read_to_string(files.join(key)).unwrap(), file);
    }
    let shown = applet.settings_view();
    assert_eq!(
        (
            shown.clock.shown,
            shown.decimal_mark.shown,
            shown.refresh_shown
        ),
        (2, 2, 30)
    );
    let times = hour_times(&applet);
    assert_eq!(times.len(), twelve.0.len());
    assert!(
        times
            .iter()
            .all(|time| time.len() == 5 && time.as_bytes()[2] == b':'),
        "{times:?}"
    );
    assert_eq!(snow_tile(&applet), "0,6 in");
    let tooltip = applet.panel_view(now).tooltip;
    assert_ne!(tooltip, twelve.1);
}

// The tooltip of the clear Denver forecast at its sunrise, with the clock
// set to 12 hours and then to 24, is the case `denver-clear-sunrise` and
// then `denver-clear-sunrise-24-hour` of the table of tooltips, line by
// line: the sunrise time follows the setting at once. No other line of the
// tooltip changes with the clock, and none changes with the decimal mark,
// since the tooltip shows no snow amount. With the clock on the system's
// and the system on 24 hours, the tooltip is the 24-hour one.
#[test]
fn the_sunrise_time_of_the_tooltip_follows_the_clock_setting() {
    let (model, settings) = clear_denver();
    let mut applet = applet_showing(model, settings);
    applet.wall = super::tests::test_wall;
    let lines = |name: &str| -> Vec<String> {
        let case = tooltip_case(name);
        let lines = case["lines"].as_array().unwrap();
        lines
            .iter()
            .map(|line| line.as_str().unwrap().to_owned())
            .collect()
    };
    // The two cases differ in their clock alone.
    let mut input = tooltip_case("denver-clear-sunrise")["input"].clone();
    assert_eq!(input["clock"], "12");
    input["clock"] = "24".into();
    assert_eq!(input, tooltip_case("denver-clear-sunrise-24-hour")["input"]);
    let now = super::tests::at(input["now"].as_str().unwrap());
    super::tests::set_wall(now);

    let tooltip = |applet: &mut Sundog, clock, mark| {
        let _ = applet.update(Message::Clock(clock));
        let _ = applet.update(Message::DecimalMark(mark));
        applet.panel_view(now).tooltip
    };
    let twelve = tooltip(
        &mut applet,
        ClockSetting::TwelveHour,
        DecimalMarkSetting::Point,
    );
    assert_eq!(twelve, lines("denver-clear-sunrise"));
    let twenty_four = tooltip(
        &mut applet,
        ClockSetting::TwentyFourHour,
        DecimalMarkSetting::Point,
    );
    assert_eq!(twenty_four, lines("denver-clear-sunrise-24-hour"));
    let differing: Vec<usize> = (0..twelve.len())
        .filter(|i| twelve[*i] != twenty_four[*i])
        .collect();
    assert_eq!(differing, [1]);
    for mark in [DecimalMarkSetting::Comma, DecimalMarkSetting::System] {
        assert_eq!(
            tooltip(&mut applet, ClockSetting::TwelveHour, mark),
            twelve,
            "{mark:?}"
        );
        assert_eq!(
            tooltip(&mut applet, ClockSetting::TwentyFourHour, mark),
            twenty_four,
            "{mark:?}"
        );
    }

    applet.refresh.set_system(System {
        clock: popup::Clock::TwentyFour,
        ..System::default()
    });
    assert_eq!(
        tooltip(
            &mut applet,
            ClockSetting::System,
            DecimalMarkSetting::System
        ),
        twenty_four
    );
}

// Each entry of the list `Alert mark on the panel`, with a severe alert
// that is active and not read: the choice writes the key `alert_mark` as
// the name of its value, never the words of the entry, reads back as that
// value, shows as chosen, and the panel's frames are at once those of the
// table of marks for that setting, with no round.
#[test]
fn each_alert_mark_choice_is_written_as_its_value_and_the_frames_follow() {
    let mut applet = applet_with(denver_settings(), &[]);
    let fetched = super::tests::at("2026-11-24T20:36:49Z");
    applet.wall = super::tests::test_wall;
    super::tests::set_wall(fetched);
    let alerts =
        crate::provider::sample_alerts_v02("alerts/live/ocean-shores-several.json", fetched);
    applet.refresh.hold_alerts(Some(alerts), None);
    open_settings(&mut applet);
    let files = write_denver(&applet);
    let marks = crate::testing::v02::read_tsv("expected/panel/mark.tsv");

    for (index, case) in [(1, "steady-new"), (2, "off-new"), (0, "severe-new")] {
        let row = marks.iter().find(|row| row["case"] == case).unwrap();
        let value = page::ALERT_MARKS[index];
        let task = applet.update(Message::AlertMark(value));
        let sent = run_task(task);
        assert_eq!(rounds_in(&sent), 0, "{case}");
        let written = std::fs::read_to_string(files.join("alert_mark")).unwrap();
        assert_eq!(written, row["setting"], "{case}");
        assert_eq!(
            ron::from_str::<AlertMark>(&written).unwrap(),
            value,
            "{case}"
        );
        assert_eq!(
            applet.refresh.settings().unwrap().alert_mark,
            value,
            "{case}"
        );
        let shown = applet.settings_view().alert_mark;
        assert_eq!(shown.entries, ["Slow blink", "Steady", "Off"]);
        assert_eq!(shown.shown, index, "{case}");
        let mark: serde_json::Value = serde_json::from_str(&row["mark"]).unwrap();
        let frames = applet
            .mark_frames(fetched)
            .expect("a severe alert is active");
        assert_eq!(frames.name(), mark["frames"], "{case}");
    }
}

/// The applet showing the alert case `several` of the 0.2 view cases at
/// Ocean Shores, whose forecast names the zone of the case, with the popup
/// open on the forecast page.
fn ocean_shores_applet(clock: ClockSetting) -> (Sundog, serde_json::Value) {
    let input = crate::testing::v02::expected("expected/alerts/view/several.json")["input"].clone();
    let mut model = crate::provider::sample_model();
    model.time_zone = Some(input["time_zone"].as_str().unwrap().to_owned());
    let settings = Settings {
        latitude: Some(46.97),
        longitude: Some(-124.16),
        clock,
        ..Settings::default()
    };
    let mut applet = applet_showing(model, settings);
    let fetched = super::tests::at(input["fetched_at"].as_str().unwrap());
    applet.wall = super::tests::test_wall;
    super::tests::set_wall(super::tests::at(input["now"].as_str().unwrap()));
    let alerts = crate::provider::sample_alerts_v02(input["answer"].as_str().unwrap(), fetched);
    applet.refresh.hold_alerts(Some(alerts), None);
    let _ = applet.update(Message::Pressed(Rectangle::new(
        cosmic::iced::Point::new(0.0, 0.0),
        Size::new(40.0, 30.0),
    )));
    (applet, input)
}

/// Whether the alert block of the open popup equals the alert block of
/// the view case `name`, field by field; the differences otherwise.
fn alert_block_differences(applet: &Sundog, name: &str) -> Vec<String> {
    let case = crate::testing::v02::expected(&format!("expected/alerts/view/{name}.json"));
    let got = crate::testing::to_json(&super::tests::page_of(applet).alerts);
    let mut out = Vec::new();
    crate::testing::differences(&got, &case["alerts"], "$", &mut out);
    out
}

// With the clock set to 24 hours, the alert cards of the open popup equal
// the view case `several-24-hour` field by field, and with 12 hours the
// case `several`. A change of the setting while the popup is open changes
// the times at the next computation of the page. With the clock on the
// system's, the panel clock's switch decides: when its watch reports the
// 24-hour clock, the cards are those of `several-24-hour` with no restart
// and no round, and when it reports 12 hours again, those of `several`.
#[test]
fn the_alert_times_follow_the_clock_setting() {
    let (mut applet, input) = ocean_shores_applet(ClockSetting::TwentyFourHour);
    assert_eq!(input["clock"], "12");
    assert_eq!(
        alert_block_differences(&applet, "several-24-hour"),
        Vec::<String>::new()
    );
    let _ = applet.update(Message::Clock(ClockSetting::TwelveHour));
    assert_eq!(
        alert_block_differences(&applet, "several"),
        Vec::<String>::new()
    );
    let _ = applet.update(Message::Clock(ClockSetting::TwentyFourHour));
    assert_eq!(
        alert_block_differences(&applet, "several-24-hour"),
        Vec::<String>::new()
    );

    let (mut applet, _) = ocean_shores_applet(ClockSetting::System);
    assert_eq!(
        alert_block_differences(&applet, "several"),
        Vec::<String>::new()
    );
    let _ = applet.update(Message::PanelClock(PanelClock(popup::Clock::TwentyFour)));
    assert!(applet.refresh.idle());
    assert_eq!(
        alert_block_differences(&applet, "several-24-hour"),
        Vec::<String>::new()
    );
    let _ = applet.update(Message::PanelClock(PanelClock(popup::Clock::Twelve)));
    assert_eq!(
        alert_block_differences(&applet, "several"),
        Vec::<String>::new()
    );
}
