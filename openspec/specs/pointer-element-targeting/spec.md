# pointer-element-targeting Specification

## Purpose

How a pointer action aimed at an element chooses the point it acts on, and that it refuses a point outside the element's visible part instead of acting on whatever lies there. It holds for the BareMetal pointer keywords and for the pointer actions of the high-level library.

## Requirements

### Requirement: The default target point lies in the visible part

A pointer action aimed at an element without a point of its own SHALL use the element's `ActivationPoint`. When the element reports no `ActivationPoint`, it SHALL use the centre of the element's `VisibleBounds`, and when that is missing or empty, the centre of its `Bounds`.

#### Scenario: The activation point is used

- **GIVEN** an element whose `ActivationPoint` is 190,35
- **WHEN** `Pointer Click` is called with that element and no coordinates
- **THEN** the click SHALL happen at 190,35

#### Scenario: Without an activation point the visible centre is used

- **GIVEN** an element without `ActivationPoint`, with bounds 50,20 60×30 and `VisibleBounds` 100,20 10×30
- **WHEN** `Pointer Click` is called with that element and no coordinates
- **THEN** the click SHALL happen at 105,35

### Requirement: A target point outside the visible part fails the action

A pointer action aimed at an element SHALL check its resolved target point against the element's `VisibleBounds` before it moves the pointer, with the left and top edges inside and the right and bottom edges outside. When the point lies outside, the action SHALL fail without moving the pointer, and its message SHALL say that the point lies outside the visible part of the element. An element that reports no `VisibleBounds` SHALL NOT be checked.

#### Scenario: An offset inside the visible part is clicked

- **GIVEN** an element with bounds 50,20 60×30 and `VisibleBounds` 100,20 10×30
- **WHEN** `Pointer Click` is called with that element and the offset x=55, y=10
- **THEN** the click SHALL happen at 105,30

#### Scenario: An offset into the clipped part fails

- **GIVEN** the element above
- **WHEN** `Pointer Click` is called with that element and the offset x=10, y=10
- **THEN** the keyword SHALL fail with a message saying that the point lies outside the element's visible part
- **AND** the pointer SHALL stay where it was

#### Scenario: An element without a visible part fails at its default point

- **GIVEN** an element with bounds 460,20 60×30, empty `VisibleBounds` and `ActivationPoint` 490,35
- **WHEN** `Pointer Click` is called with that element and no coordinates
- **THEN** the keyword SHALL fail with a message saying that the point lies outside the element's visible part

#### Scenario: The left edge is inside, the right edge is outside

- **GIVEN** the element with `VisibleBounds` 100,20 10×30 and bounds 50,20 60×30
- **WHEN** `Pointer Click` is called with the offset x=50, y=0, and again with the offset x=60, y=0
- **THEN** the first click SHALL happen at 100,20
- **AND** the second SHALL fail because 110,20 lies on the right edge

#### Scenario: An element without VisibleBounds is not checked

- **GIVEN** an element that reports `Bounds` but no `VisibleBounds`
- **WHEN** `Pointer Click` is called with that element and an offset outside its bounds
- **THEN** the click SHALL happen at that point

#### Scenario: Absolute coordinates are not checked

- **GIVEN** no element
- **WHEN** `Pointer Click` is called with absolute coordinates that lie in the clipped part of some element
- **THEN** the click SHALL happen at those coordinates

#### Scenario: A partly visible tab is clicked in its visible part

- **GIVEN** the Qt test app's scrolling tab bar with a tab cut by the tab list's edge
- **WHEN** `Pointer Click` is called with that tab and no coordinates
- **THEN** that tab SHALL become the current tab
- **NOTE:** Verifiable only against real providers, in the acceptance lanes on X11, in the PlatynUI compositor and on Windows.

### Requirement: Every pointer action aimed at an element is checked

The check SHALL apply to every pointer action that resolves its point from an element: the BareMetal keywords `Pointer Move To`, `Pointer Click`, `Pointer Multi Click`, `Pointer Press`, `Pointer Release` and `Pointer Scroll`, and the pointer actions of the high-level library, whether the point comes from the default, an anchor or an offset.

#### Scenario: Pointer Press refuses a point outside the visible part

- **GIVEN** the element with `VisibleBounds` 100,20 10×30 and bounds 50,20 60×30
- **WHEN** `Pointer Press` is called with that element and the offset x=10, y=10
- **THEN** the keyword SHALL fail without pressing a button

#### Scenario: A high-level click at an anchor outside the visible part fails

- **GIVEN** a high-level element whose bounds are 50,20 60×30 and whose `VisibleBounds` is 100,20 10×30
- **WHEN** it is clicked at its left anchor
- **THEN** the action SHALL fail with the same message, without moving the pointer
