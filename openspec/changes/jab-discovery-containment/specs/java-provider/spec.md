# Spec Delta

## ADDED Requirements

### Requirement: A window a backend holds stays claimed without a node

A window that a backend has served, and now holds because it cannot ask about it (its JVM does not answer, or the backend's channel is held by another JVM), SHALL count as one that backend can serve (`jab-provider`, *A window stays held until the bridge answers for it*). It SHALL stay claimed, SHALL yield no node, and SHALL NOT be reported as unreachable while it is held.

#### Scenario: A held window stays claimed without a node

- **GIVEN** a backend that reports a window it served before as held
- **WHEN** the Java provider enumerates the desktop
- **THEN** the window stays claimed, the provider yields no node for it, reports no enablement diagnostic for it, and offers its process to the in-JVM agent
- **NOTE:** Verifiable at unit level with the Java provider's stub backend.
