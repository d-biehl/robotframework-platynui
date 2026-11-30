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

## Goals / Non-Goals

**Goals:**
- The pointer never ends on, or passes over, a place no monitor shows.
- The runtime's view of the monitors is the platform's current one.

**Non-Goals:**
- Notifying callers when the layout changes.
- Moving windows or elements that a layout change leaves off-screen.
- Changing what a platform reports as its monitors.

## Decisions

### D1 — The nearest point on a monitor

A point is clamped to each monitor's rectangle, edges included, and the closest of these points wins; on a tie, the monitor listed first in desktop info. A point on a monitor is its own nearest point, so it is unchanged. With no monitors, the desktop bounds are the one rectangle, which is today's behavior.
- *Rejected:* the monitor whose centre is nearest. On monitors of different sizes it picks a monitor whose edge is farther away.

### D2 — Path positions stay on the monitors too, without a warning

The engine applies the same clamp to every position it sends, including those of a path and of the paced approach, not only to targets. A path between two monitors then runs along the edge of a gap instead of across it, so the pointer never sits where no screen shows it. This matches Windows, which keeps the cursor on a monitor by itself. Only a clamped target or drag end is warned about, as the diagnostic-logging requirement names, since a path step is not something the caller asked for.
- *Rejected:* clamping only the targets. The pointer would still cross gaps on its way. On niri it is then on no output: invisible, and the surfaces it leaves and re-enters see extra pointer events.

### D3 — The engine takes the monitors with the bounds

`PointerEngine::set_desktop_bounds(Rect)` becomes a setter that takes the desktop bounds and the monitors' rectangles. Every pointer action in `runtime/input.rs` passes both from the desktop info it reads when it starts (D4).

### D4 — Desktop info is read when it is needed

The desktop element keeps the platform's desktop-info provider (none for the fallback desktop) and the last info it read. Reading desktop info asks the provider, sets the desktop's runtime id as `DesktopNode::new` does today, stores the result as the last known info, and returns it. A failed read returns the last known info and is recorded at debug level. The read happens:
- in `Runtime::desktop_info()`, which returns the info by value;
- at the start of every pointer action;
- when the desktop element's `Bounds`, `DisplayCount` or `Monitors` attribute is read.

Its other attributes stay fixed.

A read costs a RandR request on X11 and a copy on Wayland and Windows, so reading on demand needs no cache.
- *Rejected:* listening for layout changes (RandR notifications, Wayland output events, `WM_DISPLAYCHANGE`). It needs code on every platform for a read that takes well under a millisecond.
- *Rejected:* reading at an interval. Between two reads the info can still be stale.

### D5 — A mock hook for the monitors

`platynui-platform-mock` gets a hook that replaces the mock desktop's monitors (the bounds become their union), one that makes its desktop-info reads fail, and a reset, following its pointer and highlight hooks (`take_pointer_log`, `reset_pointer_state`). The hooks are for Rust tests only; the Python bindings do not expose them.

### D6 — How it is tested

- **Unit tests in `pointer.rs`:** the nearest point for the spec's mock-desktop targets, a tie, and an empty monitor list. A path move from (−1000, 2900) to (5000, 1000) over the mock layout, with every position the recording test device receives on a monitor.
- **BareMetal mock suite** (`tests/BareMetal/pointer_monitors.robot`), first: a target in a gap, one beyond every monitor, and one on a monitor, against the mock desktop.
- **Runtime tests** with the mock hook: a layout replaced during a run (desktop info, the desktop element's `Bounds` and `DisplayCount`, and a pointer move), and a failed read that keeps the last layout.
- **CI test against the PlatynUI compositor:**
  - a headless compositor with a configuration file that places a 1920×1080 output at (0, 0) and a 1280×720 output at (1920, 300);
  - the CLI moves the pointer to (2400, 100) inside that session;
  - the compositor's `get_pointer_position` must report (2400, 300).

## Risks / Trade-offs

- **[A path between monitors bends along a gap's edge]** → It is the shortest way that stays on screen, and the target is unchanged.
- **[Every pointer action and every read of the desktop's geometry asks the platform]** → One RandR request on X11, a copy elsewhere; small next to the move itself.
- **[A failed read hides a layout change]** → It is recorded at debug level, and the next successful read catches up.

## Migration Plan

- **Kind of change:** behavioral. A target or path position on no monitor now moves onto the nearest one, and desktop info follows layout changes during a run. `Runtime::desktop_info()` returns a value instead of a reference; the CLI and the Python bindings are adapted.
- **Native rebuild:** yes (`just build-native`).
- **Rollback:** revert the change; nothing stored depends on it.
