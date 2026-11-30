# Design

## Context

See proposal.md for the motivation and specs/ for the requirements. References are to `main` at `cb59d5de`.

**Verified in the code:**

- The XPath engine makes `control` the default element namespace and binds the prefixes `control`, `item`, `app`, `native` (`crates/runtime/src/xpath.rs:364-368`). `Namespace::is_default()` is true only for `Control` (`crates/core/src/ui/namespace.rs`). A role in `control` is therefore written without prefix; the label never shows `control:`.
- The node label is built by `format_node_label` (`apps/inspector/src/model/tree_data.rs:390`) as `Role "Name"` with the bare role, cached by `UiNodeData::preload_label` (`tree_data.rs:174`) and handed to the tree as `VisibleRow.label: String` (`apps/inspector/src/viewmodel/tree_vm.rs:12-29`, `:270`). The tree draws it as one `RichText`, struck through and grey for an invalid node and with the strong colour when selected (`apps/inspector/src/view/tree_view.rs:196-203`).
- `SearchResultItem::from_evaluation_item` builds the node label a second time, inline (`tree_data.rs:41-51`). The result list draws node results in the hyperlink colour (`apps/inspector/src/view/results_panel.rs:240-247`); "Copy Label" and "Copy Full Result" copy that text (`apps/inspector/src/lib.rs:966-987`).
- The attributes panel header shows the selected row's label (`inspector_vm.rs:499-520`, `async_tasks.rs:125`, `:271-278`, drawn with `ui.strong` at `apps/inspector/src/view/attributes.rs:95`).
- The attributes panel already writes attribute names the XPath way in the ungrouped view (`attributes.rs:314`) and in "Copy Name" / "Copy Row" (`attributes.rs:637`, `:673`), through `xpath_attribute_name` (`tree_data.rs:410`). This change leaves the attributes table alone (see Non-Goals).
- The "Picked: …" message is built from the name, with the bare role as fallback (`apps/inspector/src/viewmodel/inspector_vm.rs:313-315`).
- `UiNodeData.namespace_cache` is filled by `preload_namespace` (`tree_data.rs:168-171`, called from `preload_row_caches` at `:265`) and cleared in `refresh` (`:370`), but never read.
- Every real provider resolves `UiNode::namespace()` once per node and caches it: AT-SPI, JAB and the Java agent in the step that `role()` already triggers; Windows UIA in a `OnceLock` (`crates/provider-windows-uia/src/node.rs:416-423`). Application nodes are in `app` on AT-SPI, UIA and the Java provider.
- egui 0.37 gives a `Label` the accessible name `galley.text()` (`egui-0.37.0/src/widgets/label.rs:281`), which for a multi-section layout is the full text of all sections. `Visuals::weak_text_color()` exists (`egui-0.37.0/src/style.rs:1251`).
- The acceptance suite `tests/acceptance/egui/inspector_toolbar.robot:47-75` checks the "Picked: …" message with `contains(@Name,"Picked:") and contains(@Name,"Click Me")`; it keeps passing with the new message.

**Assumed:** none.

**Flagged, not changed here:** the spec `menu-item-namespace` requires collection data items (`ListItem`, `TreeItem`, …) to be in the `item` namespace, without naming a provider. Windows UIA returns `control` for every element whose `IsControlElement` is true (`crates/provider-windows-uia/src/node.rs:418-420`), which list items usually are. The Inspector will show this difference (`item:ListItem` on Linux, `ListItem` on Windows). Whether UIA or the spec is right belongs to a change of its own.

## Goals / Non-Goals

**Goals:**

- One label value per node that every view draws and copies, and that knows where its prefix ends.
- Dimmed prefix without changing the label's text.

**Non-Goals:**

- No change to which namespace a provider assigns.
- No change to the attributes table: names, the grouped view's headers (`control`, `app`, `item`, `native`), the filter and the copy actions stay as they are. Only the panel's header line, which shows the node label, changes.
- No "copy locator" action, no settings toggle for the prefix.
- No dimming of attribute prefixes (`native:Foo`) or of the "Picked: …" message.

## Decisions

### D1: The role is qualified by a helper next to `xpath_attribute_name`

A private `xpath_role_name(namespace: Namespace, role: &str) -> String` in `tree_data.rs` returns the role for `Namespace::is_default()` and `ns:role` otherwise. It takes `Namespace` because the caller has one from `UiNode::namespace()`.

Alternative rejected: one helper for roles and attributes. The two rules agree today, but for different reasons (`control` is the default element namespace; `control` attributes have no namespace at all), so each gets its own helper and doc comment. Taken over from pull request #13.

### D2: The label is a small value type that knows its prefix

`format_node_label` returns a `NodeLabel` holding the full text and the length of the prefix part (`item:` including the colon, zero for `control`). `UiNodeData`'s label cache, `VisibleRow`, `SearchResultItem::Node` and the selected label in the view model carry a `NodeLabel`. Its text accessor serves every place that needs a string (copy actions, the "Picked: …" message, tests); the views use the split to draw the prefix.

Alternatives rejected:

- **Keep `String` and find the prefix by parsing the label** (up to the first colon before the first space). It works for the format we build, but it parses our own output and breaks silently if the format changes.
- **Keep the namespace per row (`namespace_cache`) and rebuild the split in the view.** The result list and the attributes header have no `UiNodeData`, so they would need the namespace passed separately anyway. A label that carries its split serves all three places the same way.

### D3: One label function for tree, results and header

`SearchResultItem::from_evaluation_item` calls `format_node_label` instead of building the label inline, so tree and result list agree by construction (taken over from #13). The attributes header already reuses the row's label.

### D4: One drawing helper for the dimmed prefix

A view helper builds an egui `LayoutJob` from a `NodeLabel` and the style of the place: the prefix section in `weak_text_color()`, the rest in the place's colour (the default, strong or hyperlink colour); an invalid tree row keeps its grey, struck-through look for the whole label, prefix included. The tree row, the node result and the attributes header draw their label through it. The helper is a pure function of label, colours and flags, so unit tests can check the sections and colours without a running UI. Because egui names a label by `galley.text()`, the accessible name stays the full label.

Alternative rejected: two adjacent `Label` widgets (prefix and rest). They would become two accessibility nodes, so the row's accessible name would lose the prefix, and the existing acceptance locators on the row text would break.

### D5: "Picked: …" uses the label text

`pick_element` builds the message from `format_node_label(node).text()` instead of name-or-role. `format_node_label` becomes `pub(crate)` for that. This adds one `namespace()` call on the picked node, which the provider caches and which the reveal that follows needs anyway.

### D6: `namespace_cache` is removed

The field, `preload_namespace` and its call in `preload_row_caches` go. `preload_label` still triggers the provider's namespace lookup on the same worker, so the row preload costs no more and no less.

### D7: Testing posture

- Unit tests in the Inspector crate, one per spec scenario: label format (`tree_data.rs`), tree/result/header label equality, the `LayoutJob` sections and colours, the "Picked: …" text. The test-only `MockNode` (`tree_data.rs`, also used by `async_tasks.rs`) gains a constructor with namespace, role and name; `MockNode::new(id)` keeps its defaults.
- Acceptance (egui suites reading the Inspector's own accessibility tree, on the X11, compositor and Windows lanes): an application row's name starts with `app:` (the provider-independent anchor, since every provider puts applications in `app`, and the check that the dimmed row keeps its prefix in the accessible name); the "Picked: …" message equals `Picked: ` plus the picked element's tree label.

## Risks / Trade-offs

- [Users or scripts that read the old labels from the tree or clipboard] → The labels are display text, not an API; no suite depends on the exact old form. Mention the change in the commit body.
- [Wider tree rows for `item`, `app` and `native` nodes] → A few characters; the tree scrolls horizontally, and the dimmed prefix keeps the role easy to find.
- [Labels differ between platforms for the same role, e.g. list items on UIA] → Intended: the Inspector shows what the provider reports. The troubleshooting entry in `dev-docs/inspector.md` points to `*:Role` for locators meant for several platforms. The UIA/spec divergence is flagged above.
- [Weak text colour too faint in one theme] → `weak_text_color()` is egui's own colour for secondary text in both themes; check light and dark by hand once.
- [Merge overlap with the open change `inspector-xpath-history`] → It edits `inspector_vm.rs` in other places (submit paths, history state); whichever lands second rebases.

## Migration Plan

- Behavioral, display-only change in the `platynui-inspector` binary. No native (PyO3) rebuild, no settings or file-format change.
- Rollback: revert the change's commits.
- Pull request #13 is closed with a reference to this change once it lands.
