# desktop-info Specification

## Purpose

The desktop information a runtime reports — the desktop's bounds and its monitors with their bounds and scale factors — both through the runtime's desktop info and through the desktop element's attributes, and that it describes the monitors as the platform reports them when it is read, not as they were when the runtime was created.

## Requirements

### Requirement: Desktop info describes the monitors as they are now

The runtime's desktop info, and the desktop element's bounds, display count and monitors, SHALL describe the monitors the platform reports at the time they are read. When the platform cannot be read, the last desktop info that was read SHALL be reported, and the failure SHALL be recorded at debug level. A desktop element that outlives its runtime SHALL NOT keep the runtime's platform connection open, and SHALL report the last desktop info that was read.

#### Scenario: The layout changes during a run

- **GIVEN** a runtime on the mock desktop
- **WHEN** the mock monitors are replaced by a single monitor (0, 0, 800, 600)
- **THEN** the runtime's desktop info SHALL report bounds (0, 0, 800, 600) and that one monitor
- **AND** the desktop element's `Bounds` SHALL be (0, 0, 800, 600) and its display count 1

Verified by a runtime test through the mock platform's monitor hook.

#### Scenario: A failed read keeps the last known layout

- **GIVEN** a runtime on the mock desktop whose desktop info was read once
- **WHEN** the next read of the platform fails
- **THEN** the runtime's desktop info SHALL still report the mock desktop's bounds and monitors
- **AND** a debug record SHALL name the failure

Verified by a runtime test through the mock platform's monitor hook.

#### Scenario: A desktop element outlives its runtime

- **GIVEN** the desktop element of a runtime on the mock desktop
- **WHEN** the runtime is dropped, and the mock monitors are then replaced by a single monitor (0, 0, 800, 600)
- **THEN** the element's `Bounds` SHALL still be the mock desktop's bounds (−2160, −840, 7920, 3840)

Verified by a runtime test through the mock platform's monitor hook.
