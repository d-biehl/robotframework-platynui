## ADDED Requirements

### Requirement: With a window manager, requests carry the X server's current time

With a window manager, the X11 backend SHALL put the X server's current time in the timestamp field of every EWMH request that has one: `_NET_ACTIVE_WINDOW` (activate and restore) and `_NET_CLOSE_WINDOW` (close). It SHALL read that time for each request, immediately before sending it, and SHALL NOT reuse an earlier read. When the server cannot tell its time, the field SHALL be `0`, and the request SHALL still be sent.

#### Scenario: The time sent is the X server's event clock

- **GIVEN** an Xvfb display
- **WHEN** the backend reads the server time, a property change is made, and the backend reads the server time again
- **THEN** the first read SHALL be no later than the property change's `PropertyNotify` timestamp, and the second read no earlier
- **NOTE** Real X server, the Xvfb tests of `crates/platform-linux-x11` (`just test-x11-pidns`).

#### Scenario: Activation under Mutter is not reported as a buggy client

- **GIVEN** two windows of the GTK 2 fixture under Mutter 3.32 on the RHEL 8 lane
- **WHEN** each window is activated in turn, and one of them is closed
- **THEN** both windows SHALL become active in turn, and the closed one SHALL go away
- **AND** Mutter SHALL log neither `Buggy client sent a _NET_ACTIVE_WINDOW message with a timestamp of 0` nor `NET_CLOSE_WINDOW message … without a timestamp`
- **NOTE** Real window manager only; checked once in the lane's shell (`just shell-rhel8`) through `platynui-cli window`, and on the lane's console output of a full run.

#### Scenario: Activation under Mutter reaches a window on another workspace

- **GIVEN** two windows under Mutter, the target window moved to workspace 2 while workspace 1 is shown
- **WHEN** the target window is activated
- **THEN** Mutter SHALL show workspace 2, and the target window SHALL be the active window
- **NOTE** Real window manager only; checked once under Mutter 3.32 (RHEL 8 lane) and the host's current Mutter. No keyword moves a window between workspaces, so a scratch script moves it and `platynui-cli window --activate` activates it.

#### Scenario: A window manager that ignores the timestamp still activates and closes windows

- **GIVEN** the X11 lane with IceWM
- **WHEN** the egui window activation and auto-activation suites run, and a window is closed through `platynui-cli window --close`
- **THEN** the suites SHALL pass, and the window SHALL close
- **NOTE** Real window manager only: the suites on the `real-x11` profile; the close checked once, because no suite closes a window with a window manager on X11.

#### Scenario: A server without the time counter gets timestamp 0

- **GIVEN** an X server whose SYNC extension is missing, or lists no `SERVERTIME` counter
- **WHEN** a window is activated with a window manager
- **THEN** `_NET_ACTIVE_WINDOW` SHALL still be sent, with timestamp `0`, and the activation SHALL NOT fail for lack of a time
- **NOTE** Unit test of the counter lookup and the message data. A real server without SYNC cannot be staged: Xvfb keeps SYNC even when started with `-extension SYNC`.

#### Scenario: The counter's 64-bit value becomes a 32-bit X timestamp

- **GIVEN** a `SERVERTIME` value whose high half is 1 and whose low half is 4000000000
- **WHEN** it is turned into a timestamp
- **THEN** the timestamp SHALL be 4000000000, the low 32 bits, the way X timestamps wrap
- **NOTE** Unit test.
