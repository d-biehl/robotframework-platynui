## ADDED Requirements

### Requirement: A Java agent call timeout of zero or less is reported

A Java agent call timeout (`agent.call_timeout_ms` of `providers.java`) of zero or less SHALL NOT be dropped silently: it SHALL be reported as a warning naming the component, the key and the value, and the default SHALL apply.

#### Scenario: A Java agent call timeout of zero

- **GIVEN** `config={'providers': {'java': {'agent': {'call_timeout_ms': 0}}}}`
- **WHEN** a runtime is created
- **THEN** a warning SHALL name `providers.java`, `agent.call_timeout_ms` and the value `0`
- **AND** the agent's default call timeout SHALL apply
- **NOTE** Windows only. A negative value is reported the same way; a positive value and an absent key are not reported.
