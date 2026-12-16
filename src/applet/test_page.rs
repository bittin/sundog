//! What the tests of the popup share to work on a page as the user has it:
//! a page or a part of it laid out in a room, a walk that tells what it
//! holds and where, a press on it and the other events of the mouse and
//! the keyboard, what it draws, and the way of its messages to the applet.

use super::font_tests::Face;
use super::tests::CONTENT_WIDTH;
use super::{Message, POPUP_PADDING, Sundog};
use crate::window::POPUP_MAX_HEIGHT;
use cosmic::iced::advanced::graphics::text::Text;
use cosmic::iced::core::widget::{Id, Operation, operation};
use cosmic::iced::core::{
    Background, Border, Color, Event, Font, Pixels, Point, Rectangle, Size, Vector, clipboard,
    event, mouse, renderer,
};
use cosmic::iced::keyboard::{self, key};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::{Application, Element};

/// The distance between two presses of [`TestPage::sweep`], in pixels:
/// finer than the height of a line of the smallest text of the popup, so
/// that a link of a few letters is hit at least once.
const SWEEP_STEP: f32 = 3.0;

/// The room that a part of a page, such as a card, is laid out in: the
/// width of the popup's content, with no limit on the height.
pub(super) fn card_room() -> Size {
    Size::new(CONTENT_WIDTH, 100_000.0)
}

/// A room for the whole forecast page: the popup's content at half the
/// largest height of the popup, so that the body of the Denver forecast
/// is taller than its room and scrolls.
pub(super) fn page_room() -> Size {
    Size::new(
        CONTENT_WIDTH,
        (POPUP_MAX_HEIGHT - 2.0 * POPUP_PADDING) / 2.0,
    )
}

/// The renderer of the tests that need no font of their own.
pub(super) fn renderer() -> cosmic::Renderer {
    cosmic::Renderer::new(Font::default(), Pixels(14.0))
}

/// A page of the popup, or a part of one, laid out as the popup's window
/// lays it out, with the renderer that measures and draws it.
pub(super) struct TestPage<'a> {
    pub(super) ui: UserInterface<'a, Message, cosmic::Theme, cosmic::Renderer>,
    renderer: cosmic::Renderer,
}

impl<'a> TestPage<'a> {
    /// `element` laid out in `room`, its widgets in their first state.
    pub(super) fn new(element: Element<'a, Message>, room: Size) -> Self {
        Self::on_cache(element, room, Cache::default())
    }

    /// `element` laid out in `room`, its widgets in the state that `cache`
    /// kept of the page before, such as the focus and the scroll offsets.
    pub(super) fn on_cache(element: Element<'a, Message>, room: Size, cache: Cache) -> Self {
        Self::with_renderer(element, room, cache, renderer())
    }

    /// `element` as [`TestPage::on_cache`] lays it out, but measured and
    /// drawn by `renderer`, for a test of a font other than the default.
    pub(super) fn with_renderer(
        element: Element<'a, Message>,
        room: Size,
        cache: Cache,
        mut renderer: cosmic::Renderer,
    ) -> Self {
        let ui = UserInterface::build(element, room, cache, &mut renderer);
        TestPage { ui, renderer }
    }

    /// The state of the widgets, for the page that is laid out next.
    pub(super) fn into_cache(self) -> Cache {
        self.ui.into_cache()
    }

    /// Runs a widget operation, such as a scroll or a move of the focus.
    pub(super) fn operate(&mut self, operation: &mut dyn Operation) {
        self.ui.operate(&self.renderer, operation);
    }

    /// What the page holds now, and where.
    pub(super) fn walk(&mut self) -> Walk {
        let mut walk = Walk::default();
        self.operate(&mut walk);
        walk
    }

    /// Hands `events` to the page at once, with the pointer at `cursor`.
    pub(super) fn update(&mut self, events: &[Event], cursor: mouse::Cursor) -> Answer {
        let mut messages = Vec::new();
        let (_, statuses) = self.ui.update(
            events,
            cursor,
            &mut self.renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        Answer {
            messages,
            taken: statuses.contains(&event::Status::Captured),
        }
    }

    /// A press of the left button at `point` and its release.
    pub(super) fn press(&mut self, point: Point) -> Answer {
        self.update(&press_events(point), mouse::Cursor::Available(point))
    }

    /// The messages of a press at each point of a fine grid over `part`,
    /// row by row. It finds a link that is only a part of a line of text,
    /// which a press at the middle of the line may miss.
    pub(super) fn sweep(&mut self, part: Rectangle) -> Vec<Message> {
        let mut messages = Vec::new();
        let mut y = part.y + SWEEP_STEP / 2.0;
        while y < part.y + part.height {
            let mut x = part.x + SWEEP_STEP / 2.0;
            while x < part.x + part.width {
                messages.extend(self.press(Point::new(x, y)).messages);
                x += SWEEP_STEP;
            }
            y += SWEEP_STEP;
        }
        messages
    }

    /// Turns the wheel by `delta` pixels with the pointer at `point`; a
    /// negative `delta` moves a body under the pointer down its content.
    pub(super) fn turn_wheel(&mut self, point: Point, delta: f32) {
        let wheel = [
            Event::Mouse(mouse::Event::CursorMoved { position: point }),
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Pixels { x: 0.0, y: delta },
            }),
        ];
        self.update(&wheel, mouse::Cursor::Available(point));
    }

    /// What the page draws in `theme`, with no pointer on it.
    pub(super) fn draw(&mut self, theme: &cosmic::Theme) -> Drawn {
        let style = renderer::Style {
            icon_color: Color::BLACK,
            text_color: Color::BLACK,
            scale_factor: 1.0,
        };
        let cursor = mouse::Cursor::Unavailable;
        self.ui.draw(&mut self.renderer, theme, &style, cursor);
        let mut drawn = Drawn::default();
        for layer in self.renderer.layers() {
            for (quad, background) in &layer.quads {
                if let Background::Color(colour) = background {
                    drawn.quads.push((quad.bounds, *colour, quad.border));
                }
            }
            for item in &layer.primitives {
                let moved = item.transformation();
                for primitive in item.as_slice() {
                    let bounds = primitive.visible_bounds() * moved;
                    drawn.paths.push((bounds, format!("{primitive:?}")));
                }
            }
            for text in layer.text.iter().flat_map(|item| item.as_slice()) {
                drawn.texts.extend(drawn_text(text));
            }
        }
        drawn
    }
}

/// What a page gives back for events of the mouse or the keyboard.
pub(super) struct Answer {
    /// The messages that its widgets sent.
    pub(super) messages: Vec<Message>,
    /// Whether a widget took one of the events for itself.
    pub(super) taken: bool,
}

/// What a page holds, each part in the order of the widget tree. A box is
/// where the layout puts the part, before a scroll moves it on the screen.
#[derive(Debug, Default)]
pub(super) struct Walk {
    pub(super) texts: Vec<(String, Rectangle)>,
    /// The containers, overlays among them, with the ID of each that has
    /// one.
    pub(super) containers: Vec<(Option<Id>, Rectangle)>,
    /// The widgets that can take the keyboard focus, in the order in which
    /// it moves.
    pub(super) focusables: Vec<Focusable>,
    /// The areas that scroll. An area comes after the widgets inside it,
    /// so the body of a page comes after the strip of the hours.
    pub(super) scrollables: Vec<Scrollable>,
}

/// A widget that can take the keyboard focus.
#[derive(Clone, Debug)]
pub(super) struct Focusable {
    pub(super) id: Option<Id>,
    pub(super) bounds: Rectangle,
    pub(super) focused: bool,
}

/// An area that scrolls: the box of its view, the box of its content, and
/// how far the content is scrolled.
#[derive(Clone, Debug, Default)]
pub(super) struct Scrollable {
    pub(super) id: Option<Id>,
    pub(super) view: Rectangle,
    pub(super) content: Rectangle,
    pub(super) offset: Vector,
}

impl Walk {
    /// The box of the container with the ID `id`, if the page has it.
    pub(super) fn container(&self, id: &Id) -> Option<Rectangle> {
        let mut containers = self.containers.iter();
        containers
            .rfind(|(found, _)| found.as_ref() == Some(id))
            .map(|(_, bounds)| *bounds)
    }

    /// The area with the ID `id` that scrolls, if the page has it.
    pub(super) fn scrollable(&self, id: &Id) -> Option<Scrollable> {
        let mut scrollables = self.scrollables.iter();
        scrollables
            .rfind(|area| area.id.as_ref() == Some(id))
            .cloned()
    }
}

impl Operation for Walk {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        self.containers.push((id.cloned(), bounds));
    }

    fn focusable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        state: &mut dyn operation::Focusable,
    ) {
        self.focusables.push(Focusable {
            id: id.cloned(),
            bounds,
            focused: state.is_focused(),
        });
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        self.texts.push((text.to_owned(), bounds));
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        self.scrollables.push(Scrollable {
            id: id.cloned(),
            view: bounds,
            content: content_bounds,
            offset: translation,
        });
    }
}

/// What a page draws, each part with its place on the screen.
#[derive(Debug, Default)]
pub(super) struct Drawn {
    /// The boxes filled with a plain colour: the rectangle, the colour and
    /// the border of each.
    pub(super) quads: Vec<(Rectangle, Color, Border)>,
    /// The paths that canvases fill or stroke: the rectangle around each
    /// and its debug form, which tells a fill from a stroke and holds its
    /// paint.
    pub(super) paths: Vec<(Rectangle, String)>,
    pub(super) texts: Vec<DrawnText>,
}

/// A text as the font system laid it out to draw it.
#[derive(Debug)]
pub(super) struct DrawnText {
    pub(super) words: String,
    pub(super) position: Point,
    pub(super) colour: Color,
    /// The number of lines that it takes.
    pub(super) lines: usize,
    /// The faces that draw its glyphs, once each.
    pub(super) faces: Vec<Face>,
}

/// `text` read back from the renderer, if it is a paragraph that a widget
/// still holds; every text of the popup is one.
fn drawn_text(text: &Text) -> Option<DrawnText> {
    let Text::Paragraph {
        paragraph,
        position,
        color,
        ..
    } = text
    else {
        return None;
    };
    let paragraph = paragraph.upgrade()?;
    let buffer = paragraph.buffer();
    let words: Vec<_> = buffer.lines.iter().map(|line| line.text()).collect();
    let mut drawn = DrawnText {
        words: words.join("\n"),
        position: *position,
        colour: *color,
        lines: 0,
        faces: Vec::new(),
    };
    for run in buffer.layout_runs() {
        drawn.lines += 1;
        for glyph in run.glyphs {
            let face = (glyph.font_id, glyph.font_weight);
            if !drawn.faces.contains(&face) {
                drawn.faces.push(face);
            }
        }
    }
    Some(drawn)
}

/// Each text of `element` laid out in `room`, with the rectangle that it is
/// drawn in, in the order of the widget tree.
pub(super) fn texts_at(element: Element<'_, Message>, room: Size) -> Vec<(String, Rectangle)> {
    TestPage::new(element, room).walk().texts
}

/// The texts alone, in the order of `texts_at`.
pub(super) fn words(texts: &[(String, Rectangle)]) -> Vec<&str> {
    texts.iter().map(|(text, _)| text.as_str()).collect()
}

/// The middle of the first place where `text` is drawn.
#[track_caller]
pub(super) fn middle_of(texts: &[(String, Rectangle)], text: &str) -> Point {
    let Some((_, bounds)) = texts.iter().find(|(drawn, _)| drawn == text) else {
        panic!("{text:?} is not drawn: {:?}", words(texts));
    };
    bounds.center()
}

/// The mouse events of a press of the left button at `point` and its
/// release.
pub(super) fn press_events(point: Point) -> Vec<Event> {
    vec![
        Event::Mouse(mouse::Event::CursorMoved { position: point }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]
}

/// The mouse events of a drag with the left button from `from` to `to`.
pub(super) fn drag_events(from: Point, to: Point) -> Vec<Event> {
    vec![
        Event::Mouse(mouse::Event::CursorMoved { position: from }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0),
        }),
        Event::Mouse(mouse::Event::CursorMoved { position: to }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]
}

/// The event of `pressed`, a key pressed once with no modifier held.
pub(super) fn key_event(pressed: keyboard::Key) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: pressed.clone(),
        modified_key: pressed,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::default(),
        text: None,
        repeat: false,
    })
}

/// The messages that a press at `point` sends from `element`, laid out at
/// the width of the popup's content.
pub(super) fn click(element: Element<'_, Message>, point: Point) -> Vec<Message> {
    TestPage::new(element, card_room()).press(point).messages
}

/// The messages that `events` send from `element` laid out in `room`, one
/// event at a time with the cursor where the last move left it, as the
/// event loop would hand them to `update`.
pub(super) fn send(element: Element<'_, Message>, room: Size, events: &[Event]) -> Vec<String> {
    let mut page = TestPage::new(element, room);
    let mut cursor = mouse::Cursor::Unavailable;
    let mut messages = Vec::new();
    for event in events {
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            cursor = mouse::Cursor::Available(*position);
        }
        let answer = page.update(std::slice::from_ref(event), cursor);
        messages.extend(answer.messages);
    }
    messages
        .into_iter()
        .map(|message| format!("{message:?}"))
        .collect()
}

/// Sends each of `messages` to `applet`.
pub(super) fn apply(applet: &mut Sundog, messages: &[Message]) {
    for message in messages {
        let _ = applet.update(message.clone());
    }
}

/// The widget operations that `task` asks for, such as scrolls, in the
/// order in which the task hands them out.
#[track_caller]
pub(super) fn widget_operations(
    task: cosmic::Task<cosmic::Action<Message>>,
) -> Vec<Box<dyn Operation>> {
    use cosmic::iced::futures::StreamExt;
    use cosmic::iced::runtime::Action;

    let Some(stream) = cosmic::iced::runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let actions: Vec<_> = runtime.block_on(stream.collect());
    actions
        .into_iter()
        .filter_map(|action| match action {
            Action::Widget(operation) => Some(operation),
            _ => None,
        })
        .collect()
}
