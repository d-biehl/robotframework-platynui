# Spec Delta

## ADDED Requirements

### Requirement: A pointer target lands on a monitor

A pointer target on no monitor SHALL move to the nearest pixel of a monitor, and so SHALL a drag's start and end. A monitor covers its left and top edge, while its right and bottom edge belong to the area beyond it, so a target beyond them SHALL end on the monitor's last column or row. A target on a monitor SHALL stay as it is. Without monitor information, targets SHALL be kept on the desktop bounds in the same way.

#### Scenario: A target in a gap between monitors

- **GIVEN** the mock desktop, whose monitors (−2160, −840, 2160, 3840), (0, 0, 3840, 2160) and (3840, 540, 1920, 1080) leave gaps inside their bounding rectangle
- **WHEN** the pointer is moved to (5000, 100), above the right monitor
- **THEN** the pointer SHALL be at (5000, 540), the nearest point on the right monitor

Verified by a BareMetal mock suite and by the pointer engine's unit tests.

#### Scenario: A target beyond every monitor

- **GIVEN** the mock desktop
- **WHEN** the pointer is moved to (9000, −2000)
- **THEN** the pointer SHALL be at (5759, 540), the right monitor's top-right pixel

Verified by a BareMetal mock suite.

#### Scenario: A target below a monitor

- **GIVEN** the mock desktop
- **WHEN** the pointer is moved to (5000, 1700), below the right monitor, which ends at y 1620
- **THEN** the pointer SHALL be at (5000, 1619), on the right monitor's last row

Verified by a BareMetal mock suite and by the pointer engine's unit tests.

#### Scenario: A target on a monitor stays where it is

- **GIVEN** the mock desktop
- **WHEN** the pointer is moved to (1000, 1000)
- **THEN** the pointer SHALL be at (1000, 1000)

Verified by a BareMetal mock suite.

#### Scenario: A desktop without monitor information

- **GIVEN** desktop info with bounds (0, 0, 1920, 1080) and no monitors
- **WHEN** the pointer is moved to (2500, −100)
- **THEN** the pointer SHALL be at (1919, 0)

Verified by the pointer engine's unit tests.

#### Scenario: A gap on a real compositor

- **GIVEN** a headless PlatynUI compositor with a 1920×1080 output at (0, 0) and a 1280×720 output at (1920, 300)
- **WHEN** the pointer is moved to (2400, 100), above the second output
- **THEN** the compositor SHALL report the pointer at (2400, 300), within one pixel

Verified in CI against the headless PlatynUI compositor.

#### Scenario: A gap between X11 monitors

- **GIVEN** an X11 session whose 1920×1080 screen is split into the RandR monitors (0, 0, 960, 1080) and (1200, 0, 720, 600)
- **WHEN** the pointer is moved to (1150, 300), in the gap between them
- **THEN** the pointer SHALL be at (1200, 300), the nearest point on the second monitor

Verified in the X11 acceptance lane, with the monitors defined by `xrandr --setmonitor` under Xvfb.

#### Scenario: A gap right of an X11 monitor

- **GIVEN** the same X11 session
- **WHEN** the pointer is moved to (1000, 300), just right of the first monitor, which ends at x 960
- **THEN** the pointer SHALL be at (959, 300), on the first monitor's last column

Verified in the X11 acceptance lane, where Xvfb would leave the pointer in the gap at x 960.

### Requirement: A path move stays on the monitors

A path move, a drag's included, SHALL take the monitors as one connected area. Where the path runs on monitors, it SHALL stay as it is. Where it would run through an area no monitor covers between two monitors that touch, it SHALL instead go from the one it leaves over their shared edge to the other, in steps no longer than the path's own. Between monitors that do not touch, the path SHALL stay as it is.

#### Scenario: A path across a shared edge is unchanged

- **GIVEN** the mock desktop and the pointer at (−1000, 1000) on the left monitor
- **WHEN** the pointer moves along a path to (1000, 1000) on the centre monitor, across the edge the two share
- **THEN** the positions SHALL be those the same move sends on a desktop without gaps

Verified by the pointer engine's unit tests.

#### Scenario: A path around a gap runs over the shared edge

- **GIVEN** the mock desktop and the pointer at (−1000, 2900) on the left monitor
- **WHEN** the pointer moves along a path to (5000, 1000) on the right monitor, a line that crosses the gap below the centre monitor
- **THEN** every position SHALL lie on a monitor, the path SHALL pass (0, 2159), the last pixel of the edge the left and centre monitors share, no step SHALL be longer than the path's own steps, and the last position SHALL be (5000, 1000)

Verified by the pointer engine's unit tests over the recorded positions.

#### Scenario: Monitors that touch only at a corner

- **GIVEN** monitors (0, 0, 1920, 1080) and (1920, 1080, 1920, 1080), and the pointer at (1000, 500)
- **WHEN** the pointer moves along a path to (3000, 1600)
- **THEN** every position SHALL lie on a monitor, and the path SHALL pass (1920, 1080), the corner the two share, without a step longer than the path's own

Verified by the pointer engine's unit tests.

#### Scenario: Monitors that do not touch

- **GIVEN** monitors (0, 0, 1920, 1080) and (2400, 0, 1920, 1080), and the pointer at (1000, 500)
- **WHEN** the pointer moves along a path to (3000, 500)
- **THEN** the positions SHALL be those the same move sends on a desktop without gaps, and the last SHALL be (3000, 500)

Verified by the pointer engine's unit tests.

### Requirement: Pointer moves use the monitors as they are now

Every pointer action SHALL keep its targets on the monitors the platform reports when the action starts, not on those reported when the runtime was created.

#### Scenario: The layout changes during a run

- **GIVEN** a runtime on the mock desktop
- **WHEN** the mock monitors are replaced by a single monitor (0, 0, 800, 600), and the pointer is then moved to (1000, 1000)
- **THEN** the pointer SHALL be at (799, 599), the monitor's bottom-right pixel

Verified by a runtime test through the mock platform's monitor hook.
