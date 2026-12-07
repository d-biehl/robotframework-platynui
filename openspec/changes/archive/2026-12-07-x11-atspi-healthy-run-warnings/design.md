# Design

## Context

See proposal.md for the motivation. Facts were verified in the working tree at `7180d20b` (2026-09-29) and verified again at `07704ff4` (2026-12-07), after `33339ae9` had added the bare window mode to the X11 platform. Line numbers are those of `07704ff4`. *Assumed* marks what was inferred and not run.

**The rules this change applies.**

- A warning is never produced in a healthy session. A condition that recurs on every call is warned once per episode, and a slow call is debug (`dev-docs/logging.md:94`, §3 *Slow calls* `:143-151`, §5 `:199-243`). The rule for slow calls has three parts:
  - each call class has one threshold, kept as a named constant;
  - a slow call is recorded at debug with `call` and `elapsed_ms`;
  - a subject that *stays* slow is warned once per episode.
- Log or return: a layer that returns a failure logs it at most at debug (§4, `:153-197`).
- A capability that is not there says so once, at the moment it matters, and PlatynUI stays silent above debug where nothing needs it (§8, `:296-320`).
- Field names: §11 (`:410-430`). `window` is a window's description there, not its id, and `bus_name` names the D-Bus peer.
- The `diagnostic-logging` spec states the same rules (`openspec/specs/diagnostic-logging/spec.md:38-84`), including *A healthy run reports no PlatynUI warning* (`:59-64`) and *A capability that is not there says so once* (`:412`).
- The logging-concept change left the slow-call threshold values to its follow-ups (`openspec/changes/archive/2026-09-27-logging-concept/design.md:420`).

**X11: the EWMH check and the window mode.**

- `create_x11_bundle` runs once per runtime (`crates/platform-linux-x11/src/lib.rs:63-129`), and every suite of an acceptance lane builds its own runtime (`dev-docs/testing-strategy.md` §2.6).
- `check_ewmh_wm_support` (`crates/platform-linux-x11/src/window_manager.rs:1286-1355`):
  - returns an error when the root's `_NET_SUPPORTING_WM_CHECK` cannot be requested or read (`:1290-1301`);
  - warns and returns `Ok(false)` when that property is missing (`:1303-1306`), or when the check window does not point back to itself (`:1315-1318`);
  - logs the window manager's name at info (`:1332`);
  - reads `_NET_SUPPORTED`, and turns a failed read into an empty list (`:1335-1340`);
  - warns once for each of four atoms missing from `_NET_SUPPORTED`, `_NET_WM_PID` included (`:1342-1352`).
- The factory warns again on `Ok(false)`, and puts the error of a failed check into the message text (`lib.rs:106-111`). Then `window_mode` (`window_manager.rs:308-313`) fixes the runtime's mode (`lib.rs:112`): `Ok(false)` gives bare mode, `Ok(true)` and an error give managed mode.
- **Bare mode is supported** (`dev-docs/platform-linux.md` §3, *Two window modes* and *What bare mode can and cannot do*). Windows are found among the X server's top-level windows. Activation, close, move and resize work. Minimize, maximize and restore fail as an unavailable capability, naming the operation and that no window manager runs on the display. The window state reads normal and not topmost.
- The `x11-bare` lane runs the suites in bare mode (`robot.toml:79-83`, `.github/workflows/ci.yml:268`), so each of its suites shows the two warnings above today.
- The window lookup reads `_NET_WM_PID` from every candidate window, whatever `_NET_SUPPORTED` says (`window_manager.rs:135`, `:180-187`).
- The atom cache is process-wide (`:57`). The own-window verdict is kept per window manager instance (`:749-775`).

**X11: the window lookup.**

- `resolve_window` (`:995-1001`) starts with `extract_pid` (`:583-598`), which walks up to the first positive `control:ProcessId`. Since `atspi-application-level`, only the application-level node carries that attribute. Without one, the error reads `platform operation failed: extract PID from UiNode` (`:997`).
- `find_xid_for_pid` (`:173-208`) gathers the candidates:
  - in managed mode, the clients of `_NET_CLIENT_LIST` whose `_NET_WM_PID` equals the PID (`:180-184`);
  - in bare mode, the X server's top-level windows of the process: viewable, not override-redirect, with that `_NET_WM_PID` (`:185-187`, `application_windows` `:343`, `root_windows` `:349`).

  Windows without `_NET_WM_PID` are skipped silently, and so is a candidate whose visible rectangle cannot be read (`:190-194`). Then:
  - no candidate: it warns and returns an error (`:196-201`);
  - otherwise `choose_window` (`:243-292`) decides. One candidate is the window. Among several it takes the exact title, then a size that only one candidate has, then the screen position the toolkit reports. When nothing decides, it fails naming the count, and `find_xid_for_pid` warns with the count (`:203-205`).
- `choose_window` is a pure function with its own tests (`mod window_choice`, `:1440-1529`).
- Nothing caches the result, and the AT-SPI provider builds a fresh attribute context for every attribute read (`crates/provider-atspi/src/node.rs:513-535`, `:1219-1230`). The lookup therefore runs again for each of these:
  - every top-level `Bounds` read, through `extents::window_manager_geometry` (`crates/provider-atspi/src/extents.rs:88-102`), including the reads of nested elements, which are placed relative to their window;
  - every `IsActive`, `IsMinimized`, `IsMaximized` and `IsTopmost` read (`node.rs:1731-1770`, `:2013-2028`);
  - every window action (`node.rs:756-761`), whose error the provider wraps as `AT-SPI D-Bus error in resolve_window: …`;
  - every frame the point hit-test checks (`crates/provider-atspi/src/lib.rs:620-651`, the call at `:646`).
- A top-level whose bounds the window manager cannot answer for is already reported once per window and episode (`extents.rs:117-169`, the warning at `:148-158`). The `wayland-compositor-detection` spec requires it (*A substituted window geometry is visible in the log*, `openspec/specs/wayland-compositor-detection/spec.md:121`).

**AT-SPI: slow operations.**

- `children()` (`node.rs:446-511`) measures `Accessible.GetChildren` together with the liveness checks of grafted popups (`:449-466`). Above a literal `1000` it warns per node, with the field `bus` and the message `children: SLOW get_children (>1000ms)` (`:480-487`).
- `get_nodes` measures each application's resolution: identity, proxy, child count, interfaces, role and name (`lib.rs:264`, `:334-347`). Above the same literal it records debug.
- `TIMEOUT_CALL` is 1 s (`crates/provider-atspi/src/timeout.rs:38-39`). A compound operation exceeds 1 s only when several of its calls add up to it, or when one of them timed out. A timed-out call is already reported through the registry.
- `AppTimeouts` (`timeout.rs:155-239`) is the provider's per-application registry, keyed by bus name. It holds:
  - a `Transitions` latch;
  - what enumeration learned about each application (name, pid).

  `get_nodes` prunes it against the registry's applications at each enumeration (`lib.rs:252`, `timeout.rs:180-195`). A timeout warns once per application instance (`:197-238`).

**AT-SPI: window-state reads.**

- Two places discard the window manager's error:
  - `LazyNodeData::resolve_window` discards the lookup error (`node.rs:1731-1736`);
  - `resolve_is_active_window` discards the error of `is_active` (`:1759-1762`).
- `resolve_window_state` records a failed state read at debug, with a bare `%err` and `window = %wid`, although §11 reserves `window` for a description (`:1767-1770`).
- All four attributes read `False` when this fails (`:2013-2028`), as `window-state` requires (`openspec/specs/window-state/spec.md:64`).
- The two Wayland window managers fail differently:
  - A generic Wayland compositor answers every window-manager call with `CapabilityUnavailable` (`crates/platform-linux-wayland/src/window_manager/mod.rs:107-116`, `crates/platform-linux-wayland/src/capabilities.rs:138-151`).
  - The PlatynUI compositor returns `OperationFailed` when it finds no window (`crates/platform-linux-wayland/src/window_manager/platynui_ipc.rs:72-84`).

**AT-SPI: popups under their application.**

- A node directly under its application is a top-level window (`is_window_surface`, `node.rs:295-297`) unless it is a transient popup, which the provider recognizes only by its role: `PopupMenu`, `Menu` or `ToolTip` (`is_transient_popup`, `:304-306`).
- A top-level window's bounds come from the window manager (`extents.rs:315-353`), and the node gets the window patterns and the window-state attributes.
- A popup's bounds come from the platform's popup list instead: it is matched by its own size against each listed popup's surface or visible rectangle (`match_listed`, `extents.rs:383-414`), and its descendants count from the rectangle it matched.
- The provider already reads that list to tell whether a node is a window of its own (`matches_listed_popup`, `node.rs:336-351`), at most once per query and process (`listed_popups`, `:1855-1876`). Reading it needs only the window manager and the process ID, not the node's classification (`:1821-1824`).
- The X11 popup list holds the process's viewable override-redirect windows of a popup type that carry its `_NET_WM_PID` (`crates/platform-linux-x11/src/window_manager.rs:477-484`). The PlatynUI compositor lists its popup surfaces (`compositor-popup-geometry`).
- **Measured on the X11 lane** (task 1.1, and by hand in a RobotCode session):
  - GTK 3 exposes an open context menu as a `Window` named `""` directly under the application, with the menu `context-menu` inside it.
  - That node reports the AT-SPI layer `Window`, not `Popup`, and its toolkit extents are `(102,416,146,108)`.
  - The fixture's process has two managed windows besides it: the main `Frame` and the `Dialog` `dialog-modeless`. The X11 lookup cannot tell the menu from them and fails, so its bounds are substituted.
  - On the compositor the lookup finds no window either (`no matching window found for pid=…, title="", size=(175, 132)`).

**Tests today.**

- `provider-atspi`:
  - `src/test_log.rs` captures records at debug (`logged`, `at_level`, `warnings`). It is used by the tests of `timeout.rs` (`:275-422`), `extents.rs` and `lib.rs`.
  - `extents.rs` has a stub window manager that fails on demand (`:473-539`).
- `platform-linux-x11`:
  - `x11util.rs` has a capture for warnings only (`:124-149`).
  - The tests of `window_manager.rs` exercise pure functions. X11 calls are passed in as closures, as in `skips_as_own` (`:697-713`) and `OwnershipCell` (`:749-775`), and a set of test atoms stands in for a real server (`:1670-1691`). The window choice (`:1440-1529`) and bare mode (`:1581-1668`) have test modules of their own.
  - The only tests against a real `Xvfb` are the ignored PID-namespace tests (`tests/pidns_tests.rs`, `just test-x11-pidns`).

**Assumed.**

- The X11 lane's window manager, icewm (`scripts/startxsession.sh:44`, `:75`), advertises `_NET_CLIENT_LIST`, `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`. Inferred from the logging-concept verification (task 6.2), whose X11 lane showed no PlatynUI warning.
- No lane application is slow three times. Inferred from the same run, and confirmed by task 1.1.
- The open GTK 3 context menu is in the platform's popup list, with the size its node reports, on X11 and on the compositor. GTK 3 makes it an override-redirect popup window with `_NET_WM_PID` on X11 and an `xdg_popup` on Wayland, and the provider already matches GTK 3's menu popups by size (`atspi-element-geometry`). Task 7.2 confirms it on both.
- Avalonia's `PopupRoot` is listed the same way, so decision 10 covers it too. `add-avalonia-test-app` verifies it.

Task 1.1 refuted one assumption of the first plan: a lane fixture *does* have a top-level node that the X11 lookup cannot find, GTK 3's context menu (decision 10).

## Goals / Non-Goals

**Goals:**

- None of the sites in the proposal warns in a healthy X11, bare X11 or compositor run, however many runtimes, polls and reads the run makes. The only warnings left in the three lanes are the ones a test provokes on purpose: `egui/pointer_monitors.robot` aims at a gap between two monitors, and `pointer-motion` requires that fallback to warn.
- GTK 3's context menu is placed as a popup, not looked up as a window.
- Every warning that remains names its subject and its consequence, and fires once per process and display, or once per episode.
- Every failure stays traceable at debug, with what was tried.
- Every decision can be tested with log capture, without an X server or an accessibility bus.

**Non-Goals:**

- **The substitution warning** (`extents.rs:148-158`). It stays as `wayland-compositor-detection` requires, for top-level windows the window manager cannot answer for. Decision 10 keeps popups under their application from reaching it; Avalonia's `PopupRoot` is an open question.
- **The window mode decision.** Managed for a window manager and for a check that cannot be made, bare for none, fixed per runtime, as `33339ae9` defined it.
- **The window choice.** `choose_window` keeps its order: title, unique size, screen position.
- **Caching window lookups.** That would change liveness: a window that appears or is re-created has to be found by the next read.
- **More EWMH hints** in the check, such as `_NET_CLIENT_LIST_STACKING` for the hit-test or `_NET_WM_STATE` for window state (decision 2).
- **Warnings outside the A1 list:**
  - the per-runtime RANDR warning (`lib.rs:102`) and the per-instance X-Resource warning (`window_manager.rs:757-763`), which fire only where the server lacks the extension;
  - the X11 connect errors (`x11util.rs:111`, priority B "when touched");
  - the Inspector's slow-call warning (`apps/inspector/src/model/tree_data.rs:430`, priority B "when touched"). The new requirement binds it once it is changed.
- **Error wrapping outside the lookup:**
  - the AT-SPI wrapper that labels a window-manager failure a D-Bus error (`node.rs:760`). It shapes errors and is not about logging;
  - JAB's discarded lookup errors (`crates/provider-java-jab/src/node.rs:1281`, `:1321`), which are Windows and not in A1.
- **The AT-SPI functional bugs** the review found: role memoization, and `Rect(0,0,0,0)` extents.
- **Renaming** `AppTimeouts`, and a sweep over field names in records this change does not touch. The triage dropped that sweep.

## Decisions

### 1. The EWMH check returns a finding, and one reporter records it once per process for each display

`check_ewmh_wm_support` stops logging and returns what it found:

- a window manager, with its name and the hints it does not advertise (none when it advertises all);
- no window manager, with the reason:
  - no `_NET_SUPPORTING_WM_CHECK`;
  - a check window that does not point back to itself;
- a check that could not be made, with its error.

`window_mode` takes the finding instead of today's `Result<bool, _>` and decides as today: managed mode for a window manager and for a check that could not be made, bare mode for none. The bundle factory hands the finding to one reporting function in `window_manager.rs`, which replaces `lib.rs:106-111`. The reporter does four things:

- **Info: the window mode.** The first time a display shows a mode, the reporter records it at info:
  - managed mode: `EWMH window manager detected`, with `display` and `wm`, as today (`:1332`);
  - bare mode: that no window manager runs on the display and that windows are found and operated through the X server, with `display` and `reason`.

  The bare-mode record does not list what bare mode cannot do. Those operations say so with their own error when they are called (*A capability that is not there says so once*).
- **Warnings: two findings.**
  - missing hints: `display`, `wm`, `missing`. The message says that the window manager does not advertise these EWMH hints, and that the window operations that use them may have no effect;
  - a check that could not be made: `display`, `error`. The message says that PlatynUI could not tell whether a window manager runs and assumes one, so window operations may fail.
- **Later runtimes.** A display that shows the same record again gets it at debug.
- **The record of what was reported.** "Already reported" is a process-wide set of pairs of display and record. It sits beside the process-wide atom cache: a `Transitions` that is never told of a recovery, or a plain set.

*Alternatives rejected:*

- **Warn about bare mode once per display** (this change's first plan, written before `33339ae9`). Bare mode is a supported setup with a lane of its own, and nothing is lost where a test does not need the missing operations. Those operations fail by name when they are called, which is the report *A capability that is not there says so once* asks for. A warning when the runtime is created would make every healthy run of the bare lane unhealthy.
- **Keep the warnings in the check and drop `lib.rs:109-110`** (the review's proposal). The once-per-process guard would then be needed at several sites: in the check, and for the error in the factory. The check would also stay untestable without an X server.
- **A process-wide `Once`.** A second display would stay silent.
- **An episode latch with recovery.** The check runs only when a runtime is created, so an episode could end only at a later creation, which no test run produces. The set reports the same with less.
- **Warn about missing hints or a failed check at the first window operation instead,** as *A capability that is not there says so once* does for other capabilities. On X11 the AT-SPI provider asks the window manager for every top-level window's bounds, so the window manager matters with the first query that reaches a window. Moving the report would add a latch to the hottest path for the same outcome.

### 2. `_NET_WM_PID` is not a window-manager hint, and missing hints are one warning

- The checked hints are the ones PlatynUI needs from the window manager, and they are checked in managed mode only. In bare mode no window manager is there to advertise them.
  - `_NET_CLIENT_LIST`, for the window lookup;
  - `_NET_ACTIVE_WINDOW`, for activation and `IsActive`;
  - `_NET_CLOSE_WINDOW`, for Close Window.
- A pure function computes the missing hints from the supported atoms and the atom cache. The existing test atoms can drive it.
- `_NET_WM_PID` is a property that applications set on their own windows, and the lookup reads it regardless, in both modes. `java-provider-linux` treats it the same way (`openspec/changes/java-provider-linux/design.md:80`).
- A `_NET_SUPPORTED` that cannot be read (request or reply error) is recorded at debug and does not count as "every hint missing". The check cannot tell, and a warning on a transient error would fire in a healthy session. A `_NET_SUPPORTED` that is absent or empty does count, because then the window manager advertises nothing.

*Alternatives rejected:*

- **Extending the list.** New hints would add warnings on window managers that were never checked against the lanes. A later change can add them together with a lane check.
- **One warning per missing hint,** as today: one condition, up to three warnings.

### 3. A failed window lookup is returned and recorded at debug with what it tried

- The part of `find_xid_for_pid` after the X11 reads (`:196-207`) becomes a small function of the PID, the candidate windows, the node's hints and the numbers of windows looked at. No candidate is an error with a debug record. Otherwise `choose_window` decides, unchanged. The X11 reads stay in `find_xid_for_pid`.
- `choose_window` has been a pure function with its own tests since `33339ae9`. This change neither moves it nor alters its order.
- It writes two debug records:
  - no candidate: `no X11 window found for the process`, the form `.github/instructions/logging.instructions.md:88-89` already shows. Its fields are `pid`, `windows` (the windows looked at: the window manager's clients in managed mode, the X server's top-level windows in bare mode) and `without_pid` (those that set no `_NET_WM_PID`, which the lookup skips silently today);
  - several candidates and nothing decides: `several X11 windows belong to the process and none matches the element`, with `pid`, `candidates` (the window ids), and the hints compared: `name`, `size` and `position`.
- The debug record of a resolved window (`:206`) stays.
- The error values stay as they are.
- The consumers' reports stay the only ones above debug:
  - the substitution warning, once per window and episode;
  - the error of a window action;
  - a frame the picker skips;
  - the debug record of a window-state read (decision 7).

*Alternatives rejected:*

- **A latch in the X11 window manager that warns once per window or PID.** The window manager does not know what a failure means to its caller: for the picker it is normal, for bounds the provider already warns, and for an action the error reaches the user. A second once-per-window warning would only double the provider's.
- **Caching the resolved window.** It changes liveness and is not a logging question (Non-Goals).

### 4. The error for an element without a process ID says so

- The first step of `resolve_window` returns an `OperationFailed` with the operation `resolve X11 window by PID`, like the no-window error (`:198-201`), and the details *the element's application has no process ID to look its window up by*. The three lookup failures then read alike, and none names an internal type.
- Nothing new is logged. The substitution warning already prints the error, and the triage chose this text over a new record in `identity.rs`.
- The step becomes a small function of the node, tested with the process-ID test nodes (`window_manager.rs:1361-1438`).

### 5. One threshold, debug per slow operation, and a warning once per application episode

- **The threshold.** It is one constant in `timeout.rs`, next to the call budgets, and equals `TIMEOUT_CALL`: an operation that takes longer than one call's whole budget is slow. Two sites measure, and both hand their elapsed time to the registry, which alone compares it with the threshold:
  - a node's child list, including the popup checks (`node.rs:449-487`);
  - an application's resolution (`lib.rs:334-347`).

  The literal disappears from both sites, and so does the per-node warning.
- **Debug per slow operation.** Every slow operation is a debug record with `bus_name`, `call` (`Accessible.GetChildren`, or `resolve application`), `elapsed_ms` and `threshold_ms`.
- **The warning.** An application instance's third slow operation warns: *application answers AT-SPI calls slowly; queries that include it are slow*. The warning carries `application` and `pid` where enumeration learned them, `bus_name`, `call`, `elapsed_ms` and `threshold_ms`. Later slow operations are debug.
- **The count.** Three slow operations per instance, counted whether or not they came one after another.

*Alternatives rejected:*

- **Warn on the first slow operation** (the review's proposal). `dev-docs/logging.md` §3 rules it out: a single slow call depends on machine load, and a loaded CI runner would warn in a healthy run.
- **Count only consecutive slow operations.** Think of an application whose one big table is slow on every query while its other reads are fast. It would never warn, although every query that includes it loses time. That is the case the review names (a large LibreOffice tree).
- **A threshold independent of `TIMEOUT_CALL`.** That would be two numbers to keep in step, without a reason for them to differ.

### 6. The per-application registry keeps slowness, and slowness gives way to timeouts

- For each bus name, `AppTimeouts` records in its per-application entry the number of slow operations and whether the application is in a timeout episode. `platynui_core::diagnostics::Transitions` needs no new method.
- The count is updated under the registry's lock, so when several threads report at once, exactly one of them warns. `Transitions::failed` gives timeouts the same guarantee.
- While an application is in a timeout episode, its slow operations are debug and do not count. A timeout after a slow warning still warns, because it adds a consequence: elements are missing.
- `retain` at each enumeration forgets the instances that left the bus. It records the end of a slow episode once at debug, like the end of a timeout episode.
- The registry keeps its name, and its doc comment says that it keeps slowness too.

*Alternatives rejected:*

- **One latch for both conditions** (the review's "one user-facing signal per application"). An application first reported as slow would then never say that its elements are missing once its calls time out. Each consequence deserves its own warning. Slowness after a timeout adds nothing, and stays debug.
- **A separate registry.** The subject, the key, the pruning and what enumeration learned are all the same.

### 7. Window-state reads that fall back to `False` are recorded at debug, except for an unavailable capability

- One helper looks the window up and asks whether it is active. `resolve_window`, `resolve_is_active_window` and `resolve_window_state` all use it (`node.rs:1731-1770`). It takes the window manager, the node and a closure that describes the node, so a unit test can drive it with a stub window manager.
- It writes three debug records:
  - the lookup fails: `window manager cannot find this top-level window; IsActive, IsMinimized, IsMaximized and IsTopmost read False`. Its fields are `window` (the description of `dev-docs/logging.md` §13), `bus_name`, `path` and `error`;
  - `is_active` fails: `window manager cannot say whether this window is active; IsActive reads False`, with `window`, `window_id` and `error`;
  - the state read fails: the existing record at `:1769` keeps its level. Its fields are brought in line with §11: `error = %err`, the id as `window_id`, and the description as `window`.
- A `PlatformError::CapabilityUnavailable` is not recorded. A generic Wayland compositor answers every call that way, and `window-state` already defines the value as `False`. In bare X11 mode the state read succeeds (normal, not topmost), so nothing is recorded there either.
- The description is built inside the macro's fields, so only when debug is enabled (§12).

*Alternatives rejected:*

- **Warn once per window.** Windows the window manager cannot find are normal in some sessions (withdrawn frames, popups exposed as frames), and the value read does not change.
- **Also record `CapabilityUnavailable`.** That would add a record on every read, restating what the compositor identification record already says.

### 8. Tests are placed by what they touch

- **X11.** A `#[cfg(test)]` log capture like the AT-SPI one, and unit tests of four things: the missing hints, the reporter, the lookup's decision, and the process-ID error. None of them needs an X server, so `just test` runs them everywhere. The existing tests of `choose_window` and of bare mode stay green unchanged.
- **AT-SPI.** Registry tests next to the timeout tests, tests of the window-state helper with a stub window manager, and tests of decision 10's recognition with the geometry sources `extents.rs` tests already use.
- **Real provider:** the X11, bare X11 and compositor lanes, with their warnings inspected. The bare lane creates one runtime per suite, on one display, in one process, so it also shows that the window mode is recorded once without a check by hand.

  No new ignored `Xvfb` test is added. The X11 reads do not change, and a new ignored binary would need a recipe of its own.
- **One Robot Framework test**, for decision 10: in `tests/acceptance/gtk3/catalog.robot`, the open context menu's node under the application has no `@IsActive`. No keyword changes, so the logging parts need none; the lanes are their real-provider check.

### 9. The spec delta adds four requirements and modifies one

- The four requirements are ADDED to `diagnostic-logging`. The existing requirements on levels, log-or-return, once per episode and capabilities that are not there already forbid what this change removes. The added ones state the new promises concretely, and none of the existing requirements has to be carried in full text.
- *A popup is placed where the platform shows it* of `atspi-element-geometry` is MODIFIED for decision 10. Its existing scenarios stay as they are.
- Three of them are narrower than the rest:
  - the window-state requirement names the AT-SPI provider, because JAB discards its errors the same way and is not part of this change;
  - the error-text sentence of the lookup requirement names X11, because the PlatynUI compositor's lookup error has its own wording;
  - the window-mode requirement names X11, the only platform with a window mode. For bare mode it points to *A capability that is not there says so once* instead of restating it.
- `skip_specs` was rejected. The log is user interface (`dev-docs/logging.md` §1), and this change alters what users see there, including new warnings and a new info record.

### 10. A node under its application that matches a listed popup is a popup

Added after task 1.1, by the maintainer's decision to make the lanes warning-free here rather than in a later change.

- **The rule.** A node directly under its application, in none of the popup roles, is a popup when its size matches a popup the platform lists for its process. The match is the one placement already uses (`match_listed`): the node's own size against each listed popup's surface or visible rectangle, within 2 px.
- **What follows.** The provider treats such a node as it treats a transient popup today:
  - it is not a top-level window, so the window manager is not asked for it;
  - it offers no window patterns and no window-state attributes;
  - its bounds and its descendants' placement come from the listed popup, through the existing popup path of `extents.rs`.
- **One decision, two users.** A pure function in `extents.rs` decides whether a node matches a listed popup. The node calls it with the popup list, and its tests call it with geometry sources that answer directly.
- **When it is read.**
  - The node reads its verdict once and keeps it, like its popup layer (`node.rs:311-319`). A node lives as long as one enumeration, and a popup's accessible is new each time it opens.
  - The list itself is read at most once per query and process, through `listed_popups`.
  - The read needs the window manager and the process ID only, so it does not depend on the classification it decides.

*Alternatives rejected:*

- **The role.** Treating a `Window` named `""` as a popup decides from the role, which `element-visible-area` and this provider avoid, and it would miss Avalonia's `PopupRoot`, a `Frame`.
- **The AT-SPI popup layer.** GTK 3 reports the layer `Window` for its context-menu window (measured).
- **Matching only after the window-manager lookup fails.** With a single window in the process the X11 lookup succeeds, takes that window, and gives the menu its bounds. The menu would also keep its window patterns, and auto-activation could re-stack it mid-interaction.
- **Matching the position as well.** Wayland toolkits report window-relative positions. Matching by size is how the provider matches popups elsewhere, and the match is near-exact.

## Risks / Trade-offs

- **[A slow application warns later than today]** → It warns on the third slow operation instead of the first. For an application that is slow on every query, that is the third query. A single stall stays visible at debug, with `native_log_level=debug`.
- **[A loaded CI runner still reaches three slow operations of one application]** → Then the run did lose time, and the warning names the application. The count and the threshold are named constants, and the check of the lanes' warnings shows whether they fire.
- **[Fewer warnings hide a real lookup problem]** → The consumers still report once. The substitution warning prints the lookup's error, and an action fails with it. Every lookup stays in the debug log, with its PID and its candidates.
- **[A user expected a window manager, and none is detected]** → No warning says so any more. The operations that need one fail naming that no window manager runs on the display, and the mode is in the info record with `native_log_level=info`.
- **[A real window has the size of an open popup of its process]** → Decision 10 would take it for a popup, place it from the popup list and drop its window patterns. That needs a window and an open popup of one process whose sizes agree within 2 px; no fixture has such a pair. The verdict is per node, so the next enumeration decides again once the popup is closed.
- **[A popup is read before the platform lists it]** → Its node stays a window for its life, as it is today, with the substitution warning once. A query finds an opened popup after the toolkit has shown it, so the window system lists it by then; the lanes would show the warning otherwise.
- **[Every top-level costs one popup-list read per query]** → Only once per process and query, and only for nodes directly under an application that are in no popup role. On X11 that is one `QueryTree` plus a few property reads per root window, which hit-test and `IsInView` already pay.
- **[Avalonia's `PopupRoot`]** → See Open Questions.
- **[The process-wide set of reported records grows]** → It is bounded by the number of displays times three: the mode, missing hints, a failed check.
- **[Process-wide state in unit tests]** → nextest runs every test in its own process. The tests also use distinct display names, so a plain `cargo test` is safe too.
- **[`java-provider-linux` edits `window_manager.rs` too]** → It edits different functions. Whichever change lands second rebases.
- **[The healthy-lane check stays manual]** → By the maintainer's decision in the logging concept (no lane-report tooling), the tasks run `robotcode results log` after each lane.

## Migration Plan

- **Behavioral:**
  - in the log, plus one error text;
  - GTK 3's context-menu window, and any other popup under its application that the platform lists, is placed as a popup and loses the window patterns and window-state attributes it should never have had.

  No keyword, API or configuration changes. The tests and docs are additive.
- **Native rebuild:** yes. Both crates are linked into `packages/native`, the CLI and the Inspector. The lane recipes rebuild the native package themselves.
- **Sequence:**
  1. Record the lanes' warnings before the change.
  2. The tests, which fail to compile or fail.
  3. The X11 platform.
  4. The AT-SPI provider, with decision 10.
  5. The docs.
  6. The verification: unit tests and the three Linux lanes.
- **Order with other changes:**
  - before `add-avalonia-test-app`'s X11 popup checks (its task 2.4), or together with them;
  - independent of `java-provider-linux`, apart from a rebase;
  - independent of `add-niri-cosmic-window-backends`, whose window lookups follow the lookup requirement of this change.
- **Rollback:** revert. The X11 commit and the AT-SPI commit revert independently.

## Open Questions

- **Avalonia's `PopupRoot` on X11.** Since `atspi-application-level`, it is a `control:Frame` under the application level (`openspec/changes/add-avalonia-test-app/design.md:266-270`).
  - Decision 10 treats it as a popup when the platform lists it with the size its node reports. That is *assumed*: no lane runs Avalonia yet.
  - If it is not listed, it stays a top-level window: with a modeless dialog open, its ambiguous lookup is debug and the substitution warning fires once per popup; with the main window alone, the lookup takes the main window and the bounds are wrong.

  `add-avalonia-test-app` verifies which of the two holds before it relies on a warning-free X11 run. The answer changes neither this change's specs nor its tasks.
