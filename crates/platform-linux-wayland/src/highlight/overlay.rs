//! The overlay thread: a Wayland connection of its own and the layer surfaces a
//! highlight is drawn on.
//!
//! The caller's thread sends a command and waits for the answer, so a failure
//! (no layer shell, a lost connection, a refused surface) reaches the caller
//! as an error. Between commands the thread keeps the connection serviced:
//! it answers configure events, ends a highlight when its duration has
//! passed, and drops surfaces the compositor closed.
//!
//! Every frame edge gets one surface on the overlay layer per output it
//! reaches, just as large as the edge, so a buffer never holds the frame's
//! transparent inside. It is anchored to the output's top-left corner and
//! placed by its margins; its exclusive zone of `-1` measures them from the
//! output's edges and keeps other surfaces' zones from moving it. It takes no
//! input and no keyboard focus.

use std::collections::HashMap;
use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use platynui_core::platform::PlatformError;
use platynui_core::types::Rect;
use tracing::{debug, warn};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::{self, ZxdgOutputV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{self, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1};

use super::{CAPABILITY, OutputArea, PixelRect, Strip, output_strips, require_overlay_globals};
use crate::desktop::OutputInfo;

/// The layer-shell namespace of the highlight's surfaces.
const NAMESPACE: &str = "platynui-highlight";

/// How long a caller waits for the overlay thread's answer.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

/// How often the thread services the connection while no command arrives.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// An opaque red pixel in `ARGB8888`, which is stored little-endian: blue,
/// green, red, alpha.
const RED: [u8; 4] = [0x00, 0x00, 0xFF, 0xFF];

type Answer = SyncSender<Result<(), PlatformError>>;

enum Command {
    Show { rects: Vec<Rect>, duration: Option<Duration>, answer: Answer },
    Clear { answer: Answer },
}

/// The caller's handle on the overlay thread. Dropping it stops the thread,
/// which removes the surfaces and closes its connection.
pub(super) struct Overlay {
    commands: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Overlay {
    /// Start the thread and wait until it has connected and found the globals
    /// a highlight needs.
    pub(super) fn start() -> Result<Self, PlatformError> {
        let (started_tx, started) = mpsc::sync_channel(1);
        let (commands, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("wayland-highlight".into())
            .spawn(move || run(&receiver, &started_tx))
            .map_err(|err| failed(format!("cannot start the overlay thread: {err}")))?;
        let overlay = Self { commands: Some(commands), thread: Some(thread) };
        match started.recv() {
            Ok(Ok(())) => Ok(overlay),
            Ok(Err(err)) => Err(err),
            Err(_) => Err(failed("the overlay thread ended while it started".into())),
        }
    }

    /// Whether the thread still serves commands; it ends when its connection
    /// fails.
    pub(super) fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|thread| !thread.is_finished())
    }

    pub(super) fn show(&self, rects: Vec<Rect>, duration: Option<Duration>) -> Result<(), PlatformError> {
        self.ask(|answer| Command::Show { rects, duration, answer })
    }

    pub(super) fn clear(&self) -> Result<(), PlatformError> {
        self.ask(|answer| Command::Clear { answer })
    }

    fn ask(&self, command: impl FnOnce(Answer) -> Command) -> Result<(), PlatformError> {
        let (answer, reply) = mpsc::sync_channel(1);
        let sent = self.commands.as_ref().is_some_and(|commands| commands.send(command(answer)).is_ok());
        if !sent {
            return Err(failed("the overlay thread has stopped".into()));
        }
        match reply.recv_timeout(ANSWER_TIMEOUT) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                Err(failed(format!("the overlay thread did not answer within {} s", ANSWER_TIMEOUT.as_secs())))
            }
            Err(RecvTimeoutError::Disconnected) => Err(failed("the overlay thread stopped before it answered".into())),
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // A closed command channel ends the thread's loop.
        drop(self.commands.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn failed(details: String) -> PlatformError {
    PlatformError::OperationFailed { operation: CAPABILITY, details: Some(details) }
}

fn connection_failed(err: impl std::fmt::Display) -> PlatformError {
    failed(format!("the overlay's Wayland connection failed: {err}"))
}

// ── The thread ───────────────────────────────────────────────────────────

fn run(commands: &Receiver<Command>, started: &SyncSender<Result<(), PlatformError>>) {
    let mut session = match Session::connect() {
        Ok(session) => {
            let _ = started.send(Ok(()));
            session
        }
        Err(err) => {
            let _ = started.send(Err(err));
            return;
        }
    };
    loop {
        let wait = session
            .state
            .deadline
            .map_or(POLL_INTERVAL, |deadline| deadline.saturating_duration_since(Instant::now()).min(POLL_INTERVAL));
        match commands.recv_timeout(wait) {
            Ok(Command::Show { rects, duration, answer }) => {
                let _ = answer.send(session.show(&rects, duration));
            }
            Ok(Command::Clear { answer }) => {
                let _ = answer.send(session.clear());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Err(err) = session.service() {
            warn!(%err, "the highlight overlay lost its Wayland connection; the next highlight opens a new one");
            return;
        }
    }
    let _ = session.clear();
}

struct Session {
    queue: EventQueue<State>,
    state: State,
    // Keeps the registry's dispatch data alive for outputs added later.
    _globals: GlobalList,
}

impl Session {
    fn connect() -> Result<Self, PlatformError> {
        let conn = Connection::connect_to_env()
            .map_err(|err| failed(format!("cannot connect to the Wayland display: {err}")))?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)
            .map_err(|err| failed(format!("cannot read the compositor's globals: {err}")))?;
        let listed = globals.contents().clone_list();
        require_overlay_globals(
            listed.iter().map(|global| global.interface.as_str()),
            crate::connection::compositor_type(),
        )?;

        let qh = queue.handle();
        let bind_failed = |err| failed(format!("cannot bind a global the highlight needs: {err}"));
        let mut state = State {
            compositor: globals.bind(&qh, 4..=6, ()).map_err(bind_failed)?,
            shm: globals.bind(&qh, 1..=1, ()).map_err(bind_failed)?,
            layer_shell: globals.bind(&qh, 1..=4, ()).map_err(bind_failed)?,
            xdg_output_manager: globals.bind(&qh, 1..=3, ()).ok(),
            qh,
            outputs: HashMap::new(),
            surfaces: HashMap::new(),
            next_surface: 0,
            deadline: None,
        };
        for global in listed.iter().filter(|global| global.interface == "wl_output") {
            state.add_output(globals.registry(), global.name, global.version);
        }
        // Collects the outputs' positions and sizes.
        queue.roundtrip(&mut state).map_err(connection_failed)?;
        debug!(outputs = state.outputs.len(), "highlight overlay connected");
        Ok(Self { queue, state, _globals: globals })
    }

    /// Show `rects` in place of whatever is shown, for `duration` or until the
    /// next command.
    fn show(&mut self, rects: &[Rect], duration: Option<Duration>) -> Result<(), PlatformError> {
        let areas = self.state.output_areas();
        let outputs: Vec<OutputArea> = areas.iter().map(|(_, area)| *area).collect();
        let strips: Vec<(u32, Strip)> = areas
            .iter()
            .flat_map(|(name, area)| output_strips(rects, &outputs, *area).into_iter().map(|strip| (*name, strip)))
            .collect();

        // The new surfaces replace the old ones in the same commit, so the
        // highlight never disappears in between.
        let old: Vec<Surface> = self.state.surfaces.drain().map(|(_, surface)| surface).collect();
        for (name, strip) in strips {
            let Some(output) = self.state.outputs.get(&name).map(|output| output.proxy.clone()) else { continue };
            self.state.add_surface(name, &output, strip);
        }

        // A new surface's first configure answers its initial commit; the
        // second round trip has the compositor take the new content, and
        // reports a surface it refused as an error.
        self.queue.roundtrip(&mut self.state).map_err(connection_failed)?;
        self.state.draw_all()?;
        for surface in old {
            surface.destroy();
        }
        self.queue.roundtrip(&mut self.state).map_err(connection_failed)?;
        self.state.deadline = duration.map(|duration| Instant::now() + duration);
        Ok(())
    }

    /// Remove every surface, and wait until the compositor has done so.
    fn clear(&mut self) -> Result<(), PlatformError> {
        self.state.deadline = None;
        if self.state.surfaces.is_empty() {
            return Ok(());
        }
        self.state.remove_all();
        self.queue.roundtrip(&mut self.state).map_err(connection_failed)?;
        Ok(())
    }

    /// Read and handle what the compositor sent, end a highlight whose
    /// duration has passed, and redraw surfaces it resized.
    fn service(&mut self) -> Result<(), PlatformError> {
        if let Some(guard) = self.queue.prepare_read() {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(err)) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(err) => return Err(connection_failed(err)),
            }
        }
        self.queue.dispatch_pending(&mut self.state).map_err(connection_failed)?;
        if self.state.deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            self.state.deadline = None;
            self.state.remove_all();
        }
        self.state.surfaces.retain(|_, surface| {
            if surface.closed {
                surface.destroy();
            }
            !surface.closed
        });
        self.state.draw_all()?;
        self.queue.flush().map_err(connection_failed)
    }
}

struct State {
    qh: QueueHandle<State>,
    compositor: WlCompositor,
    shm: WlShm,
    layer_shell: ZwlrLayerShellV1,
    xdg_output_manager: Option<ZxdgOutputManagerV1>,
    /// By the output's global name.
    outputs: HashMap<u32, Output>,
    /// By an id of their own, which their layer-surface events carry.
    surfaces: HashMap<u32, Surface>,
    next_surface: u32,
    deadline: Option<Instant>,
}

struct Output {
    proxy: WlOutput,
    info: OutputInfo,
}

struct Surface {
    proxy: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    /// The global name of the output it lies on.
    output: u32,
    /// The strip's size, which the surface asks for.
    strip_size: (i32, i32),
    pixels: Vec<PixelRect>,
    /// The size of the last configure; `(0, 0)` leaves the size to the client.
    configured: Option<(i32, i32)>,
    /// The size the current content was drawn at; `None` when it must be drawn.
    drawn: Option<(i32, i32)>,
    /// The attached buffer, with the memory it was created from.
    buffer: Option<(WlBuffer, File)>,
    closed: bool,
}

impl Surface {
    /// The size to draw at, once the compositor has configured the surface.
    fn size(&self) -> Option<(i32, i32)> {
        self.configured.map(|(width, height)| if width > 0 && height > 0 { (width, height) } else { self.strip_size })
    }

    fn destroy(&self) {
        self.layer.destroy();
        self.proxy.destroy();
        if let Some((buffer, _)) = &self.buffer {
            buffer.destroy();
        }
    }
}

impl State {
    fn add_output(&mut self, registry: &WlRegistry, name: u32, version: u32) {
        let wl_output: WlOutput = registry.bind(name, version.min(4), &self.qh, name);
        if let Some(manager) = &self.xdg_output_manager {
            let _ = manager.get_xdg_output(&wl_output, &self.qh, name);
        }
        self.outputs.insert(name, Output { proxy: wl_output, info: OutputInfo { scale: 1, ..OutputInfo::default() } });
    }

    fn output_areas(&self) -> Vec<(u32, OutputArea)> {
        self.outputs
            .iter()
            .map(|(name, output)| {
                let info = &output.info;
                let area = OutputArea {
                    x: info.effective_x(),
                    y: info.effective_y(),
                    width: info.effective_width(),
                    height: info.effective_height(),
                };
                (*name, area)
            })
            .filter(|(_, area)| area.width > 0 && area.height > 0)
            .collect()
    }

    /// Create the surface for `strip` on `output`, and commit it so the
    /// compositor configures it.
    fn add_surface(&mut self, output_name: u32, output: &WlOutput, strip: Strip) {
        use zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity};
        let id = self.next_surface;
        self.next_surface = self.next_surface.wrapping_add(1);
        let PixelRect { x, y, width, height } = strip.area;
        let wl_surface = self.compositor.create_surface(&self.qh, ());
        let layer = self.layer_shell.get_layer_surface(
            &wl_surface,
            Some(output),
            zwlr_layer_shell_v1::Layer::Overlay,
            NAMESPACE.into(),
            &self.qh,
            id,
        );
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_size(width.unsigned_abs(), height.unsigned_abs());
        layer.set_margin(y, 0, 0, x);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        let no_input = self.compositor.create_region(&self.qh, ());
        wl_surface.set_input_region(Some(&no_input));
        no_input.destroy();
        wl_surface.commit();
        let surface = Surface {
            proxy: wl_surface,
            layer,
            output: output_name,
            strip_size: (width, height),
            pixels: strip.pixels,
            configured: None,
            drawn: None,
            buffer: None,
            closed: false,
        };
        self.surfaces.insert(id, surface);
    }

    fn remove_all(&mut self) {
        for (_, surface) in self.surfaces.drain() {
            surface.destroy();
        }
    }

    /// Draw every configured surface whose content or size changed.
    fn draw_all(&mut self) -> Result<(), PlatformError> {
        for surface in self.surfaces.values_mut() {
            let Some(size) = surface.size() else { continue };
            if surface.drawn == Some(size) {
                continue;
            }
            let (buffer, memory) = paint(&self.shm, &self.qh, size, &surface.pixels)?;
            surface.proxy.attach(Some(&buffer), 0, 0);
            surface.proxy.damage_buffer(0, 0, size.0, size.1);
            surface.proxy.commit();
            // The new buffer is committed, so the compositor no longer reads
            // the old one.
            if let Some((old, _)) = surface.buffer.replace((buffer, memory)) {
                old.destroy();
            }
            surface.drawn = Some(size);
        }
        Ok(())
    }
}

/// A transparent `ARGB8888` buffer of `size` with `pixels` filled red.
fn paint(
    shm: &WlShm,
    qh: &QueueHandle<State>,
    (width, height): (i32, i32),
    pixels: &[PixelRect],
) -> Result<(WlBuffer, File), PlatformError> {
    let columns = usize::try_from(width).unwrap_or(0);
    let rows = usize::try_from(height).unwrap_or(0);
    let stride = columns * 4;
    let mut data = vec![0u8; stride * rows];
    for rect in pixels {
        let clamp = |value: i32, limit: usize| usize::try_from(value).unwrap_or(0).min(limit);
        let (x0, x1) = (clamp(rect.x, columns), clamp(rect.x + rect.width, columns));
        let (y0, y1) = (clamp(rect.y, rows), clamp(rect.y + rect.height, rows));
        for row in data.chunks_exact_mut(stride).take(y1).skip(y0) {
            let (row_pixels, _) = row[x0 * 4..x1 * 4].as_chunks_mut::<4>();
            row_pixels.fill(RED);
        }
    }

    let memory_failed = |err: &dyn std::fmt::Display| failed(format!("cannot create the highlight's buffer: {err}"));
    let fd = rustix::fs::memfd_create(NAMESPACE, rustix::fs::MemfdFlags::CLOEXEC).map_err(|err| memory_failed(&err))?;
    let memory = File::from(fd);
    memory.write_all_at(&data, 0).map_err(|err| memory_failed(&err))?;
    let size = i32::try_from(data.len()).map_err(|err| memory_failed(&err))?;
    let pool = shm.create_pool(memory.as_fd(), size, qh, ());
    let buffer = pool.create_buffer(0, width, height, width * 4, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();
    Ok((buffer, memory))
}

// ── Dispatch ─────────────────────────────────────────────────────────────

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global { name, interface, version } if interface == "wl_output" => {
                state.add_output(registry, name, version);
            }
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(output) = state.outputs.remove(&name)
                    && output.proxy.version() >= 3
                {
                    output.proxy.release();
                }
                state.surfaces.retain(|_, surface| {
                    if surface.output == name {
                        surface.destroy();
                    }
                    surface.output != name
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.outputs.get_mut(name) else { return };
        let info = &mut output.info;
        match event {
            wl_output::Event::Geometry { x, y, transform, .. } => {
                info.x = x;
                info.y = y;
                if let WEnum::Value(transform) = transform {
                    info.transform = Some(transform);
                }
            }
            wl_output::Event::Mode { flags: WEnum::Value(flags), width, height, .. }
                if flags.contains(wl_output::Mode::Current) =>
            {
                info.width = width;
                info.height = height;
            }
            wl_output::Event::Scale { factor } => info.scale = factor,
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.outputs.get_mut(name) else { return };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => {
                output.info.logical_x = Some(x);
                output.info.logical_y = Some(y);
            }
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                output.info.logical_width = Some(width);
                output.info.logical_height = Some(height);
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, u32> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // An event for a surface already replaced is stale.
        let Some(surface) = state.surfaces.get_mut(id) else { return };
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                layer.ack_configure(serial);
                let size = (i32::try_from(width).unwrap_or(i32::MAX), i32::try_from(height).unwrap_or(i32::MAX));
                surface.configured = Some(size);
            }
            zwlr_layer_surface_v1::Event::Closed => surface.closed = true,
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(State: ignore WlCompositor);
wayland_client::delegate_noop!(State: ignore WlShm);
wayland_client::delegate_noop!(State: ignore WlShmPool);
wayland_client::delegate_noop!(State: ignore WlBuffer);
wayland_client::delegate_noop!(State: ignore WlSurface);
wayland_client::delegate_noop!(State: ignore WlRegion);
wayland_client::delegate_noop!(State: ignore ZwlrLayerShellV1);
wayland_client::delegate_noop!(State: ignore ZxdgOutputManagerV1);
