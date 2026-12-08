# Proposal

## Why

PlatynUI's BareMetal library is meant to run behind the remote library `robotframework-jsonrpcremote`, in another process, machine or container than the suite. There, every value that a keyword returns has to cross a process boundary, and the remote library decides per object whether it travels as a copy or stays on the server behind a reference (planned there as `add-remote-object-references` and `add-remote-object-access`). A prototype of that design against BareMetal with its mock showed what PlatynUI's own Python objects need for it:

- **No native type can be copied.** `copy.copy`, `copy.deepcopy` and `pickle` fail for `Point`, `Size`, `Rect`, `Namespace`, `PatternName`, `RuntimeId` and `TechnologyId` with `cannot pickle 'platynui_native.Point' object`, and for `UiNode` and `EvaluatedAttribute`. Remotely, a pointer position or the bounds of an element can then travel only as a reference, so `${pos.x}` costs a request each time; locally, `Copy Dictionary    deepcopy=True` fails on a dictionary that holds a node.
- **Two nodes for the same element are not equal.** `UiNode` compares by identity, and BareMetal makes a new `UiNode` for every query, so `Should Be Equal` fails for two queries of the same button, locally and remotely.
- **Two iterators work only in the thread that made them.** `NodeChildrenIterator` and `NodeAttributesIterator` are PyO3 classes marked `unsendable`: used in another thread they panic, and dropped in another thread they raise `RuntimeError` and leak. The remote library's server uses objects in its runner thread, but Python's cyclic garbage collector can drop them in any thread. In the prototype it did, with exactly that error.
- **A root that BareMetal returns would travel as a copy, or not at all.** `Set Root` returns the previous root as a `UiNodeDescriptor`, a plain Python object that pickle can copy. The remote library would therefore send a copy when pickles are agreed, cache of its last element included, and fail every `Set Root` when they are not, because its return value could not travel. Yet a root is a handle to this library instance's state, which `Set Root    ${old}` gives back unchanged.

## What Changes

- **Value types pickle and copy:** `Point`, `Size`, `Rect`, `Namespace`, `PatternName`, `RuntimeId` and `TechnologyId` support `pickle` and `copy`, as the values they are. A copy is equal to the original.
- **Value types have a JSON form:** `Point`, `Size`, `Rect`, `Namespace`, `PatternName`, `RuntimeId` and `TechnologyId` define `__json_form__` and `__from_json_form__`, the form protocol that robotframework-jsonrpcremote plans as `add-class-defined-forms`. A remote library can then send them as values also without pickles: a `Point` as `{"x": 1.0, "y": 2.0}`, a `Namespace` as `"control"`. `EvaluatedAttribute` gives its namespace, name, value and owner as its form, the owner left to the library, which keeps the node on its side.
- **`EvaluatedAttribute` pickles as a value:** its namespace, name and value travel as values, and its owner, a `UiNode`, travels as whatever the pickler makes of a node: the remote library turns it into a reference. On the other side, the attribute compares and prints as its value, and `owner()` gives what the owner became there.
- **`UiNode` equality is element identity:** two nodes are equal when the same runtime produced them and they have the same runtime id; their hash follows. A node whose runtime id is empty is equal only to itself. Sets and dict keys of nodes hold one entry per element.
- **`UiNode` copies are the node itself:** `copy.copy` and `copy.deepcopy` give the same node, since a node is a handle to one element, not a value. `UiNode` still does not pickle; a remote library keeps it behind a reference.
- **Iterators usable from any thread:** `NodeChildrenIterator` and `NodeAttributesIterator` no longer are `unsendable`. `EvaluationIterator`, the lazy iterator of `Runtime.evaluate_iter`, stays `unsendable`, because the XPath engine behind it is not thread-safe; BareMetal does not use it.
- **BareMetal's element references are handles:** a `UiNodeDescriptor` copies as itself and refuses to pickle, as a `UiNode` does. A remote library therefore always keeps it on the server behind a reference, whether pickles are agreed or not, and `Set Root    ${old}` gets back the very object.
- **Tests:** pytest tests of the native types in `packages/native/tests` and of `UiNodeDescriptor` in `tests/PlatynUI`, Robot tests against the mock in `tests/BareMetal` for equality of elements and for copying a dictionary that holds one, and an acceptance test for the equality of elements that are no longer valid.
- **Docs:** `dev-docs/python-bindings.md` states how the native types behave as Python values; BareMetal's documentation of `What a query gives you` says that two elements of the same element are equal.

## Capabilities

### New Capabilities

- `python-object-semantics`: how PlatynUI's Python objects behave as Python values: equality, hashing, copying and pickling of the native types and of BareMetal's element references, and from which threads they can be used.

### Modified Capabilities

_None._

## Impact

- **Rust:** `packages/native/src/core.rs` (`__getnewargs__` and the JSON form for the value types, the module each of them declares), `packages/native/src/runtime.rs` (`UiNode.__eq__`, `__hash__`, `__copy__` and `__deepcopy__`; `EvaluatedAttribute.__reduce__`, its JSON form, and an owner that may be any object; the two iterators without `unsendable`, their inner iterators behind a `Mutex`), and the type stubs of `platynui_native`.
- **Python:** `src/PlatynUI/BareMetal/__init__.py` (`UiNodeDescriptor.__copy__`, `__deepcopy__` and `__reduce_ex__`) and the keyword documentation of BareMetal.
- **Tests:** `packages/native/tests`, `tests/PlatynUI`, `tests/BareMetal` and `tests/acceptance`.
- **Native rebuild:** yes; `just build-native` before the Python and Robot tests.
- **Platforms and providers:** the bindings only, so every platform alike. Equality relies on the providers' runtime ids being unique per element. UIA guarantees that, deriving an id where UI Automation reports none (spec `uia-runtime-id`); for the other providers the design says what is verified and what is assumed.
- **Behavior:** `UiNode` equality and hashing now follow the element. Everything else is additive.
