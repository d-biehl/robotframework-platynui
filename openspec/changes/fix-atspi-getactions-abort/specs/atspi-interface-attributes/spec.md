# Spec Delta

## Purpose

How the AT-SPI provider exposes the data of an element's AT-SPI interfaces as `native:<Interface>.<Property>` attributes, and that reading them never harms the application under test, including on toolkit bridges with known defects.

## ADDED Requirements

### Requirement: The action list is read action by action

For an element that offers the AT-SPI Action interface, the provider SHALL list `native:Action.NActions` and `native:Action.Actions`. It SHALL build `native:Action.Actions` from the action count and, for each action index, the action's name, localized name, description and key binding, each asked for separately. It SHALL NOT call `GetActions`: in at-spi2-atk before at-spi2-core 2.46, that call aborts the application.

#### Scenario: Listing every attribute leaves an ATK application running

- **GIVEN** the GTK 2 fixture on the RHEL 8 lane (at-spi2-atk 2.26), with `button-basic` on the tree
- **WHEN** every attribute of `button-basic` is read through the XPath query `.//*[@Name="button-basic"]/@*`
- **THEN** the query SHALL return the attributes with their values
- **AND** the fixture SHALL still be running, with `button-basic` still on the tree
- **NOTE** Real provider only: the RHEL 8 lane's `tests/acceptance/gtk2` catalog suite. The test reads `@*` and no `native:` attribute by name, so it stays provider-independent.

#### Scenario: Every catalog control survives listing its attributes

- **GIVEN** the GTK 2 fixture on the RHEL 8 lane, idle, with its catalog controls on the tree
- **WHEN** every attribute of each idle catalog control is read through an `@*` query
- **THEN** every query SHALL return, and the fixture SHALL still be running afterwards
- **NOTE** Real provider only, same suite. Several catalog controls offer actions there, among them the button and the menu-bar entries.

#### Scenario: An element without the Action interface lists no action attributes

- **GIVEN** an AT-SPI element whose interfaces do not include Action
- **WHEN** its native attributes are listed
- **THEN** neither `native:Action.NActions` nor `native:Action.Actions` SHALL be listed
- **NOTE** Verified on the provider's attribute listing in isolation.

### Requirement: Each action carries its four strings as reported

`native:Action.Actions` SHALL be an array with one object per action, in index order. Each object SHALL carry `Name` (the action's machine-readable name), `LocalizedName`, `Description` and `KeyBinding`, each taken exactly as its own read reported it, the empty string included. Where a bridge's `GetActions` works and answers as AT-SPI defines it (localized name, description, key binding), each object's `LocalizedName`, `Description` and `KeyBinding` SHALL equal that action's `GetActions` entry.

#### Scenario: The four strings of an action are mapped as reported

- **GIVEN** an AT-SPI element with one action whose name is `click`, localized name ` Click `, description `""` and key binding `<Alt>c`
- **WHEN** its `native:Action.Actions` is mapped
- **THEN** it SHALL be one object with `Name` `click`, `LocalizedName` ` Click `, `Description` `""` and `KeyBinding` `<Alt>c`
- **NOTE** Verified on the provider's mapping in isolation.

#### Scenario: Actions keep their index order

- **GIVEN** an AT-SPI element with three actions named `activate`, `press` and `release` at indexes 0, 1 and 2
- **WHEN** its `native:Action.Actions` is mapped
- **THEN** the array SHALL hold three objects whose `Name`s are `activate`, `press` and `release`, in that order
- **NOTE** Verified on the provider's mapping in isolation.

#### Scenario: The per-action reads match GetActions on a fixed bridge

- **GIVEN** GTK 3, GTK 4 and egui fixture elements that offer actions, on a host whose AT-SPI stack is at-spi2-core 2.46 or later
- **WHEN** `native:Action.Actions` is read for each, and `GetActions` is called on the same element
- **THEN** for every action, `LocalizedName`, `Description` and `KeyBinding` SHALL equal the strings of that action's `GetActions` entry
- **NOTE** Real providers only, checked once by a comparison script against the running fixtures, not by a permanent test: acceptance suites do not read `native:` attributes.

#### Scenario: A bridge without GetLocalizedName gives no localized name

- **GIVEN** a Qt fixture button whose first action is named `Press` with the description `Triggers the action`, on a Qt whose bridge answers `GetLocalizedName` with an error reply
- **WHEN** its `native:Action.Actions` is read
- **THEN** the first object SHALL carry `Name` `Press`, `Description` `Triggers the action` and `KeyBinding` as reported
- **AND** it SHALL carry no `LocalizedName`
- **NOTE** Real provider only, checked once on the Qt fixture (Qt 6.11.2 from PySide6) by the same comparison script. The mapping itself is the error-reply case of *A failed description read drops only the description*.

#### Scenario: An element with no actions has an empty list

- **GIVEN** an AT-SPI element that offers the Action interface and reports `NActions` 0
- **WHEN** its `native:Action.Actions` is read
- **THEN** it SHALL be an empty array, and no per-action read SHALL be made
- **NOTE** Verified on the provider's mapping in isolation.

#### Scenario: A negative action count counts as none

- **GIVEN** an AT-SPI element that reports `NActions` -1
- **WHEN** its `native:Action.Actions` is read
- **THEN** it SHALL be an empty array, and no per-action read SHALL be made
- **NOTE** Verified on the provider's mapping in isolation.

### Requirement: A failed action read narrows the value

When one per-action read fails with an error reply, the provider SHALL leave only that key out of that action's object and SHALL keep the other keys and actions. When the action count cannot be read, or any action read times out, `native:Action.Actions` SHALL have no value, and the provider SHALL make no further call for it. One read of the attribute therefore waits for at most one call timeout.

#### Scenario: A failed description read drops only the description

- **GIVEN** an AT-SPI element with two actions, where reading the description of action 1 fails with an error reply and every other read succeeds
- **WHEN** its `native:Action.Actions` is mapped
- **THEN** the object of action 1 SHALL carry `Name`, `LocalizedName` and `KeyBinding` but no `Description`
- **AND** the object of action 0 SHALL carry all four keys
- **NOTE** Verified on the provider's mapping in isolation.

#### Scenario: An unreadable action count leaves the value missing

- **GIVEN** an AT-SPI element that offers the Action interface but whose `NActions` read fails
- **WHEN** its `native:Action.Actions` is read
- **THEN** the attribute SHALL have no value, and no per-action read SHALL be made
- **NOTE** Verified on the provider's mapping in isolation.

#### Scenario: A timeout stops reading the action list

- **GIVEN** an AT-SPI element with three actions whose application stops answering after the localized name of action 0 has been read
- **WHEN** its `native:Action.Actions` is read
- **THEN** the attribute SHALL have no value
- **AND** the provider SHALL make no call after the first one that timed out, and the read SHALL return within one call timeout of that call
- **NOTE** Verified on the provider's mapping in isolation, with reads that never complete standing in for the application.
