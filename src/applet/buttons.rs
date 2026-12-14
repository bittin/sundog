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
/// A column of the hours strip, which selects its hour. It has no fill at
/// rest, so the strip looks as it did before its columns took a press.
pub(super) const HOUR: Class = Class::Text;

/// Wraps `content` so that Space pressed on a focused button inside it
/// presses that button, as Enter does.
///
/// libcosmic's buttons take Enter alone, while a keyboard user also
/// expects Space to press a button. The wrapper hands its content Enter in
/// place of each Space, so only a button that has the focus acts on it,
/// with the same press as for Enter.
pub(super) fn space_presses<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(SpacePresses {
        content: content.into(),
    })
}

struct SpacePresses<'a, Message> {
    content: Element<'a, Message>,
}

mod space_presses {
    use super::SpacePresses;
    use cosmic::iced::core::keyboard::{self, key::Named};
    use cosmic::iced::core::widget::{Operation, Tree};
    use cosmic::iced::core::{
        Clipboard, Event, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout, mouse,
        overlay, renderer,
    };

    /// Enter in place of `event` when it is Space pressed, else none, and
    /// the event goes on as it is. Space comes as the character of a space
    /// rather than as a named key.
    pub(super) fn as_enter(event: &Event) -> Option<Event> {
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                location,
                modifiers,
                repeat,
                ..
            }) if key.as_ref() == keyboard::Key::Character(" ") => {
                Some(Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(Named::Enter),
                    modified_key: keyboard::Key::Named(Named::Enter),
                    physical_key: *physical_key,
                    location: *location,
                    modifiers: *modifiers,
                    text: None,
                    repeat: *repeat,
                }))
            }
            _ => None,
        }
    }

    impl<'a, Message: 'a> Widget<Message, cosmic::Theme, cosmic::Renderer>
        for SpacePresses<'a, Message>
    {
        fn size(&self) -> Size<Length> {
            self.content.as_widget().size()
        }

        fn size_hint(&self) -> Size<Length> {
            self.content.as_widget().size_hint()
        }

        fn layout(
            &mut self,
            tree: &mut Tree,
            renderer: &cosmic::Renderer,
            limits: &layout::Limits,
        ) -> layout::Node {
            self.content
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, limits)
        }

        fn draw(
            &self,
            tree: &Tree,
            renderer: &mut cosmic::Renderer,
            theme: &cosmic::Theme,
            style: &renderer::Style,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            viewport: &Rectangle,
        ) {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        }

        fn children(&self) -> Vec<Tree> {
            vec![Tree::new(&self.content)]
        }

        fn diff(&mut self, tree: &mut Tree) {
            tree.diff_children(std::slice::from_mut(&mut self.content));
        }

        fn operate(
            &mut self,
            tree: &mut Tree,
            layout: Layout<'_>,
            renderer: &cosmic::Renderer,
            operation: &mut dyn Operation,
        ) {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        }

        // The button's accessibility node, with its name, goes on as it
        // is; the toolkit's default would give an empty tree and hide the
        // button from a screen reader.
        fn a11y_nodes(
            &self,
            layout: Layout<'_>,
            state: &Tree,
            cursor: mouse::Cursor,
        ) -> iced_accessibility::A11yTree {
            self.content
                .as_widget()
                .a11y_nodes(layout, &state.children[0], cursor)
        }

        fn update(
            &mut self,
            tree: &mut Tree,
            event: &Event,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            renderer: &cosmic::Renderer,
            clipboard: &mut dyn Clipboard,
            shell: &mut Shell<'_, Message>,
            viewport: &Rectangle,
        ) {
            let enter = as_enter(event);
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                enter.as_ref().unwrap_or(event),
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        fn mouse_interaction(
            &self,
            tree: &Tree,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            viewport: &Rectangle,
            renderer: &cosmic::Renderer,
        ) -> mouse::Interaction {
            self.content.as_widget().mouse_interaction(
                &tree.children[0],
                layout,
                cursor,
                viewport,
                renderer,
            )
        }

        fn overlay<'b>(
            &'b mut self,
            tree: &'b mut Tree,
            layout: Layout<'b>,
            renderer: &cosmic::Renderer,
            viewport: &Rectangle,
            translation: Vector,
        ) -> Option<overlay::Element<'b, Message, cosmic::Theme, cosmic::Renderer>> {
            self.content.as_widget_mut().overlay(
                &mut tree.children[0],
                layout,
                renderer,
                viewport,
                translation,
            )
        }
    }
}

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
