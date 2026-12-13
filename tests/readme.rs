//! Checks that the README keeps the parts a new user needs: what the applet
//! is, its name and app icon, and where its data comes from, how to install
//! it, from a release or from a build, and remove it, add it to the panel,
//! what its panel icon and its popup show, its alerts, its two weather
//! sources, its settings, its About page, its theme and font and its
//! languages, how to build and test it, and the credit for the forecast and
//! the place search. Each of these is the only written help for that step,
//! and the credit is a condition of the data's licence, so a part that goes
//! missing in an edit fails here. It also checks that the README and the
//! change log write the applet's name as a person reads it, Sundog, outside
//! code and paths.

use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn readme() -> String {
    std::fs::read_to_string(Path::new(ROOT).join("README.md")).expect("cannot read README.md")
}

/// The text of the section whose heading line is `## <title>`, up to the next
/// heading of the same level.
fn section(readme: &str, title: &str) -> Option<String> {
    let heading = format!("## {title}");
    let start = readme.lines().position(|line| line.trim_end() == heading)?;
    let body: Vec<&str> = readme
        .lines()
        .skip(start + 1)
        .take_while(|line| !line.starts_with("## "))
        .collect();
    Some(body.join("\n"))
}

fn has_section(readme: &str, title: &str) -> String {
    section(readme, title).unwrap_or_else(|| panic!("the README has no section \"{title}\""))
}

fn assert_says(text: &str, part: &str, words: &str) {
    assert!(text.contains(words), "{part} does not say \"{words}\"");
}

/// The text with each run of spaces and line breaks made one space, so that a
/// phrase matches however the paragraph around it is wrapped.
fn flowed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// The README's second-level headings are the sections a user reads first,
// from install to languages, then the build, the tests, the credits and the
// licence, in that order and with no other. The settings section has the
// name of the page it describes, not the old heading that named only the
// place and the unit.
#[test]
fn readme_has_the_sections_of_a_user_first_and_the_build_after_them() {
    let readme = readme();
    let headings: Vec<&str> = readme
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(str::trim_end)
        .collect();
    assert_eq!(
        headings,
        [
            "Install",
            "Add the applet to the panel",
            "The panel icon",
            "The popup",
            "Alerts",
            "Weather sources",
            "Settings",
            "The About page",
            "Theme and font",
            "Languages",
            "Build",
            "Testing",
            "Credits",
            "Licence",
        ]
    );
    assert!(
        !readme.contains("## Set the place and the unit"),
        "the README still has the heading of the place and the unit"
    );
}

/// Each feature that a user meets, the section of the README that tells of
/// it, and the words that the section holds for it. A word in backticks is
/// held as a code span, as the applet or a command writes it.
const FEATURES: &[(&str, &str, &[&str])] = &[
    (
        "The panel icon",
        "the weather icon that follows the time of day and the moon",
        &["time of day", "moon"],
    ),
    (
        "The panel icon",
        "the tooltip with the age of the data",
        &["tooltip", "age of the data"],
    ),
    (
        "The panel icon",
        "the age after the temperature when the data is too old",
        &["too old"],
    ),
    (
        "The panel icon",
        "the alert mark and when its blink stops",
        &["every 2 s", "until the popup is opened"],
    ),
    (
        "The panel icon",
        "a click anywhere on the applet opens the popup",
        &["anywhere"],
    ),
    (
        "The popup",
        "the header with the failed updates and the menu",
        &[
            "Unable to reach the weather service",
            "`Settings`",
            "`About Sundog`",
        ],
    ),
    (
        "The popup",
        "the current conditions and their tiles",
        &["feels like", "humidity"],
    ),
    (
        "The popup",
        "the hours card",
        &["24 hours", "chance of precipitation"],
    ),
    (
        "The popup",
        "the written forecast of an hour and how it closes",
        &["written forecast", "Escape"],
    ),
    ("The popup", "the tooltip of an hour", &["over an hour"]),
    (
        "The popup",
        "the days ahead and the tooltip of a day",
        &["5 days", "over a day"],
    ),
    (
        "The popup",
        "a press on a day shows its hours and its text",
        &["press on a day"],
    ),
    (
        "The popup",
        "the way back to the next hours",
        &["`Back to now`"],
    ),
    (
        "Alerts",
        "the alert cards, their chip, the line of the others and the statement",
        &["Severity", "more alerts", "statement"],
    ),
    ("Alerts", "a source that has no alerts", &["not supported"]),
    (
        "Weather sources",
        "the two sources and what the default gives",
        &[
            "National Weather Service",
            "Open-Meteo",
            "no alerts",
            "`Default`",
        ],
    ),
    (
        "Settings",
        "each change applies with no save and no restart",
        &["at once"],
    ),
    ("Settings", "the list of places", &["`My places`"]),
    (
        "Settings",
        "the place search and typed coordinates",
        &["`Search`", "coordinates"],
    ),
    (
        "Settings",
        "the source of each place and of a new place",
        &["`US NWS`", "`New places use`"],
    ),
    (
        "Settings",
        "the units and formats that follow the desktop",
        &["`Units and formats`", "COSMIC Settings"],
    ),
    ("Settings", "the refresh interval", &["`Refresh every`"]),
    (
        "Settings",
        "the setting of the alert mark",
        &["`Alert mark on the panel`"],
    ),
    (
        "Settings",
        "the switch for US alerts with another source",
        &["`Show US NWS alerts with other weather sources`"],
    ),
    (
        "Settings",
        "the return of every setting to its default",
        &["`Restore Defaults`", "saved places"],
    ),
    (
        "Settings",
        "the config files as the way without the page",
        &["`~/.config/cosmic/io.github.elalonde.sundog/v1/`"],
    ),
    (
        "The About page",
        "the version and the data sources",
        &["version", "`Data sources`"],
    ),
    (
        "The About page",
        "the copy of the page's facts for a bug report",
        &["`Copy details`"],
    ),
    (
        "Theme and font",
        "the light or dark theme",
        &["light", "dark"],
    ),
    (
        "Theme and font",
        "the font of the desktop",
        &["font", "COSMIC Settings"],
    ),
    (
        "Install",
        "the bundle of a release and its page",
        &[
            "`flatpak install --user sundog-<version>.flatpak`",
            "`https://github.com/elalonde/sundog/releases`",
        ],
    ),
    (
        "Build",
        "the source archive of a release that builds offline",
        &["`sundog-<version>-source.tar.gz`", "no network"],
    ),
    (
        "Languages",
        "the translations and how a new language is added",
        &["machine-assisted", "`i18n/<tag>/sundog.ftl`"],
    ),
];

// Every feature of the list is told in its own section: the section holds
// each of the feature's words, in any case of letters and however its lines
// are wrapped. A missing part fails with the feature's name, and the README
// still opens with the name Sundog.
#[test]
fn readme_tells_of_each_user_feature_in_its_section() {
    let readme = readme();
    assert_eq!(readme.lines().next(), Some("# Sundog"));
    let mut missing = Vec::new();
    for (title, feature, words) in FEATURES {
        let text = flowed(&has_section(&readme, title)).to_lowercase();
        for word in *words {
            if !text.contains(&word.to_lowercase()) {
                missing.push(format!("{title}: {feature}: \"{word}\""));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "the README does not tell of:\n{}",
        missing.join("\n")
    );
}

/// The credits as the README held them when every user feature was added.
/// They are what the licences of the weather and place data ask for, so the
/// text stays as it is, links and all.
const CREDITS: &str = "\
The forecast of a place whose source is Open-Meteo is
[weather data by Open-Meteo.com](https://open-meteo.com/), under the licence
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Sundog converts
the units of the values and rounds them. The models and national weather
services that Open-Meteo draws on are listed at
[open-meteo.com/en/licence](https://open-meteo.com/en/licence). Sundog uses
Open-Meteo's free API, which is for non-commercial use: Sundog is free, with
no advertisements and no subscriptions. The forecast and the alerts of a
place whose source is US NWS are data from the
[U.S. National Weather Service](https://www.weather.gov/).

The place search uses the
[Open-Meteo geocoding API](https://open-meteo.com/), with location data from
[GeoNames](https://www.geonames.org/), under the licence
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The settings page
shows the same credit, as plain text, under the search field, and the About
page names both sources of data, the forecast's and the place search's, with
the state of each.";

// The credits section is the fixed text above, byte for byte, between the
// blank lines after its heading and before the next one, so that an edit of
// the rest of the README cannot drop a link or reword the credit.
#[test]
fn readme_keeps_the_credits_word_for_word() {
    let credits = has_section(&readme(), "Credits");
    assert_eq!(credits, format!("\n{CREDITS}\n"));
}

// The opening says what the applet does, that the data is from the National
// Weather Service, and that the service does not endorse it.
#[test]
fn readme_says_what_the_applet_does_and_where_its_data_comes_from() {
    let readme = readme();
    let opening: String = readme
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n");
    let opening = flowed(&opening);
    assert_says(&opening, "the opening", "COSMIC panel");
    assert_says(&opening, "the opening", "temperature");
    assert_says(&opening, "the opening", "US National Weather Service");
    assert_says(&opening, "the opening", "not made or endorsed");
}

// The opening gives the applet's name as COSMIC Settings lists it and shows
// the app icon from the file the applet installs, so that a reader knows
// what to look for in Add applet.
#[test]
fn readme_opens_with_the_name_sundog_and_its_app_icon() {
    let readme = readme();
    assert!(
        readme.starts_with("# Sundog\n"),
        "the README does not start with its name"
    );
    let opening: String = readme
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n");
    let opening = flowed(&opening);
    let icon = "(data/icons/hicolor/scalable/apps/io.github.elalonde.sundog.svg)";
    assert_says(
        &opening,
        "the opening",
        &format!("![The app icon of Sundog, a sun pup]{icon}"),
    );
    assert!(
        Path::new(ROOT).join(&icon[1..icon.len() - 1]).is_file(),
        "the app icon that the README shows is not in the tree"
    );
    assert_says(
        &opening,
        "the opening",
        "listed under that name in COSMIC Settings",
    );
}

/// The places in `text` where the word sundog is written in lower case as
/// a name that a person reads, each as `file:line: line`. The lower case
/// is the identifier of the binary, the app ID and the files, so it is
/// left alone in a fenced or indented code block, in a code span, and in
/// a word that is an address or a file path, which holds a slash, a dot,
/// a colon, a tilde or an at sign once its outer punctuation is trimmed.
fn lower_case_names(file: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut fenced = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.starts_with("    ") || line.starts_with('\t') {
            continue;
        }
        // The text between backticks is code; a link's text and its
        // address are split so that the address cannot hide the text.
        let prose = line
            .split('`')
            .step_by(2)
            .collect::<Vec<_>>()
            .join(" ")
            .replace("](", "] (");
        let named = prose.split_whitespace().any(|token| {
            let word = token.trim_matches(|c: char| !c.is_alphanumeric());
            !word.contains(['/', '.', ':', '~', '@'])
                && word
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|part| part == "sundog")
        });
        if named {
            found.push(format!("{file}:{}: {line}", index + 1));
        }
    }
    found
}

// The search for the lower-case name finds it in a heading, a sentence, a
// possessive and a link's text, and leaves it in code, an address and file
// paths, so the check of the README and the change log can fail at all and
// does not flag identifiers.
#[test]
fn the_name_check_finds_lower_case_names_and_leaves_identifiers() {
    let text = "# sundog\n\
                Settings and About sundog.\n\
                The icons are sundog's own.\n\
                See [sundog](https://github.com/elalonde/sundog).\n\
                Run `cosmic-applet-sundog` or open ~/.config/cosmic/io.github.elalonde.sundog/v1/.\n\
                The bundle sundog-0.2.0.flatpak and https://github.com/elalonde/sundog.\n\
                \n\
                \x20   flatpak uninstall --user io.github.elalonde.sundog\n\
                ```\n\
                sundog\n\
                ```\n\
                The name Sundog, as COSMIC Settings lists it.\n";
    let found: Vec<usize> = lower_case_names("t", text)
        .iter()
        .map(|place| place.split(':').nth(1).unwrap().parse().unwrap())
        .collect();
    assert_eq!(found, [1, 2, 3, 4]);
}

// The README and the change log write the applet's name as Sundog wherever
// it is a word of a sentence or a heading, as COSMIC Settings lists it; the
// lower case stays only where it is an identifier: in code, an address or
// a file path. The README's first line is the heading of that name.
#[test]
fn readme_and_change_log_write_the_name_with_a_capital_s() {
    let readme = readme();
    assert_eq!(readme.lines().next(), Some("# Sundog"));
    let changes = std::fs::read_to_string(Path::new(ROOT).join("CHANGELOG.md"))
        .expect("cannot read CHANGELOG.md");
    let mut found = lower_case_names("README.md", &readme);
    found.extend(lower_case_names("CHANGELOG.md", &changes));
    assert!(
        found.is_empty(),
        "the name is written in lower case:\n{}",
        found.join("\n")
    );
}

// The section on the panel icon says that the icons are Sundog's own, that
// the icon of the current conditions follows the time of day with the moon
// in its phase at night, that all of it is computed on the device, and that
// an active alert puts a "!" in the level's colour on the icon, blinking
// every 2 s by default until the popup is opened, with the setting and its
// choices. It no longer says that the blink lasts until the alert's full
// statement is opened, since opening the popup is what stops it.
#[test]
fn readme_has_a_section_on_the_panel_icon() {
    let icon = flowed(&has_section(&readme(), "The panel icon"));
    let part = "the section on the panel icon";
    for words in [
        "are Sundog's own",
        "graupel",
        "follows the time of day",
        "sunrise, day, sunset and night",
        "the moon in its phase",
        "no icon shows the moon by day",
        "on the device",
        "asks no service for them",
        "a \"!\" in its corner in the colour of the alert's level",
        "by default blinks every 2 s",
        "until the popup is opened",
        "\"Alert mark on the panel\"",
        "a blink every 1 to 5 s (`Blink every 2 s` is the default), `Steady (no blink)` or `Off`",
    ] {
        assert_says(&icon, part, words);
    }
    let gone = "until the alert's full statement has been opened";
    assert!(!icon.contains(gone), "{part} still says \"{gone}\"");
}

// The build section names both make targets, the check and the bundle.
#[test]
fn readme_shows_the_build_with_both_targets() {
    let build = has_section(&readme(), "Build");
    assert_says(&build, "the build section", "make check");
    assert_says(&build, "the build section", "make flatpak");
    assert_says(&build, "the build section", "target/flatpak/sundog.flatpak");
    // A clone without the project's terms file fails the last stage of
    // make check, so the readme gives the form that passes there.
    assert_says(&build, "the build section", "`CI=true make check`");
    let flowed_build = flowed(&build);
    assert_says(
        &flowed_build,
        "the build section",
        "`releases` element of the metainfo file",
    );
    for target in [
        "`make version-bump VERSION=X.Y.Z`",
        "`make package`",
        "`make package-check`",
        "`make source-archive`",
    ] {
        assert_says(&flowed_build, "the build section", target);
    }
}

// The install section shows the command that installs the bundle for the
// account and the one that removes it again.
#[test]
fn readme_shows_how_to_install_and_remove_the_bundle() {
    let install = has_section(&readme(), "Install");
    assert_says(
        &install,
        "the install section",
        "flatpak install --user target/flatpak/sundog.flatpak",
    );
    assert_says(
        &install,
        "the install section",
        "flatpak uninstall --user io.github.elalonde.sundog",
    );
}

// The panel section says where in COSMIC Settings the applet is added, under
// the name Sundog that Add applet lists, not the name Weather of 0.1.
#[test]
fn readme_shows_how_to_add_the_applet_to_the_panel() {
    let panel = flowed(&has_section(&readme(), "Add the applet to the panel"));
    assert_says(&panel, "the panel section", "COSMIC Settings");
    assert_says(&panel, "the panel section", "pick Sundog");
    assert!(
        !panel.contains("pick Weather"),
        "the panel section still names the applet Weather"
    );
}

// The settings section gives the folder of the settings files, writes both
// coordinates in the RON form of an optional value, and names every key
// with the values the unit takes.
#[test]
fn readme_shows_how_to_set_the_place_and_the_unit() {
    let settings = has_section(&readme(), "Settings");
    let part = "the settings section";
    assert_says(
        &settings,
        part,
        "~/.config/cosmic/io.github.elalonde.sundog/v1/",
    );
    assert_says(&settings, part, "printf 'Some(39.74)' > \"$dir/latitude\"");
    assert_says(
        &settings,
        part,
        "printf 'Some(-104.99)' > \"$dir/longitude\"",
    );
    assert_says(&settings, part, "printf 'Celsius' > \"$dir/unit\"");
    for key in ["`latitude`", "`longitude`", "`unit`", "`refresh_minutes`"] {
        assert_says(&settings, part, key);
    }
    assert_says(&settings, part, "`Celsius` or `Fahrenheit`");
}

// The settings section sends the reader to the settings page of the popup
// for the place, the unit and the refresh interval, keeps the files as the
// way without the page, and names the key that holds the place's name.
#[test]
fn readme_sends_the_settings_to_the_page_and_keeps_the_files() {
    let settings = flowed(&has_section(&readme(), "Settings"));
    let part = "the settings section";
    assert_says(
        &settings,
        part,
        "The place, the unit and the refresh interval are set in the settings page of the popup",
    );
    assert_says(&settings, part, "press `Settings`");
    assert_says(&settings, part, "Without the page");
    assert_says(&settings, part, "| `place_name` |");
    assert!(
        !settings.contains("no settings window"),
        "the settings section still says that there is no settings window"
    );
}

// The testing section names the start option that opens the popup, with its
// three values, and says what `make sway-check` runs: five runs of the
// applet, one with no option, one with each value, each page named, and the
// edge run last. No sentence is left from the times of three or four runs.
#[test]
fn readme_has_a_testing_section_with_the_start_option_and_the_sway_check() {
    let testing = flowed(&has_section(&readme(), "Testing"));
    let part = "the testing section";
    assert_says(&testing, part, "`make sway-check`");
    assert_says(&testing, part, "runs the applet in it five times");
    assert_says(&testing, part, "and last the edge run");
    assert!(
        !testing.contains("four times"),
        "{part} still says that the applet runs four times"
    );
    for value in ["popup", "settings", "about"] {
        assert_says(&testing, part, &format!("`SUNDOG_OPEN={value}`"));
        assert_says(&testing, part, &format!("`{value}`"));
    }
    assert_says(
        &testing,
        part,
        "on the forecast page, the settings page and the About page",
    );
    assert_says(&testing, part, "`SUNDOG_OPEN` is a test aid");
    assert_says(&testing, part, "`make flatpak`");
    // The old count is refused with its verb, so that the three runs with
    // saved answers may still be called three runs.
    assert!(
        !testing.contains("runs the applet in it three times"),
        "{part} still says that the applet runs three times"
    );
}

// The testing section names the three runs with saved answers: the saved
// forecast, the saved alert blinking with no popup open, and the same alert
// first in the popup with the mark steady once the popup has opened. No
// sentence is left from the time of two such runs, when the alert run also
// opened the popup.
#[test]
fn readme_names_the_three_runs_with_saved_answers() {
    let testing = flowed(&has_section(&readme(), "Testing"));
    let part = "the testing section";
    assert_says(
        &testing,
        part,
        "`tools/sway-check.sh --from-disk` runs the applet three more times",
    );
    assert_says(
        &testing,
        part,
        "has to show the saved temperature before any request",
    );
    assert_says(
        &testing,
        part,
        "has to show the alert mark blinking on the panel",
    );
    assert_says(
        &testing,
        part,
        "starts with the same alert and `SUNDOG_OPEN=popup`",
    );
    assert_says(
        &testing,
        part,
        "the alert first in the popup and the mark steady",
    );
    assert!(
        !testing.contains("Two more runs follow"),
        "{part} still says that two runs with saved answers follow"
    );
    assert!(
        !testing.contains("opens the popup, and has to show the alert mark"),
        "{part} still says that the alert run opens the popup"
    );
}

// The table of keys gives `Blink(2)` as the default of `alert_mark`, the
// README says that the mark blinks every 2 s, and the whole README no
// longer names the old value `SlowBlink`, the old period of 5 s, nor a slow
// blink in any case of letters, so that no reader sets a value the applet
// now reads as the default or expects the old pace.
#[test]
fn readme_gives_a_blink_of_two_seconds_as_the_default_alert_mark() {
    let readme = readme();
    let settings = has_section(&readme, "Settings");
    let row = settings
        .lines()
        .find(|line| line.starts_with("| `alert_mark` |"))
        .expect("the table of keys has a row for alert_mark");
    assert!(row.ends_with("| `Blink(2)` |"), "{row}");
    let whole = flowed(&readme);
    assert_says(&whole, "the README", "every 2 s");
    for old in ["SlowBlink", "every 5 s", "every 5 seconds"] {
        assert!(!whole.contains(old), "the README still says {old:?}");
    }
    let lower = whole.to_lowercase();
    for old in ["blinks slowly", "slow blink"] {
        assert!(
            !lower.contains(old),
            "the README still says {old:?}, in some case of letters"
        );
    }
}

// The settings section of 0.2 names every key of the config in its table,
// `unit` with the value `System`, and says what each key of the system
// follows: the units the measurement locale, the clock the panel clock's
// switch, the decimal mark the numeric locale. It says that the page holds
// My places and that each item of `Units and formats` follows COSMIC
// Settings until a value is chosen, and keeps the files as the way without
// the page.
#[test]
fn readme_names_the_keys_of_0_2_and_where_the_system_values_come_from() {
    let settings = flowed(&has_section(&readme(), "Settings"));
    let part = "the settings section";
    for key in [
        "latitude",
        "longitude",
        "place_name",
        "places",
        "unit",
        "clock",
        "decimal_mark",
        "refresh_minutes",
        "alert_mark",
    ] {
        assert_says(&settings, part, &format!("| `{key}` |"));
    }
    assert_says(
        &settings,
        part,
        "| `unit` | `System`, `Celsius` or `Fahrenheit` |",
    );
    assert_says(&settings, part, "`TwelveHour` or `TwentyFourHour`");
    assert_says(&settings, part, "`Point` or `Comma`");
    assert_says(
        &settings,
        part,
        "`Blink(1)` to `Blink(5)`, a blink every 1 to 5 s, `Steady` or `Off`",
    );
    assert_says(&settings, part, "`My places`");
    assert_says(&settings, part, "`places` holds My places");
    assert_says(&settings, part, "`Units and formats`");
    assert_says(
        &settings,
        part,
        "Each follows COSMIC Settings until you choose a value",
    );
    assert_says(&settings, part, "the measurement locale of the session");
    assert_says(&settings, part, "\"24-hour time\" of COSMIC's panel clock");
    assert_says(&settings, part, "the numeric locale of the session");
    assert_says(&settings, part, "Without the page");
    assert!(
        !settings.contains("press `Use`"),
        "{part} still names the button `Use` of 0.1"
    );
}

// The alerts section says that the applet shows the service's active alerts
// for the place, checked at each refresh; that the panel icon blinks every
// 2 s by default to the same icon with a "!" whose colour follows the
// level; the setting "Alert mark on the panel" and its choices; that the
// popup shows
// each alert as a card whose press opens the complete statement in place,
// on the forecast page only, with no card on the settings page or the
// About page, so that it no longer says the cards are at the top of those
// pages or that a statement opens there; that the blink stops for every
// active alert when the popup is opened while the "!" stays, and an update
// blinks again; that the alerts seen are kept across a restart, with no
// word left that an opened statement stops the blink or that the opened
// alerts are kept; and that an alert stays until its end,
// also when no new answer arrives, or, with no end, until its message
// expires. It no longer tells of a second icon beside the weather icon,
// which the "!" replaced.
#[test]
fn readme_has_an_alerts_section_with_the_blink_the_cards_and_the_end() {
    let alerts = flowed(&has_section(&readme(), "Alerts"));
    let part = "the alerts section";
    for words in [
        "active weather alerts",
        "for the place",
        "checked at each refresh",
        "blinks every 2 s by default between the weather icon and the same icon with a \"!\"",
        "red for an extreme or severe alert, amber for a moderate one and grey",
        "The setting \"Alert mark on the panel\"",
        "a blink every 1 to 5 s, steady (no blink), or off",
        "each active alert as a card",
        "one line that says what it is",
        "A press on the card opens the complete NWS statement in place",
        "The cards show on the forecast page only",
        "the settings page and the About page show none",
        "The blink stops for every active alert when the popup is opened",
        "the \"!\" stays while the alert is active",
        "blinks again until the popup is opened",
        "the alerts that were seen across a restart",
        "shown until its end, also when no new answer arrives",
        "with no end is shown until its message expires",
    ] {
        assert_says(&alerts, part, words);
    }
    for gone in [
        "beside the weather icon",
        "warning sign",
        "Show full text",
        "top of the settings page",
        "opens from there too",
        "shows them at its top",
        "once its statement has been opened",
        "the alerts that were opened",
    ] {
        assert!(!alerts.contains(gone), "{part} still says \"{gone}\"");
    }
}

// The settings section names the weather source of each place: the fields
// `source` and `area` of an entry of `places` with their values, the keys
// that set the source of a new place and the alerts with another source, in
// the table with their defaults, the three choices of the drop-down, what
// `Default` gives inside and outside the area of the US service, and that
// the second service has no alerts.
#[test]
fn readme_names_the_source_of_each_place_and_its_keys() {
    let settings = flowed(&has_section(&readme(), "Settings"));
    let part = "the settings section";
    for words in [
        "the fields `source` and `area`",
        "`Default`, `US NWS` or `Open-Meteo`",
        "`New places use`",
        "`Show US NWS alerts with other weather sources`",
        "`Some(\"nws\")` for US NWS and `Some(\"open-meteo\")` for Open-Meteo",
        "`area` is `Unknown`, `Inside` or `Outside`",
        "`Default` gives a place inside that area, in the United States, the forecast of US NWS, and a place outside it the forecast of Open-Meteo",
        "Open-Meteo has no alerts",
        "while `alerts_with_other_sources` is `true`",
        "| `new_place_source` |",
        "| `alerts_with_other_sources` |",
    ] {
        assert_says(&settings, part, words);
    }
    assert!(
        settings.contains("the source a new place starts at | `None` |"),
        "{part} does not give `new_place_source` the default `None`"
    );
    assert!(
        settings.contains("gets the alerts of US NWS | `true` |"),
        "{part} does not give `alerts_with_other_sources` the default `true`"
    );
}

// The credits section starts with the forecast of the second service: the
// data's owner and its licence CC BY 4.0, linked, the note that Sundog
// converts the units and rounds the values, the link to the list of the
// models it draws on, and that its free API is for non-commercial use, which
// Sundog keeps to. It names the US service's data with its link too. All of
// this comes before the credit of the place search, which stays.
#[test]
fn readme_credits_the_forecast_of_each_source() {
    let credits = flowed(&has_section(&readme(), "Credits"));
    let part = "the credits section";
    for words in [
        "[weather data by Open-Meteo.com](https://open-meteo.com/)",
        "[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)",
        "Sundog converts the units of the values and rounds them.",
        "(https://open-meteo.com/en/licence)",
        "Open-Meteo's free API, which is for non-commercial use",
        "no advertisements and no subscriptions",
        "data from the [U.S. National Weather Service](https://www.weather.gov/)",
    ] {
        assert_says(&credits, part, words);
    }
    let forecast = credits.find("weather data by Open-Meteo.com").unwrap();
    let search = credits
        .find("The place search uses")
        .unwrap_or_else(|| panic!("{part} no longer credits the place search"));
    assert!(
        forecast < search,
        "{part} credits the place search before the forecast"
    );
}

// The credits section names the geocoding service and the source of its
// location data with the licence, and links to all three, as the service's
// licence asks of anyone who uses its data.
#[test]
fn readme_credits_the_place_search_with_its_three_links() {
    let credits = flowed(&has_section(&readme(), "Credits"));
    let part = "the credits section";
    assert_says(&credits, part, "Open-Meteo geocoding API");
    assert_says(&credits, part, "GeoNames");
    assert_says(&credits, part, "CC BY 4.0");
    for link in [
        "(https://open-meteo.com/)",
        "(https://www.geonames.org/)",
        "(https://creativecommons.org/licenses/by/4.0/)",
    ] {
        assert_says(&credits, part, link);
    }
}
