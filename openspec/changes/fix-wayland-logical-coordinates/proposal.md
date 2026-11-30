# Proposal

## Why

Under Wayland, PlatynUI does not use one desktop coordinate system. On a desktop with several outputs and a scale other than 1, desktop info reports the monitors at the wrong place, and a pointer move through the virtual pointer lands somewhere else. On the maintainer's niri desktop (three outputs at scale 1.25), `platynui-cli pointer move --point 100,20` lands at logical (205, 28), and any target right of about x = 1900 cannot be reached at all.

`dev-docs/architecture.md` requires a single desktop coordinate system for every position. Most of the Wayland backend already uses the compositor's logical layout: the EIS pointer, the highlight overlay, screenshots and the PlatynUI compositor's window geometry. Two parts do not:

- **Desktop info** (`desktop/mod.rs`) reports physical pixels. It derives them by stretching each monitor along the edges of its neighbours, and on an axis without a neighbour it falls back to the logical value. The result mixes units: on the maintainer's desktop, HDMI-A-1 is reported at (2160, 465), with x in physical pixels and y in logical ones.
- **The virtual-input pointer** (`input/virtual_input.rs`), used on wlroots-based compositors and niri, sends `motion_absolute` with the current mode of one output as the extent. niri, sway and the PlatynUI compositor map an unbound virtual pointer over the logical bounding box of all outputs, so the pointer lands at the requested point only on a desktop with one unscaled output.

The maintainer decided on 2026-11-29 that Wayland desktop coordinates are the compositor's logical layout, the unit toolkits, AT-SPI, compositor IPC, EIS and the layer shell already use.

## What Changes

- **Wayland desktop coordinates are logical.** Every position the Wayland backend reports or acts on is a point in the compositor's logical layout. This is Wayland's desktop unit, just as physical pixels are on Windows and X11.
- **Desktop info reports logical monitors.** Each monitor's bounds are its logical position and size from `xdg_output`, and the desktop bounds are their union. The scale factor stays the monitor's effective scale. The physical-position derivation goes.
- **The virtual pointer aims at the logical layout.** A pointer move sends its target relative to the logical bounding box of all outputs, with that box as the extent, multiplied by a fixed factor so the point keeps its fractional part. The pointer stays unbound: niri applies an output's transform to a pointer bound to that output and sway does not, so binding would make rotated outputs depend on the compositor.
- **The desktop coordinate contract planned in `verify-display-scaling` names the unit per platform.** Its requirement says "physical pixels" everywhere and forbids logical coordinates. It becomes: absolute desktop coordinates in the platform's unit, physical pixels on Windows and X11 and the compositor's logical layout on Wayland. That change's delta spec, proposal and design are updated alongside this one.
- **BREAKING (Wayland, scale other than 1):** desktop info and the desktop root's `Bounds` change from physical to logical numbers. They were wrong before: the monitor positions mixed units, and nothing else on Wayland used physical pixels. At scale 1 nothing changes.

## Capabilities

### New Capabilities

- `wayland-desktop-coordinates`: which coordinate system the Wayland backend uses, how desktop info describes the monitors in it, and that every device (pointer backends, highlight, screenshot) acts on the same coordinates, on any layout of scaled, rotated and offset outputs.

### Modified Capabilities

None among the main specs. The contract this change refines, `desktop-coordinate-contract`, is still planned in the open change `verify-display-scaling`; its delta spec is revised there instead.

## Impact

- **Rust, `crates/platform-linux-wayland`:**
  - `desktop/mod.rs`: logical monitor and desktop bounds; `compute_physical_positions` and its edge propagation go.
  - `desktop/output_info.rs`: `physical_width`/`physical_height` go if nothing else uses them.
  - `input/virtual_input.rs`: the motion mapping uses the logical layout of all outputs instead of one output's mode.
  - Unchanged, but checked against the contract: `input/eis.rs` (libei regions are logical), `highlight.rs` and `highlight/overlay.rs` (logical output areas), `screenshot.rs` (region scaled by the compositor's scale), `window_manager/platynui_ipc.rs` (compositor geometry is logical).
- **Rust, `crates/runtime`:** no code change. The pointer engine clamps targets to the desktop bounds, which become logical and therefore match the targets.
- **Python / Robot Framework:** no API change. Under Wayland at a scale other than 1, desktop info and the desktop's `Bounds` report different (correct) numbers.
- **Tests:**
  - unit tests for logical desktop info on offset, rotated and scaled layouts, and for the virtual-pointer mapping;
  - a CI test against a headless PlatynUI compositor with two outputs at scale 1.25 that checks desktop info against the compositor's own output geometry and pointer moves through both backends against its reported pointer position;
  - a manual check on niri.
- **Docs:** `dev-docs/platform-linux-wayland.md` (desktop info, input, the coordinate rule) and the platform notes in `dev-docs/architecture.md` §10.
- **Planning:** `openspec/changes/verify-display-scaling` (its delta spec, proposal and design name the unit per platform).
- **Native rebuild:** yes (`just build-native`).
- **Platforms:** Linux Wayland only. Windows, X11 and macOS keep their coordinates.
