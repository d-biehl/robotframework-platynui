# Design

## Context

See proposal.md (Why) for the defect and the prototype results. The code as it stands (verified on 2026-12-08):

- `X11Connection` ([x11util.rs:11-26](../../../crates/platform-linux-x11/src/x11util.rs)) is the runtime's connection, shared by its devices through an `Arc` and opened anew for each runtime. It holds the `RustConnection`, the root window and the display name. Nothing about the server is cached on it yet.
- With a window manager, `X11EwmhWindowManager` sends EWMH client messages to the root window through `send_client_message` ([window_manager.rs:603-616](../../../crates/platform-linux-x11/src/window_manager.rs)):
  - activate sends `_NET_ACTIVE_WINDOW` with `[2, 0, 0, 0, 0]` (line 1215);
  - restore sends it again after clearing the hidden state (line 1294);
  - close sends `_NET_CLOSE_WINDOW` with `[0, 2, 0, 0, 0]` (line 1227).

  The other messages, `_NET_WM_STATE` (lines 1253, 1278, 1292) and `WM_CHANGE_STATE` (line 1240), have no timestamp field.
- Without a window manager, `activate_bare` calls `SetInputFocus` with `CurrentTime` ([window_manager.rs:922](../../../crates/platform-linux-x11/src/window_manager.rs)), and `close_bare` sends `WM_DELETE_WINDOW` with `CurrentTime` (line 943).
- The EWMH atoms are interned once per process into the static `ATOMS` (lines 75-108). The window mode is decided per runtime (spec `x11-window-management`).
- x11rb 0.14 exposes the SYNC extension behind its `sync` feature: `sync_initialize`, `sync_list_system_counters` and `sync_query_counter`. The crate currently enables `xtest`, `xfixes`, `randr`, `shape` and `res` ([Cargo.toml:18](../../../crates/platform-linux-x11/Cargo.toml)).
- Mutter 3.32 (`src/x11/window-x11.c`, `src/core/window.c`):
  - replaces a `0` timestamp with its own time and logs the warning;
  - forbids the workspace switch when the request's timestamp is `0`;
  - refuses, with demands-attention, a request whose timestamp is older than its last user time.

  The prototype reproduced all three.
- The Xvfb tests of the crate live in `tests/pidns_tests.rs`, are `#[ignore]`d, and run with `just test-x11-pidns`. CI does not run them.

## Goals / Non-Goals

**Goals:**

- Mutter receives a valid, current timestamp in every EWMH request that has the field, so it neither warns nor refuses the workspace switch.
- No window, no event wait, and no state that can go stale.
- Window managers that ignore the field see no difference.

**Non-Goals:**

- Timestamps for the bare mode's `SetInputFocus` and `WM_DELETE_WINDOW` (Decision 3).
- Changing the source indication (`2`, a pager: "Clients that represent direct user actions", EWMH §9.11). It already says what PlatynUI is.
- A Robot Framework keyword or test for workspaces.
- Wayland: the X11 backend only.

## Decisions

### 1. The clock is the SYNC extension's `SERVERTIME` counter

The X11 backend reads the server's current time with one `QueryCounter` request on the `SERVERTIME` system counter. It uses the low 32 bits of the 64-bit value, because X timestamps are 32-bit milliseconds that wrap. In xorg-server, this counter and X event timestamps both come from `GetTimeInMillis()` (`Xext/sync.c`, `dix/dispatch.c`). The prototype measured equality on Xvfb and in the Rocky Linux 8.6 container. Xwayland shares that server code.

Alternatives considered:

- **A zero-length property append, with the timestamp taken from `PropertyNotify`** (the ICCCM technique). It needs a window that PlatynUI owns, selected for property events, and a wait for the event. Rejected by the maintainer as disproportionate.
- **Remember the timestamp of the last event seen.** PlatynUI's connection receives no input events: it injects them through XTEST. Any remembered time would be stale, and Mutter refuses stale times. Rejected.
- **The target's `_NET_WM_USER_TIME`.** That is the application's last user time. It is usually older than Mutter's last user time, so Mutter refuses it. Rejected.
- **Keep `0` and accept the warning.** Under Mutter, activation would still not reach windows on another workspace. Rejected.

### 2. The counter is found once per connection; the time is read per request

`X11Connection` gets a lazily filled cell: `sync_initialize`, then `sync_list_system_counters`, and the counter named `SERVERTIME`, or none. A method returns the current time (`Option<u32>`), reading the counter on every call. The cell lives on the connection, not in a process-wide static like `ATOMS`, because a counter id belongs to one server and each runtime opens its own connection.

The lookup and the conversion are pure functions:

- one finds `SERVERTIME` among the listed counters;
- one turns the 64-bit value into a 32-bit time.

They are unit-tested without a server. The message data comes from small helpers as well (`[2, time, 0, 0, 0]` for activation, `[time, 2, 0, 0, 0]` for close), so the unit tests also cover the fallback to `0`.

The read is one round trip per activation, restore or close. Those are user-level operations, and each already sends a request and flushes.

### 3. Without a window manager, `CurrentTime` stays

- **`SetInputFocus`** has no effect, by the core protocol, when its time is earlier than the server's last focus change or later than its current time. `CurrentTime` is replaced by the server's time and always applies. An explicit time read a moment earlier could lose to a focus change in between.
- **`WM_DELETE_WINDOW`** goes to the application, not to a window manager, and on a display without one nothing compares its time with a last user input. The egui close test without a window manager passes with `CurrentTime` today (spec `x11-window-management`).

So the bare mode gains nothing and would take on a small risk. The proposal records this as unchanged.

### 4. Missing counter: `0`, said once

A server without SYNC, or without `SERVERTIME`, gives no time, and the request goes out with `0`, as before the change. The backend logs this once per connection at debug, naming the display: a missing counter is a property of the server, not a fault in one request (`dev-docs/logging.md`, once per episode). A failed `QueryCounter` on a server that has the counter also falls back to `0`, logged at debug for each failure.

### 5. Tests

- **Unit tests** (in `x11util.rs` and `window_manager.rs`): the counter lookup (found, absent, among other counters such as `IDLETIME` and `DEVICEIDLETIME n`), the 64-to-32-bit conversion, and the message data with and without a time.
- **An Xvfb test**, ignored by default, beside the existing ones in `tests/pidns_tests.rs`. It reuses that file's `Xvfb` harness and extends its module comment by a line. It brackets a `PropertyNotify` timestamp between two reads, as the prototype did. A separate test binary would duplicate the harness for one test.
- **Real window managers, checked once:**
  - Mutter 3.32 on the RHEL 8 lane, through `just shell-rhel8` and `platynui-cli window`, with a scratch script moving a window to another workspace;
  - the host's current Mutter, with `scripts/startxsession.sh --window-manager mutter`;
  - IceWM, through the `real-x11` lane's activation suites.

  Results are recorded in tasks.md. Not a permanent test: no keyword moves windows between workspaces, and the acceptance suites do not read the window manager's log.

## Risks / Trade-offs

- **[A server whose `SERVERTIME` is not the event clock]** → Mutter would refuse requests whose time is earlier than its last user time. Xorg, Xvfb and Xwayland share the code that ties both to `GetTimeInMillis()`. Xephyr does too. The Xvfb test guards the property, and the Mutter check confirms it.
- **[Clock skew between the read and Mutter handling the message]** → The read happens just before sending, and Mutter compares against the last user input, which lies in the past. Only a user input between the read and the send could make the time older, and Mutter then shows the window as demanding attention. With `0` today, the same race does not exist, but neither does the workspace switch. Acceptable.
- **[An extra round trip per window operation]** → One small request per activation, restore or close, all of them user-level operations.
- **[Other window managers treat a real timestamp more strictly than `0`]** → A current time is what EWMH defines for the field, so a window manager that reads it gets what it expects. Only Mutter and IceWM are checked; others (KWin, Xfwm) are not, and the docs paragraph names the two that were.

## Migration Plan

- **Behavioral, small.** Under Mutter, the warnings stop and activation reaches other workspaces. Elsewhere nothing changes.
- **Native rebuild needed:** `just build-native`; the wheels pick it up in their normal build. No new system library, because SYNC goes over x11rb's pure-Rust connection. The `manylinux_2_28` audit is unaffected.
- **No config or API change.** Python and Robot Framework code are unchanged.
- **Rollback:** revert the commit. The three message sites return to `0`.
