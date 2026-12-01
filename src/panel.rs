//! What the COSMIC panel tells the applet about itself.
//!
//! The panel starts each applet with environment variables that describe the
//! panel, each holding one value written in RON, the notation that COSMIC uses
//! for its settings. The applet reads three of them once, at start: the size
//! of the panel, the screen edge it sits on, and its background. Outside the
//! panel none of them is set, and the applet takes the defaults, which match
//! a small panel at the top of the screen.

use serde::Deserialize;
use serde::de::DeserializeOwned;

/// The variable that holds the panel's size.
pub const SIZE_VARIABLE: &str = "COSMIC_PANEL_SIZE";
/// The variable that holds the screen edge of the panel.
pub const ANCHOR_VARIABLE: &str = "COSMIC_PANEL_ANCHOR";
/// The variable that holds the panel's background.
pub const BACKGROUND_VARIABLE: &str = "COSMIC_PANEL_BACKGROUND";

/// The size of the panel, as the user picks it in COSMIC Settings, or a
/// custom icon size in logical pixels.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum PanelSize {
    XS,
    S,
    M,
    L,
    XL,
    Custom(u32),
}

/// The screen edge that the panel sits on.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Anchor {
    Top,
    Bottom,
    Left,
    Right,
}

impl Anchor {
    /// True for a panel that runs along the top or bottom edge, where the
    /// applet's content is laid out in a row.
    pub fn is_horizontal(self) -> bool {
        matches!(self, Anchor::Top | Anchor::Bottom)
    }
}

/// The panel's background: the theme's own, forced dark or light, or a colour
/// given as red, green and blue.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub enum Background {
    ThemeDefault,
    Dark,
    Light,
    Color((f32, f32, f32)),
}

/// The three values the applet reads from the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelInputs {
    pub size: PanelSize,
    pub anchor: Anchor,
    pub background: Background,
}

impl Default for PanelInputs {
    fn default() -> Self {
        PanelInputs {
            size: PanelSize::S,
            anchor: Anchor::Top,
            background: Background::ThemeDefault,
        }
    }
}

impl PanelInputs {
    /// Read the panel's values from the environment of this process, and
    /// print one line to standard error for each value that cannot be read.
    pub fn from_environment() -> Self {
        let value = |name| std::env::var(name).ok();
        let (inputs, problems) = Self::read(
            value(SIZE_VARIABLE).as_deref(),
            value(ANCHOR_VARIABLE).as_deref(),
            value(BACKGROUND_VARIABLE).as_deref(),
        );
        for problem in problems {
            eprintln!("cosmic-applet-sundog: {problem}");
        }
        inputs
    }

    /// Read the three values, each present or absent, and return them with
    /// one message for each value that is present but cannot be read.
    ///
    /// An absent value takes its default silently, since that is the normal
    /// case outside the panel. A value that cannot be read also takes its
    /// default, so that a newer panel with a value this applet does not know
    /// still gets a working button.
    pub fn read(
        size: Option<&str>,
        anchor: Option<&str>,
        background: Option<&str>,
    ) -> (Self, Vec<String>) {
        let defaults = Self::default();
        let mut problems = Vec::new();
        let inputs = PanelInputs {
            size: read_value(SIZE_VARIABLE, size, defaults.size, &mut problems),
            anchor: read_value(ANCHOR_VARIABLE, anchor, defaults.anchor, &mut problems),
            background: read_value(
                BACKGROUND_VARIABLE,
                background,
                defaults.background,
                &mut problems,
            ),
        };
        (inputs, problems)
    }
}

fn read_value<T: DeserializeOwned + std::fmt::Debug>(
    name: &str,
    value: Option<&str>,
    default: T,
    problems: &mut Vec<String>,
) -> T {
    let Some(text) = value else {
        return default;
    };
    match ron::from_str(text) {
        Ok(read) => read,
        Err(error) => {
            problems.push(format!(
                "{name}: cannot read {text:?} ({error}); using {default:?}"
            ));
            default
        }
    }
}

/// The text styles of libcosmic's `widget::text` module that the panel
/// button's text can take, from the smallest to the largest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStyle {
    Body,
    Title4,
    Title3,
    Title2,
}

/// The sizes of the panel button for one panel size, in logical pixels.
///
/// "Along" is the direction in which the panel runs (across the screen for a
/// top or bottom panel), "across" the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub icon: u16,
    pub padding_along: u16,
    pub padding_across: u16,
    pub text: TextStyle,
}

impl Metrics {
    /// How many pixels a weather file is drawn past the icon box on each
    /// side.
    ///
    /// sundog's weather files are 64 by 64 with an empty margin round the
    /// drawing, which spans about 49 of the 64 units. Drawn in the box as
    /// they are, they look smaller than the theme's symbolic icons of the
    /// panel's other applets, which fill their box. Drawn larger by 64/49,
    /// the drawing itself fills the box: that is 15/98 of the box more on
    /// each side, rounded to the nearest pixel with a half rounded up. It
    /// is held to the padding across the panel, so that no padding falls
    /// below zero.
    pub fn file_growth(self) -> u16 {
        // Rounding n * 15 / 98 to the nearest whole number, a half up, in
        // whole numbers: floor((30 n + 98) / 196).
        let growth = (u32::from(self.icon) * 30 + 98) / 196;
        growth.min(u32::from(self.padding_across)) as u16
    }

    /// The sizes for drawing one of sundog's weather files: the file larger
    /// than the box by the growth on each side, and each padding smaller by
    /// the same amount, so that the panel button keeps its size. The text
    /// style is the same.
    pub fn for_weather_file(self) -> Metrics {
        let growth = self.file_growth();
        Metrics {
            icon: self.icon + 2 * growth,
            padding_along: self.padding_along - growth,
            padding_across: self.padding_across - growth,
            text: self.text,
        }
    }
}

/// The smallest and largest icon that a custom panel size gives. Below 16
/// pixels a symbolic icon is no longer readable, and above 128 the button
/// would be larger than any panel COSMIC offers.
const CUSTOM_ICON_MIN: u32 = 16;
const CUSTOM_ICON_MAX: u32 = 128;

impl PanelSize {
    /// The icon size, paddings and text style of the panel button. These
    /// values are sundog's own, chosen to sit well beside the panel's other
    /// applets at each size.
    pub fn metrics(self) -> Metrics {
        let metrics = |icon, padding_along, padding_across, text| Metrics {
            icon,
            padding_along,
            padding_across,
            text,
        };
        match self {
            PanelSize::XS => metrics(16, 8, 6, TextStyle::Body),
            PanelSize::S => metrics(20, 10, 8, TextStyle::Body),
            PanelSize::M => metrics(24, 12, 8, TextStyle::Title4),
            PanelSize::L => metrics(32, 14, 10, TextStyle::Title3),
            PanelSize::XL => metrics(48, 16, 12, TextStyle::Title2),
            PanelSize::Custom(size) => {
                let icon = size.clamp(CUSTOM_ICON_MIN, CUSTOM_ICON_MAX) as u16;
                let text = match icon {
                    ..=20 => TextStyle::Body,
                    21..=24 => TextStyle::Title4,
                    25..=32 => TextStyle::Title3,
                    _ => TextStyle::Title2,
                };
                metrics(icon, 12, 8, text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(size: Option<&str>, anchor: Option<&str>, background: Option<&str>) -> PanelInputs {
        let (inputs, problems) = PanelInputs::read(size, anchor, background);
        assert!(problems.is_empty(), "{problems:?}");
        inputs
    }

    // Each named panel size, and custom sizes inside and outside the range of
    // icons, give the icon size, the two paddings and the text style of the
    // size table.
    #[test]
    fn each_panel_size_gives_its_icon_paddings_and_text_style() {
        let cases = [
            ("XS", 16, 8, 6, TextStyle::Body),
            ("S", 20, 10, 8, TextStyle::Body),
            ("M", 24, 12, 8, TextStyle::Title4),
            ("L", 32, 14, 10, TextStyle::Title3),
            ("XL", 48, 16, 12, TextStyle::Title2),
            ("Custom(40)", 40, 12, 8, TextStyle::Title2),
            ("Custom(4)", 16, 12, 8, TextStyle::Body),
            ("Custom(400)", 128, 12, 8, TextStyle::Title2),
            ("Custom(20)", 20, 12, 8, TextStyle::Body),
            ("Custom(24)", 24, 12, 8, TextStyle::Title4),
            ("Custom(32)", 32, 12, 8, TextStyle::Title3),
        ];
        for (text, icon, along, across, style) in cases {
            let size = read(Some(text), None, None).size;
            let expected = Metrics {
                icon,
                padding_along: along,
                padding_across: across,
                text: style,
            };
            assert_eq!(size.metrics(), expected, "{text}");
        }
        assert_eq!(
            read(Some("Custom(40)"), None, None).size,
            PanelSize::Custom(40)
        );
    }

    // A weather file is drawn larger than the icon box by about 64/49 and
    // the paddings shrink to match. Each named size and the custom sizes
    // around the steps of the rounding and the cap give the growth on each
    // side, the drawn size and the two paddings of the size table: 7.35 at
    // Custom(48) rounds down to 7, 7.5 at Custom(49) rounds up to 8, and
    // from Custom(56) on the growth stays at 8, the padding across. For
    // every one, the button is as large as with the icon box and the
    // paddings of the plain table.
    #[test]
    fn a_weather_file_is_drawn_past_the_box_with_smaller_paddings() {
        let cases = [
            ("XS", 2, 20, 6, 4),
            ("S", 3, 26, 7, 5),
            ("M", 4, 32, 8, 4),
            ("L", 5, 42, 9, 5),
            ("XL", 7, 62, 9, 5),
            ("Custom(16)", 2, 20, 10, 6),
            ("Custom(40)", 6, 52, 6, 2),
            ("Custom(48)", 7, 62, 5, 1),
            ("Custom(49)", 8, 65, 4, 0),
            ("Custom(56)", 8, 72, 4, 0),
            ("Custom(400)", 8, 144, 4, 0),
        ];
        for (text, growth, drawn, along, across) in cases {
            let boxed = read(Some(text), None, None).size.metrics();
            assert_eq!(boxed.file_growth(), growth, "{text}");
            let file = boxed.for_weather_file();
            assert_eq!(
                (file.icon, file.padding_along, file.padding_across),
                (drawn, along, across),
                "{text}"
            );
            assert_eq!(file.text, boxed.text, "{text}");
            assert_eq!(
                file.icon + 2 * file.padding_along,
                boxed.icon + 2 * boxed.padding_along,
                "{text}"
            );
            assert_eq!(
                file.icon + 2 * file.padding_across,
                boxed.icon + 2 * boxed.padding_across,
                "{text}"
            );
        }
    }

    // Each of the four screen edges is read as itself.
    #[test]
    fn each_anchor_is_read() {
        let cases = [
            ("Top", Anchor::Top),
            ("Bottom", Anchor::Bottom),
            ("Left", Anchor::Left),
            ("Right", Anchor::Right),
        ];
        for (text, anchor) in cases {
            assert_eq!(read(None, Some(text), None).anchor, anchor, "{text}");
        }
    }

    // Each background is read as itself, a colour with its three numbers.
    #[test]
    fn each_background_is_read() {
        let cases = [
            ("ThemeDefault", Background::ThemeDefault),
            ("Dark", Background::Dark),
            ("Light", Background::Light),
            ("Color((0.1, 0.2, 0.3))", Background::Color((0.1, 0.2, 0.3))),
        ];
        for (text, background) in cases {
            assert_eq!(
                read(None, None, Some(text)).background,
                background,
                "{text}"
            );
        }
    }

    // With none of the three variables set, as outside the panel, the applet
    // takes a small panel at the top with the theme's background, and says
    // nothing about it.
    #[test]
    fn unset_values_give_the_defaults_silently() {
        let (inputs, problems) = PanelInputs::read(None, None, None);
        assert_eq!(
            inputs,
            PanelInputs {
                size: PanelSize::S,
                anchor: Anchor::Top,
                background: Background::ThemeDefault,
            }
        );
        assert!(problems.is_empty(), "{problems:?}");
    }

    // A value that is not one the panel writes takes the default, with one
    // message that names its variable.
    #[test]
    fn unreadable_values_give_the_default_with_one_message_each() {
        let defaults = PanelInputs::default();
        let (inputs, problems) = PanelInputs::read(Some("Large"), None, None);
        assert_eq!(inputs.size, defaults.size);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains(SIZE_VARIABLE), "{problems:?}");

        let (inputs, problems) = PanelInputs::read(None, Some("top"), None);
        assert_eq!(inputs.anchor, defaults.anchor);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains(ANCHOR_VARIABLE), "{problems:?}");

        let (inputs, problems) = PanelInputs::read(None, None, Some(""));
        assert_eq!(inputs.background, defaults.background);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains(BACKGROUND_VARIABLE), "{problems:?}");

        let (inputs, problems) = PanelInputs::read(Some(""), Some(""), Some(""));
        assert_eq!(inputs, defaults);
        assert_eq!(problems.len(), 3, "{problems:?}");
    }
}
