//! Checks that the README keeps the parts a new user needs: what the applet
//! is and where its data comes from, how to build it, install and remove it,
//! add it to the panel, set the place and the unit, read its alerts, and test
//! it, and the credit for the place search. Each of these is the only written help for
//! that step, and the credit is a condition of the search's data licence, so a
//! part that goes missing in an edit fails here.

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
    assert_says(&opening, "the opening", "COSMIC panel");
    assert_says(&opening, "the opening", "temperature");
    assert_says(&opening, "the opening", "US National Weather Service");
    assert_says(&opening, "the opening", "not made or\nendorsed");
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

// The panel section says where in COSMIC Settings the applet is added.
#[test]
fn readme_shows_how_to_add_the_applet_to_the_panel() {
    let panel = has_section(&readme(), "Add the applet to the panel");
    assert_says(&panel, "the panel section", "COSMIC Settings");
    assert_says(&panel, "the panel section", "Weather");
}

// The settings section gives the folder of the settings files, writes both
// coordinates in the RON form of an optional value, and names every key
// with the values the unit takes.
#[test]
fn readme_shows_how_to_set_the_place_and_the_unit() {
    let settings = has_section(&readme(), "Set the place and the unit");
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
    let settings = flowed(&has_section(&readme(), "Set the place and the unit"));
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

// The testing section names the start option that opens the popup, with both
// of its values, and says what `make sway-check` runs: three runs of the
// applet, one with no option and one with each value.
#[test]
fn readme_has_a_testing_section_with_the_start_option_and_the_sway_check() {
    let testing = flowed(&has_section(&readme(), "Testing"));
    let part = "the testing section";
    assert_says(&testing, part, "`make sway-check`");
    assert_says(&testing, part, "three times");
    assert_says(&testing, part, "`SUNDOG_OPEN=popup`");
    assert_says(&testing, part, "`SUNDOG_OPEN=settings`");
    assert_says(&testing, part, "`SUNDOG_OPEN` is a test aid");
    assert_says(&testing, part, "`make flatpak`");
}

// The alerts section says that the applet shows the service's active alerts
// for the place, checked at each refresh; that the panel icon blinks slowly
// to the same icon with a "!" whose colour follows the level; the setting
// "Alert mark on the panel" and its three choices; that the popup shows
// each alert as a card whose press opens the complete statement in place,
// also from the settings page; that the blink stops once the statement is
// opened while the "!" stays, and an update blinks again; that the opened
// alerts are kept across a restart; and that an alert stays until its end,
// also when no new answer arrives. It no longer tells of a second icon
// beside the weather icon, which the "!" replaced.
#[test]
fn readme_has_an_alerts_section_with_the_blink_the_cards_and_the_end() {
    let alerts = flowed(&has_section(&readme(), "Alerts"));
    let part = "the alerts section";
    for words in [
        "active weather alerts",
        "for the place",
        "checked at each refresh",
        "blinks slowly between the weather icon and the same icon with a \"!\"",
        "red for an extreme or severe alert, amber for a moderate one and grey",
        "The setting \"Alert mark on the panel\"",
        "a slow blink, steady, or off",
        "each active alert as a card",
        "one line that says what it is",
        "A press on the card opens the complete NWS statement in place",
        "at the top of the settings page, and a statement opens from there too",
        "The blink stops for an alert once its statement has been opened",
        "the \"!\" stays while the alert is active",
        "blinks again",
        "across a restart",
        "shown until its end, also when no new answer arrives",
    ] {
        assert_says(&alerts, part, words);
    }
    for gone in ["beside the weather icon", "warning sign", "Show full text"] {
        assert!(!alerts.contains(gone), "{part} still says \"{gone}\"");
    }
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
