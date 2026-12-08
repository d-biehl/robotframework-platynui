# Design

## Context

See proposal.md (Why) for the defect and the affected systems. The code as it stands (verified against the tree on 2026-12-08):

- `native_property_names` lists `Action.NActions` and `Action.Actions` only when the node's cached interface set contains Action ([node.rs:1327-1329](../../../crates/provider-atspi/src/node.rs)). Listing costs no D-Bus call. Values are read lazily, when `LazyNativeAttr::value` runs ([node.rs:2300-2341](../../../crates/provider-atspi/src/node.rs)).
- `fetch_action` ([node.rs:2433-2463](../../../crates/provider-atspi/src/node.rs)) reads `Actions` with one `GetActions` call. When that call fails or times out, the value is `Null`. Otherwise it then calls `GetName` per index and hands both to `actions_value` ([node.rs:1018-1036](../../../crates/provider-atspi/src/node.rs)), which builds one object per action: `Name` only when its `GetName` read succeeded, and `LocalizedName`, `Description` and `KeyBinding` from the `GetActions` tuple.
- Every read goes through `block_on_timeout_call` ([timeout.rs:344-351](../../../crates/provider-atspi/src/timeout.rs)): a 1 s timeout, reported once per application episode (`Loss::Values`). `None` means it timed out, `Some(Err(_))` means an error reply.
- `ActionProxy` from atspi-proxies 0.14 offers `n_actions`, `get_name`, `get_localized_name`, `get_description` and `get_key_binding`, each per index (`atspi-proxies-0.14.0/src/action.rs:73-130`). Nothing else in the workspace uses the Action interface: `node.rs` is the only user of `ActionProxy` (imported at node.rs:7, built at node.rs:662).
- The only existing test of the mapping is `action_names_are_taken_as_reported` ([node.rs:2902-2918](../../../crates/provider-atspi/src/node.rs)). It feeds `actions_value` a `Vec<AtspiAction>` plus the names.
- The RHEL 8 lane (change `add-glibc228-linux-wheels`) runs the GTK 2 fixture on at-spi2-atk 2.26. Its catalog suite reads single attributes only. That is why it passes today and never touches `GetActions`.
- The extents path: `read_reach` asks every ancestor of an element whether it is a window of its own ([visible_area.rs:186-189](../../../crates/core/src/ui/visible_area.rs)) whenever `IsInView` or `VisibleBounds` is read. For a node that is neither a child of the application nor on the popup layer, `is_platform_window` ([node.rs:362](../../../crates/provider-atspi/src/node.rs)) falls through to `matches_listed_popup` ([node.rs:370-384](../../../crates/provider-atspi/src/node.rs)). That function reads `resolve_extents`, which goes through `screen_extents`/`window_extents` to `extents_in` ([node.rs:1742-1748](../../../crates/provider-atspi/src/node.rs)). `extents_in` calls `Component.GetExtents` whenever it can build a proxy, without looking at the node's interfaces. The application node takes this path, and in ATK toolkits it offers no Component.
- `extents_in` reads through `LazyNodeData` ([node.rs:1631](../../../crates/provider-atspi/src/node.rs)), which is built at three places: `is_listed_popup_under_application` ([node.rs:327](../../../crates/provider-atspi/src/node.rs)), `extent_sources` ([node.rs:388](../../../crates/provider-atspi/src/node.rs)) and `AttrsIter::new` ([node.rs:1250](../../../crates/provider-atspi/src/node.rs)). None of them hands it the node's interfaces. The node itself caches its interface set and answers `supports_component` from it ([node.rs:274-276](../../../crates/provider-atspi/src/node.rs)).
- The other Component calls are already checked: `is_on_popup_layer` ([node.rs:345-353](../../../crates/provider-atspi/src/node.rs)), focus through `focusable` ([node.rs:427-432](../../../crates/provider-atspi/src/node.rs)) and `grab_focus`, and the `Component.*` native attributes, listed only for nodes with Component ([node.rs:1339](../../../crates/provider-atspi/src/node.rs)). `component_proxy` has no other callers.

## Goals / Non-Goals

**Goals:**

- No code path of the AT-SPI provider calls `GetActions`, on any toolkit.
- The read logic can be tested without D-Bus, timeouts included.
- No Component call on an element that does not offer Component, whichever path needs its extents.
- Each regression test fails on today's build and passes after the change, on the one lane that has an affected bridge.

**Non-Goals:**

- Detecting the bridge version or the toolkit to keep calling `GetActions` where it works (see Decision 1).
- Auditing every other AT-SPI call. This change covers the Action interface and the one unchecked Component call; the other interfaces' native attributes are listed only for elements that offer them.
- Changing `native:Action.NActions` or the action attributes of other providers (JAB `native:Action.Names`, UIA).

## Decisions

### 1. Always read per index; never call `GetActions`

`Actions` becomes the count (`NActions`), then per index `GetName`, `GetLocalizedName`, `GetDescription` and `GetKeyBinding`.

Alternatives considered:

- **Gate by bridge version.** AT-SPI exposes no version of the bridge library. `Application.AtspiVersion` is the protocol version, the fixed string `2.1` in at-spi2-atk 2.26 as in current at-spi2-core (`application-adaptor.c`). `Application.Version` is the toolkit's version (`atk_get_toolkit_version`, GTK's version for GTK), which does not identify the at-spi2-atk build. A wrong guess kills the application under test. Rejected.
- **Gate by toolkit.** Call `GetActions` only for toolkits that implement AT-SPI themselves (GTK 4, Qt, AccessKit), and read per index for ATK. This saves a few calls per read, but it needs a toolkit classification that must stay correct for toolkits added later. The calls only happen when someone reads this one attribute. Rejected.
- **Call `GetActions` and remember applications that died.** The application is dead by then. Rejected.

Qt is the exception among the bridges checked: it has no `GetLocalizedName` (proposal, What Changes). The maintainer chose to let that key be absent on Qt rather than fall back to `GetActions` when `GetLocalizedName` is unknown. Such a fallback would be safe, because the commit that introduced the defect also introduced `GetLocalizedName`. But it would add a second read path whose only gain on Qt is the unlocalized name in a key meant for the localized one.

Per-index reads are all that libatspi itself uses: `atspi/atspi-action.c` calls `GetName`, `GetLocalizedName`, `GetDescription` and `GetKeyBinding` and never `GetActions`. Screen readers and other libatspi clients therefore never ran into the defect, which explains why it lived for ten years. Every bridge checked answers the per-index methods correctly (proposal, Why).

### 2. A pure read loop, with D-Bus behind a closure

The loop moves into a free function that knows nothing about D-Bus. It takes:

- the count read;
- a per-action read, called with `(field, index)`.

Each read reports one of three outcomes: a value, an error reply, or a timeout. `fetch_action` supplies closures over the proxy. They map `block_on_timeout_call`'s `None` to a timeout and `Some(Err)` to an error, and they keep the existing per-call names (`Action.GetName`, …) for the timeout report. The unit tests supply scripted closures that count their calls. This is how the spec's isolation scenarios (index order, an error that drops one key, a timeout that stops the loop, zero and negative counts) become plain tests, in the style of the existing `actions_value` test. `actions_value` either folds into this function or takes per-field `Option`s. Its `AtspiAction` input goes away, because nothing produces it any more.

Alternative: test against a fake D-Bus service (a zbus server in the test). That is more realistic, but it is a new test harness for one attribute, and the timeout scenario would need real waiting. Rejected for this change.

### 3. An error reply narrows the value; a timeout ends it

Within one action, the reads run in the order `Name`, `LocalizedName`, `Description`, `KeyBinding`, and the actions run in index order.

- **Error reply:** only that key is left out. This is how `Name` already behaves when `GetName` fails, and the other three keys now follow the same rule.
- **Timeout:** the whole value is missing (`Null`), and no further call is made. This is how a timed-out `GetActions` behaves today. A partial list would hide that the application stopped answering, and continuing would cost up to 4n timeouts of 1 s each.
- **Count:** a count that fails or times out also makes the value missing. A count of zero or less gives an empty array without further calls.

### 4. The regression test reads `@*`, not `native:`

The acceptance suites stay provider-independent: they never name a `native:` attribute. The new test in `tests/acceptance/gtk2/catalog.robot` queries `.//*[@Name="<control>"]/@*` for each idle catalog control and touches every returned value. It then checks that the fixture process still runs and that `button-basic` is still on the tree.

Whether `Query` materializes attribute values eagerly is not assumed. The test reads `${attr.value}` itself, and the test-first step proves that it triggers the defect: the test must fail on today's build with the fixture gone.

Alternative: a dedicated test that reads `native:Action.Actions` by name and checks its content. Content is covered by the Rust unit tests and the one-off parity check. A `native:` read in an acceptance suite would break the suite convention. Rejected.

A second test in the same suite covers the Component check (Decision 6). It reads `IsInView` and `VisibleBounds` of `button-basic` and then reads the fixture's log, `gtk2-<app id>.log` in the output directory, which the suite's launcher already writes. It fails when the log holds an `ATK_IS_COMPONENT` assertion. It names no `native:` attribute either.

### 5. Parity is checked once, not by a permanent test

On a fixed stack, `native:Action.Actions` must not change (spec: *The per-action reads match GetActions on a fixed bridge*). A comparison script in the scratchpad checks this, not a test: it reads the attribute through `platynui_native` and calls `GetActions` on the same element directly over D-Bus. It runs once against the GTK 3, GTK 4, Qt and egui fixtures on this host's lanes (at-spi2-core 2.62). The result is recorded in tasks.md. A toolkit-level run before the change (D-Bus only, 2026-12-08) found exact matches for GTK 3, GTK 4 and egui, and no `GetLocalizedName` in Qt. No `native:` attribute enters an acceptance suite.

### 6. The Component check sits in the extents read

`LazyNodeData` takes, at construction, whether its node offers Component. The value comes from the node's cached interface set (`AtspiNode::supports_component`), the same source the focus and popup-layer checks use. `extents_in` then returns no extents, without a call, when the node lacks Component. An interface set that could not be read counts as without Component, as in the existing checks. The decision itself is a pure function of the interface set, unit-tested like `native_property_names`. Its wiring is proven by the RHEL 8 lane's log check (Decision 4), which must fail on today's build.

Alternatives considered:

- **Check only in `matches_listed_popup`,** the one path observed. Placing a node through its ancestors reads their extents as well, and the next caller of `extents_in` would bring the warning back. Rejected.
- **Let the core skip application nodes in `read_reach`.** Which node can have extents is the provider's knowledge; other providers' application nodes answer fine. Rejected.

## Risks / Trade-offs

- **[More D-Bus round trips]** → 1 + 4n calls instead of 1 + n, but only when the value is read: the Inspector's attribute panel, CLI listings, `@*` queries. Typical elements have one to three actions. Listing all 2753 attribute values of the GTK 2 fixture took seconds in the investigation.
- **[A bridge answers a per-index method with an error]** → The key is left out, everything else stays (Decision 3). at-spi2-atk 2.26 to 2.62, GTK 4 and AccessKit implement all four methods (checked live and in the source: `accesskit_unix` `interfaces/action.rs`). Qt implements all but `GetLocalizedName` (checked live and in Qt's `atspiadaptor.cpp`), so on Qt the key is absent, as decided.
- **[The regression test passes without reading the values]** → Decision 4: the test reads the values itself and must fail on today's build before the fix goes in.
- **[A bridge's `GetActions` differs from its per-index answers]** → Then the value changes for that toolkit. The per-index methods are the per-action contract AT-SPI defines, so they win. Qt is such a toolkit: its `GetActions` puts the unlocalized name first. The per-index value is what PlatynUI exposes, and `dev-docs/platform-linux.md` records it.
- **[A future toolkit bridge brings back a similar abort on another bulk method]** → Out of scope. The new capability spec is where such a rule would go.
- **[A toolkit answers `GetExtents` without listing Component]** → Its elements would lose their bounds, and clicks on them would fail. Bounds as an attribute are already listed only for elements with Component, so such a toolkit would show today as elements without bounds in the Inspector. The full X11 and compositor lanes run every fixture's suites against the change.
- **[An element whose interface read timed out loses its bounds]** → Its application did not answer `GetInterfaces` within the call timeout, so `GetExtents` would most likely time out too. The focus and popup-layer checks already treat it so.

## Migration Plan

- **Behavioral, not additive.** It fixes an abort; on a fixed bridge, the value stays as it was. The visible differences are that `LocalizedName`, `Description` and `KeyBinding` can now each be absent on their own, and that Qt lists no `LocalizedName` (proposal).
- **Native rebuild needed:** `just build-native` for local Python use. For the RHEL 8 lane: `just build-linux-wheels-manylinux_2_28` plus `just build-platynui-wheel`.
- **No data, config or API migration.** Python and Robot Framework code are unchanged.
- **Rollback:** revert the commit. The old code paths are self-contained: `fetch_action`/`actions_value`, and the check in `extents_in` with its construction argument.
