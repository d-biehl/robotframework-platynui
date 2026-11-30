# Spec Delta

## ADDED Requirements

### Requirement: A pointer target lands on a monitor

A pointer target on no monitor SHALL move to the nearest point on a monitor, its edges included, and so SHALL a drag's start and end and every position a path move sends. A target on a monitor SHALL stay as it is. Without monitor information, targets SHALL be clamped to the desktop bounds.

#### Scenario: A target in a gap between monitors

- **GIVEN** the mock desktop, whose monitors (−2160, −840, 2160, 3840), (0, 0, 3840, 2160) and (3840, 540, 1920, 1080) leave gaps inside their bounding rectangle
- **WHEN** the pointer is moved to (5000, 100), above the right monitor
- **THEN** the pointer SHALL be at (5000, 540), the nearest point on the right monitor

Verified by a BareMetal mock suite and by the pointer engine's unit tests.

#### Scenario: A target beyond every monitor

- **GIVEN** the mock desktop
- **WHEN** the pointer is moved to (9000, −2000)
- **THEN** the pointer SHALL be at (5760, 540), the right monitor's top-right corner

Verified by a BareMetal mock suite.

#### Scenario: A target on a monitor stays where it is

- **GIVEN** the mock desktop
- **WHEN** the pointer is moved to (1000, 1000)
- **THEN** the pointer SHALL be at (1000, 1000)

Verified by a BareMetal mock suite.

#### Scenario: A path move does not leave the monitors

- **GIVEN** the mock desktop and the pointer at (−1000, 2900) on the left monitor
- **WHEN** the pointer moves along a path to (5000, 1000) on the right monitor, a line that crosses the gap below the centre monitor
- **THEN** every position the pointer device receives SHALL lie on a monitor, and the last one SHALL be (5000, 1000)

Verified by the pointer engine's unit tests over the mock pointer's recorded positions.

#### Scenario: A desktop without monitor information

- **GIVEN** desktop info with bounds (0, 0, 1920, 1080) and no monitors
- **WHEN** the pointer is moved to (2500, −100)
- **THEN** the pointer SHALL be at (1920, 0)

Verified by the pointer engine's unit tests.

#### Scenario: A gap on a real compositor

- **GIVEN** a headless PlatynUI compositor with a 1920×1080 output at (0, 0) and a 1280×720 output at (1920, 300)
- **WHEN** the pointer is moved to (2400, 100), above the second output
- **THEN** the compositor SHALL report the pointer at (2400, 300), within one pixel

Verified in CI against the headless PlatynUI compositor.

### Requirement: Pointer moves use the monitors as they are now

Every pointer action SHALL keep its targets on the monitors the platform reports when the action starts, not on those reported when the runtime was created.

#### Scenario: The layout changes during a run

- **GIVEN** a runtime on the mock desktop
- **WHEN** the mock monitors are replaced by a single monitor (0, 0, 800, 600), and the pointer is then moved to (1000, 1000)
- **THEN** the pointer SHALL be at (800, 600)

Verified by a runtime test through the mock platform's monitor hook.
