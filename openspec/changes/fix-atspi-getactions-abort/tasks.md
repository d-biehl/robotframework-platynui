# Tasks

## 1. Regression test first (RHEL 8 lane, today's build)

- [ ] 1.1 Add `Listing Every Attribute Leaves The App Running` to `tests/acceptance/gtk2/catalog.robot`, following the `robot-test-style` skill (spec scenarios *Listing every attribute leaves an ATK application running* and *Every catalog control survives listing its attributes*). For each name in `@{CATALOG_IDLE}`, query `.//*[@Name="${name}"]/@*` with `BM.Query` and read every returned `${attr.value}` (design Decision 4). Then check `Is Process Running` on the suite's fixture handle and `BM.Wait Until Exists    .//*[@Name="button-basic"]`. Name no `native:` attribute. Place it last in the suite, so that on today's build its abort takes down no other test. Verify with `uv run --no-sync robotcode analyze code tests/acceptance/gtk2`, which reports no errors.
- [ ] 1.2 Add `Reading Visibility Leaves The App Log Clean` to the same suite, following the `robot-test-style` skill (spec `atspi-element-geometry`, *Reading visibility leaves no assertion in an ATK application*; design Decision 4):
  - read `IsInView` and `VisibleBounds` of `button-basic` with `BM.Get Attribute Value`;
  - read the fixture's log, `${OUTPUT_DIR}/gtk2-org.platynui.test.gtk2.log`, which the launcher writes;
  - fail when it contains `ATK_IS_COMPONENT`.

  Place it before the listing test from 1.1, so that test's abort on today's build cannot hide it. Verify with `uv run --no-sync robotcode analyze code tests/acceptance/gtk2`, which reports no errors.
- [ ] 1.3 Prove that both tests catch their defect. With the current provider (no rebuild needed if `dist/` holds the current `manylinux_2_28` wheels, else run `just build-linux-wheels-manylinux_2_28` and `just build-platynui-wheel`), run `just headless=true test-acceptance-rhel8 --suite '*.Gtk2.Catalog'`. Confirm with `robotcode results` and the fixture log that:
  - the listing test fails because the fixture is gone, and `results/gtk2-org.platynui.test.gtk2.log` shows libdbus's `a(sss)` signature message;
  - the visibility test fails on the `ATK_IS_COMPONENT` line.

  If either passes, it does not reach its defect: fix it before going on.

## 2. Read loop and Component check, with unit tests (`crates/provider-atspi`)

- [ ] 2.1 Write the unit tests in `node.rs`'s test module first, against a pure read-loop function fed by scripted reads that count their calls (design Decision 2). One test per isolation scenario of the spec:
  - the four strings as reported (`click`, ` Click `, `""`, `<Alt>c`);
  - index order;
  - an empty list for count 0, and for count -1, with no per-action read;
  - an error reply on one description drops only that key;
  - an unreadable count leaves the value missing, with no per-action read;
  - a timeout after the first read leaves the value missing, with no further call.

  Rewrite `action_names_are_taken_as_reported` onto the new function, keeping its cases (` click `, `""`, a failed read gives no `Name`). Add a test that `native_property_names` lists no `Action.*` entries for an interface set without Action. Give the function a stub that returns no value, so the tests compile. Verify with `just test-crate platynui-provider-atspi` that the new read-loop tests fail on the stub and the `native_property_names` test passes.
- [ ] 2.2 Implement the read loop and switch `LazyNativeAttr::fetch_action` to it (design Decisions 1 to 3):
  - the count from `n_actions()`, then per index `get_name`, `get_localized_name`, `get_description` and `get_key_binding`, each through `block_on_timeout_call` under its own call name (`Action.GetName`, …);
  - `None` from `block_on_timeout_call` is a timeout, `Some(Err)` an error reply;
  - remove the `get_actions()` call and the `AtspiAction` input of `actions_value`;
  - a doc comment on the function names the at-spi2-atk defect and the upstream fix (dc0dc331, at-spi2-core 2.46) as the reason.

  Verify that `just test-crate platynui-provider-atspi` passes, that `grep -rn 'get_actions\|GetActions' crates/provider-atspi/src` finds only that comment, and that `just check` is clean.
- [ ] 2.3 Write the unit tests for the Component check first, against a pure decision function of the interface set that returns true for now (design Decision 6; spec `atspi-element-geometry` scenarios *An element without Component makes no extents call* and *An element whose interfaces cannot be read makes no extents call*):
  - Accessible and Application only: no extents read;
  - an unread interface set (`None`): no extents read;
  - an interface set with Component: extents read.

  Verify with `just test-crate platynui-provider-atspi` that the first two fail on the stub.
- [ ] 2.4 Implement the check:
  - the decision function, with `AtspiNode::supports_component` built on it;
  - a `supports_component` argument for `LazyNodeData::new`, passed at its three construction sites (`is_listed_popup_under_application`, `extent_sources`, `AttrsIter::new`) from the node's cached interface set;
  - `extents_in` returns `None` without building a proxy when it is false.

  Verify that `just test-crate platynui-provider-atspi` passes, that every `component_proxy` call now sits behind a Component check (`grep -n 'component_proxy(' crates/provider-atspi/src/node.rs`), and that `just check` is clean.

## 3. Fix on the affected bridge (RHEL 8 lane) and docs

- [ ] 3.1 Rebuild the lane's wheels (`just build-linux-wheels-manylinux_2_28`, `just build-platynui-wheel`) and run `just headless=true test-acceptance-rhel8`. Verify with `robotcode results` that every GTK 2 suite passes, both new tests included. Check that neither fixture log (`gtk2-org.platynui.test.gtk2.log`, `gtk2-org.platynui.test.gtk2.modal.log`) has a libdbus signature message or an `ATK_IS_COMPONENT` line.
- [ ] 3.2 Check the CLI path that used to kill the fixture. In `just shell-rhel8`, start `"$PLATYNUI_TEST_APP_GTK2_BIN" &` and run `platynui-cli query '//*[@Name="button-basic"]'`, which lists every attribute. Verify that the output contains `native:Action.Actions` with an action named `click`, and that the fixture is still running afterwards (`kill -0`).
- [ ] 3.3 Update `apps/test-app-gtk2/README.md`. Drop the *Listing all attributes crashes the app* fact, and drop the caveat on the shell example (`# not query/snapshot: …`), or replace it with the query from 3.2. Mention the new catalog test in the *Acceptance lane* list. Verify that `grep -n 'GetActions\|crashes' apps/test-app-gtk2/README.md` finds nothing stale.
- [ ] 3.4 In `dev-docs/platform-linux.md` §2, extend **Native Attributes** with one short paragraph:
  - `native:Action.Actions` is read action by action, never with `GetActions`;
  - why: at-spi2-atk from 2012 to 2.38 aborts the application on `GetActions`, fixed in at-spi2-core 2.46; affected are RHEL 8, RHEL 9 and Ubuntu 22.04;
  - Qt's bridge has no `GetLocalizedName`, so Qt elements list no `LocalizedName`;
  - a pointer to the `atspi-interface-attributes` spec.

  Extend **Component-gated Attributes** by one sentence: the provider never asks an element without Component for its extents, not even to place its descendants or to decide whether it is a window. An application node of an ATK toolkit is such an element. Verify that the paragraphs name no version list beyond the ones the proposal verified.

## 4. Parity on a fixed stack

- [ ] 4.1 Run the parity check from design Decision 5 on this host (at-spi2-core 2.62). A scratchpad script (not committed):
  - starts the GTK 3, GTK 4, Qt and egui fixtures (`just run-test-app-gtk3`, `run-test-app-gtk4`, the Qt fixture, the egui binary) in the desktop session or a lane session;
  - for every element that offers actions, compares `native:Action.Actions` read through `platynui_native` with a direct `GetActions` D-Bus call on the same element.

  Verify that `LocalizedName`, `Description` and `KeyBinding` match for every action of GTK 3, GTK 4 and egui (spec *The per-action reads match GetActions on a fixed bridge*). For Qt, verify that every action carries `Name`, `Description` and `KeyBinding` and no `LocalizedName` (spec *A bridge without GetLocalizedName gives no localized name*). Record the per-toolkit result in a note under this task.

  The toolkit-level run before the change (D-Bus only, no PlatynUI, 2026-12-08) found:
  - **GTK 3** (at-spi2-core 2.62), **GTK 4** and **egui**: 32, 227 and 90 actions, every per-index answer equal to `GetActions`;
  - **Qt 6.11.2:** 25 actions, `GetLocalizedName` failing with `No such object path` on all of them, the other three methods answering;
  - **Qt test setup:** the Qt process registers twice on the accessibility bus, once as `python` without children and once under its app id with its windows. A script that picks the application by PID must take the one with children.

## 5. Integration checks

- [ ] 5.1 Run `just check`, `just test` and `just test-python`. Verify that all pass.
- [ ] 5.2 Run the full X11 and compositor lanes, `just test-acceptance-x11 -X` and `just test-acceptance-compositor -X`, because the extents check applies to every AT-SPI toolkit (spec `atspi-element-geometry`, *Elements with Component keep their bounds*; design Risks). Verify with `robotcode results` that both pass. On a failure, compare against the same suite on the unchanged tree before blaming the change: the compositor lane's Inspector-picker suites are known to flake.
- [ ] 5.3 Run `openspec validate fix-atspi-getactions-abort --strict`. Verify that it passes.

## Workflow follow-up

- Archive `add-glibc228-linux-wheels` before this change. This change's regression test lives on its RHEL 8 lane, and the GTK 2 fixture README it edits comes from there.
- Archive this change after review. The new `atspi-interface-attributes` spec then joins `openspec/specs/`, and `atspi-element-geometry` gains the Component requirement.
