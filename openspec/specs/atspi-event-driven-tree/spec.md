# atspi-event-driven-tree Specification

## Purpose
Transient popups — context menus, combo-box dropdowns, tooltips — in the AT-SPI tree, which
a purely top-down traversal cannot reach.

At least one real toolkit exposes them asymmetrically: verified on Qt/PySide6 over X11, an
open `PopupMenu` is on the bus and reachable both upward through the hovered item's parent
chain and downward from the popup itself, yet is **absent from the application's own
`getChildren`** — so `get_nodes(parent)` never sees it. Worse, the toolkit only creates and
attaches the popup accessible while an assistive-technology client is registered for events
(the observer effect, which is also why a screen reader announces such a menu while our own
tools did not). The provider therefore registers for AT-SPI events and grafts what it
learns into the tree, so popups become visible to XPath queries, the Inspector and the live
mouse picker alike. Event consumption must never block synchronous tree access — a query
arriving while events are being processed has to be answered, not deadlocked.

Scenarios here were later refined by two changes: menu items moved to the `control`
namespace so the same locator works on Linux and Windows, and compositor popup geometry
made the Wayland hit-test and submenu cases hold.

## Requirements
### Requirement: The AT-SPI provider surfaces transient popups in its tree

The AT-SPI provider SHALL surface transient popups (right-click context menus, combo-box dropdowns and tooltips) in the UI tree as descendants of the application or window they belong to, even when the toolkit omits them from that ancestor's `Accessible.GetChildren`. It SHALL observe structural events (`object:children-changed`, `object:state-changed:showing`), record a popup-class node under the owner its `parent()` chain resolves to, and merge it into the owner's children during enumeration.

#### Scenario: An open context menu's items are found by XPath

- **WHEN** a real AT-SPI application (e.g. Qt) has an open right-click context menu whose items exist only under a transient popup
- **THEN** an XPath query for a menu item (e.g. `//MenuItem[@Name="ctx-copy"]`) SHALL resolve it
- **NOTE** Verifiable only against a real toolkit that exposes popups event-driven (observed on Qt), not the mock.

#### Scenario: No transient popup means the tree is unchanged

- **WHEN** no transient popup is open
- **THEN** tree enumeration SHALL return exactly what top-down `GetChildren` traversal returns (the feature is purely additive)

#### Scenario: The provider's own process popups are not surfaced

- **GIVEN** the provider has established its own process identity on the bus connection the watcher uses (see `sidecar-deployment`)
- **WHEN** a popup belongs to the PlatynUI process itself (e.g. the Inspector's own menus)
- **THEN** it SHALL NOT be surfaced, consistent with own-process filtering during enumeration
- **NOTE** Verifiable only against a real toolkit, not the mock.

#### Scenario: Popups from other processes are surfaced even when identity is unavailable

- **GIVEN** the bus daemon cannot tell the provider which connection is its own, so no own-process identity could be established
- **WHEN** a popup belongs to a process the provider cannot classify
- **THEN** it SHALL be surfaced, and popups of the PlatynUI process itself MAY be surfaced as well
- **NOTE** Verifiable only against a real toolkit in a deployment where the daemon cannot resolve the provider's connection, not the mock. Surfacing our own popups is the accepted loss; discarding a foreign application's popup as "ours" is not, because nothing in the tree would then reveal the menu exists.

### Requirement: Surfaced popups are reachable by every top-down consumer

A surfaced popup and its items SHALL be reachable by every top-down consumer — XPath queries, the Inspector tree, and the point hit-test — with the same node identity and parent chain as any other node.

#### Scenario: The point hit-test resolves an open context-menu item

- **WHEN** a context menu is open and the cursor is over one of its items
- **THEN** hit-test at that point SHALL return the menu item (not the widget beneath the popup)
- **NOTE** Verifiable only against a real toolkit, not the mock.

#### Scenario: Cascaded submenu items are reachable through the grafted popup

- **WHEN** an open context menu has cascading submenus (each open level its own transient popup window)
- **THEN** submenu items on every cascade level SHALL resolve by XPath through the grafted root popup, and the hit-test over an open submenu item SHALL return that item with physically correct screen bounds
- **NOTE** Exact on X11 via toolkit screen extents; under the PlatynUI compositor the popup rectangles come from the compositor's popup-geometry query (see `compositor-popup-geometry`), so the pointer-driven submenu scenarios run there as well. Generic Wayland (no PlatynUI control socket) remains best-effort.

### Requirement: A dismissed popup is no longer surfaced

When a surfaced popup is dismissed (hidden, removed, or defunct), the AT-SPI provider SHALL stop surfacing it.

#### Scenario: A dismissed popup is no longer in the tree

- **WHEN** a previously open context menu is closed
- **THEN** subsequent XPath queries and enumeration SHALL NOT return its items, and no stale/defunct popup node SHALL remain grafted

### Requirement: Event consumption does not block synchronous tree access

The provider SHALL consume accessibility events on a connection dedicated to the event stream, separate from the connection used for synchronous property/child reads. Making blocking D-Bus calls on the same connection whose event stream is being awaited deadlocks the stream (no further events are delivered); the provider SHALL avoid this so that structural events keep flowing while ordinary queries run concurrently.

#### Scenario: Queries keep working while events are being consumed

- **WHEN** the provider is actively receiving accessibility events
- **THEN** synchronous tree queries (`get_nodes`, attribute reads) SHALL continue to complete normally, and event delivery SHALL NOT stall
- **NOTE** Verifiable only against a real AT-SPI session with live events, not the mock.
