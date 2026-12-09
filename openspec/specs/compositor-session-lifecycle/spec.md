# compositor-session-lifecycle Specification

## Purpose

Defines how a PlatynUI Wayland compositor session starts and ends. This covers when readiness is announced and what it carries, when the child program starts, how the process exit code reports the child program's result, and how a requested XWayland server takes part in startup and is reported during the session. CI scripts and the acceptance lanes rely on these signals to know when to start, and whether the command inside the session succeeded.

## Requirements

### Requirement: Readiness is announced once the session is usable
The compositor SHALL announce readiness exactly once: `READY` on `--ready-fd`, or on stderr without it, plus the `--print-env` output, which SHALL list `WAYLAND_DISPLAY`, then `DISPLAY` when XWayland runs, then the exported control socket and EIS paths (`PLATYNUI_CONTROL_SOCKET`, `LIBEI_SOCKET`). Readiness SHALL come after the Wayland socket listens and the control socket and EIS server are set up, unless disabled. A failure to set them up is logged and does not hold back readiness.

#### Scenario: Readiness without XWayland lists the session's sockets
- **GIVEN** a compositor started headless with `--print-env` and without `--xwayland`, in an environment without `PLATYNUI_CONTROL_SOCKET`, `LIBEI_SOCKET` or `DISPLAY`
- **WHEN** it becomes ready
- **THEN** stdout lists `WAYLAND_DISPLAY`, `PLATYNUI_CONTROL_SOCKET` and `LIBEI_SOCKET`, prints no `DISPLAY` line, and `READY` appears exactly once on stderr

### Requirement: With XWayland, readiness waits for its X11 window manager
When `--xwayland` is given, readiness SHALL come only after XWayland is ready *and* its X11 window manager runs. The compositor SHALL NOT announce readiness if that never happens (see "A requested XWayland that cannot start is a startup error").

#### Scenario: Readiness with XWayland waits for the X11 window manager
- **GIVEN** a compositor started headless with `--xwayland --print-env --exit-with-child -- /bin/true` and a working `Xwayland` binary
- **WHEN** the session starts
- **THEN** the compositor's log shows that the X11 window manager started before readiness was announced and before the child program was spawned, and stdout contains a `DISPLAY=` line (verifiable only with a real `Xwayland` binary)

### Requirement: The child program starts only after readiness
With a child program given after `--`, the compositor SHALL start it only after readiness has been announced. The child SHALL inherit the environment of the ready session. `DISPLAY` SHALL be present only when XWayland runs, and SHALL otherwise be removed, so a host display can never leak into the session. When the session never becomes ready, the child SHALL NOT be started at all.

#### Scenario: The child sees the ready session's environment
- **GIVEN** a compositor started headless, with a host `DISPLAY` in its own environment and without `--xwayland`
- **WHEN** it runs `--exit-with-child -- /bin/sh -c '[ -n "$WAYLAND_DISPLAY" ] && [ -n "$PLATYNUI_CONTROL_SOCKET" ] && [ -n "$LIBEI_SOCKET" ] && [ -z "$DISPLAY" ]'`
- **THEN** the compositor exits with `0`

#### Scenario: No child when the session never becomes ready
- **GIVEN** a compositor started with `--xwayland --exit-with-child -- /bin/sh -c ': > <marker>'` whose XWayland cannot start
- **WHEN** the compositor exits
- **THEN** the marker file does not exist

### Requirement: The session's exit code reports the child program's result
With `--exit-with-child`, the compositor SHALL shut down when the child program exits and SHALL exit with the child's result, following shell conventions:
- the child's own exit code when it exited;
- `128 + n` when signal `n` terminated it;
- `127` when the program does not exist, `126` when it is not executable, and `1` for any other failure to start it, in which case the session ends right away.

#### Scenario: A failing child fails the session
- **WHEN** the compositor runs headless with `--exit-with-child -- sh -c 'exit 3'`
- **THEN** the compositor exits with `3`

#### Scenario: A child killed by a signal
- **WHEN** the compositor runs headless with `--exit-with-child -- sh -c 'kill -TERM $$'`
- **THEN** the compositor exits with `143`

#### Scenario: A child that cannot be started
- **WHEN** the compositor runs headless with `--exit-with-child -- /nonexistent/program`
- **THEN** the compositor exits with `127` promptly, without waiting for a timeout

### Requirement: A session that ends before its child exits with 1
With `--exit-with-child`, a session that ends while the child is still running (`--timeout`, the IPC `shutdown` command, `SIGTERM`/`SIGINT`, closing the window) SHALL exit with `1`, because the child's result is unknown and SHALL never read as success.

#### Scenario: The session ends before the child does
- **WHEN** the compositor runs headless with `--timeout 1 --exit-with-child -- sleep 10`
- **THEN** the compositor exits with `1` after about one second

### Requirement: Without a child's result, a normal shutdown exits with 0 and a startup error with 1
Without `--exit-with-child`, or without a child program, a normal shutdown SHALL exit with `0`. A startup error (see "A requested XWayland that cannot start is a startup error") SHALL exit with `1` in every mode.

#### Scenario: No child program, normal shutdown
- **GIVEN** a compositor started headless without `--exit-with-child` and without a child program
- **WHEN** it receives the IPC `shutdown` command
- **THEN** it exits with `0`

### Requirement: A requested XWayland that cannot start is a startup error
When `--xwayland` is given and XWayland does not become usable, the compositor SHALL treat it as a startup error. Usable means the server has reported readiness and its X11 window manager is running. On a startup error the compositor SHALL:
- log the failure at ERROR level, naming the cause and including the last lines of XWayland's own output when there is any;
- not announce readiness;
- not start the child program;
- end promptly;
- exit with `1`, with or without `--exit-with-child`.

#### Scenario: Xwayland binary not found
- **GIVEN** a `PATH` that contains no `Xwayland` binary
- **WHEN** the compositor runs headless with `--xwayland --exit-with-child -- /bin/sh -c ': > <marker>'`
- **THEN** it exits with `1` within a few seconds, the log contains an ERROR naming the missing `Xwayland` binary, `READY` is never written, and the marker file does not exist
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

#### Scenario: Startup error without --exit-with-child
- **GIVEN** a `PATH` that contains no `Xwayland` binary
- **WHEN** the compositor runs headless with `--xwayland` and no child program
- **THEN** it exits with `1` within a few seconds instead of running without readiness
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

#### Scenario: Xwayland binary not executable
- **GIVEN** a `PATH` whose only `Xwayland` is a file without execute permission
- **WHEN** the compositor runs headless with `--xwayland --exit-with-child -- /bin/sh -c ': > <marker>'`
- **THEN** it exits with `1` within a few seconds, the ERROR log says the binary is not executable, no readiness is announced, and the marker file does not exist
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

#### Scenario: The X11 window manager cannot start
- **GIVEN** an `Xwayland` on `PATH` that reports a display and then exits, so no window manager connection can be established
- **WHEN** the compositor runs headless with `--xwayland --print-env --exit-with-child -- /bin/sh -c ': > <marker>'`
- **THEN** it exits with `1` within a few seconds, the ERROR log says the X11 window manager failed to start, no readiness is announced and no `DISPLAY=` line is printed, and the marker file does not exist
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

#### Scenario: A working XWayland session succeeds
- **GIVEN** a working `Xwayland` binary on `PATH`
- **WHEN** the compositor runs headless with `--xwayland --print-env --exit-with-child -- /bin/sh -c 'test -n "$DISPLAY"'`
- **THEN** it exits with `0` and stdout contains a `DISPLAY=` line (verifiable only with a real `Xwayland` binary)
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

### Requirement: A session that ends before XWayland is usable is a startup error
When `--xwayland` is given and the session ends for any reason (`--timeout`, the IPC `shutdown` command, `SIGTERM`/`SIGINT`, closing the window) before XWayland became usable, the compositor SHALL treat it as a startup error.

#### Scenario: The session ends while XWayland is still starting
- **GIVEN** an `Xwayland` on `PATH` that stays alive without ever reporting a display
- **WHEN** the compositor runs headless with `--xwayland --xwayland-timeout 30 --timeout 1` and no child program
- **THEN** it exits with `1` after about one second, and no readiness is announced
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

### Requirement: XWayland startup is bounded by a timeout
The compositor SHALL wait for XWayland at most `--xwayland-timeout <secs>` seconds (default `10`, at least `1`). A server that has not become usable by then SHALL count as failed. The compositor SHALL detect a server that exits before becoming usable without waiting for the timeout.

#### Scenario: Xwayland exits before it is ready
- **GIVEN** an `Xwayland` on `PATH` that prints a diagnostic line to stderr and exits with a non-zero status without reporting a display
- **WHEN** the compositor runs headless with `--xwayland --xwayland-timeout 30 --exit-with-child -- /bin/sh -c ': > <marker>'`
- **THEN** it exits with `1` within a few seconds, well before the 30-second timeout, the ERROR log says XWayland exited before it was ready and includes the fake server's diagnostic line, no readiness is announced, and the marker file does not exist
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

#### Scenario: Xwayland never reports readiness
- **GIVEN** an `Xwayland` on `PATH` that stays alive without ever reporting a display
- **WHEN** the compositor runs headless with `--xwayland --xwayland-timeout 1 --exit-with-child -- /bin/sh -c ': > <marker>'`
- **THEN** it exits with `1` within a few seconds, the ERROR log names the startup timeout, no readiness is announced, and the marker file does not exist
- **NOTE:** Assumes X11 display sockets can be created (a writable `/tmp/.X11-unix`); without them no XWayland can start, whatever the binary.

#### Scenario: An invalid startup timeout is rejected
- **WHEN** the compositor is started with `--xwayland --xwayland-timeout 0`
- **THEN** it exits with a non-zero status and a usage message naming `--xwayland-timeout`, without starting a session

### Requirement: A failed XWayland start leaves no server running
When a requested XWayland does not become usable and its process is still running, the compositor SHALL terminate that process before it exits, so it neither outlives the session nor keeps its X display slot. It SHALL address the process through a handle that cannot reach an unrelated process with a reused process ID, and SHALL log a warning when no such handle is available.

#### Scenario: A server that never reports readiness is terminated
- **GIVEN** an `Xwayland` on `PATH` that writes its process ID to a file and then stays alive without ever reporting a display
- **WHEN** the compositor runs headless with `--xwayland --xwayland-timeout 1` and no child program
- **THEN** it exits with `1`, and the process with the recorded ID is no longer running (it is gone or only a zombie)

#### Scenario: A server still starting when the session ends is terminated
- **GIVEN** the same `Xwayland` on `PATH`
- **WHEN** the compositor runs headless with `--xwayland --xwayland-timeout 30 --timeout 1` and no child program
- **THEN** it exits with `1` after about one second, and the process with the recorded ID is no longer running

Both scenarios use a fake `Xwayland` and need no real XWayland, so they run in CI.

### Requirement: XWayland terminating during the session is reported, not fatal
When XWayland terminates after it became usable, the compositor SHALL:
- log it at ERROR level with its own message;
- remove all of that server's X11 windows, mapped and minimized alike, so they leave the window list and the foreign-toplevel list;
- report XWayland as inactive;
- keep serving Wayland clients without crashing.

It SHALL NOT restart XWayland or end the session because of it. A child program that depends on X11 fails on its own terms, and the exit-code rules report that result.

#### Scenario: Wayland clients keep working after XWayland dies
- **GIVEN** a ready compositor with a working XWayland, one mapped and one minimized X11 window, and one mapped Wayland window
- **WHEN** the Xwayland process is killed
- **THEN**:
  - the log contains the compositor's own ERROR message about XWayland terminating;
  - the IPC `list_windows` result contains neither X11 window, mapped or minimized, but still the Wayland window;
  - the IPC `status` result reports the `xwayland` field as `false`;
  - the compositor keeps answering IPC requests.

  This scenario is verifiable only with a real `Xwayland` binary.

### Requirement: Session status reports whether XWayland is usable
The IPC `status` result SHALL report the `xwayland` field as `true` only while XWayland is ready and its X11 window manager is running. It SHALL report `false` without `--xwayland`, while XWayland is still starting, and after XWayland has terminated. `platynui-wayland-compositor-ctl status` SHALL show the same state.

#### Scenario: Status without XWayland
- **GIVEN** a ready compositor started without `--xwayland`
- **WHEN** a client sends the IPC `status` command
- **THEN** the result's `xwayland` field is `false`

#### Scenario: Status while XWayland is still starting
- **GIVEN** a compositor started headless with the control socket enabled, `--xwayland --xwayland-timeout 10`, and an `Xwayland` on `PATH` that stays alive without reporting a display
- **WHEN** a client sends the IPC `status` command before the startup timeout
- **THEN** the result's `xwayland` field is `false`

#### Scenario: Status with a usable XWayland
- **GIVEN** a ready compositor started with `--xwayland` and a working `Xwayland` binary
- **WHEN** a client sends the IPC `status` command and `platynui-wayland-compositor-ctl status` runs against the same compositor
- **THEN** the result's `xwayland` field is `true` and the ctl output shows `yes` on its `XWayland:` line (verifiable only with a real `Xwayland` binary)
