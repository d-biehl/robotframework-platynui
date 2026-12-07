# Spec Delta

## MODIFIED Requirements

### Requirement: A popup is placed where the platform shows it

A node SHALL be a popup when it is a transient popup grafted under its application, when it reports the AT-SPI popup layer, as GTK 4 popovers do, or when it hangs directly under its application and its size matches a popup the platform lists for its process (see *A popup is matched to the platform's popup by its surface*), as GTK 3's context-menu window does. Which node hangs under its application as a popup SHALL be decided from the platform's popup list, not from the node's role. A popup matched to a listed popup of the platform SHALL have the listed visible rectangle as its own bounds. Its descendants SHALL be placed at the listed surface's origin plus their position relative to the popup node.

A popup directly under its application is not a top-level window: the provider SHALL NOT look it up through the window manager, and SHALL give it no window patterns and no window-state attributes.

#### Scenario: An item of a GTK 4 submenu is clicked where it is drawn

- **GIVEN** the GTK 4 fixture with its `menu-edit` menu and the nested submenu `menu-edit-more` open
- **WHEN** an item of the submenu is clicked by locator
- **THEN** the item SHALL report the click through the `last-action-<ident>` label
- **NOTE** Real provider only, on both Linux lanes, with GTK 4.18 or later. GTK 4 measures a nested popover from the item that opened it, about 100 px from where it is drawn.

#### Scenario: An item of a GTK 4 drop-down is selected where it is drawn

- **GIVEN** the GTK 4 fixture's `combobox-basic` with its list open
- **WHEN** an item of the list is clicked by locator
- **THEN** the list SHALL close with that item selected
- **NOTE** Real provider only, on both Linux lanes, with GTK 4.18 or later.

#### Scenario: A popup with a shadow is matched by its surface

- **GIVEN** a node on the popup layer of size 204×128, and a listed popup of the same process whose visible rectangle is `(265,179,158,82)` on a surface `(242,158,204,128)`
- **WHEN** the bounds of the node and of a descendant 23 px right of and 21 px below the node are read
- **THEN** the node's bounds SHALL be `(265,179,158,82)`
- **AND** the descendant SHALL start at `(265,179)`
- **NOTE** Unit test with geometry sources that answer directly; the numbers are a measured GTK 4 submenu under the PlatynUI compositor.

#### Scenario: A GTK 3 context menu under its application is no window

- **GIVEN** the GTK 3 fixture with the context menu of `label-basic` open, which GTK 3 exposes as a `Window` named `""` directly under the application
- **WHEN** the node under the application that holds `context-menu` is read, and an item of the menu is clicked by locator
- **THEN** that node SHALL have no `@IsActive` attribute
- **AND** the item SHALL report the click through the `last-action-<ident>` label
- **AND** the lane's log SHALL hold no warning about that node's window
- **NOTE** Real provider only: the GTK 3 fixture's catalog, on the X11, bare X11 and compositor lanes.

#### Scenario: A node under its application that matches a listed popup is placed from the list

- **GIVEN** a node directly under its application, in no popup role, whose size of 146×108 matches a listed popup of its process with the visible rectangle `(102,416,146,108)`
- **WHEN** its bounds are read
- **THEN** they SHALL be `(102,416,146,108)`
- **AND** the window manager SHALL NOT be asked for its window
- **NOTE** Unit test with geometry sources that answer directly; the numbers are the measured GTK 3 context menu on the X11 lane.

#### Scenario: A window under its application that matches no listed popup stays a window

- **GIVEN** a node directly under its application whose size matches no listed popup of its process, or a platform without a popup list
- **WHEN** its bounds are read
- **THEN** they SHALL come from the window manager, as for any top-level window
- **NOTE** Unit test.
