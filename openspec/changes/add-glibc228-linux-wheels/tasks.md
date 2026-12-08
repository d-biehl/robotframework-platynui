# Tasks

## 1. Cargo feature `wayland`

- [x] 1.1 Add tests to `crates/platform-linux/src/lib.rs` (design D2, D8), using the existing child-process pattern for tests that must run without a display. Without default features:
  - with `XDG_SESSION_TYPE=wayland`, the `wayland` factory serves the session and its `create` fails with `UnsupportedPlatform`, whose message says that this build supports X11 sessions only and recommends an X11 session;
  - with the backend configured as `wayland`, `create` fails the same way;
  - with the backend configured as `x11` in a Wayland session, the `x11` factory serves it.

  Verify that the tests fail to compile or fail before 1.2, and that the existing tests still pass with default features.
- [x] 1.2 In `crates/platform-linux`:
  - make `platynui-platform-linux-wayland` optional behind `[features] default = ["wayland"]`;
  - compile the Wayland factory block and its tests only with the feature;
  - without the feature, register the stub `wayland` factory whose `create` returns the X11-only `UnsupportedPlatform` error.

  Verify that `cargo nextest run -p platynui-platform-linux` and the same with `--no-default-features` pass, and that `cargo clippy -p platynui-platform-linux --no-default-features --all-targets -- -D warnings` is clean.
- [x] 1.3 Pass the feature through `packages/native`, `crates/cli`, `apps/inspector`, `packages/cli` and `packages/inspector` (`default-features = false` on the dependency, `default = ["wayland"]`, `wayland = [...]`). Verify the following:
  - `cargo tree -p platynui_native --no-default-features -e normal -i platynui-xkb-util` finds no path;
  - the same command without `--no-default-features` still finds one;
  - `cargo check -p platynui_native -p platynui-cli-bin -p platynui-inspector-bin --no-default-features` succeeds.
- [x] 1.4 Add the clippy and nextest runs without default features from 1.2 to `just clippy` and `just test` (design D8). Verify that `just check` and `just test` pass.
- [x] 1.5 Describe the `wayland` feature and the X11-only build in `dev-docs/platform-linux.md`: what it removes, why, the error in a Wayland session, and the configured `x11` backend as the way out under XWayland. Verify that the section names the feature, the wheel variant and the error.

## 2. Wheel variants and publishing

- [x] 2.1 Extend `tests/publishing` first:
  - map `wheels-linux-x86_64-manylinux_2_28` and `wheels-linux-aarch64-manylinux_2_28` to `manylinux_2_28_*` in `conftest.py`;
  - add a test that a set lacking `wheels-linux-x86_64-manylinux_2_28` fails naming it;
  - assert that the complete set has 23 wheels.

  Verify that `uv run pytest tests/publishing` fails before 2.2.
- [x] 2.2 Add the two artifacts to `ARTIFACTS` in `scripts/release_wheels.py`. Verify that `uv run pytest tests/publishing` passes.
- [x] 2.3 Add `just build-linux-wheels-manylinux_2_28` (design D7). It builds the three packages with `--no-default-features --compatibility manylinux_2_28 --auditwheel check` in `quay.io/pypa/manylinux_2_28_<host arch>` with Podman or Docker, into `dist/`, and fails with a message when neither engine is on `PATH`. Verify the following:
  - it produces three `manylinux_2_28` wheels that `auditwheel show` reports as consistent with `manylinux_2_28` without external libraries;
  - once by hand, a build with the `wayland` feature enabled fails the audit naming `libxkbcommon.so.0`.
- [x] 2.4 Extend `build-wheels-linux` in `.github/workflows/ci.yml` (design D3):
  - add the two `-manylinux_2_28` matrix entries and the `variant`/`before`/`extra` keys, and use them in the maturin steps and the artifact name;
  - update the header comment to nine artifacts.

  Verify that the workflow parses (`actionlint` if available, otherwise a YAML load), and that the existing entries' resolved arguments are unchanged.
- [x] 2.5 Update CONTRIBUTING §10 (nine artifacts, 23 wheels, the two new names) and README:
  - **Requirements:** the two Linux wheel variants, glibc 2.34 for the full variant and glibc 2.28 for X11 only, installers choose automatically.
  - **Platform support:** a note that the glibc 2.28 wheels refuse Wayland sessions and need an X11 session ("GNOME on Xorg" on RHEL 8); GTK 2 applications must be started with `GTK_MODULES=gail:atk-bridge`.

  Also update `dev-docs/architecture.md` §10's support-matrix notes and AGENTS.md's heavy-recipe list (`build-linux-wheels-manylinux_2_28`). Verify that `rg -n "seven|17 wheels"` finds no stale count in these files.

## 3. GTK 2 suites and lane selection

- [x] 3.1 Write the GTK 2 suites first, following the `robot-test-style` skill:
  - `tests/acceptance/gtk2/__init__.robot` (`acceptance real platform:rhel8`);
  - `resources/gtk2app.resource`: launches `PLATYNUI_TEST_APP_GTK2_BIN` directly, pins by ProcessId, matches the main window by its launch title, and fails, not skips, with a message naming `just test-acceptance-rhel8` when the binary is missing;
  - `catalog.robot`: the canonical test set of `tests/acceptance/gtk3/catalog.robot` without the header-bar and dialog-size tests, plus the unknown-argument test;
  - `modal.robot`.

  Verify that `uv run robotcode analyze code tests/acceptance/gtk2` reports no errors.
- [x] 3.2 Add the `real-rhel8` profile to `robot.toml` (design D6: includes `platform:rhel8`, excludes `window-manager:none`, wrapper with `--window-manager mutter`) and `platform:rhel8` to the excludes of `real-x11`, `real-x11-bare`, `real-wayland` and `real-windows`, with comments in the file's style. Verify with `robotcode --profile <p> discover tests` for all five profiles:
  - only `real-rhel8` lists the GTK 2 suites;
  - `real-rhel8` lists nothing else;
  - the other profiles' lists are otherwise unchanged against a run before the change;
  - longnames match a discovery without a profile.
- [x] 3.3 Document `platform:rhel8` and the `real-rhel8` lane in `dev-docs/testing-strategy.md` §2.6 (tag vocabulary, lane list) and §3 (how to run it). Verify that the documented commands match the recipes.

## 4. RHEL 8 lane environment

- [x] 4.1 Add `--window-manager <icewm|mutter>` to `scripts/startxsession.sh` (design D6): default `icewm`; Mutter started as `mutter --x11 --replace --sm-disable` where `icewm-session` starts today; the session log names the chosen manager; `--no-window-manager` wins; an unknown name fails before the X server starts. Update the script's usage header. Verify the following:
  - `just test-acceptance-x11-bare --suite <one GTK 3 suite>` and the same on `just test-acceptance-x11` still pass and log icewm or none;
  - `--window-manager bogus` exits non-zero with a message naming the allowed values.
- [x] 4.2 Write `scripts/platynui-rhel8-session.sh` (design D6):
  - refuse a bare invocation, naming `robotcode --profile real-rhel8 run`;
  - run `linux-a11y-enable.sh`;
  - `make` the fixture into `${TMPDIR:-/tmp}/platynui-test-app-gtk2`, and stop with the build output on failure;
  - export `PLATYNUI_TEST_APP_GTK2_BIN` and `GTK_MODULES=gail:atk-bridge`;
  - `exec "$@"`.

  Add a minimal `apps/test-app-gtk2/Makefile` that honours `BUILD_DIR` (the fixture source follows in group 5). Verify by hand that a bare invocation exits non-zero with the message.
- [x] 4.3 Write `scripts/rhel8-lane.sh` (design D7):
  - vault repositories for the architecture from `uname -m`, with `gpgcheck=1`;
  - package installation including `mutter` and `gnome-settings-daemon`, a machine ID, a private `XDG_RUNTIME_DIR`, and the version log (release, architecture, glibc, GTK 2, Mutter, AT-SPI packages);
  - the two-step uv install from `/wheels`;
  - the installation checks (WHEEL tags `manylinux_2_28`, import locations below `/opt/venv`, `platynui-cli --version`);
  - the profile run with `-d /results`;
  - `/results/summary.md`.
- [x] 4.4 Add `just test-acceptance-rhel8`: Podman before Docker; checks `dist/` for the pure-Python wheel and a `manylinux_2_28` `platynui-native` wheel before starting; mounts `/src` read-only, `dist/` as `/wheels` and `results/`; sets `PLATYNUI_BACKEND=headless` (the lane script installs uv itself, see design D7). Add it to AGENTS.md's heavy recipes. Verify the following:
  - with the wheels from 2.3 and the pure wheel, the lane logs the RHEL 8.6 stack and passes the installation checks, and the session log names Mutter as window manager;
  - the run then stops with the fixture's build error, because `main.c` does not exist yet (spec "A failed build stops the lane");
  - with an empty `dist/`, the recipe names the missing wheel and `just build-linux-wheels-manylinux_2_28`;
  - with a `manylinux_2_28` wheel built with the `wayland` feature, the import check stops the lane with the `V_1.0.0` error (spec "A wheel that does not load stops the lane");
  - once with an unreachable vault URL, the lane stops with the dnf error.

## 5. GTK 2 fixture

- [x] 5.1 Write `apps/test-app-gtk2/main.c` (design D5):
  - the CLI (`--title`, `--auto-close`, `--open-modal`, `--app-id`; unknown argument or missing value → usage, non-zero exit, no window);
  - the accessibility-module check naming `GTK_MODULES=gail:atk-bridge`;
  - the main window.

  Add the directory to the Cargo workspace's `exclude` list and comment. Verify the following:
  - `cargo metadata` succeeds;
  - in the RHEL 8.6 container, `--bogus`, `--auto-close` without a value and a start without `GTK_MODULES` behave as the spec says;
  - the suite's setup then fails with the module message, not a skip.
- [x] 5.2 Build the core-tier controls and the observables (status label, last-action label, menus, context menu with submenu, combo box, list, tree, group with radio buttons, text field, text area, label, text, image). Verify each surfaced `@Name` against the real tree on the RHEL 8.6 lane before the suites rely on it. Record every GAIL deviation in `apps/test-app-gtk2/README.md`, and turn every behavior GAIL provably cannot expose into a documented skip in `catalog.robot`.
- [x] 5.3 Add the slider, progress bar and tab control, the modeless and modal dialogs (titles = canonical names), `--open-modal` and `--auto-close`. Verify that `just test-acceptance-rhel8` runs `catalog.robot` and `modal.robot` green, and that a run with `--title "Catalog Fixture" --auto-close 5` exits with code 0.
- [x] 5.4 Add GTK 2 to the fixture matrix in `dev-docs/testing-strategy.md` §5.1 and to AGENTS.md's fixture list (C fixture, RHEL 8 lane only). Complete the fixture README: build, CLI, `GTK_MODULES`, deviations. Verify that the README's build command works as written in the container.

## 6. CI job

- [x] 6.1 Add the `acceptance-rhel8` job to `.github/workflows/ci.yml` (design D7):
  - a matrix over `x86_64` on `ubuntu-latest` and `aarch64` on `ubuntu-24.04-arm`, `needs: [build-wheels, build-wheels-linux]`, and no branch or event condition (runs on pull requests too);
  - checkout and download of `wheels-pure-python`, `wheels-linux-<arch>` and `wheels-linux-<arch>-manylinux_2_28` into `wheels/`;
  - `docker run` of `scripts/rhel8-lane.sh` with the same mounts and environment as the recipe;
  - `summary.md` appended to `$GITHUB_STEP_SUMMARY`;
  - on failure, upload of `results/` and the fixture log.

  Verify that the workflow parses and that the job's `docker run` line matches the recipe's arguments.

## 7. Verification

- [x] 7.1 Run `just check`, `just test` and `uv run pytest tests/publishing`; all pass.
- [x] 7.2 Run `robotcode --profile <p> discover tests` for `real-x11`, `real-x11-bare`, `real-wayland` and `real-windows` against a discovery before the change, to confirm that their selections are unchanged; the GTK 2 suites appear only under `real-rhel8`. The session side of the existing lanes is covered by 4.1.
- [x] 7.3 Run the RHEL 8 lane end to end locally: `just build-linux-wheels-manylinux_2_28`, `just build-platynui-wheel`, `just test-acceptance-rhel8`. It passes and leaves `results/output.xml` and `results/summary.md`.
- [x] 7.4 Check by hand on Rocky Linux 9 and in a Wayland session:
  - with both variants in one directory, `uv pip install` picks `manylinux_2_34` on Rocky 9;
  - with the glibc 2.28 wheels in a Wayland session (`XDG_SESSION_TYPE=wayland`), `platynui-cli info` exits non-zero with the X11-only error, and a Robot suite's first BareMetal keyword fails with it;
  - with an X display present and the backend configured as `x11`, `platynui-cli info` starts with the X11 backend.

  Record both results in the change.

  Recorded 2026-12-07 (x86_64, wheels 0.14.0.dev0 built from this change's tree in the manylinux containers):
  - Rocky Linux 9.9 (glibc 2.34) with both variants in one directory: uv and pip installed `manylinux_2_34` for all three projects; Rocky Linux 8.6 (glibc 2.28) installed `manylinux_2_28`.
  - Rocky Linux 8.6, `XDG_SESSION_TYPE=wayland` with an X display: `platynui-cli info` exited 1 with "unsupported platform: Wayland session: this build of PlatynUI supports X11 sessions only, … log in to an X11 session, such as \"GNOME on Xorg\", or set the platform backend to \"x11\" …"; `BareMetal().query("/")` raised `ProviderError` with the same message; `BareMetal(config={"platform": {"backend": "x11"}})` queried the X11 desktop; the CLI with `XDG_SESSION_TYPE=x11` started with the X11 desktop.
- [x] 7.5 After the maintainer has pushed the change, confirm in the CI run:
  - the run produced nine wheel artifacts with 23 wheels in total, among them six `manylinux_2_28` wheels;
  - `acceptance-rhel8` passed on x86_64 and on aarch64 and wrote its summaries;
  - `release_wheels.py` accepts the downloaded set.

  Recorded 2026-12-08, CI run 48032968028 on `6fca7fcc` (all jobs green): nine wheel artifacts with 23 wheels of `0.14.0.dev66`, six of them `manylinux_2_28` (native, CLI and Inspector for x86_64 and aarch64); `acceptance-rhel8` passed 15 of 15 on x86_64 and on aarch64 (Rocky Linux 8.6, glibc 2.28, the installer picked `manylinux_2_28_<arch>`, Mutter); `collect_wheels` accepted the downloaded set as 22 dependency wheels plus the root wheel. The first run (47833326560) had failed on the GTK 3 geometry test's race in the compositor lane and, after its rerun, on the aarch64 image's `armv8` manifest, fixed in `a10770a7`.

## 8. Visible lane and debug shell (design D9)

- [x] 8.1 Move the container start of `just test-acceptance-rhel8` into `scripts/rhel8-container.sh` (`run` and `shell` modes, backend choice, X socket/cookie mounts, Docker hint, `-it` only with a terminal), add `just shell-rhel8`, and let both recipes pass `PLATYNUI_BACKEND=headless` when `headless=true`. Verify that the wheel checks still name the missing wheel and recipe.
- [x] 8.2 Give `scripts/rhel8-lane.sh` the `PLATYNUI_RHEL8_MODE=run|shell` modes and install `xorg-x11-server-Xephyr`. Verify that `just headless=true test-acceptance-rhel8` logs the headless backend and passes.
- [x] 8.3 Verify the visible run: `just test-acceptance-rhel8` on this desktop logs the nested backend, opens a Xephyr window and passes.
- [x] 8.4 Verify the shell with piped commands: `$PLATYNUI_TEST_APP_GTK2_BIN`, `GTK_MODULES`, `platynui-cli list-providers`, and `robot -d /results /src/tests/acceptance/gtk2/modal.robot` passing with its results in the host's `results/`; afterwards no lane container keeps running.
- [x] 8.5 Describe the visible mode, the shell and the Docker hint in `dev-docs/testing-strategy.md` §3, `apps/test-app-gtk2/README.md` and AGENTS.md's heavy-recipe list. Verify that the documented commands match the recipes.

## Workflow follow-up

- Run `openspec validate add-glibc228-linux-wheels --strict` before archiving.
- Archive the change after 7.5, and the follow-up change for the at-spi2-atk `GetActions` crash can then add a regression check to the `real-rhel8` lane.
