//! The forecast page and the About page of the popup as they are drawn.
//!
//! The forecast page has a header with the place and at most one warning
//! line, a body of cards that scrolls, and a menu at the bottom with the
//! entries that show the other two pages. The header and the menu stay in
//! view however long the body is. Every colour comes from the COSMIC theme,
//! so the popup follows a dark or a light theme and the user's accent and
//! corners; the only fixed colours are those of the weather icons.

use std::rc::Rc;

use cosmic::iced::widget::text::LineHeight;
use cosmic::iced::widget::{container, svg, text};
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget;
use cosmic::{Element, theme};

use super::{
    Message, POPUP_PADDING, alerts, daily_section, file_icon, hourly_section, muted, muted_text,
    on_background,
};
use crate::icons::glyphs;
use crate::popup::{self, AlertsView, CurrentView, ForecastView, Header, Page, Tile};
use crate::window::POPUP_MAX_HEIGHT;

/// The padding of the header, from the top clockwise. The 10 px at the
/// bottom are the room between the header and the first card.
pub(super) const HEADER_PADDING: [f32; 4] = [2.0, 4.0, 10.0, 4.0];
pub(super) const PLACE_SIZE: u16 = 17;
pub(super) const WARNING_SIZE: u16 = 12;
/// The room between two cards of the body.
pub(super) const CARD_SPACING: f32 = 8.0;
/// The padding inside a card.
pub(super) const CARD_PADDING: f32 = 12.0;
/// The width of a card's border, which is seen only under the pointer on
/// a card that takes a press. Every card has it, so that a card keeps its
/// size when the border shows.
pub(super) const CARD_BORDER: f32 = 1.0;
pub(super) const HERO_ICON: u16 = 76;
/// The room between the large icon and the temperature.
pub(super) const HERO_GAP: f32 = 12.0;
pub(super) const TEMPERATURE_SIZE: u16 = 46;
pub(super) const CONDITION_SIZE: u16 = 15;
/// The size of today's high and low at the right end of the hero row.
pub(super) const RANGE_SIZE: u16 = 13;
/// The room between the hero row and the tiles.
pub(super) const GRID_ABOVE: f32 = 12.0;
/// The tiles are in rows of three, 6 px apart both ways.
pub(super) const TILE_COLUMNS: usize = 3;
pub(super) const TILE_GAP: f32 = 6.0;
/// The padding inside a tile, above and below, and at the sides.
pub(super) const TILE_PADDING: [f32; 2] = [7.0, 9.0];
pub(super) const TILE_LABEL_SIZE: u16 = 11;
pub(super) const TILE_GLYPH: u16 = 13;
/// The room between a tile's glyph and its label.
pub(super) const TILE_GLYPH_GAP: f32 = 4.0;
pub(super) const TILE_VALUE_SIZE: u16 = 15;
pub(super) const TILE_SUB_SIZE: u16 = 11;
/// The room between the tiles and the line that says where the values
/// come from.
pub(super) const SOURCE_ABOVE: f32 = 8.0;
pub(super) const SOURCE_SIZE: u16 = 11;
/// The heading line of a card: its title, and at its right end the text of
/// its button with a chevron 2 px after it.
pub(super) const HEADING_SIZE: u16 = 12;
pub(super) const HEADING_BELOW: f32 = 6.0;
pub(super) const HEADING_CHEVRON: u16 = 13;
pub(super) const HEADING_CHEVRON_GAP: f32 = 2.0;
/// The room between the body and the divider over the menu.
pub(super) const MENU_ABOVE: f32 = 10.0;
pub(super) const DIVIDER: f32 = 1.0;
pub(super) const MENU_TEXT: u16 = 14;
/// The line height of a menu entry's text. It is fixed, so that the menu
/// has the same height in every font and the body's room can be known
/// before the layout.
pub(super) const MENU_LINE: f32 = 20.0;
/// The padding of a menu entry, above and below, and at the sides.
pub(super) const MENU_PADDING: [f32; 2] = [7.0, 8.0];
pub(super) const MENU_GLYPH: u16 = 16;
/// The room between a menu entry's glyph and its text.
pub(super) const MENU_GLYPH_GAP: f32 = 10.0;
pub(super) const MENU_RADIUS: f32 = 8.0;
/// The height of one menu entry.
pub(super) const MENU_ENTRY: f32 = MENU_LINE + 2.0 * MENU_PADDING[0];
/// The height of the whole menu, with the room and the divider above it.
pub(super) const MENU_HEIGHT: f32 = MENU_ABOVE + DIVIDER + popup::MENU.len() as f32 * MENU_ENTRY;
/// The size of the texts under the title of the About page.
pub(super) const ABOUT_TEXT: u16 = 14;
/// The height of the top row of the About page, as that of the settings
/// page.
pub(super) const TOP_ROW: f32 = 40.0;

/// One part of the forecast page's body, in the order they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BodyPart {
    /// The block of alert cards, which has no heading of its own.
    Alerts,
    /// The one card of a page with no forecast, which says why.
    Message,
    /// The card of the current conditions.
    Conditions,
    /// The card of the days ahead.
    Days,
}

/// The parts of the body in the order they are drawn. The alert block
/// comes first, before the forecast or the card in its place, so that a
/// warning is the first thing read and never needs a scroll to be found.
pub(super) fn body_parts(shown: &ForecastView) -> Vec<BodyPart> {
    let mut parts = Vec::with_capacity(3);
    if shown.alerts.shown {
        parts.push(BodyPart::Alerts);
    }
    if shown.message.is_some() {
        parts.push(BodyPart::Message);
    }
    if shown.current.is_some() {
        parts.push(BodyPart::Conditions);
        parts.push(BodyPart::Days);
    }
    parts
}

/// The order of the body as one log line, such as `Alerts (1 active),
/// message`. The sway check reads it, since it cannot look into the popup.
pub(super) fn body_line(shown: &ForecastView) -> String {
    body_parts(shown)
        .into_iter()
        .map(|part| match part {
            BodyPart::Alerts => format!("Alerts ({} active)", shown.alerts.cards.len()),
            BodyPart::Message => "message".to_owned(),
            BodyPart::Conditions => "conditions".to_owned(),
            BodyPart::Days => "days".to_owned(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The forecast page: the header, the body of cards and the menu.
pub(super) fn forecast_page(shown: ForecastView) -> Element<'static, Message> {
    let parts = body_parts(&shown);
    let mut body = widget::column::with_capacity(parts.len()).spacing(CARD_SPACING);
    for part in parts {
        body = body.push(match part {
            BodyPart::Alerts => alerts::alert_block(&shown.alerts),
            BodyPart::Message => message_card(shown.message.clone().unwrap_or_default()),
            BodyPart::Conditions => match &shown.current {
                Some(current) => conditions_card(current, &shown),
                None => widget::space::vertical().height(0).into(),
            },
            BodyPart::Days => days_card(&shown),
        });
    }
    let menu = if shown.menu {
        menu()
    } else {
        widget::space::vertical().height(0).into()
    };
    forecast_layout(header(&shown.header), body.into(), menu)
}

/// Puts the header, the body and the menu of the forecast page one above
/// the other, so that the menu stays in view however long the body is and
/// however many lines the header's texts wrap to.
///
/// The header and the body share the popup's largest height less the
/// menu. Within that, the header is laid out first at its full height,
/// and the body scrolls in the room that is left. A room worked out
/// beforehand from the count of header lines would be too large when a
/// long place name or warning wraps, and the body would then push the
/// menu out of the popup. A short body leaves the popup as tall as its
/// content.
pub(super) fn forecast_layout<'a>(
    header: Element<'a, Message>,
    body: Element<'a, Message>,
    menu: Element<'a, Message>,
) -> Element<'a, Message> {
    let body = widget::scrollable(body)
        .height(Length::Shrink)
        .width(Length::Fill);
    let above_menu = widget::container(widget::column::with_capacity(2).push(header).push(body))
        .max_height(POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING - MENU_HEIGHT);
    widget::column::with_capacity(2)
        .push(above_menu)
        .push(menu)
        .into()
}

/// The header: the place line, and the warning line when there is one.
fn header(shown: &Header) -> Element<'static, Message> {
    let mut column = widget::column::with_capacity(2).push(
        widget::text::body(shown.place.clone())
            .size(PLACE_SIZE)
            .font(cosmic::font::bold())
            .width(Length::Fill),
    );
    if let Some(warning) = &shown.warning {
        column = column.push(
            widget::text::body(warning.clone())
                .size(WARNING_SIZE)
                .class(theme::Text::Custom(warning_text))
                .width(Length::Fill),
        );
    }
    widget::container(column)
        .padding(HEADER_PADDING)
        .width(Length::Fill)
        .into()
}

/// A card of the body around `content`.
fn card(content: Element<'static, Message>) -> Element<'static, Message> {
    widget::container(content)
        .padding(CARD_PADDING)
        .width(Length::Fill)
        .class(theme::Container::custom(|theme| card_style(theme, false)))
        .into()
}

/// The style of a card: libcosmic's primary container of the theme, with
/// its background, its text colour and its small corner radius, which
/// follows the user's choice of round or square corners. A card that takes
/// a press shows a border in the container's divider colour while the
/// pointer is over it (`hovered`).
pub(super) fn card_style(theme: &cosmic::Theme, hovered: bool) -> container::Style {
    let colours = theme.cosmic();
    let mut style = theme::Container::primary(colours, theme.transparent);
    let primary = colours.primary(theme.transparent);
    style.border = Border {
        color: if hovered {
            primary.divider.into()
        } else {
            Color::TRANSPARENT
        },
        width: CARD_BORDER,
        radius: colours.corner_radii.radius_s.into(),
    };
    style
}

/// The style of a tile, and of the track of a day's bar: the component
/// colour of the card it is on, with the card's corner radius.
pub(super) fn tile_style(theme: &cosmic::Theme) -> container::Style {
    let colours = theme.cosmic();
    container::Style {
        background: Some(Background::Color(
            colours.primary(theme.transparent).component.base.into(),
        )),
        border: Border {
            radius: colours.corner_radii.radius_s.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The warning line in the theme's warning colour.
pub(super) fn warning_text(theme: &cosmic::Theme) -> text::Style {
    text::Style {
        color: Some(theme.cosmic().warning_color().into()),
        ..Default::default()
    }
}

/// The text of a heading button in the theme's accent colour.
pub(super) fn accent_text(theme: &cosmic::Theme) -> text::Style {
    text::Style {
        color: Some(accent(theme)),
        ..Default::default()
    }
}

fn accent(theme: &cosmic::Theme) -> Color {
    theme.cosmic().accent_color().into()
}

/// The icon of a glyph's bytes, drawn as a symbolic icon: its strokes take
/// the colour of the style it is given, never the colour in the file.
pub(super) fn glyph_handle(bytes: &'static [u8]) -> widget::icon::Handle {
    widget::icon::from_svg_bytes(bytes).symbolic(true)
}

/// The glyph `bytes` at `size` in the colour that `colour` gives in the
/// theme.
pub(super) fn glyph(
    bytes: &'static [u8],
    size: u16,
    colour: fn(&cosmic::Theme) -> Color,
) -> Element<'static, Message> {
    widget::icon(glyph_handle(bytes))
        .size(size)
        .class(theme::Svg::Custom(Rc::new(move |theme| svg::Style {
            color: Some(colour(theme)),
        })))
        .into()
}

/// The glyph of the view state's name `name`. Every name the view gives is
/// one of the built-in glyphs, which a test checks; an empty image is still
/// better than a panic in the panel.
fn named_glyph(
    name: &str,
    size: u16,
    colour: fn(&cosmic::Theme) -> Color,
) -> Element<'static, Message> {
    glyph(glyphs::bytes(name).unwrap_or_default(), size, colour)
}

/// The heading line of a card: its title in capitals in the muted style,
/// and at its right end, when the card has one, the text of its button
/// with its chevron, in the accent colour.
pub(super) fn heading_line(
    title: &str,
    button: Option<(&'static str, &'static [u8])>,
) -> Element<'static, Message> {
    let mut row = widget::row::with_capacity(3)
        .push(
            widget::text::body(title.to_uppercase())
                .size(HEADING_SIZE)
                .font(cosmic::font::bold())
                .class(theme::Text::Custom(muted_text)),
        )
        .push(widget::space::horizontal())
        .align_y(Alignment::Center);
    if let Some((label, chevron)) = button {
        row = row.push(
            widget::row::with_capacity(2)
                .push(
                    widget::text::body(label)
                        .size(HEADING_SIZE)
                        .font(cosmic::font::semibold())
                        .class(theme::Text::Custom(accent_text)),
                )
                .push(glyph(chevron, HEADING_CHEVRON, accent))
                .spacing(HEADING_CHEVRON_GAP)
                .align_y(Alignment::Center),
        );
    }
    widget::container(row)
        .padding([0.0, 0.0, HEADING_BELOW, 0.0])
        .width(Length::Fill)
        .into()
}

/// The one card of a page with no forecast: the text that says why. It
/// takes no press.
fn message_card(message: String) -> Element<'static, Message> {
    card(widget::text::body(message).width(Length::Fill).into())
}

/// The card of the current conditions: the hero row, the tiles and the
/// source line. Expanded, it shows the hours ahead under them.
fn conditions_card(current: &CurrentView, shown: &ForecastView) -> Element<'static, Message> {
    let mut column = widget::column::with_capacity(4)
        .push(hero_row(current))
        .push(tile_grid(&current.tiles));
    if let Some(source) = &current.source {
        column = column.push(
            widget::container(
                widget::text::body(source.clone())
                    .size(SOURCE_SIZE)
                    .class(theme::Text::Custom(muted_text)),
            )
            .padding([SOURCE_ABOVE, 0.0, 0.0, 0.0]),
        );
    }
    if shown.current_expanded {
        column = column.push(hourly_section(&shown.hourly, shown.hourly_note));
    }
    card(column.width(Length::Fill).into())
}

/// The hero row: the icon of the conditions at now, the temperature over
/// the condition, and today's high and low at the right end.
fn hero_row(current: &CurrentView) -> Element<'static, Message> {
    let summary = widget::column::with_capacity(2)
        .push(
            widget::text::body(current.temperature.clone())
                .size(TEMPERATURE_SIZE)
                .font(cosmic::font::light()),
        )
        .push(
            widget::text::body(current.condition.clone())
                .size(CONDITION_SIZE)
                .font(cosmic::font::semibold()),
        );
    let mut range = widget::column::with_capacity(2).align_x(Alignment::End);
    for line in [&current.high, &current.low].into_iter().flatten() {
        range = range.push(range_line(line));
    }
    widget::row::with_capacity(4)
        .push(file_icon(current.icon, HERO_ICON))
        .push(summary)
        .push(widget::space::horizontal())
        .push(range)
        .spacing(HERO_GAP)
        .align_y(Alignment::Start)
        .width(Length::Fill)
        .into()
}

/// `High 52°` as the hero row draws it: the word in the muted style, the
/// value semibold in the card's text colour.
fn range_line(line: &str) -> Element<'static, Message> {
    let (word, value) = line.split_once(' ').unwrap_or((line, ""));
    widget::row::with_capacity(2)
        .push(
            widget::text::body(format!("{word} "))
                .size(RANGE_SIZE)
                .class(theme::Text::Custom(muted_text)),
        )
        .push(
            widget::text::body(value.to_owned())
                .size(RANGE_SIZE)
                .font(cosmic::font::semibold()),
        )
        .into()
}

/// The tiles in rows of three columns of equal width. A short last row
/// keeps the width of a column for each tile.
fn tile_grid(tiles: &[Tile]) -> Element<'static, Message> {
    let mut grid =
        widget::column::with_capacity(tiles.len().div_ceil(TILE_COLUMNS)).spacing(TILE_GAP);
    for chunk in tiles.chunks(TILE_COLUMNS) {
        let mut row = widget::row::with_capacity(TILE_COLUMNS).spacing(TILE_GAP);
        for tile in chunk {
            row = row.push(tile_view(tile));
        }
        for _ in chunk.len()..TILE_COLUMNS {
            row = row.push(widget::space::horizontal().width(Length::FillPortion(1)));
        }
        grid = grid.push(row);
    }
    widget::container(grid)
        .padding([GRID_ABOVE, 0.0, 0.0, 0.0])
        .width(Length::Fill)
        .into()
}

/// One tile: the glyph and the label, the value, and the second line.
fn tile_view(tile: &Tile) -> Element<'static, Message> {
    let label = widget::row::with_capacity(2)
        .push(named_glyph(tile.glyph, TILE_GLYPH, muted))
        .push(
            widget::text::body(tile.label)
                .size(TILE_LABEL_SIZE)
                .class(theme::Text::Custom(muted_text)),
        )
        .spacing(TILE_GLYPH_GAP)
        .align_y(Alignment::Center);
    let mut column = widget::column::with_capacity(3).push(label).push(
        widget::text::body(tile.value.clone())
            .size(TILE_VALUE_SIZE)
            .font(cosmic::font::semibold()),
    );
    if let Some(sub) = &tile.sub {
        column = column.push(
            widget::text::body(sub.clone())
                .size(TILE_SUB_SIZE)
                .class(theme::Text::Custom(muted_text)),
        );
    }
    widget::container(column)
        .padding(TILE_PADDING)
        .width(Length::FillPortion(1))
        .class(theme::Container::custom(tile_style))
        .into()
}

/// The card of the days ahead, with its heading line.
fn days_card(shown: &ForecastView) -> Element<'static, Message> {
    card(
        widget::column::with_capacity(2)
            .push(heading_line(popup::DAYS_TITLE, None))
            .push(daily_section(&shown.daily, shown.daily_note))
            .width(Length::Fill)
            .into(),
    )
}

/// The menu: a divider, then one entry for each page it shows.
fn menu() -> Element<'static, Message> {
    let mut column = widget::column::with_capacity(1 + popup::MENU.len()).push(
        widget::container(widget::space::vertical().height(Length::Fixed(DIVIDER)))
            .width(Length::Fill)
            .height(Length::Fixed(DIVIDER))
            .class(theme::Container::custom(divider_style)),
    );
    for (label, glyph_name, page) in popup::MENU {
        column = column.push(menu_entry(label, glyph_name, page));
    }
    widget::container(column)
        .padding([MENU_ABOVE, 0.0, 0.0, 0.0])
        .width(Length::Fill)
        .into()
}

/// The style of the divider over the menu, in the theme's divider colour
/// of the popup's background.
pub(super) fn divider_style(theme: &cosmic::Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(theme.cosmic().bg_divider().into())),
        ..Default::default()
    }
}

/// One entry of the menu: a row of the whole width with the glyph in the
/// muted style before the text, which shows `page` when pressed.
fn menu_entry(label: &'static str, glyph_name: &str, page: Page) -> Element<'static, Message> {
    let content = widget::row::with_capacity(2)
        .push(named_glyph(glyph_name, MENU_GLYPH, muted))
        .push(
            widget::text::body(label)
                .size(MENU_TEXT)
                .line_height(LineHeight::Absolute(MENU_LINE.into())),
        )
        .spacing(MENU_GLYPH_GAP)
        .align_y(Alignment::Center);
    widget::button::custom(content)
        .padding(MENU_PADDING)
        .width(Length::Fill)
        .class(theme::Button::Custom {
            active: Box::new(|_, theme| menu_entry_style(theme, false)),
            disabled: Box::new(|theme| menu_entry_style(theme, false)),
            hovered: Box::new(|_, theme| menu_entry_style(theme, true)),
            pressed: Box::new(|_, theme| menu_entry_style(theme, true)),
        })
        .on_press(Message::Show(page))
        .into()
}

/// The style of a menu entry: no background but the theme's hover colour
/// under the pointer, and the text in the colour of the popup's texts.
pub(super) fn menu_entry_style(theme: &cosmic::Theme, hovered: bool) -> widget::button::Style {
    let colours = theme.cosmic();
    let text = on_background(theme);
    widget::button::Style {
        background: hovered.then(|| {
            Background::Color(colours.background(theme.transparent).component.hover.into())
        }),
        border_radius: MENU_RADIUS.into(),
        text_color: Some(text),
        icon_color: Some(text),
        ..widget::button::Style::new()
    }
}

/// The About page: a top row with the way back and the title, the alert
/// block of the open popup when it is shown, then the name and the
/// version of the applet.
pub(super) fn about_page(alerts_shown: &AlertsView) -> Element<'static, Message> {
    let back = widget::button::custom(
        widget::row::with_capacity(2)
            .push(glyph(glyphs::GO_PREVIOUS, MENU_GLYPH, on_background))
            .push(widget::text::body(popup::BACK))
            .spacing(MENU_GLYPH_GAP / 2.0)
            .align_y(Alignment::Center),
    )
    .class(theme::Button::Text)
    .on_press(Message::Show(Page::Forecast));
    let top = widget::row::with_capacity(2)
        .push(back)
        .push(widget::text::heading(popup::ABOUT_TITLE))
        .spacing(CARD_SPACING)
        .height(Length::Fixed(TOP_ROW))
        .align_y(Alignment::Center);

    let mut body = widget::column::with_capacity(3)
        .spacing(CARD_SPACING)
        .align_x(Alignment::Center);
    // The alert cards come first here too, in the same state as on the
    // forecast page, so that a warning never needs the way back to be read.
    if alerts_shown.shown {
        body = body.push(alerts::alert_block(alerts_shown));
    }
    body = body.push(widget::text::title2("sundog")).push(
        widget::text::body(format!("Version {}", env!("CARGO_PKG_VERSION"))).size(ABOUT_TEXT),
    );
    let body = widget::container(
        widget::scrollable(body.width(Length::Fill))
            .height(Length::Shrink)
            .width(Length::Fill),
    )
    .max_height(POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING - TOP_ROW - CARD_SPACING);

    widget::column::with_capacity(2)
        .push(top)
        .push(body)
        .spacing(CARD_SPACING)
        .into()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::applet::alerts::tests::texts_in;
    use crate::applet::tests::{CONTENT_WIDTH, denver_page, page_with_alerts, popup_layout};
    use crate::units::Unit;

    /// The texts of a drawn page, in the order of the widget tree.
    fn drawn(page: Element<'static, Message>) -> Vec<String> {
        texts_in(page, CONTENT_WIDTH)
            .into_iter()
            .map(|text| text.content)
            .collect()
    }

    // A header taller than one line, as when a long place name or warning
    // wraps, stands in a fixed space above a body far taller than the
    // popup: the popup is 640 px tall, and the menu is laid out whole and
    // ends inside the padding. With a short body the popup is as tall as
    // its parts.
    #[test]
    fn a_wrapped_header_keeps_the_menu_in_view() {
        let space = |height: f32| -> Element<'static, Message> {
            widget::Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(height))
                .into()
        };
        let header = 120.0;
        for body in [2000.0, 100.0] {
            let page = forecast_layout(space(header), space(body), space(MENU_HEIGHT));
            let (size, menu) = popup_layout(page);
            assert_eq!(menu.height, MENU_HEIGHT, "{body}");
            assert_eq!(menu.y + menu.height, size.height - POPUP_PADDING, "{body}");
            let content = header + body + MENU_HEIGHT + 2.0 * POPUP_PADDING;
            assert_eq!(size.height, content.min(POPUP_MAX_HEIGHT), "{body}");
        }
    }

    // The forecast page with a model, after a round whose answer could not
    // be read, for a place with a long name: the warning line and the
    // place line are long enough to wrap in the popup's width, and the
    // menu, as tall as its two entries under the divider, is laid out
    // whole within the popup's largest height.
    #[test]
    fn the_menu_stays_in_view_with_a_long_warning() {
        let model = crate::provider::sample_model();
        let error = crate::provider::ProviderError::Data("unreadable".to_owned());
        let shown = popup::forecast_view(&popup::Inputs {
            model: Some(&model),
            now: model.now,
            unit: Unit::Fahrenheit,
            refresh_minutes: 15,
            place_name: Some("Llanfairpwllgwyngyll, Isle of Anglesey, Wales, United Kingdom"),
            place: Some("53.22,-4.20"),
            error: Some(&error),
            zone: &jiff::tz::TimeZone::UTC,
            alerts: None,
            alert_error: None,
            expanded: &BTreeSet::new(),
            all_alerts: false,
            clock: popup::Clock::Twelve,
            decimal_mark: popup::DecimalMark::Point,
            coordinates: None,
            expansions: popup::Expansions::default(),
        });
        assert!(shown.menu);
        assert_eq!(
            shown.header.warning.as_deref(),
            Some("The weather service sent an answer that could not be read")
        );
        let (size, menu) = popup_layout(forecast_page(shown));
        assert_eq!(size.height, POPUP_MAX_HEIGHT);
        assert_eq!(menu.height, MENU_HEIGHT);
        assert_eq!(menu.y + menu.height, POPUP_MAX_HEIGHT - POPUP_PADDING);
    }

    // The drawn forecast page of the recorded Denver forecast, collapsed:
    // none of the three headings of the earlier popup is drawn, the card
    // of the days ahead has its heading line in capitals, and the page
    // ends with the two menu entries in order. With no forecast and the
    // alerts of Ocean Shores, the alert block comes first under the place
    // line, then the one card with its text, then the menu.
    #[test]
    fn the_page_is_a_body_of_cards_with_the_menu_after_it() {
        let texts = drawn(forecast_page(denver_page()));
        for heading in ["Now", "Next 24 hours", "Next 7 days"] {
            assert!(!texts.iter().any(|t| t == heading), "{heading}: {texts:?}");
        }
        assert!(texts.iter().any(|t| t == "5 DAYS"), "{texts:?}");
        assert_eq!(texts[texts.len() - 2..], ["Settings", "About sundog"]);

        let without = page_with_alerts(None);
        let message = without.message.clone().unwrap();
        let first_title = without.alerts.cards[0].title.clone();
        let texts = drawn(forecast_page(without));
        let at = |text: &str| texts.iter().position(|t| t == text);
        // The place line of the header comes before the body.
        assert_eq!(at("46.97,-124.16"), Some(0), "{texts:?}");
        assert_eq!(at(&first_title), Some(1), "{texts:?}");
        assert_eq!(at(&message), Some(texts.len() - 3), "{texts:?}");
        assert_eq!(texts[texts.len() - 2..], ["Settings", "About sundog"]);
    }

    // The tiles of the conditions card name glyphs that are built in, and
    // each of the 17 glyph files under `data/icons/glyphs/` is built in
    // once, byte for byte equal to its file of the test data, with no
    // other file in the folder. Every glyph is drawn as a symbolic icon,
    // so that it takes the colour of its style.
    #[test]
    fn every_glyph_is_its_file_of_the_test_data_and_drawn_symbolic() {
        let names: BTreeSet<&str> = glyphs::ALL.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), 17);
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons/glyphs");
        let files: BTreeSet<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        let expected: BTreeSet<String> = names
            .iter()
            .map(|name| format!("{name}-symbolic.svg"))
            .collect();
        assert_eq!(files, expected);
        for (name, bytes) in glyphs::ALL {
            let path = crate::testing::overlay(&format!("icons/glyphs/{name}-symbolic.svg"));
            assert_eq!(std::fs::read(path).unwrap(), bytes, "{name}");
            assert!(glyph_handle(bytes).symbolic, "{name}");
        }
        for (_, glyph, _) in popup::MENU {
            assert!(glyphs::bytes(glyph).is_some(), "{glyph}");
        }
        for tile in denver_page().current.unwrap().tiles {
            assert!(glyphs::bytes(tile.glyph).is_some(), "{}", tile.glyph);
        }
    }

    // With the dark and the light theme of libcosmic, a card has the
    // background, the text colour and the small corner radius of the
    // theme's primary container, a 1 px border that is seen only under the
    // pointer, in the container's divider colour; a tile and the track of
    // a bar have the container's component colour and the same radius; the
    // warning line takes the theme's warning colour, a heading button its
    // accent colour, the divider over the menu the divider colour of the
    // background, and a menu entry the hover colour under the pointer. The
    // muted style is the text colour at alpha 0.7. The two themes give
    // different colours.
    #[test]
    fn the_cards_and_their_texts_take_the_colours_of_the_theme() {
        let mut cards = BTreeSet::new();
        for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
            let colours = theme.cosmic();
            let primary = colours.primary(theme.transparent);
            let radius: cosmic::iced::border::Radius = colours.corner_radii.radius_s.into();

            let plain = card_style(&theme, false);
            let background = Background::Color(primary.base.into());
            assert_eq!(plain.background, Some(background));
            assert_eq!(plain.text_color, Some(primary.on.into()));
            assert_eq!(plain.border.radius, radius);
            assert_eq!(plain.border.width, CARD_BORDER);
            assert_eq!(plain.border.color.a, 0.0);
            let hovered = card_style(&theme, true);
            assert_eq!(hovered.border.color, primary.divider.into());
            assert_eq!(hovered.border.width, CARD_BORDER);
            cards.insert(format!("{background:?}"));

            let tile = tile_style(&theme);
            let component = Background::Color(primary.component.base.into());
            assert_eq!(tile.background, Some(component));
            assert_eq!(tile.border.radius, radius);
            assert_ne!(tile.background, plain.background);

            let warning: Color = colours.warning_color().into();
            assert_eq!(warning_text(&theme).color, Some(warning));
            let accent_colour: Color = colours.accent_color().into();
            assert_eq!(accent_text(&theme).color, Some(accent_colour));
            assert_eq!(
                divider_style(&theme).background,
                Some(Background::Color(colours.bg_divider().into()))
            );
            let hover = colours.background(theme.transparent).component.hover;
            assert_eq!(menu_entry_style(&theme, false).background, None);
            assert_eq!(
                menu_entry_style(&theme, true).background,
                Some(Background::Color(hover.into()))
            );
            assert_eq!(
                menu_entry_style(&theme, true).border_radius,
                MENU_RADIUS.into()
            );

            let text = on_background(&theme);
            let muted_colour = muted(&theme);
            assert_eq!(muted_colour, Color { a: 0.7, ..text });
        }
        assert_eq!(cards.len(), 2, "the dark and the light card are alike");
    }
}
