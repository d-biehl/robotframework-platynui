# Design

## Context

See proposal.md for the motivation and `specs/wayland-desktop-coordinates/spec.md` for the requirements.

**Verified in the code (2026-11-29):**
- `WaylandDesktopInfo` (`crates/platform-linux-wayland/src/desktop/mod.rs:67-110`) builds each monitor from `compute_physical_positions` (`:139-212`) and `OutputInfo::physical_width`/`physical_height` (`desktop/output_info.rs:64-73`). The positions propagate physical sizes along flush neighbours; on an axis without one, the logical position is used as is (`:202-208`). These two helpers have no other callers in the crate.
- `OutputInfo::effective_x`/`effective_y`/`effective_width`/`effective_height` (`desktop/output_info.rs:52-91`) already give the logical geometry from `xdg_output`, with a `wl_output` fallback (position from `geometry`, size from the current mode divided by the integer scale). `effective_scale` (`:100-120`) gives the fractional scale.
- `VirtualInputBackend` (`input/virtual_input.rs`) records the current mode of every `wl_output` it sees into one `output_width`/`output_height` pair (`:505-523`), so the last output wins. It reads them once at `connect` (`:173-178`) and never dispatches its queue again. `pointer_move_to` sends `motion_absolute(x, y, output_width, output_height)` with the target rounded down to whole pixels (`:295-320`). It creates an unbound pointer (`create_virtual_pointer`, `:123-125`).
- The rest of the backend is already logical:
  - `input/eis.rs:270` sends the desktop point as is, and the PlatynUI compositor reads EI absolute positions as global logical coordinates (`apps/wayland-compositor/src/eis.rs:166-167`);
  - the highlight overlay places its strips from `effective_x`/`effective_y` (`highlight/overlay.rs`, `output_areas`);
  - `screenshot.rs` scales a region by the compositor's scale before cropping the physical frame;
  - the PlatynUI compositor reports window and output geometry in logical coordinates (`control.rs`, `status`).
- How an unbound virtual pointer's `motion_absolute` is mapped:
  - **niri** (commit 1bfaa833, `src/input/mod.rs`, `on_pointer_motion_absolute`): `(x / x_extent, y / y_extent)` over `global_bounding_rectangle()`, the logical union of all outputs. A pointer bound to an output is mapped over that output, through the output's transform (`compute_absolute_location`).
  - **sway**: `cursor.c:342`, `wlr_cursor_absolute_to_layout_coords`, over the layout box unless the device is mapped to an output.
  - **the PlatynUI compositor**: `handlers/virtual_pointer.rs:43-53`, over `combined_output_geometry()` unless the device has an output.
- The runtime's pointer engine clamps every target to the desktop bounds (`crates/runtime/src/pointer.rs:538-552`), to the right and bottom edges inclusive.
- The PlatynUI compositor lays out `--outputs N --scale S` in logical coordinates, each output `width/S × height/S` and tiled without gaps (`apps/wayland-compositor/src/multi_output.rs:42-82`).

**Assumed, not verified here:** the RemoteDesktop portal on Mutter and KWin hands out an EIS connection whose absolute regions are logical; the portal path goes through `input/eis.rs` (`portal.rs`, `connect_via_portal`). No CI runner offers a portal session.

## Goals / Non-Goals

**Goals:**
- One desktop coordinate system on Wayland, the compositor's logical layout, for everything the backend reports and acts on.
- Pointer moves land where they are aimed on scaled, rotated and offset multi-output layouts, with every input backend.

**Non-Goals:**
- Element bounds under compositors without a window-position source; they stay window-relative until `add-niri-cosmic-window-backends` and its successors.
- Binding the virtual pointer to an output (D3).
- Sharper rendering on scaled outputs; this change only fixes positions.

## Decisions

### D1 — Wayland's desktop unit is the compositor's logical layout

Every Wayland position is a point in the compositor's logical layout. Monitors keep their effective scale in desktop info, so a caller who needs physical pixels of one monitor can still compute them.
- *Rejected:* physical pixels, as on Windows. Wayland has no global physical layout: the compositor places outputs in logical space, so a physical layout has to be invented by stretching neighbours, which is what produced the mixed units. Every source would then need converting per monitor (toolkit bounds, compositor geometry, EIS regions, the layer shell), and a mixed-scale layout has no consistent answer.

### D2 — Desktop info reads the logical geometry directly

Each monitor's bounds are `(effective_x, effective_y, effective_width, effective_height)`, and the desktop bounds are their union. `compute_physical_positions`, `ranges_overlap` and the `physical_*` accessors go, since nothing else uses them. The monitor's id, name, primary flag and scale factor are unchanged.

### D3 — The virtual pointer maps onto the logical layout, unbound

`pointer_move_to` reads the current outputs from the backend's shared output list (`crate::desktop::outputs()`, which the main event loop keeps current), takes their logical bounding box, and sends:

- `x = round((target.x − box.x) × K)` and `x_extent = box.width × K`;
- `y = round((target.y − box.y) × K)` and `y_extent = box.height × K`;
- with `K = 256`, so a point keeps its fractional part to 1/256 of a logical pixel, while the extents stay far inside `u32` for any real layout (65535 × 256 < 2³²).

A target left of or above the box is sent as `0`. One right of or below it is sent as the extent: the runtime has already clamped it to the desktop bounds, which are the same box. The mapping is a pure function of the target and the outputs, so it is unit-tested apart from the protocol.

The backend's own `wl_output` listener and its `output_width`/`output_height` go: they described one output, and were never updated after `connect`.
- *Rejected:* binding a pointer per output (`create_virtual_pointer_with_output`) and sending output-relative positions. niri passes such a position through the output's transform and sway does not, so a rotated output would need a compositor-specific correction.
- *Rejected:* `K = 1`. It rounds every target to a whole logical pixel, which at scale 2 is two physical pixels.

### D4 — A full socket is waited out, not reported

Every request the virtual-input backend sends goes out with a non-blocking `flush` on its own connection. When the compositor has not read the backend's earlier messages yet, the kernel refuses more and the flush reports `WouldBlock`. wayland-client keeps the unsent data and sends it on the next flush (`wayland-backend` `rs/socket.rs`, `flush`), so this is a reason to wait, not an error; the backend, however, failed the whole action with it (`virtual pointer flush: Resource temporarily unavailable`, seen on the maintainer's niri desktop during a pointer move). A pointer move consists of many small steps, and the kernel charges each unread message far more than its size, so a compositor that is busy for a moment fills the socket quickly.

The backend therefore sends through one function. While the flush reports `WouldBlock`, it polls the connection for writability for at most one second in total. If the compositor has sent events in the meantime, it reads and drops them, so the compositor is never held up writing to a client that does not read. Every other error, and a socket that is still full after the second, fails the action as before. The retry logic is a function of its own over a flush and a wait, so it is unit-tested without a compositor.
- *Rejected:* a blocking socket. The connection is shared with the event queue, which `wayland-client` reads non-blockingly.
- *Rejected:* sending fewer steps. The pacing of a move is the pointer engine's, and any burst can meet a busy compositor.

### D5 — The other devices stay as they are

EIS, the highlight overlay, screenshots and the PlatynUI window manager already use logical coordinates (see Context). This change does not touch them, but the CI test checks the highlight against desktop info on a scaled layout, so the contract is held end to end.

### D6 — The planned contract names the unit per platform

`verify-display-scaling` plans the capability `desktop-coordinate-contract`, whose first requirement demands physical pixels and forbids logical coordinates on every platform. Its wording changes to absolute desktop coordinates in the platform's unit: physical pixels on Windows and X11, and the compositor's logical layout on Wayland, pointing to `wayland-desktop-coordinates`. The per-monitor requirement there applies where the unit is physical; on Wayland the logical layout already spans all monitors. The change's proposal and design say the same. That change is not yet archived, so its delta spec is revised in place and no main spec is modified here.

### D7 — How it is tested

- **Unit tests:**
  - desktop info over output data: the maintainer's three-output layout (offset, rotated, scale 1.25), a layout with a negative origin, and an output without `xdg_output`;
  - the virtual-pointer mapping: targets on each output of that layout, a target at the box's origin and at its far corner, a negative-origin layout, and the fractional part kept by `K`;
  - the full-socket retry: a flush that succeeds after reporting a full socket twice, another error failing at once without a wait, and a socket that stays full past the timeout.
- **CI test against the PlatynUI compositor:**
  - it lives in the crate, because the virtual-pointer backend and its trait are crate-private;
  - it uses the pattern of `tests/highlight_overlay_tests.rs`: the crate's test binary runs as the child of a headless compositor with `--outputs 2 --scale 1.25`;
  - the child compares desktop info with the compositor's `status` outputs, moves the pointer through the virtual-pointer backend and through the bundle's pointer device, and reads `get_pointer_position` over the control socket after each move;
  - it sends a burst of 3000 virtual-pointer moves without a pause and checks that all succeed and the last one lands;
  - it highlights the second monitor's inset bounds and checks the frame in a screenshot, at the output's scale.
- **Manual check:** on the maintainer's niri desktop, the points of the spec's niri scenario.

## Risks / Trade-offs

- **[Callers that stored Wayland desktop-info numbers from a scaled session see different values]** → Those values mixed physical and logical units, and pointer moves and highlights never used them. The proposal marks this as BREAKING for Wayland at scales other than 1.
- **[A highlight's frame on a fractionally scaled output is resampled]** → The screenshot check in D6 tests a strongly red pixel in the middle of the frame line, not exact edges.
- **[Compositors that do not map an unbound virtual pointer over the whole layout]** → niri, sway (wlroots) and the PlatynUI compositor do; Hyprland is wlroots-derived and assumed to. A compositor that maps over one output would land the pointer wrong on multi-output layouts, as today; the niri check and the existing input diagnostics name the selected backend.
- **[Gaps in the layout]** → A point inside the bounding box but on no output is sent as it is; the compositor decides where the pointer goes, as with any other client.

## Migration Plan

- **Kind of change:** behavioral on Wayland at scales other than 1 (desktop info numbers, pointer landing). Additive nowhere else.
- **Native rebuild:** yes (`just build-native`).
- **Rollback:** revert the change; no stored state or protocol depends on it.
