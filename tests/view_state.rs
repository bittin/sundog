//! The three pages of the popup are drawn from states that are plain data:
//! the forecast page from `ForecastView`, the settings page from
//! `SettingsView` and the About page from `AboutView`. No type of the
//! toolkit is in them, so that their tests can compare them with the
//! expected pages field by field, with no window and no renderer, and a
//! change of the toolkit cannot change what a page says. This test reads
//! the files that define the three states and the rows they hold, and fails
//! on any use of libcosmic or iced in their code.

use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Each file that defines a state, with the state it must define, so that
/// the test cannot pass on a file the state has moved out of.
const STATE_FILES: [(&str, &str); 5] = [
    ("src/popup.rs", "pub struct ForecastView {"),
    ("src/hour_text.rs", "pub struct HourText {"),
    ("src/settings.rs", "pub struct SettingsView {"),
    ("src/about.rs", "pub struct AboutView {"),
    ("src/places.rs", "pub struct Row {"),
];

/// What the code of a file names when it uses the toolkit.
const TOOLKIT: [&str; 3] = ["cosmic::", "cosmic_config", "iced"];

// The files of the forecast, settings and About states, of the card of a
// selected hour, and of the rows of My places, each define their state and
// name neither libcosmic nor iced in any line of code; comments may still
// speak of them.
#[test]
fn the_view_states_use_no_type_of_the_toolkit() {
    for (file, state) in STATE_FILES {
        let text = std::fs::read_to_string(Path::new(ROOT).join(file)).unwrap();
        assert!(text.contains(state), "{file} no longer defines {state}");
        for (number, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            for name in TOOLKIT {
                assert!(
                    !code.contains(name),
                    "{file}:{}: uses the toolkit: {line}",
                    number + 1
                );
            }
        }
    }
}
