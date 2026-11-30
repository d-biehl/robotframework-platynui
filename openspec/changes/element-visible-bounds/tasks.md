# Tasks

## 1. Visible area in `platynui-core`

- [ ] 1.1 Port #11's `Evaluation` (`crates/core/src/ui/evaluation.rs`) with its tests and export it from `platynui_core::ui`. Verify: `just test-crate platynui-core` passes.
- [ ] 1.2 Add unit tests for the visible area and `VisibleBounds`, one per scenario of the requirements "An element reports the part of it that can be seen", "A hidden ancestor leaves nothing visible", "An ancestor without bounds does not narrow the visible area" and "A popup is judged against the desktop" (popup rule applied to every ancestor of the walk, not only to the node itself). Verify: they fail for the expected reason.
- [ ] 1.3 Implement the visible-area function (design D1, D2) on #11's `VisibleArea`, add the attribute name `VISIBLE_BOUNDS` to `attribute_names::element`, rewrite the doc comment of `IS_IN_VIEW` to the new meaning, and list `VisibleBounds` as optional in the Element contract expectations. Verify: the tests of 1.2 pass.
- [ ] 1.4 Add unit tests for the derived values ("IsInView means that something of the element can be seen", "The default activation point lies in the visible part", provider-independent part), then implement the shared helpers for `IsInView` and the fallback `ActivationPoint` (design D3). Verify: the tests pass.
- [ ] 1.5 Add unit tests for the per-query memo (values shared inside one `Evaluation`, read anew in the next and outside any, a freed ancestor never matched by address), then implement the memo (design D4). Verify: the tests pass and `cargo clippy -p platynui-core --all-targets` is clean.
- [ ] 1.6 Update `dev-docs/architecture.md` §6: the Element pattern gains `VisibleBounds` and the meaning of `IsInView`; the `ActivationTarget` fallback reads "native point, else the centre of the visible part" (line 493). Verify: the wording matches the spec requirements.

## 2. Runtime

- [ ] 2.1 Port #11's runtime test (attribute values are read inside their own query, for `evaluate` and for `EvaluationStream`) and add a test that `Runtime::element_at_point` runs as one query. Verify: they fail before 2.2.
- [ ] 2.2 Run every `XPath` evaluation and every hit-test as one `Evaluation` (`crates/runtime/src/xpath.rs`, `crates/runtime/src/runtime/input.rs`), and give the desktop node `VisibleBounds` equal to its bounds. Verify: the tests of 2.1 pass and `just test-crate platynui-runtime` passes, including the rectangle alias test for `VisibleBounds.Width`.

## 3. Mock provider

- [ ] 3.1 Extend `crates/provider-mock/assets/mock_tree.xml` with a scroll container holding a fully visible, a partly clipped and a scrolled-out child, plus a hidden container with a child, and add provider tests for their `VisibleBounds` and `IsInView`, and for the hit-test returning the partly visible child. Verify: they fail before 3.2.
- [ ] 3.2 Compute `VisibleBounds` and `IsInView` in the mock through the core function; keep declared `ActivationPoint` values as the mock's native points. Verify: the tests of 3.1 pass and `just test-crate platynui-provider-mock` passes.

## 4. Robot Framework libraries (mock lane first)

- [ ] 4.1 Write the mock suite `tests/BareMetal/pointer_visible_part.robot` (follow the `robot-test-style` skill), one test per scenario of "The default target point lies in the visible part", "A target point outside the visible part fails the action" and "Every pointer action aimed at an element is checked" that the mock can express: default point, visible centre without `ActivationPoint`, offset inside, offset in the clipped part (pointer stays), scrolled-out element, left and right edge, element without `VisibleBounds`, absolute coordinates, `Pointer Press`. Verify: `just test-baremetal --suite PointerVisiblePart tests/BareMetal` (the recipe builds the mock native module itself) runs and the tests for the new behavior fail for the expected reason.
- [ ] 4.2 Implement the BareMetal point resolution and check (design D5) in `src/PlatynUI/BareMetal/__init__.py`. Verify: the suite of 4.1 passes and `just test-baremetal` passes as a whole.
- [ ] 4.3 Add pytest tests for the high-level `MouseProxy`: default position uses the visible centre without `ActivationPoint`, an anchor or offset outside `VisibleBounds` raises before the pointer moves. Then implement it in `src/PlatynUI/core/devices.py` / `adapter_devices.py` and read `VisibleBounds` in the `Element` pattern adapter. Verify: `just test-python` passes.
- [ ] 4.4 Document in the BareMetal library documentation what `@IsInView` and `@VisibleBounds` mean (the same on every platform) and that pointer keywords aimed at an element fail on a point outside its visible part, with absolute coordinates as the explicit way around it (follow the keyword docstring style). Verify: `just check` passes and the libdoc renders the new paragraphs.

## 5. AT-SPI provider and the Qt fixture

- [ ] 5.1 Port #11's `--in-view` mode of `apps/test-app-qt/main.py` (scrolling tab bar, combo box) onto the current fixture and its README, and write the acceptance suite `tests/acceptance/qt/in_view.robot` without a platform tag (follow the `robot-test-style` skill): last tab scrolled out is not in view; scrolling right makes it in view; a tab cut by the edge is in view and `Pointer Click` on it makes it current; open combo and menu entries are in view, closed ones not. Verify: it fails on X11 before 5.2 for the expected reason.
- [ ] 5.2 Implement `VisibleBounds`, the derived `IsInView` and the `ActivationPoint` fallback in `platynui-provider-atspi`; keep the hit-test gate (design D6) and update its doc comment. Verify: `just test-crate platynui-provider-atspi` passes and the suite of 5.1 passes on X11 and in the compositor.
- [ ] 5.3 Update `dev-docs/platform-linux.md` (Component-gated attributes, how `IsInView` and `VisibleBounds` come about) and the AT-SPI rows of `dev-docs/architecture.md` §10. Verify: the rows name the core computation, not the state set.

## 6. Windows UIA provider

- [ ] 6.1 Implement `VisibleBounds`, the derived `IsInView` (replacing `!IsOffscreen`) and the fallback of `ActivationPoint` to the centre of `VisibleBounds` when `GetClickablePoint` fails. Verify: `just check-windows` is clean.
- [ ] 6.2 Update the UIA rows of `dev-docs/architecture.md` §10 and `dev-docs/platform-windows.md`. Verify: the rows match the implementation.

## 7. Java providers

- [ ] 7.1 Add a test to the Swing acceptance suites: a row of the fixture's scrolling table that lies below the viewport reports `IsInView = false` and an empty or absent `VisibleBounds`, through the Java agent and through the Access Bridge. Verify: it fails for the bridge before 7.2.
- [ ] 7.2 Implement `VisibleBounds`, the derived `IsInView` and the `ActivationPoint` fallback in `platynui-provider-java-jab` and in the agent backend of `platynui-provider-java`; the agent's clipped table cells keep their values. Verify: `just test-crate platynui-provider-java-jab` and `just test-crate platynui-provider-java` pass.
- [ ] 7.3 Update the Java rows of `dev-docs/architecture.md` §10 and the off-view note in `dev-docs/platform-windows.md`. Verify: the note explains how the agent's clipped `Bounds` and `VisibleBounds` relate.

## 8. Verification

- [ ] 8.1 Run `just check`, `just test`, `just test-python`, `just test-baremetal` and `openspec validate element-visible-bounds --strict`. Verify: all clean.
- [ ] 8.2 Run the Qt and egui acceptance suites on the X11 and compositor lanes (`just headless=true test-acceptance-x11 --suite '*.Qt.*'`, the same for `test-acceptance-compositor`, plus the egui hit-test and Inspector picker suites). Verify: all pass.
- [ ] 8.3 On the Windows VM, run the Qt `in_view` suite, the Swing suites and the egui hit-test suite, and compare `ActivationPoint` with `VisibleBounds` for a partly visible element (design Risks: native clickable point outside the computed visible part). Verify: suites pass; the comparison is noted in the commit body.

## Workflow follow-up

- Commits that take over code from pull request #11 carry a `Co-authored-by:` trailer for its author (febb0e); take the address from that pull request's commits.
- Close pull request #11 with a friendly comment and a reference to the commits that land this change.
- Archive the change after review.
