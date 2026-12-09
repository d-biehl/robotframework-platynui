# Spec Delta

## MODIFIED Requirements

### Requirement: Platform requirements are declared as tags
Acceptance suites and tests SHALL declare platform-bound behavior via the tag vocabulary `platform:x11`, `platform:wayland`, `platform:windows`, and `platform:linux` for behavior that needs Linux but either Linux session — suite-wide via `Test Tags`, per-test via `[Tags]`. A suite or test without a platform tag SHALL run on every non-RHEL 8 lane. Acceptance suites SHALL NOT probe the environment (session type, OS) at runtime to decide whether to skip: environment fitness is a selection concern, decided before Robot Framework starts.

#### Scenario: Untagged suite runs on all lanes
- **GIVEN** an acceptance suite tagged only `real`
- **WHEN** the X11, Wayland, and Windows lanes each run
- **THEN** the suite executes on all three, with no environment skip in any report

#### Scenario: Platform-bound test excluded, not skipped
- **GIVEN** a test tagged `platform:wayland` inside an otherwise untagged suite
- **WHEN** the X11 lane runs
- **THEN** the test is not selected at all — the report contains neither a skip nor any trace of an attempted run (verifiable only on a real session lane, not the mock lane)

#### Scenario: A Linux-bound suite runs on both Linux lanes only
- **GIVEN** an acceptance suite tagged `platform:linux`
- **WHEN** the X11, Wayland, and Windows lanes each run
- **THEN** the suite executes on the X11 and Wayland lanes and is not selected on the Windows lane

#### Scenario: Suites carry no runtime environment guards
- **WHEN** the egui acceptance suites run on their matching lane
- **THEN** no test or suite setup evaluates `XDG_SESSION_TYPE` (or any equivalent environment probe) to skip

### Requirement: Lane profiles select by excluding foreign platforms
`robot.toml` SHALL define lane profiles `real-x11`, `real-x11-bare`, `real-wayland`, and `real-windows` that inherit the `real` profile and exclude the *other* platforms' tags, so untagged suites always remain selected. `platform:linux` is foreign only to `real-windows`. `real-x11-bare` is the X11 lane without a window manager: it excludes the same platform tags as `real-x11` and also `window-manager:required`; every other profile excludes `window-manager:none`. The plain `real` profile SHALL remain the runnable parent that selects every acceptance suite. Profiles SHALL select *within* the suite tree and SHALL NOT reshape it: no profile may narrow `paths`, because a narrower root directory renames the root suite and shifts every longname with the profile — which breaks any caller that resolved a longname without it, an editor test tree above all.

#### Scenario: Lane profile filters exactly the foreign platform tags
- **WHEN** `robotcode --profile real-x11 discover tests` runs
- **THEN** every suite/test tagged `platform:wayland`, `platform:windows` or `platform:rhel8` is absent, and every untagged, `platform:x11`- or `platform:linux`-tagged one is present

#### Scenario: The bare X11 lane leaves out what needs a window manager
- **WHEN** `robotcode --profile real-x11-bare discover tests` runs
- **THEN** every suite/test tagged `window-manager:required`, `platform:wayland`, `platform:windows` or `platform:rhel8` is absent, every `window-manager:none`- or `platform:linux`-tagged one is present, and `robotcode --profile real-x11 discover tests` lists no `window-manager:none`-tagged test

#### Scenario: Dead suites are discoverable, not hidden
- **GIVEN** a suite whose platform tag no lane includes (e.g. a typo like `platform:x12`)
- **WHEN** each lane profile's discovery output is compared against the full `real` profile
- **THEN** the suite is visibly missing from every lane's selection — instead of running everywhere and permanently skipping

#### Scenario: Longnames do not depend on the selected profile
- **WHEN** the same test is discovered with no profile, with `real-wayland`, and with `mock`
- **THEN** it carries the identical longname in all three, so a longname taken from one selection selects that test under any other

## ADDED Requirements

### Requirement: RHEL 8 lane requirements are declared as a tag
Acceptance suites and tests SHALL declare behavior that needs the RHEL 8 lane's environment (the glibc 2.28 wheels and the GTK 2 fixture) via the tag `platform:rhel8` — suite-wide via `Test Tags`, per-test via `[Tags]`.

#### Scenario: A RHEL 8 suite runs on the RHEL 8 lane only
- **GIVEN** an acceptance suite tagged `platform:rhel8`
- **WHEN** the X11, bare X11, Wayland, Windows and RHEL 8 lane profiles each discover the tests
- **THEN** only the RHEL 8 lane selects the suite
- **NOTE** Discovery only; no session needed.

### Requirement: The RHEL 8 lane profile selects by inclusion
`robot.toml` SHALL define the `real-rhel8` profile as the one lane that selects by inclusion, because its environment provides only the GTK 2 fixture: it inherits `real`, selects exactly the tests tagged `platform:rhel8`, and, like every lane whose session runs a window manager, excludes `window-manager:none`. `platform:rhel8` SHALL be foreign to `real-x11`, `real-x11-bare`, `real-wayland` and `real-windows`.

#### Scenario: The RHEL 8 lane selects only its own suites
- **WHEN** `robotcode --profile real-rhel8 discover tests` runs
- **THEN** every listed test carries `platform:rhel8`, every `platform:rhel8`-tagged test without `window-manager:none` is listed, and the longnames equal those discovered without a profile

### Requirement: The RHEL 8 lane profile establishes a Mutter-managed X11 session

`real-rhel8` SHALL carry a `wrapper` that establishes an X11 session managed by Mutter, RHEL 8's window manager, through `scripts/startxsession.sh --window-manager mutter`, and that ends in `scripts/platynui-rhel8-session.sh`. Without `--window-manager`, `startxsession.sh` SHALL keep starting icewm.

#### Scenario: Selecting the RHEL 8 profile establishes its session

- **GIVEN** the RHEL 8 lane's container with the wheels installed and the repository as the working directory
- **WHEN** `robotcode --profile real-rhel8 run` runs
- **THEN** the GTK 2 suites execute inside an X11 session whose EWMH window manager is Mutter, and the run's exit code is the suites' result
- **NOTE** Real provider only; the `real-rhel8` lane.

#### Scenario: The other X11 lanes keep icewm

- **WHEN** `scripts/startxsession.sh` runs without `--window-manager`
- **THEN** it starts icewm, as before, and `--no-window-manager` still starts none
- **NOTE** Verified by the `real-x11` and `real-x11-bare` lanes, which pass unchanged.

#### Scenario: An unknown window manager fails before the session

- **WHEN** `scripts/startxsession.sh --window-manager bogus` runs
- **THEN** it exits non-zero with a message naming the supported window managers, before any X server starts

#### Scenario: Discovery with the RHEL 8 profile starts no session

- **WHEN** `robotcode --profile real-rhel8 discover tests` runs
- **THEN** the test list is returned without starting an X server or accessibility stack

### Requirement: The RHEL 8 session tail prepares the GTK 2 run

`scripts/platynui-rhel8-session.sh` SHALL enable accessibility, build the GTK 2 fixture, set `GTK_MODULES=gail:atk-bridge`, start `gsd-xsettings` as a GNOME session does, hand over `PLATYNUI_TEST_APP_GTK2_BIN`, and execute the appended command line in the foreground with stdio passed through and its exit code propagated. It SHALL build nothing with Cargo.

#### Scenario: The RHEL 8 session needs no Rust toolchain

- **GIVEN** the RHEL 8 lane's container, which has no `cargo` on `PATH`
- **WHEN** the session tail prepares the run
- **THEN** it completes without invoking `cargo`, and the suites run against the installed wheels

#### Scenario: The RHEL 8 session tail refuses a bare invocation

- **WHEN** `scripts/platynui-rhel8-session.sh` is executed with no appended command
- **THEN** it exits non-zero with a message naming `robotcode --profile real-rhel8 run` instead
