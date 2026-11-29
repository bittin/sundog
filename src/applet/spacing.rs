//! The spacing scale of the popup, its three pages and the alert cards.
//!
//! Every padding, gap and margin of the popup is one of these five steps,
//! so that the pages share one rhythm and no row is tighter than another.
//! They are the values of libcosmic's spacing tokens `space_xxxs` to
//! `space_m` in its default `Standard` density, written here as fixed
//! values instead of read from the theme: with the `Spacious` density the
//! forecast page would grow past the popup's largest height, and with
//! `Compact` the columns of the days would crowd each other again.
//!
//! Each view names the step it uses for each place in a constant of its
//! own, built from these, so that a test can read every value without
//! drawing a page and a change of one step reaches every place that
//! uses it.

/// Between a line and the line it belongs to: a label and its value, a
/// glyph and its text.
pub(super) const SPACE_XXXS: f32 = 4.0;
/// Between the items of one group: tiles, columns, a title and its button.
pub(super) const SPACE_XXS: f32 = 8.0;
/// Between the groups inside a card, and between two cards.
pub(super) const SPACE_XS: f32 = 12.0;
/// The padding of the page and of a card, and the sides of a row.
pub(super) const SPACE_S: f32 = 16.0;
/// Above the title of a group on the settings page, so that each group
/// reads as its own block.
pub(super) const SPACE_M: f32 = 24.0;
