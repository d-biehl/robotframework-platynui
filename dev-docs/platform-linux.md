# Linux Platform

<!-- This is a living document. For version history see CHANGELOG.md and git log. -->

This document covers the Linux platform implementation for PlatynUI: the session mediator, X11 platform devices, AT-SPI2 provider, and EWMH WindowManager. For the platform-agnostic architecture, see `dev-docs/architecture.md`.

## 0. Session Mediator (`platynui-platform-linux`)

The mediator crate sits between consumers (CLI, Inspector, Python bindings) and the sub-platform backends (`platform-linux-x11` and `platform-linux-wayland`). It is the **only** Linux platform crate that self-registers via `inventory`.

### Design Decisions

1. **Runtime session detection** — Linux sessions can be X11 or Wayland; this is a runtime property (unlike Windows/macOS which have a single display system). The mediator detects the session once via environment variables and caches the result for the process lifetime.

2. **Sub-platforms are libraries, not plugins** — Sub-platform crates do not self-register. Each exports a `create_*_bundle(config)` function (and the device types it assembles) and lets the mediator decide when to call it. This avoids unnecessary initialization and inventory pollution.

3. **Select a backend per runtime, build an owned bundle** — The mediator registers one `PlatformFactory` per session type (X11, Wayland). A factory's `can_serve(config)` is true when the runtime's `config` names that backend (`platform.backend`) or, absent that, when session detection matches. The runtime calls `create(config)` on the first factory that can serve, and the factory builds *that runtime's own* bundle of devices — pointer, keyboard, screenshot, highlight, window manager, desktop info — by calling the sub-crate's `create_*_bundle`. Each runtime owns its bundle and its X11/Wayland connection; there is no cached `Resolved`, no process-global routing, and no per-call session check (the choice is made once, when the bundle is built). A later runtime makes the choice again from scratch.

4. **Single selection point** — The mediator is the only place the X11-vs-Wayland choice is made. Consumers never see the sub-platform crates in the registry, and each sub-crate stays a standalone implementation.

5. **Wayland is a build feature, on by default** — The Wayland sub-platform sits behind the `wayland` Cargo feature of `platynui-platform-linux`. `platynui_native`, `platynui-cli` and `platynui-inspector` forward the same feature, so every default build has both backends. The Wayland sub-platform is the only Linux code that needs `libxkbcommon`, and it needs version 1.0 or later. Leaving the feature out (`--no-default-features`) therefore removes the last shared library outside the manylinux policy. That is how the `manylinux_2_28` wheels are built, which install on glibc 2.28 systems such as RHEL 8, whose `libxkbcommon` 0.9 is too old. Those systems gain little from Wayland anyway: RHEL 8's GNOME 3.32 offers no input path for it ([`platform-linux-wayland.md`](platform-linux-wayland.md) §4.3).

   A build without the feature does not simply forget Wayland. It registers a `wayland` factory that claims the same sessions as the real one — a configured `wayland` backend, or a detected Wayland session — and refuses to build a bundle. Its error is `UnsupportedPlatform` with an explanation: this build supports X11 sessions only, so log in to an X11 session (on RHEL 8, "GNOME on Xorg"). The runtime then does not start, and the CLI, the Inspector and the Robot Framework library report that message, instead of running without pointer and keyboard. The one way around it is explicit: with `platform.backend` set to `x11`, the X11 backend serves a Wayland session that also offers an X display, which reaches X11 applications running under XWayland.

### Session Detection (`session.rs`)

```
$XDG_SESSION_TYPE  ──→  "x11" / "wayland" (authoritative)
        │ (unset or unknown)
        ▼
$WAYLAND_DISPLAY set?  ──→ Wayland
        │ (unset)
        ▼
$DISPLAY set?          ──→ X11
        │ (unset)
        ▼
    Error: cannot detect session type
```

The result is cached in `Mutex<Option<SessionType>>`. `XWayland` environments have both `$DISPLAY` and `$WAYLAND_DISPLAY` set, but `$XDG_SESSION_TYPE=wayland` — hence step 1 takes priority.

### Selection Example

Each factory answers `can_serve` from the config/session and, when chosen, delegates to its sub-crate's bundle builder:

```rust
struct X11Factory;   // registered via register_platform_factory!

impl PlatformFactory for X11Factory {
    fn id(&self) -> &'static str { "x11" }

    fn can_serve(&self, config: &RuntimeConfig) -> bool {
        match config.platform_backend() {
            Some(backend) => backend == "x11",
            None => matches!(session_type(), Ok(SessionType::X11)),
        }
    }

    fn create(&self, config: &RuntimeConfig) -> Result<PlatformBundle, PlatformError> {
        platynui_platform_linux_x11::create_x11_bundle(config)   // owned, per-runtime
    }
}
```

The Wayland factory is identical but for its id, its session match, and `create_wayland_bundle`; without the `wayland` feature its `create` refuses instead (design decision 5). `crates/platform-linux` is authoritative for the exact selection.

### Crate Dependencies

```
platynui-platform-linux
├── platynui-core                   (platform traits)
├── platynui-platform-linux-x11     (X11 sub-platform, library)
├── platynui-platform-linux-wayland (Wayland sub-platform, library; only with the default `wayland` feature)
├── inventory                       (self-registration)
└── tracing                         (diagnostics)
```

Consumers depend only on `platynui-platform-linux`, never on the sub-platform crates directly.

## 1. X11 Platform Devices (`platynui-platform-linux-x11`)

**Initialization** (`PlatformModule::initialize()`):
- Eager X11 connection via `x11rb::RustConnection` (pure Rust, no libX11).
- Extension probing: XTEST is mandatory (error if missing), RANDR is optional (graceful fallback to root geometry).
- Window manager check: an EWMH window manager decides the runtime's window mode (§3). The mode is recorded at info once per process and display, and later runtimes on that display record it at debug. A display without a window manager is a supported setup and gets no warning. A window manager that does not advertise `_NET_CLIENT_LIST`, `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`, and a check that cannot be made, are warned about once per display.
- `XInitThreads` not needed (`x11rb` is pure Rust).

**Desktop & Monitors**: XRandR for monitor enumeration (ID, name, bounds, primary). Fallback to root window geometry if RANDR unavailable.

**Pointer**: XTest (`FakeMotion`, `FakeButtonEvent`). `QueryPointer` for current position. Buttons 1-3 (primary/middle/secondary), 8/9 (back/forward), 4-7 (scroll).

**Keyboard**: XTest injection (`FakeKeyEvent`) with keysym-to-keycode resolution via `GetKeyboardMapping`. Named keys (modifiers, function keys, navigation, numpad) resolved from a static lookup table; single characters resolved via keysym mapping with CapsLock-aware shift management. Characters not present in the active keyboard layout are injected through dynamic remapping of a spare (unmapped) keycode via `ChangeKeyboardMapping`. Control characters encountered in text input (e.g. `\n`, `\t`) are mapped to their corresponding X11 TTY function keysyms:

| Character | Code | X11 Keysym |
|-----------|------|------------|
| `\n` (LF) | U+000A | `XK_RETURN` |
| `\r` (CR) | U+000D | `XK_RETURN` |
| `\t` (TAB) | U+0009 | `XK_TAB` |
| `\b` (BS) | U+0008 | `XK_BACKSPACE` |
| ESC | U+001B | `XK_ESCAPE` |
| DEL | U+007F | `XK_DELETE` |

Other C0 control characters (U+0000–U+001F) have no standard keyboard equivalent and are not mapped.

**Screenshot**: `XGetImage` returning BGRA8 (X11 ZPixmap 32bpp is typically BGRX/BGRA). Optional XShm acceleration planned.

**Highlight**: Multiple small override-redirect windows per segment (solid red borders). Clamping to desktop bounds; clipped edges drawn dashed (8px on / 4px off). Thread + `mpsc` channel for show/clear with deadline-based duration timer. The overlay controller is owned by the runtime's highlight device (not a process-global), so its thread is spawned per runtime and joined when the bundle drops — a runtime built after an earlier one still highlights.

**Shutdown**: Per-runtime — dropping the runtime drops its platform bundle, which joins the highlight thread and closes the X11 connection FD. No process-global teardown.

**X11 Utilities** (`x11util.rs`): `X11Connection { conn, root }` is built per runtime by `create_x11_bundle` (`X11Connection::connect(display)`, display from `platform.x11.display` config → `$DISPLAY`) and shared among the bundle's devices via `Arc`; the connection closes when the last device drops. There is no process-global connection cell — a new runtime always connects fresh. (The keymap and EWMH-atom lookup tables remain process-global caches: they are server-stable and never torn down, so they don't affect reconnection.)

## 2. AT-SPI2 Provider

**Connection**: D-Bus/AT-SPI2 via `zbus` 5 + `atspi-*` 0.14. Blocking tree queries.

**Node Model** (`AtspiNode`):
- Lazy `children()` and streaming `attributes()`.
- Role mapping to `control`/`item` namespaces via AT-SPI role enum.
- The applications the registry lists are the application level: `app` nodes with the role their root object reports (`app:Application` for every toolkit checked). Below that level the Application interface only shows up as native attributes, and a node with the role `application` is `control:Application`. Details: the `atspi-application-level` spec under `openspec/specs/`.

**Standard Attributes**: `Role`, `Name`, `RuntimeId` (from D-Bus object path), `Technology` = "AT-SPI2", optional `Id`: the toolkit's accessible-id (`Accessible.AccessibleId`, else the object attribute `accessible-id`, `accessible_id` or `id`), absent when it is not set and never on application nodes (spec `id-attribute`). An application root's own accessible-id stays readable as `native:Accessible.AccessibleId`.

**Component-gated Attributes**: `Bounds`, `ActivationPoint`, `IsEnabled`, `IsVisible`, `IsInView`, `IsFocused` — only present when the AT-SPI Component interface is available.

**`VisibleBounds` and `IsInView`** come from the computation in `platynui-core` that every provider shares (spec `element-visible-area`): the node's `Bounds` clipped to its ancestors' `Bounds` and the desktop's, empty below an ancestor that reports `IsVisible = false`; `IsInView` is `IsVisible` and a non-empty `VisibleBounds`. AT-SPI's own `Showing` state cannot answer it, because toolkits keep it on tabs scrolled out of their tab bar and on web content of closed dialogs. What the AT-SPI provider contributes is which nodes are windows of their own, so that the computation does not clip them by the widget they hang below: a child of the application (a top-level window or a grafted popup), a node that reports the AT-SPI popup layer — GTK 3 and GTK 4 do for their menus and drop-downs, and GTK 3 for every entry of a menu bar menu — or a node whose bounds equal, within a pixel per edge, a popup the window system lists for its process. Qt reports no popup layer and hangs its menus below the item that opened them, so for Qt the window system's list is the only signal: X11 lists the viewable override-redirect windows of a popup type, the PlatynUI compositor its `list_popups`. The list is read only for a node that lies outside its parent, and at most once per query and process. Without such a list (generic Wayland) Qt menu entries are clipped by the menu item that opened them. `ActivationPoint` is the centre of `VisibleBounds`, AT-SPI having no clickable point.

**Native Attributes**: `Native/<Interface>.<Property>` for all AT-SPI interfaces, including `Accessible.GetAttributes` mapping.

**Patterns**: `Focusable` via `grab_focus()` + AT-SPI State flags.

### Element geometry

An element's `Bounds` say where it is drawn on the desktop. AT-SPI offers three coordinate
types for an element's extents — `SCREEN`, `WINDOW` and `PARENT` — and toolkits implement
them differently, so the provider does not trust any one of them everywhere. It places every
element **relative to its window**, never by adding up its ancestors:

- The element's *reference window* is its nearest ancestor that is a real top-level window, or
  a popup the platform shows as a surface of its own (below).
- The platform says where that window is on the desktop. The element adds its own position
  relative to the window.

For example, a radio button inside a group inside a GTK 3 window on X11 reports its real screen
position, and that is its `Bounds`. Its ancestors' positions play no part: GTK 3 answers the
`PARENT` coordinates AT-SPI asks for with screen coordinates, so a sum over the ancestors would
count each of their positions again.

**Which coordinate type.** The position relative to the window is read in screen coordinates,
with two exceptions:

- GTK 4 reports `(0,0)` as every screen position, by design, so GTK 4 is read in window
  coordinates.
- A node whose screen position equals its window's while its window position does not is read in
  window coordinates too. That is the mark of a toolkit PlatynUI does not know that reports no
  screen positions either.

`PARENT` coordinates are never used, and a rectangle without size, or at `G_MININT`, which GTK 3
reports for widgets it does not show, is no geometry: the node has no bounds of its own, and its
descendants are placed all the same.

**Screen coordinates on the desktop.** Whether a toolkit's screen coordinates are desktop
coordinates is the platform's to say. On X11 with a window manager they are, and a node's screen
extents are its `Bounds` as they are. Where they are not — under the PlatynUI compositor, and on X11
without a window manager (§3) — they are re-based: the window's origin plus the node's offset from
its window's own screen position. The provider itself knows nothing about the windowing system.

**Two origins of a window.** A window manager reports a window's *visible bounds*, which its node
reports as `Bounds`, and its *surface origin*, the point a toolkit measures surface-relative
positions from. They differ for a window that draws its own shadow. Elements count from the origin
their toolkit measures from: GTK 4 from its visible frame, every other toolkit from the surface.

**Popups.** A popup is a transient popup grafted under its application (Qt's context menus), a
node on the AT-SPI popup layer (GTK 4's popovers, GTK 3's menus), or a node directly under its
application whose size matches a popup the platform lists for its process, whatever its role: GTK 3
lists an open context menu's window there, as a `Window` named `""` on the `Window` layer. Such a
node is no top-level window, so the window manager is not asked for it and it has no window
patterns or window state. The platform lists the popups of a
process with their visible rectangles and surfaces, and a popup node is matched to that list by its
own size: against each popup's surface first, then its visible rectangle. A GTK 4 popover's node is
its surface, shadow included; GTK 3's menu node is the visible menu. A matched popup's `Bounds` are
the visible rectangle, and its descendants count from the rectangle it matched. GTK 3 lists a menu's
items beside the menu's node, below the item that opened the menu, so that item hands the menu on
to its children. A popup the platform does not list is placed like any other node of its window. The
hit-test prefers a hit inside a popup over anything beneath it, and a hit in a submenu over one in
the menu that opened it.

What the toolkits report, read from their source and measured on both Linux lanes:

| Toolkit | `SCREEN` | `WINDOW` | Read in |
|---|---|---|---|
| GTK 4 | always `(0,0)` | relative to the window's border box, header bar included, shadow excluded; a child of a padded widget reports its parent's origin ([`platform-linux-wayland.md`](platform-linux-wayland.md) §3) | `WINDOW` |
| GTK 3 | X11: root coordinates, the toplevel including the window manager's frame. Wayland: relative to the surface, shadow included; a popup's items count from nowhere | relative to its own top-level surface; a menu counts as one | `SCREEN` |
| Qt ≥ 6.5 | X11: the client area. Wayland: pinned to the output's top-left | relative to the nearest window, an MDI subwindow counting as one | `SCREEN` |
| AccessKit (egui) | the client-area origin plus the element's offset; `(0,0)` as origin on Wayland, and on X11 without a window manager it may keep the origin the window opened at | relative to the client area | `SCREEN` |

### Process Identity and PID Namespaces

The normal deployment runs everything in one PID namespace: the runtime, the application under test, the display server and the accessibility bus daemon all see the same process table, and a process ID means the same process to each of them. Nothing in this section changes anything there. It explains why the provider still handles process IDs with care, and what happens in the one special deployment where that care matters: PlatynUI running as a **sidecar** in a PID namespace of its own.

#### What process IDs are used for

The provider needs process IDs for four things:

- **Hiding its own user interface.** A host such as the Inspector registers its own accessible application on the same bus it inspects. The provider recognises it and leaves it out of the application list, and out of the event-driven popup candidates.
- **Reporting an application's identity.** `@ProcessId` on `app:Application`, which is all that identifies an application: it carries no `Id` (spec `id-attribute`).
- **Reading the local process table.** The `app:*` attributes (process name, executable path, command line, user name, start time) come from `/proc/<pid>`, read by `platynui-process` through the process recorded for the node.
- **Correlating a native window with an application.** The point hit-test maps a window to its application, and the window manager maps an application node back to its windows and popups, through the process ID both sides report.

#### Why a process ID only means something where it was issued

The bus daemon reports every peer's process ID as the kernel translates it into the daemon's own namespace. A peer the daemon cannot see (a process in a namespace outside the daemon's view) has no number there, and daemons answer for it in one of three ways: credentials carrying `0`, credentials omitting the field while the dedicated query answers a successful `0`, or an explicit "process ID unknown". Which one you get depends on the implementation and version.

Two numbers from different namespaces can be equal without naming the same process. Suppose the application is PID 4 inside its container, and the runtime happens to be PID 4 inside its own. A provider that compares the number the daemon reports for the application with `getpid()` takes the application for its own UI, hides it, and returns an empty tree. Two unresolvable peers that both report `0` look like the same process in the same way. So the provider never compares a process ID from another namespace with its own, and never treats `0` or an absent value as an identity. An identity that cannot be resolved never matches anything, not even another unresolved one.

#### One question per bus connection

For each bus connection it holds, the provider asks the daemon once what process ID it reports for **the provider's own connection**, and compares the answer with `getpid()`. It asks through `GetConnectionCredentials`, where a peer the daemon cannot see comes back with the process ID `0` or without one, depending on the implementation. The provider reads both as "cannot tell". It can check this one answer, because it already knows the right one. The outcome is one of two:

- **Local numbering.** The daemon reported our own PID. Its numbers are values in the runtime's namespace, so another connection is ours exactly when the daemon reports our PID for it, and a reported number can be used to read `/proc`.
- **No identity.** The daemon reported nothing, `0`, "unknown", or a number that is not ours (a daemon in an ancestor namespace does that). No own-process check is performed at all, and no number the daemon reports is treated as valid locally.

| | Local numbering | No identity |
|---|---|---|
| Own UI hidden from the tree and the popup candidates | yes, on a positive match | no. The host's own application may appear, and nothing else is hidden |
| `@ProcessId` | the daemon's number for the application | the daemon's number for the application |
| `app:*` process-table attributes | read through that number | absent |

`@ProcessId` does not depend on the outcome. It reports the number the application's own environment knows it by, whether or not that number is valid in the runtime's namespace, and it is **absent** (never `0`) when the daemon cannot tell. Reporting a number is not a comparison.

A locally valid PID makes the `app:*` attributes possible, but it does not guarantee them. Each one is reported only when its value was actually read for that process, and only while the PID still stands for the process recorded for the node (spec `application-process-attributes`). An unreadable value is left out rather than answered with an empty string, a placeholder, or a value describing the automation host. For example, the start time is absent when `/proc/<pid>/stat` cannot be read, instead of being an empty string, and the process name, which is the executable's full file name, is absent when the executable cannot be read, instead of the kernel's truncated command name.

The provider reports no architecture at all. Linux keeps none per process: `/proc/<pid>/status` has no such field, and the platform string in the auxiliary vector sits in the process's own memory. The only source left would be the executable's ELF header, which takes a hand-kept table of machine types, for a value nothing in PlatynUI needs on Linux.

Each connection is identified by the bus instance it is connected to and by its unique name there, because unique names repeat across buses. A process can hold several runtimes, each bound to its own bus through `providers.atspi.bus_address`, and each connection decides for itself. The outcome is logged once per connection, together with its inputs. It is an info line naming local numbering, or a warning that own-process exclusion is inactive on that connection. In a sidecar deployment the warning is the expected state. On an ordinary desktop it is not, and it means the bus daemon does not number processes the way the runtime does. Only definitive answers are cached, per connection: a resolved number, or the daemon's explicit "cannot resolve". A timed-out or failed lookup is retried the next time it is needed. A daemon that is out of memory or over a quota counts as failed too. What is cached for an application is the daemon's answer, not the verdict drawn from it. An application first seen while the provider's own lookup was still failing therefore gets the right verdict once that lookup succeeds. Shutting a provider down discards the cache of its own connections, and other runtimes in the process keep theirs.

#### The supported sidecar topology

The display server, the accessibility bus daemon and the application share one PID namespace, and the runtime runs in a sibling namespace (a Kubernetes pod without `shareProcessNamespace`). The deployment must provide three things. PlatynUI expects them and does not work around their absence:

- **Absolute socket paths that resolve identically on both sides.** This covers the accessibility bus (`providers.atspi.bus_address` or `AT_SPI_BUS_ADDRESS`), the display-server socket and, on Wayland, the compositor control socket (`PLATYNUI_CONTROL_SOCKET`). A bus address that cannot be reached is reported as an error naming it, not as an empty application list.
- **The bus daemon in the application's namespace**, so that it sees the application.
- **The same uid on both sides**, because the daemon authenticates peers by their credentials.

What the daemon can see decides two things independently. Whether it sees **the application** decides whether that application has an identity at all. Whether it sees **the runtime** decides whether the provider has one. The supported topology is the combination where the first holds and the second does not. The outcome is *no identity*, every application appears with its `@ProcessId`, and there are no `app:*` attributes, because there is no process ID the runtime could read `/proc` with. The two other combinations are outside the supported topology, and the rules above still hold in them:

- **A daemon in a namespace of its own** loses both identities for every application on its bus.
- **A daemon that shares the runtime's namespace but not the application's** keeps the provider's identity and loses the application's.

Nothing in the provider detects which combination it is in.

Window correlation stays inside one namespace. The window's process ID (`_NET_WM_PID`, or the compositor's client PID) is compared with the process ID the daemon reports for the application, and in the supported topology both are numbers in the application's namespace. Neither is ever compared with the runtime's own PID. When either side has no number, nothing is resolved, which is better than resolving the wrong application. Skipping the runtime's own windows at a point is the window system backend's decision, and the provider does not re-derive ownership from a reported number on that path.

#### Where it lives and how it is tested

The decision, the peer classification and the per-connection cache are in `crates/provider-atspi/src/identity.rs`. The application enumeration and the window correlation (`lib.rs`), the popup filter (`popups.rs`) and the attribute path (`node.rs`) all consume that one decision. The decision is a pure function of injected numbers, so its unit tests cover every daemon answer shape without a bus.

The things only a real daemon can show are covered by `crates/provider-atspi/src/pidns_harness.rs`, which builds real PID-namespace topologies with `unshare`: the sidecar, a runtime that shares the daemon's namespace, and a forced PID collision. It is `#[ignore]`d and local only. Run it once per bus implementation:

```sh
just test-atspi-pidns dbus-daemon
just test-atspi-pidns dbus-broker
```

The harness has hard prerequisites: unprivileged user namespaces, control over the next PID inside them (`/proc/sys/kernel/ns_last_pid`, used by the forced collision), the selected daemon, and for dbus-broker a user session. A missing one fails the run with a message naming it. It never skips.

## 3. WindowManager (EWMH)

### Two window modes

An X11 display may or may not have a window manager. A desktop session has one; a kiosk, a
container or a bare CI X server often does not, and PlatynUI supports both. The X11 window
manager therefore works in one of two modes, and it decides which one **once, when the runtime
connects to the display**:

- **Managed mode.** An EWMH window manager answers the `_NET_SUPPORTING_WM_CHECK` handshake: the
  root window names a child window, and that child names itself back. The runtime then finds and
  operates windows through the window manager — its client list, its stacking order and the EWMH
  client messages.
- **Bare mode.** Nothing answers the handshake. There are no frames, no client list and no EWMH
  properties on the root, so the runtime works with the X server's own window tree instead.

A check that cannot be made at all (an X error) keeps the managed path. Because the decision is
made per runtime, a window manager started after one runtime connected is used by the next one,
and a run never flips between modes halfway.

The mode is recorded at info, once per process for each display. Bare mode is not warned about:
nothing is lost where a test does not need the operations only a window manager provides, and those
fail by name when they are called (*What bare mode can and cannot do*). A check that cannot be made
is warned about once per display, because the managed path it keeps may then fail.

Non-EWMH reparenting window managers stay out of both modes. They put each client into a frame of
their own, so the root's children are frames that carry no `_NET_WM_PID`: bare mode finds no
window there, and the provider falls back to the toolkit's geometry with its substitution warning.

### Finding an application's windows

The candidates for a process are:

- in managed mode, the windows of `_NET_CLIENT_LIST` whose `_NET_WM_PID` is the process's;
- in bare mode, the root's children that are viewable, not override-redirect and carry the
  process's `_NET_WM_PID`. Override-redirect leaves out the process's menus and tooltips, which
  are root children too; toolkits set `_NET_WM_PID` themselves, so a window without it cannot be
  attributed and is not a candidate.

One candidate is the window. With several — a main window and its dialogs — the lookup decides in
this order, so that it never needs a screen position the toolkit does not report:

1. the exact title (`_NET_WM_NAME`, else `WM_NAME`) against the node's accessible name;
2. a size only one candidate has, within 64 px summed over both dimensions, which also absorbs the
   window manager's frame that GTK 3 counts into its window's extents;
3. among candidates of equal size, the screen position the toolkit reports — but only when it
   reports one: GTK 4 gives `(0,0)` for every window, which says nothing;
4. otherwise the lookup fails with an error that names the number of candidates. Taking another
   window's geometry would be worse than the failure.

A lookup that fails returns its error and records it at debug only, with the process ID, how many
windows it looked at and how many of them carry no `_NET_WM_PID`, or the candidates and the hints it
compared. The caller decides what the failure means and reports it in its own way, such as the
provider's once-per-window warning about substituted bounds. `_NET_WM_PID` is read from the
candidate windows themselves: it is not a hint the window manager has to advertise.

For example, the GTK 4 fixture's main window and its modeless dialog belong to one process, and
GTK 4 reports neither window's position; their sizes tell them apart.

### Geometry

A window has two places on the desktop, and the platform reports both: its **visible bounds**,
which its node reports as `Bounds`, and its **surface origin**, the point toolkits measure
surface-relative positions from. The surface is the client window. Its visible part is the client
rectangle without `_GTK_FRAME_EXTENTS` when the window has that property: GTK sets it for the
shadow it draws around a client-side-decorated window under a compositing window manager. The lanes
run icewm, which does not composite, so the subtraction is unit-tested over a recorded property but
not yet seen on a lane.

Whether a toolkit's screen coordinates are desktop coordinates depends on the mode. With a window
manager they are: it tells a client where its window went after another client moved it, through
the synthetic `ConfigureNotify` ICCCM requires. Without one nobody does, and a toolkit may keep
counting from where its window opened — egui did, measured after a move to `(310,210)`. The
platform therefore answers "no" in bare mode, and the provider re-bases screen positions on the
window's real origin.

Popups are listed for the provider from the root's children in both modes: the viewable
override-redirect windows of a popup type (menu, drop-down, combo, tooltip) that carry the
process's `_NET_WM_PID`, topmost first. A popup's surface is its window; its visible rectangle again
leaves out `_GTK_FRAME_EXTENTS`. A popup window without `_NET_WM_PID` is not listed, and the
provider then places it like any other node of its window.

### What bare mode can and cannot do

Without a window manager the X server performs what it can itself, and the operations only a
window manager provides fail by name instead of pretending:

- **Active window:** a window is active while it holds the X server's input focus, or a window
  inside it does. A focus of `None`, `PointerRoot` or the root makes no window active.
- **Activation:** maps the window if it is unmapped and waits until it is viewable, then raises it
  above its siblings and gives it the input focus. It never moves or resizes the window.
- **Hit-test:** walks the root's children from top to bottom with the candidates' filter and the
  own-window check below; the popup pass is the same as in managed mode.
- **Close:** sends `WM_DELETE_WINDOW` through `WM_PROTOCOLS` when the window lists that protocol,
  and otherwise fails naming it. It never destroys the window or disconnects its client.
- **Minimize, maximize, restore:** fail as an unavailable capability, naming the operation and
  that no window manager runs on the display.
- **State:** a window reads as normal and not topmost.
- **Move and resize:** work, because the X server performs them.

### Managed mode

- EWMH actions: `_NET_ACTIVE_WINDOW`, `_NET_CLOSE_WINDOW`.
- Window state: read from the client window's `_NET_WM_STATE`. `_NET_WM_STATE_HIDDEN` (or ICCCM `WM_STATE` = Iconic) means minimized and wins over everything else, since an iconified window keeps its maximized atoms; both `_NET_WM_STATE_MAXIMIZED_VERT` and `_HORZ` mean maximized; `_NET_WM_STATE_ABOVE` means kept on top. A window that no longer exists fails the property read, so the query reports an error instead of a state.
- `activate()`: EWMH does not require a window manager to de-iconify on `_NET_ACTIVE_WINDOW`, so an iconified window is first mapped (ICCCM §4.1.4, the client-side way out of Iconic state). The window manager handles the resulting MapRequest and leaves `_NET_WM_STATE` alone, so a window minimized while maximized comes back maximized. `_NET_ACTIVE_WINDOW` follows as before.
- The AT-SPI provider exposes `IsMinimized`, `IsMaximized` and `IsTopmost` on top-level windows from this state, next to `IsActive`; each read asks the window manager again, and a window that cannot be resolved reads `false`. That fallback is recorded at debug, naming the window and the error, except where the window manager has no window management at all.
- WindowSurface pattern on Frame/Window/Dialog roles: `activate()`, `close()`, `accepts_user_input()`.
- `IsTopmost` via EWMH, `AcceptsUserInput` via AT-SPI State.

**Own windows in the hit-test.** Resolving the element at a point skips the runtime's own windows, so the Inspector's live picker never selects itself and resolves the window behind instead. A window reports its owner through `_NET_WM_PID`, a number the client writes from its own PID namespace, so an unrelated application in another namespace can carry the runtime's number. A window therefore counts as the runtime's own only when two witnesses agree:

- It reports the runtime's PID.
- The X server attributes it to the same process as the runtime's own connection.

The server's attribution is X-Resource's `LocalClientPID`, which the server derives from socket credentials (see [`java-toolkits.md`](java-toolkits.md), *Window → process*). Both of its answers are numbers in the server's namespace, so they compare wherever the server runs. The server is asked about the runtime's own connection once per connection, and about a window only when that window reports the runtime's PID.

- **An ordinary desktop, or a runtime in a container on the host's display**: the runtime's own window is skipped, and another window that reuses its number is resolved.
- **WSLg**, where the server cannot see the runtime or its applications: the server answers `0` for both, so the reported PID decides.
- **The sidecar**, where the server sits with the application: the application's window is resolved even when it reports the runtime's number.
- **A server without X-Resource 1.2**: the reported PID alone decides, as before, and the log warns once that the exclusion is unverified on that display.

The log states once per connection what the server said about the runtime. This verdict is the only own-window exclusion in the hit-test: the AT-SPI provider does not re-derive ownership from the window's reported PID. The local checks for these cases run with `just test-x11-pidns`.
