# Tasks

## 1. Planning

- [x] 1.1 Revise `openspec/changes/verify-display-scaling` (design D5): its `desktop-coordinate-contract` delta spec, proposal and design name the desktop unit per platform — physical pixels on Windows and X11, the compositor's logical layout on Wayland. Confirm the preview with the maintainer before writing, and verify with `openspec validate verify-display-scaling`.

## 2. Tests first

- [ ] 2.1 Add unit tests in `crates/platform-linux-wayland/src/desktop/mod.rs` for desktop info over output data (design D6): the three-output layout of "Outputs offset without a flush neighbour", a layout with a negative origin, and "A compositor without logical output geometry". Verify that they fail before 3.1.
- [ ] 2.2 Add unit tests in `crates/platform-linux-wayland/src/input/virtual_input.rs` for the virtual-pointer mapping (design D3): a target on each output of that layout, the box's origin and far corner, a negative-origin layout, and a fractional target that keeps its fraction. Verify that they fail before 3.2.
- [ ] 2.3 Add the CI test against a headless PlatynUI compositor with `--outputs 2 --scale 1.25` (design D6): in the crate, with its test binary as the compositor's child. Cover the spec's CI scenarios:
  - desktop info against the compositor's `status` outputs;
  - pointer moves through the virtual-pointer backend to (100, 20), (1600, 432) and (3071, 863), and to (5000, −50), against `get_pointer_position`;
  - a pointer move through the bundle's pointer device to the second monitor's centre;
  - a highlight of the second monitor's inset bounds, checked in a screenshot.

  Verify that it fails on the current code at the desktop-info and virtual-pointer checks.

## 3. Implementation

- [ ] 3.1 Report logical monitors and desktop bounds (design D2), and remove `compute_physical_positions`, `ranges_overlap` and `OutputInfo::physical_width`/`physical_height`. Verify with 2.1 and 2.3's desktop-info check.
- [ ] 3.2 Map virtual-pointer moves onto the logical layout of all outputs with `K = 256`, reading the shared output list on every move, and remove the backend's own `wl_output` listener and output size (design D3). Verify with 2.2 and 2.3's pointer checks.

## 4. Documentation

- [ ] 4.1 Update the docs:
  - `dev-docs/platform-linux-wayland.md`: the rule that Wayland desktop coordinates are the compositor's logical layout; desktop info (§8 and the `DesktopInfoProvider` row); the virtual-pointer mapping in the input section;
  - `dev-docs/architecture.md` §10: the Linux note names Wayland's unit;
  - the module documentation of `desktop/mod.rs`.

  Verify by comparing each statement with the spec.

## 5. Verification

- [ ] 5.1 Run `just check`, `just test` and `just test-python`; all must be green.
- [ ] 5.2 Run `just headless=true test-acceptance-compositor`, `test-acceptance-x11` and `test-acceptance-x11-bare`; all must be green.
- [ ] 5.3 Manual check on the maintainer's niri desktop ("A rotated and offset layout on niri"): `platynui-cli info` reports the logical monitors, and `platynui-cli pointer move --point` lands at (100, 20) and at each monitor's centre. Record the result here.

## Workflow follow-up

- Commit and push only on the maintainer's explicit go-ahead.
- Archive after CI is green, together with or after `verify-display-scaling`'s revision.
