//! Wayland highlight provider.
//!
//! A highlight is drawn by the runtime itself, as client surfaces on the
//! overlay layer of `zwlr_layer_shell_v1`, on every compositor that offers it,
//! the `PlatynUI` compositor included. A background thread with its own Wayland
//! connection owns those surfaces (`overlay`): they stay for the highlight's
//! duration after the call has returned, and when the runtime ends, the
//! connection closes and the compositor removes them. The frame is the one
//! every platform draws ([`frame_segments`]); this module maps it from desktop
//! coordinates onto the outputs it reaches.

mod overlay;

use std::sync::{Mutex, PoisonError};

use platynui_core::platform::{
    FRAME_GAP, FRAME_THICKNESS, HighlightProvider, HighlightRequest, PlatformError, expand_rect, frame_segments,
};
use platynui_core::types::Rect;

use crate::capabilities::CompositorType;

/// The capability this provider's errors name.
const CAPABILITY: &str = "Wayland highlight";

/// The globals a highlight is drawn with.
const REQUIRED_GLOBALS: [&str; 3] = ["wl_compositor", "wl_shm", "zwlr_layer_shell_v1"];

/// Per-runtime Wayland highlight. The overlay thread starts with the first
/// highlight and stops when the provider is dropped.
#[derive(Default)]
pub struct WaylandHighlightProvider {
    overlay: Mutex<Option<overlay::Overlay>>,
}

impl WaylandHighlightProvider {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl HighlightProvider for WaylandHighlightProvider {
    fn highlight(&self, request: &HighlightRequest) -> Result<(), PlatformError> {
        if request.rects.is_empty() {
            return self.clear();
        }
        let mut slot = self.overlay.lock().unwrap_or_else(PoisonError::into_inner);
        // A thread that lost its connection is replaced, so a lost connection
        // does not end highlighting for the rest of the runtime.
        let overlay = match slot.take() {
            Some(overlay) if overlay.is_running() => overlay,
            _ => overlay::Overlay::start()?,
        };
        let shown = overlay.show(request.rects.clone(), request.duration);
        *slot = Some(overlay);
        shown
    }

    fn clear(&self) -> Result<(), PlatformError> {
        // Without a running overlay nothing is shown, which is all clearing
        // promises: it never started, or its connection is gone and the
        // compositor removed its surfaces.
        let slot = self.overlay.lock().unwrap_or_else(PoisonError::into_inner);
        slot.as_ref().filter(|overlay| overlay.is_running()).map_or(Ok(()), overlay::Overlay::clear)
    }
}

/// An output's area in desktop coordinates: its logical position and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OutputArea {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

impl OutputArea {
    fn rect(self) -> Rect {
        Rect::new(f64::from(self.x), f64::from(self.y), f64::from(self.width), f64::from(self.height))
    }
}

/// A filled rectangle in an output's own coordinates, in whole pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelRect {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

impl PixelRect {
    fn intersection(self, other: Self) -> Option<Self> {
        let (x0, y0) = (self.x.max(other.x), self.y.max(other.y));
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        (x1 > x0 && y1 > y0).then_some(Self { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
    }

    fn offset(self, dx: i32, dy: i32) -> Self {
        Self { x: self.x + dx, y: self.y + dy, ..self }
    }
}

/// The piece of one frame edge that lies on one output: a surface of its own,
/// so a buffer only ever holds an edge, never the frame's transparent inside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Strip {
    /// Where the strip lies, in the output's coordinates.
    pub(crate) area: PixelRect,
    /// Its red pixels, in the strip's own coordinates.
    pub(crate) pixels: Vec<PixelRect>,
}

/// The area the outputs span, which the frames are clipped to.
fn desktop_area(outputs: &[OutputArea]) -> Option<Rect> {
    outputs.iter().map(|output| output.rect()).reduce(|a, b| a.union(&b))
}

/// Each frame's outer bounds, and what is left of them inside the desktop.
fn frame_bounds(rects: &[Rect], desktop: Rect) -> Vec<(Rect, Rect)> {
    rects
        .iter()
        .map(|rect| expand_rect(rect, FRAME_THICKNESS, FRAME_GAP))
        .filter_map(|expanded| expanded.intersection(&desktop).map(|clipped| (expanded, clipped)))
        .collect()
}

/// The frame segments of `rects` in desktop coordinates, clipped to the area
/// the outputs span and dashed where that clipping cut a frame edge.
pub(crate) fn desktop_segments(rects: &[Rect], outputs: &[OutputArea]) -> Vec<Rect> {
    desktop_area(outputs)
        .map_or_else(Vec::new, |desktop| frame_segments(&frame_bounds(rects, desktop), FRAME_THICKNESS))
}

/// The strips that draw the frames of `rects` on `output`: one per frame edge
/// that reaches the output, holding the frame's pixels inside that edge.
pub(crate) fn output_strips(rects: &[Rect], outputs: &[OutputArea], output: OutputArea) -> Vec<Strip> {
    let Some(desktop) = desktop_area(outputs) else { return Vec::new() };
    let pixels = output_pixels(&desktop_segments(rects, outputs), output);
    let t = f64::from(FRAME_THICKNESS);
    let mut strips = Vec::new();
    for (_, clipped) in frame_bounds(rects, desktop) {
        let (x0, y0, width, height) = (clipped.x(), clipped.y(), clipped.width(), clipped.height());
        let edges = [
            Rect::new(x0, y0, width, t),
            Rect::new(x0, clipped.bottom() - t, width, t),
            Rect::new(x0, y0, t, height),
            Rect::new(clipped.right() - t, y0, t, height),
        ];
        for edge in edges {
            let Some(&area) = output_pixels(&[edge], output).first() else { continue };
            let inside = pixels
                .iter()
                .filter_map(|pixel| pixel.intersection(area))
                .map(|pixel| pixel.offset(-area.x, -area.y))
                .collect();
            strips.push(Strip { area, pixels: inside });
        }
    }
    strips
}

/// The parts of `segments` that lie on `output`, in its own coordinates. A
/// segment that crosses the output's edge is cut there; its rest lies on the
/// neighbouring output, so a frame across two outputs has no gap.
pub(crate) fn output_pixels(segments: &[Rect], output: OutputArea) -> Vec<PixelRect> {
    let (left, top) = (f64::from(output.x), f64::from(output.y));
    segments
        .iter()
        .filter_map(|segment| {
            let x0 = to_pixel(segment.x() - left).clamp(0, output.width);
            let x1 = to_pixel(segment.right() - left).clamp(0, output.width);
            let y0 = to_pixel(segment.y() - top).clamp(0, output.height);
            let y1 = to_pixel(segment.bottom() - top).clamp(0, output.height);
            (x1 > x0 && y1 > y0).then_some(PixelRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
        })
        .collect()
}

// `as` saturates, and a coordinate beyond the `i32` range lies off every output.
#[allow(clippy::cast_possible_truncation)]
fn to_pixel(value: f64) -> i32 {
    value.round() as i32
}

/// Whether the compositor offers the globals a highlight is drawn with. The
/// refusal names what is missing and the compositor.
pub(crate) fn require_overlay_globals<'a>(
    interfaces: impl IntoIterator<Item = &'a str>,
    compositor: Option<CompositorType>,
) -> Result<(), PlatformError> {
    let offered: Vec<&str> = interfaces.into_iter().collect();
    let missing: Vec<&str> = REQUIRED_GLOBALS.into_iter().filter(|global| !offered.contains(global)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let which = compositor.map_or_else(|| "undetected".to_owned(), |compositor| compositor.to_string());
    Err(PlatformError::CapabilityUnavailable {
        capability: CAPABILITY,
        details: Some(format!(
            "the compositor ({which}) offers no {}; a highlight is drawn as an overlay surface of the layer shell \
             (zwlr_layer_shell_v1)",
            missing.join(", ")
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: (i32, i32) = (1920, 1080);

    fn output(x: i32, y: i32) -> OutputArea {
        OutputArea { x, y, width: FULL_HD.0, height: FULL_HD.1 }
    }

    fn px(x: i32, y: i32, width: i32, height: i32) -> PixelRect {
        PixelRect { x, y, width, height }
    }

    /// The pixels of the frame around `rect` on each of `outputs`.
    fn frame_on(rect: Rect, outputs: &[OutputArea]) -> Vec<Vec<PixelRect>> {
        let segments = desktop_segments(&[rect], outputs);
        outputs.iter().map(|output| output_pixels(&segments, *output)).collect()
    }

    // ── The desktop-to-output mapping (spec: *Highlights are drawn on the
    //    overlay layer*) ─────────────────────────────────────────────────

    #[test]
    fn a_frame_on_one_output_keeps_its_desktop_position() {
        let frame = frame_on(Rect::new(100.0, 100.0, 200.0, 50.0), &[output(0, 0)]);
        assert_eq!(
            frame,
            [vec![px(96, 96, 208, 3), px(96, 151, 208, 3), px(96, 96, 3, 58), px(301, 96, 3, 58)]],
            "a 3 px frame 1 px outside the rectangle, from (96, 96) to (303, 153)"
        );
    }

    #[test]
    fn a_frame_across_two_outputs_is_cut_at_their_shared_edge_without_a_gap() {
        // The frame spans 1796..2044 horizontally; the outputs meet at 1920.
        let frame = frame_on(Rect::new(1800.0, 100.0, 240.0, 50.0), &[output(0, 0), output(1920, 0)]);
        assert_eq!(frame[0], [px(1796, 96, 124, 3), px(1796, 151, 124, 3), px(1796, 96, 3, 58)]);
        assert_eq!(frame[1], [px(0, 96, 124, 3), px(0, 151, 124, 3), px(121, 96, 3, 58)]);
        // Solid, not dashed: the shared edge is inside the desktop, not its edge.
        let left_part_ends = 1796 + frame[0][0].width;
        let right_part_starts = 1920 + frame[1][0].x;
        assert_eq!(left_part_ends, right_part_starts, "no gap and no overlap at the shared edge");
    }

    #[test]
    fn an_output_at_a_negative_position_maps_to_its_own_origin() {
        let left = output(-1920, 0);
        let frame = frame_on(Rect::new(-100.0, 100.0, 50.0, 50.0), &[left, output(0, 0)]);
        assert_eq!(frame[0], [px(1816, 96, 58, 3), px(1816, 151, 58, 3), px(1816, 96, 3, 58), px(1871, 96, 3, 58)]);
        assert!(frame[1].is_empty(), "the frame does not reach the right output: {:?}", frame[1]);
    }

    #[test]
    fn a_frame_cut_at_the_desktop_edge_is_dashed() {
        let frame = frame_on(Rect::new(0.0, 0.0, 100.0, 50.0), &[output(0, 0)]);
        let top: Vec<_> = frame[0].iter().filter(|r| r.y == 0 && r.height == 3).collect();
        assert!(top.len() > 1, "the clipped top edge is dashed: {:?}", frame[0]);
        assert_eq!(top[0], &px(0, 0, 8, 3));
    }

    #[test]
    fn a_rectangle_outside_every_output_draws_nothing() {
        assert_eq!(frame_on(Rect::new(5000.0, 5000.0, 10.0, 10.0), &[output(0, 0)]), [Vec::<PixelRect>::new()]);
    }

    // ── The strips ──────────────────────────────────────────────────────

    /// Which pixels of an output are red, from pixel rectangles placed at
    /// `(dx, dy)`.
    fn paint(canvas: &mut std::collections::BTreeSet<(i32, i32)>, pixels: &[PixelRect], (dx, dy): (i32, i32)) {
        for rect in pixels {
            for y in rect.y..rect.y + rect.height {
                for x in rect.x..rect.x + rect.width {
                    canvas.insert((x + dx, y + dy));
                }
            }
        }
    }

    #[test]
    fn the_strips_draw_exactly_the_frame() {
        let pair = [output(0, 0), output(1920, 0)];
        let cases: [(&[Rect], &[OutputArea]); 4] = [
            (&[Rect::new(100.0, 100.0, 200.0, 50.0)], &pair[..1]),
            (&[Rect::new(1800.0, 100.0, 240.0, 50.0)], &pair),
            (&[Rect::new(0.0, 0.0, 100.0, 50.0)], &pair[..1]),
            (&[Rect::new(100.0, 100.0, 200.0, 50.0), Rect::new(150.0, 120.0, 40.0, 300.0)], &pair[..1]),
        ];
        for (rects, outputs) in cases {
            let segments = desktop_segments(rects, outputs);
            for output in outputs {
                let mut frame = std::collections::BTreeSet::new();
                paint(&mut frame, &output_pixels(&segments, *output), (0, 0));
                let mut strips = std::collections::BTreeSet::new();
                for strip in output_strips(rects, outputs, *output) {
                    paint(&mut strips, &strip.pixels, (strip.area.x, strip.area.y));
                }
                assert_eq!(strips, frame, "{rects:?} on {output:?}");
            }
        }
    }

    #[test]
    fn a_frame_becomes_four_thin_strips() {
        let strips = output_strips(&[Rect::new(100.0, 100.0, 200.0, 50.0)], &[output(0, 0)], output(0, 0));
        let areas: Vec<_> = strips.iter().map(|strip| strip.area).collect();
        assert_eq!(areas, [px(96, 96, 208, 3), px(96, 151, 208, 3), px(96, 96, 3, 58), px(301, 96, 3, 58)]);
        assert_eq!(
            strips[0].pixels,
            [px(0, 0, 208, 3), px(0, 0, 3, 3), px(205, 0, 3, 3)],
            "the top strip, corners included"
        );
    }

    #[test]
    fn a_frame_across_two_outputs_gets_strips_on_each() {
        let pair = [output(0, 0), output(1920, 0)];
        let rect = [Rect::new(1800.0, 100.0, 240.0, 50.0)];
        let left: Vec<_> = output_strips(&rect, &pair, pair[0]).iter().map(|strip| strip.area).collect();
        let right: Vec<_> = output_strips(&rect, &pair, pair[1]).iter().map(|strip| strip.area).collect();
        assert_eq!(left, [px(1796, 96, 124, 3), px(1796, 151, 124, 3), px(1796, 96, 3, 58)]);
        assert_eq!(right, [px(0, 96, 124, 3), px(0, 151, 124, 3), px(121, 96, 3, 58)]);
    }

    // ── The availability decision (spec: *Highlighting without a layer
    //    shell is unavailable*) ────────────────────────────────────────

    #[test]
    fn a_compositor_with_a_layer_shell_can_highlight() {
        let globals = ["wl_compositor", "wl_shm", "wl_output", "zwlr_layer_shell_v1"];
        assert!(require_overlay_globals(globals, Some(CompositorType::KWin)).is_ok());
    }

    #[test]
    fn a_compositor_without_a_layer_shell_reports_unavailable_naming_both() {
        let globals = ["wl_compositor", "wl_shm", "wl_output", "xdg_wm_base"];
        let err = require_overlay_globals(globals, Some(CompositorType::Mutter)).unwrap_err();
        assert!(matches!(err, PlatformError::CapabilityUnavailable { capability: "Wayland highlight", .. }), "{err}");
        let message = err.to_string();
        assert!(message.contains("zwlr_layer_shell_v1"), "names the layer shell: {message}");
        assert!(message.contains("Mutter"), "names the compositor: {message}");
    }

    #[test]
    fn an_undetected_compositor_without_a_layer_shell_is_named_as_undetected() {
        let err = require_overlay_globals(["wl_compositor", "wl_shm"], None).unwrap_err();
        assert!(err.to_string().contains("undetected"), "{err}");
    }

    #[test]
    fn clearing_without_a_highlight_shown_succeeds() {
        // No overlay was ever started, so no Wayland connection is needed; its
        // postcondition — nothing is shown — holds.
        assert!(WaylandHighlightProvider::new().clear().is_ok());
        assert!(WaylandHighlightProvider::new().highlight(&HighlightRequest::from_rects(Vec::new())).is_ok());
    }
}
