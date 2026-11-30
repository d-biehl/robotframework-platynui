# Spec Delta

## Purpose

What part of an element can be seen, and what follows from it: the `VisibleBounds` attribute, `IsInView` as "something of the element can be seen", and a default `ActivationPoint` inside the visible part. The meaning is the same on every provider, so a test reads the same answer on every platform.

## ADDED Requirements

### Requirement: An element reports the part of it that can be seen

Every element that reports `control:Bounds` SHALL also report `control:VisibleBounds`: the intersection of its `Bounds` with the area its ancestors leave visible, the desktop's bounds included. When nothing of the element can be seen, `VisibleBounds` SHALL be an empty rectangle (width or height 0). The runtime SHALL offer the rectangle's component aliases (`VisibleBounds.X`, `VisibleBounds.Width`, …) as for every rectangle.

#### Scenario: A fully visible element is visible in full

- **GIVEN** a tab list with bounds 100,20 300×30 below ancestors that contain it
- **AND** a visible tab with bounds 160,20 60×30
- **WHEN** the tab's `VisibleBounds` is read
- **THEN** it SHALL be 160,20 60×30

#### Scenario: A partly clipped element reports the visible part

- **GIVEN** the tab list above
- **AND** a visible tab with bounds 50,20 60×30, fifty pixels left of the tab list
- **WHEN** the tab's `VisibleBounds` is read
- **THEN** it SHALL be 100,20 10×30

#### Scenario: An element scrolled out entirely has empty visible bounds

- **GIVEN** the tab list above
- **AND** a visible tab with bounds 460,20 60×30
- **WHEN** the tab's `VisibleBounds` is read
- **THEN** it SHALL be empty

#### Scenario: The desktop clips an element that extends beyond it

- **GIVEN** a desktop with bounds 0,0 1920×1080
- **AND** a visible element with bounds 1880,950 110×20 whose other ancestors contain it
- **WHEN** the element's `VisibleBounds` is read
- **THEN** it SHALL be 1880,950 40×20

#### Scenario: Ancestors that do not overlap leave nothing visible

- **GIVEN** a visible container with bounds 0,0 100×100 holding a visible container with bounds 200,0 100×100
- **AND** an element inside the inner container
- **WHEN** the element's `VisibleBounds` is read
- **THEN** it SHALL be empty

#### Scenario: The width of the visible part is addressable in XPath

- **GIVEN** the partly clipped tab above, named `tab-1`
- **WHEN** the query `//*[@Name="tab-1"]/@VisibleBounds.Width` is evaluated
- **THEN** it SHALL return 10

### Requirement: A hidden ancestor leaves nothing visible

When any ancestor of an element reports `control:IsVisible` as `false`, the element's `VisibleBounds` SHALL be empty, whatever bounds the element and the ancestor report.

#### Scenario: Content of a closed dialog is not visible

- **GIVEN** a closed dialog that reports `IsVisible` as `false` and bounds 0,0 0×0
- **AND** web content below it that reports `IsVisible` as `true` and bounds 10,100 800×600
- **WHEN** the web content's `VisibleBounds` is read
- **THEN** it SHALL be empty

#### Scenario: Entries of a closed combo box are not visible

- **GIVEN** a closed combo box whose list reports `IsVisible` as `false`
- **AND** an entry of that list that reports `IsVisible` as `true` and bounds 0,0 300×25
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL be empty

### Requirement: An ancestor without bounds does not narrow the visible area

An ancestor that reports no `control:Bounds`, or empty bounds while it reports `IsVisible` as `true`, SHALL NOT narrow the visible area of its descendants.

#### Scenario: The application node does not clip its windows

- **GIVEN** a window with bounds 100,100 400×300 below an application node that reports no `Bounds`
- **WHEN** the window's `VisibleBounds` is read
- **THEN** it SHALL be 100,100 400×300

#### Scenario: A visible container with empty bounds does not clip its children

- **GIVEN** a visible container that reports bounds 0,0 0×0 inside a window 0,0 400×300
- **AND** a child of it with bounds 10,10 50×20
- **WHEN** the child's `VisibleBounds` is read
- **THEN** it SHALL be 10,10 50×20

### Requirement: A popup is judged against the desktop

A popup SHALL start its visible area again from the desktop: the bounds of the ancestors between the popup and the desktop SHALL NOT narrow it, but a hidden one SHALL still leave nothing visible. A popup is a node with role `PopupMenu`, `Menu`, `ToolTip`, `Window` or `Dialog`, or a `List` whose parent is a `ComboBox`. The popup's own bounds SHALL narrow its descendants, except those of a combo box's list.

#### Scenario: An entry of an open menu is visible in full

- **GIVEN** a menu bar entry `File` at y 24..46
- **AND** its open menu, a `PopupMenu` below that entry at y 46..121
- **AND** an entry of that menu at y 50..72
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL equal the entry's `Bounds`

#### Scenario: An entry of an open combo box is visible although its list reports a narrower width

- **GIVEN** an open combo box whose list reports bounds 400,240 50×87
- **AND** an entry of that list with bounds 400,240 120×29
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL equal the entry's `Bounds`

#### Scenario: An element picked by hit-test reports the same value as through a query

- **GIVEN** an open menu entry
- **WHEN** its `VisibleBounds` is read once from the node a hit-test returned and once from the node an XPath query returned
- **THEN** both values SHALL be equal
- **NOTE:** Verifiable only against a real provider (AT-SPI), through the Inspector's picker or `Get Element At Point`.

### Requirement: IsInView means that something of the element can be seen

Every element that reports `control:VisibleBounds` SHALL report `control:IsInView` as `true` exactly when it reports `control:IsVisible` as `true` and its `VisibleBounds` is not empty. The value SHALL mean the same on every provider.

#### Scenario: A partly visible element is in view

- **GIVEN** the partly clipped tab with `VisibleBounds` 100,20 10×30
- **WHEN** its `IsInView` is read
- **THEN** it SHALL be `true`

#### Scenario: An element larger than its viewport is in view

- **GIVEN** a scroll area with bounds 0,0 400×300 and content with bounds 0,-200 400×1000 inside it
- **WHEN** the content's `IsInView` is read
- **THEN** it SHALL be `true`

#### Scenario: An element scrolled out entirely is not in view

- **GIVEN** the tab with empty `VisibleBounds`
- **WHEN** its `IsInView` is read
- **THEN** it SHALL be `false`

#### Scenario: An invisible element inside the visible area is not in view

- **GIVEN** an element that reports `IsVisible` as `false` and bounds inside its window
- **WHEN** its `IsInView` is read
- **THEN** it SHALL be `false`

#### Scenario: The same tab reads the same on every platform

- **GIVEN** the Qt test app's scrolling tab bar with its last tab scrolled out
- **WHEN** the last tab's `IsInView` is read on X11, in the PlatynUI compositor and on Windows
- **THEN** it SHALL be `false` on each
- **NOTE:** Verifiable only against real providers, in the acceptance lanes of the three platforms.

### Requirement: The default activation point lies in the visible part

For an element that reports `control:ActivationPoint`, a provider that has no native clickable point, or whose native lookup fails, SHALL report it as the centre of the element's `VisibleBounds`. When `VisibleBounds` is empty, it SHALL report the centre of `Bounds`. A native clickable point, such as the one UI Automation's `GetClickablePoint` returns, SHALL take precedence; a point a fixture declares explicitly counts as native.

#### Scenario: A fully visible element is activated at its centre

- **GIVEN** a fully visible element with bounds 160,20 60×30 on a provider without native clickable points
- **WHEN** its `ActivationPoint` is read
- **THEN** it SHALL be 190,35

#### Scenario: A partly visible element is activated in its visible part

- **GIVEN** the partly clipped tab with bounds 50,20 60×30 and `VisibleBounds` 100,20 10×30
- **WHEN** its `ActivationPoint` is read
- **THEN** it SHALL be 105,35

#### Scenario: An element without a visible part falls back to the centre of its bounds

- **GIVEN** the tab with bounds 460,20 60×30 and empty `VisibleBounds`
- **WHEN** its `ActivationPoint` is read
- **THEN** it SHALL be 490,35

#### Scenario: The native clickable point wins

- **GIVEN** an element for which UI Automation returns a clickable point
- **WHEN** its `ActivationPoint` is read
- **THEN** it SHALL be that point
- **NOTE:** Verifiable only against the Windows UIA provider.

### Requirement: The visible part follows the current geometry in every query

`VisibleBounds`, `IsInView` and the fallback `ActivationPoint` SHALL be computed from the geometry the element and its ancestors report when the value is read. A provider MAY share what it reads of an ancestor between the elements of one query. It SHALL NOT reuse it in a later query, and SHALL NOT reuse it for a value read outside a query, even when the runtime keeps its snapshot of the tree between queries.

#### Scenario: A tab is judged by where its dialog is now

- **GIVEN** a runtime that keeps its snapshot between queries
- **AND** a tab read as fully visible by a query
- **WHEN** the dialog holding the tab list is moved, and a second query reads the tab's `VisibleBounds`
- **THEN** it SHALL be the tab's bounds at the dialog's new position
- **NOTE:** Verifiable only against a real provider, by moving a window within one runtime.

#### Scenario: A node held from an earlier query is judged by the current geometry

- **GIVEN** a node returned by an earlier query
- **AND** its ancestors moved after that query
- **WHEN** the node's `VisibleBounds` is read directly, outside a query
- **THEN** it SHALL be computed from the bounds its ancestors report at that moment
