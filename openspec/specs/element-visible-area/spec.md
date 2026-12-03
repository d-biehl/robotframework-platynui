# element-visible-area Specification

## Purpose

What part of an element can be seen, and what follows from it: the `VisibleBounds` attribute, `IsInView` as "something of the element can be seen", and a default `ActivationPoint` inside the visible part. The meaning is the same on every provider, so a test reads the same answer on every platform.

## Requirements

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

An ancestor that reports no `control:Bounds`, or empty bounds while it reports `IsVisible` as `true`, SHALL NOT narrow the visible area of its descendants. Its descendants SHALL be judged against the nearest ancestor that is a window of its own, or against the desktop when there is none, not against the ancestors between.

#### Scenario: The application node does not clip its windows

- **GIVEN** a window with bounds 100,100 400×300 below an application node that reports no `Bounds`
- **WHEN** the window's `VisibleBounds` is read
- **THEN** it SHALL be 100,100 400×300

#### Scenario: A visible container with empty bounds does not clip its children

- **GIVEN** a visible container that reports bounds 0,0 0×0 inside a window 0,0 400×300
- **AND** a child of it with bounds 10,10 50×20
- **WHEN** the child's `VisibleBounds` is read
- **THEN** it SHALL be 10,10 50×20

#### Scenario: An entry of a menu without geometry is judged against its window

- **GIVEN** a window with bounds 5,24 600×500 holding a menu button with bounds 13,26 25×20
- **AND** below the button an open menu that reports no bounds
- **AND** an entry of that menu with bounds 20,53 38×20, outside the button
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL be 20,53 38×20

#### Scenario: A container without bounds keeps the clipping of its window

- **GIVEN** a window with bounds 0,0 400×300 holding a container that reports no bounds
- **AND** a child of the container with bounds 350,10 100×20
- **WHEN** the child's `VisibleBounds` is read
- **THEN** it SHALL be 350,10 50×20

#### Scenario: The entries of an open egui menu are in view

- **GIVEN** the egui test app with its File menu open, which AccessKit hangs below the `menu-file` button without bounds of its own
- **WHEN** the `IsInView` and `VisibleBounds` of the entry `menu-file-new` are read
- **THEN** `IsInView` SHALL be `true` and `VisibleBounds` SHALL equal the entry's `Bounds`
- **NOTE:** Verifiable only against real providers, on X11, in the PlatynUI compositor and on Windows.

### Requirement: An entry of a collection does not narrow the visible area

An ancestor in the `item` namespace (an entry of a collection, such as a tree item or a tab header) SHALL NOT narrow the visible area of its descendants with its bounds; a hidden entry SHALL still leave nothing visible. The entry itself SHALL be narrowed by its own ancestors like every element. The namespace the provider reports SHALL decide, not the role.

#### Scenario: A nested tree item below its parent's row is visible in full

- **GIVEN** a tree with bounds 0,0 300×400 inside a window that contains it
- **AND** an entry of the tree in the `item` namespace with bounds 10,10 200×20
- **AND** a child entry of that entry in the `item` namespace with bounds 30,30 180×20, below its parent's row
- **WHEN** the child entry's `VisibleBounds` is read
- **THEN** it SHALL be 30,30 180×20

#### Scenario: A nested tree item scrolled out of its tree is not visible

- **GIVEN** the tree and its entry above
- **AND** a child entry of that entry with bounds 30,420 180×20, below the tree
- **WHEN** the child entry's `VisibleBounds` is read
- **THEN** it SHALL be empty

#### Scenario: A notebook page below its tab header is visible

- **GIVEN** a tab list with bounds 209,475 684×52
- **AND** a tab header in the `item` namespace with bounds 216,482 45×19
- **AND** the content of its page, outside the `item` namespace, below the tab header with bounds 209,508 684×19
- **WHEN** the content's `VisibleBounds` is read
- **THEN** it SHALL be 209,508 684×19

#### Scenario: A hidden entry leaves nothing of its children visible

- **GIVEN** a collapsed tree entry in the `item` namespace that reports `IsVisible` as `false`
- **AND** a child entry of it with bounds inside the tree
- **WHEN** the child entry's `VisibleBounds` is read
- **THEN** it SHALL be empty

#### Scenario: An ancestor outside the item namespace clips whatever its role

- **GIVEN** a node with the role `TreeItem` in the `control` namespace with bounds 10,10 200×20
- **AND** a child of it with bounds 30,30 180×20
- **WHEN** the child's `VisibleBounds` is read
- **THEN** it SHALL be empty

#### Scenario: The content of a GTK 3 notebook page is in view

- **GIVEN** the GTK 3 test app, whose notebook `tabs-basic` hangs the content of each page below its tab header
- **WHEN** the `IsInView` of `tab-one content`, the content of the current page, and of `tab-two content` is read
- **THEN** the first SHALL be `true` and the second `false`
- **NOTE:** Verifiable only against a real provider (AT-SPI), on X11 and in the PlatynUI compositor.

#### Scenario: Every node of an expanded WinForms tree is in view

- **GIVEN** the WinForms test window with its tree `treeMain` expanded, whose child nodes UI Automation nests below the row of their parent node
- **WHEN** the `IsInView` of every node of the tree is read
- **THEN** each SHALL be `true`
- **NOTE:** Verifiable only against the Windows UIA provider.

### Requirement: A window of its own is judged against the desktop

A node that its provider reports as a window of its own — a top-level window, or a popup the platform shows as a surface of its own — SHALL start its visible area again from the desktop: the bounds of the ancestors between it and the desktop SHALL NOT narrow it, but a hidden ancestor SHALL still leave nothing visible. Its own bounds SHALL narrow its descendants. A node's role SHALL NOT decide whether it is a window of its own.

#### Scenario: An entry of an open menu is visible in full

- **GIVEN** a menu bar entry `File` at y 24..46
- **AND** its open menu below that entry at y 46..121, reported as a window of its own
- **AND** an entry of that menu at y 50..72
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL equal the entry's `Bounds`

#### Scenario: A menu that is not reported as a window of its own is clipped by its parent

- **GIVEN** the menu bar entry and the menu above, but the menu is not reported as a window of its own
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL be empty, whatever role the menu has

#### Scenario: A window of its own clips its descendants

- **GIVEN** an open combo box list with bounds 400,240 50×87, reported as a window of its own
- **AND** an entry of that list with bounds 400,240 120×29
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL be 400,240 50×29
- **AND** the entry's `IsInView` SHALL be `true`

#### Scenario: A window of its own below a hidden ancestor is not visible

- **GIVEN** a hidden window and, below it, a menu reported as a window of its own
- **WHEN** the `VisibleBounds` of an entry of that menu is read
- **THEN** it SHALL be empty

#### Scenario: An element picked by hit-test reports the same value as through a query

- **GIVEN** an open menu entry
- **WHEN** its `VisibleBounds` is read once from the node a hit-test returned and once from the node an XPath query returned
- **THEN** both values SHALL be equal
- **NOTE:** Verifiable only against a real provider (AT-SPI), through the Inspector's picker or `Get Element At Point`.

### Requirement: The AT-SPI provider recognizes windows of their own from the platform

The AT-SPI provider SHALL report a node as a window of its own when it is a top-level window of its application, when it reports the AT-SPI popup layer, or when its bounds equal a popup surface that the platform lists for the node's process (an override-redirect popup window on X11, a popup in the PlatynUI compositor's list).

#### Scenario: A Qt menu is recognized through the platform's popup list

- **GIVEN** the Qt test app with its File menu open, which hangs below the `File` entry and reports no popup layer
- **WHEN** the `VisibleBounds` of the entry `menu-file-new` is read
- **THEN** it SHALL equal the entry's `Bounds`
- **NOTE:** Verifiable only against a real provider, on X11 and in the PlatynUI compositor.

#### Scenario: A GTK menu entry is recognized through the popup layer

- **GIVEN** the GTK 3 test app with its `menu-file` menu open, whose entries report the AT-SPI popup layer
- **WHEN** the `VisibleBounds` of the entry `menu-file-new` is read
- **THEN** it SHALL equal the entry's `Bounds`
- **NOTE:** Verifiable only against a real provider, on X11.

#### Scenario: Without a platform popup list the popup layer still counts

- **GIVEN** a session whose platform lists no popups
- **AND** a GTK 4 menu open, which reports the AT-SPI popup layer
- **WHEN** an entry's `VisibleBounds` is read
- **THEN** it SHALL not be clipped by the menu bar entry that opened the menu
- **NOTE:** Verifiable only against a real provider.

### Requirement: The Windows UIA provider recognizes windows of their own from the platform

The Windows UIA provider SHALL report a node as a window of its own when UI Automation reports a native window handle for it that is a top-level window, or when the node lies outside its parent's bounds and inside a visible top-level popup window of the node's process that does not contain its parent's bounds. The popup windows SHALL be read at most once per query and process.

#### Scenario: A WinForms menu entry reached through the item that opened it is visible

- **GIVEN** the WinForms test window with its `menu-file` menu open, whose entries UI Automation lists below the `menu-file` item, outside its bounds
- **WHEN** the `VisibleBounds` of the entry `menu-file-open` is read through the `menu-file` item
- **THEN** it SHALL equal the entry's `Bounds`
- **AND** a `Pointer Click` on the entry without coordinates SHALL activate it
- **NOTE:** Verifiable only against the Windows UIA provider.

#### Scenario: The entries of a closed WinForms menu are not in view

- **GIVEN** the WinForms test window after its `menu-file` menu was closed
- **WHEN** the `IsInView` of the entry `menu-file-open` is read
- **THEN** it SHALL be `false`
- **NOTE:** Verifiable only against the Windows UIA provider.

#### Scenario: An entry of a WPF menu below its window is visible

- **GIVEN** the WPF test window, whose open menu UI Automation lists as a window node with a top-level window handle of its own below the main window
- **AND** the menu's last entry `menu-file-close`, which lies below the main window
- **WHEN** the entry's `VisibleBounds` is read
- **THEN** it SHALL equal the entry's `Bounds`
- **AND** a `Pointer Click` on the entry without coordinates SHALL activate it
- **NOTE:** Verifiable only against the Windows UIA provider.

#### Scenario: The entries of an open native Win32 menu are in view

- **GIVEN** the Win32 test window started with `--menu`, whose menu `menu-file` the keyboard has opened
- **WHEN** the `IsInView` and `VisibleBounds` of the entry `menu-file-new` are read
- **THEN** `IsInView` SHALL be `true` and `VisibleBounds` SHALL equal the entry's `Bounds`
- **AND** while the menu is closed, no entry SHALL be in view
- **NOTE:** Verifiable only against the Windows UIA provider.

#### Scenario: Without an open popup a node outside its parent stays clipped

- **GIVEN** the Qt test app's scrolling tab bar on Windows with its last tab scrolled out and no popup open
- **WHEN** the last tab's `VisibleBounds` is read
- **THEN** it SHALL be empty
- **NOTE:** Verifiable only against the Windows UIA provider.

### Requirement: The Java providers recognize windows of their own

The Java agent SHALL report a node as a window of its own when it stands for a `java.awt.Window`. The Access Bridge provider SHALL report a node as a window of its own when it is a top-level window, when Java reports the role `popup menu` for it, or when it lies outside its parent's bounds inside a popup window that the platform's window manager lists for its process and that does not contain its parent's bounds.

#### Scenario: The entries of a lightweight combo box list are in view through the Access Bridge

- **GIVEN** the Swing test app served by the Access Bridge, with its combo box `stage2-combo` open inside the window
- **WHEN** the `IsInView` and `VisibleBounds` of the entry `Beta` are read
- **THEN** `IsInView` SHALL be `true` and `VisibleBounds` SHALL equal the entry's `Bounds`
- **NOTE:** Verifiable only against the Access Bridge provider on Windows.

#### Scenario: The entries of a combo box list reaching past the window are in view through the Access Bridge

- **GIVEN** the Swing test app served by the Access Bridge, its window shrunk so that the open list of `stage2-combo` reaches below it
- **WHEN** the `VisibleBounds` of the entry `Beta` is read
- **THEN** it SHALL equal the entry's `Bounds`
- **NOTE:** Verifiable only against the Access Bridge provider on Windows.

### Requirement: The Java agent lists each menu entry once

The Java agent SHALL list each entry of an open menu once, at its place in the popup, and SHALL report the entries of a closed menu without bounds.

#### Scenario: The agent lists an entry of an open menu once, in view

- **GIVEN** the Swing test app served by the Java agent, with its menu `menu-help` open
- **WHEN** the entries named `menu-help-about` are queried
- **THEN** exactly one SHALL match, it SHALL be in view, and its `VisibleBounds` SHALL equal its `Bounds`
- **NOTE:** Verifiable only against the Java agent.

#### Scenario: An entry of a closed menu has no place on screen

- **GIVEN** a Swing menu that is closed
- **WHEN** its entries are listed by the agent
- **THEN** each SHALL be listed below the menu and SHALL report no `Bounds`
- **NOTE:** Covered by a JUnit test of the agent's tree, which needs no display.

### Requirement: The Windows UIA provider reports visibility from IsOffscreen

The Windows UIA provider SHALL report `IsVisible` from UI Automation's `IsOffscreen`, not from the rectangle: an element with an empty rectangle that is not offscreen is visible. It SHALL report `IsVisible` as `true` for a node with a non-empty rectangle that lies entirely inside a visible top-level popup window of its process, even when UI Automation reports the node as offscreen.

#### Scenario: A container without geometry is visible

- **GIVEN** the egui test app on Windows, whose panels report an empty rectangle and are not offscreen
- **WHEN** the `IsVisible` of such a panel and the `IsInView` of the button `menu-file` below it are read
- **THEN** both SHALL be `true`
- **NOTE:** Verifiable only against the Windows UIA provider.

#### Scenario: An entry of an open WinForms menu is visible although UI Automation reports it offscreen

- **GIVEN** the WinForms test window with its `menu-file` menu open, whose second entry `menu-file-open` UI Automation reports as offscreen
- **WHEN** the entry's `IsVisible` and `IsInView` are read
- **THEN** both SHALL be `true`, because the entry lies entirely inside a visible popup window of its process
- **NOTE:** Verifiable only against the Windows UIA provider.

#### Scenario: A node reported offscreen outside every popup stays invisible

- **GIVEN** a node that UI Automation reports as offscreen and that lies inside no popup window of its process
- **WHEN** its `IsVisible` is read
- **THEN** it SHALL be `false`
- **NOTE:** Verifiable only against the Windows UIA provider.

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
