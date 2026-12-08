## ADDED Requirements

### Requirement: Extents are asked only of elements that offer Component

The AT-SPI provider SHALL ask an element for its extents only when the element's interfaces include Component. An element without it, or whose interfaces cannot be read, SHALL have no extents, and the provider SHALL make no Component call for it. This SHALL hold for the element's own bounds and for every read that needs an ancestor's extents, such as deciding whether that ancestor is a window of its own.

#### Scenario: Reading visibility leaves no assertion in an ATK application

- **GIVEN** the GTK 2 fixture on the RHEL 8 lane (at-spi2-atk 2.26), whose application node does not offer Component
- **WHEN** `IsInView` and `VisibleBounds` of `button-basic` are read
- **THEN** both reads SHALL return a value
- **AND** the fixture's output SHALL contain no `ATK_IS_COMPONENT` assertion
- **NOTE** Real provider only: the GTK 2 catalog suite on the RHEL 8 lane, which reads the fixture's log from the results directory.

#### Scenario: An element without Component makes no extents call

- **GIVEN** an AT-SPI element whose interfaces are Accessible and Application only
- **WHEN** its extents are needed
- **THEN** there SHALL be none, and no Component call SHALL be made
- **NOTE** Verified on the provider's gate in isolation.

#### Scenario: An element whose interfaces cannot be read makes no extents call

- **GIVEN** an AT-SPI element whose `GetInterfaces` read timed out
- **WHEN** its extents are needed
- **THEN** there SHALL be none, and no Component call SHALL be made
- **NOTE** Verified on the provider's gate in isolation.

#### Scenario: Elements with Component keep their bounds

- **GIVEN** the GTK 2, GTK 3, GTK 4, Qt and egui fixtures
- **WHEN** their acceptance suites run
- **THEN** they SHALL pass as before the change, clicks and `IsInView` checks included
- **NOTE** Real providers only: the RHEL 8 lane, the X11 lane and the compositor lane.
