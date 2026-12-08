//! Checks of the test data that the popup, settings and About pages of
//! version 0.2 are compared with: each file is where the tests look for it,
//! in the form in which the test data is written, and the earlier form of
//! each expected forecast page still agrees with its revised form. The
//! files are copies of test data made outside this repository, so a file
//! changed or lost by hand would otherwise only show as a test that
//! compares less than it should, or that reads a page nobody made.

use crate::testing::{self, Forms};
use serde_json::Value;
use std::path::Path;

/// The cases of the expected forecast pages in both forms, each in both
/// units.
const FORECAST_CASES: [&str; 14] = [
    "denver",
    "leadville",
    "denver-named",
    "denver-later",
    "denver-later-interval-120",
    "denver-no-current",
    "denver-week-later",
    "denver-24h-comma",
    "denver-morning",
    "denver-morning-failed",
    "denver-after-midnight",
    "denver-week-later-failed-24h",
    "denver-midnight",
    "denver-texts",
];

/// The cases of the expected forecast pages in the revised form only: the
/// page of London comes from the other provider, whose conditions only the
/// revised icons name.
const REVISED_CASES: [&str; 1] = ["london"];

/// The sequences of My places.
const SEQUENCES: [&str; 8] = [
    "from-0.1-config",
    "no-place",
    "three-places",
    "full",
    "broken-file",
    "bad-entries",
    "current-not-listed",
    "current-not-listed-add",
];

/// The tables of the settings and of the texts of the forecast page.
const TABLES: [&str; 5] = [
    "expected/forecast/texts.tsv",
    "expected/settings/system.tsv",
    "expected/settings/choices.tsv",
    "expected/settings/coordinates.tsv",
    "expected/settings/intervals.tsv",
];

/// The expected forecast pages of both forms by file name, each case in
/// both units.
fn forecast_files() -> Vec<String> {
    files_of(&FORECAST_CASES)
}

/// The file names of `cases`, each case in both units.
fn files_of(cases: &[&str]) -> Vec<String> {
    cases
        .iter()
        .flat_map(|case| ["fahrenheit", "celsius"].map(|unit| format!("{case}-{unit}.json")))
        .collect()
}

/// The names in the folder `name` of the test data itself, in name order.
fn names_at(name: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(testing::data(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

/// The text of a JSON file as the test data writes it: two spaces of
/// indent for each level, each member and each entry on a line of its own,
/// a space after each colon, an empty list or object as `[]` or `{}`, and
/// one line feed at the end. Strings are kept as they are. Comparing a file
/// with this text finds a changed or added space, tab or line break, which
/// reading the file as JSON would let through.
fn written_form(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    let indent = |out: &mut String, depth: usize| {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    };
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            c if c.is_whitespace() => {}
            '{' | '[' => {
                out.push(c);
                depth += 1;
                while chars.next_if(|c| c.is_whitespace()).is_some() {}
                if !matches!(chars.peek(), Some('}' | ']')) {
                    indent(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth -= 1;
                if !out.ends_with(['{', '[']) {
                    indent(&mut out, depth);
                }
                out.push(c);
            }
            ',' => {
                out.push(',');
                indent(&mut out, depth);
            }
            ':' => out.push_str(": "),
            '"' => {
                out.push('"');
                in_string = true;
            }
            c => out.push(c),
        }
    }
    out.push('\n');
    out
}

/// Fails unless the JSON file at `path` reads as JSON and is in the
/// written form.
fn check_json(path: &Path) -> Value {
    let name = path.display();
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let value: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(
        text == written_form(&text),
        "{name} is not in the written form"
    );
    value
}

/// Fails unless the table at `path` has a heading line and rows of the
/// same number of tab-separated columns, each line ended by one line feed.
fn check_table(path: &Path) {
    let name = path.display();
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(text.ends_with('\n') && !text.contains('\r'), "{name}");
    let lines: Vec<&str> = text.strip_suffix('\n').unwrap().split('\n').collect();
    let columns = lines[0].split('\t').count();
    assert!(columns > 1 && lines.len() > 1, "{name}");
    for (number, line) in lines.iter().enumerate() {
        assert_eq!(line.split('\t').count(), columns, "{name}:{}", number + 1);
    }
}

// The written form keeps a file that is in it and finds a space, a tab or
// a line break changed or added between two values. Strings keep their
// spaces, brackets and escaped quotes.
#[test]
fn the_written_form_finds_a_changed_space() {
    let written =
        "{\n  \"a\": [\n    1,\n    \"x, [y]: \\\"z\\\"\"\n  ],\n  \"b\": {},\n  \"c\": []\n}\n";
    assert_eq!(written_form(written), written);
    for changed in [
        written.replacen("  \"a\"", " \"a\"", 1),
        written.replacen("    1", "\t  1", 1),
        written.replacen(": [", ":[", 1),
        written.replacen("{}", "{ }", 1),
        written.replacen("}\n", "}", 1),
        written.replacen("1,\n", "1, \n", 1),
    ] {
        assert_ne!(written_form(&changed), changed, "{changed:?}");
    }
}

// Each expected file of the forecast, settings and About pages of 0.2 is at
// its path: the forecast pages of every case in both units in their 0.2
// form and in their revised form, the text table and the table of the
// body's scroll beside them, the four
// tables of the settings, each sequence of My places, and each case of the
// About page, each folder with no other file. Each is in the form in which
// the test data is written, so a space, a line break or a quote changed by
// hand fails here, also in a file that no other test reads. A changed value
// in the written form fails in the test that reads the file; the 0.2 form
// of a forecast page, which no page test reads, is compared with its
// revised form below.
#[test]
fn every_expected_page_of_0_2_is_at_its_path_in_the_written_form() {
    let mut pages = forecast_files();
    let mut revised = pages.clone();
    revised.extend(files_of(&REVISED_CASES));
    assert_eq!(
        names_at("0.2r1/expected/forecast"),
        sorted(revised.clone()),
        "the revised forecast pages"
    );
    pages.push("texts.tsv".to_owned());
    pages.push("body-scroll.tsv".to_owned());
    // The written forecast of each hour, its title and its tooltip.
    pages.push("hour-text.tsv".to_owned());
    assert_eq!(
        names_at("expected/forecast"),
        sorted(pages),
        "the forecast pages"
    );
    for file in forecast_files() {
        check_json(&testing::data(&format!("expected/forecast/{file}")));
    }
    for file in revised {
        check_json(&testing::data(&format!("0.2r1/expected/forecast/{file}")));
    }

    let places: Vec<String> = SEQUENCES.iter().map(|s| format!("{s}.json")).collect();
    assert_eq!(names_at("expected/settings/places"), sorted(places.clone()));
    for file in places {
        check_json(&testing::overlay(&format!(
            "expected/settings/places/{file}"
        )));
    }
    // Several About cases are named after the services, which no file
    // outside the provider layer may name, so their list is read from the
    // folder, which must hold the known number of cases and nothing else.
    let about: Vec<String> = crate::about::tests::cases()
        .iter()
        .map(|c| format!("{c}.json"))
        .collect();
    assert_eq!(names_at("expected/about"), sorted(about.clone()));
    for file in about {
        check_json(&testing::overlay(&format!("expected/about/{file}")));
    }
    for table in TABLES {
        check_table(&testing::overlay(table));
    }
}

// The derived search answer at the ends of the ranges is read through the
// overlay at its path among the derived answers, with its outcome, and
// while the overlay of 0.2 exists both are there and not among the files
// of 0.1, whose tests list the derived answers whole. Its `.meta` has the
// lines of a recorded answer in order: the status, a `derived:` line that
// names the live answer it was made from, the kind `search` and the URL of
// that answer's search, then the kept headers it has, in their order.
#[test]
fn the_answer_at_the_ends_of_the_ranges_is_a_derived_search_answer() {
    let meta = testing::overlay("geo/derived/bounds.meta");
    let outcome = testing::overlay("expected/geo/outcomes/bounds.json");
    if testing::data("0.2").exists() {
        for name in [
            "geo/derived/bounds.meta",
            "geo/derived/bounds.json",
            "expected/geo/outcomes/bounds.json",
        ] {
            assert_eq!(
                testing::overlay(name),
                testing::data(&format!("0.2/{name}")),
                "{name}"
            );
            assert!(
                !testing::data(name).exists(),
                "{name} is also among the files of 0.1"
            );
        }
    }
    assert!(meta.exists() && outcome.exists());
    check_json(&outcome);
    // The answer's body is in the form the service sends, so it only has to
    // read as JSON.
    let body = std::fs::read(testing::overlay("geo/derived/bounds.json")).unwrap();
    serde_json::from_slice::<Value>(&body).expect("the body reads as JSON");

    let text = std::fs::read_to_string(&meta).unwrap();
    let lines: Vec<(&str, &str)> = text
        .lines()
        .map(|line| line.split_once(": ").unwrap_or_else(|| panic!("{line}")))
        .collect();
    let names: Vec<&str> = lines.iter().map(|(name, _)| *name).collect();
    assert_eq!(names[..4], ["status", "source", "kind", "url"]);
    let headers: Vec<&str> = crate::http::KEPT_HEADERS
        .into_iter()
        .filter(|header| names[4..].contains(header))
        .collect();
    assert_eq!(names[4..], headers);
    assert_eq!(lines[0].1, "200");
    let how = lines[1]
        .1
        .strip_prefix("derived: ")
        .expect("a derived line");
    assert!(how.starts_with("geo/live/kremmling-co "), "{how}");
    assert_eq!(lines[2].1, "search");
    let live = testing::v02::recorded("geo/live/kremmling-co");
    assert_eq!(lines[3].1, live.meta["url"]);
}

/// Every icon of an expected forecast file, each taken out of it: those of
/// the page with no day pressed, then those of the page of each press.
fn take_icons(file: &mut Value) -> Vec<String> {
    let mut icons = take_page_icons(&mut file["view"]);
    for press in file["presses"].as_array_mut().unwrap() {
        icons.extend(take_page_icons(&mut press["view"]));
    }
    icons
}

/// Every icon of one forecast page, each taken out of the page. The tooltip
/// of a day's icon is taken out with it: it names the condition that the
/// icon is drawn for, so it changes wherever the icon does.
fn take_page_icons(view: &mut Value) -> Vec<String> {
    let mut icons = Vec::new();
    let mut take = |entry: &mut Value| {
        if let Some(icon) = entry.get_mut("icon") {
            icons.push(icon.as_str().unwrap().to_owned());
            *icon = Value::Null;
        }
        if let Some(tooltip) = entry.get_mut("tooltip") {
            *tooltip = Value::Null;
        }
    };
    if !view["current"].is_null() {
        take(&mut view["current"]);
    }
    for list in ["hourly", "daily"] {
        for entry in view[list].as_array_mut().unwrap() {
            take(entry);
        }
    }
    icons
}

// The 0.2 form of each expected forecast page, which keeps its place for
// the tests that still compare it, holds the same inputs and the same page
// as its revised form, with no day pressed and with each day pressed,
// apart from the icons, which the revision draws for more conditions, and
// the tooltips that name the days' conditions, and each of its icons
// names a file of an icon set. The
// two are compared exactly, so that a digit changed by hand anywhere in
// the 0.2 form fails here; an icon of that form is checked only to name a
// file of an icon set, since the revision chose other icons on purpose.
#[test]
fn the_earlier_form_of_each_forecast_page_differs_only_in_its_icons() {
    let mut sets = testing::overlay_names_in(Forms::First, "icons/weather");
    sets.extend(testing::overlay_names("icons/weather"));
    for file in forecast_files() {
        let name = format!("expected/forecast/{file}");
        let mut earlier = check_json(&testing::overlay_in(Forms::First, &name));
        let mut revised = check_json(&testing::overlay(&name));
        let icons = take_icons(&mut earlier);
        assert!(!icons.is_empty(), "{file}");
        for icon in &icons {
            assert!(sets.contains(icon), "{file}: {icon} is in no icon set");
        }
        take_icons(&mut revised);
        let mut out = Vec::new();
        testing::differences(&earlier, &revised, "$", &mut out);
        assert!(out.is_empty(), "{file}: {out:?}");
        assert!(
            earlier == revised,
            "{file}: a value differs in a late digit"
        );
    }
}
