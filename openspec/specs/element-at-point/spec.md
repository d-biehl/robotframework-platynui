# element-at-point Specification

## Purpose

The UI tree is otherwise strictly top-down (`get_nodes(parent) → children`); nothing maps a screen coordinate back to a node. This capability is the reverse lookup: given a point in desktop coordinates, resolve the topmost UI element the user perceives under it — respecting window and layer z-order, excluding hidden nodes and the host process's own UI — with an explicit "unsupported" signal where a platform cannot answer. It is resolved per provider (Windows/UIA natively, Linux/AT-SPI via window-manager stacking plus a geometric bounds search, mock geometrically for tests) and drives the Inspector's live mouse picker and the `Get Element At Point` keyword.

## Requirements

### Requirement: Providers can resolve the element at a screen point

A UI tree provider SHALL offer an optional hit-test operation that, given a point in desktop (screen) coordinates, returns the **topmost** UI node at that point — the deepest node the user perceives under the cursor, **respecting window and layer z-order (occlusion)**, not merely the deepest node whose bounds contain the point. Of two nodes covering the point (overlapping siblings, or a popup over a client area), the visually frontmost SHALL win. With no node there, it SHALL return nothing.

#### Scenario: A point over a control returns that control

- **WHEN** hit-test is called with a point that lies within a visible control's bounds and within no deeper descendant
- **THEN** the provider SHALL return that control's node

#### Scenario: The deepest node wins

- **WHEN** hit-test is called with a point that lies within a control that itself contains a smaller descendant control at that point
- **THEN** the provider SHALL return the deepest (innermost) node containing the point, not an ancestor

#### Scenario: A point over nothing returns no node

- **WHEN** hit-test is called with a point that lies outside every node the provider exposes
- **THEN** the provider SHALL return nothing (an empty result), not an error and not an arbitrary node

### Requirement: A hit-test result is the node top-down traversal reaches

The node hit-test returns SHALL be equivalent — same runtime identity and same parent chain — to the node that top-down traversal would reach, so that the result can be fed into ancestor-walking consumers (tree reveal) without special handling.

#### Scenario: The returned node has a usable parent chain

- **WHEN** hit-test returns a node
- **THEN** walking that node's parent chain SHALL reach the same ancestors as top-down traversal, and the node's runtime identity SHALL match the one produced by top-down traversal for the same element

### Requirement: Hit-test does not return hidden nodes

Hit-test SHALL NOT return a node that is not actually shown to the user, even when the node's bounds geometrically contain the point. A node is excluded when it reports `Control:IsVisible` as explicitly false, or `Control:IsInView` as *Hit-test does not return a node that is out of view* states; a node that does not report the attribute at all SHALL be treated as visible (so a provider that does not model visibility is unaffected).

#### Scenario: A hidden node containing the point is skipped

- **WHEN** hit-test is called with a point inside a node whose bounds contain it but which reports `Control:IsVisible` (or `Control:IsInView`) as false
- **THEN** the provider SHALL NOT return that node, and SHALL instead return the visible node beneath/around the point (or nothing if none)

### Requirement: A hidden node at the point falls through to the visible node beneath it

The accessibility tree routinely retains laid-out but hidden nodes with stale bounds (a closed menu's items, a non-current stacked page, a collapsed panel's contents); such a node SHALL NOT be picked in preference to the visible node the user actually sees at the point. When a hidden node contains the point, the resolver SHALL fall through to the visible node beneath or around it.

#### Scenario: A hidden topmost sibling falls through to the visible one beneath

- **WHEN** two siblings overlap at the point and the frontmost (topmost) one is hidden
- **THEN** the provider SHALL return the visible sibling beneath it, not the hidden frontmost one

### Requirement: Hit-test does not return a node that is out of view

Where the provider surfaces `Control:IsInView`, hit-test SHALL also exclude a node that reports it as explicitly false, and SHALL treat a node that does not report it as visible.

> `IsInView` is `false` exactly when nothing of the node can be seen (capability `element-visible-area`). Excluding such a node keeps an element scrolled out of its container, whose bounds may still cover the point, from being picked; a partly visible node stays pickable.

#### Scenario: A partly visible node is still returned

- **GIVEN** a node that reports `Control:IsVisible` as true, whose `VisibleBounds` is not empty and contains the point
- **WHEN** hit-test is called with that point
- **THEN** the provider SHALL return that node

### Requirement: Hit-test uses the same coordinate space as the reported cursor position

Hit-test SHALL interpret its point in the desktop coordinate space that the platform's cursor-position reporting (`pointer_position()`) produces, so that a point read from the cursor resolves to the element under it. That space spans all monitors and may include negative coordinates for monitors left of or above the primary; providers SHALL account for display scaling (HiDPI) consistently with how bounds and cursor position are reported, rather than assuming primary-monitor, unscaled pixels.

#### Scenario: A point read from the cursor resolves to the element under the cursor

- **WHEN** the cursor rests over a known control and hit-test is called with exactly the point that cursor-position reporting returns
- **THEN** hit-test SHALL return that control (not a neighbouring or offset element)
- **NOTE** Verifiable against a real provider; on HiDPI / multi-monitor setups this is where scaling/offset mismatches surface.

#### Scenario: A point on a secondary monitor resolves correctly

- **WHEN** hit-test is called with a point located on a non-primary monitor (including one at negative desktop coordinates)
- **THEN** hit-test SHALL resolve the element on that monitor, not misinterpret the coordinates as primary-monitor-relative
- **NOTE** Verifiable only on a real multi-monitor setup, not the mock.

### Requirement: Hit-test reports "unsupported" rather than guessing

A provider that cannot resolve an element at a point on the current platform SHALL report the operation as unsupported through a distinct, detectable signal (a default "not supported" result), so callers can disable point-based features instead of receiving a misleading node or a fabricated coordinate result.

#### Scenario: A provider without hit-test support is detectable

- **WHEN** hit-test is invoked on a provider or platform that does not implement it (e.g. the macOS AX stub)
- **THEN** the caller SHALL receive an explicit "unsupported" signal distinguishable from "supported but nothing at this point"

### Requirement: Hit-test excludes the host process's own UI

Wherever the runtime can establish which UI is its own, hit-test SHALL NOT resolve an element of the process hosting it, consistent with top-down enumeration, which excludes the own process under the same condition (`sidecar-deployment`). Where the window manager sees the stack (X11, the compositor), an own-process window at the point SHALL be skipped so the window **behind** it is resolved; otherwise a point over own-process UI SHALL resolve to nothing.

#### Scenario: A point over the host process's own window is skipped

- **GIVEN** the window system's view of the runtime's own connection carries the same
  process identifier the runtime knows itself by
- **WHEN** hit-test is called with a point over a window belonging to the process hosting
  the runtime
- **THEN** it SHALL NOT return that process's own element — it resolves the window behind it
  (where the stack is known) or nothing
- **NOTE** Verifiable only against a real provider with an own-process window on screen, not
  the mock.

### Requirement: Hit-test identifies own UI from the window system's view of ownership

Where hit-test goes through a window manager — on Linux, the X11 window manager and the PlatynUI compositor — own UI SHALL be identified from the **window system's own view** of which client owns a window, compared against the window system's view of the runtime's own connection. Under the PlatynUI compositor, windows report no identifier, and the compositor excludes the caller's own windows from the identities it established itself (`compositor-client-identity`).

#### Scenario: The ownership decision is taken once per connection and stated in the log

- **GIVEN** a runtime connected to a display server
- **WHEN** several hit-tests are performed over the lifetime of that connection
- **THEN** the runtime SHALL decide how own UI is identified once for that connection, log
  that decision and the values it rests on (the window system's view of the runtime's own
  connection and the identifier the runtime knows itself by) exactly once, and apply the
  same decision to every later hit-test on that connection
- **AND** a second runtime connecting afterwards — possibly to a different display — SHALL
  take its own decision rather than inherit this one
- **NOTE** Verifiable from the log of a real run; the per-connection (not per-process)
  scoping is what the multi-suite acceptance lanes exercise.

### Requirement: A process identifier a window reports about itself is no evidence of ownership

On the window-manager path, a process identifier that a window reports about itself SHALL NOT by itself be treated as evidence of ownership: it is a number in the reporting client's process-identifier space, which is the runtime's space only while both live in the same process namespace.

On that path the window system's decision is the **only** own-UI exclusion in hit-test. Once a window has been resolved, the provider SHALL NOT exclude it again by re-deriving ownership from a process identifier it did not establish; a second comparison of the same self-reported number can only undo a correct decision, never improve on it. Where the window system can see the stack, a decision to exclude therefore means the window behind is resolved and reported, not that the result is discarded.

The deployment in which the identifier spaces differ — the runtime in a different process namespace than the application, its display server and its accessibility bus — is the `sidecar-deployment` capability introduced by the `atspi-process-identity` change; this specification only states what hit-test does there. That capability also owns the provider-side code that stops re-deriving ownership; this specification covers the window-manager level, which on X11 is the X server's view of our own connection and under the PlatynUI compositor is the identity the compositor captured for each connection.

#### Scenario: An application whose process identifier equals the runtime's is still resolved

- **GIVEN** the runtime runs in a different process namespace than the application, so the
  window system's view of the runtime's own connection does **not** carry the identifier the
  runtime knows itself by
- **AND** the application's window reports a process identifier numerically equal to the
  runtime's own, while the window system attributes that window to the application's process
- **AND** the accessibility bus daemon can resolve that application, so the window can be
  correlated to it at all — where it cannot, `sidecar-deployment`'s requirement
  *Correlating a native window to an application needs a process ID both sides can express*
  applies instead and hit-test correctly resolves nothing
- **WHEN** hit-test is called with a point over that application's control
- **THEN** hit-test SHALL resolve that control rather than skipping the window, and the
  result SHALL be the same one it produces for the identical window when the numbers differ
- **NOTE** Verifiable only against a real display server with the runtime in a separate
  process namespace, not the mock.

### Requirement: On X11, a window is the runtime's own only when two witnesses agree

On X11, a window SHALL be excluded as the runtime's own only when two witnesses agree: it reports the identifier the runtime knows itself by, **and** the X server attributes it to the same process as the runtime's **own** connection. Both of the server's answers are values in its own numbering, so they compare wherever the server runs — in the runtime's process namespace, in an ancestor of it, or in one that cannot see the runtime at all.

#### Scenario: On X11, the runtime's own window is skipped where the server numbers it differently

- **GIVEN** an X server that does not number the runtime as the runtime numbers itself —
  it cannot see the runtime's process at all (the server in a separate container, as under
  WSLg), or it sees it under another number (the runtime in a container on the host's
  display)
- **AND** a window of the runtime reports the runtime's own identifier over another window
- **WHEN** hit-test is called with a point over that window
- **THEN** hit-test SHALL skip it and resolve the window behind, because the server
  attributes it to the same process as the runtime's own connection
- **NOTE** Verifiable only against a real display server with the runtime in a separate
  process namespace, not the mock.

### Requirement: A window the runtime cannot attribute to itself is resolved like any other

Where the runtime cannot attribute a window to itself, it SHALL NOT guess: that window is resolved like any other rather than excluded on a number that means nothing. On X11, a window that reports the runtime's identifier while the server attributes it to another process, or while the server cannot say who owns that window, SHALL be resolved like any other window: a foreign window that merely reuses the runtime's number is not the runtime's.

#### Scenario: On X11, a window the server does not attribute to the runtime is never skipped

- **GIVEN** an X server that does not number the runtime as the runtime numbers itself
- **AND** a window reports the runtime's own identifier, while the server attributes it to
  another process or cannot say who owns it
- **WHEN** hit-test is called with a point over that window
- **THEN** hit-test SHALL resolve that window as usual
- **NOTE** Verifiable only against a real display server with the runtime in a separate
  process namespace, not the mock. The runtime in a container on the host's display and a
  host application reusing the runtime's in-container number is one such case.

### Requirement: Where the window system cannot be asked, own-UI exclusion falls back and says so

Where the window system cannot be asked at all, the previous exclusion stays and is reported: when the X server offers no way to ask which process owns a connection at all, hit-test SHALL keep the previous behaviour (excluding a window whose reported identifier equals the runtime's) and SHALL report once per connection that the exclusion is running unverified, so the weaker guarantee is visible in a normal run rather than silent.

#### Scenario: The window system cannot be asked, so a window with the runtime's own process identifier is skipped and reported

- **GIVEN** the window system provides no facility to ask which process owns a connection
  (for example a display server without the required extension)
- **WHEN** hit-test is called with a point over a window whose reported process identifier
  equals the runtime's own
- **THEN** hit-test SHALL skip that window, and SHALL emit exactly one warning for
  that connection stating that own-UI exclusion is unverified on this display
- **NOTE** Verifiable against a real display server started without the extension; the
  single-warning behaviour is verifiable from the log of a run that performs several
  hit-tests.

### Requirement: On Windows, hit-test excludes own UI by the process the operating system reports

On Windows the accessibility API resolves the element at the point directly, without a window-manager step or a way to ask for the one behind it. The provider SHALL implement the exclusion itself, from the owning process the operating system reports for the element, and SHALL return nothing over the host process's own UI. That process is in the runtime's own numbering and needs no further check; the rules on self-reported identifiers and re-deriving ownership govern the window-manager path only.

#### Scenario: On Windows the provider excludes the host process's own UI itself

- **GIVEN** a Windows session, where hit-test resolves the element at the point directly
  through the accessibility API
- **WHEN** hit-test is called with a point over a window belonging to the process hosting
  the runtime
- **THEN** the provider SHALL return nothing rather than the host process's own element
- **NOTE** Verifiable only against the real Windows UIA provider with an own-process window
  on screen, not the mock.

### Requirement: Windows UIA hit-test uses the native element-from-point facility

On Windows, hit-test SHALL be resolved through the UI Automation `ElementFromPoint` facility, so that window z-order, layering, and cross-process boundaries are handled by the platform rather than reconstructed.

#### Scenario: Overlapping windows resolve to the topmost (real provider)

- **WHEN** two application windows overlap and hit-test is called with a point in the overlapping region
- **THEN** the node returned SHALL belong to the window that is visually on top at that point
- **NOTE** Verifiable only against the real Windows UIA provider, not the mock.

### Requirement: AT-SPI hit-test resolves window z-order and in-window z-order from distinct sources

AT-SPI hit-test SHALL resolve the element in two stages, each level of z-order from its correct source. At the window level, the frontmost top-level application window at the point SHALL come from the window manager's stacking order (X11 EWMH stacking, without an EWMH window manager the X server's stacking of the root's children, or the PlatynUI compositor's surface-under-point), NOT from AT-SPI, which lacks a cross-application stacking view, and SHALL be correlated to its top-level Accessible.

#### Scenario: The frontmost window at the point is chosen by WM stacking (real provider)

- **WHEN** two application windows overlap and hit-test is called with a point in the overlapping region
- **THEN** the element returned SHALL belong to the window the window manager reports as frontmost at that point, not to a window lower in the stack that also covers the point
- **NOTE** Verifiable only against real windows on X11 / the PlatynUI compositor, not the mock.

#### Scenario: Without a window manager the frontmost window is chosen by the X server's stacking order (real provider)

- **GIVEN** two overlapping application windows on an X11 display without a window manager
- **WHEN** hit-test is called with a point in the overlapping region
- **THEN** the element returned SHALL belong to the window the X server stacks on top
- **NOTE** Verifiable only against real windows on the X11 lane without a window manager, not the mock.

### Requirement: AT-SPI hit-test resolves the element within a window by a geometric bounds search

At the in-window level, the element SHALL be resolved by a geometric bounds search over the application's accessible tree — reading each node's toolkit-aware screen bounds and selecting the smallest-area node whose bounds contain the point (the most specific box under the cursor). The toolkit's own point hit-test (`Component.GetAccessibleAtPoint`) SHALL NOT be relied upon, being unreliable across toolkits (some report inaccurate screen extents; some return the widget *beneath* an overlay).

#### Scenario: Element inside the frontmost window is resolved in window coordinates (real provider)

- **WHEN** hit-test has selected the frontmost window (which exposes the AT-SPI Component interface) at the point
- **THEN** the provider SHALL translate the point into that window's coordinate system and return the deepest child at that point
- **NOTE** Verifiable only against a real AT-SPI application, not the mock.

#### Scenario: A window without the Component interface does not abort the search

- **WHEN** the candidate window (or an intermediate node) does not expose the Component interface
- **THEN** hit-test SHALL skip it gracefully and continue with the next candidate rather than erroring out
- **NOTE** Verifiable only against a real AT-SPI application, not the mock.

### Requirement: The AT-SPI in-window search is scoped by the selected window

When a managed frame maps to the selected window, the in-window search SHALL be scoped to that frame; when the selected window is an override-redirect popup with no managed frame, the search SHALL cover the whole application subtree and SHALL NOT prune by parent bounds, so a popup drawn larger than — and outside — the frame that owns it in the accessible tree is still reached.

#### Scenario: An overlapping popup wins over the client area beneath it (real provider)

- **WHEN** a popup, menu, or tooltip is displayed over a window's client area and hit-test is called with a point covered by both
- **THEN** the provider SHALL return the popup/menu element, not the client-area element beneath it
- **NOTE** Verified against real AT-SPI applications with a live open menu-bar menu (egui/AccessKit and Qt), not the mock. Transient right-click context menus are out of scope for this top-down resolver: on Qt the popup *is* exposed on AT-SPI but only event-driven (a `PopupMenu` child of the `Application`, reachable via the item's `parent()` chain and via `getChildren` down from the popup, but absent from the `Application`'s own top-down `getChildren`), so a bounds walk cannot reach it. Picking them needs event-driven tree updates (see the `atspi-event-driven-tree` change).

### Requirement: An AT-SPI hit inside a popup wins over the smallest containing box

Selecting the smallest containing box decides among the nodes of one layer. A popup, which is a transient popup grafted under its application or a node reporting the AT-SPI popup layer such as a GTK 4 popover, SHALL win over that box: a hit inside a popup SHALL win over every hit outside it, and a hit inside a popup SHALL win over one in the popup it was opened from. A widget beneath a popup can be smaller than the menu item above it.

#### Scenario: A point inside a GTK 4 submenu resolves to its item (real provider)

- **GIVEN** the GTK 4 fixture with its `menu-edit` menu and the nested submenu `menu-edit-more` open, the submenu drawn over the window's controls
- **WHEN** hit-test is called with the center of a submenu item's `Bounds`
- **THEN** the provider SHALL return that item or one of its descendants, not a control beneath the submenu
- **NOTE** Real provider only, on both Linux lanes, with GTK 4.18 or later.

### Requirement: The mock provider resolves hit-test geometrically

The mock provider SHALL implement hit-test by walking its in-memory tree and returning the deepest node whose bounds contain the point, honoring declared stacking order among siblings and skipping hidden nodes (`@visible="false"` ⇒ `Control:IsVisible` false), so that hit-test behavior (deepest-node selection, misses, z-order among overlapping mock nodes, and the hidden-node exclusion) can be exercised deterministically in unit and CI tests without a real desktop.

#### Scenario: Mock deepest-node selection is deterministic

- **WHEN** the mock tree has a child node fully inside a parent node and hit-test is called with a point inside the child
- **THEN** the mock SHALL return the child node

#### Scenario: Mock miss returns nothing

- **WHEN** hit-test is called with a point outside all mock node bounds
- **THEN** the mock SHALL return an empty result

#### Scenario: Mock resolves overlapping siblings by stacking order

- **WHEN** two sibling mock nodes overlap and hit-test is called with a point inside the overlapping region
- **THEN** the mock SHALL return the sibling declared on top (higher stacking order), not the one beneath it, so that z-order selection is covered by a deterministic test without a real desktop

#### Scenario: Mock skips a hidden node at the point

- **WHEN** a mock node whose bounds contain the point is marked hidden (`@visible="false"`)
- **THEN** the mock SHALL NOT return it, resolving instead to the visible node beneath/around the point — so the hidden-node exclusion is covered without a real desktop
