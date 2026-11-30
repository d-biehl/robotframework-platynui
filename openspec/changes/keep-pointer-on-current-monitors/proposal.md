# Proposal

## Why

A pointer target is clamped to the desktop's bounding rectangle, but on a desktop whose monitors are offset from each other that rectangle contains areas no monitor covers. On the maintainer's niri desktop, a rotated monitor on the left is 3072 tall, while the two landscape monitors next to it start 465 lower and are only 1728 tall, so the strips above and below them are inside the rectangle and on no screen. A target there is passed on unchanged: niri puts the pointer there, where it is invisible and a click reaches nothing, without an error or a warning. A path move between two monitors can cross such a strip on its way.

The rectangle is also stale. The runtime reads desktop info once, when it is created, and keeps it: the pointer clamps against it and the desktop element reports it, although every platform reads its monitors fresh on each call and Wayland updates them while the session runs. A monitor plugged in, removed or rescaled during a run leaves both behind.

## What Changes

- **A pointer target lands on a monitor.** A target on no monitor moves to the nearest point on one, as Windows does by itself. The same holds for a drag's start and end, and for every step of a path move, so the pointer never leaves the screens on its way. A desktop without monitor information (the fallback desktop of a runtime without a platform) keeps clamping to its bounds.
- **The warning follows.** The fallback warning for a clamped target now says that the target was on no monitor, and gives the requested and the actual coordinates, as before.
- **Desktop info is current.** The runtime reads desktop info from the platform when it is asked for it and before every pointer action, instead of once at creation. The desktop element's bounds, display count and monitors follow. If a read fails, the last known info is used and the failure is logged at debug level.
- **Mock platform test hook.** The mock platform gets a hook that replaces its monitors, so a changing layout can be tested without hardware.
- **Behavioral, not BREAKING for callers:** a target that used to end on no screen now ends on the nearest monitor. The Rust `Runtime::desktop_info()` returns the desktop info by value instead of by reference; its callers in this repository (CLI, Python bindings) are adapted.

## Capabilities

### New Capabilities

- `desktop-info`: the desktop information a runtime reports (bounds, monitors) and that it is current, read from the platform rather than kept from the runtime's start.

### Modified Capabilities

- `pointer-motion`: new requirements that a pointer target and every step of a move stay on a monitor, and that the monitors are the ones the platform reports at the time of the move.
- `diagnostic-logging`: the requirement "Fallbacks that change an action's effect are reported" names the clamped target as one on no monitor, moved to the nearest point on one.

## Impact

- **Rust, `crates/runtime`:**
  - `pointer.rs`: the pointer engine clamps to the nearest monitor, for targets, drag ends and path steps, and takes the monitors along with the bounds;
  - `runtime/input.rs`: every pointer action reads current desktop info;
  - `runtime/desktop.rs` and `runtime/window.rs`: the desktop element and `desktop_info()` read the platform on demand, keeping the last known info for a failed read.
- **Rust, `crates/platform-mock`:** a hook that replaces and resets the mock monitors.
- **Rust, callers of `Runtime::desktop_info()`:** `crates/cli` (`info`), `packages/native` (`Runtime.desktop_info`).
- **Python / Robot Framework:** no API change. A BareMetal mock suite covers targets in the mock desktop's gaps.
- **Tests:**
  - unit tests for the nearest-monitor clamp and for path steps on a layout with gaps;
  - a runtime test with the mock hook for a changing layout;
  - the mock suite;
  - a CI check against a headless PlatynUI compositor whose outputs leave a gap.
- **Docs:** `dev-docs/pointer-input.md` (where a target ends up), `dev-docs/architecture.md` (desktop info is read when needed).
- **Native rebuild:** yes (`just build-native`).
- **Platforms:** all; on Windows the result matches what the system already does with a cursor position on no monitor.
