# Python Bindings

<!-- This is a living document. For version history see CHANGELOG.md and git log. -->

This document covers the Python/PyO3 bindings for PlatynUI (`platynui_native`). For the platform-agnostic architecture, see `dev-docs/architecture.md`.

## Architecture

Single native wheel `platynui_native` built with PyO3 + maturin. All types are registered in a single flat module (`platynui_native._native`), re-exported via `platynui_native` — except `PatternName`, which is intentionally not re-exported to avoid colliding with the `PlatynUI.core.types.PatternName: TypeAlias = str` alias (Python user code talks the str alias; the wrapper stays internal at `platynui_native._native.PatternName`):

- Core types: `Point`, `Size`, `Rect`, `PatternName` (internal-only wrapper), `RuntimeId`, `TechnologyId`, `Namespace` enum. All implement `__eq__`/`__ne__`/`__hash__`.
- Runtime types: `Runtime`, `UiNode`, decomposed pattern wrappers (`Focusable`, `Activatable`, `Minimizable`, `Maximizable`, `Restorable`, `Closeable`, `Movable`, `Resizable`, `Responsive`), pointer/keyboard APIs, evaluation iterators.

## Type Conversion

| Rust (`UiValue`) | Python |
|------------------|--------|
| Null | `None` |
| Bool | `bool` |
| Integer | `int` |
| Float/Number | `float` |
| String | `str` |
| Point | `Point` |
| Size | `Size` |
| Rect | `Rect` |
| Array | `list` |
| Object | `dict` |

## Values and Handles

The objects of `platynui_native` fall into two kinds, and copying, pickling and equality follow from which kind an object is. This matters wherever an object leaves the code that made it: in a `copy.deepcopy` of Robot Framework variables, and when BareMetal runs behind a remote library such as `robotframework-jsonrpcremote`, which sends what pickle can copy as a copy and keeps everything else on its server behind a reference.

**Values** are `Point`, `Size`, `Rect`, `Namespace`, `PatternName`, `RuntimeId` and `TechnologyId`. They pickle with every protocol from 2 on, and `copy.copy` and `copy.deepcopy` copy them; a copy is equal to the original and has the same hash. Pickle rebuilds a value through its constructor; `Namespace` has none and is pickled as the class attribute it is, such as `Namespace.Item`. For pickle to find a class, its declared module has to be one it can be imported from: `platynui_native` for all of them except `PatternName`, which declares `platynui_native._native` because it stays internal (see Architecture).

```python
import copy, pickle
from platynui_native import Rect

bounds = Rect(80, 80, 1040, 640)
assert pickle.loads(pickle.dumps(bounds)) == bounds
assert copy.deepcopy({"bounds": bounds})["bounds"] == bounds
```

The values also have a JSON form, for libraries that send values as JSON instead of as pickles, such as `robotframework-jsonrpcremote` with pickles turned off. They follow that library's form protocol: `__json_form__()` gives the form, and the class method `__from_json_form__(form)` builds the value back and raises for a form that names no such value. A `Point` is `{"x": 1.5, "y": -2.0}`, a `Size` `{"width": …, "height": …}`, a `Rect` `{"x": …, "y": …, "width": …, "height": …}`, a `Namespace` its text such as `"item"`, and an identifier its text. As with pickles, the receiving side needs `platynui_native` to build the value; without it, a remote library reports that it cannot import the class.

```python
from platynui_native import Point

form = Point(1.5, -2.0).__json_form__()   # {"x": 1.5, "y": -2.0}
assert Point.__from_json_form__(form) == Point(1.5, -2.0)
```

**Handles** stand for something that lives in this process: `UiNode` for one element in the provider's tree, and BareMetal's `UiNodeDescriptor` for a root or a reference of the library instance (`src/PlatynUI/BareMetal/__init__.py`). A copy of a handle is the handle itself, so a deep copy of a dictionary that holds an element holds the same element. A handle refuses to pickle with a `TypeError`: another process could not use it, and a remote library takes exactly that as its cue to keep the object and send a reference instead.

Two `UiNode` objects are equal when the same runtime produced them and they carry the same, non-empty runtime id; their hash follows. BareMetal makes a new `UiNode` for every query, so this is what lets `Should Be Equal` compare two results. Equality asks the provider nothing: it holds after the element is gone, and it costs nothing. A node without a runtime id is equal only to itself. It relies on runtime ids being unique per element within a runtime, as XPath does: UI Automation's provider keeps them unique by its spec (`openspec/specs/uia-runtime-id`), and the other providers form them from what identifies an element, such as AT-SPI's bus name and object path. One consequence on UI Automation: the desktop view and the application view give the same element different runtime ids, so a node from each is not equal.

```python
first = runtime.evaluate_single("//Button[@Name='OK']")
second = runtime.evaluate_single("//Button[@Name='OK']")
assert first is not second and first == second
assert copy.deepcopy(first) is first
```

**`EvaluatedAttribute`** is a value with a handle inside. It compares, hashes, prints and tests as its value, so `attr == "OK"` and `bool(attr)` behave like the value itself. It pickles as its namespace, its name and its value, and leaves its owner, a `UiNode`, to the pickler: a plain pickler fails on the node, while a remote library writes it as a reference. Its JSON form is the same four parts, `{"namespace", "name", "value", "owner"}`, with the value and the owner as they are; a library that sends it as JSON encodes the value in its own form, a `Rect` for `@Bounds` for example, and keeps the owner on its side. After such a library sent the attribute, `owner()` gives what that library put in the node's place.

## Runtime Configuration

`Runtime(config=None)` takes an optional construction-time dict that binds the runtime to a specific session. `None` or an empty dict reproduces the environment-derived default (platform auto-detected, each provider discovers its own connection). The dict has two id-keyed buckets — `platform` and `providers` — fanned out to the matching platform/provider factory (see `architecture.md` §3–§4):

```python
Runtime({
    "platform": {"backend": "x11", "x11": {"display": ":1"}},
    "providers": {"atspi": {"bus_address": "unix:path=…"}},
})
```

Leaf values convert `str`→string, `bool`→boolean (checked *before* `int`, since Python `bool` subclasses `int`), `int`→integer, `float`→float, `dict`→nested map, `list`/`tuple`→list. What cannot be used is ignored rather than raised, so one dict stays portable across platforms, but it is not ignored in silence:

- a top-level key other than `platform` and `providers` (such as `platfrom`) is ignored with a warning naming the key and the accepted buckets, and a bucket that is not a dict with a warning naming the bucket and its Python type;
- a key that is not a string, and a value of a type the config cannot hold (such as a `pathlib.Path`), are dropped with a warning naming the dotted path and the Python type;
- a setting key that an active component does not recognize is reported as a warning naming the component and the key (`platform.x11`, `dispaly`), and a setting of the wrong type is warned about by its component, which then applies its default;
- a component id that no active component claims — typically another OS's block, such as `platform.windows` on Linux — is ignored with a debug-level record only.

The first two are reported by the binding, before any component could see the value; the others by the component that reads the setting ([`logging.md`](logging.md) §9). The config is consumed once at construction and is immutable for the runtime's life; there is no re-bind. The Robot Framework surface exposes it as `BareMetal(config=…)`.

## Threading & GIL

- `Runtime`: `Send + Sync`
- XDM Cache: a single runtime-owned `xpath_cache: Mutex<XdmCache>` where `XdmCache` wraps `Arc<Mutex<Option<(RuntimeId, RuntimeXdmNode)>>>` and is `Send + Sync + Clone`, so the one cache is shared across threads while preserving explicit invalidation semantics. Every `Runtime.evaluate`, `evaluate_single` and `evaluate_iter` goes through this cache, and `Runtime.clear_cache()` empties it. The cached tree is a snapshot ([`architecture.md`](architecture.md) §9.3), so code that does not find what it looks for calls `clear_cache()` before it asks again, as BareMetal does. `clear_cache()` also frees the snapshot's memory and the provider handles it held. A `UiNode` that Python holds keeps only its own chain of ancestors alive, so `parent`, `ancestors` and activating its window keep working after the snapshot was cleared.
- `UiNode`: `Send + Sync` (wraps `Arc<dyn UiNode>`)
- `NodeChildrenIterator` and `NodeAttributesIterator`, the iterators of `UiNode.children()` and `UiNode.attributes()`: usable and droppable in any thread, with their inner iterator behind a `Mutex`. A remote library's server uses them in its runner thread, but Python's cyclic garbage collector may drop them in whichever thread it runs in.
- `EvaluationIterator`, the lazy iterator of `Runtime.evaluate_iter()`: bound to the thread that made it, because the XPath engine behind it uses `Rc` and `RefCell`. Advanced in another thread, it panics; dropped in another thread, it raises `RuntimeError` and leaks. BareMetal does not use it.

## Logging

The Rust core logs through `tracing`. From Python, those diagnostics go to the standard `logging` module and, when PlatynUI runs under Robot Framework, into the Robot Framework log of the keyword during which they happened. The implementation is `packages/native/src/log_bridge.rs` on the Rust side and `src/PlatynUI/core/native_logging.py` on the library side. This section describes the bridge; what each level means, when a record is written and what it contains is the logging concept, [`logging.md`](logging.md).

**Where records go.** Each record is emitted under a logger named after the Rust module that logged it, below `platynui.native`: an event from `platynui_provider_atspi::extents` arrives on `platynui.native.provider_atspi.extents`, one from zbus on `platynui.native.zbus.…`. So `logging.getLogger("platynui")` covers both the Python-side loggers (`platynui.core.adapter_devices`, `platynui.baremetal`, …) and the native ones, and a single subsystem can be filtered on its own. Rust levels map one to one onto Python's (`error`→`ERROR`, `warn`→`WARNING`, `info`→`INFO`, `debug`→`DEBUG`). `trace` becomes level 5, named `TRACE` unless something else has already named it. Robot Framework shows level 5 as `TRACE` under `--loglevel TRACE`. The message text carries the module, the message and the structured fields (`[provider_atspi.extents] … window=… call=…`), because Robot Framework shows only the text. The fields are also attached to the record as `native_fields` for Python handlers.

**When records are delivered, and why on the calling thread.** The subscriber the extension installs at import does nothing but queue: it never calls Python from the thread that logged. That is a requirement, not a detail. Robot Framework records library messages only from the thread that runs the keyword and silently drops the rest, and several native threads log — the Wayland event loop, the AT-SPI popup watcher, zbus executors. Native calls also hold the GIL for their whole duration, and some of them join such a thread while holding it, so a logging thread that waited for the GIL would deadlock the call. Queued records are delivered on the calling thread instead, at these points:

- after every `Runtime` method, once the runtime's lock has been released, so a log handler may call back into the same runtime;
- before `Runtime(...)`, `Runtime.new_with_mock()` and `Runtime.shutdown()` return or raise, so a warning logged while a runtime is built or shut down reaches Python without waiting for the next call;
- around every keyword of the Robot Framework libraries, before it runs and after it returns (`OurDynamicCore.run_keyword`), so a record appears in the keyword during which it was logged, or at the latest in the next PlatynUI keyword;
- on `platynui_native.flush_logs()`.

Node and pattern methods do not deliver; their records wait for the next delivery point. Plain Python code that works mostly with nodes calls `flush_logs()` when it wants to see them. A record from another thread than the one delivering it names that thread and the time it was logged in its message, because Robot Framework stamps a message with its delivery time. The queue holds 10 000 records. When it is full, newer records are dropped, and the next delivery reports how many were lost.

**How much is produced.** By default only `warn` and `error`, independent of Robot Framework's own `--loglevel`. More detail is requested explicitly, with the same sources and precedence as the command-line tool and the Inspector ([`logging.md`](logging.md) §17):

1. `RUST_LOG` — filter directives, used verbatim. It is the only source of directives, and the only way to make third-party crates more verbose;
2. the requested level — the `PlatynUI.BareMetal` import argument `native_log_level`, or `platynui_native.set_log_level()` from plain Python. It is a single level;
3. `PLATYNUI_LOG_LEVEL` — a single level, with the same meaning as the requested level;
4. `warn`.

A single level of `warn`, `info`, `debug` or `trace` lowers PlatynUI's own crates only (`warn,platynui=<level>`); third-party crates stay at `warn`. A level of `error` or `off` applies to every module. Level names are case-insensitive, and the Python spellings are understood: `warning` means `warn`, `critical` and `fatal` mean `error`.

An environment value that is rejected — a `RUST_LOG` that does not parse, or a `PLATYNUI_LOG_LEVEL` that is not a single level, directive syntax included — is skipped as though absent, so the next source applies. It is reported as a warning naming the variable and the value, once per process, although the environment is read again whenever the level changes. A blank value counts as absent without a report. An invalid `native_log_level` fails the library import with a message naming the argument and the accepted values.

The level is process-wide, because the subscriber is. Each library instance registers its `native_log_level` as a request, and while several are live, the most verbose one applies. An instance's request ends when Robot Framework closes the instance's scope (the library listener's `close()`), and that also delivers what its runtime logged last. To see native debug output in Robot Framework, both are needed: `native_log_level=debug` and an RF log level that keeps `DEBUG`.

A native `warn` becomes a Robot Framework warning and so also appears on the console and among the run's errors. That is intended for warnings a user should act on: a warning never fires in a healthy session, and a fallback that is normal in some sessions is recorded at `debug`. The level meanings and the rules that follow from them are in [`logging.md`](logging.md).

## Exceptions

All custom exceptions inherit from `PlatynUiError` (which extends `Exception`):

| Exception | Description |
|-----------|-------------|
| `PlatynUiError` | Base exception for all PlatynUI errors |
| `ProviderError` | UI tree provider errors |
| `EvaluationError` | XPath evaluation failures |
| `PointerError` | Pointer/mouse operation failures |
| `KeyboardError` | Keyboard input failures |
| `PatternError` | Pattern action failures (focus, window, etc.) |
| `AttributeNotFoundError` | Requested attribute does not exist on node |

## Build & Distribution

- Backend: maturin with PyO3 (`extension-module`, `abi3-py312`)
- Feature: `mock-provider` for local development
- Developer workflow: `uv sync --dev` + `maturin develop -m packages/native/Cargo.toml --release`
- CI builds wheels for Linux/macOS/Windows
