use crate::platform::PlatformError;
use crate::types::Rect;
use std::time::Duration;

/// Request structure describing one or more regions that should be highlighted on screen.
#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct HighlightRequest {
    /// One or more bounding boxes in desktop coordinates.
    pub rects: Vec<Rect>,
    /// Optional duration that the highlight should stay visible before it
    /// disappears automatically.
    pub duration: Option<Duration>,
}

impl HighlightRequest {
    /// Create a request for a single rectangle.
    pub fn new(bounds: Rect) -> Self {
        Self { rects: vec![bounds], duration: None }
    }

    /// Create a request for multiple rectangles.
    pub fn from_rects(rects: Vec<Rect>) -> Self {
        Self { rects, duration: None }
    }

    pub fn with_duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    /// Iterate the rectangles in this request.
    pub fn rects(&self) -> impl Iterator<Item = &Rect> {
        self.rects.iter()
    }
}

/// Width of a highlight frame, in pixels.
pub const FRAME_THICKNESS: i32 = 3;
/// Space between a highlighted rectangle and its frame, in pixels.
pub const FRAME_GAP: i32 = 1;
/// Length of a dash on a clipped frame edge, in pixels.
const DASH_LEN: f64 = 8.0;
/// Space between two dashes on a clipped frame edge, in pixels.
const DASH_GAP: f64 = 4.0;

/// The outer bounds of the frame drawn around `rect`: `rect` grown by
/// `thickness + gap` on every side.
pub fn expand_rect(rect: &Rect, thickness: i32, gap: i32) -> Rect {
    let grow = f64::from(thickness) + f64::from(gap);
    Rect::new(rect.x() - grow, rect.y() - grow, rect.width() + 2.0 * grow, rect.height() + 2.0 * grow)
}

/// The filled rectangles that draw the frames of `pairs`.
///
/// Each pair is a frame's outer bounds (see [`expand_rect`]) and the part of
/// them left after clipping to the drawable area. Every frame is drawn along
/// the edges of its clipped part, `thickness` pixels wide. An edge the clipping
/// moved inwards is dashed, so a frame cut off at the edge of the desktop
/// still shows that it continues beyond it.
#[must_use]
pub fn frame_segments(pairs: &[(Rect, Rect)], thickness: i32) -> Vec<Rect> {
    let t = f64::from(thickness);
    let mut segments = Vec::new();
    for (expanded, clipped) in pairs {
        if clipped.is_empty() {
            continue;
        }
        let (x0, y0, x1, y1) = (clipped.x(), clipped.y(), clipped.right(), clipped.bottom());
        let top = clipped.y() > expanded.y();
        let bottom = clipped.bottom() < expanded.bottom();
        let left = clipped.x() > expanded.x();
        let right = clipped.right() < expanded.right();
        push_line(&mut segments, Axis::Horizontal, (x0, x1), y0, t, top);
        push_line(&mut segments, Axis::Horizontal, (x0, x1), y1 - t, t, bottom);
        push_line(&mut segments, Axis::Vertical, (y0, y1), x0, t, left);
        push_line(&mut segments, Axis::Vertical, (y0, y1), x1 - t, t, right);
    }
    segments
}

#[derive(Clone, Copy)]
enum Axis {
    Horizontal,
    Vertical,
}

/// Push one frame edge running along `axis` over `span`, at `offset` across
/// it, `t` wide: one rectangle when solid, dashes when `dashed`.
fn push_line(segments: &mut Vec<Rect>, axis: Axis, span: (f64, f64), offset: f64, t: f64, dashed: bool) {
    let piece = |start: f64, len: f64| match axis {
        Axis::Horizontal => Rect::new(start, offset, len, t),
        Axis::Vertical => Rect::new(offset, start, t, len),
    };
    let (start, end) = span;
    if !dashed {
        segments.push(piece(start, end - start));
        return;
    }
    let mut at = start;
    while at < end {
        segments.push(piece(at, (end - at).min(DASH_LEN)));
        at += DASH_LEN + DASH_GAP;
    }
}

/// Trait implemented by platform crates to render highlight overlays.
pub trait HighlightProvider: Send + Sync {
    /// Draws the given highlight regions. Providers decide whether the highlight
    /// persists until cleared or fades automatically.
    ///
    /// # Errors
    ///
    /// Returns a [`PlatformError`] when the overlay cannot be created or shown.
    fn highlight(&self, request: &HighlightRequest) -> Result<(), PlatformError>;

    /// Clears any active highlight overlays.
    ///
    /// # Errors
    ///
    /// Returns a [`PlatformError`] when the overlays cannot be removed.
    fn clear(&self) -> Result<(), PlatformError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Rect;

    #[test]
    fn highlight_request_builder_assigns_style() {
        let rect = Rect::new(0.0, 0.0, 1.0, 1.0);
        let duration = Duration::from_millis(750);
        let request = HighlightRequest::new(rect).with_duration(duration);
        assert_eq!(request.duration, Some(duration));
    }

    #[test]
    fn a_frame_grows_by_its_thickness_and_gap() {
        let expanded = expand_rect(&Rect::new(100.0, 100.0, 200.0, 50.0), FRAME_THICKNESS, FRAME_GAP);
        assert_eq!(expanded, Rect::new(96.0, 96.0, 208.0, 58.0));
    }

    #[test]
    fn an_unclipped_frame_is_four_solid_edges() {
        let expanded = expand_rect(&Rect::new(100.0, 100.0, 200.0, 50.0), FRAME_THICKNESS, FRAME_GAP);
        assert_eq!(
            frame_segments(&[(expanded, expanded)], FRAME_THICKNESS),
            vec![
                Rect::new(96.0, 96.0, 208.0, 3.0),  // top
                Rect::new(96.0, 151.0, 208.0, 3.0), // bottom
                Rect::new(96.0, 96.0, 3.0, 58.0),   // left
                Rect::new(301.0, 96.0, 3.0, 58.0),  // right
            ]
        );
    }

    #[test]
    fn a_clipped_edge_is_dashed_and_the_others_stay_solid() {
        // A rectangle at the desktop's top-left corner: its frame starts at -4
        // and is clipped to 0 on the top and the left.
        let expanded = expand_rect(&Rect::new(0.0, 0.0, 20.0, 10.0), FRAME_THICKNESS, FRAME_GAP);
        let clipped = Rect::new(0.0, 0.0, 24.0, 14.0);
        assert_eq!(
            frame_segments(&[(expanded, clipped)], FRAME_THICKNESS),
            vec![
                Rect::new(0.0, 0.0, 8.0, 3.0),   // top, dashed: dashes of 8 with gaps of 4
                Rect::new(12.0, 0.0, 8.0, 3.0),  //
                Rect::new(0.0, 11.0, 24.0, 3.0), // bottom, solid
                Rect::new(0.0, 0.0, 3.0, 8.0),   // left, dashed: the last dash cut at the edge's end
                Rect::new(0.0, 12.0, 3.0, 2.0),  //
                Rect::new(21.0, 0.0, 3.0, 14.0), // right, solid
            ]
        );
    }

    #[test]
    fn a_frame_clipped_away_draws_nothing() {
        let expanded = Rect::new(-10.0, -10.0, 5.0, 5.0);
        assert_eq!(frame_segments(&[(expanded, Rect::new(0.0, 0.0, 0.0, 0.0))], FRAME_THICKNESS), Vec::<Rect>::new());
    }
}
