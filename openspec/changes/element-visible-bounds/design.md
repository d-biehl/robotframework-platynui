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
- The runtime offers the components of every `Rect` value as alias attributes (`crates/runtime/src/xpath.rs:1208`, test at `:1921`), so `VisibleBounds.Width` needs no extra code.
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

**Assumed:**

- UIA reports a real `BoundingRectangle` for elements that are scrolled out of a container but still realized (not virtualized). If it reports an empty one instead, `VisibleBounds` is empty, which is the intended answer as well. To be confirmed on the Windows VM.

**Flagged, not changed here:** UIA's `IsVisible` already includes `IsOffscreen` (`dev-docs/architecture.md:751`), while AT-SPI's and Java's `IsVisible` is the toolkit's visibility flag. `IsInView` hides that difference for the "can it be seen" question; `IsVisible` itself keeps its per-provider meaning.

## Goals / Non-Goals

**Goals:**

- One computation of the visible part, used by every provider, so `VisibleBounds`, `IsInView` and the fallback `ActivationPoint` mean the same everywhere.
- Pointer actions never act on a point that cannot be seen, and say so.
- Reading these values for many elements in one query stays within the cost #11 measured.

**Non-Goals:**

- Occlusion: another window, popup or overlay covering the visible part. A hit-test check before the click could add it later.
- `BringIntoViewable` and automatic scrolling.
- Changing `Bounds`, emitting `ActivationArea`, or changing `IsVisible`.
- macOS (AX stub).

## Decisions

### D1: The visible area is computed once, in `platynui-core`, from ancestors

A function in `platynui_core::ui` takes a node and walks `UiNode::parent()` to the root, reading each ancestor's `IsVisible` and `Bounds`. It builds on #11's `VisibleArea` (`Unbounded`, `Within(Rect)`, `Nothing`, with `narrow`): a hidden ancestor makes it `Nothing`, missing or empty bounds leave it unchanged, other bounds intersect it. `VisibleBounds` is the node's own `Bounds` intersected with that area, or an empty rectangle. #11's containment check with a rounding tolerance is not needed: the question is now "is anything visible", not "is everything inside".

Every provider adds `VisibleBounds` (and derives `IsInView` from it) as a lazy attribute next to `Bounds`, calling this function. The desktop node reports its own bounds.

Alternatives rejected:

- **Each provider computes it in its own way.** UIA and AT-SPI have no "visible rectangle" call, so each would rebuild the same ancestor walk, and the values could drift apart again, which is the problem this change removes.
- **Derive it in the runtime's XPath layer.** Python reads attributes from the provider node, so `Get Attribute Value` and the pointer check would not see it.
- **Clip `Bounds` itself**, as the Java agent does for table cells. `Bounds` also serves highlighting, screenshots and offsets, which need the element's full geometry; and the change would silently alter every existing use.

### D2: Popups start again from the desktop, decided by role, in the same function

The walk treats an ancestor as a popup when its role is `PopupMenu`, `Menu`, `ToolTip`, `Window` or `Dialog`, or when it is a `List` whose parent is a `ComboBox` (#11, design D6, measured on Qt). Above a popup only hidden ancestors count; the popup's own bounds narrow its descendants, except a combo box's list, whose reported width is too small. Applying the rule to every ancestor in the walk, not only to the node itself, gives a node reached through the hit-test the same value as one reached through a query. #11 linked a child to its parent only in `children()`, so nodes built by the hit-test missed the popup rule and computed a different value.

Alternative rejected: limit the rule to AT-SPI. The roles are PlatynUI's normalized roles; on UIA a popup is usually a top-level window already, so the rule changes nothing there, and Swing hangs popup menus below their invoker much like Qt does.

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

- `platynui-core`: unit tests for the area and `VisibleBounds` from the spec scenarios (fully visible, partly clipped, scrolled out, desktop edge, no overlap, hidden ancestor, ancestors without bounds, popup roles, combo box list), for `IsInView` and the fallback `ActivationPoint`, and for `Evaluation` and the memo (#11's tests plus a test that a hit-test-style node with linked parents gets the same value as a query node).
- `platynui-runtime`: attribute values are read inside their own query for `evaluate` and `EvaluationStream` (#11's test), and the hit-test runs as one query.
- `platynui-provider-mock`: the mock computes `VisibleBounds` and `IsInView` from its tree; the mock tree gains a scroll container with a fully visible, a partly clipped and a scrolled-out child. The hit-test gate test keeps a partly visible node pickable.
- Robot Framework, mock lane first (`tests/BareMetal`): default point, offset inside, offset in the clipped part, scrolled-out element, edges, no `VisibleBounds`, absolute coordinates, `Pointer Press`. pytest for the high-level `MouseProxy` check.
- Acceptance: the Qt fixture's `--in-view` mode from #11 (scrolling tab bar and combo box) with a suite that runs on X11, in the compositor and on Windows: a scrolled-out tab is not in view, a cut tab is in view and is clicked in its visible part, open combo and menu entries are in view, closed ones are not. On Windows additionally a Swing table row scrolled out of view reports `IsInView = false` through JAB.

## Risks / Trade-offs

- [Occlusion is not detected] → A point in `VisibleBounds` can still lie under a window, a popup or an overlay such as the tab bar's own scroll buttons. Documented; a hit-test check can add it later.
- [Content that overflows an ancestor without being clipped] (web `overflow: visible`, Qt Quick `clip: false`) → Such content gets a `VisibleBounds` smaller than what is shown, so a click into the overflowing part fails with a clear message instead of landing. Clicking by absolute coordinates remains possible.
- [A test that relied on clicking an invisible point] now fails → Intended. The message says why, and absolute coordinates are the explicit way around it.
- [UIA's native clickable point outside our computed `VisibleBounds`] (our ancestor walk clips more than the screen does) → The click would fail although UIA vouches for the point. Watch for it on the Windows VM. If it occurs, trust the native point and skip the check for it.
- [Cost of the ancestor walk] → Shared per query (D4). Direct reads outside a query walk the ancestors each time; a single `Get Attribute Value` is dominated by the query that finds the element (#11 measured 2 %).
- [A node whose parent is no longer held] → The walk ends at the last reachable ancestor and may clip too little. All providers keep their parents; hit-test nodes on AT-SPI hold them explicitly.
- [Substituted top-level geometry on generic Wayland] → Where the window manager cannot place a window, toolkit geometry is window-relative and the desktop clip works on the wrong coordinates (#11 Risks). Unchanged by this change; usually harmless because window-relative coordinates start at 0,0.
- [Merge with #11's base] → #11 is based on `4165ce01` and conflicts with `main` in `provider-atspi/src/node.rs` and the Qt fixture. Its code is ported by hand onto the current geometry code, not merged.

## Migration Plan

- Behavioral change with an additive attribute: `VisibleBounds` is new; `IsInView` on AT-SPI, the fallback `ActivationPoint` for partly visible elements, and pointer actions aimed at invisible points change behavior. No API is removed.
- Needs a native rebuild (`just build-native`).
- Rollback: revert the change's commits. The Python check and the provider changes can be reverted independently of `VisibleBounds` itself.
- Pull request #11 is closed with a reference to this change once it lands; its author is co-author of the commits that take over its code.
