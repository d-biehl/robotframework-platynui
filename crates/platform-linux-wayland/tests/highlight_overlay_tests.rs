// Must precede the `cfg`: a false crate-level `cfg` drops every attribute after
// it, and the crate left empty on other targets still sees every dependency.
#![allow(unused_crate_dependencies)]
// This test only applies to Linux (Wayland).
#![cfg(target_os = "linux")]

//! Highlights drawn as a layer-shell overlay surface (spec:
//! *wayland-highlight-overlay*), against a headless `PlatynUI` compositor with
//! two 1920×1080 outputs side by side.
//!
//! The outer test starts the compositor with this test binary as its child
//! program, so the child runs inside the ready session and inherits its
//! environment. The child builds the Wayland platform bundle in-process,
//! highlights, replaces and clears through its highlight provider, and checks
//! the frame pixels in screenshots from its screenshot provider. It has to be
//! one process: a highlight belongs to the runtime that drew it, so separate
//! command-line invocations could neither replace nor clear it.
//!
//! The compositor binary must be built next to this test binary; `just build`
//! and `just test` build it. A missing binary fails the test with a message
//! naming the build command.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use platynui_core::config::RuntimeConfig;
use platynui_core::platform::{HighlightRequest, PixelFormat, PlatformBundle, Screenshot, ScreenshotRequest};
use platynui_core::types::Rect;

/// Set in the child's environment by the outer test.
const CHILD_MARKER: &str = "PLATYNUI_HIGHLIGHT_OVERLAY_CHILD";

/// The compositor's log line for a newly mapped layer surface.
const LAYER_MAPPED: &str = "layer surface mapped";

/// The namespace of the highlight's layer surfaces.
const NAMESPACE: &str = "platynui-highlight";

const RED: [u8; 4] = [255, 0, 0, 255];

/// The directory the workspace's debug binaries are built into, next to the
/// target directory's `tmp`.
fn target_dir() -> PathBuf {
    let tmp = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    tmp.parent().expect("the target directory").join("debug")
}

/// Spec: every scenario of *Highlights are drawn on the overlay layer* and
/// *A highlight lasts for its duration or until it is replaced or cleared*
/// that a screenshot can show.
#[test]
fn highlights_are_drawn_on_the_overlay_layer() {
    let compositor = target_dir().join("platynui-wayland-compositor");
    assert!(
        compositor.is_file(),
        "prerequisite missing: {} is not built; run `cargo build -p platynui-wayland-compositor`",
        compositor.display()
    );

    // A short path: the Wayland and control sockets live in it.
    let runtime = std::env::temp_dir().join(format!("pui-hl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&runtime);
    std::fs::create_dir_all(&runtime).expect("runtime directory");

    let output = Command::new(&compositor)
        .args(["--backend", "headless", "--socket-name", "wl-hl", "--outputs", "2"])
        .args(["--width", "1920", "--height", "1080", "--log-level", "info", "--timeout", "120"])
        .arg("--exit-with-child")
        .arg("--")
        .arg(std::env::current_exe().expect("the test binary's path"))
        .args(["--exact", "overlay_child", "--ignored", "--nocapture"])
        .env(CHILD_MARKER, "1")
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .env("XDG_RUNTIME_DIR", &runtime)
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .output()
        .expect("start the compositor");
    let _ = std::fs::remove_dir_all(&runtime);

    let logs = format!(
        "--- stdout\n{}--- stderr\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "the child's checks failed ({})\n{logs}", output.status);
    assert!(
        logs.lines().any(|line| line.contains(LAYER_MAPPED) && line.contains(NAMESPACE)),
        "the frame must be drawn by a `{NAMESPACE}` layer surface, not by the compositor's own overlay\n{logs}"
    );
}

/// The checks, run inside the session the outer test starts.
#[test]
#[ignore = "runs inside the compositor session that `highlights_are_drawn_on_the_overlay_layer` starts"]
fn overlay_child() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        eprintln!("not inside the session of `highlights_are_drawn_on_the_overlay_layer`; nothing to check");
        return;
    }
    let bundle = platynui_platform_linux_wayland::create_wayland_bundle(&RuntimeConfig::default())
        .expect("the Wayland platform bundle");
    let first = Rect::new(100.0, 100.0, 200.0, 50.0);
    let before = shot(&bundle);

    // A highlighted rectangle shows its frame.
    show(&bundle, first, Duration::from_secs(5));
    let during = shot(&bundle);
    for (x, y) in [(96, 96), (303, 96), (96, 153), (303, 153), (200, 98), (98, 125), (301, 125)] {
        assert_eq!(pixel(&during, x, y), RED, "frame pixel ({x}, {y})");
    }
    assert_ne!(pixel(&during, 99, 99), RED, "the 1 px gap between the rectangle and its frame");
    assert_ne!(pixel(&during, 95, 95), RED, "outside the frame");
    assert_eq!(region(&during, first), region(&before, first), "the rectangle's own pixels are unchanged");

    // A rectangle across two outputs is framed on both, without a gap.
    show(&bundle, Rect::new(1800.0, 100.0, 240.0, 50.0), Duration::from_secs(5));
    let across = shot(&bundle);
    assert!(across.width >= 3840, "the screenshot spans both outputs: {} px wide", across.width);
    for x in 1796..2044 {
        assert_eq!(pixel(&across, x, 97), RED, "top edge pixel ({x}, 97)");
    }
    for (x, y) in [(1796, 125), (2042, 125), (1796, 153), (2043, 153)] {
        assert_eq!(pixel(&across, x, y), RED, "frame pixel ({x}, {y})");
    }
    assert_ne!(pixel(&across, 96, 96), RED, "the earlier highlight was replaced");

    // A new highlight replaces the previous one.
    show(&bundle, first, Duration::from_secs(10));
    show(&bundle, Rect::new(600.0, 400.0, 100.0, 100.0), Duration::from_secs(10));
    let replaced = shot(&bundle);
    assert_eq!(pixel(&replaced, 596, 396), RED, "the second frame");
    assert_eq!(pixel(&replaced, 703, 503), RED, "the second frame");
    assert_ne!(pixel(&replaced, 96, 96), RED, "no first frame");
    assert_ne!(pixel(&replaced, 303, 153), RED, "no first frame");

    // Clearing removes the highlight at once.
    show(&bundle, first, Duration::from_secs(10));
    bundle.highlight.clear().expect("clear the highlight");
    let cleared = shot(&bundle);
    assert_ne!(pixel(&cleared, 96, 96), RED, "no frame after clearing");
    assert_ne!(pixel(&cleared, 596, 396), RED, "no frame after clearing");

    // A highlight disappears after its duration.
    show(&bundle, first, Duration::from_millis(500));
    std::thread::sleep(Duration::from_secs(1));
    let expired = shot(&bundle);
    assert_ne!(pixel(&expired, 96, 96), RED, "no frame after the duration");
    assert_eq!(region(&expired, first), region(&before, first));
}

fn show(bundle: &PlatformBundle, rect: Rect, duration: Duration) {
    bundle.highlight.highlight(&HighlightRequest::new(rect).with_duration(duration)).expect("highlight");
}

fn shot(bundle: &PlatformBundle) -> Screenshot {
    let shot = bundle.screenshot.capture(&ScreenshotRequest::entire_display()).expect("screenshot");
    assert_eq!(shot.format, PixelFormat::Rgba8);
    shot
}

fn pixel(shot: &Screenshot, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * shot.width + x) * 4) as usize;
    shot.pixels[at..at + 4].try_into().expect("four bytes")
}

/// The pixels inside `rect`, row by row.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // whole, non-negative test rectangles
fn region(shot: &Screenshot, rect: Rect) -> Vec<[u8; 4]> {
    let (x0, y0) = (rect.x() as u32, rect.y() as u32);
    let (x1, y1) = (rect.right() as u32, rect.bottom() as u32);
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| pixel(shot, x, y)).collect()
}
