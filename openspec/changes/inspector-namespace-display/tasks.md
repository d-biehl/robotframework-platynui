# Tasks

## 1. Qualified node label (model)

- [ ] 1.1 Give the test-only `MockNode` in `apps/inspector/src/model/tree_data.rs` a constructor with namespace, role (`&'static str`) and name; `MockNode::new(id)` keeps `Control` / `"Mock"` / name = id. Verify: `just test-crate platynui-inspector` passes unchanged, including the `async_tasks` tests.
- [ ] 1.2 Add unit tests for the label, one per scenario of "A node label shows the role as an XPath name test writes it" (`item`, `control`, `app`, `native`, unnamed, line feed, tab) plus the prefix length of the label value (`item:` → 5, `control` → 0). Verify: they fail for the expected reason (missing prefix / missing type).
- [ ] 1.3 Implement `xpath_role_name` and the `NodeLabel` value (design D1, D2); `format_node_label` returns it and `UiNodeData`'s label cache holds it. Verify: the tests of 1.2 pass.
- [ ] 1.4 Add a unit test that a node result's label (`SearchResultItem::from_evaluation_item` with `EvaluationItem::Node`) equals the tree label of the same `item` node, then make `from_evaluation_item` call `format_node_label` and carry `NodeLabel` through `VisibleRow`, `SearchResultItem::Node` and the selected label (design D3). Verify: the test passes and `cargo clippy -p platynui-inspector --all-targets` is clean.
- [ ] 1.5 Remove `namespace_cache`, `preload_namespace` and its call in `preload_row_caches` (design D6). Verify: no reference is left (`grep -rn namespace_cache apps/inspector`) and `just test-crate platynui-inspector` passes.
- [ ] 1.6 Update `dev-docs/inspector.md`: the label format in the "UI Tree" and "XPath Search" bullets, the `SearchResultItem` note in the model layer section, and a troubleshooting entry "An element is visible in the Inspector, but the locator finds nothing" that explains the prefix rule and points to `*:Role` for locators meant for several platforms. Verify: the examples in the entry match the unit-test labels.

## 2. Dimmed prefix (views)

- [ ] 2.1 Add unit tests for the label drawing helper (design D4), one per scenario of "The namespace prefix of a label is drawn dimmed": an `item` label gives the section `item:` in the weak text colour and the rest in the place's colour; a `control` label gives no weak section; an invalid tree row keeps the whole label grey and struck through; the job's text equals the full label. Verify: they fail before the helper exists.
- [ ] 2.2 Implement the helper and draw the tree row (`view/tree_view.rs`), the node result (`view/results_panel.rs`) and the attributes panel header (`view/attributes.rs`) through it. Verify: the tests of 2.1 pass; run the Inspector against a real application with `--theme light` and `--theme dark` and check that `item:` and `app:` prefixes are dimmed but readable in tree, result list and header.
- [ ] 2.3 Add an acceptance test to the egui Inspector suites (follow the `robot-test-style` skill) that reads the Inspector's own accessibility tree: the row of the launched test application has a name starting with `app:` (scenarios "The accessible name keeps the prefix" and "An application row carries the app prefix"). Verify: the suite passes with `just test-acceptance-x11 --suite <suite>` and `just test-acceptance-compositor --suite <suite>`.
- [ ] 2.4 Mention the dimmed prefix in the "UI Tree" bullet of `dev-docs/inspector.md`. Verify: the wording matches the spec (prefix dimmed, text and accessible name unchanged).

## 3. "Picked: …" message (view model)

- [ ] 3.1 Add unit tests for the message text, one per scenario of the modified "Picker events appear as transient messages" (`Picked: item:ListItem "Item 1"`, `Picked: item:TableRow`), against a function that builds the text from a node so `MockNode` can drive it. Verify: they fail for the expected reason.
- [ ] 3.2 Tighten "Completed Pick Announces The Picked Element" in `tests/acceptance/egui/inspector_toolbar.robot`: the message equals `Picked: ` followed by the name of the picked button's tree row, instead of only containing `Picked:` and `Click Me` (follow the `robot-test-style` skill). Verify: it fails against the current Inspector.
- [ ] 3.3 Build the message from `format_node_label(node)` (design D5). Verify: the tests of 3.1 pass and the suite of 3.2 passes on the X11 lane.
- [ ] 3.4 Update the "Status Bar" bullet of `dev-docs/inspector.md`: the message shows the tree label. Verify: the example matches the unit test.

## 4. Verification

- [ ] 4.1 Run `just check`, `just test-crate platynui-inspector` and `openspec validate inspector-namespace-display --strict`. Verify: all clean.
- [ ] 4.2 Run the egui Inspector suites on the X11 and compositor lanes (`just test-acceptance-x11 --suite '*.Egui.Inspector*'`, same for `test-acceptance-compositor`). Verify: all pass.
- [ ] 4.3 On the Windows VM, run the egui Inspector suites (`just test-acceptance-windows --suite '*.Egui.Inspector*'`) and open the Inspector once against a list: labels match what UIA reports (e.g. list items unprefixed) and the prefix is dimmed. Verify: suites pass and the observation is noted in the commit body.

## Workflow follow-up

- Every commit of this change carries a `Co-authored-by:` trailer for Fabian Tsirogiannis (febb0e), author of pull request #13; take the address from that pull request's commits.
- Close pull request #13 with a reference to the commits that land this change.
- Archive the change after review.
