# Spec Delta

## MODIFIED Requirements

### Requirement: Fallbacks that change an action's effect are reported

PlatynUI SHALL record the following fallbacks, in which an action proceeds differently from what was asked, and every fallback record it adds or changes, as stated:

- A pointer target on no monitor, moved to the nearest point on one, SHALL be reported as a warning.
- Keys that could not be released after a keyboard error SHALL be reported as an error.
- A window that did not become the foreground window after activation SHALL be recorded at debug level.
- A failed automatic activation before an action SHALL be recorded at debug level, with the element and the reason, and the action SHALL proceed.

#### Scenario: A clamped pointer target is reported

- **GIVEN** a pointer target on no monitor
- **WHEN** the pointer moves there
- **THEN** a warning SHALL give the requested and the actual coordinates

#### Scenario: Keys that stay pressed are reported

- **GIVEN** a keyboard sequence that fails, and a release of the pressed keys that fails as well
- **WHEN** the keyword returns its error
- **THEN** an error record SHALL say how many keys may remain held down

#### Scenario: A failed automatic activation is traceable

- **GIVEN** `auto_activate` enabled, and an element whose window cannot be brought to the front
- **WHEN** a pointer or keyboard keyword acts on it
- **THEN** the keyword SHALL proceed
- **AND** the Robot Framework log at debug level SHALL name the element and the activation error
