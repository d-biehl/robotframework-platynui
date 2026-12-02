// Must precede the `cfg`: a false crate-level `cfg` drops every attribute after
// it, and the crate left empty on other targets still sees every dependency.
#![allow(unused_crate_dependencies)]
// The PlatynUI compositor runs on Linux only.
#![cfg(target_os = "linux")]

//! A pointer target in a gap between monitors, against a real compositor (spec
//! *pointer-motion*, "A gap on a real compositor").
//!
//! A headless `PlatynUI` compositor places a 1920×1080 output at (0, 0) and a
//! 1280×720 output at (1920, 300), so the strip above the second output is
//! inside the desktop's bounding rectangle but on no monitor. The CLI runs as
//! the compositor's child program, moves the pointer to (2400, 100) and reads
//! where it ended up.
//!
//! The compositor binary must be built next to this test binary; `just build`
//! and `just test` build it. A missing binary fails the test with a message
//! naming the build command.

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The directory the workspace's debug binaries are built into, next to the
/// target directory's `tmp`.
fn target_dir() -> PathBuf {
    let tmp = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    tmp.parent().expect("the target directory").join("debug")
}

/// The point in `Pointer currently at (x, y).`
fn reported_position(stdout: &str) -> Option<(f64, f64)> {
    let line = stdout.lines().find(|line| line.starts_with("Pointer currently at ("))?;
    let inner = line.strip_prefix("Pointer currently at (")?.strip_suffix(").")?;
    let (x, y) = inner.split_once(", ")?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

#[test]
fn a_target_in_a_gap_moves_to_the_nearest_monitor() {
    let compositor = target_dir().join("platynui-wayland-compositor");
    assert!(
        compositor.is_file(),
        "prerequisite missing: {} is not built; run `cargo build -p platynui-wayland-compositor`",
        compositor.display()
    );

    // A short path: the Wayland and control sockets live in it.
    let runtime = std::env::temp_dir().join(format!("pui-gap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&runtime);
    std::fs::create_dir_all(&runtime).expect("runtime directory");
    let config = runtime.join("compositor.toml");
    std::fs::write(
        &config,
        "[[output]]\nwidth = 1920\nheight = 1080\nx = 0\ny = 0\n\n[[output]]\nwidth = 1280\nheight = 720\nx = 1920\ny = 300\n",
    )
    .expect("compositor configuration");

    let output = Command::new(&compositor)
        .args(["--backend", "headless", "--socket-name", "wl-gap", "--log-level", "warn", "--timeout", "60"])
        .arg("--config")
        .arg(&config)
        .args(["--exit-with-child", "--", "sh", "-c"])
        .arg(r#""$0" pointer move --point 2400,100 && "$0" pointer position"#)
        .arg(env!("CARGO_BIN_EXE_platynui-cli-rs"))
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("PLATYNUI_LOG_LEVEL", "warn")
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .output()
        .expect("start the compositor");
    let _ = std::fs::remove_dir_all(&runtime);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let logs = format!("--- stdout\n{stdout}--- stderr\n{stderr}");
    assert!(output.status.success(), "the CLI failed ({})\n{logs}", output.status);

    let (x, y) = reported_position(&stdout).unwrap_or_else(|| panic!("no pointer position reported\n{logs}"));
    assert!((x - 2400.0).abs() <= 1.0 && (y - 300.0).abs() <= 1.0, "the pointer is at ({x}, {y})\n{logs}");
    // The runtime, not the compositor, moved the target: it says so.
    assert!(
        stderr.lines().any(|line| line.contains("on no monitor") && line.contains("requested_y=100")),
        "the runtime reports the moved target\n{logs}"
    );
}
