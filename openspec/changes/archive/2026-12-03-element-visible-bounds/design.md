# Design

## Context

See proposal.md for the motivation and specs/ for the requirements. References are to `main` at `6f126683`; pull request #11 (`refs/remotes/pr/11`, head `332e4db4`) is cited where its code is taken over.

**Verified in the code:**

- Each provider computes `IsInView` on its own today:
  - AT-SPI from the state set alone (`Visible || Showing`), the same as `IsVisible` (`crates/provider-atspi/src/node.rs:1859-1868`);
  - UIA as `!IsOffscreen` (`crates/provider-windows-uia/src/node.rs:1016-1031`);
  - JAB from `states.showing` (`crates/provider-java-jab/src/node.rs:438`) and the Java agent from `element.showing` (`crates/provider-java/src/agent/node.rs:348`);
  - the desktop node always `true` (`crates/runtime/src/runtime/desktop.rs:53`).
- `ActivationPoint`:
  - UIA asks `GetClickablePoint` and falls back to the centre of `BoundingRectangle` (`crates/provider-windows-uia/src/node.rs:1033-1052`, `map.rs:167`);
  - AT-SPI uses the centre of the Component extents (`node.rs:1825`, `dev-docs/architecture.md:788`), JAB the centre of the bounds (`crates/provider-java-jab/src/node.rs:1074`), the Java agent the centre of its rectangle (`crates/provider-java/src/agent/node.rs:344`);
  - the mock only reports one where the tree declares it (`crates/provider-mock/src/tree.rs:338`).
- The Java agent already clips table cells and rows to the table's `getVisibleRect()`: nothing visible means no `Bounds`, no `ActivationPoint` and `IsInView = false`; partly visible content gets a clipped rectangle (`dev-docs/platform-windows.md:101`). For such nodes `Bounds` already is the visible part.
- Every provider keeps a node's parent as a stored `Weak` (`provider-windows-uia/src/node.rs:459`, `provider-java-jab/src/node.rs:374`, `provider-java/src/agent/node.rs:262`; AT-SPI also holds it alive, `provider-atspi/src/node.rs` `hold_parent`). Siblings therefore share one parent object.
- The runtime offers component aliases only for the attributes it names: `Bounds.X` … `Bounds.Height` and `ActivationPoint.X`/`.Y` (`crates/runtime/src/xpath.rs`, the direct lookup in the element's attribute resolution and the expansion in `NodeAttributeIter`). `VisibleBounds` has to be added to that list; found while implementing task 2.2, where the alias test came back empty.
- `Rect::contains` treats the left and top edges as inside and the right and bottom edges as outside; `Rect::intersection` returns `None` for no overlap (`crates/core/src/types/rect.rs:61-83`).
- Python reads attributes straight from the provider node, not through XPath (`src/PlatynUI/core/adapters/ui_node.py:139-200`). A value derived only in the XPath layer would differ between XPath and `Get Attribute Value`.
- Point resolution:
  - BareMetal takes `ActivationPoint`, else the centre of `Bounds`, or adds the given offset to the top-left of `Bounds` (`src/PlatynUI/BareMetal/__init__.py:2276-2343`). All six pointer keywords use this resolution (`:2346`, `:2387`, `:2428`, `:2461`, `:2498`, `:2533`).
  - The high-level library takes the centre of `ActivationArea`, else `ActivationPoint`, else the centre of `Bounds` (`src/PlatynUI/core/adapter_devices.py:53-64`), and resolves anchors and offsets against `Bounds` (`src/PlatynUI/core/devices.py:218-283`).
- No provider emits `ActivationArea` today (no producer in `crates/provider-*`).
- The AT-SPI hit-test gates candidates on `IsVisible` and `IsInView` explicitly false (`crates/provider-atspi/src/lib.rs:748`) and builds its candidate nodes itself, with their parent held (`lib.rs:658`). The mock mirrors the gate (`crates/provider-mock/src/node.rs:78-86`).
- The attribute contract lists `IsInView` as optional for the Element pattern (`crates/core/src/ui/contract/testkit.rs:623-627`).
- `XPath` evaluations enter at `evaluate_iter` and `EvaluationStream::new` (`crates/runtime/src/xpath.rs:255`, `:282`), and results are converted lazily (`:375`). The hit-test enters at `Runtime::element_at_point` (`crates/runtime/src/runtime/input.rs:87`).
- #11 measured on a real Qt application: computing the ancestors' area anew for every element made `//CheckBox/@IsInView` over about 100 check boxes 39 % slower; caching it per query brought that to 10 % (#11, design D3).
- Namespaces of collection entries:
  - AT-SPI and the Java Access Bridge put entry roles into the `item` namespace by role (`crates/provider-atspi/src/node.rs:1048-1161`, `crates/provider-java-jab/src/map.rs:84-120`), as spec `menu-item-namespace` requires.
  - UIA derives the namespace from `IsControlElement` and `IsContentElement` (`crates/provider-windows-uia/src/node.rs:416-424`, the cached variant `:231-240`, requested in `com.rs:149-154`). A list entry or tab header that is a control element therefore lands in `control`, so `//item:ListItem` finds nothing on Windows.
  - The high-level library looks its item classes up with the `item` prefix (`src/PlatynUI/ui/item.py:28`), so those lookups find nothing on Windows today.

**Assumed:**

- UIA reports a real `BoundingRectangle` for elements that are scrolled out of a container but still realized (not virtualized). If it reports an empty one instead, `VisibleBounds` is empty, which is the intended answer as well. To be confirmed on the Windows VM.

**Measured** (2026-11-30, test apps under X11 and in the PlatynUI compositor, ancestor chain of the first entry of an open menu or combo box):

| Toolkit, popup | popup node hangs below | its AT-SPI layer | platform popup list |
|---|---|---|---|
| Qt, File menu | the `File` menu item | `Background` (Qt reports it for every node) | listed, rectangle equal to the node's |
| GTK 3, menu bar menu | the menu bar; the `Menu` node carries the menu bar entry's rectangle | `Popup`, also on every entry | listed, rectangle unlike any node's |
| GTK 3, combo box | the combo box | `Popup` | listed, equal |
| GTK 4, menu | the `menu-file` menu item | `Popup` | listed, equal |
| GTK 4, drop-down | the combo box | `Popup` | listed, equal |

The egui test app could not be measured this way: its window leaves the AT-SPI tree once another short-lived AT client starts. egui draws its menus and combo lists inside its own window. In the compositor, the GTK 3 menu bar entries are placed above the menu bar instead of in the listed popup; that is a placement problem of the existing geometry code, not of this change.

**Measured** (2026-12-01, X11): the GTK 3 notebook `tabs-basic` (bounds 209,475 684×52) hangs the content of each page below its tab header: `item:TabItem` `tab-one` at 216,482 45×19 holds the label `tab-one content` at 209,508 684×19, outside the header. GTK 4 puts its pages next to the tab list instead. With every ancestor clipping, the content of every GTK 3 notebook page would have no visible part.

**Measured** (2026-11-30 and 2026-12-01, Windows 11 VM, the UIA provider at `baec943d` with this change applied):

| Toolkit, element | where UIA puts it | geometry | other signals |
|---|---|---|---|
| Qt, File menu and combo box list | top-level, directly below the application | — | — |
| Qt, scrolling tab bar | tabs below the tab bar | a scrolled-out tab at x 1462 beside the tab bar at x 320–640 | — |
| Win32 combo box list (`ComboLBox`) | top-level, directly below the application | — | own window handle |
| Native Win32 menu (`#32768`, a WinForms `MainMenu`) | top-level `Menu` node directly below the application, entries inside it | — | `IsOffscreen` right |
| WPF menu | a window node with its own top-level window handle below the main window, entries inside it | — | `IsOffscreen` right |
| WinForms `MenuStrip` menu | the entries below the `MenuItem` that opened it, no node between; again below a top-level `Menu` node with its own window handle | entries outside the opening item | UIA reports entries 2–4 of the open menu as `IsOffscreen`, steadily over 15 s while the menu is open; entry 1 overlaps the menu strip by one pixel and is not, so UIA apparently judges them against the menu strip's window; the dropdown window has the style `WS_POPUP` without a caption |
| WinForms `TreeView` (.NET Framework) | nested: tree > root > child > grandchild | each child row below its parent's row | nodes report control type `Tree` (50023), empty names, `SelectionItem` and `ExpandCollapse` patterns; the tree itself only `Selection` |
| Explorer navigation tree (Win32) | nested `TreeItem`s, the root item with bounds 0×0 | children outside their parent | — |
| WinForms `TabControl` | page content next to the tab headers, below the tab control | — | headers are control elements, so `control:TabItem` |
| WinForms `ListView` in details view and `DataGridView` | list: `Header` > `HeaderItem` per column, `ListItem` per row; table: a `Custom` node per row holding the cells | — | cells are `DataItem`; the table's header cells report `Header`, the container type, so they stay in `control` |

The WinForms menu shows that UIA's own `IsOffscreen` cannot stand in for the geometry, and that a toolkit can list a popup's entries below the widget that opened it without any node of the popup between. Of the menus measured, only WinForms' `ToolStrip` family does this; the rules below are written for the platform (window handles, popup windows), not for WinForms, and leave the others unchanged.

**Measured** (2026-12-01/02, Windows VM, Swing test app, RobotCode sessions with the Java agent switched off and on): where an open popup's entries hang.

| Popup | Java agent | Access Bridge |
|---|---|---|
| menu, lightweight (drawn inside the frame) | the popup in the frame's `LayeredPane` | the popup in the frame's `LayeredPane` |
| combo box list, lightweight | the popup (`BasicComboPopup`) in the frame's `LayeredPane` | the popup (role `popup menu`) below the combo box, outside it; no window handle, no relation |
| combo box list, heavyweight (reaching past the frame) | a top-level window `Popup$HeavyWeightWindow` below the application | the popup still below the combo box, and a top-level window of the process with the same rectangle and its own window handle |

The agent also lists a menu's entries a second time, as accessible children of the `JMenu`, with bounds computed from the menu's origin instead of the popup's (`SwingTree.childrenOf`, the bounds at `SwingTree.java:674`).

**Measured** (2026-12-01, X11 and the Windows VM, with RobotCode sessions): nodes without geometry — no Component interface on AT-SPI, an empty `BoundingRectangle` on UIA — that hold descendants with geometry.

| Test app | such nodes | where |
|---|---|---|
| Qt, GTK 3, GTK 4 (X11); Qt, WinForms (Windows) | none, apart from Qt's closed popup menu, which is hidden | — |
| egui through AccessKit (X11 and Windows) | 5 panels and the menu bar's `Menu`, all directly below the window; the open File menu's `Menu`, below the `menu-file` button | the open menu's entries (20,53 38×20) lie outside that button (13,26 25×20) |

egui has no node for its `ScrollArea`; its widgets hang directly below a panel, so only the window clips them. On Windows these geometry-less containers read `IsVisible = false`, because UIA's `IsVisible` also required a non-empty rectangle, so nothing below them was visible: almost every egui widget would have refused a pointer action.

**Flagged, not changed here:** UIA's `IsVisible` already includes `IsOffscreen` (`dev-docs/architecture.md:753`), while AT-SPI's and Java's `IsVisible` is the toolkit's visibility flag. `IsInView` hides that difference for the "can it be seen" question; `IsVisible` itself keeps its per-provider meaning, apart from two UIA corrections: a node inside an open popup window counts as visible (D2), which a WinForms bug makes necessary, and an empty rectangle alone no longer makes an element invisible (D10).

## Goals / Non-Goals

**Goals:**

- One computation of the visible part, used by every provider, so `VisibleBounds`, `IsInView` and the fallback `ActivationPoint` mean the same everywhere.
- Pointer actions never act on a point that cannot be seen, and say so.
- Reading these values for many elements in one query stays within the cost #11 measured.

**Non-Goals:**

- Occlusion: another window, popup or overlay covering the visible part. A hit-test check before the click could add it later.
- `BringIntoViewable` and automatic scrolling.
- Changing `Bounds`, emitting `ActivationArea`, or changing `IsVisible` (apart from the two UIA corrections of D2 and D10).
- macOS (AX stub).

## Decisions

### D1: The visible area is computed once, in `platynui-core`, from ancestors

A function in `platynui_core::ui` takes a node and walks `UiNode::parent()` to the root, reading each ancestor's `IsVisible` and `Bounds`. It builds on #11's `VisibleArea` (`Unbounded`, `Within(Rect)`, `Nothing`, with `narrow`): a hidden ancestor makes it `Nothing`, missing or empty bounds leave it unchanged, other bounds intersect it. `VisibleBounds` is the node's own `Bounds` intersected with that area, or an empty rectangle. #11's containment check with a rounding tolerance is not needed: the question is now "is anything visible", not "is everything inside".

Every provider adds `VisibleBounds` (and derives `IsInView` from it) as a lazy attribute next to `Bounds`, calling this function. The desktop node reports its own bounds.

Alternatives rejected:

- **Each provider computes it in its own way.** UIA and AT-SPI have no "visible rectangle" call, so each would rebuild the same ancestor walk, and the values could drift apart again, which is the problem this change removes.
- **Derive it in the runtime's XPath layer.** Python reads attributes from the provider node, so `Get Attribute Value` and the pointer check would not see it.
- **Clip `Bounds` itself**, as the Java agent does for table cells. `Bounds` also serves highlighting, screenshots and offsets, which need the element's full geometry; and the change would silently alter every existing use.

### D2: A window of its own starts again from the desktop; the provider says which node is one

Parent and child in the accessibility tree say what belongs to what, not what lies inside what. Usually both agree; a popup is the exception that matters: toolkits hang an open menu or a combo box's list below the widget that opened it, although it is a window of its own and lies outside that widget. Every ancestor clips its descendants, whatever its role, except where a node is a window of its own: there the area starts again from the desktop, and only a hidden ancestor between still leaves nothing. The node's own bounds clip its descendants as usual. Entries of a collection are the other exception (D8).

Whether a node is a window of its own is the provider's knowledge of its platform, not a role: `UiNode` gains a method `is_own_window()` (default `false`) that the walk asks for every ancestor and for the node itself. Asking it for every ancestor, not only for the node, gives a node reached through the hit-test the same value as one reached through a query; #11 linked a child to its parent only in `children()`, so nodes built by the hit-test missed its popup rule.

**AT-SPI** answers from three signals, measured on X11 and in the PlatynUI compositor (see Context):

1. a real top-level window of its application (the provider's `is_real_toplevel`);
2. the AT-SPI popup layer (`Component.GetLayer() == Popup`), which GTK 3 and GTK 4 report on their menus, drop-downs and — for GTK 3 menu bar menus — on every entry;
3. bounds equal to a popup surface the platform lists for the node's process: the viewable override-redirect windows of a popup type on X11 (`popups_of`, `crates/platform-linux-x11/src/window_manager.rs:477`) and the compositor's `list_popups`. Qt reports no popup layer and hangs its menu below the menu item, so this is its only signal; its menu node's bounds equal the listed popup exactly. The comparison allows one pixel per edge for rounding. The popup list is read at most once per query and process (D4).

**UIA** answers from two signals, measured on the Windows VM (see Context):

1. UI Automation reports a native window handle for the node that is a top-level window (the window is its own root). Qt's popups and the Win32 combo box list already hang below the application, so this signal matters only where a toolkit nests a top-level window below another node.
2. The node lies outside its parent's bounds and inside a visible top-level popup window (`WS_POPUP`) of its process that does not contain its parent's bounds. This is the WinForms menu: its entries hang below the item that opened the menu, with no node of the dropdown window between. The popup windows are enumerated at most once per query and process (D4), and only for nodes outside their parent's bounds. This mirrors the third AT-SPI signal; containment instead of equality, because no node carries the dropdown's rectangle on that path.

A popup window here is a visible top-level window of the process with the `WS_POPUP` style and without a caption, so menus, drop-downs and tooltips count, dialogs do not.

UIA's `IsVisible` (not offscreen and a non-empty rectangle) stays, with one exception the WinForms menu needs: a node that UIA reports as offscreen but that lies entirely inside such a popup window counts as visible. Without it, the second and later entries of an open WinForms menu would be neither visible nor in view on either path, although their `VisibleBounds` are right (Context). The popup list of signal 2 serves this check as well, and it is read only for nodes reported offscreen.

**Java**, measured (see Context):

- The agent hangs every popup where Swing puts it: inside the frame's layered pane, or as a top-level window. Its window nodes (`java.awt.Window`) are windows of their own; nothing else is needed.
- The Access Bridge lists a combo box's popup below the combo box. A node is a window of its own there when it is a top-level window, when Java reports the role `popup menu` for it (the only sign of a lightweight popup the bridge gives), or when it lies outside its parent inside a popup window of its process, as for UIA. The bridge takes that list from the platform's window manager (`WindowManager::popups`, which the Windows window manager now implements with the rule of the UIA provider), read at most once per query and process, as AT-SPI reads the X11 and compositor lists. The UIA provider keeps its own list until `gate-uia-window-patterns` hands it the window manager.

Alternatives rejected:

- **Roles** (`PopupMenu`, `Menu`, `ToolTip`, `Window`, `Dialog`, a combo box's list), as #11 did: a role says what a node is meant to be, not where the toolkit puts it, and a role list misses whatever a toolkit names differently.
- **UIA's `IsOffscreen` in place of the geometry**: WinForms reports visible entries of an open menu as offscreen (Context), and Qt does not report a scrolled-out tab as offscreen.
- **Only nodes with their own window handle clip, on UIA** (how Win32 clips child windows): Qt draws all widgets of a window without window handles of their own, so its scrolled-out tab would stay in view.
- **The combo box exception of #11** (a Qt combo box list does not clip its wider entries): with `IsInView` meaning "something is visible", a clipped entry is still in view and its activation point lies in its visible part, so the exception is no longer needed.

### D3: `IsInView` and the fallback `ActivationPoint` are derived from `VisibleBounds`

`IsInView = IsVisible && !VisibleBounds.is_empty()` in every provider, replacing the state set, `IsOffscreen` and `showing`. `ActivationPoint` keeps the native point where the platform has one (UIA `GetClickablePoint`); otherwise, and when the native lookup fails, it is the centre of `VisibleBounds`, or the centre of `Bounds` when nothing is visible. For a fully visible element the centre does not move. For the Java agent's clipped table cells `Bounds` is already the visible part, so their values stay as they are.

### D4: One query shares ancestor values; nothing is kept beyond it

Taken over from #11 (design D3): `platynui_core::ui::Evaluation` names one query, and the runtime marks it as running on the thread while it builds an `XPath` evaluation and while it produces each result (`evaluate_iter`, `EvaluationStream`). New here: `Runtime::element_at_point` runs as one `Evaluation` too, so the hit-test's gate on `IsInView` shares ancestor values across the candidates it visits.

Where #11 stored the cached area in a field of `AtspiNode`, this change keeps a per-thread memo in `platynui-core` that lives only while an `Evaluation` runs. It maps an ancestor node, identified by its allocation and held by a `Weak` reference so a freed node's address cannot stand for another node, to the area it leaves for its descendants. Outside a query nothing is memoized and every read walks the ancestors anew. Correctness never depends on a memo hit.

Alternatives rejected (from #11): caching until `invalidate()`, which went stale after a dialog was moved within one runtime; no cache, 39 % slower; clearing in `prepare_for_evaluation`, which needs a new `UiNode` method and leaves direct reads between queries stale.

### D5: The pointer check lives where the point is resolved, in Python

BareMetal's point resolution and the high-level library's `MouseProxy` resolution are where a point is derived from an element (default, anchor, offset). Both:

1. read `VisibleBounds` when the element reports it;
2. use the centre of `VisibleBounds` in place of the centre of `Bounds` for elements without `ActivationPoint`;
3. raise before any pointer movement when the resolved point lies outside `VisibleBounds` (`Rect.contains` semantics).

The message names the point and says that it lies outside the visible part of the element; it does not repeat the locator text. The check needs no Rust change beyond the attribute. Absolute coordinates without an element pass through unchecked; that is the way to click a point deliberately, regardless of what the tree reports.

The high-level library keeps preferring `ActivationArea` over `ActivationPoint` (`adapter_devices.py:59-64`). Since no provider emits `ActivationArea`, this changes nothing now, and the check still catches a point outside the visible part if one ever does.

### D6: The hit-test keeps its gate

#11 dropped `IsInView` from the AT-SPI and mock hit-test gates, because a strictly defined `IsInView` would have excluded partly visible nodes. With `IsInView` meaning "something is visible", the gate excludes only nodes with no visible part, such as a tab scrolled out of its tab list whose stale bounds cover a neighbouring widget. The gate stays, and the spec's note that the meaning is still open is replaced.

### D7: Testing posture

- `platynui-core`: unit tests for the area and `VisibleBounds` from the spec scenarios (fully visible, partly clipped, scrolled out, desktop edge, no overlap, hidden ancestor, ancestors without bounds, windows of their own, a role that does not decide), for `IsInView` and the fallback `ActivationPoint`, and for `Evaluation` and the memo (#11's tests plus a test that a hit-test-style node with linked parents gets the same value as a query node).
- `platynui-runtime`: attribute values are read inside their own query for `evaluate` and `EvaluationStream` (#11's test), and the hit-test runs as one query.
- `platynui-provider-mock`: the mock computes `VisibleBounds` and `IsInView` from its tree; the mock tree gains a scroll container with a fully visible, a partly clipped and a scrolled-out child. The hit-test gate test keeps a partly visible node pickable.
- Robot Framework, mock lane first (`tests/BareMetal`): default point, offset inside, offset in the clipped part, scrolled-out element, edges, no `VisibleBounds`, absolute coordinates, `Pointer Press`. pytest for the high-level `MouseProxy` check.
- Acceptance: the Qt fixture's `--in-view` mode from #11 (scrolling tab bar and combo box) with a suite that runs on X11, in the compositor and on Windows: a scrolled-out tab is not in view, a cut tab is in view and is clicked in its visible part, open combo and menu entries are in view, closed ones are not. On Windows additionally a Swing table row scrolled out of view reports `IsInView = false` through JAB.
- Popups on Windows beyond WinForms: the Win32 test window gains a `--menu` mode with a native menu bar, opened by keyboard in its suite (a click is undone by the activation; `gate-uia-window-patterns` adds that test); a WPF helper window, run by Windows PowerShell like the WinForms one, has a menu longer than the window is high, so its last entry lies below the main window, inside a popup window that UIA lists below the main window. A UIA unit test checks that the popup windows are read once per query and process.
- Entries (D8, D9): `platynui-core` unit tests for nested entries, a page below its tab header, a hidden entry and a `control` ancestor that clips whatever its role. The GTK 3 and GTK 4 catalog suites check that the content of the current notebook page is in view and that of the other page is not. The WinForms test window gains a menu strip, an expanded tree, a list in details view and a table, with a suite that every tree node is `item:TreeItem` and in view, that list rows, column headers and table cells are entries, and that a menu entry reached through the item that opened it is in view, is clicked, and leaves the view — and is no longer visible — when the menu closes. Nodes without geometry (D10): `platynui-core` unit tests for a menu without bounds below its button and for a container without bounds below its window; an egui acceptance test that the entries of the open File menu are in view, run on X11, in the compositor and on Windows, where the egui suites also show that UIA containers with an empty rectangle no longer hide their content. The mock cannot express entries with bounds: it reports the attributes of its `item` nodes in the `item` namespace, where the computation does not read `Bounds`.

### D8: Entries of a collection do not clip; their namespace says which node is one

Toolkits nest entries in ways that say nothing about where they lie: UIA nests tree items and puts each child row below its parent's row (Win32 and WinForms trees), and GTK 3 hangs the content of a notebook page below its tab header (Context). The entry is a row or header inside a container; what can be seen of its descendants is decided by that container. So an ancestor in the `item` namespace does not narrow the area with its bounds; its hidden state still counts, so a collapsed entry leaves nothing of its children. The entry itself is narrowed by its ancestors as before.

The `item` namespace is the providers' own classification of collection entries (spec `menu-item-namespace`), made from the platform's role or control type. The computation reads only the namespace, so it stays free of role lists, in line with D2.

Alternatives rejected:

- **A role list in the computation** (`TreeItem`, `TabItem`, …): the same objection as for windows of their own (D2).
- **Correcting the fixtures instead**: real toolkits nest this way, so fixtures that hide it would test nothing.
- **Skipping item ancestors only for item descendants**: the GTK 3 notebook page is a `control` descendant of an entry.

### D9: UIA sorts collection entries into the `item` namespace by control type

D8 relies on the namespace, and on UIA it is derived from `IsControlElement` today, which puts list entries and tab headers into `control` (Context). The UIA provider therefore takes the namespace from the control type, as AT-SPI and the Access Bridge take it from the role: `ListItem`, `TreeItem`, `TabItem`, `DataItem` and `HeaderItem` go to `item`, every other control type to `control`. A WinForms tree on .NET Framework reports its nodes as `Tree`; a `Tree` that supports the `SelectionItem` pattern is a node (the tree itself supports only `Selection`), so it is exposed as `item:TreeItem`. The pattern's availability joins the properties the provider caches while it walks the tree (`com.rs:149-154`); a node built otherwise, as by the hit-test, asks for it once, and only when its control type is `Tree`.

This also lets the high-level library's item classes find their elements on Windows, and makes the same entry locator (`//item:ListItem`) work on every provider.

Alternatives rejected:

- **Keeping `IsControlElement`**: D8 would not apply on Windows, and locators for entries would keep differing between platforms.
- **A `Tree` below another `Tree`** as the sign of a node: needs the parent's control type when the namespace is decided, which a node built by the hit-test does not have yet without another call.
- **The legacy MSAA role** of the node: WinForms reports `ROLE_SYSTEM_OUTLINE` (35), the tree's role, for its nodes as well.

### D11: The agent lists a menu's entries once

A `JMenu` has no child components, so the agent grafts its accessible children, which are the very `JMenuItem` components that the open popup already shows in the layered pane; their bounds are computed from the menu's origin and are wrong. The agent no longer grafts an accessible child that is itself a component shown in another container: while the menu is open, its entries appear in the popup only. While it is closed they are shown nowhere and stay grafted below the menu, so a walk still finds them (as through the Access Bridge, and as the live fixture test `live_agent_serves_table_cells_the_bridge_cannot` expects), now without bounds: a grafted child that is a component takes its place on screen from that component, and has none while it is not shown. Accessible children that are not components (list entries, table cells) are grafted as before.

Alternatives rejected: correcting only the duplicate's bounds — an open menu's entry would still match twice; dropping closed menus' entries — the tree would lose them, unlike the bridge's.

### D10: A node without geometry does not place its descendants

AccessKit gives egui's panels and menus no geometry, and it hangs an open menu below the button that opened it, while the entries lie outside that button (Context). A node without bounds says nothing about where its descendants are; so its descendants are judged against the nearest ancestor that is a window of its own — the top-level window, or the desktop when there is none — not against the ancestors between. A node with empty bounds counts the same, unless it is hidden. The walk keeps, next to the area and the desktop's, the area of the nearest window of its own.

UIA reports such nodes with an empty rectangle. Its `IsVisible` therefore no longer requires a non-empty rectangle: it is "not offscreen", with the popup exception of D2, as AT-SPI's visibility does not depend on the geometry either. An element with an empty rectangle stays out of view, because its `VisibleBounds` are empty.

Alternatives rejected:

- **Asking AccessKit and egui to report popups** (a popup layer, or bounds on the popup node): right in the long run, but until then egui's menus could not be clicked, and UIA has no layer to report.
- **Ignoring an empty rectangle only in the walk** and leaving `IsVisible` as it was: needs a second visibility answer from every provider next to `IsVisible`.
- **Restarting from the window only for descendants outside the node's parent**: a geometric guess where the tree already says that the node has no place.

Risk: a geometry-less group inside a scroll viewport would let its children escape the viewport's clipping. None of the measured toolkits has one (Context).

## Risks / Trade-offs

- [A node whose rectangle happens to equal an open popup of its process] would be taken for a window of its own and escape its ancestors' clipping, only while that popup is open → Unlikely; the match also requires the same process.
- [On UIA, a node outside its parent that happens to lie inside another popup window of its process] (a dialog that does not contain the node's parent) would escape its ancestors' clipping while that window is shown → Unlikely; it needs a node already outside its parent, and the same process.
- [An entry whose descendants overflow it and are cut by the toolkit] (a cell editor wider than its cell) → The entry no longer narrows them, so a click into the cut part is not refused; the enclosing container still clips.
- [A geometry-less group inside a scroll viewport] would let its children escape the viewport's clipping (D10) → Not seen in Qt, GTK or WinForms; egui has no scroll-area nodes at all.
- [Locators for entries change on Windows] (`//ListItem`, `//TabItem`, `//DataItem` no longer match, `item:` or `*:` does) → Intended (D9); the shared suites already use `*:` or `item:`, the WinForms suite is updated.
- [No platform popup list] (generic Wayland) → Qt menus are then clipped by the menu item that opened them; GTK still reports its popup layer. Documented.
- [Occlusion is not detected] → A point in `VisibleBounds` can still lie under a window, a popup or an overlay such as the tab bar's own scroll buttons. Documented; a hit-test check can add it later.
- [Content that overflows an ancestor without being clipped] (web `overflow: visible`, Qt Quick `clip: false`) → Such content gets a `VisibleBounds` smaller than what is shown, so a click into the overflowing part fails with a clear message instead of landing. Clicking by absolute coordinates remains possible.
- [A test that relied on clicking an invisible point] now fails → Intended. The message says why, and absolute coordinates are the explicit way around it.
- [UIA's native clickable point outside our computed `VisibleBounds`] → The click fails although UIA vouches for the point. Measured 2026-12-02 on the Windows VM: Qt's `GetClickablePoint` for `in-view-tab-01`, cut by 12 px at the left edge of its tab bar (bounds x 308–410, visible part 320–410), is (359, 1021), the centre of the whole tab, which still lies in the visible part. Qt derives the point from the full rectangle, so a tab cut by more than half would get a native point outside its visible part and refuse a click without coordinates; the message says why, and a click with an offset into the visible part works. Not changed here.
- [Cost of the ancestor walk] → Shared per query (D4). Direct reads outside a query walk the ancestors each time; a single `Get Attribute Value` is dominated by the query that finds the element (#11 measured 2 %).
- [A node whose parent is no longer held] → The walk ends at the last reachable ancestor and may clip too little. All providers keep their parents; hit-test nodes on AT-SPI hold them explicitly.
- [Substituted top-level geometry on generic Wayland] → Where the window manager cannot place a window, toolkit geometry is window-relative and the desktop clip works on the wrong coordinates (#11 Risks). Unchanged by this change; usually harmless because window-relative coordinates start at 0,0.
- [Merge with #11's base] → #11 is based on `4165ce01` and conflicts with `main` in `provider-atspi/src/node.rs` and the Qt fixture. Its code is ported by hand onto the current geometry code, not merged.

## Migration Plan

- Behavioral change with an additive attribute: `VisibleBounds` is new; `IsInView` on AT-SPI, the fallback `ActivationPoint` for partly visible elements, and pointer actions aimed at invisible points change behavior. On Windows, entries move from the `control` to the `item` namespace, so locators that name their role without a prefix (`//ListItem`) need `item:` or `*:`. No API is removed.
- Needs a native rebuild (`just build-native`).
- Rollback: revert the change's commits. The Python check and the provider changes can be reverted independently of `VisibleBounds` itself.
- Pull request #11 is closed with a reference to this change once it lands; its author is co-author of the commits that take over its code.

## Open Questions

- None: UIA and Java are answered in D2, from measurements.
