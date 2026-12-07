# Proposal

## Why

A healthy run has no warning from PlatynUI. That is the promise of the logging concept (`dev-docs/logging.md` §3 and §18) and of the `diagnostic-logging` spec: a warning is never produced in a healthy session, a failure that is returned is not logged again above debug, and a condition that recurs on every call is reported once per episode. The X11 platform and the AT-SPI provider still break these rules. The triage of the logging review (`openspec/changes/archive/2026-09-27-logging-concept/review-findings.md`, follow-up A1) lists five findings of priority A for them. A re-check on 2026-09-29 found all five unchanged. A second re-check on 2026-12-07 at `07704ff4` found four of them unchanged, and the first one worse, because the setup it warns about has become a supported one:

- **The EWMH check warns on a supported setup, twice, for every runtime.**
  - Since `33339ae9` (X11 without a window manager), the check decides the window mode of a runtime. A runtime is in managed mode when an EWMH window manager answers, in bare mode when none does, and in managed mode when the check cannot be made at all. Bare mode is supported and has its own lane, `x11-bare`.
  - When no window manager answers, the check warns (`crates/platform-linux-x11/src/window_manager.rs:1304` or `:1316`), and the bundle factory warns again (`crates/platform-linux-x11/src/lib.rs:109`). Both repeat for every runtime a process creates, so every suite of the `x11-bare` lane shows two warnings.
  - A check that cannot be made warns with `"EWMH WM detection failed: {e}"` (`lib.rs:110`).
- **The hint check raises a false alarm.** Every hint missing from `_NET_SUPPORTED` gets its own warning (`window_manager.rs:1342-1352`). `_NET_WM_PID` is among them, although applications set it on their own windows and the window lookup reads it regardless.
- **A window lookup warns about a failure it returns, in two findings.** In both window modes, when no window belongs to the element's process (`window_manager.rs:196-201`), and when several do and none matches (`:203-205`), the X11 window manager warns and returns the error. The lookup is not cached. Every top-level `Bounds` read, every `IsActive`, `IsMinimized`, `IsMaximized` and `IsTopmost` read, every window action and every frame the picker checks runs it again.
- **Every slow child list warns.** Reading a node's children for longer than one second warns per node (`crates/provider-atspi/src/node.rs:480-487`), in a function-prefixed, shouting message, against a literal `1000` that `lib.rs:345` repeats.

Three smaller findings of the same code ride along (priority B): no warning names an AT-SPI application that stays slow; `IsActive` and the window-state attributes read `False` without any record when the window cannot be found (`node.rs:1731-1736`, `:1759-1762`); and the error for an element without a process ID reads `extract PID from UiNode` (`window_manager.rs:997`).

The baseline of the three Linux lanes (task 1.1) found one more source, outside A1, that keeps every lane from being warning-free:

- **A GTK 3 context menu is taken for a window.** GTK 3 exposes an open context menu as a `Window` directly under its application. The provider recognizes a popup there only by its role (`PopupMenu`, `Menu`, `ToolTip`, `crates/provider-atspi/src/node.rs:304-306`), so it takes this one for a top-level window: it asks the window manager for its geometry and gives it window patterns.
  - On X11 the lookup cannot tell it from the process's two windows and warns 23 times per lane.
  - The substitution warning follows once, on the compositor too.
  - With a single window in the process, the X11 lookup would instead take that window, and the menu would silently get the window's bounds.

It matters more now for three reasons:

- **Polling.** `Wait Until Attribute Value` re-reads the element on every attempt (`src/PlatynUI/BareMetal/__init__.py:2244-2282`). A window lookup that fails therefore warns on every poll.
- **The bare X11 lane.** The `x11-bare` lane runs a supported setup and shows two warnings per suite.
- **Avalonia.** Since `atspi-application-level`, an Avalonia `PopupRoot` is a `control:Frame` directly under the application, so it is a top-level window. With a modeless dialog open, its X11 lookup is ambiguous (`openspec/changes/add-avalonia-test-app/design.md:266-270`). `add-avalonia-test-app` would then show a warning on every popup read in an otherwise healthy X11 run.

## What Changes

- **The X11 window manager check records the window mode once, and warns only where something is wrong.**
  - The window mode is recorded once per process for each display, at info. In managed mode the record names the window manager. In bare mode it names the reason (none runs, or its check window is inconsistent) and says that windows are found and operated through the X server. Later runtimes on the same display record it at debug.
  - Bare mode is a supported setup, so it gets no warning. The operations that only a window manager provides (minimize, maximize, restore) already fail by name when they are called.
  - Two findings stay warnings, each once per process for each display: a window manager that does not advertise some of the hints PlatynUI uses, and a check that cannot be made, after which PlatynUI assumes a window manager. Each warning names the display and states the consequence.
  - The duplicate warning and the interpolated message are gone.
- **`_NET_WM_PID` is no longer checked as a window-manager hint.** The remaining missing hints (`_NET_CLIENT_LIST`, `_NET_ACTIVE_WINDOW`, `_NET_CLOSE_WINDOW`) are named together in one warning.
- **A failed X11 window lookup is recorded at debug and returned.**
  - A lookup that finds no window records the process ID and the numbers of windows it looked at: the window manager's clients, or the X server's top-level windows in bare mode.
  - An ambiguous lookup records the candidate windows and the hints it compared: title, size and position.
  - Its consumers keep their own reports: the once-per-window substitution warning for bounds, the error of a window action, and the new debug record of a window-state read.
- **An element without a process ID says so.** The lookup's error says that the element's application has no process ID to look its window up by, without naming internal types.
- **Slow AT-SPI operations are debug, and an application that stays slow is warned once.**
  - Reading a node's children and resolving an application during enumeration share one threshold constant.
  - Each slow operation is a debug record.
  - An application instance whose operations have exceeded the threshold three times is warned about once, through the provider's per-application registry. The warning names the application and says that queries that include it are slow.
  - An application already warned about for timing out is not warned about again for being slow. The episode ends when the instance leaves the accessibility bus.
- **A popup under its application is recognized from the platform, not only by its role.** A node directly under its application whose size matches a popup the platform lists for its process is a popup, as the provider already matches popups elsewhere. GTK 3's context-menu window is one; Avalonia's `PopupRoot` is expected to be another.
  - Its bounds and the placement of its descendants come from the popup list.
  - It is not looked up through the window manager, and it offers no window patterns and no window-state attributes.
  - The X11 lookup warnings and the substitution warning for it disappear.
- **A window-state read that falls back to `False` is traceable.** When the window manager cannot find the window or cannot answer, `IsActive`, `IsMinimized`, `IsMaximized` and `IsTopmost` still read `False`. The AT-SPI provider now records at debug which window it was and why. A window manager that reports window management as an unavailable capability is not recorded per read; this is the case for a generic Wayland compositor.
- **Docs:**
  - `dev-docs/logging.md`: the table of episode subjects, the once-per-process examples and the map of spec requirements;
  - `dev-docs/platform-linux.md`: the X11 initialization, the window manager's sections on the two window modes and the window lookup, and the AT-SPI section on how a popup under its application is recognized;
  - the Status lines of the implemented entries in `review-findings.md`.
- **Deliberately unchanged:**
  - The bounds substitution warning (`crates/provider-atspi/src/extents.rs:148-158`, once per window and episode). It is the report that the `wayland-compositor-detection` spec requires.
  - The RANDR and X-Resource warnings, and the X11 connect errors of `x11util.rs` (priority B, "when touched").
  - The AT-SPI functional bugs the review found: role memoization and `Rect(0,0,0,0)` extents.

Behavior changes that users see, for the release notes:

- A healthy X11 or Wayland session no longer shows these warnings.
- A display without a window manager no longer shows a warning. Its window mode is recorded at info, once per display.
- A window manager that lacks some hints, or a window manager check that cannot be made, is warned about once per display instead of once per runtime.
- An AT-SPI application that stays slow is named once, instead of one warning per slow node.
- An open GTK 3 context menu is placed from the platform's popup list, and its window node no longer offers window patterns or window-state attributes such as `@IsActive`.
- The error of a window action on an element without a process ID says so.

PlatynUI is at 0.x, and nothing here is breaking: no keyword, argument or configuration key changes. The one change to what a query sees is the GTK 3 context menu's window, which loses attributes and patterns it should never have had.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `diagnostic-logging`: four ADDED requirements. The existing requirements on levels, log-or-return, once per episode and capabilities that are not there already forbid the records this change removes. The added ones state the promises this change makes concrete and testable:
  - a subject that stays slow is warned once per episode;
  - a failed window lookup is reported by the layer that decides what it means;
  - an AT-SPI window-state read that falls back to `False` is traceable;
  - an X11 display's window mode is recorded once, and its window manager findings are warned once.
- `atspi-element-geometry`: the requirement *A popup is placed where the platform shows it* also counts a node directly under its application as a popup when its size matches a popup the platform lists for its process, and says that such a node is not a top-level window.

## Impact

- **Rust:**
  - `crates/platform-linux-x11`:
    - `src/lib.rs`: the bundle factory hands the check's finding to one reporter;
    - `src/window_manager.rs`: the EWMH check returns findings, the reporter records them once per display, the hint list, the window lookup's decision and its debug records, and the process-ID error. The window mode follows from the finding as today;
    - a new `#[cfg(test)]` log capture, `src/test_log.rs`.
  - `crates/provider-atspi`:
    - `src/timeout.rs`: the threshold constant, and slowness in the per-application registry;
    - `src/node.rs`: the child-list measurement, the window-state reads, and the recognition of a popup under its application;
    - `src/extents.rs`: the decision whether a node matches a listed popup, shared by placement and recognition;
    - `src/window_state.rs`: the window-state reads and their records;
    - `src/lib.rs`: the application-resolution measurement.
  - No change to `platynui-core`, the runtime or any other window manager.
- **Python / Robot Framework:** no keyword, argument or API change.
- **Tests:**
  - Rust unit tests with log capture, written first: the X11 check, the X11 lookup, the AT-SPI registry, the window-state reads, and the recognition of a popup under its application.
  - One acceptance test in `tests/acceptance/gtk3/catalog.robot`: the open context menu's window is no window.
  - The X11, bare X11 and compositor acceptance lanes, with their warnings inspected. The bare X11 lane creates one runtime per suite on one display, in one process, so it also shows that the window mode is recorded once.
- **Native rebuild:** yes. Both crates are linked into `packages/native`, the CLI and the Inspector.
- **Platforms:** Linux only.
  - X11, in managed and in bare mode: all parts.
  - The PlatynUI compositor and generic Wayland: the AT-SPI parts, meaning the slow application, the window-state reads, and popups under their application where the compositor lists popups (the PlatynUI compositor does).
  - Windows and macOS are untouched. JAB discards its window-lookup errors the same way (`crates/provider-java-jab/src/node.rs:1281`, `:1321`), and stays out of scope.
- **Coordination:**
  - `add-avalonia-test-app` should land after this change, or together with it, before its X11 popup checks (its task 2.4) rely on a warning-free run. Its `PopupRoot` is a popup under its application, so the new recognition should cover it; that change verifies it (design, Open Questions).
  - `java-provider-linux` adds a window enumeration and a window-to-process rule to `platform-linux-x11` (its tasks 1.1-1.2). It touches the same file as this change, but not the same functions, so whichever lands second rebases. Its design already calls `_NET_WM_PID` client-claimed (`openspec/changes/java-provider-linux/design.md:80`).
  - `add-niri-cosmic-window-backends` adds window lookups for two Wayland compositors. The lookup requirement of this change binds every window manager, so those lookups return their failures and record them at most at debug.
  - No other open change edits this code.
