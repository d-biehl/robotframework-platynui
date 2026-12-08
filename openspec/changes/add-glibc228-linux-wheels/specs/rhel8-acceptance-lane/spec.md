# Spec Delta

## Purpose

Defines the acceptance lane that proves the glibc 2.28 wheels on RHEL 8.6. It runs in CI and locally, installs the wheels as a user would, and keeps a broken build from being published.

## ADDED Requirements

### Requirement: The lane runs on RHEL 8.6's packages

The lane SHALL run in a Rocky Linux 8.6 container of its architecture whose packages come from Rocky's 8.6 vault, with their signatures checked. From there it SHALL install the X server, Mutter as window manager, the AT-SPI stack, D-Bus and GTK 2 with its development files. A package that cannot be installed SHALL end the lane before any suite runs.

#### Scenario: The lane reports the RHEL 8.6 stack it runs on

- **WHEN** the lane starts
- **THEN** its log names the distribution release, the architecture, the glibc version and the installed versions of GTK 2, Mutter, `at-spi2-core` and `at-spi2-atk`
- **NOTE** Checked in the CI run's log.

#### Scenario: An unavailable package stops the lane

- **GIVEN** a vault mirror that does not answer
- **WHEN** the lane installs its packages
- **THEN** it ends with a non-zero exit code and the package manager's error, and no suite has run
- **NOTE** Run once by hand at implementation with an unreachable mirror URL.

### Requirement: The lane installs the run's wheels as a user does

The lane SHALL create a uv-managed Python 3.12 and install `robotframework-PlatynUI` with its `cli` and `inspector` extras from a directory holding the run's pure-Python wheel and both Linux variants of the lane's architecture, letting the installer choose. It SHALL build nothing of PlatynUI from source.

#### Scenario: The installer picks the glibc 2.28 variant

- **GIVEN** the run's wheel directory with both Linux variants of the lane's architecture
- **WHEN** the lane installs PlatynUI
- **THEN** the installed `platynui-native`, `platynui-cli` and `platynui-inspector` carry `manylinux_2_28` tags, and the lane logs them

### Requirement: The lane checks the installation before any suite

Before any suite runs, the lane SHALL check that the installed variant is `manylinux_2_28`, that `platynui_native` and `PlatynUI.BareMetal` import from the installed packages, and that `platynui-cli --version` succeeds. A failed check SHALL end the lane with a non-zero exit code before any suite runs.

#### Scenario: The suites use the installed packages

- **WHEN** the lane checks the installation
- **THEN** `PlatynUI` and `platynui_native` are imported from the virtual environment's `site-packages`, not from the repository's source tree

#### Scenario: A wheel that does not load stops the lane

- **GIVEN** a `platynui-native` wheel that fails to import on RHEL 8.6
- **WHEN** the lane checks the installation
- **THEN** it ends with a non-zero exit code and the import error, and no suite has run
- **NOTE** Verified once by hand at implementation with a `manylinux_2_28` wheel built with the `wayland` feature, whose `libxkbcommon` symbols RHEL 8.6 lacks.

### Requirement: The lane runs on every CI run and gates publishing

CI SHALL run the lane on x86_64 and on aarch64 after the wheels of the run are built, on every CI run, pull requests included. A failed lane SHALL fail the CI run, so that neither the nightly dev upload nor a tag release publishes its wheels. On failure, CI SHALL keep the Robot Framework results and the fixture's log as an artifact.

#### Scenario: A failing lane fails the run

- **GIVEN** a CI run whose `real-rhel8` lane has a failing test
- **WHEN** the run ends
- **THEN** the run's conclusion is failure, and its results are uploaded as an artifact
- **AND** the nightly upload publishes nothing from it (capability `release-publishing`)

#### Scenario: Both architectures run the lane

- **GIVEN** a CI run for a pull request
- **WHEN** its wheel builds have succeeded
- **THEN** the lane runs once on x86_64 and once on aarch64, each with the wheels of its architecture

#### Scenario: A passing lane adds its summary

- **GIVEN** a CI run whose `real-rhel8` lane passes
- **WHEN** the job ends
- **THEN** the job summary lists the lane's test results

### Requirement: The local lane runs visibly on a desktop

Run locally on a host with an X display, and without `headless=true`, the lane SHALL show its X11 session in a Xephyr window on that display, so a developer can watch the GTK 2 suites. With `headless=true`, without an X display, and in CI, it SHALL run in Xvfb as before. The suites' results SHALL not depend on which of the two it uses.

#### Scenario: A desktop run opens a visible session

- **GIVEN** a host with an X display and Podman
- **WHEN** `just test-acceptance-rhel8` runs
- **THEN** the lane's log names the nested (Xephyr) backend, a Xephyr window shows the session under Mutter, and the GTK 2 suites pass
- **NOTE** Verified by hand at implementation.

#### Scenario: headless keeps the session invisible

- **WHEN** `just headless=true test-acceptance-rhel8` runs on the same host
- **THEN** the lane's log names the headless (Xvfb) backend, no window opens, and the GTK 2 suites pass

#### Scenario: Docker needs the display opened to root

- **GIVEN** Docker, whose container runs as root, and an X display that admits only the host user
- **WHEN** `just test-acceptance-rhel8` runs visibly and Xephyr cannot open the display
- **THEN** the recipe has printed beforehand how to admit root (`xhost +SI:localuser:root`), and the lane fails with Xephyr's error before any suite runs
- **NOTE** Real Docker is checked in CI only, which runs headless; the hint is a review check.

### Requirement: A debug shell opens in the lane's session

`just shell-rhel8` SHALL start the lane's container like `just test-acceptance-rhel8` — same image, packages, installed wheels and checks — but instead of running the suites it SHALL open an interactive shell inside the lane's session: the X11 session under Mutter (visible on a desktop as above), the AT-SPI bus, the built GTK 2 fixture in `PLATYNUI_TEST_APP_GTK2_BIN`, `GTK_MODULES` and `gsd-xsettings`. Leaving the shell SHALL end the session and remove the container.

#### Scenario: The shell has the lane's environment

- **WHEN** `just shell-rhel8` runs and the shell starts
- **THEN** `$PLATYNUI_TEST_APP_GTK2_BIN` names a built fixture, `GTK_MODULES` is `gail:atk-bridge`, `platynui-cli list-providers` lists the AT-SPI provider, and `robot` and `robotcode` are on `PATH`

#### Scenario: A suite runs from the shell

- **GIVEN** the debug shell
- **WHEN** `robot -d /results /src/tests/acceptance/gtk2/modal.robot` runs in it
- **THEN** the suite passes and its results land in the host's `results/`

#### Scenario: Leaving the shell cleans up

- **WHEN** the shell exits
- **THEN** the recipe returns, and no container of the lane keeps running

### Requirement: The lane runs locally the same way

A `just` recipe SHALL run the same lane locally in a Podman or Docker container of the host's architecture, with the same steps as CI, against the wheels in `dist/`. A second recipe SHALL build the `manylinux_2_28` wheels locally in the manylinux 2.28 container. Without Podman or Docker, or without the needed wheels in `dist/`, the recipes SHALL fail with a message naming what is missing.

#### Scenario: The local run matches CI

- **GIVEN** `just build-linux-wheels-manylinux_2_28` and the pure-Python wheel build have filled `dist/`
- **WHEN** `just test-acceptance-rhel8` runs
- **THEN** it runs the same container steps as the CI job and leaves the Robot Framework results under `results/`

#### Scenario: Missing wheels are named

- **GIVEN** a `dist/` without a `manylinux_2_28` `platynui-native` wheel
- **WHEN** `just test-acceptance-rhel8` runs
- **THEN** it fails before starting a container, with a message naming the missing wheel and `just build-linux-wheels-manylinux_2_28`

#### Scenario: No container engine is named

- **GIVEN** a machine with neither `podman` nor `docker` on `PATH`
- **WHEN** either recipe runs
- **THEN** it fails with a message saying that Podman or Docker is needed
