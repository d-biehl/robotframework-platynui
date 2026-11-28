# Design

## Context

See proposal.md for the motivation and `specs/wayland-highlight-overlay/spec.md` for the requirements.

**Today (verified in the code):**
- `WaylandHighlightProvider` (`crates/platform-linux-wayland/src/highlight.rs`) refuses every compositor but the PlatynUI one. It sends `show_highlight` or `clear_highlight` over the control socket; clearing succeeds everywhere.
- The PlatynUI compositor draws that frame itself (`apps/wayland-compositor/src/highlight.rs:6-17`): red, 3 px, 1 px gap, dashed (8 on, 4 off) where clipped at the output.
- The X11 backend draws the same frame with override-redirect windows on its own connection in a background thread (`crates/platform-linux-x11/src/highlight.rs`). It builds the frame with `expand_rect` (`:294`) and `frame_segments` (`:326`); Windows uses the same 3 px and 1 px (`crates/platform-windows/src/highlight.rs:251-252`).
- `HighlightRequest` (`crates/core/src/platform/highlight.rs:8`) carries rectangles in desktop coordinates and an optional duration.
- The CLI keeps its process alive for the duration (`crates/cli/src/commands/highlight.rs:68-72`). BareMetal keeps one runtime per library instance, so its overlay thread lives as long as the suite.
- The PlatynUI compositor offers `zwlr_layer_shell_v1` (`apps/wayland-compositor/src/state.rs:450`). It renders overlay-layer surfaces on top of everything (`render.rs:95`), so its screenshots include them. It can create several virtual outputs (`--outputs`, `src/lib.rs:146`).
- The platform crate already depends on `wayland-protocols-wlr` with the `client` feature, and reads output logical positions from `zxdg_output_v1` (`desktop/output_info.rs:24-27`).

## Goals / Non-Goals

**Goals:**
- One highlight implementation for every Wayland compositor with a layer shell, CI-tested against the PlatynUI compositor.
- The same frame on X11 and Wayland from one geometry implementation.

**Non-Goals:**
- Mutter: no client-side overlay exists there, and the highlight stays unavailable.
- Sharp frames on fractional or HiDPI scales (see Risks).
- Removing the compositor's `show_highlight` command.
- Placing elements correctly under foreign compositors. That depends on their window bounds (change `add-niri-cosmic-window-backends`). A highlight frames whatever desktop rectangles it is given.

## Decisions

### D1 — An overlay thread with its own Wayland connection

`WaylandHighlightProvider` owns a background thread with its own connection, like the X11 provider. The first highlight starts it, and dropping the provider stops it.

On that connection the thread binds:
- `wl_compositor`, `wl_shm` and `zwlr_layer_shell_v1`;
- the outputs with `zxdg_output_v1`.

`highlight()` and `clear()` send it a command and wait for its acknowledgement. A failure (no layer shell, a lost connection) therefore reaches the caller as an error, and a surface error does not vanish in the thread. Availability is decided from the bound globals, not from the compositor's identity.
- *Rejected:* drawing on the caller's thread. The surfaces must be kept and redrawn after the call returns, for the duration, and replaced by later calls.

### D2 — One surface per frame edge and output

Every frame edge gets one layer surface on each output it reaches, just as large as the edge's part on that output. Each surface has:
- the overlay layer and the namespace `platynui-highlight`;
- an anchor at the output's top-left corner, a size of its own, and margins that place it;
- exclusive zone `-1`, so the margins are measured from the output's edges and other surfaces' zones do not shift it;
- no keyboard interactivity, and an empty input region.

Each buffer is a transparent `ARGB8888` `wl_shm` buffer of the strip's size, with the frame's pixels inside that strip drawn in red; at corners the strips overlap, and both draw the corner. Segments are translated from desktop to output coordinates by subtracting the output's logical position. A strip that crosses an output edge is cut there and continues on the neighbour, so a rectangle across two outputs is framed without a gap. A buffer therefore only ever holds an edge, about 6 KB for a frame around a 200×50 element and about 70 KB for one around a full-HD window.
- *Rejected:* one surface over the whole output, anchored to all four edges. It needs no margins, but its buffer is as large as the output (8 MB at 1920×1080, 33 MB at 3840×2160), almost all of it transparent, and the compositor keeps a texture of the same size.
- *Rejected:* one surface per frame, as large as the frame. Its buffer still holds the frame's transparent inside, which for a frame around a window is as large as the window.
- *Rejected:* a single-pixel buffer (`wp_single_pixel_buffer_v1`) stretched with `wp_viewporter`. It needs two more protocols on every compositor for a saving that no longer matters.
- *Rejected:* `tiny-skia` for drawing. Axis-aligned filled rectangles are a few loops over the buffer.

Margins with exclusive zone `-1` are measured from the output's edges by the protocol, and wlroots, KWin and smithay (and with it niri and cosmic-comp) apply them so; checked with pixels on the PlatynUI compositor and on sway 1.12.

### D3 — The frame geometry moves into `platynui-core`

`expand_rect` and `frame_segments` move from `crates/platform-linux-x11/src/highlight.rs` to `crates/core/src/platform/highlight.rs`. They stay pure functions over `Rect`, with the existing constants (3 px, 1 px, dash 8/4). The X11 provider calls them from there with unchanged output; its tests move with them. The Wayland overlay uses the same functions with the desktop bounds as the clip area.
- *Rejected:* a third copy. The compositor keeps its own, because it renders with smithay elements and does not depend on `platynui-core`.

### D4 — Duration, replacement and lifetime

- **Replacement.** A new highlight replaces the surfaces' content: surfaces for outputs no longer reached are destroyed, and the remaining ones are redrawn.
- **Duration.** The thread keeps a deadline for it and destroys all surfaces when it passes, unless a newer highlight replaced it.
- **Clearing.** `clear()` destroys all surfaces at once, and always succeeds: when the overlay thread never started or no layer shell exists, there is nothing to clear.
- **Lifetime.** When the runtime ends, the connection closes and the compositor removes the surfaces, so a highlight never outlives its runtime.
- **Ownership.** The surfaces belong to the runtime's connection, so only that runtime can replace or clear them, as on X11. Under the PlatynUI compositor, `platynui-cli highlight --clear` in a new process used to clear another process's frame through the control socket; it now has nothing to clear there.

### D5 — The platform stops calling `show_highlight`

`WaylandHighlightProvider` no longer reads the compositor type and no longer calls the control socket. The compositor's `show_highlight` and `clear_highlight` stay for `platynui-wayland-compositor-ctl` and other clients. The identification-based gate for highlights in `capabilities.rs` goes away. The protocol gate replaces it with the same error shape: unavailable, naming the capability and the compositor.

Because the highlight no longer needs the control channel, a session identified as PlatynUI whose control socket is unusable now draws highlights instead of failing them. The `wayland-compositor-detection` scenario for that session drops the highlight from the operations that fail by name, and the PID-namespace test expects the highlight to succeed.

### D6 — How it is tested

- **Unit tests:**
  - the moved geometry with the X11 cases;
  - the desktop-to-output mapping, including the cut at a shared edge;
  - the availability decision over a list of globals.
- **Integration test in the platform crate:**
  - starts a headless PlatynUI compositor with two outputs directly, not through the sidecar harness, which needs unprivileged user namespaces and therefore only runs on request;
  - runs its own test binary as the compositor's child program (`--exit-with-child`), so the child inherits the ready session's environment;
  - the child builds the Wayland platform bundle in-process, highlights, replaces and clears through its highlight provider, and captures through its screenshot provider. One process is needed because a highlight belongs to the runtime that drew it (D4), so separate CLI invocations could neither replace nor clear it;
  - checks frame pixels for the spec's rectangles, their absence after the duration and after clearing, and the replacement;
  - the outer test checks the compositor's exit code and that its log shows a layer surface mapped in the `platynui-highlight` namespace. The compositor does not log control commands, so this is the evidence that a client surface drew the frame and not the compositor's own overlay.
- **Compositor-lane acceptance tests (egui):** a click through a highlighted button, and typing into a focused field while its window is highlighted.

## Risks / Trade-offs

- **[A highlight of many rectangles makes many surfaces]** (four per rectangle and output) → Each is tiny, and they exist only while the highlight is shown.
- **[On scaled outputs the strips are drawn at logical size and scaled by the compositor, so the frame may look soft]** → It is a highlight, not a measurement. `wp_viewporter` or `wp_fractional_scale_v1` can sharpen it later without changing behavior.
- **[A compositor may restrict the overlay layer or reorder it]** → A refused surface surfaces as an error through D1's acknowledgement. KWin, niri and cosmic-comp accept overlay surfaces from ordinary clients (their panels and launchers use them).
- **[Screenshots taken while a highlight is shown include the frame]** → This was already true with the compositor-drawn frame. Tests that compare screenshots clear first, as before.
- **[The X11 refactor could change X11 frames]** → The moved functions keep their tests and constants, and the X11 lanes run unchanged.

## Migration Plan

- **Kind of change:** behavioral for the PlatynUI compositor (a client surface draws the frame instead of the compositor, with the same look), additive for other compositors (highlights start working).
- **Native rebuild:** yes (`just build-native`). No Python or Robot Framework API change.
- **Rollback:** revert the change. The compositor still has `show_highlight`, so restoring the old provider needs no compositor change.
