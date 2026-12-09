# Design

## Context

See proposal.md for the motivation and the spec for the requirements; this document only explains how.

The native types live in `packages/native/src/core.rs` and `packages/native/src/runtime.rs` (PyO3 0.29, `Cargo.lock:4106`). Verified against the code:

- **Value types.** `Point` (`core.rs:16`, `#[new]` at `:24`), `Size` (`:127`, `:135`) and `Rect` (`:248`, `:256`) have constructors and `__eq__`/`__hash__`. `PatternName`, `RuntimeId` and `TechnologyId` come from the macro `define_id!` (`core.rs:414`, constructor at `:433`, uses at `:461-463`), with `__eq__`/`__hash__`. `Namespace` (`core.rs:471`) has no constructor, only the class attributes `Control`, `Item`, `App` and `Native`. None of them pickles today: `pickle.dumps(Point(1, 2))` fails with `TypeError: cannot pickle 'platynui_native.Point' object`.
- **Modules.** Pickle finds a class by its `__module__` and `__qualname__`. In the installed package, `Point`, `Size`, `Rect`, `RuntimeId`, `TechnologyId`, `UiNode` and `EvaluatedAttribute` resolve under `platynui_native`. `PatternName` declares `platynui_native` but lives only in `platynui_native._native`: `dev-docs/python-bindings.md` (Architecture) keeps it out of `platynui_native` on purpose, so that Python code uses the `str` alias `PlatynUI.core.types.PatternName`. `Namespace` declares `platynui_native.core` (`core.rs:471`), a module that does not exist.
- **`UiNode`** (`runtime.rs:33`) holds `inner: Arc<dyn UiNode>` and `owner: u64`, the instance id of its runtime. It defines no `__eq__` or `__hash__`, so it compares and hashes by identity, and it does not pickle or copy. The trait `UiNode` is `Send + Sync` (`crates/core/src/ui/node.rs:9`).
- **`EvaluatedAttribute`** (`runtime.rs:632`) holds `namespace`, `name`, `value: Py<PyAny>` and `owner: Option<Py<PyNode>>`. Its constructor takes the owner as `Option<Py<PyNode>>` (`:644`), and `owner()` returns it (`:663`). It compares, hashes and prints as its value (`packages/native/tests/test_value_semantics.py`).
- **Iterators.** `NodeChildrenIterator` (`runtime.rs:282`) and `NodeAttributesIterator` (`:314`) hold `Option<Box<dyn Iterator<…> + Send + 'static>>`, so they are `Send` but not `Sync`, and are marked `unsendable`. `EvaluationIterator` (`:347`) holds the `EvaluationStream` of `crates/runtime/src/xpath.rs:233`, whose inner iterator is not `Send`: the XPath engine in `crates/xpath/src/engine` uses `Rc` and `RefCell`. Used in another thread, an `unsendable` object panics; dropped in another thread, it raises `RuntimeError` and leaks (checked with `NodeChildrenIterator`).
- **Runtime ids.** XPath compares elements by runtime id and, within one snapshot, by order key (`crates/runtime/src/xpath.rs:539`). The providers form runtime ids from what identifies an element:
  - UIA from the reported runtime id, or derived from the parent when none is reported, so that no two nodes share one (spec `uia-runtime-id`). The desktop view and the application view give the same element different ids, `uia://desktop/<hex>` and `uia://app/<pid>/<hex>`.
  - AT-SPI from bus name and object path (`crates/provider-atspi/src/node.rs:888`).
  - The Java agent from pid and object id (`crates/provider-java/src/agent/node.rs:67-68`).
  - JAB from VM, window and index path (`crates/provider-java-jab/src/node.rs:57`, `:417`).
  - The mock from its tree (`crates/provider-mock/src/tree.rs:515`).
  - The macOS provider forms none yet.
- **BareMetal.** `UiNodeDescriptor` (`src/PlatynUI/BareMetal/__init__.py:310`) is a plain Python class. `Set Root` returns the previous root as one, and `Set Root` restores a root binding by identity (`:1779-1780`). No PlatynUI code relies on `UiNode` comparing by identity, and BareMetal does not call `evaluate_iter`.

Assumed, not verified: that PyO3 0.29 requires a `#[pyclass]` without `unsendable` to be `Sync`. The build tells; the `Mutex` of decision 5 is right either way.

## Goals / Non-Goals

**Goals:**

- Values copy as values, handles stay handles: a value type pickles and copies, a node or an element reference copies as itself and refuses to pickle, so that a remote library keeps it behind a reference.
- Two nodes for one element are equal, as two runtime ids for one element are in XPath.
- What a remote library's server touches in its runner thread can also be dropped by the garbage collector in another thread.

**Non-Goals:**

- Making `EvaluationIterator` thread-safe; that needs an XPath engine without `Rc`.
- Equal nodes across the desktop view and the application view of UIA, whose ids differ by design.
- Pickling `UiNode` by its runtime id: a runtime id names an element only within its runtime, and another process has none.

## Decisions

### 1. Value types pickle through `__getnewargs__`, and declare the module they live in

`Point`, `Size`, `Rect`, `PatternName`, `RuntimeId` and `TechnologyId` get `__getnewargs__`, which returns the arguments of their constructor. With protocol 2 and later, pickle and `copy` then rebuild them through `copyreg.__newobj__` and the PyO3 constructor; nothing else is needed. `Namespace` has no constructor, so it gets `__reduce__`, which returns `(getattr, (Namespace, name))` for its class attribute, such as `Control`.

So that pickle can find the classes, each declares the module it can be imported from: `Namespace` declares `platynui_native`, and `PatternName` declares `platynui_native._native`, where it lives. `define_id!` takes the module as an argument for that. `PatternName` stays out of `platynui_native`, as the bindings doc decides. That also gives a remote library the right name for its type names.

Alternative: re-export `PatternName` from `platynui_native`. Rejected during implementation, because it would undo the bindings doc's decision to keep the wrapper internal.

Alternative: `__reduce__` for all. Equivalent, but `__getnewargs__` keeps the class reference and the state out of the code. Rejected for the types with a constructor.

### 2. `UiNode` equality is runtime and runtime id

`__eq__` compares `owner` and `inner.runtime_id()`. A different runtime is never equal, as BareMetal's `ForeignNodeError` already treats it. An empty runtime id is equal only by `Arc::ptr_eq` of `inner`. `__hash__` hashes `(owner, runtime_id)`, or the address of `inner` for an empty id. Comparing with anything that is no `UiNode` returns `NotImplemented`. Neither asks the provider, so equality is cheap and does not change when an element goes away.

This is XPath's notion of the same element without the order key, which only a snapshot has. Within one runtime, a runtime id names one element across snapshots (spec `uia-runtime-id`, "A derived runtime id is the same on every path").

Alternative: compare by `Arc::ptr_eq` alone. Two queries of the same element give different `Arc`s, so nothing would change for suites. Rejected.

### 3. Handles copy as themselves and refuse to pickle

`UiNode` gets `__copy__` and `__deepcopy__`, which return the node itself. It keeps refusing to pickle, with the `TypeError` that names it; a remote library's cheap check of `__reduce_ex__` then sees a handle.

`UiNodeDescriptor` gets the same three:

- `__copy__` and `__deepcopy__` return the descriptor itself;
- `__reduce_ex__` raises `TypeError: cannot pickle 'UiNodeDescriptor' object`.

A descriptor is a handle to this library instance's state: `Set Root` restores a root binding by identity, and a binding caches the element of its root. As a copy, a remote library would send it by value when pickles are agreed, cache included, and fail every `Set Root` without pickles, because its return value could not travel. As a handle, it always stays on the server behind a reference.

Alternative: pickle descriptors by value and leave the cache out in `__getstate__`. Selector roots could then cross sessions of a remote library, but only with pickles, and `Set Root` would still fail without them. Rejected.

### 4. `EvaluatedAttribute` pickles as a value and keeps its owner as any object

The field `owner` and the constructor's argument become `Option<Py<PyAny>>`; `owner()` returns what was given. `__reduce__` returns `(EvaluatedAttribute, (namespace, name, value, owner))`.

- A plain pickler fails on the owner, a `UiNode`, with its `TypeError`.
- A remote library's pickler writes the owner as a persistent ID and the rest as values, `Rect` included after decision 1.
- On the other side, the attribute is rebuilt with whatever stands for the owner there.

The type stubs keep `owner() -> UiNode | None` and document that a remote library may put its own object there.

Alternative: leave it a handle. A remote suite would then need a request for every comparison and `str()` of an attribute. Rejected, since it is a value with one handle inside.

### 5. The node iterators drop `unsendable`, behind a `Mutex`

`NodeChildrenIterator` and `NodeAttributesIterator` lose `unsendable`. Their inner iterator moves into a `std::sync::Mutex`, which makes the class `Sync` as well as `Send`. `__next__` locks it for one step. `EvaluationIterator` keeps `unsendable` (see Context).

Alternative: collect the children eagerly into a `Vec`. That would remove the laziness of `children()` for wide trees. Rejected.

### 6. The value types give a JSON form, through jsonrpcremote's form protocol

Without pickles, a remote library can send a value only in a JSON form. robotframework-jsonrpcremote plans a protocol for classes that state their own form, `add-class-defined-forms`: `__json_form__()` gives the form, and the class method `__from_json_form__(form)` builds the object back. Each value type implements both:

- `Point`, `Size` and `Rect` as an object of their coordinates and sizes, such as `{"x": 1.5, "y": -2.0}`;
- `Namespace` as its text, such as `"item"`, built back only from the exact text of one of its four namespaces. Not through `resolve_namespace`, which reads an empty text as `control`: a form that names no namespace raises;
- the identifiers as their text.

`EvaluatedAttribute` gives `{"namespace", "name", "value", "owner"}` with the value and the owner as they are. The library encodes those parts as values, so a `Rect` value travels in its own form and the owner, a node, as a reference.

Missing keys and wrong types raise from `__from_json_form__`, which the library turns into a failed conversion. As for dataclasses, the class is needed on both sides; a client without PlatynUI gets a clear failure for a return value in a form, not a wrong value (guide Values and types of jsonrpcremote).

Alternative: no form, and references without pickles. A suite then reads `${pos.x}` with a request per attribute, or not at all without object access. Rejected, since the forms cost a few lines per type.

## Risks / Trade-offs

- [Sets and dict keys of nodes hold one entry per element, and `==` of two nodes for one element is true] → That is the intent; no PlatynUI code relied on identity.
- [A provider that gave two elements the same runtime id would make them equal] → UIA rules it out by its spec; AT-SPI, the Java agent, JAB and the mock form ids from what identifies an element. A new provider has to keep runtime ids unique, as XPath already requires.
- [A deep copy of a structure that holds a node now keeps the node instead of failing] → That is the intent: a node is a handle.
- [`owner()` of an unpickled attribute may be no `UiNode`] → Only after a pickler that replaces nodes, such as a remote library's. Documented in the stubs.
- [`Mutex` adds a lock per step of an iterator] → Uncontended, it costs nanoseconds per child.

## Migration Plan

- **Behavioral** for `UiNode` equality and hashing, **additive** for everything else.
- Needs a **native rebuild** (`just build-native`) before the Python and Robot tests.
- Roll back by reverting the commit; nothing persists state in a new format.
