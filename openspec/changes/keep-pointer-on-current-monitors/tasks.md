# Tasks

## 1. Tests first

- [x] 1.1 Add the BareMetal mock suite `tests/BareMetal/pointer_monitors.robot` (design D6), following the `robot-test-style` skill: a target in a gap (5000, 100), one beyond every monitor (9000, −2000), and one on a monitor (1000, 1000), each checked with `Get Pointer Position`. Verify with `just test-baremetal` that the first two fail before 2.1.
- [x] 1.2 Add unit tests in `crates/runtime/src/pointer.rs` (design D1, D2, D6): the nearest point for the spec's mock-desktop targets, a tie between two monitors, an empty monitor list, and the spec's paths over the recording test device (across a shared edge, around the gap below the centre monitor, between monitors touching at a corner, between monitors that do not touch). Verify that the target and detour tests fail before 2.1 and 2.2.
- [x] 1.3 Add the mock platform's monitor hooks (design D5) and runtime tests for "The layout changes during a run" (desktop info, the desktop element's `Bounds` and `DisplayCount`, and a pointer move) and "A failed read keeps the last known layout". Verify that they fail before 2.3.
- [x] 1.4 Add a CI test in `crates/cli/tests/` against a headless PlatynUI compositor with a configuration file that places a 1920×1080 output at (0, 0) and a 1280×720 output at (1920, 300): inside that session, the CLI moves the pointer to (2400, 100), and the compositor's `get_pointer_position` must report (2400, 300). Verify that it fails before 2.1.
- [x] 1.5 Add an X11 acceptance suite (design D6): in its setup it splits the 1920×1080 screen into the RandR monitors (0, 0, 960, 1080), which takes over the screen's output, and (1200, 0, 720, 600) with `xrandr --setmonitor`, and removes them in its teardown; it moves the pointer to (1150, 300) and checks that it is at (1200, 300). Tag it for the X11 lanes only, add `xrandr` to the lane prerequisites if it is missing, and start the lane's Xvfb with `-noreset`. Verify that it fails before 2.1.

## 2. Implementation

- [x] 2.1 Clamp targets and drag ends to the nearest point on a monitor, falling back to the desktop bounds without monitors (design D1), with the engine taking the monitors along with the bounds (design D3), and the fallback warning saying the target was on no monitor. Verify with 1.1, 1.2's target tests, 1.4 and 1.5.
- [x] 2.2 Route a path's stretches through areas no monitor covers over the shared edge of the two touching monitors, in steps no longer than the path's own, and leave stretches between monitors that do not touch as they are, without a warning (design D2). Verify with 1.2's path tests and the existing pointer-motion tests.
- [x] 2.3 Read desktop info when it is needed (design D4): the desktop element keeps the provider and the last info, its `Bounds`, `DisplayCount` and `Monitors` are read on access, `Runtime::desktop_info()` returns a value, every pointer action passes the current info to the engine, and a failed read keeps the last info with a debug record. Adapt the CLI's `info` and the Python bindings' `Runtime.desktop_info`. Verify with 1.3.

## 3. Documentation

- [x] 3.1 Update `dev-docs/pointer-input.md` (where a target ends up, and how a path goes round a gap between touching monitors) and `dev-docs/architecture.md` (desktop info is read from the platform when needed, and the desktop element's geometry follows). Verify by comparing each statement with the specs.

## 4. Verification

- [x] 4.1 Run `just check`, `just test`, `just test-python` and `just test-baremetal`; all must be green.
- [x] 4.2 Run `just headless=true test-acceptance-compositor`, `test-acceptance-x11` and `test-acceptance-x11-bare`; all must be green.
- [x] 4.3 Run the Windows acceptance lane on the Windows VM, since the runtime change applies there too; it must be green.

## Workflow follow-up

- Commit and push only on the maintainer's explicit go-ahead.
- Archive after CI is green.
