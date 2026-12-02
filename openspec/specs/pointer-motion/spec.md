# pointer-motion Specification

## Purpose

Defines how a pointer move turns into motion events: the path ends with a paced approach, so the
toolkit under the pointer sees separate motion over the target before a click, even when it merges
the input it reads per frame. Also defines the parameters that control the approach on every
surface.

## Requirements

### Requirement: A pointer move along a path ends with a paced approach

When a pointer move follows a path (every motion mode except `Direct`), its last `approach_steps`
motion events SHALL each be delivered no sooner than `approach_interval` after the motion event
before them, including the first of them. Each SHALL be at a different integer pixel position, and
the last SHALL be exactly at the target. The approach SHALL apply to every action that moves the
pointer along a path: move, click, multi-click, scroll with a target, and drag.

#### Scenario: Default move ends with three paced steps

- **GIVEN** the default pointer profile
- **WHEN** the pointer moves 50 px in the `Linear` mode
- **THEN** the last 3 motion events SHALL each come at least 20 ms after the one before them
- **AND** they SHALL be at 3 different integer pixel positions, the last one exactly at the target

Verified with the runtime's recording pointer device and recorded sleeps (mock-verifiable).

#### Scenario: Click target is approached before the press

- **GIVEN** the default pointer profile
- **WHEN** a click targets a point 50 px away
- **THEN** the paced approach SHALL finish before the button press, and the press SHALL happen at
  the target

Verified with the runtime's recording pointer device (mock-verifiable).

#### Scenario: Every path mode ends with the approach

- **GIVEN** the default pointer profile with the motion mode set to `Bezier`, `Overshoot` or `Jitter`
- **WHEN** the pointer moves 50 px
- **THEN** the move SHALL end with the same paced approach as in the `Linear` mode, the last motion
  event exactly at the target

Verified with the runtime's recording pointer device (mock-verifiable).

### Requirement: The approach is skipped when there is nothing to approach

A move in the `Direct` motion mode SHALL stay one motion event straight to the target, with no
approach. A move of zero distance SHALL produce no paced approach. A move shorter than
`approach_steps` pixels SHALL pace only as many steps as it has different integer pixel positions
to visit.

#### Scenario: Direct mode is a single jump

- **GIVEN** the motion mode `Direct`
- **WHEN** the pointer moves 50 px
- **THEN** exactly one motion event SHALL be delivered, at the target, with no approach interval
  waited

#### Scenario: Pointer already on the target

- **GIVEN** the pointer already at the target point
- **WHEN** a move or click targets that point
- **THEN** no paced approach SHALL be waited

#### Scenario: Very short move

- **GIVEN** the default pointer profile
- **WHEN** the pointer moves 1 px
- **THEN** exactly one paced step SHALL be delivered, at the target

### Requirement: The approach is configurable and can be turned off

The pointer profile SHALL have two parameters for the approach: `approach_steps` (a whole number,
default 3) and `approach_interval` (a duration, default 20 ms). Either set to 0 SHALL turn the
approach off, so the move follows only its path timing. Both SHALL be settable on the profile and
per action, and both SHALL be reported by the profile like the other pointer parameters.

#### Scenario: Approach turned off by steps

- **GIVEN** a profile with `approach_steps` set to 0
- **WHEN** the pointer moves 50 px in the `Linear` mode
- **THEN** no motion event SHALL wait for an approach interval

#### Scenario: Approach turned off by interval

- **GIVEN** a profile with `approach_interval` set to 0
- **WHEN** the pointer moves 50 px in the `Linear` mode
- **THEN** no motion event SHALL wait for an approach interval

#### Scenario: Per-action override wins over the profile

- **GIVEN** a profile with the default approach
- **WHEN** a single move is given the override `approach_steps` 5 and `approach_interval` 30 ms
- **THEN** that move SHALL end with 5 paced steps at least 30 ms apart
- **AND** the next move without overrides SHALL use the profile's 3 steps at 20 ms again

### Requirement: The approach is part of the move's duration

The approach SHALL count toward the move's duration, not come on top of it. A move SHALL take at
least `approach_steps × approach_interval`, so a short move still gets the full interval. A longer
move SHALL keep its usual duration, with the approach taken from its end. A non-zero
`max_move_duration` SHALL cap the whole move, approach included, shortening the intervals evenly.
With `move_time_per_pixel` and `max_move_duration` both 0, the move SHALL run without an approach.

#### Scenario: Short move takes at least the approach time

- **GIVEN** the default pointer profile (800 µs per pixel, so 40 ms of path time for 50 px)
- **WHEN** the pointer moves 50 px in the `Linear` mode
- **THEN** the move SHALL take at least 60 ms, with the 3 approach steps at least 20 ms apart

Verified with the recorded sleeps (mock-verifiable).

#### Scenario: Long move keeps its duration

- **GIVEN** the default pointer profile (400 ms of path time for 500 px)
- **WHEN** the pointer moves 500 px in the `Linear` mode
- **THEN** the move SHALL take its usual 400 ms, not 460 ms
- **AND** its last 3 steps SHALL be at least 20 ms apart

Verified with the recorded sleeps (mock-verifiable).

#### Scenario: A short cap shortens the intervals

- **GIVEN** a profile with `max_move_duration` 30 ms and the default approach
- **WHEN** the pointer moves 50 px in the `Linear` mode
- **THEN** the move SHALL take no more than 30 ms in total
- **AND** its 3 approach steps SHALL be evenly spaced, at least 10 ms apart

Verified with the recorded sleeps (mock-verifiable).

#### Scenario: Zero move time means no approach

- **GIVEN** a profile with `move_time_per_pixel` 0 and `max_move_duration` 0
- **WHEN** the pointer moves 50 px in the `Linear` mode
- **THEN** no motion event SHALL wait for an approach interval

Verified with the recorded sleeps (mock-verifiable).

### Requirement: The approach parameters are available on every pointer surface

The approach parameters SHALL be usable wherever the other pointer timing parameters are: the
Python bindings (profile dict and per-call overrides, the interval in milliseconds as
`approach_interval_ms`), the CLI pointer commands (`--approach-steps`, `--approach-interval` in
milliseconds), the BareMetal `pointer_profile` import setting and `overrides` argument, and the
high-level library's pointer settings.

#### Scenario: Robot Framework turns the approach off for one click

- **GIVEN** a BareMetal suite on the mock provider
- **WHEN** `Pointer Click` is called with `overrides=${{ {"approach_steps": 0} }}`
- **THEN** the click SHALL succeed and land on its target

Verified in the mock lane; the timing itself is covered by the runtime scenarios above.

#### Scenario: CLI accepts the approach flags

- **WHEN** `platynui-cli pointer move --point 100,100 --approach-steps 2 --approach-interval 10`
  is run
- **THEN** the move SHALL end with 2 paced steps at least 10 ms apart

### Requirement: Invalid approach values are handled like other pointer parameters

A step count that is not a non-negative whole number SHALL be rejected with an error that names
the parameter, before the pointer moves. A negative interval SHALL count as 0, like every other
pointer duration, and so turn the approach off.

#### Scenario: Negative interval turns the approach off

- **WHEN** an override sets `approach_interval_ms` to a negative number
- **THEN** the move SHALL run without an approach, as with an interval of 0

#### Scenario: Negative step count is rejected

- **WHEN** an override sets `approach_steps` to a negative number or a non-integer
- **THEN** the call SHALL fail with an error that names `approach_steps`, and the pointer SHALL
  not move

### Requirement: A click straight after opening a GTK 3 menu activates the item

With the default pointer profile, clicking a GTK 3 menu item straight after the click that opened
its menu SHALL activate the item, even when the path to the item arrives at the toolkit as a burst.

#### Scenario: Menu bar item activates right after opening the menu

- **GIVEN** the GTK 3 test app in a real lane (compositor or X11)
- **WHEN** the test clicks `menu-file` and then straight away `menu-file-new`
- **THEN** the `last-action-menu-file-new` label SHALL appear

Only verifiable against the real GTK 3 toolkit, never the mock. Covered by the existing test
`Activating A Menu Bar Item Updates The Last Action`.

#### Scenario: Burst path still activates the item

- **GIVEN** the GTK 3 test app in a real lane, and the click on `menu-file-new` given the override
  `move_time_per_pixel_us` 1, so the path before the approach is sent as one burst
- **WHEN** the test clicks `menu-file` and then straight away `menu-file-new`
- **THEN** the `last-action-menu-file-new` label SHALL appear

Only verifiable against the real GTK 3 toolkit, as a check during implementation (not a committed
test). Whether GTK 3 merges the burst depends on how busy it is: a fast local machine reads the
motion in time even without the approach, so the scenario passes there but does not exercise the
merging. The CI compositor lane is where the merging happens.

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
