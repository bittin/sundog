//! The two font families that the layout tests measure with, the one
//! helper that runs a test with the theme's font set to one of them, and
//! the tests of the lines that the view measures in the font it draws with.
//!
//! sundog draws with the font that the user sets in COSMIC and names no
//! family of its own, so a size that holds its text in one font may cut or
//! crowd it in another. The tests therefore run in two installed families:
//! the test font, which a bare Debian system falls back to, and a second
//! family of other widths and a taller line. This file is the only place
//! of the tests that names them; the check of the build setup reads the
//! table below to find the names that no other file may hold.

use std::sync::Arc;

use cosmic::iced::advanced::graphics::text::{Text, cosmic_text, font_system};
use cosmic::iced::core::layout::{Layout, Limits, Node};
use cosmic::iced::core::widget::Tree;
use cosmic::iced::core::{Pixels, Rectangle, Size, mouse, renderer};

use super::forecast::{
    LARGE_LINE, LARGE_LINE_ROOM, SOURCE_SIZE, line_for, menu_line, source_text, text_at, text_in,
};
use super::settings_ui::top_row_height;
use super::*;

/// A font family of the tests and the Debian package that installs it.
pub(super) struct Family {
    pub(super) name: &'static str,
    pub(super) package: &'static str,
}

/// The test font first, then the second family.
pub(super) const FAMILIES: [Family; 2] = [
    Family {
        name: "DejaVu Sans",
        package: "fonts-dejavu-core",
    },
    Family {
        name: "Andika",
        package: "fonts-sil-andika",
    },
];

/// The variable that tells a test binary started by [`in_family`] which
/// family its one test runs in.
const FAMILY_VAR: &str = "SUNDOG_TEST_FAMILY";

/// The path of this module's tests in the test binary.
const MODULE: &str = "applet::font_tests::";

/// Words like those of the popup, which both families draw whole.
const SAMPLE: &str = "Partly cloudy, 72° and a 10% chance";

/// A letter that the second family has and the test font lacks, so that a
/// text in the test font draws it with a face of the second family.
const FALLBACK_LETTER: char = '\u{526}';

/// Runs `check` with the theme's font set to `family`, from the test
/// `test` of this module.
///
/// The theme is global to the process, and the other tests, which run on
/// other threads at the same time, must keep drawing in the default font.
/// So the test is started again on its own in a new process of the test
/// binary, which sets the theme's font, checks that the text of the
/// popup is drawn in that family and runs `check`; in that process a call
/// for the other family does nothing. With the family missing the font
/// system draws with a fallback face, and the check of the faces fails
/// with the name of the package to install, so that a host without it
/// cannot pass a test by measuring in another font.
pub(super) fn in_family(family: &Family, test: &str, check: impl FnOnce()) {
    match std::env::var(FAMILY_VAR) {
        Ok(chosen) if chosen == family.name => {
            set_theme_font(family);
            check();
        }
        Ok(_) => {}
        Err(_) => {
            if let Err(output) = run_alone(family, test) {
                panic!("{test} fails in {}:\n{output}", family.name);
            }
        }
    }
}

/// Runs the test `test` of this module alone in a new process of the
/// test binary, in `family`, and gives its output when it does not pass.
fn run_alone(family: &Family, test: &str) -> Result<(), String> {
    let binary = std::env::current_exe().expect("the test binary has a path");
    let output = std::process::Command::new(binary)
        .args([
            &format!("{MODULE}{test}"),
            "--exact",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(FAMILY_VAR, family.name)
        .output()
        .expect("cannot start the test binary");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() && text.contains("1 passed") {
        Ok(())
    } else {
        Err(text)
    }
}

/// An application with nothing in it, for libcosmic's runtime to hold
/// while it takes a new theme. The applet itself would make a config
/// folder whose name the processes of [`in_family`] would share.
struct Bare(Core);

impl cosmic::Application for Bare {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = ();
    const APP_ID: &'static str = "io.github.elalonde.sundog.Tests";

    fn core(&self) -> &Core {
        &self.0
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.0
    }

    fn init(core: Core, _: ()) -> (Self, cosmic::app::Task<()>) {
        (Self(core), cosmic::app::Task::none())
    }

    fn view(&self) -> Element<'_, ()> {
        widget::text::body("").into()
    }
}

/// Sets the theme's font to `family` where the user's setting arrives
/// when sundog runs, in libcosmic's runtime, and checks the faces that
/// draw a text at 14 px regular and at 15 px bold.
fn set_theme_font(family: &Family) {
    let mut theme = cosmic::Theme::dark().cosmic().clone();
    theme.font = cosmic::cosmic_theme::FontConfig::new(family.name);
    let mut runtime = cosmic::app::cosmic::Cosmic::new(Bare(Core::default()));
    let change = cosmic::app::Action::AppThemeChange(cosmic::Theme::custom(Arc::new(theme)));
    let _ = runtime.update(cosmic::Action::Cosmic(change));
    let texts = widget::column::with_capacity(2)
        .push(widget::text::body(SAMPLE).size(14))
        .push(
            widget::text::body(SAMPLE)
                .size(15)
                .font(cosmic::font::bold()),
        );
    let families = families_of(&drawn(texts.into()).1);
    assert!(
        families == [family.name],
        "the faces drawn are of {families:?}, not of {}: install the package {}",
        family.name,
        family.package
    );
}

/// The renderer that measures the popup, built with the theme's font as
/// libcosmic builds the one that draws it.
pub(super) fn measuring_renderer() -> cosmic::Renderer {
    cosmic::Renderer::new(cosmic::font::default(), Pixels(14.0))
}

/// A face of the font system: its ID and the weight it is drawn at.
type Face = (cosmic_text::fontdb::ID, cosmic_text::fontdb::Weight);

/// Lays out `element` with no limit to its size, draws it, and gives the
/// layout and each face that draws a glyph of it, once each.
pub(super) fn drawn(element: Element<'_, Message>) -> (Node, Vec<Face>) {
    let mut element = element;
    let mut tree = Tree::new(element.as_widget());
    let mut renderer = measuring_renderer();
    let limits = Limits::new(Size::ZERO, Size::INFINITE);
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits);
    let theme = cosmic::Theme::dark();
    let style = renderer::Style {
        icon_color: on_background(&theme),
        text_color: on_background(&theme),
        scale_factor: 1.0,
    };
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &style,
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &Rectangle::with_size(node.size()),
    );
    let mut faces = Vec::new();
    for layer in renderer.layers() {
        for item in layer.text.iter().flat_map(|item| item.as_slice()) {
            let Text::Paragraph { paragraph, .. } = item else {
                continue;
            };
            let Some(paragraph) = paragraph.upgrade() else {
                continue;
            };
            for run in paragraph.buffer().layout_runs() {
                for glyph in run.glyphs {
                    let face = (glyph.font_id, glyph.font_weight);
                    if !faces.contains(&face) {
                        faces.push(face);
                    }
                }
            }
        }
    }
    (node, faces)
}

/// The families of `faces`, as the font system names them, once each.
pub(super) fn families_of(faces: &[Face]) -> Vec<String> {
    let system = font_system().read().expect("the font system is usable");
    let mut families: Vec<String> = Vec::new();
    for (id, _) in faces {
        let face = system
            .db()
            .face(*id)
            .expect("a face that drew a glyph is known");
        let name = face.families[0].0.clone();
        if !families.contains(&name) {
            families.push(name);
        }
    }
    families
}

/// The tallest own line of `faces` at `size`: the ascent, the descent and
/// the line gap of each face, scaled to the size.
pub(super) fn own_line(faces: &[Face], size: u16) -> f32 {
    let mut system = font_system().write().expect("the font system is usable");
    faces
        .iter()
        .map(|(id, weight)| {
            let face = system
                .raw()
                .get_font(*id, *weight)
                .expect("a drawn face loads");
            let metrics = face.metrics();
            (metrics.ascent - metrics.descent + metrics.leading) / f32::from(metrics.units_per_em)
                * f32::from(size)
        })
        .fold(0.0, f32::max)
}

/// Checks that two lengths agree within half a pixel.
#[track_caller]
fn assert_close(found: f32, expected: f32) {
    assert!(
        (found - expected).abs() <= 0.5,
        "{found} px is not {expected} px"
    );
}

// Each family of the tests is set as the theme's font, and the texts of
// the popup at 14 px regular and 15 px bold are drawn by faces of that
// family only.
#[test]
fn each_family_set_in_the_theme_draws_the_text() {
    for family in &FAMILIES {
        in_family(
            family,
            "each_family_set_in_the_theme_draws_the_text",
            || {
                let (_, faces) = drawn(text_at(SAMPLE, 13).into());
                assert_eq!(families_of(&faces), [family.name]);
            },
        );
    }
}

// A family that is not installed is drawn by a fallback face, so the
// helper fails, and its message names the package to install.
#[test]
fn a_family_that_is_not_installed_fails_and_names_its_package() {
    const MISSING: (&str, &str) = ("Sundog Missing Sans", "fonts-sundog-missing");
    const TEST: &str = "a_family_that_is_not_installed_fails_and_names_its_package";
    let missing = Family {
        name: MISSING.0,
        package: MISSING.1,
    };
    if std::env::var(FAMILY_VAR).is_ok() {
        in_family(&missing, TEST, || {});
        return;
    }
    let output = run_alone(&missing, TEST).expect_err("the helper passes without its family");
    assert!(
        output.contains("install the package fonts-sundog-missing"),
        "{output}"
    );
}

// In each family, a text of 11 to 15 px in each weight that the view asks
// for stands on the larger of 21 px and the own line of the faces that the
// layout drew, both as the view computes it and as the text is laid out.
// In the test font that is 21 px at every size; the second family's own
// line is taller at 14 and 15 px. A weight that the family lacks is drawn
// by another face, whose line it takes.
#[test]
fn a_body_text_stands_on_21_px_or_the_line_of_its_faces() {
    for (index, family) in FAMILIES.iter().enumerate() {
        in_family(
            family,
            "a_body_text_stands_on_21_px_or_the_line_of_its_faces",
            || {
                let fonts = [
                    cosmic::font::default(),
                    cosmic::font::bold(),
                    cosmic::font::semibold(),
                    cosmic::font::light(),
                ];
                for size in 11..=15 {
                    for font in fonts {
                        let (node, faces) = drawn(text_in(SAMPLE, size, font).into());
                        let expected = own_line(&faces, size).max(21.0);
                        assert_close(line_for(SAMPLE, size, font), expected);
                        assert_close(node.size().height, expected);
                        if index == 0 {
                            assert_close(expected, 21.0);
                        } else if size >= 14 {
                            assert!(expected > 21.5, "{size} px: {expected} px");
                        }
                    }
                }
            },
        );
    }
}

// A letter that the test font lacks is drawn by a face of the second
// family, whose line is taller: the text takes that line, and a text of
// three lines whose second line alone holds the letter has all three
// lines that tall.
#[test]
fn a_fallback_face_gives_its_taller_line_to_every_line_of_the_text() {
    in_family(
        &FAMILIES[0],
        "a_fallback_face_gives_its_taller_line_to_every_line_of_the_text",
        || {
            let text = format!("{SAMPLE} {FALLBACK_LETTER}");
            let (node, faces) = drawn(text_at(text.clone(), 15).into());
            assert_eq!(families_of(&faces), [FAMILIES[0].name, FAMILIES[1].name]);
            let expected = own_line(&faces, 15).max(21.0);
            assert!(expected > 21.5, "{expected} px");
            assert_close(line_for(&text, 15, cosmic::font::default()), expected);
            assert_close(node.size().height, expected);

            let three = format!("{SAMPLE}\n{text}\n{SAMPLE}");
            let (node, _) = drawn(text_at(three, 15).into());
            assert_close(node.size().height, 3.0 * expected);
        },
    );
}

// A text above 15 px, here 17 px bold, keeps 1.3 times its size while the
// own line of its faces is at most 1.4 times the size, as in the test
// font, and takes that own line when it is taller, as in the second
// family.
#[test]
fn a_larger_text_keeps_1_3_times_its_size_unless_its_faces_are_taller() {
    for (index, family) in FAMILIES.iter().enumerate() {
        in_family(
            family,
            "a_larger_text_keeps_1_3_times_its_size_unless_its_faces_are_taller",
            || {
                let bold = cosmic::font::bold();
                let (node, faces) = drawn(text_in(SAMPLE, 17, bold).into());
                let own = own_line(&faces, 17);
                let expected = if own > 17.0 * LARGE_LINE_ROOM {
                    own
                } else {
                    17.0 * LARGE_LINE
                };
                assert_close(line_for(SAMPLE, 17, bold), expected);
                assert_close(node.size().height, expected);
                if index == 0 {
                    assert_close(expected, 22.1);
                } else {
                    assert!(own > 17.0 * LARGE_LINE_ROOM, "{own} px");
                }
            },
        );
    }
}

// In each family a menu button's label stands on the larger of 20 px and
// the own line of its faces at 14 px, and the top row of the settings and
// About pages is the larger of 40 px, the `Back` button with its padding
// and the title, each on its measured line.
#[test]
fn the_menu_label_and_the_top_row_take_their_measured_lines() {
    for family in &FAMILIES {
        in_family(
            family,
            "the_menu_label_and_the_top_row_take_their_measured_lines",
            || {
                for (label, _, _) in popup::MENU {
                    let (_, faces) = drawn(widget::text::body(label).size(14).into());
                    assert_close(menu_line(label), own_line(&faces, 14).max(20.0));
                }
                let (back, _) = drawn(text_at(popup::BACK, 14).into());
                let back = back.size().height + 2.0 * 5.0;
                for title in [popup::SETTINGS, popup::ABOUT_TITLE] {
                    let (node, _) = drawn(text_in(title, 15, cosmic::font::bold()).into());
                    let expected = 40.0_f32.max(back).max(node.size().height);
                    assert_close(top_row_height(title), expected);
                }
            },
        );
    }
}

// In each family both forms of the source line under the tiles, plain and
// with its link, are one line on the body line of the view's function,
// which is 21 px at 11 px in both families.
#[test]
fn the_source_line_stands_on_the_body_line_in_each_family() {
    for family in &FAMILIES {
        in_family(
            family,
            "the_source_line_stands_on_the_body_line_in_each_family",
            || {
                let source = "Data from the forecast service";
                let font = cosmic::font::default();
                for link in [None, Some(("forecast service", "https://example.invalid/"))] {
                    let (node, faces) = drawn(source_text(source, link));
                    let expected = own_line(&faces, SOURCE_SIZE).max(21.0);
                    assert_close(line_for(source, SOURCE_SIZE, font), expected);
                    assert_close(node.size().height, expected);
                    assert_close(expected, 21.0);
                }
            },
        );
    }
}
