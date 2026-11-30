//! Virtual-input backend using `zwlr-virtual-pointer-v1` and
//! `zwlr-virtual-keyboard-v1` protocols.
//!
//! These are wlroots-specific unstable protocols that allow clients to
//! inject pointer and keyboard events directly via the Wayland protocol.
//! This is the fallback for wlroots-based compositors (Sway, Hyprland)
//! that do not expose an EIS socket.
//!
//! **Limitation:** These protocols require binding globals on the Wayland
//! display connection. The current implementation establishes a separate
//! connection specifically for virtual input, since the main connection's
//! event queue is managed by the background dispatch thread.

use std::io::Write;
use std::os::fd::AsFd;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use platynui_core::platform::{
    KeyCode, KeyState, KeyboardError, KeyboardEvent, PlatformError, PointerButton, ScrollDelta,
};
use platynui_core::types::{Point, Rect};
use platynui_xkb_util::xkb;
use platynui_xkb_util::{KeyAction, KeyCombination, KeymapLookup};
use tracing::{debug, info, warn};
use wayland_client::backend::WaylandError;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, globals::GlobalListContents};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::{self, ZwlrVirtualPointerV1};

use super::InputBackend;

/// How finely an absolute pointer position is sent: 1/256 of a logical pixel.
/// The extents stay inside `u32` for any layout up to 65535 logical pixels.
const MOTION_SCALE: f64 = 256.0;

/// The arguments of `motion_absolute` that put an unbound virtual pointer at
/// `target`: `(x, y, x_extent, y_extent)` over `layout`, the logical bounding
/// box of all outputs, over which niri, sway and the `PlatynUI` compositor map
/// such a pointer. A target outside the layout is kept at its edge.
fn absolute_motion(target: Point, layout: Rect) -> (u32, u32, u32, u32) {
    // Non-negative after `max`, and far inside `u32` for any real layout.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let scaled = |value: f64| (value * MOTION_SCALE).round().max(0.0) as u32;
    let (x_extent, y_extent) = (scaled(layout.width()), scaled(layout.height()));
    let x = scaled(target.x() - layout.x()).min(x_extent);
    let y = scaled(target.y() - layout.y()).min(y_extent);
    (x, y, x_extent, y_extent)
}

/// How long a send waits in total for the compositor to read what the
/// backend sent before.
const SEND_TIMEOUT: Duration = Duration::from_secs(1);

/// The longest single wait for the socket, so the deadline is checked often.
const SEND_POLL: Duration = Duration::from_millis(50);

/// Run `flush` until it succeeds. While it reports a full socket, `wait` is
/// called with the time left; any other error, and a socket still full after
/// `timeout`, is returned as the failure's details.
///
/// A full socket only means that the compositor has not read the earlier
/// messages yet: `wayland-client` keeps what it could not send and sends it
/// with the next flush.
fn retry_full_socket(
    mut flush: impl FnMut() -> Result<(), WaylandError>,
    mut wait: impl FnMut(Duration),
    timeout: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        match flush() {
            Ok(()) => return Ok(()),
            Err(WaylandError::Io(err)) if err.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(err.to_string()),
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("the compositor read nothing for {} ms", timeout.as_millis()));
        }
        wait(left);
    }
}

/// Wait until the socket takes data again, for at most `left` and
/// [`SEND_POLL`] at a time. Events the compositor sent meanwhile are read and
/// dropped, so that it is never held up writing to a client that does not read.
fn wait_for_socket(queue: &mut EventQueue<VirtualInputDispatch>, dispatch: &mut VirtualInputDispatch, left: Duration) {
    let _ = queue.dispatch_pending(dispatch);
    let Some(guard) = queue.prepare_read() else { return };
    let readable = {
        let fd = guard.connection_fd();
        let mut fds = [PollFd::new(&fd, PollFlags::OUT | PollFlags::IN)];
        let wait = left.min(SEND_POLL);
        let timeout = Timespec { tv_sec: 0, tv_nsec: wait.subsec_nanos().into() };
        poll(&mut fds, Some(&timeout)).is_ok_and(|_| fds[0].revents().contains(PollFlags::IN))
    };
    if readable {
        // A broken connection shows up in the next flush; nothing to report here.
        let _ = guard.read();
        let _ = queue.dispatch_pending(dispatch);
    }
}

/// Virtual-input backend using wlr protocols.
pub(crate) struct VirtualInputBackend {
    inner: Mutex<VirtualInputState>,
}

struct VirtualInputState {
    conn: Connection,
    /// Read only while a send waits for a full socket; dropping the queue
    /// invalidates the Wayland objects.
    event_queue: EventQueue<VirtualInputDispatch>,
    /// Dispatch state for `event_queue`; it must outlive the queue.
    dispatch: VirtualInputDispatch,
    virtual_pointer: Option<ZwlrVirtualPointerV1>,
    virtual_keyboard: Option<ZwpVirtualKeyboardV1>,
    keymap_lookup: Option<KeymapLookup>,
    /// Local XKB state used to track modifier state.  The
    /// `zwp_virtual_keyboard_v1` protocol requires the client to send
    /// explicit `modifiers` events — the compositor does NOT derive
    /// modifier state from key events (wlroots sets `update_state = false`).
    xkb_state: Option<SendState>,
    epoch: Instant,
    /// Shadow position — updated on every `pointer_move_to`.
    last_position: Option<Point>,
}

/// Wrapper to make `xkb::State` `Send`.
///
/// `xkb::State` wraps a `*mut xkb_state` and is `!Send` by default.
/// xkbcommon's state objects are safe to move between threads as long as
/// only one thread accesses them at a time, which is guaranteed by the
/// enclosing `Mutex<VirtualInputState>`.
struct SendState(xkb::State);

// SAFETY: xkb_state is safe to send between threads; exclusive access
// is guaranteed by the Mutex in VirtualInputBackend.
#[allow(unsafe_code)]
unsafe impl Send for SendState {}

/// Dispatch state for the virtual-input connection.
struct VirtualInputDispatch {
    pointer_manager: Option<ZwlrVirtualPointerManagerV1>,
    keyboard_manager: Option<ZwpVirtualKeyboardManagerV1>,
    seat: Option<WlSeat>,
    /// Held alive so the compositor delivers its `wl_keyboard::keymap` event
    /// during the roundtrip.  Dropped after we've read `seat_keymap`.
    seat_keyboard: Option<WlKeyboard>,
    /// XKB keymap string received from the compositor's seat keyboard.
    seat_keymap: Option<String>,
    /// Active layout group received from the compositor's seat keyboard.
    seat_group: u32,
}

impl VirtualInputState {
    /// Send the buffered requests, waiting out a full socket (see
    /// [`retry_full_socket`]).
    fn send(&mut self, operation: &'static str) -> Result<(), PlatformError> {
        let Self { conn, event_queue, dispatch, .. } = self;
        retry_full_socket(|| conn.flush(), |left| wait_for_socket(event_queue, dispatch, left), SEND_TIMEOUT)
            .map_err(|details| PlatformError::OperationFailed { operation, details: Some(details) })
    }
}

impl VirtualInputBackend {
    /// Try to connect and bind the virtual-input protocols.
    pub(crate) fn connect() -> Result<Self, PlatformError> {
        let conn = Connection::connect_to_env().map_err(|e| PlatformError::InitializationFailed {
            component: "virtual-input Wayland connection",
            details: Some(e.to_string()),
        })?;

        let (globals, mut eq) =
            wayland_client::globals::registry_queue_init::<VirtualInputDispatch>(&conn).map_err(|e| {
                PlatformError::InitializationFailed {
                    component: "virtual-input Wayland registry",
                    details: Some(e.to_string()),
                }
            })?;

        let qh = eq.handle();
        let mut dispatch = bind_globals(&globals, &qh);

        // Roundtrip to finish binding.
        eq.roundtrip(&mut dispatch).map_err(|e| PlatformError::InitializationFailed {
            component: "virtual-input Wayland roundtrip",
            details: Some(e.to_string()),
        })?;

        // Create the virtual pointer if the manager is available.
        let virtual_pointer = if let Some(ref mgr) = dispatch.pointer_manager {
            let vp = if let Some(ref seat) = dispatch.seat {
                mgr.create_virtual_pointer(Some(seat), &qh, ())
            } else {
                mgr.create_virtual_pointer(None, &qh, ())
            };
            debug!("created virtual pointer");
            Some(vp)
        } else {
            warn!("zwlr_virtual_pointer_manager_v1 not available");
            None
        };

        // Create the virtual keyboard and upload the system XKB keymap.
        let (virtual_keyboard, keymap_lookup, xkb_state) =
            if let (Some(mgr), Some(seat)) = (&dispatch.keyboard_manager, &dispatch.seat) {
                let vk = mgr.create_virtual_keyboard(seat, &qh, ());
                debug!("created virtual keyboard");

                match load_and_upload_keymap(&vk, dispatch.seat_keymap.as_deref(), dispatch.seat_group) {
                    Ok((lookup, xkb_state)) => (Some(vk), Some(lookup), Some(SendState(xkb_state))),
                    Err(e) => {
                        warn!(%e, "failed to load/upload XKB keymap, keyboard will use raw codes only");
                        (Some(vk), None, None)
                    }
                }
            } else {
                if dispatch.keyboard_manager.is_none() {
                    warn!("zwp_virtual_keyboard_manager_v1 not available");
                }
                (None, None, None)
            };

        // Flush to ensure the keymap upload reaches the compositor.
        conn.flush().map_err(|e| PlatformError::InitializationFailed {
            component: "virtual-input Wayland flush",
            details: Some(e.to_string()),
        })?;

        // Second roundtrip: ensure the compositor has processed the keymap
        // before any key events are sent.
        eq.roundtrip(&mut dispatch).map_err(|e| PlatformError::InitializationFailed {
            component: "virtual-input keymap roundtrip",
            details: Some(e.to_string()),
        })?;

        // The seat keyboard is no longer needed — drop it to stop receiving
        // keyboard events we won't process.
        dispatch.seat_keyboard = None;

        let has_pointer = virtual_pointer.is_some();
        let has_keyboard = virtual_keyboard.is_some();
        info!(
            pointer = has_pointer,
            keyboard = has_keyboard,
            has_seat_keymap = dispatch.seat_keymap.is_some(),
            "virtual-input backend initialized"
        );

        if !has_pointer && !has_keyboard {
            return Err(PlatformError::CapabilityUnavailable {
                capability: "virtual-input protocols",
                details: Some("not available on this compositor".into()),
            });
        }

        Ok(Self {
            inner: Mutex::new(VirtualInputState {
                conn,
                event_queue: eq,
                dispatch,
                virtual_pointer,
                virtual_keyboard,
                keymap_lookup,
                xkb_state,
                epoch: Instant::now(),
                last_position: None,
            }),
        })
    }
}

impl InputBackend for VirtualInputBackend {
    fn key_to_code(&self, name: &str) -> Result<KeyCode, KeyboardError> {
        let lower = name.to_lowercase();
        if let Some(code) = super::eis::named_key_code(&lower) {
            return Ok(KeyCode::new(VirtualKeyCode::Raw(code)));
        }

        if let Ok(code) = name.parse::<u32>() {
            return Ok(KeyCode::new(VirtualKeyCode::Raw(code)));
        }

        let guard = self.inner.lock().expect("virtual-input mutex poisoned");
        if let Some(ref lookup) = guard.keymap_lookup {
            if let Some(ch) = name.chars().next()
                && name.chars().count() == 1
                && let Some(action) = lookup.lookup(ch)
            {
                return Ok(KeyCode::new(VirtualKeyCode::Action(*action)));
            }
            return Err(KeyboardError::UnsupportedKey(format!("{name} (active layout: '{}')", lookup.layout_name())));
        }

        Err(KeyboardError::UnsupportedKey(format!("{name} (no keymap available, backend virtual-input)")))
    }

    fn send_key_event(&self, event: KeyboardEvent) -> Result<(), KeyboardError> {
        let code = event.code.downcast_ref::<VirtualKeyCode>().ok_or(KeyboardError::NotReady)?;
        let mut guard = self.inner.lock().expect("virtual-input mutex poisoned");
        let state = &mut *guard;

        if state.virtual_keyboard.is_none() {
            return Err(KeyboardError::NotReady);
        }

        match code {
            VirtualKeyCode::Raw(evdev_code) => {
                let wl_state = match event.state {
                    KeyState::Press => 1,   // WL_KEYBOARD_KEY_STATE_PRESSED
                    KeyState::Release => 0, // WL_KEYBOARD_KEY_STATE_RELEASED
                };
                let time = timestamp_ms(state.epoch);
                let vk = state.virtual_keyboard.as_ref().expect("checked above");
                vk.key(time, *evdev_code, wl_state);
                // Update local XKB state and send modifier state to compositor.
                send_modifier_state(state, *evdev_code, event.state)?;
            }
            VirtualKeyCode::Action(action) => {
                // Actions are full press+release sequences; only fire on Press.
                if event.state == KeyState::Release {
                    return Ok(());
                }
                match action {
                    KeyAction::Simple(combo) => {
                        send_virtual_key_combo(state, combo)?;
                    }
                    KeyAction::Compose { dead_key, base_key } => {
                        send_virtual_key_combo(state, dead_key)?;
                        send_virtual_key_combo(state, base_key)?;
                    }
                }
            }
        }

        Ok(())
    }

    fn known_key_names(&self) -> Vec<String> {
        super::eis::KEY_MAP.iter().map(|&(name, _)| name.to_string()).collect()
    }

    fn pointer_position(&self) -> Result<Point, PlatformError> {
        let guard = self.inner.lock().expect("virtual-input mutex poisoned");
        // The wlr virtual-pointer path only tracks the position we last injected;
        // with no injected move yet it has no idea where the physical pointer is.
        // Report unavailable rather than fabricating (0, 0) so callers can gate
        // point-based features cleanly.
        guard.last_position.ok_or(PlatformError::CapabilityUnavailable {
            capability: "live pointer position",
            details: Some("virtual-input backend cannot query the physical pointer position".into()),
        })
    }

    fn pointer_move_to(&self, point: Point) -> Result<(), PlatformError> {
        let mut guard = self.inner.lock().expect("virtual-input mutex poisoned");
        let state = &mut *guard;

        let vp = state
            .virtual_pointer
            .as_ref()
            .ok_or(PlatformError::CapabilityUnavailable { capability: "virtual pointer", details: None })?;

        // An unbound virtual pointer's position is a fraction of the logical
        // bounding box of all outputs; read the outputs as they are now.
        let layout = crate::desktop::logical_layout().ok_or_else(|| PlatformError::OperationFailed {
            operation: "virtual pointer move",
            details: Some("the compositor has reported no outputs".into()),
        })?;
        let (x, y, x_extent, y_extent) = absolute_motion(point, layout);
        let time = timestamp_ms(state.epoch);
        vp.motion_absolute(time, x, y, x_extent, y_extent);
        vp.frame();
        state.send("virtual pointer flush")?;
        state.last_position = Some(point);

        Ok(())
    }

    fn pointer_press(&self, button: PointerButton) -> Result<(), PlatformError> {
        let mut guard = self.inner.lock().expect("virtual-input mutex poisoned");
        let state = &mut *guard;

        let vp = state
            .virtual_pointer
            .as_ref()
            .ok_or(PlatformError::CapabilityUnavailable { capability: "virtual pointer", details: None })?;

        let time = timestamp_ms(state.epoch);
        let code = evdev_button_code(button);
        vp.button(time, code, wayland_client::protocol::wl_pointer::ButtonState::Pressed);
        vp.frame();
        state.send("virtual pointer button press flush")?;

        Ok(())
    }

    fn pointer_release(&self, button: PointerButton) -> Result<(), PlatformError> {
        let mut guard = self.inner.lock().expect("virtual-input mutex poisoned");
        let state = &mut *guard;

        let vp = state
            .virtual_pointer
            .as_ref()
            .ok_or(PlatformError::CapabilityUnavailable { capability: "virtual pointer", details: None })?;

        let time = timestamp_ms(state.epoch);
        let code = evdev_button_code(button);
        vp.button(time, code, wayland_client::protocol::wl_pointer::ButtonState::Released);
        vp.frame();
        state.send("virtual pointer button release flush")?;

        Ok(())
    }

    fn pointer_scroll(&self, delta: ScrollDelta) -> Result<(), PlatformError> {
        let mut guard = self.inner.lock().expect("virtual-input mutex poisoned");
        let state = &mut *guard;

        let vp = state
            .virtual_pointer
            .as_ref()
            .ok_or(PlatformError::CapabilityUnavailable { capability: "virtual pointer", details: None })?;

        let time = timestamp_ms(state.epoch);
        // wl_pointer::Axis: 0 = vertical, 1 = horizontal
        if delta.vertical.abs() > f64::EPSILON {
            vp.axis(time, wayland_client::protocol::wl_pointer::Axis::VerticalScroll, delta.vertical);
        }
        if delta.horizontal.abs() > f64::EPSILON {
            vp.axis(time, wayland_client::protocol::wl_pointer::Axis::HorizontalScroll, delta.horizontal);
        }
        vp.frame();
        state.send("virtual pointer scroll flush")?;

        Ok(())
    }
}

// ---------------------------------------------------------------------------
//  Dispatch implementations (minimal — we don't need to handle events)
// ---------------------------------------------------------------------------

impl Dispatch<WlRegistry, GlobalListContents> for VirtualInputDispatch {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for VirtualInputDispatch {
    fn event(
        _state: &mut Self,
        _proxy: &ZwlrVirtualPointerManagerV1,
        _event: <ZwlrVirtualPointerManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrVirtualPointerV1, ()> for VirtualInputDispatch {
    fn event(
        _state: &mut Self,
        _proxy: &ZwlrVirtualPointerV1,
        _event: zwlr_virtual_pointer_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for VirtualInputDispatch {
    fn event(
        _state: &mut Self,
        _proxy: &WlSeat,
        _event: wayland_client::protocol::wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlKeyboard, ()> for VirtualInputDispatch {
    fn event(
        state: &mut Self,
        _proxy: &WlKeyboard,
        event: wl_keyboard::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        // We care about keymap and modifiers events — the keymap tells us
        // the compositor's active XKB keymap, and the modifiers event tells us
        // the currently active layout group.
        if let wl_keyboard::Event::Keymap { format, fd, size } = event {
            if format != wayland_client::WEnum::Value(wl_keyboard::KeymapFormat::XkbV1) {
                return;
            }
            match read_keymap_from_fd(fd, size) {
                Some(km) => {
                    debug!(size, "received seat keymap from compositor");
                    state.seat_keymap = Some(km);
                }
                None => {
                    warn!("failed to read seat keymap from compositor FD");
                }
            }
        } else if let wl_keyboard::Event::Modifiers {
            mods_depressed: _, mods_latched: _, mods_locked: _, group, ..
        } = event
        {
            debug!(group, "received seat keyboard group from compositor");
            state.seat_group = group;
        }
    }
}

impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for VirtualInputDispatch {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpVirtualKeyboardManagerV1,
        _event: <ZwpVirtualKeyboardManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, ()> for VirtualInputDispatch {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpVirtualKeyboardV1,
        _event: <ZwpVirtualKeyboardV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

// ---------------------------------------------------------------------------
//  Utilities
// ---------------------------------------------------------------------------

/// Key code representation for the virtual keyboard backend.
#[derive(Debug, Clone)]
enum VirtualKeyCode {
    /// Raw evdev keycode — sent directly via the protocol.
    Raw(u32),
    /// Resolved key action (may include modifier presses).
    Action(KeyAction),
}

/// Bind all required Wayland globals for virtual input.
fn bind_globals(
    globals: &wayland_client::globals::GlobalList,
    qh: &QueueHandle<VirtualInputDispatch>,
) -> VirtualInputDispatch {
    let mut dispatch = VirtualInputDispatch {
        pointer_manager: None,
        keyboard_manager: None,
        seat: None,
        seat_keyboard: None,
        seat_keymap: None,
        seat_group: 0,
    };

    if let Ok(mgr) = globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(qh, 1..=2, ()) {
        debug!("bound zwlr_virtual_pointer_manager_v1");
        dispatch.pointer_manager = Some(mgr);
    }

    if let Ok(mgr) = globals.bind::<ZwpVirtualKeyboardManagerV1, _, _>(qh, 1..=1, ()) {
        debug!("bound zwp_virtual_keyboard_manager_v1");
        dispatch.keyboard_manager = Some(mgr);
    }

    // Bind wl_seat (needed to create virtual pointers/keyboards).
    for global in globals.contents().clone_list() {
        if global.interface == "wl_seat" {
            let seat = globals.registry().bind::<WlSeat, _, _>(global.name, global.version.min(8), qh, ());
            dispatch.seat = Some(seat);
            break;
        }
    }

    // Get a keyboard from the seat so the compositor sends us its keymap.
    // The proxy MUST stay alive until after the roundtrip — if it is dropped,
    // wayland-client marks it "dead" and silently discards the keymap event.
    if let Some(ref seat) = dispatch.seat {
        dispatch.seat_keyboard = Some(seat.get_keyboard(qh, ()));
    }

    dispatch
}

/// Load or reuse a keymap, upload it to the virtual keyboard, and return
/// a `KeymapLookup` for character → keycode resolution.
///
/// If `seat_keymap` is provided (obtained from the compositor's `wl_keyboard`),
/// it is used directly.  Otherwise we fall back to the system default XKB
/// keymap via `new_from_names`.
fn load_and_upload_keymap(
    vk: &ZwpVirtualKeyboardV1,
    seat_keymap: Option<&str>,
    seat_group: u32,
) -> Result<(KeymapLookup, xkb::State), PlatformError> {
    let keymap_string = if let Some(km) = seat_keymap {
        debug!("using compositor seat keymap for virtual keyboard");
        km.to_string()
    } else {
        debug!("no seat keymap available, falling back to system default");
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(&context, "", "", "", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .ok_or_else(|| PlatformError::InitializationFailed {
                component: "default XKB keymap",
                details: Some("creation failed".into()),
            })?;
        keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)
    };

    // The Wayland protocol (wlroots) expects a null-terminated keymap string.
    // wlroots does `xkb_keymap_new_from_buffer(ctx, map, size - 1, ...)`,
    // so `size` must include the trailing null byte.
    let mut keymap_bytes = keymap_string.as_bytes().to_vec();
    keymap_bytes.push(0);

    let memfd = rustix::fs::memfd_create("xkb-keymap", rustix::fs::MemfdFlags::CLOEXEC).map_err(|e| {
        PlatformError::InitializationFailed { component: "XKB keymap memfd", details: Some(e.to_string()) }
    })?;
    let mut file = std::fs::File::from(memfd);
    file.write_all(&keymap_bytes).map_err(|e| PlatformError::InitializationFailed {
        component: "XKB keymap memfd write",
        details: Some(e.to_string()),
    })?;

    #[expect(clippy::cast_possible_truncation, reason = "keymap size won't exceed u32")]
    let size = keymap_bytes.len() as u32;
    vk.keymap(wl_keyboard::KeymapFormat::XkbV1.into(), file.as_fd(), size);
    debug!(size, "uploaded XKB keymap to virtual keyboard");

    let lookup = KeymapLookup::from_string_for_layout(&keymap_string, seat_group).map_err(|e| {
        PlatformError::InitializationFailed { component: "XKB keymap lookup", details: Some(e.to_string()) }
    })?;
    info!(entries = lookup.len(), "virtual keyboard keymap ready");

    // Build an xkb::State from the same keymap so we can track modifier
    // state locally and send `modifiers` events to the compositor.
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap =
        xkb::Keymap::new_from_string(&context, keymap_string, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .ok_or_else(|| PlatformError::InitializationFailed {
                component: "XKB state keymap",
                details: Some("parse failed".into()),
            })?;
    let xkb_state = xkb::State::new(&keymap);

    Ok((lookup, xkb_state))
}

/// Read an XKB keymap string from a file descriptor.
fn read_keymap_from_fd(fd: std::os::fd::OwnedFd, size: u32) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};

    let size = size as usize;
    if size == 0 {
        return None;
    }

    let mut file = std::fs::File::from(fd);
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut buf = vec![0u8; size];
    file.read_exact(&mut buf).ok()?;

    // Strip trailing null byte(s) if present.
    let text = if buf.last() == Some(&0) { &buf[..buf.len() - 1] } else { &buf[..] };
    let keymap_str = std::str::from_utf8(text).ok()?;
    Some(keymap_str.to_string())
}

/// Send a complete key combination via the virtual keyboard protocol.
///
/// Presses modifiers → presses key → releases key → releases modifiers.
/// Sends `modifiers` events after each state change so the compositor knows
/// which modifiers are active.
fn send_virtual_key_combo(state: &mut VirtualInputState, combo: &KeyCombination) -> Result<(), KeyboardError> {
    let vk = state.virtual_keyboard.as_ref().ok_or(KeyboardError::NotReady)?.clone();
    let evdev_code = combo.evdev_keycode();
    let mod_keys = combo.modifier_keycodes();
    let time = timestamp_ms(state.epoch);

    // Press modifiers.
    for &m in &mod_keys {
        vk.key(time, m, 1);
        update_xkb_and_send_mods(state, m, KeyState::Press);
    }

    // Press key.
    vk.key(time, evdev_code, 1);
    update_xkb_and_send_mods(state, evdev_code, KeyState::Press);

    // Release key.
    vk.key(time, evdev_code, 0);
    update_xkb_and_send_mods(state, evdev_code, KeyState::Release);

    // Release modifiers (reverse order).
    for &m in mod_keys.iter().rev() {
        vk.key(time, m, 0);
        update_xkb_and_send_mods(state, m, KeyState::Release);
    }

    state.send("virtual keyboard combo flush").map_err(KeyboardError::Platform)?;

    Ok(())
}

/// XKB keycode offset: XKB keycodes = evdev keycode + 8.
const XKB_EVDEV_OFFSET: u32 = 8;

/// Update the local XKB state for a key event and send the resulting modifier
/// state to the compositor via `vk.modifiers()`.
///
/// After calling `vk.key()`, this MUST be called so the compositor learns
/// which modifiers are depressed/latched/locked.
fn send_modifier_state(
    state: &mut VirtualInputState,
    evdev_code: u32,
    key_state: KeyState,
) -> Result<(), KeyboardError> {
    update_xkb_and_send_mods(state, evdev_code, key_state);
    state.send("virtual keyboard modifier flush").map_err(KeyboardError::Platform)
}

/// Update the local XKB state for the given key and emit `vk.modifiers()`.
///
/// Does nothing if no XKB state or virtual keyboard is available.
fn update_xkb_and_send_mods(state: &mut VirtualInputState, evdev_code: u32, key_state: KeyState) {
    let Some(ref mut xkb_state) = state.xkb_state else {
        return;
    };
    let direction = match key_state {
        KeyState::Press => xkb::KeyDirection::Down,
        KeyState::Release => xkb::KeyDirection::Up,
    };
    xkb_state.0.update_key((evdev_code + XKB_EVDEV_OFFSET).into(), direction);

    let depressed = xkb_state.0.serialize_mods(xkb::STATE_MODS_DEPRESSED);
    let latched = xkb_state.0.serialize_mods(xkb::STATE_MODS_LATCHED);
    let locked = xkb_state.0.serialize_mods(xkb::STATE_MODS_LOCKED);
    let group = xkb_state.0.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE);

    if let Some(ref vk) = state.virtual_keyboard {
        vk.modifiers(depressed, latched, locked, group);
    }
}

/// Returns a monotonic timestamp in milliseconds.
#[expect(clippy::cast_possible_truncation, reason = "timestamp won't overflow u32 in practice")]
fn timestamp_ms(epoch: Instant) -> u32 {
    epoch.elapsed().as_millis() as u32
}

/// Map a `PointerButton` to an evdev button code.
fn evdev_button_code(button: PointerButton) -> u32 {
    match button {
        PointerButton::Left => 0x110,   // BTN_LEFT
        PointerButton::Right => 0x111,  // BTN_RIGHT
        PointerButton::Middle => 0x112, // BTN_MIDDLE
        PointerButton::Other(code) => u32::from(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The maintainer's niri layout: (0, 0, 1728, 3072), (1728, 465, 3072,
    /// 1728) and (4800, 465, 3072, 1728), logical.
    fn niri() -> Rect {
        Rect::new(0.0, 0.0, 7872.0, 3072.0)
    }

    /// Where `motion_absolute` puts the pointer on `layout`, as niri, sway and
    /// the `PlatynUI` compositor compute it.
    fn landing((x, y, x_extent, y_extent): (u32, u32, u32, u32), layout: Rect) -> (f64, f64) {
        (
            layout.x() + f64::from(x) / f64::from(x_extent) * layout.width(),
            layout.y() + f64::from(y) / f64::from(y_extent) * layout.height(),
        )
    }

    // ── Spec: *A pointer move lands at the requested desktop point* ─────────

    #[test]
    fn a_target_on_each_output_lands_there() {
        for (x, y) in [(100.0, 20.0), (864.0, 1536.0), (3264.0, 1329.0), (6336.0, 1329.0)] {
            assert_eq!(landing(absolute_motion(Point::new(x, y), niri()), niri()), (x, y));
        }
    }

    #[test]
    fn the_extent_is_the_whole_layout() {
        let (_, _, x_extent, y_extent) = absolute_motion(Point::new(100.0, 20.0), niri());
        assert_eq!((x_extent, y_extent), (7872 * 256, 3072 * 256));
    }

    #[test]
    fn the_layout_corners_are_the_ends_of_the_range() {
        assert_eq!(absolute_motion(Point::new(0.0, 0.0), niri()), (0, 0, 7872 * 256, 3072 * 256));
        assert_eq!(
            absolute_motion(Point::new(7872.0, 3072.0), niri()),
            (7872 * 256, 3072 * 256, 7872 * 256, 3072 * 256)
        );
    }

    #[test]
    fn a_target_outside_the_layout_is_kept_at_its_edge() {
        let (x, y, x_extent, _) = absolute_motion(Point::new(-50.0, 9000.0), niri());
        assert_eq!((x, y), (0, 3072 * 256));
        assert_eq!(absolute_motion(Point::new(9000.0, -1.0), niri()).0, x_extent);
    }

    #[test]
    fn a_layout_left_of_the_origin_is_measured_from_its_own_corner() {
        let layout = Rect::new(-1920.0, 0.0, 3840.0, 1080.0);
        assert_eq!(landing(absolute_motion(Point::new(-100.0, 20.0), layout), layout), (-100.0, 20.0));
        assert_eq!(absolute_motion(Point::new(-1920.0, 0.0), layout).0, 0);
    }

    #[test]
    fn a_fractional_target_keeps_its_fraction() {
        let motion = absolute_motion(Point::new(100.5, 20.25), niri());
        assert_eq!((motion.0, motion.1), (25728, 5184));
        assert_eq!(landing(motion, niri()), (100.5, 20.25));
    }

    // ── Spec: *A burst of moves does not fail on a busy compositor* ─────────

    fn full() -> WaylandError {
        WaylandError::Io(std::io::Error::from(std::io::ErrorKind::WouldBlock))
    }

    #[test]
    fn a_full_socket_is_waited_out() {
        let mut results = vec![Ok(()), Err(full()), Err(full())];
        let mut waits = 0;
        let sent = retry_full_socket(|| results.pop().unwrap_or(Ok(())), |_| waits += 1, Duration::from_secs(1));
        assert_eq!(sent, Ok(()));
        assert_eq!(waits, 2, "one wait per full socket");
    }

    #[test]
    fn another_error_fails_at_once() {
        let mut waits = 0;
        let broken = || Err(WaylandError::Io(std::io::Error::from(std::io::ErrorKind::BrokenPipe)));
        let sent = retry_full_socket(broken, |_| waits += 1, Duration::from_secs(1));
        assert!(sent.is_err_and(|details| details.to_lowercase().contains("broken pipe")));
        assert_eq!(waits, 0);
    }

    #[test]
    fn a_socket_full_past_the_timeout_fails() {
        let sent = retry_full_socket(
            || Err(full()),
            |left| std::thread::sleep(left.min(Duration::from_millis(5))),
            Duration::from_millis(30),
        );
        assert!(sent.is_err_and(|details| details.contains("30 ms")), "names how long it waited");
    }
}
