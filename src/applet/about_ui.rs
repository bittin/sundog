//! The About page as it is drawn: the top row with the way back, the alert
//! block when it is shown, the title, version and summary, then the cards
//! of facts, data sources and links, and the button that copies the
//! details. Everything it shows comes from the About state; the page has
//! no app icon.

use cosmic::iced::widget::text::Span;
use cosmic::iced::widget::{container, rich_text, span};
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget;
use cosmic::{Element, theme};

use super::buttons;
use super::forecast::{accent, accent_text, glyph};
use super::settings_ui::{GROUP_TITLE_PADDING, list_card, page_frame};
use super::spacing::{SPACE_S, SPACE_XS, SPACE_XXXS};
use super::{Message, alerts, card_muted_text, muted_text};
use crate::about::{AboutView, SourceRow};
use crate::icons::glyphs;
use crate::popup::{self, AlertsView};

/// The size of the version line and of the summary.
const ABOUT_TEXT: u16 = 14;
/// The room around the title, the version line and the summary: 12 px
/// above the title, which adds to the room under the top row's divider,
/// and 16 px under the summary, where the card of facts starts. The parts
/// of the body have no room of their own between them, so each part
/// carries the room it needs above it.
pub(super) const HEADING_PADDING: [f32; 4] = [SPACE_XS, 0.0, SPACE_S, 0.0];
/// Between the title, the version line and the summary.
pub(super) const HEADING_GAP: f32 = SPACE_XXXS;
/// The padding of a row of a card, top and bottom, then the sides.
pub(super) const ROW_PADDING: [f32; 2] = [SPACE_XS, SPACE_S];
/// The least room between a label and its value, so that a long value
/// never runs into its label.
pub(super) const LABEL_GAP: f32 = SPACE_S;
/// The size of a label at the left of a row.
const LABEL_SIZE: u16 = 13;
/// The sizes of the state line and of the credit line of a data source.
const STATE_SIZE: u16 = 12;
const CREDIT_SIZE: u16 = 11;
/// Between the name, the state and the credit line of a data source.
pub(super) const SOURCE_LINE_GAP: f32 = SPACE_XXXS;
/// The dot before the state of a source that works, and the room after it.
const DOT: f32 = 8.0;
pub(super) const DOT_GAP: f32 = SPACE_XXXS;
/// The size of the glyphs at the end of a link and in the copy button.
const LINK_GLYPH: u16 = 14;
/// The size of a card's title. The title has the room of a group title of
/// the settings page, so that both pages set their cards apart alike.
const CARD_TITLE_SIZE: u16 = 13;
pub(super) const CARD_TITLE_PADDING: [f32; 4] = GROUP_TITLE_PADDING;
/// The room above the copy button, under the last card.
pub(super) const COPY_ABOVE: f32 = SPACE_S;
/// The room inside the copy button, top and bottom, then the sides: as
/// tall as the rows of the cards above it. Then the room between its
/// glyph and its text.
pub(super) const COPY_PADDING: [f32; 2] = [SPACE_XS, SPACE_XS];
pub(super) const COPY_GAP: f32 = SPACE_XXXS;

/// A part of the body of the About page, from top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AboutPart {
    /// The alert block of the open popup.
    Alerts,
    /// The title, the version and the summary, centred.
    Heading,
    Facts,
    Sources,
    Links,
    Copy,
}

/// The parts of the body: the alert block first when it is shown, so that
/// a warning never needs the way back to be read, then the page's own
/// content.
pub(super) fn about_parts(alerts_shown: bool) -> Vec<AboutPart> {
    let mut parts = Vec::with_capacity(6);
    if alerts_shown {
        parts.push(AboutPart::Alerts);
    }
    parts.extend([
        AboutPart::Heading,
        AboutPart::Facts,
        AboutPart::Sources,
        AboutPart::Links,
        AboutPart::Copy,
    ]);
    parts
}

/// The About page of `shown`, with the alert block of the open popup.
pub(super) fn about_page(shown: AboutView, alerts: &AlertsView) -> Element<'static, Message> {
    page_frame(popup::ABOUT_TITLE, about_body(shown, alerts))
}

/// The body of the About page, under its top row, as it scrolls.
pub(super) fn about_body(
    shown: AboutView,
    alerts: &AlertsView,
) -> widget::Column<'static, Message, cosmic::Theme> {
    let mut body = widget::column::with_capacity(8);
    for part in about_parts(alerts.shown) {
        body = match part {
            AboutPart::Alerts => body.push(alerts::alert_block(alerts)),
            AboutPart::Heading => body.push(heading(&shown)),
            AboutPart::Facts => body.push(list_card(
                shown
                    .facts
                    .iter()
                    .map(|(label, value)| fact_row(label, value))
                    .collect(),
                ROW_PADDING,
            )),
            AboutPart::Sources => body.push(card_title("Data sources")).push(list_card(
                shown.sources.iter().map(source_row).collect(),
                ROW_PADDING,
            )),
            AboutPart::Links => body.push(card_title("Links")).push(list_card(
                shown
                    .links
                    .iter()
                    .map(|(label, address)| link_row(label, address))
                    .collect(),
                ROW_PADDING,
            )),
            AboutPart::Copy => {
                body.push(widget::container(copy_button()).padding([COPY_ABOVE, 0.0, 0.0, 0.0]))
            }
        };
    }
    body
}

/// The title, then the version line and the summary under it, all centred.
fn heading(shown: &AboutView) -> Element<'static, Message> {
    widget::container(
        widget::column::with_capacity(3)
            .push(widget::text::title2(shown.title))
            .push(widget::text::body(shown.version.clone()).size(ABOUT_TEXT))
            .push(
                widget::text::body(shown.summary)
                    .size(ABOUT_TEXT)
                    .class(theme::Text::Custom(muted_text)),
            )
            .spacing(HEADING_GAP)
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .padding(HEADING_PADDING)
    .width(Length::Fill)
    .into()
}

/// The title over a card, as the groups of the settings page have.
fn card_title(title: &'static str) -> Element<'static, Message> {
    widget::container(
        widget::text(title)
            .size(CARD_TITLE_SIZE)
            .font(cosmic::font::bold()),
    )
    .padding(CARD_TITLE_PADDING)
    .into()
}

/// A label at the left of a row, in the muted style of a card.
fn label(text: &'static str) -> widget::Text<'static, cosmic::Theme> {
    widget::text(text)
        .size(LABEL_SIZE)
        .class(theme::Text::Custom(card_muted_text))
}

/// A row of facts: the label at the left, the value at the right. The
/// value takes the rest of the row and keeps to its right end, so the gap
/// between the two is the least room between them.
fn fact_row(name: &'static str, value: &str) -> Element<'static, Message> {
    widget::row::with_capacity(2)
        .push(label(name))
        .push(
            widget::container(widget::text::body(value.to_owned()))
                .width(Length::Fill)
                .align_x(Alignment::End),
        )
        .spacing(LABEL_GAP)
        .align_y(Alignment::Center)
        .into()
}

/// A row of a data source: its title at the left, and at the right its
/// name, what it is doing, and its credit line.
fn source_row(source: &SourceRow) -> Element<'static, Message> {
    let state = widget::text(source.state.clone()).size(STATE_SIZE);
    let state: Element<'static, Message> = if source.ok {
        widget::row::with_capacity(2)
            .push(
                widget::container(widget::space::horizontal().width(Length::Fixed(DOT)))
                    .width(Length::Fixed(DOT))
                    .height(Length::Fixed(DOT))
                    .class(theme::Container::custom(dot_style)),
            )
            .push(state)
            .spacing(DOT_GAP)
            .align_y(Alignment::Center)
            .into()
    } else {
        state.into()
    };
    let right = widget::column::with_capacity(3)
        .push(widget::text::body(source.name.clone()).font(cosmic::font::semibold()))
        .push(state)
        .push(credit(source))
        .spacing(SOURCE_LINE_GAP)
        .width(Length::Fill)
        .align_x(Alignment::End);
    widget::row::with_capacity(2)
        .push(label(source.title))
        .push(right)
        .spacing(LABEL_GAP)
        .align_y(Alignment::Start)
        .into()
}

/// The credit line of a data source, as one paragraph that wraps in the
/// width of the row. The parts of it that are links are drawn in the
/// accent colour and underlined, inside the line, and a press on one opens
/// its address as the links of the card `Links` do. The rest of the line
/// is in the muted style of a card.
pub(super) fn credit(source: &SourceRow) -> Element<'static, Message> {
    rich_text(credit_spans(source, accent(&cosmic::theme::active())))
        .size(CREDIT_SIZE)
        .class(theme::Text::Custom(card_muted_text))
        .on_link_click(|address: &'static str| Message::OpenLink(address.to_owned()))
        .into()
}

/// The parts of a source's credit line as the paragraph draws them: a
/// link in `accent` and underlined, with its address, and the rest plain,
/// so that it takes the muted colour of the paragraph.
pub(super) fn credit_spans(source: &SourceRow, accent: Color) -> Vec<CreditSpan> {
    credit_parts(source.attribution, &source.links)
        .into_iter()
        .map(|(text, address)| match address {
            Some(address) => span(text).link(address).color(accent).underline(true),
            None => span(text),
        })
        .collect()
}

/// A part of a credit line, whose link is the address it opens.
pub(super) type CreditSpan = Span<'static, &'static str, cosmic::font::Font>;

/// The credit line `attribution` cut into its parts, in order, each with
/// the address it opens when it is one of `links`. Each link is looked for
/// after the one before it, so the parts never overlap; a link whose text
/// is not in the line is left out rather than drawn twice.
pub(super) fn credit_parts(
    attribution: &'static str,
    links: &[(&'static str, &'static str)],
) -> Vec<(&'static str, Option<&'static str>)> {
    let mut parts = Vec::with_capacity(2 * links.len() + 1);
    let mut rest = attribution;
    for (text, address) in links {
        let Some(start) = rest.find(text) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let (before, from_link) = rest.split_at(start);
        if !before.is_empty() {
            parts.push((before, None));
        }
        parts.push((&from_link[..text.len()], Some(*address)));
        rest = &from_link[text.len()..];
    }
    if !rest.is_empty() {
        parts.push((rest, None));
    }
    parts
}

/// The dot before a working source's state: a disc in the theme's
/// success colour.
fn dot_style(theme: &cosmic::Theme) -> container::Style {
    let colour: Color = theme.cosmic().success_color().into();
    container::Style {
        background: Some(Background::Color(colour)),
        border: Border {
            radius: (DOT / 2.0).into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A row of links: the label in the accent colour and the glyph of a link
/// that leaves the applet at its right end. A press anywhere on the row
/// opens `address`.
pub(super) fn link_row(name: &'static str, address: &str) -> Element<'static, Message> {
    widget::button::custom(
        widget::row::with_capacity(3)
            .push(
                widget::text(name)
                    .size(LABEL_SIZE)
                    .class(theme::Text::Custom(accent_text)),
            )
            .push(widget::space::horizontal().width(Length::Fill))
            .push(glyph(glyphs::EXTERNAL_LINK, LINK_GLYPH, accent))
            .align_y(Alignment::Center),
    )
    .class(theme::Button::Text)
    .padding(0)
    .width(Length::Fill)
    .on_press(Message::OpenLink(address.to_owned()))
    .into()
}

/// The button of the whole width that copies the details, in the accent
/// colour with its text and glyph in the colour on the accent.
pub(super) fn copy_button() -> Element<'static, Message> {
    widget::button::custom(
        widget::row::with_capacity(2)
            .push(glyph(glyphs::COPY, LINK_GLYPH, on_accent))
            .push(widget::text::body("Copy details"))
            .spacing(COPY_GAP)
            .align_y(Alignment::Center),
    )
    .class(buttons::COPY_DETAILS.style())
    .padding(COPY_PADDING)
    .width(Length::Fill)
    .on_press(Message::CopyDetails)
    .into()
}

/// The colour of content on the accent colour.
fn on_accent(theme: &cosmic::Theme) -> Color {
    theme.cosmic().on_accent_color().into()
}
