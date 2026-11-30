//! Desktop coordinates against a real compositor (spec:
//! *wayland-desktop-coordinates*): a headless `PlatynUI` compositor with two
//! 1920×1080 outputs side by side at scale 1.25, so each output is 1536×864 in
//! the logical layout.
//!
//! The outer test starts the compositor with this crate's test binary as its
//! child program, so the child runs inside the ready session and inherits its
//! environment. The child checks desktop info against the compositor's own
//! output geometry, moves the pointer through the virtual-pointer backend and
//! through the session's pointer device and reads back where the compositor
//! put it, and checks a highlight of a reported monitor in a screenshot. The
//! test lives in the crate because the virtual-pointer backend is
//! crate-private.
//!
//! The compositor binary must be built under the workspace's target
//! directory; `just build` and `just test` build it. A missing binary fails
//! the test with a message naming the build command.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use platynui_core::config::RuntimeConfig;
use platynui_core::platform::{HighlightRequest, MonitorInfo, PixelFormat, Screenshot, ScreenshotRequest};
use platynui_core::types::{Point, Rect};
use serde_json::{Value, json};

use crate::input::InputBackend;
use crate::input::virtual_input::VirtualInputBackend;

/// Set in the child's environment by the outer test.
const CHILD_MARKER: &str = "PLATYNUI_COORDINATES_CHILD";

/// How far, in logical pixels, a reported pointer position may lie from its target.
const TOLERANCE: f64 = 1.0;

fn compositor_binary() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"), PathBuf::from);
    target.join("debug/platynui-wayland-compositor")
}

/// Spec: the CI scenarios of *Wayland desktop coordinates are the
/// compositor's logical layout*, *A pointer move lands at the requested
/// desktop point* and *Every device acts on the same desktop coordinates*.
#[test]
fn desktop_coordinates_are_the_logical_layout() {
    let compositor = compositor_binary();
    assert!(
        compositor.is_file(),
        "prerequisite missing: {} is not built; run `cargo build -p platynui-wayland-compositor`",
        compositor.display()
    );

    // A short path: the Wayland and control sockets live in it.
    let runtime = std::env::temp_dir().join(format!("pui-co-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&runtime);
    std::fs::create_dir_all(&runtime).expect("runtime directory");

    let output = Command::new(&compositor)
        .args(["--backend", "headless", "--socket-name", "wl-co", "--outputs", "2", "--scale", "1.25"])
        .args(["--width", "1920", "--height", "1080", "--log-level", "warn", "--timeout", "120"])
        .arg("--exit-with-child")
        .arg("--")
        .arg(std::env::current_exe().expect("the test binary's path"))
        .args(["--exact", "coordinates_live_tests::coordinates_child", "--ignored", "--nocapture"])
        .env(CHILD_MARKER, "1")
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .env("XDG_RUNTIME_DIR", &runtime)
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .output()
        .expect("start the compositor");
    let _ = std::fs::remove_dir_all(&runtime);

    assert!(
        output.status.success(),
        "the child's checks failed ({})\n--- stdout\n{}--- stderr\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The checks, run inside the session the outer test starts.
#[test]
#[ignore = "runs inside the compositor session that `desktop_coordinates_are_the_logical_layout` starts"]
fn coordinates_child() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        eprintln!("not inside the session of `desktop_coordinates_are_the_logical_layout`; nothing to check");
        return;
    }
    let bundle = crate::create_wayland_bundle(&RuntimeConfig::default()).expect("the Wayland platform bundle");

    // Desktop info matches the compositor's own logical output geometry.
    let desktop = bundle.desktop_info.desktop_info().expect("desktop info");
    let mut monitors = desktop.monitors.clone();
    monitors.sort_by(|a, b| a.bounds.x().total_cmp(&b.bounds.x()));
    assert_eq!(bounds_of(&monitors), compositor_outputs(), "monitors against the compositor's outputs");
    assert_eq!(bounds_of(&monitors), [Rect::new(0.0, 0.0, 1536.0, 864.0), Rect::new(1536.0, 0.0, 1536.0, 864.0)]);
    assert_eq!(desktop.bounds, Rect::new(0.0, 0.0, 3072.0, 864.0), "the desktop is the monitors' union");
    for monitor in &monitors {
        assert_eq!(monitor.scale_factor, Some(1.25), "{}", monitor.id);
    }
    let second = monitors[1].bounds;

    // The virtual pointer lands where it is aimed, and is kept at the
    // desktop's edge beyond it.
    let virtual_pointer = VirtualInputBackend::connect().expect("the virtual-pointer backend");
    for (target, expected) in [
        ((100.0, 20.0), (100.0, 20.0)),
        ((1600.0, 432.0), (1600.0, 432.0)),
        ((3071.0, 863.0), (3071.0, 863.0)),
        ((5000.0, -50.0), (3072.0, 0.0)),
    ] {
        virtual_pointer.pointer_move_to(Point::new(target.0, target.1)).expect("virtual-pointer move");
        assert_pointer_at(expected, &format!("virtual pointer to {target:?}"));
    }
    // A burst of moves, sent faster than the compositor reads them, all
    // succeed, and the last one lands.
    for step in 0..3000_u32 {
        let target = Point::new(f64::from(step % 3072), f64::from(step % 864));
        virtual_pointer.pointer_move_to(target).unwrap_or_else(|err| panic!("burst move {step}: {err}"));
    }
    virtual_pointer.pointer_move_to(Point::new(500.0, 400.0)).expect("the move after the burst");
    assert_pointer_at((500.0, 400.0), "the move after a burst of 3000");
    drop(virtual_pointer);

    // So does the session's own pointer device.
    let centre = (second.x() + second.width() / 2.0, second.y() + second.height() / 2.0);
    bundle.pointer.move_to(Point::new(centre.0, centre.1)).expect("pointer move");
    assert_pointer_at(centre, "the session's pointer to the second monitor's centre");

    // A highlight of the second monitor's reported bounds, inset by 10, frames
    // that rectangle on the second output.
    let inset = Rect::new(second.x() + 10.0, second.y() + 10.0, second.width() - 20.0, second.height() - 20.0);
    bundle.highlight.highlight(&HighlightRequest::new(inset).with_duration(Duration::from_secs(5))).expect("highlight");
    let shot = bundle.screenshot.capture(&ScreenshotRequest::entire_display()).expect("screenshot");
    assert_eq!(shot.format, PixelFormat::Rgba8);
    // The frame lies 1 to 4 logical pixels outside the rectangle, so 2.5 out is
    // the middle of its line; the screenshot is in physical pixels, at 1.25.
    let middle = |logical: f64| logical * 1.25;
    let (mid_x, mid_y) = (inset.x() + inset.width() / 2.0, inset.y() + inset.height() / 2.0);
    for (x, y) in [
        (mid_x, inset.y() - 2.5),
        (mid_x, inset.bottom() + 2.5),
        (inset.x() - 2.5, mid_y),
        (inset.right() + 2.5, mid_y),
    ] {
        assert!(is_red(&shot, middle(x), middle(y)), "frame pixel at logical ({x}, {y})");
    }
    assert!(!is_red(&shot, middle(inset.x() + 5.0), middle(mid_y)), "inside the rectangle");
    assert!(!is_red(&shot, middle(second.x() - 5.0), middle(mid_y)), "on the first output");
}

fn bounds_of(monitors: &[MonitorInfo]) -> Vec<Rect> {
    monitors.iter().map(|monitor| monitor.bounds).collect()
}

/// The compositor's outputs in its logical layout, sorted left to right: its
/// `status` reports the position logically and the mode in physical pixels.
fn compositor_outputs() -> Vec<Rect> {
    let status = command(&json!({"command": "status"}));
    let mut outputs: Vec<Rect> = status["outputs"]
        .as_array()
        .expect("the status lists outputs")
        .iter()
        .map(|output| {
            let field = |name: &str| output[name].as_f64().unwrap_or_else(|| panic!("output {name}: {output}"));
            let scale = field("scale");
            Rect::new(field("x"), field("y"), field("width") / scale, field("height") / scale)
        })
        .collect();
    outputs.sort_by(|a, b| a.x().total_cmp(&b.x()));
    outputs
}

fn assert_pointer_at(expected: (f64, f64), what: &str) {
    let position = command(&json!({"command": "get_pointer_position"}));
    let (x, y) = (position["x"].as_f64().expect("x"), position["y"].as_f64().expect("y"));
    assert!(
        (x - expected.0).abs() <= TOLERANCE && (y - expected.1).abs() <= TOLERANCE,
        "{what}: the compositor has the pointer at ({x}, {y}), expected {expected:?}"
    );
}

fn command(request: &Value) -> Value {
    crate::control_ipc::send_command(request, "coordinates test").expect("control-socket command")
}

/// Whether the pixel at physical `(x, y)` is clearly red, allowing for the
/// resampling of a frame drawn at logical size on a scaled output.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // whole, non-negative test points
fn is_red(shot: &Screenshot, x: f64, y: f64) -> bool {
    let at = ((y.round() as u32 * shot.width + x.round() as u32) * 4) as usize;
    let (red, green, blue) = (shot.pixels[at], shot.pixels[at + 1], shot.pixels[at + 2]);
    red > 200 && green < 80 && blue < 80
}
