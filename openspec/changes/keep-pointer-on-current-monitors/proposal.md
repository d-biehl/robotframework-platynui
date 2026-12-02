# Proposal

## Why

A pointer target is clamped to the desktop's bounding rectangle, but on a desktop whose monitors are offset from each other that rectangle contains areas no monitor covers. On the maintainer's niri desktop, a rotated monitor on the left is 3072 tall, while the two landscape monitors next to it start 465 lower and are only 1728 tall, so the strips above and below them are inside the rectangle and on no screen. A target there is passed on unchanged: niri puts the pointer there, where it is invisible and a click reaches nothing, without an error or a warning. A path move between two monitors can cross such a strip on its way.

The rectangle is also stale. The runtime reads desktop info once, when it is created, and keeps it: the pointer clamps against it and the desktop element reports it, although every platform reads its monitors fresh on each call and Wayland updates them while the session runs. A monitor plugged in, removed or rescaled during a run leaves both behind.

## What Changes

- **A pointer target lands on a monitor.** A target on no monitor moves to the nearest pixel of one. The same holds for a drag's start and end. A desktop without monitor information (the fallback desktop of a runtime without a platform) keeps clamping to its bounds.
- **A path move goes round gaps.** The monitors are taken as one connected area. Where a path runs on monitors it is unchanged. Where it would run through an area no monitor covers between two monitors that touch, it goes over their shared edge instead. The rule is the runtime's own and the same on every platform; no platform's way of handling a pointer on no monitor is relied on or imitated. Monitors that do not touch get no routing of their own: the path between them stays as it is, and only the target is kept on a monitor.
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
- `wayland-desktop-coordinates`: the requirement "A pointer move lands at the requested desktop point" keeps a target on no monitor on the nearest monitor instead of clamping it to the desktop bounds; its scenarios are unchanged.

## Impact

- **Rust, `crates/runtime`:**
  - `pointer.rs`: the pointer engine clamps targets and drag ends to the nearest monitor, routes a path's off-screen stretches between touching monitors over their shared edge, and takes the monitors along with the bounds;
  - `runtime/input.rs`: every pointer action reads current desktop info;
  - `runtime/desktop.rs` and `runtime/window.rs`: the desktop element and `desktop_info()` read the platform on demand, keeping the last known info for a failed read.
- **Rust, `crates/platform-mock`:** a hook that replaces and resets the mock monitors.
- **Rust, callers of `Runtime::desktop_info()`:** `crates/cli` (`info`), `packages/native` (`Runtime.desktop_info`).
- **Python / Robot Framework:** no API change. A BareMetal mock suite covers targets in the mock desktop's gaps.
- **Tests:**
  - unit tests for the nearest-monitor clamp and for paths across shared edges, around gaps, between monitors touching at a corner, and between monitors that do not touch;
  - a runtime test with the mock hook for a changing layout;
  - the mock suite;
  - a CI check against a headless PlatynUI compositor whose outputs leave a gap;
  - an X11 acceptance check with RandR monitors that leave a gap (`xrandr --setmonitor` under Xvfb).
- **Docs:** `dev-docs/pointer-input.md` (where a target ends up and how a path gets from one monitor to another), `dev-docs/architecture.md` (desktop info is read when needed).
- **Native rebuild:** yes (`just build-native`).
- **Platforms:** all; on Windows the result matches what the system already does with a cursor position on no monitor.
