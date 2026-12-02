# Spec Delta

## MODIFIED Requirements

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
