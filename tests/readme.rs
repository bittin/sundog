//! Checks that the README keeps the parts a new user needs: what the applet
//! is and where its data comes from, how to build it, install and remove it,
//! add it to the panel, and set the place and the unit. Each of these is the
//! only written help for that step, so a part that goes missing in an edit
//! fails here.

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
