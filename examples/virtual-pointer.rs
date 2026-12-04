//! A helper for the headless sway check: it gives the compositor's seat a
//! pointer and keeps it until it is stopped.
//!
//! A headless sway started with no input devices offers a seat with no
//! pointer, so sway's seat cursor commands have nothing to move and no client
//! ever sees a pointer event. While this program runs, it holds one
//! virtual pointer of the wlr virtual pointer protocol on that seat, and the
//! seat's cursor commands then move it and press its buttons over the
//! applet's window, as a mouse would.
//!
//! It reaches the compositor through `WAYLAND_DISPLAY` and prints one line to
//! standard error once the pointer exists, so that the check knows when it
//! can start to move it.

use cosmic::cctk::sctk::reexports::protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};
use cosmic::cctk::wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{wl_registry, wl_seat},
};

/// The globals that the compositor announces and this program needs.
#[derive(Default)]
struct Globals {
    manager: Option<ZwlrVirtualPointerManagerV1>,
    seat: Option<wl_seat::WlSeat>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Globals {
    fn event(
        globals: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
        {
            match interface.as_str() {
                "zwlr_virtual_pointer_manager_v1" => {
                    globals.manager = Some(registry.bind(name, 1, queue, ()));
                }
                "wl_seat" => globals.seat = Some(registry.bind(name, 1, queue, ())),
                _ => {}
            }
        }
    }
}

// None of these objects sends an event that this program needs.
cosmic::cctk::wayland_client::delegate_noop!(Globals: ignore ZwlrVirtualPointerManagerV1);
cosmic::cctk::wayland_client::delegate_noop!(Globals: ignore ZwlrVirtualPointerV1);
cosmic::cctk::wayland_client::delegate_noop!(Globals: ignore wl_seat::WlSeat);

fn main() {
    let connection = Connection::connect_to_env().expect("cannot reach the compositor");
    let mut events = connection.new_event_queue();
    let queue = events.handle();
    connection.display().get_registry(&queue, ());
    let mut globals = Globals::default();
    events
        .roundtrip(&mut globals)
        .expect("the compositor did not answer");
    let manager = globals
        .manager
        .as_ref()
        .expect("the compositor offers no virtual pointer");
    let _pointer = manager.create_virtual_pointer(globals.seat.as_ref(), &queue, ());
    events
        .roundtrip(&mut globals)
        .expect("the compositor did not answer");
    eprintln!("virtual pointer ready");
    // The pointer lasts as long as the connection, so the program keeps
    // reading until the compositor goes away or the check stops it.
    loop {
        if events.blocking_dispatch(&mut globals).is_err() {
            break;
        }
    }
}
