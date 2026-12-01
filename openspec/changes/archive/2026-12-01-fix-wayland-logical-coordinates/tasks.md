# Tasks

## 1. Planning

- [x] 1.1 Revise `openspec/changes/verify-display-scaling` (design D6): its `desktop-coordinate-contract` delta spec, proposal and design name the desktop unit per platform — physical pixels on Windows and X11, the compositor's logical layout on Wayland. Confirm the preview with the maintainer before writing, and verify with `openspec validate verify-display-scaling`.

## 2. Tests first

- [x] 2.1 Add unit tests in `crates/platform-linux-wayland/src/desktop/mod.rs` for desktop info over output data (design D7): the three-output layout of "Outputs offset without a flush neighbour", a layout with a negative origin, and "A compositor without logical output geometry". Verify that they fail before 3.1.
- [x] 2.2 Add unit tests in `crates/platform-linux-wayland/src/input/virtual_input.rs` for the virtual-pointer mapping (design D3): a target on each output of that layout, the box's origin and far corner, a negative-origin layout, and a fractional target that keeps its fraction. Verify that they fail before 3.2.
- [x] 2.3 Add the CI test against a headless PlatynUI compositor with `--outputs 2 --scale 1.25` (design D7): in the crate, with its test binary as the compositor's child. Cover the spec's CI scenarios:
  - desktop info against the compositor's `status` outputs;
  - pointer moves through the virtual-pointer backend to (100, 20), (1600, 432) and (3071, 863), and to (5000, −50), against `get_pointer_position`;
  - a pointer move through the bundle's pointer device to the second monitor's centre;
  - a highlight of the second monitor's inset bounds, checked in a screenshot.

  Verify that it fails on the current code at the desktop-info and virtual-pointer checks.

- [x] 2.4 Add unit tests in `crates/platform-linux-wayland/src/input/virtual_input.rs` for the full-socket retry (design D4), and the burst of 3000 virtual-pointer moves to the CI test of 2.3. Verify that the unit tests fail before 3.3.

## 3. Implementation

- [x] 3.1 Report logical monitors and desktop bounds (design D2), and remove `compute_physical_positions`, `ranges_overlap` and `OutputInfo::physical_width`/`physical_height`. Verify with 2.1 and 2.3's desktop-info check.
- [x] 3.2 Map virtual-pointer moves onto the logical layout of all outputs with `K = 256`, reading the shared output list on every move, and remove the backend's own `wl_output` listener and output size (design D3). Verify with 2.2 and 2.3's pointer checks.

- [x] 3.3 Send every virtual-input request through one function that waits out a full socket, reading and dropping events meanwhile, for at most one second (design D4). Verify with 2.4.

## 4. Documentation

- [x] 4.1 Update the docs:
  - `dev-docs/platform-linux-wayland.md`: the rule that Wayland desktop coordinates are the compositor's logical layout; desktop info (§8 and the `DesktopInfoProvider` row); the virtual-pointer mapping in the input section;
  - `dev-docs/architecture.md` §10: the Linux note names Wayland's unit;
  - the module documentation of `desktop/mod.rs`.

  Verify by comparing each statement with the spec.
- [x] 4.2 Describe the waiting on a full socket in the input section of `dev-docs/platform-linux-wayland.md` (design D4).

## 5. Verification

- [x] 5.1 Run `just check`, `just test` and `just test-python`; all must be green.
- [x] 5.2 Run `just headless=true test-acceptance-compositor`, `test-acceptance-x11` and `test-acceptance-x11-bare`; all must be green.

  Result 2026-11-30: X11 139/140 and X11 without a window manager 138/139 (one skip each), compositor 143/144 in a full run with the change. Other full compositor runs failed in the Inspector picker suites (`ElementNotFoundError … "Click Me"`), but so did the unchanged tree: four alternating full runs failed once with and once without the change, identically, while the picker suites pass alone and in a prefix of the lane. The flake is independent of this change and is left for a separate investigation.
- [x] 5.3 Manual check on the maintainer's niri desktop ("A rotated and offset layout on niri"): `platynui-cli info` reports the logical monitors, and `platynui-cli pointer move --point` lands at (100, 20) and at each monitor's centre. Record the result here.

  Result 2026-11-30, niri 26.04 (v26.04-220-g1bfaa833), the maintainer's desktop (DP-11 rotated 1728×3072 at (0, 0), HDMI-A-1 3072×1728 at (1728, 465), DP-9 3072×1728 at (4800, 465), all at scale 1.25): `platynui-cli info` reports exactly these logical monitors and the desktop (0, 0, 7872, 3072); `pointer move --point` to (100, 20), (864, 1536), (3264, 1329) and (6336, 1329) landed at each point, through the virtual-pointer backend.

## Workflow follow-up

- Commit and push only on the maintainer's explicit go-ahead.
- Archive after CI is green, together with or after `verify-display-scaling`'s revision.
