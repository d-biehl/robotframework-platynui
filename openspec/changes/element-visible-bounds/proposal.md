# Proposal

## Why

A pointer action can land on the wrong element without anyone noticing. A tab scrolled out of its tab bar, an entry of a closed combo box or content of a closed dialog still reports itself as in view on Linux, because the AT-SPI provider reads `IsInView` from the state set alone and ignores geometry. A click on such an element hits a scroll button, the window behind or another widget, and the keyword passes. The same can happen with an element that is only partly visible: the default click point is the centre of the whole element, which may lie in the clipped part.

Pull request #11 attacked this by making `IsInView` on AT-SPI mean "fully in view". That fixed the tab, but it gave the attribute a different meaning on Linux than on Windows, and since the high-level library checks `IsInView` before every pointer and keyboard action, a large element that never fits its viewport (a wide tree row, a table larger than its scroll area) could no longer be operated on Linux at all.

The discussion of #11 separated two questions that one attribute cannot answer together:

- **Can the element be seen at all?** A property of the element.
- **Is the point I am about to click visible?** A question about a point, which depends on the action (activation point, centre, or an offset the test gives), so no element property can answer it.

This change answers the first with `IsInView` and gives the second the data it needs: the visible part of the element, `VisibleBounds`. It takes over the parts of #11 that hold under this split (the geometry of the visible area, hidden ancestors, popups, the per-query cache, the Qt fixture) with its author as co-author.

## What Changes

- **New attribute `control:VisibleBounds`** on every element that has `Bounds`: the part of the element that lies inside the area its ancestors leave visible, the desktop included. An element below a hidden ancestor, or scrolled or clipped out entirely, has an empty `VisibleBounds`. Every ancestor clips, whatever its role, with two exceptions. A node that is a window of its own — an open menu or combo box list the toolkit hangs below the widget that opened it — is judged against the desktop; which node is one the provider answers from its platform (on AT-SPI: top-level window, popup layer, or a popup the platform lists; on UIA: a top-level window handle, or a popup window of the process the node lies in), never from the role. And an entry of a collection (a node in the `item` namespace, such as a tree item or a tab header) does not clip its descendants: toolkits put a tree item's children below its row and hang a notebook page below its tab header, so they are judged against the enclosing container. One computation in `platynui-core` serves every provider, so the attribute means the same on every platform. Like every rectangle, it gets the `VisibleBounds.X` / `.Width` / … aliases.
- **`IsInView` gets one meaning on every platform:** `true` while the element is visible and its `VisibleBounds` is not empty, that is, while at least part of it can be seen. It is derived from `VisibleBounds` in every provider instead of the AT-SPI state set, UIA's `IsOffscreen` or Java's `showing`. On AT-SPI this is a behavior change: elements below a hidden ancestor and elements scrolled or clipped out entirely now report `false`. A partly visible element stays in view.
- **The default click point lies in the visible part.** A provider without a native clickable point (AT-SPI, the Java Access Bridge, the Java agent, and UIA when `GetClickablePoint` fails) reports `ActivationPoint` as the centre of `VisibleBounds` instead of the centre of `Bounds`. For a fully visible element both are the same point. The fallbacks in the Robot Framework libraries (BareMetal's point resolution, the high-level library's default click position) use the centre of `VisibleBounds` too.
- **Pointer actions aimed at an element check their point.** When a pointer keyword of BareMetal or a pointer action of the high-level library resolves its target point from an element (activation point, centre, anchor or offset), it fails with a clear message when that point lies outside the element's `VisibleBounds`, instead of clicking whatever is there. Actions given absolute screen coordinates are not checked.
- **Windows UIA sorts collection entries into the `item` namespace** by control type (`ListItem`, `TreeItem`, `TabItem`, `DataItem`, `HeaderItem`), as AT-SPI and the Java Access Bridge already do by role, instead of deriving the namespace from `IsControlElement`. A node of a WinForms tree on .NET Framework, which UI Automation reports as a `Tree`, becomes `item:TreeItem`. The exception for entries above needs it on Windows, and the same entry locator then works on every platform. **Behavior change on Windows:** `//ListItem`, `//TabItem` and the like no longer match; `//item:ListItem` or `//*:ListItem` does.
- **Hit-test keeps excluding elements reported as not in view**; with the new meaning that is an element with no visible part. The note in `element-at-point` that the meaning is still being defined goes.
- **Not part of this change:** detecting that another window, popup or overlay covers the visible part (occlusion; a hit-test check before a click could add it later), the `BringIntoViewable` pattern and automatic scrolling, emitting `ActivationArea`, and the `IsVisible` divergence between providers (UIA's `IsVisible` already includes `IsOffscreen`; only a node that lies inside an open popup window of its process counts as visible there although UIA reports it offscreen, which WinForms menus need).

## Capabilities

### New Capabilities

- `element-visible-area`: what an element's visible part is and what is derived from it: the `VisibleBounds` attribute, the rules for hidden ancestors, ancestors without bounds and popups, `IsInView` as "visible and something of it can be seen", the default `ActivationPoint` inside the visible part, and that the values follow the current geometry in every query.
- `pointer-element-targeting`: how a pointer action aimed at an element chooses its point and refuses a point outside the element's visible part, in the BareMetal keywords and in the high-level library.

### Modified Capabilities

- `element-at-point`: the requirement "Hit-test does not return hidden nodes" refers to the defined meaning of `IsInView` instead of a meaning still to be defined.
- `menu-item-namespace`: collection entries are in the `item` namespace on Windows UIA too, decided by control type; a WinForms tree node is `item:TreeItem`.

## Impact

- **Rust crates:**
  - `platynui-core`: the visible-area computation (from #11's `VisibleArea`, now producing a rectangle), `UiNode::is_own_window()`, `Evaluation` (the query scope from #11) and the per-query memo; the attribute name `VisibleBounds`; the doc comment of `IsInView`; contract expectations.
  - `platynui-runtime`: every XPath evaluation and every hit-test runs as one `Evaluation`; the desktop node reports `VisibleBounds`; the component aliases `VisibleBounds.X` … `.Height` join those of `Bounds`.
  - `platynui-provider-atspi`, `platynui-provider-windows-uia`, `platynui-provider-java-jab`, `platynui-provider-java` (agent backend): `VisibleBounds`, the derived `IsInView`, the `ActivationPoint` fallback, and which of their nodes are windows of their own (AT-SPI reads the platform's popup list for it, UIA the popup windows of the process). The UIA provider also takes the namespace from the control type. The Java agent already clips table cells to the visible part of their table; for them nothing changes.
  - `platynui-provider-mock`: `VisibleBounds` and `IsInView` computed from the mock tree like a real provider; the mock tree gains a clipped container for the tests, and its nested items get coordinates inside their parents.
- **Python / Robot Framework:** `PlatynUI.BareMetal` (point resolution, the check in the pointer keywords, library docs on `IsInView` and `VisibleBounds`); the high-level library `PlatynUI` (`core.adapter_devices`, `core.devices`: default click position and the check before pointer actions; the `Element` pattern reads `VisibleBounds`).
- **Native rebuild:** required (`just build-native`); the attribute and the provider changes live in the `platynui_native` module.
- **Platforms/providers:** Linux X11 and Wayland via AT-SPI, Windows via UIA and the Java providers, the mock. macOS (AX stub) is out of scope. The values on UIA and the Java providers change little (a partly visible element was already in view there); on AT-SPI they change as described above.
- **Behavior changes (not BREAKING for the API):**
  - `IsInView` on AT-SPI turns `false` for elements below a hidden ancestor and for elements entirely scrolled or clipped out.
  - `ActivationPoint` moves into the visible part for partly visible elements on every provider without a native clickable point.
  - Pointer keywords aimed at an element fail when the resolved point lies outside the visible part. A test that relied on clicking an invisible point now fails with a clear message; clicking by absolute coordinates stays possible.
  - On Windows, entry locators without a prefix (`//ListItem`, `//TabItem`) no longer match; `item:` or `*:` does. The high-level library's item classes already look entries up as `item:`, so they start to find them on Windows.
- **Tests:** unit tests in `platynui-core` and the providers; a runtime test for the query scope; mock RF suites for the pointer check (written first); the Qt fixture's scrolling tab bar and combo box from #11 with an acceptance suite on X11, the compositor and Windows; a notebook page check in the GTK 3 and GTK 4 catalog suites; the WinForms test window gains a menu strip and a nested tree, with a suite for its entries, and the WinForms runtime-id suite addresses tab headers as `item:TabItem`; a Swing check on Windows; pytest for the high-level library.- **Docs:** `dev-docs/architecture.md` (Element and ActivationTarget patterns, the provider snapshot in §10), `dev-docs/platform-linux.md`, `dev-docs/platform-windows.md`, the BareMetal library documentation.
- **Related work:** pull request #11 is superseded by this change and closed once it lands. The open change `verify-display-scaling` checks that a click at the reported `ActivationPoint` lands on the element; it is not affected by where the fallback point lies.
