//! The libcosmic class of each button of the popup that shows a label or a
//! glyph, kept in one place.
//!
//! A class is libcosmic's named style for a button: it sets the fill, the
//! corners and the colours of the label and the icon from the theme, for
//! every state (at rest, under the pointer, pressed, with the keyboard
//! focus). The popup sets no colour of its own on these buttons, so that
//! they look like the buttons of the other COSMIC applets in every theme.
//! The views take each class from here, so a test can read the class of
//! every button without drawing a page.

use std::borrow::Cow;

use cosmic::{theme, widget};

/// The classes of libcosmic that the popup's buttons use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    /// A filled button in the theme's button colour, fully rounded.
    Standard,
    /// A filled button in the accent colour, for the action a page leads
    /// to.
    Suggested,
    /// A button with no fill at rest, for moving between pages.
    Text,
    /// A round button that holds a glyph and no text.
    Icon,
    /// A filled button in the theme's colour for an action that cannot be
    /// undone.
    Destructive,
}

impl Class {
    /// The style that libcosmic draws a button of this class with.
    pub(super) fn style(self) -> theme::Button {
        match self {
            Class::Standard => theme::Button::Standard,
            Class::Suggested => theme::Button::Suggested,
            Class::Text => theme::Button::Text,
            Class::Icon => theme::Button::Icon,
            Class::Destructive => theme::Button::Destructive,
        }
    }

    /// A button of this class that shows `label`, with libcosmic's height
    /// and padding for a text button.
    pub(super) fn text_button<'a, Message>(
        self,
        label: impl Into<Cow<'a, str>>,
    ) -> widget::button::TextButton<'a, Message> {
        widget::button::text(label).class(self.style())
    }
}

/// `Settings` and `About Sundog`, the two buttons of the menu at the foot
/// of the forecast page.
pub(super) const MENU: Class = Class::Standard;
/// `Search`, at the right of the search field of the settings page.
pub(super) const SEARCH: Class = Class::Standard;
/// `Add`, which adds the coordinates typed in the field before it.
pub(super) const ADD: Class = Class::Suggested;
/// `Copy details` at the foot of the About page.
pub(super) const COPY_DETAILS: Class = Class::Suggested;
/// `Back`, in the top row of the settings and the About page.
pub(super) const BACK: Class = Class::Text;
/// The button that removes a place from My places.
pub(super) const DELETE_PLACE: Class = Class::Icon;
/// `Restore…`, which asks whether to put every setting back to its
/// default, and `Cancel`, which drops the question.
pub(super) const RESTORE_ASK: Class = Class::Standard;
pub(super) const CANCEL: Class = Class::Standard;
/// `Restore`, which answers the question and cannot be undone.
pub(super) const RESTORE: Class = Class::Destructive;
