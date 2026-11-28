# Spec Delta

## MODIFIED Requirements

### Requirement: An identified PlatynUI session is not silently downgraded

When a session is identified as PlatynUI but its control channel is not usable, every capability that needs that channel SHALL fail with an error that names the control-socket path and the underlying cause. The backend SHALL NOT fall back to the behaviour it uses for an unrecognised compositor, and SHALL NOT report the session as unrecognised, because that fallback is what turns an unusable control channel into results that look plausible but are wrong.

#### Scenario: An identified session with an unusable control channel fails by name

- **GIVEN** a session identified as PlatynUI by its environment, whose control socket is missing or refuses connections
- **WHEN** a window-manager operation or a screenshot is requested
- **THEN** each SHALL fail with an error naming the control-socket path and the underlying cause
- **AND** the error SHALL NOT claim that the compositor is unrecognised or unsupported
- **AND** a highlight, which is drawn over the Wayland connection and does not need the control channel, SHALL succeed
- **NOTE** Verifiable only against a real compositor in a separate PID namespace (`just test-wayland-pidns`).

#### Scenario: A control channel that dies mid-session does not re-classify the compositor

- **GIVEN** a session identified as PlatynUI whose control channel worked at initialization and has since stopped answering
- **WHEN** the next gated operation is requested
- **THEN** it SHALL fail with an error naming the control-socket path
- **AND** the session SHALL remain identified as PlatynUI, so the failure is reported rather than replaced by foreign-compositor behaviour
- **NOTE** Verifiable only against a real compositor that is shut down during the session.
