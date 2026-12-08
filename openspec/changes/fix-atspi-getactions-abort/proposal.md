# Proposal

## Why

Listing all attributes of an AT-SPI element that offers actions kills the application under test on widespread Linux systems. PlatynUI reads `native:Action.Actions` with `org.a11y.atspi.Action.GetActions`. In at-spi2-atk, the AT-SPI bridge of every ATK toolkit (GTK 2, GTK 3, and others built on ATK), `GetActions` declares a reply of three strings per action but writes four. libdbus treats the mismatch as a fatal programming error and aborts the process that builds the reply: the application under test, not PlatynUI. The Inspector's attribute panel, `platynui-cli query` and `snapshot`, and any XPath query that reads every attribute (`@*`) trigger it.

The bug entered at-spi2-atk in July 2012 (commit 3e87dd3e, which added the localized name as a fourth string). It was fixed upstream in April 2022 (commit dc0dc331, "Fix GetActions"), after the last standalone at-spi2-atk release (2.38.0), so the fix first shipped with at-spi2-core 2.45.1/2.46.0. A reproduction without PlatynUI (zenity, D-Bus calls from python3-gi, 2026-12-08) aborts the application on:

- Rocky Linux 8.6 and 8.10: at-spi2-atk 2.26.2-1.el8, unchanged since RHEL 8.0;
- Rocky Linux 9.9: at-spi2-atk 2.38.0-4.el9;
- Ubuntu 22.04: at-spi2-atk 2.38.0-3.

Debian 12 (at-spi2-core 2.46.0) answers correctly, and RHEL 10 ships 2.56. Neither RHEL 8 nor RHEL 9 offers an update, and machines that are not updated would not get one anyway. The per-index methods `GetName`, `GetLocalizedName`, `GetDescription` and `GetKeyBinding` answer correctly on every one of these systems. PlatynUI therefore has to stop calling `GetActions`. The glibc 2.28 wheels for RHEL 8 (change `add-glibc228-linux-wheels`) make this urgent: the Inspector and the CLI are unusable there on any application with actions.

A second call of the same kind does no harm but fills the application's log. PlatynUI asks the application node of an ATK toolkit for `Component.GetExtents`, although that node does not offer the Component interface: in the GTK 2 fixture it is the only one of 67 nodes without it.

- Reading `IsInView` or `VisibleBounds` of any element walks the element's ancestors and asks each whether it is a window of its own ([visible_area.rs:189](../../../crates/core/src/ui/visible_area.rs)).
- For the application node, the provider answers that by comparing the node's extents with the platform's popups ([node.rs:371](../../../crates/provider-atspi/src/node.rs)). It reads the extents without checking the node's interfaces ([node.rs:1742](../../../crates/provider-atspi/src/node.rs)).
- at-spi2-atk replies with an error, which PlatynUI takes as no bounds. It also prints `CRITICAL **: impl_GetExtents: assertion 'ATK_IS_COMPONENT (user_data)' failed` into the application's output, once per read: 41 times in one run of the GTK 2 catalog suite.

at-spi2-core 2.62 contains the same assertion, so current ATK applications presumably print it as well (read in the source, not checked live).

## What Changes

- **The AT-SPI provider no longer calls `Action.GetActions`.** It builds `native:Action.Actions` from the action count (`NActions`) and, per action, `GetName`, `GetLocalizedName`, `GetDescription` and `GetKeyBinding`.
- **The value keeps its shape.** It is still one object per action with `Name`, `LocalizedName`, `Description` and `KeyBinding`. Each is taken as reported, and on a fixed bridge the entries equal what `GetActions` returns. A check on 2026-12-08 found exact matches for GTK 3, GTK 4 and egui: 32, 227 and 90 actions.
- **Qt shows no `LocalizedName` (decided by the maintainer).**
  - Qt's AT-SPI bridge does not implement `GetLocalizedName`, and answers it with an error reply (`No such object path`). Its bridge source from Qt 5.15.2 to the current development branch handles only `GetNActions`, `GetName`, `GetDescription`, `GetKeyBinding`, `GetActions` and `DoAction`, and Qt 6.11.2 behaves so live.
  - Qt's `GetActions` puts the unlocalized name where AT-SPI expects the localized one. So today's `LocalizedName` on Qt is the action's name (`Press`), which `Name` carries as well.
  - The error reply leaves the key out, like any failed read. There is no fallback to `GetActions`.
- **A failed read narrows the value instead of hiding it.** A per-index read that fails leaves only its key out of that action's object. A count that cannot be read, or a call that times out, leaves the whole value missing, and no further calls are made for it. So one unresponsive application costs at most one call timeout per value.
- **No Component call on an element without the Component interface.** The provider asks an element for its extents only when the element's interfaces include Component. Otherwise the element has no extents, as it has today after the error reply. The checks for focus and for the popup layer already work this way.
- **Regression checks on the RHEL 8 lane.** The GTK 2 catalog suite gets two tests:
  - one lists every attribute of each catalog control through an XPath query and checks that the fixture keeps running;
  - one reads `IsInView` and `VisibleBounds` of a control and checks that the fixture's log holds no `ATK_IS_COMPONENT` assertion.

  Before this change, the first aborts the fixture and the second finds the assertion.
- **Docs:** the GTK 2 fixture README drops its "listing all attributes crashes the app" warning and the shell example's caveat. `dev-docs/platform-linux.md` records why the provider reads actions per index, and that extents are never asked of an element without Component.
- **Not in scope:**
  - A provider-independent "listing all attributes is harmless" test in the fixture blueprint's canonical set for every toolkit.
- **Not BREAKING.** On a fixed bridge, the attribute's value is unchanged. On an affected bridge, it now has a value where the application used to die. The one difference: `LocalizedName`, `Description` and `KeyBinding` can now each be absent when their own read fails, while `GetActions` gave all three or none. On Qt, `LocalizedName` is no longer listed; today it repeats `Name`. An element without Component already had no bounds. An element whose interfaces cannot be read (a timeout) now counts as one without Component, as the focus and popup-layer checks already treat it.

## Capabilities

### New Capabilities

- `atspi-interface-attributes`: how the AT-SPI provider exposes the data of an element's AT-SPI interfaces as `native:<Interface>.<Property>` attributes (the AT-SPI counterpart of `jab-interface-attributes`). It starts with the action list: which calls build it, what it contains, how failed reads and timeouts show, and that reading it never aborts the application under test.

### Modified Capabilities

- `atspi-element-geometry`: adds that the provider asks for extents only of elements that offer the Component interface, for an element's own bounds and for every read of an ancestor's extents.

`attribute-values` (values as reported, including action names) is unchanged and still holds for the per-index reads.

## Impact

- **Rust:** all in `crates/provider-atspi/src/node.rs`, plus unit tests:
  - `LazyNativeAttr::fetch_action` and `actions_value`. No other code calls the Action interface (`ActionProxy` is used only there). The `atspi-proxies` 0.14 proxy already has every per-index method; no dependency changes.
  - `LazyNodeData` learns at construction whether its node offers Component, at its three construction sites, and `extents_in` checks it. That is the only unchecked Component call: focus goes through the Focusable check, and `Component.*` attributes are listed only for elements with Component.
- **Native rebuild:** yes. The provider is linked into `platynui_native`, `platynui-cli` and `platynui-inspector`. The RHEL 8 lane needs rebuilt `manylinux_2_28` wheels.
- **Python/RF:** no library code changes. Two new tests in `tests/acceptance/gtk2/catalog.robot` (tags `acceptance`, `real`, `platform:rhel8`), written without `native:` attributes so that they stay provider-independent.
- **Platforms:** Linux AT-SPI only. All ATK toolkits on at-spi2-atk ≤ 2.38 are affected (GTK 2, GTK 3, Java ATK wrapper, and others); GTK 4, Qt and AccessKit implement AT-SPI themselves and only see the read pattern change, except that Qt loses `LocalizedName` (above). Windows (UIA, JAB), macOS and the mock provider are unaffected.
- **Cost:** reading `native:Action.Actions` takes 1 + 4n calls instead of 1 + n (`GetActions`, then `GetName` per action; n = number of actions, usually 1 to 3). It is read only on demand, like every attribute value.
- **Geometry on every AT-SPI toolkit:** extents now depend on the reported interface set. A toolkit that answers `GetExtents` without listing Component would lose bounds. The full X11 and compositor lanes check that none of the fixtures does.
- **Docs:** `apps/test-app-gtk2/README.md`, `dev-docs/platform-linux.md` (§2, native and Component-gated attributes).
