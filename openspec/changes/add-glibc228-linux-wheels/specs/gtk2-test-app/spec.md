# Spec Delta

## Purpose

Defines the GTK 2 fixture app: a blueprint-conforming catalog built from GTK 2's standard widgets, its command line, the accessibility modules it needs, how it is built, and how its suites launch it on the RHEL 8 lane.

## ADDED Requirements

### Requirement: A blueprint fixture for GTK 2

There SHALL be a GTK 2 fixture that implements the blueprint's core tier and the extended tier's slider, progress bar and tab control under the canonical names (capability `test-app-blueprint`). It SHALL use GTK 2's standard widgets. A catalog behavior that GTK 2's accessibility bridge provably cannot expose SHALL be a documented limitation in the fixture's README and a documented skip in its catalog suite.

#### Scenario: The GTK 2 core tier is enumerable through AT-SPI

- **GIVEN** the GTK 2 fixture running on the RHEL 8 lane
- **WHEN** the tree under its main window is walked
- **THEN** every core-tier control and the slider, progress bar and tab control are found by their canonical names, and no interactive control has an empty or duplicate name
- **NOTE** Real provider only; the `real-rhel8` lane.

#### Scenario: A catalog action is observable by name

- **GIVEN** the GTK 2 fixture running
- **WHEN** `menu-file-new` is activated through the menu bar
- **THEN** `last-action-menu-file-new` is resolvable without reopening the menu
- **NOTE** Real provider only; the `real-rhel8` lane.

### Requirement: GTK 2 windows are matched by their titles

The GTK 2 fixture's main window SHALL be found by its launch title, and each dialog SHALL carry its canonical name as its title, following the blueprint's window-naming fallback.

#### Scenario: The main window is found by its launch title

- **GIVEN** the GTK 2 fixture started with `--title "GTK2 Catalog"`
- **WHEN** its window is looked up below its application node by the name `GTK2 Catalog`
- **THEN** exactly one window is found
- **NOTE** Real provider only; the `real-rhel8` lane.

#### Scenario: A dialog is found by its canonical name

- **GIVEN** the GTK 2 fixture whose modeless dialog has been opened
- **WHEN** a window named `dialog-modeless` is looked up below its application node
- **THEN** the dialog is found, and a click on `dialog-modeless-button` makes `last-action-dialog-modeless-button` resolvable
- **NOTE** Real provider only; the `real-rhel8` lane.

### Requirement: GTK 2 fixture CLI

The GTK 2 fixture SHALL accept `--title <text>` (default `PlatynUI GTK2 TestApp`), `--auto-close <seconds>`, `--open-modal` and `--app-id <id>`. An unknown argument or a missing argument value SHALL fail with a usage message and a non-zero exit code before any window opens.

#### Scenario: Title and auto-close are honored

- **WHEN** the GTK 2 fixture starts with `--title "Catalog Fixture" --auto-close 5`
- **THEN** its main window's title is `Catalog Fixture`, and the process exits with code 0 within a few seconds after the five-second deadline
- **NOTE** Real provider only; the `real-rhel8` lane.

#### Scenario: Modal state is reachable without interaction

- **WHEN** the GTK 2 fixture starts with `--open-modal`
- **THEN** `dialog-modal` and its contents are in the tree without any pointer or keyboard input
- **NOTE** Real provider only; `tests/acceptance/gtk2/modal.robot`.

#### Scenario: An unknown argument fails fast

- **WHEN** the GTK 2 fixture starts with `--bogus`
- **THEN** it prints a usage message naming `--bogus` and exits with a non-zero code, and no window appears on the accessibility bus
- **NOTE** A test in the GTK 2 catalog suite.

#### Scenario: A missing value fails fast

- **WHEN** the GTK 2 fixture starts with `--auto-close` as its last argument
- **THEN** it prints a usage message naming `--auto-close` and exits with a non-zero code before any window opens

### Requirement: The GTK 2 fixture requires GTK 2's accessibility modules

GTK 2 exposes its widgets to AT-SPI only with the GAIL module and the AT-SPI bridge module loaded. When they are not loaded, the fixture SHALL exit non-zero before its window opens, with a message naming `GTK_MODULES=gail:atk-bridge`. The lane session SHALL set that variable.

#### Scenario: Missing modules fail with the remedy

- **GIVEN** an environment without `GTK_MODULES`
- **WHEN** the GTK 2 fixture starts
- **THEN** it exits non-zero with a message naming `GTK_MODULES=gail:atk-bridge`
- **AND** a suite that launched it fails its setup with that message, not a skip
- **NOTE** Run once by hand at implementation; the lane always sets the variable.

### Requirement: The GTK 2 fixture is built from source by its lane

The fixture SHALL be a C program built against the system's GTK 2 development files with a single make invocation. The lane's session SHALL build it and hand the binary to the suites through `PLATYNUI_TEST_APP_GTK2_BIN`. A failed build SHALL stop the lane before any suite runs, with the compiler's output.

#### Scenario: The lane builds and hands over the fixture

- **GIVEN** the `real-rhel8` lane's session
- **WHEN** it prepares the run
- **THEN** it builds the fixture and exports `PLATYNUI_TEST_APP_GTK2_BIN` with the binary's path before Robot Framework starts

#### Scenario: A failed build stops the lane

- **GIVEN** an environment without GTK 2's development files
- **WHEN** the `real-rhel8` lane's session prepares the run
- **THEN** the run ends with a non-zero exit code and the build's error output, and no suite has run
- **NOTE** Run once by hand at implementation.

#### Scenario: A missing fixture binary fails the suite

- **GIVEN** `PLATYNUI_TEST_APP_GTK2_BIN` pointing to a file that does not exist
- **WHEN** a GTK 2 suite's setup runs
- **THEN** the suite fails, not skips, with a message naming the `just test-acceptance-rhel8` recipe

### Requirement: The GTK 2 suites launch the fixture directly on the RHEL 8 lane only

The GTK 2 suites SHALL launch the fixture binary directly, so the launched process is the fixture's process, and SHALL pin it by its process ID. They SHALL carry `platform:rhel8`, so that only the `real-rhel8` lane selects them.

#### Scenario: The launched process is the fixture's process

- **GIVEN** the GTK 2 fixture launched by its suite
- **WHEN** its window is looked up below `/app:Application[@ProcessId=<launched pid>]`
- **THEN** the window is found
- **NOTE** Real provider only; the `real-rhel8` lane.

#### Scenario: Only the RHEL 8 lane selects the GTK 2 suites

- **WHEN** `robotcode --profile <profile> discover tests` runs for `real-x11`, `real-x11-bare`, `real-wayland`, `real-windows` and `real-rhel8`
- **THEN** only `real-rhel8` lists the GTK 2 catalog and modal suites
- **NOTE** Discovery only; no session needed.
