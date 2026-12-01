# Tasks

## 1. Visible area in `platynui-core`

- [x] 1.1 Port #11's `Evaluation` (`crates/core/src/ui/evaluation.rs`) with its tests and export it from `platynui_core::ui`. Verify: `just test-crate platynui-core` passes.
- [x] 1.2 Add unit tests for the visible area and `VisibleBounds`, one per scenario of the requirements "An element reports the part of it that can be seen", "A hidden ancestor leaves nothing visible", "An ancestor without bounds does not narrow the visible area" and "A window of its own is judged against the desktop" (asked of every ancestor of the walk, not only of the node itself; a popup role without `is_own_window()` is clipped). Verify: they fail for the expected reason.
- [x] 1.3 Implement the visible-area function (design D1, D2) on #11's `VisibleArea` with `UiNode::is_own_window()` (default `false`) instead of roles, add the attribute name `VISIBLE_BOUNDS` to `attribute_names::element`, rewrite the doc comment of `IS_IN_VIEW` to the new meaning, and list `VisibleBounds` as optional in the Element contract expectations. Verify: the tests of 1.2 pass.
- [x] 1.4 Add unit tests for the derived values ("IsInView means that something of the element can be seen", "The default activation point lies in the visible part", provider-independent part), then implement the shared helpers for `IsInView` and the fallback `ActivationPoint` (design D3). Verify: the tests pass.
- [x] 1.5 Add unit tests for the per-query memo (values shared inside one `Evaluation`, read anew in the next and outside any, a freed ancestor never matched by address), then implement the memo (design D4). Verify: the tests pass and `cargo clippy -p platynui-core --all-targets` is clean.
- [x] 1.6 Update `dev-docs/architecture.md` §6: the Element pattern gains `VisibleBounds` and the meaning of `IsInView`; the `ActivationTarget` fallback reads "native point, else the centre of the visible part" (line 493). Verify: the wording matches the spec requirements.

## 2. Runtime

- [x] 2.1 Port #11's runtime test (attribute values are read inside their own query, for `evaluate` and for `EvaluationStream`) and add a test that `Runtime::element_at_point` runs as one query. Verify: they fail before 2.2.
- [x] 2.2 Run every `XPath` evaluation and every hit-test as one `Evaluation` (`crates/runtime/src/xpath.rs`, `crates/runtime/src/runtime/input.rs`), and give the desktop node `VisibleBounds` equal to its bounds. Verify: the tests of 2.1 pass and `just test-crate platynui-runtime` passes, including the rectangle alias test for `VisibleBounds.Width`.

## 3. Mock provider

- [x] 3.1 Give the nested items of `crates/provider-mock/assets/mock_tree.xml` (tree items, combo box items) coordinates inside their parents, and extend it with a scroll container holding a fully visible, a partly clipped and a scrolled-out child, plus a hidden container with a child, and add provider tests for their `VisibleBounds` and `IsInView`, and for the hit-test returning the partly visible child. Verify: they fail before 3.2.
- [x] 3.2 Compute `VisibleBounds` and `IsInView` in the mock through the core function; keep declared `ActivationPoint` values as the mock's native points. Verify: the tests of 3.1 pass and `just test-crate platynui-provider-mock` passes.

## 4. Robot Framework libraries (mock lane first)

- [x] 4.1 Write the mock suite `tests/BareMetal/pointer_visible_part.robot` (follow the `robot-test-style` skill), one test per scenario of "The default target point lies in the visible part", "A target point outside the visible part fails the action" and "Every pointer action aimed at an element is checked" that the mock can express: default point, visible centre without `ActivationPoint`, offset inside, offset in the clipped part (pointer stays), scrolled-out element, left and right edge, element without `VisibleBounds`, absolute coordinates, `Pointer Press`. Verify: `just test-baremetal --suite PointerVisiblePart tests/BareMetal` (the recipe builds the mock native module itself) runs and the tests for the new behavior fail for the expected reason.
- [x] 4.2 Implement the BareMetal point resolution and check (design D5) in `src/PlatynUI/BareMetal/__init__.py`. Verify: the suite of 4.1 passes and `just test-baremetal` passes as a whole.
- [x] 4.3 Add pytest tests for the high-level `MouseProxy`: default position uses the visible centre without `ActivationPoint`, an anchor or offset outside `VisibleBounds` raises before the pointer moves. Then implement it in `src/PlatynUI/core/devices.py` / `adapter_devices.py` and read `VisibleBounds` in the `Element` pattern adapter. Verify: `just test-python` passes.
- [x] 4.4 Document in the BareMetal library documentation what `@IsInView` and `@VisibleBounds` mean (the same on every platform) and that pointer keywords aimed at an element fail on a point outside its visible part, with absolute coordinates as the explicit way around it (follow the keyword docstring style). Verify: `just check` passes and the libdoc renders the new paragraphs.

## 5. AT-SPI provider and the Qt fixture

- [x] 5.1 Port #11's `--in-view` mode of `apps/test-app-qt/main.py` (scrolling tab bar, combo box) onto the current fixture and its README, and write the acceptance suite `tests/acceptance/qt/in_view.robot` without a platform tag (follow the `robot-test-style` skill): last tab scrolled out is not in view; scrolling right makes it in view; a tab cut by the edge is in view and `Pointer Click` on it makes it current; open combo and menu entries are in view, closed ones not. Verify: it fails on X11 before 5.2 for the expected reason.
- [x] 5.2 Implement `is_own_window()` (top-level window, AT-SPI popup layer, bounds equal to a popup the platform lists for the process, design D2), `VisibleBounds`, the derived `IsInView` and the `ActivationPoint` fallback in `platynui-provider-atspi`; keep the hit-test gate (design D6) and update its doc comment. Verify: `just test-crate platynui-provider-atspi` passes and the suite of 5.1 passes on X11 and in the compositor.
- [x] 5.3 Update `dev-docs/platform-linux.md` (Component-gated attributes, how `IsInView` and `VisibleBounds` come about) and the AT-SPI rows of `dev-docs/architecture.md` §10. Verify: the rows name the core computation, not the state set.

## 6. Entries of a collection

- [x] 6.1 Add unit tests in `platynui-core` for the requirement "An entry of a collection does not narrow the visible area": a nested tree item below its parent's row, a nested item scrolled out of its tree, a notebook page below its tab header, a hidden entry, and a `control` ancestor with an entry role that still clips (the test node gains a namespace). Verify: they fail for the expected reason.
- [x] 6.2 Add to the GTK 3 and GTK 4 catalog suites (`tests/acceptance/gtk3/catalog.robot`, `tests/acceptance/gtk4/catalog.robot`) a test that the content of the current notebook page is in view and that of the other page is not (GTK 4 keeps only the current page on the tree; follow the `robot-test-style` skill). Verify: it fails on X11 for GTK 3 before 6.3.
- [x] 6.3 Let an ancestor in the `item` namespace narrow the area only by its hidden state (design D8), and update the module documentation and the Element note of `dev-docs/architecture.md` §6. Verify: the tests of 6.1 pass, `just test-crate platynui-core` passes, and the suites of 6.2 pass on X11 and in the compositor.

## 6b. Nodes without geometry

- [x] 6.4 Add unit tests in `platynui-core` for the scenarios "An entry of a menu without geometry is judged against its window" and "A container without bounds keeps the clipping of its window", and an egui acceptance test (`tests/acceptance/egui/interaction.robot`) that the entries of the open File menu are in view and report their `Bounds` as `VisibleBounds`. Verify: the unit test of the menu fails, and the egui test fails on X11, for the expected reason.
- [x] 6.5 Judge the descendants of a node without bounds (or with empty bounds, not hidden) against the nearest window of its own (design D10), and update the module documentation and the Element note of `dev-docs/architecture.md` §6. Verify: the tests of 6.4 pass, `just test-crate platynui-core` and `just test-crate platynui-provider-mock` pass, and the egui suites pass on X11 and in the compositor.
- [x] 6.6 In `platynui-provider-windows-uia`, report `IsVisible` from `IsOffscreen` alone, keeping the popup exception (design D10), and update the UIA rows of `dev-docs/architecture.md` §10 and `dev-docs/platform-windows.md`. Verify: `just clippy-windows` is clean, and on the Windows VM the egui suites, the WinForms suites and the Qt `in_view` suite pass.

## 7. Windows UIA provider

- [x] 7.1 On the Windows VM, measure how UIA exposes an open Win32/WinForms menu, a combo box's drop-down list and a tree with nested items (ancestor chain, bounds, native window handle and its top-level window), and record in design.md which property tells a window of its own (Open Questions). Verify: the design names the property with the measurement.
- [x] 7.2 Extend the WinForms test window (`apps/winforms-test-window`) with a menu strip `menu-file` whose entries report through a `last-action-<ident>` label, and an expanded tree `treeMain` with nested nodes. Write the suite `tests/acceptance/winforms/visible_area.robot` (follow the `robot-test-style` skill): every node of `treeMain` is `item:TreeItem` and in view, `treeMain` itself is `Tree`; an entry of the open menu reached through `menu-file` reports its `Bounds` as `VisibleBounds`, a `Pointer Click` without coordinates activates it, and it is out of view once the menu closed; the tab headers of `tabMain` are `item:TabItem` and not `TabItem`. Address the tab headers in `tests/acceptance/winforms/runtime_ids.robot` as `item:TabItem`. Verify: on the Windows VM the new tests fail for the expected reason before 7.3 and 7.4.
- [x] 7.3 Add unit tests for the namespace and role a UIA element gets from its control type and the `SelectionItem` pattern, then take the namespace from the control type (design D9) in `platynui-provider-windows-uia`, with the pattern's availability among the cached properties. Verify: `just check-windows` is clean, the unit tests pass on the VM, and the namespace tests of 7.2 pass.
- [x] 7.4 Implement `is_own_window()` from the two signals of design D2 (a top-level window handle; outside the parent and inside a popup window of the process that does not contain the parent, enumerated at most once per query and process), `VisibleBounds`, the derived `IsInView` (replacing `!IsOffscreen`), the exception that a node inside such a popup window is visible although UIA reports it offscreen, and the fallback of `ActivationPoint` to the centre of `VisibleBounds` when `GetClickablePoint` fails. Verify: `just check-windows` is clean and the suite of 7.2 passes on the VM.
- [x] 7.5 Update the UIA rows of `dev-docs/architecture.md` §10 and `dev-docs/platform-windows.md` (namespace by control type, windows of their own, `VisibleBounds`), and the WinForms suites' documentation. Verify: the rows match the implementation.

- [x] 7.6 Give `apps/win32-test-window` a `--menu` mode (an ordinary window with a native menu bar `menu-file` and a label that reports the chosen entry as `last-action-<entry>`), move the window's launch into `tests/acceptance/win32/resources/win32_window.resource`, and add `tests/acceptance/win32/native_menu.robot`: no entry is in view while the menu is closed; opened by keyboard, `menu-file-new` is in view and visible in full; choosing it reports it and closes the menu. Add the click case, which the activation breaks, to `gate-uia-window-patterns` as a test written first there. Verify: `just clippy-windows` is clean and the suite passes on the Windows VM.
- [x] 7.7 Add the WPF helper window `apps/wpf-test-window` (Windows PowerShell, no build; excluded from the Cargo workspace) with a menu longer than the window is high, and `tests/acceptance/wpf/menu.robot`: the last entry lies below the main window, is in view and visible in full, a click activates it, and it leaves the view when the menu closes. Verify: the suite passes on the Windows VM.
- [x] 7.8 Extend the WinForms test window with the list `listMain` (details view) and the table `gridMain`, and `tests/acceptance/winforms/entries.robot` with tests that list rows, column headers and table cells are entries, and that a closed menu entry is not visible. Add to `tests/acceptance/egui/interaction.robot` a test that no container of the `menu-file` button is reported hidden, and a UIA unit test that the popup windows are read once per query and process. Verify: the suites pass on the Windows VM and the unit tests pass there.
- [x] 7.9 Update the helper paragraph of `dev-docs/testing-strategy.md` for the Win32 window's menu mode, the WinForms window's new controls and the WPF window. Verify: the paragraph names each helper's suites.

## 8. Java providers

- [ ] 8.1 On the Windows VM, measure how the Java agent and the Access Bridge expose an open Swing menu and a combo box's popup list (ancestor chain, bounds, whether the node is a `java.awt.Window` or a top-level object), and record the property in design.md. Verify: the design names the property with the measurement.
- [ ] 8.2 Add a test to the Swing acceptance suites: a row of the fixture's scrolling table that lies below the viewport reports `IsInView = false` and an empty or absent `VisibleBounds`, through the Java agent and through the Access Bridge. Verify: it fails for the bridge before 8.3.
- [ ] 8.3 Implement `is_own_window()` from the property of 8.1, `VisibleBounds`, the derived `IsInView` and the `ActivationPoint` fallback in `platynui-provider-java-jab` and in the agent backend of `platynui-provider-java`; the agent's clipped table cells keep their values. Verify: `just test-crate platynui-provider-java-jab` and `just test-crate platynui-provider-java` pass.
- [ ] 8.4 Update the Java rows of `dev-docs/architecture.md` §10 and the off-view note in `dev-docs/platform-windows.md`. Verify: the note explains how the agent's clipped `Bounds` and `VisibleBounds` relate.

## 9. Verification

- [ ] 9.1 Run `just check`, `just test`, `just test-python`, `just test-baremetal` and `openspec validate element-visible-bounds --strict`. Verify: all clean.
- [ ] 9.2 Run the Qt, GTK 3, GTK 4 and egui acceptance suites (all of them) on the X11 and compositor lanes (`just headless=true test-acceptance-x11 --suite '*.Qt.*'`, the same for `*.Gtk3.*`, `*.Gtk4.*` and `test-acceptance-compositor`, plus the egui hit-test and Inspector picker suites). Verify: all pass.
- [ ] 9.3 On the Windows VM, run the Qt `in_view` suite, the WinForms suites, the Swing suites and all egui suites, and compare `ActivationPoint` with `VisibleBounds` for a partly visible element (design Risks: native clickable point outside the computed visible part). Verify: suites pass; the comparison is noted in the commit body.

## Workflow follow-up

- Commits that take over code from pull request #11 carry a `Co-authored-by:` trailer for its author (febb0e); take the address from that pull request's commits.
- Close pull request #11 with a friendly comment and a reference to the commits that land this change.
- Archive the change after review.
