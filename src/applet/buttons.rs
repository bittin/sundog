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

use cosmic::{Element, theme, widget};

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
    /// A button with no fill that reads as a link: its label and glyph in
    /// the theme's accent colour.
    Link,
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
            Class::Link => theme::Button::Link,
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
/// `Back to now`, at the right end of the hours card's heading line while
/// a day of the row is pressed. It keeps the accent text of a heading
/// line with no fill, and libcosmic draws its hover, pressed and focus
/// states.
pub(super) const BACK_TO_NOW: Class = Class::Link;

/// The glyph `bytes` at `size` inside a button: the menu's `gear` and
/// `info` and the `go-previous` of `Back to now` are all made here.
///
/// It is a symbolic icon, whose strokes take the colour that the button's
/// class gives its icons, and it gets no colour and no style of its own,
/// so that it follows its label in every theme and in every state of the
/// button. A glyph with a colour of its own would keep that colour under
/// the pointer and in a theme the colour was not chosen for.
pub(super) fn glyph<'a, Message: 'a>(bytes: &'static [u8], size: u16) -> Element<'a, Message> {
    widget::icon(super::forecast::glyph_handle(bytes))
        .size(size)
        .into()
}
