# Tasks

## 1. Server time on the connection (`crates/platform-linux-x11`)

- [ ] 1.1 Write the unit tests first (design Decision 2), against stubs that return no time so that they compile:
  - the counter lookup: found among `DEVICEIDLETIME n`, `IDLETIME` and `SERVERTIME`; absent from a list without it; absent from an empty list;
  - the conversion of a 64-bit value with high half 1 and low half 4000000000 to 4000000000 (spec *The counter's 64-bit value becomes a 32-bit X timestamp*).

  Verify with `just test-crate platynui-platform-linux-x11` that they fail on the stubs.
- [ ] 1.2 Enable the x11rb feature `sync` in `crates/platform-linux-x11/Cargo.toml`. Implement the lookup and the conversion, and give `X11Connection` a lazily filled counter cell and a public `server_time()` that reads `SERVERTIME` on every call:
  - the cell is filled by `sync_initialize`, then `sync_list_system_counters`;
  - with no counter, a single debug line names the display (Decision 4);
  - a failed `QueryCounter` returns `None` with a debug line.

  Verify with `just test-crate platynui-platform-linux-x11` that the tests from 1.1 pass and `just check` is clean.
- [ ] 1.3 Add the Xvfb test to `crates/platform-linux-x11/tests/pidns_tests.rs`, ignored like its neighbours, and extend the module comment by a line (spec *The time sent is the X server's event clock*):
  - connect, select `PropertyChangeMask` on the root, and read `server_time()`;
  - append zero bytes to a test property, read `server_time()` again, and assert that the `PropertyNotify` timestamp lies between the two reads;
  - delete the test property afterwards.

  Verify with `just test-x11-pidns` that it passes together with the existing tests.

## 2. The EWMH requests carry the time

- [ ] 2.1 Write unit tests for the message data first, against stub helpers: `_NET_ACTIVE_WINDOW` gives `[2, t, 0, 0, 0]` with a time and `[2, 0, 0, 0, 0]` without one; `_NET_CLOSE_WINDOW` gives `[t, 2, 0, 0, 0]` and `[0, 2, 0, 0, 0]` (spec *A server without the time counter gets timestamp 0*). Verify with `just test-crate platynui-platform-linux-x11` that they fail on the stubs.
- [ ] 2.2 Implement the helpers and use them at the three sites in `window_manager.rs`:
  - activate (line 1215);
  - restore (line 1294);
  - close (line 1227).

  Each reads `server_time()` immediately before its send. Leave `activate_bare` and `close_bare` on `CURRENT_TIME` (Decision 3), with a one-line comment why. Verify with `just test-crate platynui-platform-linux-x11` and `just check`.
- [ ] 2.3 In `dev-docs/platform-linux.md` §3 (WindowManager), add a short paragraph:
  - with a window manager, `_NET_ACTIVE_WINDOW` and `_NET_CLOSE_WINDOW` carry the server time from the SYNC counter `SERVERTIME`, read per request;
  - why: Mutter warns about `0` and refuses the workspace switch;
  - the fallback to `0`;
  - the bare mode keeps `CurrentTime`;
  - checked under Mutter and IceWM.

  Verify that the paragraph names only the window managers checked in group 3.

## 3. Real window managers

- [ ] 3.1 Mutter 3.32 on the RHEL 8 lane:
  - rebuild the lane's wheels (`just build-linux-wheels-manylinux_2_28`, `just build-platynui-wheel`);
  - in `just shell-rhel8`, start the GTK 2 fixture;
  - with `platynui-cli window --activate`, activate its main window and `dialog-modeless` in turn, then close `dialog-modeless` with `--close`;
  - move `dialog-modeless` to workspace 2 with an uncommitted scratch script (a `_NET_WM_DESKTOP` client message to the root window, as the investigation's prototype sent), then activate it.

  Verify that the console shows neither `Buggy client sent a _NET_ACTIVE_WINDOW` nor `NET_CLOSE_WINDOW message … without a timestamp`, that each activation leaves its window active, and that the workspace activation shows workspace 2 with the dialog active (spec scenarios *Activation under Mutter is not reported as a buggy client* and *Activation under Mutter reaches a window on another workspace*). Record the results under this task.
- [ ] 3.2 The host's current Mutter: repeat the workspace check of 3.1 in an isolated session (`scripts/startxsession.sh --backend headless --window-manager mutter -- …`, with `just build-native` beforehand). Use two windows of a fixture that runs on the host, such as two egui test-app instances with different titles. Verify the same outcome and record the Mutter version.
- [ ] 3.3 Run the full RHEL 8 lane (`just headless=true test-acceptance-rhel8`). Verify with `robotcode results` that every suite passes, and that its console output contains no `Buggy client` or `without a timestamp` line from Mutter. Mutter's GLib warnings on workspace switches are its own and expected (investigation).
- [ ] 3.4 IceWM: run `just test-acceptance-x11 --suite '*.Egui.WindowActivation'` and `--suite '*.Egui.AutoActivate'`, and close an egui window once through `platynui-cli window --close` in that lane's session. Verify that the suites pass and the window closes (spec *A window manager that ignores the timestamp still activates and closes windows*).

## 4. Integration checks

- [ ] 4.1 Run `just check`, `just test` and `just test-python`. Verify that all pass.
- [ ] 4.2 Run `openspec validate x11-server-timestamps --strict`. Verify that it passes.

## Workflow follow-up

- Archive the change after review.
