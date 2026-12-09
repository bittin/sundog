//! Tests of the texts that a translation makes too long for the popup at
//! its least width: the lines that the applet logs for them when the start
//! option opens the popup.

use super::*;

use crate::i18n::{Catalogs, Environment, Language};
use crate::test_provider::{Almanac, Silent};
use cosmic::Application;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The Esperanto test catalog with a text for the place line that wraps to
/// three lines or more where the English text takes one, and a label of
/// the About entry of the menu that makes the two menu buttons wider than
/// the popup.
const TOO_LONG: &str = "
panel-no-place = Neniu loko estas elektita, do elektu lokon en la agordoj por vidi la veteron de via loko ĉiutage kaj ĉiuhore
popup-menu-about = Pri Sundog, la vetera aplikaĵeto de la panelo de la labortablo
";

/// A new folder `name` laid out as the catalog folder, with the English
/// catalog of the applet and the Esperanto test catalog followed by
/// `added`, whose messages take the place of those of the same ID.
fn stand_in_catalogs(name: &str, added: &str) -> PathBuf {
    let folder = crate::testing::scratch(name);
    let english = Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n/en/sundog.ftl");
    std::fs::create_dir_all(folder.join("en")).unwrap();
    std::fs::copy(english, folder.join("en/sundog.ftl")).unwrap();
    let test_catalog = crate::testing::data("loc/eo/sundog.ftl");
    // Fluent keeps the first text of a message given twice, so a message
    // of the test catalog that `added` gives again is left out.
    let ids: Vec<String> = added
        .lines()
        .filter_map(|line| Some(format!("{} =", line.split_once(" = ")?.0)))
        .collect();
    let mut text: String = std::fs::read_to_string(test_catalog)
        .unwrap()
        .lines()
        .filter(|line| !ids.iter().any(|id| line.starts_with(id.as_str())))
        .map(|line| format!("{line}\n"))
        .collect();
    text.push_str(added);
    std::fs::create_dir_all(folder.join("eo")).unwrap();
    std::fs::write(folder.join("eo/sundog.ftl"), text).unwrap();
    folder
}

/// Chooses Esperanto for this thread among the catalogs of `folder`.
fn choose_esperanto(folder: &Path) {
    let environment = Environment {
        lang: Some("eo".to_owned()),
        ..Environment::default()
    };
    let language = Language::new(&Catalogs::from_folder(folder), &environment);
    crate::i18n::testing::choose(Box::leak(Box::new(language)));
}

/// An applet with no place, as the sway check starts it: no request, and
/// the forecast page that says that no place is set.
fn applet_with_no_place() -> Sundog {
    let provider = Arc::new(Almanac::new(Arc::new(Silent)));
    let mut core = Core::default();
    core.set_main_window_id(Some(window::Id::unique()));
    let (applet, _) = Sundog::new(core, PanelInputs::default(), Refresh::new(provider, None));
    applet
}

/// The lines that the applet with no place logs from the moment its popup
/// opens on the forecast page, by the start option or by a press of the
/// panel button, until the popup has reached the screen.
fn logged_when_shown(by_start_option: bool) -> Vec<String> {
    let mut applet = applet_with_no_place();
    let main = applet.core.main_window_id().unwrap();
    if by_start_option {
        applet.popup = Popup::Starting(Some(Page::Forecast));
        let _ = applet.update(Message::Opened(main, Size::new(40.0, 36.0)));
    } else {
        let _ = applet.update(Message::Opened(main, Size::new(40.0, 36.0)));
        let _ = applet.update(Message::Pressed(super::tests::button()));
    }
    let open = applet.popup.surface().expect("the popup opens");
    let _ = crate::take_logged();
    let _ = applet.update(Message::Opened(open.id, Size::new(480.0, 400.0)));
    crate::take_logged()
}

// With a translation whose place line wraps to more lines than the English
// one and whose About label widens the menu past the popup's least width,
// the popup opened by the start option logs one line for each of the two
// texts, before the line that the popup was shown.
#[test]
fn the_start_option_logs_each_text_that_a_translation_cuts() {
    choose_esperanto(&stand_in_catalogs("fit-cut-at-start", TOO_LONG));
    assert_eq!(
        logged_when_shown(true),
        [
            "text cut: panel-no-place",
            "text cut: popup-menu-about",
            "popup shown: forecast",
        ]
    );
}

// The Esperanto test catalog alone, whose texts of this page are no longer
// than the English ones, and English itself cut nothing: the popup opened
// by the start option logs only that it was shown.
#[test]
fn a_translation_that_fits_and_english_log_no_cut_text() {
    choose_esperanto(&stand_in_catalogs("fit-cut-none", ""));
    assert_eq!(logged_when_shown(true), ["popup shown: forecast"]);
    crate::i18n::testing::english();
    assert_eq!(logged_when_shown(true), ["popup shown: forecast"]);
}

// A popup opened by a press of the panel button is the user's own, and the
// applet measures nothing then: with the translation that cuts two texts,
// it logs only that the popup was shown.
#[test]
fn a_popup_opened_by_a_press_logs_no_cut_text() {
    choose_esperanto(&stand_in_catalogs("fit-cut-pressed", TOO_LONG));
    assert_eq!(logged_when_shown(false), ["popup shown: forecast"]);
}
