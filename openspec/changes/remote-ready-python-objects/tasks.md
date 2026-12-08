# Tasks

Test-first: group 1 writes the tests from the spec scenarios, and each of them fails before group 2 or 3 implements what it covers. Group 2 changes the native package, so `just build-native` runs before the Python and Robot work of group 3.

## 1. Tests first

- [ ] 1.1 In `packages/native/tests/test_value_semantics.py`, add the native tests of the spec, and verify that each fails on the current build:
  - `test_value_types_pickle_and_copy_as_values`, parametrized over `Point`, `Size`, `Rect`, `PatternName`, `RuntimeId` and `TechnologyId` and over each pickle protocol from 2 to the highest, and over `copy.copy` and `copy.deepcopy`: equal, same type, same hash;
  - `test_a_namespace_pickles_as_itself`, for each class attribute of `Namespace`;
  - `test_value_types_resolve_under_their_module`, which checks that `__module__` and `__qualname__` of each value type, `UiNode` and `EvaluatedAttribute` import back to the class;
  - `test_two_queries_of_one_element_are_equal_nodes`, with their hash and a set of both;
  - `test_nodes_of_different_elements_are_not_equal`;
  - `test_nodes_of_two_runtimes_are_not_equal`, with the fixture of `test_node_owner.py`;
  - `test_a_node_is_not_equal_to_other_objects`, for its runtime id and its name;
  - `test_a_node_copies_as_itself`, for `copy.copy` and `copy.deepcopy` of a dictionary that holds it;
  - `test_pickling_a_node_fails_naming_it`;
  - `test_an_attribute_pickles_with_its_owner_replaced`, with a pickler whose `persistent_id` writes each `UiNode` and whose `persistent_load` gives a stand-in: equal to `"OK"`, `str()` `OK`, `owner()` the stand-in;
  - `test_an_attribute_with_a_rect_value_pickles`, for `@Bounds`;
  - `test_an_attribute_fails_to_pickle_with_a_plain_pickler`.
- [ ] 1.2 In `packages/native/tests/test_iterators.py`, add `test_children_are_taken_and_dropped_in_another_thread` and `test_attributes_are_dropped_in_another_thread`. A worker thread makes the iterator; the main thread advances it, drops it and runs `gc.collect()`; `sys.unraisablehook` is replaced to catch an error raised while dropping. Also add `test_evaluate_iter_stays_bound_to_its_thread`, which checks that advancing it in another thread raises. Verify that the first two fail on the current build.
- [ ] 1.3 In `tests/PlatynUI/test_baremetal_root_reuse.py`, add `test_a_root_descriptor_copies_as_itself` and `test_a_root_descriptor_refuses_to_pickle`, for a selector root, a captured root and a selector root drilling into a captured one, with BareMetal against the mock. Verify that both fail before group 3.
- [ ] 1.4 Add the mock suite `tests/BareMetal/element_values.robot`, following the `robot-test-style` skill, with:
  - `Two Queries Of One Element Are Equal`;
  - `Different Elements Are Not Equal`;
  - `A Copied Dictionary Holds The Same Element`, with `Copy Dictionary` and `deepcopy=True`;
  - `A Root From A Copied Dictionary Restores The Root`.

  Verify with `just test-baremetal --suite ElementValues` that the first and the last two fail before groups 2 and 3.
- [ ] 1.5 In `tests/acceptance/egui/app_root_after_exit.robot`, add `Elements Stay Equal After Their Application Exits`: two queries of the same window before the egui app exits are equal after it. Verify that it fails on the current build in the egui lane (`just test-acceptance-x11 --suite AppRootAfterExit`). Real provider only: the mock keeps its nodes valid.

## 2. Native package

- [ ] 2.1 In `packages/native/src/core.rs`, add `__getnewargs__` to `Point`, `Size`, `Rect` and the `define_id!` macro, and `__reduce__` returning `(getattr, (Namespace, name))` to `Namespace`, whose `module` becomes `platynui_native` (design decision 1). Re-export `PatternName` from `packages/native/python/platynui_native/__init__.py`. The tests of 1.1 on value types pass after `just build-native`.
- [ ] 2.2 In `packages/native/src/runtime.rs`, give `PyNode` `__eq__`, `__hash__`, `__copy__` and `__deepcopy__` as design decisions 2 and 3 give them, returning `NotImplemented` for other objects. The node tests of 1.1 pass.
- [ ] 2.3 Make the `owner` of `PyEvaluatedAttribute`, its constructor's argument and `owner()` `Option<Py<PyAny>>`, and add `__reduce__` (design decision 4). Update `_native.pyi`: `owner()` documents that a remote library may put its own object there. The attribute tests of 1.1 pass.
- [ ] 2.4 Remove `unsendable` from `PyNodeChildrenIterator` and `PyNodeAttributesIterator`, with their inner iterators in a `std::sync::Mutex` (design decision 5). The tests of 1.2 pass.
- [ ] 2.5 Run `just build-native`, `just test-crate platynui_native` and `just test-python`, and verify that they pass.

## 3. BareMetal

- [ ] 3.1 In `src/PlatynUI/BareMetal/__init__.py`, give `UiNodeDescriptor` `__copy__` and `__deepcopy__` that return the descriptor, and `__reduce_ex__` that raises `TypeError: cannot pickle 'UiNodeDescriptor' object` (design decision 3). The tests of 1.3 and 1.4 pass.
- [ ] 3.2 In BareMetal's documentation of `What a query gives you`, say that two elements for the same element are equal, so `Should Be Equal` works on them, and that an element in a copied dictionary is the same element. Follow the `keyword-docstring-style` conventions of the BareMetal docs.

## 4. Docs

- [ ] 4.1 In `dev-docs/python-bindings.md`, add a section on how the native types behave as Python values: value types pickle and copy, `UiNode` and `UiNodeDescriptor` are handles that copy as themselves and refuse to pickle, `EvaluatedAttribute` pickles with its owner left to the pickler, node equality is runtime and runtime id, and which iterators are bound to their thread. Review the code against it.

## 5. Verification

- [ ] 5.1 Run `just check`, `just test`, `just test-python` and `just test-baremetal`, and verify that they pass.
- [ ] 5.2 Run the egui acceptance lane with `just test-acceptance-x11 --suite AppRootAfterExit`, and verify that `Elements Stay Equal After Their Application Exits` passes against the real provider.

## Workflow follow-up

- With `add-remote-object-references` of robotframework-jsonrpcremote, check BareMetal behind the server: `Get Pointer Position` and `${attr.value}` of `@Bounds` arrive as values, `Set Root` works without pickles, and two queries of one element are equal remotely.
- Archive the change after review.
