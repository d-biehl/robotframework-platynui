# menu-item-namespace Specification

## Purpose

The `item` XPath namespace is defined as data items belonging to a collection container (`ListItem`, `TreeItem`, `TableCell`, ...). A menu entry is not that: it is an invokable control — activatable like a button, possibly owning a submenu — so classifying it under `item` contradicted the namespace's own definition, disagreed with the Windows UIA provider (which classifies menu entries as controls), and made the same logical locator non-portable (`//item:MenuItem` on Linux vs `//MenuItem` on Windows). This capability pins menu-entry roles to the default `control` namespace on every provider, so one menu-entry locator works across platforms. The `item` namespace stays reserved for genuine collection data items, and holds them on every provider, Windows UIA included, which decides it from the control type.

## Requirements

### Requirement: Menu-entry roles are classified in the control namespace

Menu-entry roles SHALL be in the default `control` XPath namespace and MUST NOT be in the `item` namespace: a menu entry is an invokable control, not a collection's data item. This applies to `MenuItem` and its variants surfaced as menu entries: on AT-SPI the roles `MenuItem`, `CheckMenuItem`, `RadioMenuItem` (all emitted as `MenuItem`), and `TearoffMenuItem` (emitted as `TearoffMenuItem`).

The menu container roles `Menu`, `MenuBar` and `PopupMenu` SHALL remain in the `control` namespace.

#### Scenario: A menu item resolves in the control namespace

- **WHEN** an application menu is opened and a menu entry is queried
- **THEN** the entry SHALL be matched by `//MenuItem` (the default `control` namespace)
- **AND** `//item:MenuItem` SHALL NOT match it
- *(Verifiable against a real provider — AT-SPI.)*

#### Scenario: Check and radio menu entries behave like plain menu items

- **WHEN** a checkable or radio menu entry is queried
- **THEN** it SHALL be exposed under the role name `MenuItem` in the `control` namespace, the same as a plain menu entry

#### Scenario: Menu containers stay in the control namespace

- **WHEN** a `Menu`, `MenuBar`, or `PopupMenu` is queried
- **THEN** it SHALL be matched in the default `control` namespace, unchanged by this capability

### Requirement: Menu-item namespace is consistent across providers

The namespace of a menu entry SHALL NOT depend on which platform accessibility technology surfaced it. A locator written against a menu entry SHALL be portable between the AT-SPI provider and the Windows UIA provider without changing its namespace prefix.

#### Scenario: The same locator matches menu items on AT-SPI and Windows UIA

- **WHEN** the same menu-entry locator `//MenuItem` is evaluated against the AT-SPI provider and against the Windows UIA provider
- **THEN** it SHALL resolve the menu entry on both, because both classify menu entries in the `control` namespace
- *(Windows UIA classifies by control type, and `MenuItem` is not one of its entry types; verifiable only against real providers.)*

### Requirement: Collection data-item roles are in the item namespace

Roles that genuinely represent data items of a collection container — including `ListItem`, `TreeItem`, `TableCell`, `TableRow`, `TabItem`, and the column/row header roles — SHALL be in the `item` namespace on every provider.

#### Scenario: List and tree items are unaffected

- **WHEN** a list row or tree node is queried
- **THEN** it SHALL still be matched by `//item:ListItem` / `//item:TreeItem` respectively
- *(Verifiable against a real provider — AT-SPI.)*

### Requirement: Windows UIA decides the item namespace from the control type

The Windows UIA provider SHALL decide the namespace from the control type, whatever UI Automation reports as `IsControlElement` or `IsContentElement`: the control types `ListItem`, `TreeItem`, `TabItem`, `DataItem` and `HeaderItem` SHALL be in the `item` namespace, every other control type in the `control` namespace.

#### Scenario: Tab headers are items on Windows

- **GIVEN** the WinForms test window with its tab control `tabMain`
- **WHEN** `.//*[@Id="tabMain"]/item:TabItem` and `.//*[@Id="tabMain"]/TabItem` are queried
- **THEN** the first SHALL match the five tab headers and the second none
- *(Verifiable only against the Windows UIA provider.)*

#### Scenario: Rows, column headers and cells are items on Windows

- **GIVEN** the WinForms test window with the list `listMain` in details view and the table `gridMain`
- **WHEN** their entries are queried
- **THEN** the column headers of `listMain` SHALL be matched by `item:HeaderItem` and its rows by `item:ListItem`
- **AND** the cells of `gridMain` SHALL be matched by `item:DataItem`, and `DataItem` without a prefix SHALL match none of them
- *(Verifiable only against the Windows UIA provider.)*

### Requirement: A UIA Tree element with the SelectionItem pattern is a tree item

An element that UI Automation reports as a `Tree` and that supports the `SelectionItem` pattern — a node of a WinForms tree on .NET Framework — SHALL be exposed as `item:TreeItem`; a `Tree` without that pattern stays `Tree` in the `control` namespace.

#### Scenario: A WinForms tree node is a tree item

- **GIVEN** the WinForms test window with its tree `treeMain` expanded, whose nodes UI Automation reports as `Tree` with the `SelectionItem` pattern
- **WHEN** the nodes below `treeMain` are queried
- **THEN** each SHALL be matched by `item:TreeItem`
- **AND** `treeMain` itself SHALL be matched by `Tree` in the `control` namespace
- *(Verifiable only against the Windows UIA provider.)*
