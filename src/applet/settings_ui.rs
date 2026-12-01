//! The settings page as it is drawn: the top row with the way back, the
//! alert block when it is shown, then the groups of the page, each a title
//! over a card of rows.

use cosmic::iced::font::Weight;
use cosmic::iced::widget::{container, text};
use cosmic::iced::{Alignment, Background, Border, Color, Length, Padding};
use cosmic::widget;
use cosmic::widget::text_input;
use cosmic::{Element, theme};

use super::buttons;
use super::forecast::{SCROLLBAR_GAP, TOP_ROW, card_divider_style, divider_style, glyph};
use super::spacing::{SPACE_M, SPACE_S, SPACE_XS, SPACE_XXS, SPACE_XXXS};
use super::{
    Message, POPUP_PADDING, Page, alerts, card_muted, card_muted_text, on_background, on_card,
};
use crate::icons::glyphs;
use crate::places::Row;
use crate::popup::{self, AlertsView};
use crate::settings::{self as page, SettingsView};
use crate::window::POPUP_MAX_HEIGHT;

/// The room between `Back` and the title in the top row.
pub(super) const TOP_ROW_GAP: f32 = SPACE_XXS;
/// The room between the top row and its divider, and between the divider
/// and the body.
pub(super) const TOP_GAP: f32 = SPACE_XS;
/// The size of the title `Settings`.
const TITLE_SIZE: u16 = 15;
/// The size of the glyph of `Back`, and the room between it and the word.
const BACK_GLYPH: u16 = 16;
pub(super) const BACK_GLYPH_GAP: f32 = SPACE_XXXS;
/// The size of a group's title, and its padding: room above it to set the
/// group apart from the one before, less room under it so that it reads
/// with its own card, and a small inset at both sides. The first title of
/// the body has no room above, since the divider of the top row already
/// leaves room.
const GROUP_TITLE_SIZE: u16 = 13;
pub(super) const GROUP_TITLE_PADDING: [f32; 4] = [SPACE_M, SPACE_XXXS, SPACE_XXS, SPACE_XXXS];
pub(super) const FIRST_GROUP_TITLE_PADDING: [f32; 4] = [0.0, SPACE_XXXS, SPACE_XXS, SPACE_XXXS];
/// The corner radius of a group's card of rows.
const GROUP_RADIUS: f32 = 12.0;
/// The padding of a row in a group's card, top and bottom, then the sides.
pub(super) const ROW_PADDING: [f32; 2] = [SPACE_XS, SPACE_S];
/// The padding of the line under the items of `Units and formats`: less
/// room above than a row, so that the line reads as a note on the items,
/// and the sides of a row, so that its text starts where theirs does.
pub(super) const NOTE_PADDING: [f32; 4] = [SPACE_XXS, SPACE_S, SPACE_XS, SPACE_S];
/// The room between the parts of a row of My places.
pub(super) const PLACE_GAP: f32 = SPACE_XS;
/// The size of the round mark of a row of My places, and its ring.
const MARK: f32 = 18.0;
const MARK_RING: f32 = 2.0;
/// The size of the second line of a row of My places.
const PLACE_SUB_SIZE: u16 = 12;
/// The size of the round delete button and of its glyph.
const DELETE_BUTTON: f32 = 30.0;
const DELETE_GLYPH: u16 = 16;
/// The size of the small texts under the items: the attribution and the
/// line about following the system.
const SMALL_TEXT: u16 = 11;
/// The size and the weight of the texts of the buttons `Search` and `Add`.
const BUTTON_TEXT: u16 = 13;
pub(super) const BUTTON_WEIGHT: Weight = Weight::Semibold;
/// The size of the glyph at the start of the search field.
const FIELD_GLYPH: u16 = 16;
/// The width of the border of a field that has the keyboard.
pub(super) const FIELD_BORDER: f32 = 1.0;
/// The list of results: no room above, since the search row over it is
/// padded, a small inset at the sides that brings a result's text in line
/// with the text of every row, and room under the last result.
pub(super) const RESULTS_PADDING: [f32; 4] = [0.0, SPACE_XXXS, SPACE_XXS, SPACE_XXXS];
/// A result of the search: the room between its parts, its padding and
/// its corner radius.
pub(super) const RESULT_GAP: f32 = SPACE_XXS;
pub(super) const RESULT_PADDING: [f32; 2] = [SPACE_XXS, SPACE_XS];
const RESULT_RADIUS: f32 = 8.0;
/// The alpha of the accent colour under a result with the pointer on it:
/// stronger on a dark theme, where a soft accent is harder to see.
const RESULT_HOVER_DARK: f32 = 0.16;
const RESULT_HOVER_LIGHT: f32 = 0.10;
/// The rows of the group `Add a place` with a field: their padding, the
/// same as any row of a card, and the room between the field and its
/// button.
pub(super) const FIELD_ROW_PADDING: [f32; 2] = [SPACE_XS, SPACE_S];
pub(super) const FIELD_GAP: f32 = SPACE_XXS;
/// The attribution and the messages of `Add a place`: the sides of a row,
/// so that their text starts where the fields do, and no room above, since
/// the row over them is already padded.
pub(super) const MESSAGE_PADDING: [f32; 4] = [0.0, SPACE_S, SPACE_XS, SPACE_S];

/// A part of the body of the settings page, from top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SettingsPart {
    /// The alert block of the open popup.
    Alerts,
    /// A group, by its title.
    Group(&'static str),
}

/// The parts of the body: the alert block first when it is shown, so that
/// a warning never needs the way back to be read, then the groups in the
/// order of the page.
pub(super) fn settings_parts(shown: &SettingsView, alerts_shown: bool) -> Vec<SettingsPart> {
    let mut parts = Vec::with_capacity(1 + shown.groups.len());
    if alerts_shown {
        parts.push(SettingsPart::Alerts);
    }
    parts.extend(shown.groups.iter().map(|title| SettingsPart::Group(title)));
    parts
}

/// The settings page: the frame of `page_frame` with the title
/// `Settings`, then the parts of `settings_parts`. Every change on the page
/// applies at once; there is nothing to save.
pub(super) fn settings_page(shown: SettingsView, alerts: &AlertsView) -> Element<'static, Message> {
    page_frame(popup::SETTINGS, settings_body(shown, alerts))
}

/// The body of the settings page, as it scrolls under the top row.
pub(super) fn settings_body(
    shown: SettingsView,
    alerts: &AlertsView,
) -> widget::Column<'static, Message, cosmic::Theme> {
    let mut body = widget::column::with_capacity(13);
    for (index, part) in settings_parts(&shown, alerts.shown).into_iter().enumerate() {
        body = match part {
            SettingsPart::Alerts => body.push(alerts::alert_block(alerts)),
            SettingsPart::Group(title) => body
                .push(
                    widget::container(
                        widget::text(title)
                            .size(GROUP_TITLE_SIZE)
                            .font(cosmic::font::bold()),
                    )
                    .padding(if index == 0 {
                        FIRST_GROUP_TITLE_PADDING
                    } else {
                        GROUP_TITLE_PADDING
                    }),
                )
                .push(padded_card(group_rows(title, &shown))),
        };
    }
    body
}

/// The frame of the settings and the About page: a top row with the way
/// back and the title over a divider, then `body`, which scrolls inside
/// the popup's largest height, as on the forecast page.
pub(super) fn page_frame(
    title: &'static str,
    body: widget::Column<'static, Message, cosmic::Theme>,
) -> Element<'static, Message> {
    let back = widget::button::custom(
        widget::row::with_capacity(2)
            .push(glyph(glyphs::GO_PREVIOUS, BACK_GLYPH, on_background))
            .push(widget::text::body(popup::BACK))
            .spacing(BACK_GLYPH_GAP)
            .align_y(Alignment::Center),
    )
    .class(buttons::BACK.style())
    .on_press(Message::Show(Page::Forecast));
    let top = widget::row::with_capacity(2)
        .push(back)
        .push(
            widget::text(title)
                .size(TITLE_SIZE)
                .font(cosmic::font::bold()),
        )
        .spacing(TOP_ROW_GAP)
        .height(Length::Fixed(TOP_ROW))
        .align_y(Alignment::Center);
    let divider = widget::container(widget::space::vertical().height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .class(theme::Container::custom(divider_style));

    let room = POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING - TOP_ROW - 1.0 - 2.0 * TOP_GAP;
    let body = widget::container(
        widget::scrollable(body.width(Length::Fill))
            .spacing(SCROLLBAR_GAP)
            .height(Length::Shrink)
            .width(Length::Fill),
    )
    .max_height(room);

    widget::column::with_capacity(3)
        .push(top)
        .push(divider)
        .push(body)
        .spacing(TOP_GAP)
        .into()
}

/// The rows of the group `title`, each with its padding in the group's
/// card: the padding of a row for every item, and less room above the
/// note under the items of `Units and formats`.
pub(super) fn group_rows(
    title: &str,
    shown: &SettingsView,
) -> Vec<(Element<'static, Message>, Padding)> {
    let rows = |items: Vec<Element<'static, Message>>| {
        items
            .into_iter()
            .map(|item| (item, Padding::from(ROW_PADDING)))
            .collect::<Vec<_>>()
    };
    match title {
        "My places" => rows(place_rows(shown)),
        // Each part of the group carries its own padding.
        "Add a place" => vec![(add_place(shown), Padding::ZERO)],
        "Units and formats" => {
            let mut items = rows(vec![
                choice_item(
                    page::UNITS_ITEM,
                    &shown.unit,
                    &page::UNIT_SETTINGS,
                    Message::Unit,
                ),
                choice_item(
                    page::CLOCK_ITEM,
                    &shown.clock,
                    &page::CLOCK_SETTINGS,
                    Message::Clock,
                ),
                choice_item(
                    page::DECIMAL_MARK_ITEM,
                    &shown.decimal_mark,
                    &page::DECIMAL_MARK_SETTINGS,
                    Message::DecimalMark,
                ),
            ]);
            items.push((small_text(page::FOLLOWS_SYSTEM), NOTE_PADDING.into()));
            items
        }
        "Refresh" => rows(vec![refresh_item(shown)]),
        "Alerts" => rows(vec![choice_item(
            page::ALERT_MARK_ITEM,
            &shown.alert_mark,
            &page::ALERT_MARKS,
            Message::AlertMark,
        )]),
        page::DEFAULTS => rows(vec![restore_row(&shown.restore)]),
        _ => Vec::new(),
    }
}

/// The room between the texts of the row of `Defaults` and its button,
/// and between `Cancel` and `Restore`; then between the title of the row
/// and the line under it, and between the question and its buttons.
pub(super) const RESTORE_GAP: f32 = SPACE_XXS;
pub(super) const RESTORE_LINE_GAP: f32 = SPACE_XXXS;
pub(super) const RESTORE_QUESTION_GAP: f32 = SPACE_XS;
/// The size of the texts of the row of `Defaults`, and of the line under
/// its title.
const RESTORE_TEXT: u16 = 14;
const RESTORE_SUB_SIZE: u16 = 12;

/// The one row of `Defaults` in its state: the title and its line beside
/// `Restore…`; the question over `Cancel` and `Restore` at the right; or
/// the line that says the defaults are back.
fn restore_row(shown: &page::RestoreRow) -> Element<'static, Message> {
    let card_text = |text: &'static str| {
        widget::text(text)
            .size(RESTORE_TEXT)
            .class(theme::Text::Custom(|theme| text::Style {
                color: Some(on_card(theme)),
                ..Default::default()
            }))
    };
    match shown.state {
        page::Restore::Row => {
            let lines = widget::column::with_capacity(2)
                .push(card_text(page::RESTORE_TITLE))
                .push(
                    widget::text(page::RESTORE_SUBTITLE)
                        .size(RESTORE_SUB_SIZE)
                        .class(theme::Text::Custom(card_muted_text)),
                )
                .spacing(RESTORE_LINE_GAP)
                .width(Length::Fill);
            widget::row::with_capacity(2)
                .push(lines)
                .push(
                    buttons::RESTORE_ASK
                        .text_button(page::RESTORE_ASK)
                        .on_press(Message::RestoreAsked),
                )
                .spacing(RESTORE_GAP)
                .align_y(Alignment::Center)
                .into()
        }
        page::Restore::Question => {
            let answers = widget::row::with_capacity(3)
                .push(widget::space::horizontal().width(Length::Fill))
                .push(
                    buttons::CANCEL
                        .text_button(page::CANCEL)
                        .on_press(Message::RestoreCancelled),
                )
                .push(
                    buttons::RESTORE
                        .text_button(page::RESTORE)
                        .on_press(Message::Restore),
                )
                .spacing(RESTORE_GAP);
            widget::column::with_capacity(2)
                .push(card_text(page::RESTORE_QUESTION).width(Length::Fill))
                .push(answers)
                .spacing(RESTORE_QUESTION_GAP)
                .into()
        }
        page::Restore::Done => card_text(page::RESTORED).into(),
    }
}

/// A card of rows, each padded by `padding` (top and bottom, then the
/// sides), with a divider between two rows.
pub(super) fn list_card(
    rows: Vec<Element<'static, Message>>,
    padding: [f32; 2],
) -> Element<'static, Message> {
    padded_card(
        rows.into_iter()
            .map(|row| (row, Padding::from(padding)))
            .collect(),
    )
}

/// A card of rows, each with its own padding, with a divider between two
/// rows.
pub(super) fn padded_card(
    rows: Vec<(Element<'static, Message>, Padding)>,
) -> Element<'static, Message> {
    let mut column = widget::column::with_capacity(2 * rows.len());
    for (index, (row, padding)) in rows.into_iter().enumerate() {
        if index > 0 {
            column = column.push(
                widget::container(widget::space::vertical().height(Length::Fixed(1.0)))
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .class(theme::Container::custom(card_divider_style)),
            );
        }
        column = column.push(widget::container(row).padding(padding).width(Length::Fill));
    }
    widget::container(column)
        .width(Length::Fill)
        .class(theme::Container::custom(group_style))
        .into()
}

/// The style of a group's card: libcosmic's primary container of the
/// theme, as the cards of the forecast page, with a larger radius.
fn group_style(theme: &cosmic::Theme) -> container::Style {
    let mut style = theme::Container::primary(theme.cosmic(), theme.transparent);
    style.border = Border {
        radius: GROUP_RADIUS.into(),
        ..Default::default()
    };
    style
}

/// A small text in the muted style.
fn small_text(text: &'static str) -> Element<'static, Message> {
    widget::text(text)
        .size(SMALL_TEXT)
        .class(theme::Text::Custom(card_muted_text))
        .into()
}

/// The rows of My places, or the one line of an empty list.
fn place_rows(shown: &SettingsView) -> Vec<Element<'static, Message>> {
    if let Some(note) = shown.places_note {
        return vec![
            widget::text::body(note)
                .class(theme::Text::Custom(card_muted_text))
                .into(),
        ];
    }
    shown
        .places
        .iter()
        .enumerate()
        .map(|(index, row)| place_row(index, row))
        .collect()
}

/// One row of My places: the round mark, the title over its second line,
/// and the delete button. A press on the row makes its place current.
///
/// The title sets the card's text colour itself: the row is a button of
/// libcosmic's transparent style, which hands the texts inside it a colour
/// with no opacity, so a title that took the button's colour would not
/// show at all.
fn place_row(index: usize, row: &Row) -> Element<'static, Message> {
    let lines = widget::column::with_capacity(2)
        .push(
            widget::text::body(row.title.clone())
                .font(cosmic::font::semibold())
                .class(theme::Text::Custom(|theme| text::Style {
                    color: Some(on_card(theme)),
                    ..Default::default()
                })),
        )
        .push(
            widget::text(row.subtitle.clone())
                .size(PLACE_SUB_SIZE)
                .class(theme::Text::Custom(card_muted_text)),
        )
        .width(Length::Fill);
    let delete = widget::button::custom(
        widget::container(glyph(glyphs::DELETE, DELETE_GLYPH, card_muted))
            .center_x(Length::Fixed(DELETE_BUTTON))
            .center_y(Length::Fixed(DELETE_BUTTON)),
    )
    .padding(0)
    .class(buttons::DELETE_PLACE.style())
    .on_press(Message::RemovePlace(index));
    let content = widget::row::with_capacity(3)
        .push(mark(row.current))
        .push(lines)
        .push(delete)
        .spacing(PLACE_GAP)
        .align_y(Alignment::Center);
    widget::button::custom(content)
        .padding(0)
        .width(Length::Fill)
        .class(theme::Button::Transparent)
        .on_press(Message::ChoosePlace(index))
        .into()
}

/// The round mark of a row: a ring in the muted style, or for the current
/// place a dot in the accent colour inside a ring of the card's colour.
fn mark(current: bool) -> Element<'static, Message> {
    let inner = MARK - 2.0 * (MARK_RING + 2.0);
    let dot = widget::container(widget::space::vertical().height(Length::Fixed(inner)))
        .width(Length::Fixed(inner))
        .height(Length::Fixed(inner))
        .class(theme::Container::custom(move |theme| container::Style {
            background: current.then(|| Background::Color(theme.cosmic().accent_color().into())),
            border: Border {
                radius: (inner / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }));
    widget::container(dot)
        .center_x(Length::Fixed(MARK))
        .center_y(Length::Fixed(MARK))
        .class(theme::Container::custom(move |theme| container::Style {
            border: Border {
                color: if current {
                    theme.cosmic().accent_color().into()
                } else {
                    card_muted(theme)
                },
                width: MARK_RING,
                radius: (MARK / 2.0).into(),
            },
            ..Default::default()
        }))
        .into()
}

/// The group `Add a place`: the search with its message or its results
/// and the attribution, then the coordinates with their message.
pub(super) fn add_place(shown: &SettingsView) -> Element<'static, Message> {
    let padded = |part: Element<'static, Message>, padding: Padding| {
        widget::container(part).padding(padding).width(Length::Fill)
    };
    let mut column = widget::column::with_capacity(6);
    let search = widget::row::with_capacity(2)
        .push(
            widget::text_input(page::SEARCH_PLACEHOLDER, shown.search_field.clone())
                .leading_icon(glyph(glyphs::SEARCH, FIELD_GLYPH, card_muted))
                .style(field_style())
                .on_input(Message::SearchInput)
                .on_submit(|_| Message::Search)
                .width(Length::Fill),
        )
        .push(
            buttons::SEARCH
                .text_button(page::SEARCH)
                .font_size(BUTTON_TEXT)
                .font_weight(BUTTON_WEIGHT)
                .on_press(Message::Search),
        )
        .spacing(FIELD_GAP)
        .align_y(Alignment::Center);
    column = column.push(padded(search.into(), FIELD_ROW_PADDING.into()));
    if let Some(message) = &shown.search_message {
        column = column.push(padded(
            widget::text::body(message.clone()).into(),
            MESSAGE_PADDING.into(),
        ));
    }
    if !shown.results.is_empty() {
        let mut results = widget::column::with_capacity(shown.results.len());
        for (index, (label, place)) in shown.results.iter().enumerate() {
            results = results.push(result_button(index, label, place));
        }
        column = column.push(padded(results.into(), RESULTS_PADDING.into()));
    }
    column = column.push(padded(
        small_text(shown.attribution),
        MESSAGE_PADDING.into(),
    ));
    let coordinates = widget::row::with_capacity(2)
        .push(
            widget::text_input(
                page::COORDINATES_PLACEHOLDER,
                shown.coordinates_field.clone(),
            )
            .style(field_style())
            .on_input(Message::CoordinatesInput)
            .on_submit(|_| Message::AddCoordinates)
            .width(Length::Fill),
        )
        .push(
            buttons::ADD
                .text_button(page::ADD)
                .font_size(BUTTON_TEXT)
                .font_weight(BUTTON_WEIGHT)
                .on_press(Message::AddCoordinates),
        )
        .spacing(FIELD_GAP)
        .align_y(Alignment::Center);
    column = column.push(padded(coordinates.into(), FIELD_ROW_PADDING.into()));
    if let Some(message) = shown.coordinates_message {
        column = column.push(padded(
            widget::text::body(message).into(),
            MESSAGE_PADDING.into(),
        ));
    }
    column.into()
}

/// The look of the search and the coordinates field: rounded fully, in
/// the component colour of the card they sit on, with no border until the
/// field has the keyboard and then a thin one in the accent colour. The
/// toolkit's own field has a small radius, a pale background and a border
/// that is always there, which reads as a different control from the
/// rest of the page.
fn field_style() -> theme::TextInput {
    theme::TextInput::Custom {
        active: Box::new(|theme| field_appearance(theme, false)),
        error: Box::new(|theme| field_appearance(theme, false)),
        hovered: Box::new(|theme| field_appearance(theme, false)),
        focused: Box::new(|theme| field_appearance(theme, true)),
        disabled: Box::new(|theme| field_appearance(theme, false)),
    }
}

/// The look of a field, with the keyboard or without. The colours of the
/// text, the placeholder and the selection stay the toolkit's.
pub(super) fn field_appearance(theme: &cosmic::Theme, focused: bool) -> text_input::Appearance {
    let plain = <cosmic::Theme as text_input::StyleSheet>::active(theme, &Default::default());
    let colours = theme.cosmic();
    text_input::Appearance {
        background: Background::Color(colours.primary(theme.transparent).component.base.into()),
        border_radius: colours.corner_radii.radius_xl.into(),
        border_offset: None,
        border_width: if focused { FIELD_BORDER } else { 0.0 },
        border_color: if focused {
            colours.accent_color().into()
        } else {
            Color::TRANSPARENT
        },
        ..plain
    }
}

/// A result of the search: a row of the whole width with the glyph
/// `list-add`, its label in bold and its coordinates, which adds the place
/// when pressed. The glyph takes the colour of the result's text, which is
/// the card's.
pub(super) fn result_button(index: usize, label: &str, place: &str) -> Element<'static, Message> {
    let content = widget::row::with_capacity(3)
        .push(glyph(glyphs::LIST_ADD, BACK_GLYPH, on_card))
        .push(widget::text::body(label.to_owned()).font(cosmic::font::bold()))
        .push(
            widget::text::body(place.replacen(',', ", ", 1))
                .class(theme::Text::Custom(card_muted_text)),
        )
        .spacing(RESULT_GAP)
        .align_y(Alignment::Center);
    widget::button::custom(content)
        .padding(RESULT_PADDING)
        .width(Length::Fill)
        .class(theme::Button::Custom {
            active: Box::new(|_, theme| result_style(theme, false)),
            disabled: Box::new(|theme| result_style(theme, false)),
            hovered: Box::new(|_, theme| result_style(theme, true)),
            pressed: Box::new(|_, theme| result_style(theme, true)),
        })
        .on_press(Message::Choose(index))
        .into()
}

/// The style of a result: the soft accent colour under the pointer, and
/// the text in the colour of the card's texts.
fn result_style(theme: &cosmic::Theme, hovered: bool) -> widget::button::Style {
    let colours = theme.cosmic();
    let text: Color = colours.primary(theme.transparent).on.into();
    let alpha = if colours.is_dark {
        RESULT_HOVER_DARK
    } else {
        RESULT_HOVER_LIGHT
    };
    widget::button::Style {
        background: hovered.then(|| {
            let accent: Color = colours.accent_color().into();
            Background::Color(Color { a: alpha, ..accent })
        }),
        border_radius: RESULT_RADIUS.into(),
        text_color: Some(text),
        icon_color: Some(text),
        ..widget::button::Style::new()
    }
}

/// One setting as a labelled drop-down list, whose entry at an index sends
/// the message of the value at the same index.
fn choice_item<T: Copy + Send + Sync + 'static>(
    label: &'static str,
    choice: &page::Choice,
    values: &'static [T],
    message: fn(T) -> Message,
) -> Element<'static, Message> {
    let list = widget::dropdown(choice.entries.clone(), Some(choice.shown), move |index| {
        message(values[index])
    });
    widget::settings::item(label, list).into()
}

/// The item `Refresh every`: the list of refresh intervals, with the one
/// in use chosen.
fn refresh_item(shown: &SettingsView) -> Element<'static, Message> {
    let minutes = shown.refresh_choices.clone();
    let texts: Vec<String> = minutes.iter().map(|m| page::minutes_text(*m)).collect();
    let chosen = minutes.iter().position(|m| *m == shown.refresh_shown);
    let list = widget::dropdown(texts, chosen, move |index| {
        Message::RefreshMinutes(minutes[index])
    });
    widget::settings::item(page::REFRESH_EVERY, list).into()
}
