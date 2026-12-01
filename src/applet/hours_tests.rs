//! Tests of the hours of the forecast page as they are drawn: that the
//! first hour of a new day is marked in the accent colour with a line at
//! its left edge, and that every other hour is drawn plain.

use super::forecast::{CHANCE_COLOUR, DAY_MARK_LINE, HOUR_COLUMN, hour_column};
use super::tests::{colours_in, denver_page, layout_in};
use super::*;
use crate::applet::alerts::tests::texts_in;
use crate::popup::{ForecastView, HourView};
use cosmic::iced::core::Background;
use cosmic::iced::font::Weight;

/// The first column of `shown` that starts a new day.
fn marked_column(shown: &ForecastView) -> &HourView {
    shown
        .hourly
        .iter()
        .find(|hour| hour.day_start)
        .expect("the next 24 hours cross a midnight")
}

/// The rectangles that `element`, laid out at most `width` wide, fills
/// with the accent colour of `theme`.
fn accent_fills(
    element: Element<'_, Message>,
    width: f32,
    theme: &cosmic::Theme,
) -> Vec<Rectangle> {
    use cosmic::iced::core::widget::Tree;
    use cosmic::iced::core::{Font, Pixels, layout::Layout, layout::Limits, mouse, renderer};

    let mut element = element;
    let mut tree = Tree::new(element.as_widget());
    let mut renderer = cosmic::Renderer::new(Font::default(), Pixels(14.0));
    let limits = Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits);
    let style = renderer::Style {
        icon_color: on_background(theme),
        text_color: on_background(theme),
        scale_factor: 1.0,
    };
    element.as_widget().draw(
        &tree,
        &mut renderer,
        theme,
        &style,
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &Rectangle::with_size(node.size()),
    );
    let accent = Background::Color(theme.cosmic().accent_color().into());
    let mut out = Vec::new();
    for layer in renderer.layers() {
        for (quad, background) in &layer.quads {
            if *background == accent {
                out.push(quad.bounds);
            }
        }
    }
    out
}

// In the dark and the light theme, the column of the first hour of a new
// day in the Denver forecast draws its weekday and its temperature in the
// accent colour, the weekday bold, and a line of 1 px in the accent colour
// down its whole left edge, inside the 52 px that every column has; a
// chance in such a column keeps its blue. The column `Now`, which is not
// marked, has its time and temperature in the text colour, its time at the
// regular weight, and no line.
#[test]
fn the_first_hour_of_a_day_is_marked_in_the_accent_colour() {
    let shown = denver_page();
    let marked = HourView {
        precipitation: Some("40%".to_owned()),
        ..marked_column(&shown).clone()
    };
    let plain = shown.hourly[0].clone();
    assert!(!plain.day_start);
    assert_eq!(plain.time, popup::NOW);

    let width = 1000.0;
    for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
        let accent: Color = theme.cosmic().accent_color().into();
        let text = on_background(&theme);
        assert_ne!(accent, text);

        let (texts, _) = colours_in(hour_column(&marked), width, &theme);
        let expected = [
            (marked.time.clone(), accent),
            (marked.temperature.clone(), accent),
            ("40%".to_owned(), CHANCE_COLOUR),
        ];
        assert_eq!(texts, expected);
        let node = layout_in(hour_column(&marked), width);
        assert_eq!(node.bounds().width, HOUR_COLUMN);
        let lines = accent_fills(hour_column(&marked), width, &theme);
        let edge = Rectangle {
            x: 0.0,
            y: 0.0,
            width: DAY_MARK_LINE,
            height: node.bounds().height,
        };
        assert_eq!(lines, [edge]);
        assert_eq!(DAY_MARK_LINE, 1.0);

        let (texts, _) = colours_in(hour_column(&plain), width, &theme);
        assert_eq!(texts[0], (plain.time.clone(), text));
        assert_eq!(texts[1], (plain.temperature.clone(), text));
        assert!(accent_fills(hour_column(&plain), width, &theme).is_empty());
        let plain_width = layout_in(hour_column(&plain), width).bounds().width;
        assert_eq!(plain_width, HOUR_COLUMN);
    }

    let weight = |hour: &HourView| texts_in(hour_column(hour), 1000.0)[0].font.weight;
    assert_eq!(weight(&marked), Weight::Bold);
    assert_eq!(weight(&plain), Weight::Normal);
}
