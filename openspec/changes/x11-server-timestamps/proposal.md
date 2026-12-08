# Proposal

## Why

When an X11 window manager runs, PlatynUI asks it to activate and to close windows with EWMH client messages: `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW`. EWMH gives both a timestamp field, which the spec defines as the client's last user-activity time. PlatynUI sends `0` there in all three places:

- activate, [window_manager.rs:1215](../../../crates/platform-linux-x11/src/window_manager.rs);
- restore, which activates as well, [window_manager.rs:1294](../../../crates/platform-linux-x11/src/window_manager.rs);
- close, [window_manager.rs:1227](../../../crates/platform-linux-x11/src/window_manager.rs).

PlatynUI injects input through XTEST and receives no events, so it never has a timestamp of its own.

Mutter, GNOME's window manager and the one RHEL 8 desktops run, treats `0` as a client that speaks an outdated EWMH:

- **Every activation and close is logged as a fault.** Mutter writes `Buggy client sent a _NET_ACTIVE_WINDOW message with a timestamp of 0` or `Receiving a NET_CLOSE_WINDOW message … without a timestamp! This means some buggy (outdated) application is on the loose!` to the desktop session's log. The RHEL 8 lane shows these lines in its console output.
- **A window on another workspace is not activated.** With timestamp `0`, Mutter forbids the workspace switch (`allow_workspace_switch = (timestamp != 0)` in `meta_window_activate_full`). It only marks the window as demanding attention. PlatynUI's activation then leaves the wrong window active.

A prototype checked the remedy on 2026-12-08. The X server's SYNC extension keeps a system counter, `SERVERTIME`, that one `QueryCounter` request reads without any window. It is the clock that X event timestamps come from: in xorg-server 21.1.13 both read `GetTimeInMillis()`, and the counter read before and after a property change bracketed that event's timestamp exactly, on Xvfb and in the Rocky Linux 8.6 container. Sent as the timestamp, it gave these results:

- **Mutter 3.32:** no warning; a window on another workspace is activated and its workspace shown; a stale timestamp is still refused, as Mutter intends.
- **IceWM 4.1**, the other lanes' window manager: it ignores the timestamp, and every case activates as before.

## What Changes

- **Requests to the window manager carry the X server's current time.** Before each `_NET_ACTIVE_WINDOW` (activate, restore) and `_NET_CLOSE_WINDOW` (close), the X11 backend reads the `SERVERTIME` counter of the SYNC extension and puts its low 32 bits in the timestamp field. It finds the counter once per connection. The time is read anew for every request and never reused, because Mutter refuses a time older than the user's last input.
- **Fallback:** a server without SYNC or without the `SERVERTIME` counter gets `0` as today, and activation and close work as they do now. A failed read is logged at debug.
- **Unchanged:** without a window manager, activation keeps `SetInputFocus` with `CurrentTime`, and close keeps `WM_DELETE_WINDOW` with `CurrentTime`. No window manager reads those times, and an explicit time on `SetInputFocus` can make the server ignore the request (design, Decision 3). Messages without a timestamp field (`_NET_WM_STATE`, `WM_CHANGE_STATE`, the move and resize requests) are unchanged.
- **Docs:** `dev-docs/platform-linux.md` §3 (WindowManager) says which time the EWMH requests carry and why.
- **Not BREAKING.** IceWM and other window managers that ignore the field behave exactly as before. Under Mutter, activation now also reaches windows on another workspace, which is what activation promises (spec `window-activation`).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `x11-window-management`: adds a requirement that, with a window manager, the EWMH requests that carry a timestamp carry the X server's current time, with the fallback when the server cannot tell it.

## Impact

- **Rust:**
  - `crates/platform-linux-x11`: the x11rb feature `sync` in `Cargo.toml` (x11rb's own protocol code, no new crate);
  - a server-time read on `X11Connection` (`x11util.rs`), with the counter found once per connection;
  - the three message sites in `window_manager.rs`.
- **Tests:**
  - unit tests for the counter lookup, the 64-to-32-bit conversion and the message data;
  - an Xvfb test in `crates/platform-linux-x11/tests` (ignored by default, run by `just test-x11-pidns`) that the read time is the event clock. The fallback is covered by the unit tests alone: Xvfb keeps SYNC even when started with `-extension SYNC`, checked on this host.

  No Robot Framework suite changes: no keyword moves windows between workspaces. The behavior under Mutter is verified on real window managers (tasks).
- **Native rebuild:** yes. The X11 backend is linked into `platynui_native`, `platynui-cli` and `platynui-inspector`. The `manylinux_2_28` wheels need no new system library: the SYNC requests go over the same pure-Rust connection.
- **Platforms:** Linux X11 only, with a window manager. The bare X11 mode, Wayland, Windows and macOS are unaffected.
- **Python/RF:** no code changes.
