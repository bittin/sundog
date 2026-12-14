//! Tests of the panel button's tooltip against the popup: the tooltip's
//! widget waits a short delay before it shows, and a press in that time
//! opens the popup, which the tooltip must not cover.

use super::tests::{button, denver_applet};
use super::*;
use cosmic::Application;
use cosmic::surface::Action as SurfaceAction;
use std::sync::Arc;

/// An action that opens the tooltip's surface, as the widget hands it to
/// the applet once its delay ends.
fn create() -> SurfaceAction<Message> {
    cosmic::surface::action::app_popup::<Sundog>(
        |_| cosmic::surface::action::LiveSettings::default(),
        |_| {
            applet_window::tooltip_settings(
                crate::panel::Anchor::Bottom,
                window::Id::RESERVED,
                *TOOLTIP_WINDOW,
                button(),
            )
        },
        None,
    )
}

/// An action that closes the tooltip's surface, as the widget hands it
/// when the pointer leaves the button.
fn destroy() -> SurfaceAction<Message> {
    cosmic::surface::action::destroy_popup(*TOOLTIP_WINDOW)
}

/// The widget's delay, with no wait: a task that gives the action that
/// opens the tooltip at once.
fn delay() -> SurfaceAction<Message> {
    let open = create();
    SurfaceAction::Task(Arc::new(move || cosmic::iced::Task::done(open.clone())))
}

/// What `task` gives when it runs, as the toolkit would run it after an
/// update: the messages for the applet, and the surface actions that the
/// toolkit carries out itself.
fn outputs(task: Task<Message>) -> (Vec<Message>, Vec<SurfaceAction<Message>>) {
    use cosmic::iced::futures::StreamExt;

    let Some(stream) = cosmic::iced::runtime::task::into_stream(task) else {
        return (Vec::new(), Vec::new());
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let actions: Vec<_> = runtime.block_on(stream.collect());
    let mut messages = Vec::new();
    let mut surfaces = Vec::new();
    for action in actions {
        match action {
            cosmic::iced::runtime::Action::Output(cosmic::Action::App(message)) => {
                messages.push(message);
            }
            cosmic::iced::runtime::Action::Output(cosmic::Action::Surface(action)) => {
                surfaces.push(action);
            }
            _ => {}
        }
    }
    (messages, surfaces)
}

// With the popup closed, the tooltip's actions all pass: its delay, the
// create that ends the delay, and the destroy when the pointer leaves.
// With the popup open only the destroy passes, so that no tooltip opens
// over the popup.
#[test]
fn only_the_close_of_the_tooltip_passes_while_the_popup_is_open() {
    for (action, name) in [
        (delay(), "delay"),
        (create(), "create"),
        (destroy(), "destroy"),
    ] {
        assert!(tooltip_action_passes(false, &action), "{name}, closed");
        let passes = tooltip_action_passes(true, &action);
        assert_eq!(passes, name == "destroy", "{name}, open");
    }
}

// The pointer rests on the button, and the tooltip's delay starts while
// the popup is closed. The applet runs the delay itself, so that the
// create it ends with comes back as a message. With no press in that
// time, that message opens the tooltip. With a press before the delay
// ends, the popup is open when the create comes back, and it is dropped.
#[test]
fn a_tooltip_whose_delay_ends_after_a_press_does_not_open() {
    for pressed in [false, true] {
        let (mut applet, _) = denver_applet();
        let (back, _) = outputs(applet.update(Message::Surface(delay())));
        assert_eq!(
            back.len(),
            1,
            "pressed {pressed}: the delay gives no message"
        );
        if pressed {
            let _ = applet.update(Message::Pressed(button()));
            assert!(applet.popup.opening().is_some());
        }
        let message = back.into_iter().next().unwrap();
        assert!(matches!(message, Message::Surface(_)));
        let (_, surfaces) = outputs(applet.update(message));
        let opens = surfaces
            .iter()
            .filter(|a| matches!(a, SurfaceAction::AppPopup(..)))
            .count();
        assert_eq!(opens, usize::from(!pressed), "pressed {pressed}");
    }
}
