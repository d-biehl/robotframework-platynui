# Proposal

## Why

PlatynUI XPath puts element roles in namespaces. `control` is the default element namespace and is never written; roles in `item`, `app` or `native` only match with their prefix (`//item:ListItem`). The Inspector labels nodes with the bare role in the tree and the XPath result list (`ListItem "Item 1"`), so a locator written from what the user sees (`//ListItem[@Name="Item 1"]`) finds nothing, and the Inspector gives no hint why. The attributes panel already avoids this for attribute names. The "Picked: …" status message also names an element differently from the tree.

The rule this change establishes for node labels: the role is shown the way a locator writes it (prefixed outside `control`, never with `control:`), and a node is named the same way everywhere. This change replaces pull request #13, which introduced the qualified node labels and serves as the template for this change.

## What Changes

- Node labels show the role the way an XPath name test writes it: `item:ListItem "Item 1"`, `app:Application "MyApp"`, and, for the default `control` namespace, unprefixed `Button "OK"`. An empty name leaves the qualified role alone. The quoted name stays display text with control characters made visible, as today.
- The tree, the XPath result list (node results), the attributes panel header and the result list's copy actions all use this one label.
- Where a node label is drawn (tree row, node result, attributes panel header), the namespace prefix is drawn in a weaker text colour than the rest, so the role stays what the eye finds first. The text itself (what is copied and what the Inspector exposes to accessibility) is unchanged.
- The "Picked: …" message names the picked element with the same label as its tree row (`Picked: item:ListItem "Item 1"`).
- The attributes table stays as it is: attribute names, the group headers of the grouped view (`control`, `app`, `item`, `native`) and the filter are unchanged.
- The unused `UiNodeData.namespace_cache` and its preload are removed.
- `dev-docs/inspector.md` describes the label format and the "Picked: …" message, and gains a troubleshooting entry: an element visible in the Inspector that a locator does not find usually lacks its namespace prefix; a locator meant for several platforms can use `*:Role`.
- Behavior change (not BREAKING): users see different labels and status messages. No API, setting or XPath change.

## Capabilities

### New Capabilities

- `inspector-node-labels`: how the Inspector labels a node wherever it names one: the XPath-qualified role, the quoted name with control characters made visible, the same label in the tree, the result list and the attributes panel header, and the dimmed namespace prefix.

### Modified Capabilities

- `inspector-status-bar`: the requirement "Picker events appear as transient messages" now names the picked element with its tree label instead of "at minimum its accessible name".

## Impact

- **Layer:** Rust only, within `apps/inspector`:
  - `src/model/tree_data.rs`: the label (role qualification, a label value that knows where its prefix ends), the result-list label, removal of `namespace_cache`;
  - `src/view/tree_view.rs`, `src/view/results_panel.rs`, `src/view/attributes.rs` (header only): drawing the dimmed prefix;
  - `src/viewmodel/tree_vm.rs`, `src/viewmodel/inspector_vm.rs`, `src/viewmodel/async_tasks.rs`: carrying the label to the views, the "Picked: …" message.
- **No native rebuild:** the Inspector is a standalone binary, not part of the `platynui_native` PyO3 module. No Python or Robot Framework surface changes.
- **Platforms/providers:** all. The label reads `UiNode::namespace()`, which every provider implements and caches. Which namespace a role lands in is the provider's decision and differs between providers for some roles; the Inspector shows what the current provider reports and does not change it.
- **Tests:**
  - unit tests in the Inspector crate for the label, the dimmed rendering and the "Picked: …" message; the test-only `MockNode` gains a constructor with a settable namespace, role and name;
  - the egui acceptance suites that read the Inspector's own accessibility tree check the prefixed label and the "Picked: …" message against real providers (X11, compositor and Windows lanes).
- **Docs:** `dev-docs/inspector.md`.
- **Related work:** pull request #13 is superseded by this change. The open change `inspector-xpath-history` also edits `inspector_vm.rs`, in other places.
