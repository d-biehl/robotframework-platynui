# Tasks

The change is Linux-only and about the log. No keyword changes, so there is no Robot Framework test. Rust unit tests with log capture come first, and none of them needs an X server or an accessibility bus. The real providers are checked on the X11, bare X11 and compositor lanes, whose warnings are inspected.

## 1. Before the change

- [x] 1.1 Record the Linux lanes' warnings before the change. Run `just headless=true test-acceptance-x11`, then `uv run --no-sync robotcode results log --level WARN --execution-messages`. Then do the same with `just headless=true test-acceptance-x11-bare` and with `just headless=true test-acceptance-compositor`. Note here, for each lane:
  - the result;
  - every WARN or ERROR that comes from PlatynUI. The bare X11 lane is expected to show the two window-manager warnings for every suite; the other two lanes none (logging-concept task 6.2).

  Verify: all three results are recorded here, so that 7.2 can compare against them.

  Recorded 2026-12-07 at `f20c8891`. All three lanes are green, with one test skipped in each. Their PlatynUI warnings:
  - **x11** (151 tests): 23× `could not tell the windows of a PID apart` and 1× the substitution warning, all from the two context-menu tests of `gtk3/catalog.robot`. GTK 3 exposes the open context menu as a `Window ""` directly under the application, so the provider asks the window manager for its geometry, and the lookup cannot tell it from the process's other window. 2× `pointer target is on no monitor` from `egui/pointer_monitors.robot`, which aims at a gap between two monitors on purpose (spec `pointer-motion`).
  - **x11-bare** (150 tests): the same, plus both EWMH warnings for each of the 36 runtimes.
  - **compositor** (153 tests): 1× the substitution warning, from the same GTK 3 context menu (`resolve window via control socket: no matching window`).

## 2. Tests first — X11 platform (`crates/platform-linux-x11`)

- [x] 2.1 Add `src/test_log.rs`, declared `#[cfg(test)]` in `src/lib.rs` next to the other modules. It captures records at debug without colours and offers `logged`, `at_level` and `warnings`, like `crates/provider-atspi/src/test_log.rs`. `tracing-subscriber` is already a dev-dependency. Verify: `just test-crate platynui-platform-linux-x11` compiles and stays green.
- [x] 2.2 In the tests of `src/window_manager.rs`, test the missing-hints function with `test_atoms()` (`:1670-1691`, design decision 2):
  - a supported list with `_NET_CLIENT_LIST`, `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`, but without `_NET_WM_PID`, misses nothing (spec: *`_NET_WM_PID` is not a window-manager hint*);
  - a list with only `_NET_CLIENT_LIST` misses `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`, in that order (*Missing hints are one warning*);
  - an empty list misses the three hints and never `_NET_WM_PID`.

  Verify: the tests fail to compile before 4.1.
- [x] 2.3 In the same module, test the reporter of design decision 1 with `logged`. Findings are passed in, and every test uses display names of its own, because what was reported is process-wide:
  - no window manager, reported twice for `:71`: no warning, one info record that names `:71`, the reason, and that windows are found and operated through the X server. The second report is debug (spec *A display without a window manager adds no warning*);
  - no window manager for `:72` and for `:73`: one info record each (*Each display is recorded on its own*);
  - a check that could not be made for `:74` (an `OperationFailed` error), reported twice: exactly one warning, which names `:74`, the error, and that a window manager is assumed. The second report is debug (*A check that cannot be made is warned about once*);
  - a window manager without `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`, reported twice for `:75`: exactly one warning, which names the window manager, `:75` and both hints (*Missing hints are one warning*);
  - a window manager with every hint on `:76`: no warning, and the info record of the detected window manager;
  - a window manager whose `_NET_SUPPORTED` could not be read, on `:77`: no warning and one debug record.

  Also test that `window_mode` decides from the finding as today: a window manager and a check that could not be made give managed mode, no window manager gives bare mode. The existing tests in `mod bare_mode` (`:1581-1668`) move to the finding type and keep their meaning.

  Verify: the tests fail to compile before 4.1.
- [x] 2.4 Test the lookup's decision of design decision 3, with the candidate windows and the node's hints passed in:
  - no candidate, looked up ten times: ten errors that name the PID and say that no window belongs to it, no warning or error in the log, and ten debug records with `pid`, `windows` and `without_pid` (spec *A window lookup that finds no window adds no warning*);
  - two candidates that `choose_window` cannot tell apart (neither title matches, equal sizes, no screen position): an error saying that none of the process's windows matches the element, one debug record naming the PID, both window ids and the hints compared, and no warning (*Several windows that match none are named at debug*);
  - one candidate is taken without a record above debug.

  The order of the choice stays covered by the existing tests in `mod window_choice` (`:1440-1529`), which stay green unchanged.

  Verify: the tests fail to compile before 4.2. Together with `a_window_that_keeps_failing_is_reported_once_across_reads_and_rebuilt_nodes` in `crates/provider-atspi/src/extents.rs:698-710`, which stays green, they cover *The bounds of a window that cannot be found are warned about once*.
- [x] 2.5 In the `process_id` test module (`src/window_manager.rs:1361-1438`), test the lookup's first step (design decision 4):
  - A node without a positive `ProcessId`, whose ancestors have none either, fails. The error says that the element's application has no process ID to look its window up by, and does not contain `UiNode`. The captured log has no warning (spec *An element whose application has no process ID says so*).
  - A node below an application with a process ID yields that process ID.

  Verify: the first test fails before 4.3.

## 3. Tests first — AT-SPI provider (`crates/provider-atspi`)

- [x] 3.1 In the tests of `src/timeout.rs`, next to the timeout tests (`:275-422`), test slowness in the registry (design decisions 5 and 6). Elapsed times are passed in, just above and exactly at the threshold, and the existing `gedit()` registry (`:289`; `:1.7`, `gedit`, pid 4711) is the application:
  - One slow operation gives no warning, and one debug record with `bus_name`, `call` and `elapsed_ms`. An operation exactly at the threshold gives no record (spec *A single slow operation stays at debug*).
  - Ten slow operations give exactly one warning, at the third. It names `application="gedit"`, `pid=4711` and `bus_name=:1.7`, and says that queries that include the application are slow. The other nine are debug records (*An application that stays slow is named once*).
  - When `retain` drops `:1.7`, one debug record ends the episode. Three slow operations of a new instance then warn again (same scenario).
  - Two applications with two slow operations each give no warning (*Slow operations of different applications are not added up*).
  - A timeout of `:1.7` through the existing `time_out` helper, then three slow operations: exactly one warning, the timeout's, and three debug records for the slow operations (*An application that times out is not warned about again for being slow*).
  - A slow warning, then a timeout: two warnings (design decision 6).

  Verify: the tests fail to compile before 5.1.
- [x] 3.2 Test the window-state helper of design decision 7 with a stub window manager like the one in `src/extents.rs:473-539`. If both test modules need it, move it into a shared `#[cfg(test)]` module:
  - A lookup that fails with `OperationFailed` gives `IsActive` `False` and one debug record. The record names the window's description, `bus_name`, `path` and the error. There is no warning (spec *A False from a window that cannot be found can be told apart*).
  - A lookup that succeeds while `is_active` fails gives `False`, and a debug record naming the window, `window_id` and the error (*A window whose activity cannot be read*).
  - A lookup that fails with `CapabilityUnavailable` gives `False` for `IsActive` and `IsMinimized`, and no record (*A window manager without window management adds no record*).
  - A window manager that answers everything gives no record for any of the four attributes (*A window the window manager answers for adds no record*).

  Verify: the tests fail to compile before 5.3.
- [x] 3.3 In the tests of `src/extents.rs`, test the recognition of design decision 10 with the geometry sources they already use:
  - a node whose toolkit extents are `(102,416,146,108)` matches a listed popup with that visible rectangle. As a popup, its bounds are `(102,416,146,108)` and the window manager is not asked (spec *A node under its application that matches a listed popup is placed from the list*);
  - a node whose size matches no listed popup, and a node without a popup list, do not match, and as top-level windows they get their bounds from the window manager (*A window under its application that matches no listed popup stays a window*).

  Verify: the tests fail to compile before 5.4.
- [x] 3.4 In `tests/acceptance/gtk3/catalog.robot`, add a test for the open context menu (spec *A GTK 3 context menu under its application is no window*): open the context menu of `label-basic` as the context-menu tests do, then read the node under the application that holds `context-menu` and check that it has no `@IsActive`. Close the menus in the teardown. Follow the `robot-test-style` skill. Verify: the test fails on the X11 lane before 5.4.

## 4. X11 platform

- [x] 4.1 Implement design decisions 1 and 2 in `src/window_manager.rs` and `src/lib.rs`:
  - `check_ewmh_wm_support` returns the finding instead of logging, and `window_mode` takes the finding and decides as today.
  - The checked hints are `_NET_CLIENT_LIST`, `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`, checked in managed mode only, and a pure function computes the missing ones.
  - A `_NET_SUPPORTED` that cannot be read is recorded at debug and misses nothing.
  - The reporter keeps a process-wide set of reported pairs of display and record. It records the window mode at info the first time (managed with the window manager's name, bare with the reason), warns about missing hints and a check that could not be made the first time, and records every later report at debug.
  - `create_x11_bundle` calls the reporter instead of `lib.rs:106-111`, and passes the finding to `window_mode` (`:112`).
  - The warnings at `window_manager.rs:1304`, `:1316` and `:1350` are gone. The messages and fields follow `dev-docs/logging.md` §11.

  Verify: 2.2 and 2.3 pass, and the tests in `mod bare_mode` stay green.
- [x] 4.2 Implement design decision 3:
  - Move the part of `find_xid_for_pid` after the X11 reads (`:196-207`) into a function of the PID, the candidate windows, the node's hints and the numbers of windows looked at. `choose_window` stays as it is.
  - While gathering the candidates (`:180-194`), count the windows looked at and those without `_NET_WM_PID`, in both modes.
  - Replace the warnings at `:197` and `:204` with the debug records of the decision.
  - Leave the error values and the debug record of a resolved window (`:206`) as they are.

  Verify: 2.4 passes.
- [x] 4.3 Implement design decision 4. The first step of `resolve_window` (`:996-997`) returns the `resolve X11 window by PID` error that says the element's application has no process ID. Verify: 2.5 passes, `just test-crate platynui-platform-linux-x11` is green and `just clippy` is clean.

## 5. AT-SPI provider

- [x] 5.1 Implement design decisions 5 and 6 in `src/timeout.rs`:
  - The slow threshold is a constant equal to `TIMEOUT_CALL`, and the count of three is a constant next to it.
  - `AppTimeouts` gets an entry point that takes a measured operation (bus name, call, elapsed time) and alone compares the time with the threshold.
  - Each application's entry records its slow count and whether it is in a timeout episode, both updated under the registry's lock.
  - The third slow operation of an instance warns; every other slow operation is debug, and a slow operation during a timeout episode is debug and not counted.
  - `retain` records the end of a slow episode once at debug.
  - The module's table and the doc comment of `AppTimeouts` say that the registry keeps slowness too.

  Verify: 3.1 passes and the existing timeout tests stay green.
- [x] 5.2 Hand both measurements to the registry:
  - `children()` in `src/node.rs` (`:449-487`) reports with the call `Accessible.GetChildren`. The per-node warning and its literal `1000` are gone, and the trace record stays.
  - `get_nodes` in `src/lib.rs` (`:334-347`) reports with the call `resolve application`. The literal and the debug record there are gone.

  Verify: `just test-crate platynui-provider-atspi` is green, and `grep -n "as_millis() > 1000" crates/provider-atspi/src` finds nothing.
- [x] 5.3 Implement design decision 7 in `src/node.rs`:
  - One helper serves `resolve_window`, `resolve_is_active_window` and `resolve_window_state` (`:1731-1770`), with the debug records of the decision.
  - `CapabilityUnavailable` is not recorded.
  - The state record at `:1769` gets the fields `error`, `window_id` and `window`.
  - Every description is built inside the macro's fields.

  Verify: 3.2 passes, `just test-crate platynui-provider-atspi` is green and `just clippy` is clean.
- [x] 5.4 Implement design decision 10:
  - In `src/extents.rs`, a pure function decides whether a node matches a listed popup, on top of `match_listed`.
  - In `src/node.rs`, a node directly under its application, in none of the popup roles, is a transient popup when it matches a popup of `listed_popups`. It reads that verdict once and keeps it, like its popup layer, and the read does not depend on its own classification.
  - `is_window_surface` and the geometry sources then treat it as a popup, so it is not looked up through the window manager and offers no window patterns or window-state attributes.
  - The doc comments of `is_window_surface` and `is_transient_popup` say what makes a node a popup.

  Verify: 3.3 passes, `just test-crate platynui-provider-atspi` is green and `just clippy` is clean. 3.4 is checked with the lanes in 7.2.

## 6. Documentation

- [x] 6.1 Update `dev-docs/logging.md`:
  - §5:
    - add a row to the table of subjects: an AT-SPI application that stays slow. Its subject is the application instance, keyed by its bus name; the provider owns the registry, and the episode ends when the instance leaves the bus. Say what "stays slow" means there: three slow operations;
    - add the X11 display's window mode and window-manager findings to the examples of *Once per process*, as once per display.
  - §19: map the four new requirements of `diagnostic-logging` to the sections that explain them.

  Keep the prose explanatory and normative, with no counts of findings. Verify: every new requirement in `specs/diagnostic-logging/spec.md` appears in §19.
- [x] 6.2 Update `dev-docs/platform-linux.md`:
  - §1, *Initialization* (`:82-85`): add the EWMH check, that it decides the window mode, the three hints it checks in managed mode, and that the mode is recorded at info and each finding is warned once per display;
  - §3:
    - *Two window modes* (`:264-284`): the window mode is recorded at info once per display; a display without a window manager is not warned about, and a check that cannot be made is;
    - *Finding an application's windows* (`:286-309`): a failed window lookup is returned and recorded at debug with the process ID and the candidates; `_NET_WM_PID` is read from the candidate windows and is not a hint the window manager has to advertise;
    - *Managed mode*, window state (`:354-356`): a window-state attribute that reads `false` because the window cannot be found is recorded at debug;
  - §2, *Element geometry* (`:131-191`): a node directly under its application is a popup, not a window, when its size matches a popup the platform lists for its process, as GTK 3's context-menu window does.

  Keep it as short as the neighbouring bullets. Verify by reading both sections against the spec.
- [x] 6.3 In `openspec/changes/archive/2026-09-27-logging-concept/review-findings.md`, extend the Status lines of the eight entries of follow-up A1 (`:139`, `:144`, `:149`, `:190`, `:203`, `:213`, `:252`, `:257`), following the file's own convention: each says that `x11-atspi-healthy-run-warnings` implements it. Verify: `grep -n "follow-up A1\|ride-along A1" openspec/changes/archive/2026-09-27-logging-concept/review-findings.md` shows each of the eight with its new status.

## 7. Verification

- [x] 7.1 Run `just check` and `just test`, then `just build-native`. `just build-native` comes last, because a plain `uv run` inside `just check` can replace the native module with a build that links no providers, and 7.2 needs the real build. Verify: everything is green.
- [x] 7.2 Run the three Linux lanes, each followed by `uv run --no-sync robotcode results log --level WARN --execution-messages`:
  - `just headless=true test-acceptance-x11`;
  - `PLATYNUI_LOG_LEVEL=info just headless=true test-acceptance-x11-bare`, so that the window-mode record shows up. Read its log once more with `--level INFO`;
  - `just headless=true test-acceptance-compositor`.

  Verify:
  - all three lanes are green;
  - none has a WARN or ERROR from PlatynUI (spec *A healthy run reports no PlatynUI warning*) except the two `pointer target is on no monitor` warnings that `egui/pointer_monitors.robot` provokes on purpose in each X11 lane. The two window-manager warnings of the bare X11 lane, the lookup warnings and the substitution warning from GTK 3's context menu that 1.1 recorded are gone;
  - the new test of 3.4 passes in all three lanes, and so do the context-menu tests of `gtk3/catalog.robot`;
  - the bare X11 lane's log holds the bare-mode info record exactly once, although every suite created its own runtime (spec *A display without a window manager adds no warning*);
  - the results match 1.1 otherwise.

  Record the three runs here.

  Recorded 2026-12-07. All three lanes are green, with one test skipped in each, and the new test of 3.4 and the context-menu tests pass in all of them:
  - **x11** (152 tests): 2× `pointer target is on no monitor` from `egui/pointer_monitors.robot`, nothing else.
  - **x11-bare** (151 tests, run with `PLATYNUI_LOG_LEVEL=info`): the same two pointer warnings; the bare-mode info record (`no window manager runs on the display; windows are found and operated through the X server`, display `:1`) exactly once, although every suite created its own runtime.
  - **compositor** (154 tests): no PlatynUI warning.

  Compared with 1.1: the 23 lookup warnings and the substitution warning per X11 lane, the substitution warning on the compositor, and the 2 × 36 window-manager warnings of the bare lane are gone. The test of 3.4 was not run before 5.4; in 1.1 the provider still treated the context menu's window as a top-level window (it asked the window manager for its geometry), which exposes `@IsActive` on every such node, so it would have failed there.

## 8. Commit (only when the user asks)

- [x] 8.1 Commit in reviewable steps. Each step carries the tests it turns green, so each one builds, is lint-clean and passes on its own:
  - the X11 platform, with 2.1-2.5 and 4.1-4.3, under the scope `platform-linux-x11`;
  - the AT-SPI provider, with 3.1-3.4 and 5.1-5.4, under the scope `provider-atspi`;
  - the docs and the review-findings status, 6.1-6.3.

  Subjects are at most 72 characters, without `!`. The bodies name the behavior changes of the proposal for the release notes. Do not push.
