# Design

## Context

See proposal.md for the motivation and the delta specs for the requirements.

**Verified in the code (2026-11-30):**
- The pointer engine clamps a target to the desktop's bounding rectangle (`crates/runtime/src/pointer.rs:538-552`, `clamp_to_desktop`), and warns with the requested and the actual coordinates when it does. It clamps `move_to`'s target (`:365`) and a drag's start and end (`:498-499`). The positions of a path are generated between the start and the clamped target and sent unclamped (`send_path`, `:606-616`, and the paced approach's tail, `:593-598`).
- Each pointer action sets the engine's bounds from the runtime's desktop info right before it runs (`runtime/input.rs:138-141` and five more actions).
- The runtime reads desktop info once, in `Runtime::new…` (`runtime/mod.rs:221-222`), and the desktop element keeps it: `DesktopNode::new` (`runtime/desktop.rs:25-75`) computes `Bounds`, `DisplayCount` and `Monitors` once, and `Runtime::desktop_info()` (`runtime/window.rs:37-39`) returns a reference to that copy.
- Every platform reads its monitors fresh on each `desktop_info()` call:
  - X11 queries RandR (`platform-linux-x11/src/desktop.rs:21-23`);
  - Windows reads the system metrics (`platform-windows/src/desktop.rs:31-35`);
  - Wayland copies the output list, which its event loop keeps current (`platform-linux-wayland/src/connection.rs`, `rebuild_and_update_outputs`).

  The mock platform returns a fixed desktop with gaps (`platform-mock/src/desktop.rs:13-40`).
- A runtime without a platform uses a fallback desktop with bounds and no monitors (`runtime/mod.rs:454-467`).
- The PlatynUI compositor places outputs at configured positions from its TOML configuration (`apps/wayland-compositor/src/config.rs:207-218`).
- How the systems treat a pointer on no monitor, read in their sources (2026-12-02):
  - **niri** (commit 1bfaa833, `src/input/mod.rs`): an absolute position is used as it is (`on_pointer_motion_absolute`), even on no output. A relative move that would leave all outputs is clipped to the output the pointer is on (`on_pointer_motion`), so a mouse cannot cross to an output that does not touch.
  - **sway / wlroots** (`types/wlr_cursor.c`): absolute and relative moves both go through `wlr_cursor_warp_closest`, the nearest point in the layout; a mouse cannot cross to an output that does not touch either.
  - **Xorg** (`randr/rrcrtc.c`, `RRConstrainCursorHarder`): when the CRTCs are not all connected ("discontiguous"), the cursor floats freely through the gaps; otherwise a move that would leave the CRTCs is clamped to the CRTC it comes from. Xvfb has no CRTC layout, so nothing is clamped there.
  - **Windows**: the display settings keep monitors touching. How `SetCursorPos` treats a point on no monitor was not checked here.

## Goals / Non-Goals

**Goals:**
- The pointer never ends on, or passes over, a place no monitor shows.
- The runtime's view of the monitors is the platform's current one.

**Non-Goals:**
- Routing between monitors that do not touch.
- Notifying callers when the layout changes.
- Moving windows or elements that a layout change leaves off-screen.
- Changing what a platform reports as its monitors.

## Decisions

### D1 — The nearest pixel of a monitor

A point is clamped to the pixels of each monitor, and the closest of these points wins; on a tie, the monitor listed first in desktop info. A monitor covers its left and top edge, but its right and bottom edge belong to the area beyond it: a 960-wide monitor at x 0 shows the columns 0 to 959. So a point is clamped to the range from the left edge to one pixel inside the right edge, and from the top edge to one pixel inside the bottom edge. A point on a monitor is its own nearest point, so it is unchanged. With no monitors, the desktop bounds are the one rectangle, clamped in the same way.
- *Rejected:* clamping to the closed rectangle, edges included. A target right of or below a monitor would end on the column or row just past it, which in a gap is still on no monitor; on platforms that let the pointer sit there (niri's absolute moves, Xorg with monitors that do not touch, Xvfb), the pointer would stay in the gap.
- *Rejected:* the monitor whose centre is nearest. On monitors of different sizes it picks a monitor whose edge is farther away.

### D2 — A path goes round a gap over the shared edge

The monitors are taken as one connected area, the layout a desktop offers by default. The engine keeps the path as it is wherever it runs on monitors, and replaces each stretch that runs through an area no monitor covers between two monitors that touch. Such a stretch starts where the path leaves a monitor A and ends where it reaches the next monitor B it lies on. If A and B share an edge, or only a corner, the stretch is replaced by a route from the exit point to the point of the shared edge nearest to the stretch, and from there to the entry point. The pointer goes round the gap the way a mouse would.

Monitors that do not touch get no routing of their own: a stretch between them is sent as it is. Only the target is kept on a monitor (D1), so the move still ends on screen.

A detour is sent in steps no longer than the path's own, so it does not jump. The move's duration stays the one of the straight move, so a detour, which is longer, is sent a little faster. The paced approach at the end of the path runs on the target's monitor, because the target is on one (D1). Only a clamped target or drag end is warned about, as the diagnostic-logging requirement names; a detour is not something the caller asked for.

The rule is the engine's own and the same on every platform. It does not rely on how a platform treats a pointer on no monitor, which differs (see Context), and it imitates none of them.
- *Rejected:* clamping every position to the nearest monitor. Where a path runs deep through a gap, the nearest monitor switches halfway, and the pointer jumps across the gap's corner in the middle of a stretch.
- *Rejected:* clamping only the targets. The pointer would still cross gaps between touching monitors on its way.
- *Rejected:* routing by the start's and the target's monitor alone. On the mock desktop, a move from the left to the right monitor would leave out the centre monitor the line actually crosses.

### D3 — The engine takes the monitors with the bounds

`PointerEngine::set_desktop_bounds(Rect)` becomes a setter that takes the desktop bounds and the monitors' rectangles. Every pointer action in `runtime/input.rs` passes both from the desktop info it reads when it starts (D4).

### D4 — Desktop info is read when it is needed

The desktop element keeps a weak reference to the platform's desktop-info provider (none for the fallback desktop) and the last info it read. The weak reference keeps a desktop element that outlives its runtime from holding the platform connection open; once the runtime has released its platform, the element reports the last info it read. Reading desktop info asks the provider, sets the desktop's runtime id as `DesktopNode::new` does today, stores the result as the last known info, and returns it. A failed read returns the last known info and is recorded at debug level. The read happens:
- in `Runtime::desktop_info()`, which returns the info by value;
- at the start of every pointer action;
- when the desktop element's `Bounds`, `VisibleBounds` (the whole desktop, so its bounds), `DisplayCount` or `Monitors` attribute is read.

Its other attributes stay fixed.

A read costs a RandR request on X11 and a copy on Wayland and Windows, so reading on demand needs no cache.
- *Rejected:* listening for layout changes (RandR notifications, Wayland output events, `WM_DISPLAYCHANGE`). It needs code on every platform for a read that takes well under a millisecond.
- *Rejected:* reading at an interval. Between two reads the info can still be stale.

### D5 — A mock hook for the monitors

`platynui-platform-mock` gets a hook that replaces the mock desktop's monitors (the bounds become their union), one that makes its desktop-info reads fail, and a reset, following its pointer and highlight hooks (`take_pointer_log`, `reset_pointer_state`). The hooks are for Rust tests only; the Python bindings do not expose them.

### D6 — How it is tested

- **Unit tests in `pointer.rs`:**
  - the nearest point for the spec's mock-desktop targets, a tie, and an empty monitor list;
  - paths over the recording test device: one across a shared edge (unchanged), one around the gap below the mock desktop's centre monitor (through the corner, no long step), one between monitors that touch only at a corner, and one between monitors that do not touch (unchanged).
- **BareMetal mock suite** (`tests/BareMetal/pointer_monitors.robot`), first: a target in a gap, one beyond every monitor, and one on a monitor, against the mock desktop.
- **Runtime tests** with the mock hook: a layout replaced during a run (desktop info, the desktop element's `Bounds` and `DisplayCount`, and a pointer move), and a failed read that keeps the last layout.
- **CI test against the PlatynUI compositor:**
  - a headless compositor with a configuration file that places a 1920×1080 output at (0, 0) and a 1280×720 output at (1920, 300);
  - the CLI moves the pointer to (2400, 100) inside that session;
  - the compositor's `get_pointer_position` must report (2400, 300).
- **X11 acceptance check:** a suite in the X11 lanes splits the session's 1920×1080 screen into two RandR monitors with a gap between them (`xrandr --setmonitor`) in its setup and removes them in its teardown, moves the pointer into the gap, and reads where it ended up.
  - The monitors must lie on the screen: the X server keeps the pointer on the screen, not on its monitors, so a monitor beyond the screen cannot be reached.
  - One of them takes over the screen's output, or the screen's own monitor, which covers the whole screen, stays listed and closes the gap.
  - The lane starts Xvfb with `-noreset`, as it already starts Xephyr. Without it, Xvfb resets whenever its last client disconnects and drops the monitors the suite defined.

## Risks / Trade-offs

- **[A path between monitors bends round a gap]** → It is the way a mouse gets there too, and the target is unchanged.
- **[A layout whose monitors do not touch]** → The path between them is not routed and may cross the gap; how a platform shows the pointer there is its own. The target still ends on a monitor.
- **[RandR monitors defined in a test leak into other suites]** → The X11 suite removes them in its teardown, and the lane's session ends with the run.
- **[Every pointer action and every read of the desktop's geometry asks the platform]** → One RandR request on X11, a copy elsewhere; small next to the move itself.
- **[A failed read hides a layout change]** → It is recorded at debug level, and the next successful read catches up.

## Migration Plan

- **Kind of change:** behavioral. A target on no monitor now moves onto the nearest one, a path goes round gaps between touching monitors, and desktop info follows layout changes during a run. `Runtime::desktop_info()` returns a value instead of a reference; the CLI and the Python bindings are adapted.
- **Native rebuild:** yes (`just build-native`).
- **Rollback:** revert the change; nothing stored depends on it.
