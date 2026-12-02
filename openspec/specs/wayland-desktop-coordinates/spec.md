# wayland-desktop-coordinates Specification

## Purpose

Which coordinate system the Wayland backend uses for desktop coordinates: the compositor's logical layout. It covers how desktop info describes the monitors in that system, and that every device — the pointer backends, the highlight overlay and screenshots — acts on the same coordinates, on any layout of scaled, rotated and offset outputs.

## Requirements

### Requirement: Wayland desktop coordinates are the compositor's logical layout

Under Wayland, desktop coordinates SHALL be points in the compositor's logical layout, where it places its outputs and windows. Desktop info SHALL report each monitor at its logical position and size, with its effective scale as scale factor, and the desktop bounds as the monitors' union. Without `xdg_output`, a monitor SHALL be placed at its `wl_output` position, sized by its current mode divided by its integer scale.

#### Scenario: Monitors on a scaled two-output layout

- **GIVEN** a headless PlatynUI compositor with two 1920×1080 outputs side by side at scale 1.25
- **WHEN** desktop info is read
- **THEN** each monitor's bounds SHALL equal the logical geometry the compositor reports for that output, 1536×864 each, the desktop bounds SHALL be their union, and each monitor's scale factor SHALL be 1.25

Verified in CI against the headless PlatynUI compositor; the compositor's own output geometry is the reference.

#### Scenario: Outputs offset without a flush neighbour

- **GIVEN** outputs whose logical geometry is (0, 0, 1728, 3072) rotated by 270°, (1728, 465, 3072, 1728) and (4800, 465, 3072, 1728), each at scale 1.25
- **WHEN** desktop info is computed from them
- **THEN** the monitors SHALL be reported at exactly these rectangles, and the desktop bounds SHALL be (0, 0, 7872, 3072)

Unit-tested over the output data; no headless compositor reproduces this layout.

#### Scenario: A compositor without logical output geometry

- **GIVEN** an output at `wl_output` position (1920, 0) with a 3840×2160 current mode and integer scale 2, and no `xdg_output` data
- **WHEN** desktop info is computed
- **THEN** the monitor SHALL be reported at (1920, 0, 1920, 1080)

Unit-tested over the output data.

### Requirement: A pointer move lands at the requested desktop point

A pointer move to a desktop point SHALL put the pointer at that point in the compositor's logical layout, on every output and with every input backend the Wayland backend selects. A target on no monitor SHALL move to the nearest pixel of a monitor, as on every other platform (see `pointer-motion`).

#### Scenario: The virtual pointer on a scaled two-output layout

- **GIVEN** a headless PlatynUI compositor with two 1920×1080 outputs side by side at scale 1.25, driven through the virtual-pointer backend
- **WHEN** the pointer is moved to (100, 20), then to (1600, 432), then to (3071, 863)
- **THEN** after each move the compositor SHALL report the pointer at that point, within one logical pixel

Verified in CI against the headless PlatynUI compositor, which maps an unbound virtual pointer over its whole logical layout as niri and sway do; the test uses the virtual-pointer backend directly, because the PlatynUI compositor's sessions select the control socket.

#### Scenario: The session's own input backend on a scaled two-output layout

- **GIVEN** the same compositor, driven through the input backend the Wayland backend selects for it
- **WHEN** the pointer is moved to the centre of the second monitor as desktop info reports it
- **THEN** the compositor SHALL report the pointer at that centre, within one logical pixel

Verified in CI against the headless PlatynUI compositor.

#### Scenario: A burst of moves does not fail on a busy compositor

- **GIVEN** the same compositor, driven through the virtual-pointer backend
- **WHEN** 3000 moves are sent without a pause, faster than the compositor reads them, and then one more to (500, 400)
- **THEN** every move SHALL succeed, and the compositor SHALL report the pointer at (500, 400), within one logical pixel

Verified in CI against the headless PlatynUI compositor. A move that finds the compositor's socket full waits for it instead of failing; the wait logic is unit-tested with a socket that stays full.

#### Scenario: A target beyond the desktop is clamped

- **GIVEN** the same compositor, driven through the virtual-pointer backend
- **WHEN** the pointer is moved to (5000, -50)
- **THEN** the compositor SHALL report the pointer at the desktop's top-right corner, (3072, 0), within one logical pixel

Verified in CI against the headless PlatynUI compositor.

#### Scenario: A rotated and offset layout on niri

- **GIVEN** a niri session with the outputs of "Outputs offset without a flush neighbour"
- **WHEN** the pointer is moved through the virtual-pointer backend to (100, 20) and to the centre of each monitor as desktop info reports it
- **THEN** the pointer SHALL land at each of these points

Manual check on the maintainer's niri desktop; no CI runner has a niri session.

### Requirement: Every device acts on the same desktop coordinates

A rectangle in desktop coordinates SHALL mean the same place for every Wayland device: a highlight SHALL frame it and a screenshot of it SHALL capture it, on every output and at every scale.

#### Scenario: A highlight of a reported monitor frames that monitor

- **GIVEN** a headless PlatynUI compositor with two 1920×1080 outputs side by side at scale 1.25
- **WHEN** the second monitor's bounds as desktop info reports them, inset by 10 on each side, are highlighted
- **THEN** a screenshot SHALL show the frame along that inset rectangle on the second output, at the output's scale

Verified in CI against the headless PlatynUI compositor.
