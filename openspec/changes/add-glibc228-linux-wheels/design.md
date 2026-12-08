# Design

## Context

See proposal.md for the motivation and `specs/` for the requirements.

**How the Linux platform is put together today (verified in the code):**
- `platynui-platform-linux` depends unconditionally on both sub-platforms (`crates/platform-linux/Cargo.toml:15-17`). It registers two platform factories, `x11` (`crates/platform-linux/src/lib.rs:24-44`) and `wayland` (`:46-84`). The Wayland crate is called in one place only, `create_wayland_bundle` (`:72`).
- `libxkbcommon` is linked only through `platynui-xkb-util`, via the `xkbcommon` crate's plain `#[link(name = "xkbcommon")]`. Of the shipped crates, only `platynui-platform-linux-wayland` uses it (`crates/platform-linux-wayland/src/input/{eis,virtual_input,control_socket}.rs`); `apps/eis-test-client` is not shipped. The symbol RHEL 8 lacks comes from `crates/xkb-util/src/reverse_lookup.rs:198`.
- The runtime asks each factory `can_serve` and uses the first that answers yes. When none does, it warns once ("no platform backend can serve this session"), uses a fallback desktop and keeps the providers working (`crates/runtime/src/runtime/mod.rs:420-445`). A forced backend that is not registered fails with "no platform backend '<id>' is registered" (`:402-407`).
- The three wheel packages set `auditwheel = "skip"` (`packages/{native,cli,inspector}/pyproject.toml`, since `22adba3a`). The `manylinux_2_34` wheels therefore need the system's `libxkbcommon` ≥ 1.0 although they are tagged manylinux. This change leaves that as it is (Non-Goals).
- CI builds Linux wheels in `build-wheels-linux` (`.github/workflows/ci.yml:510-596`), one matrix entry per architecture, inside `quay.io/pypa/manylinux_2_34_*` containers through `PyO3/maturin-action`. Publishing accepts only the artifact set listed in `scripts/release_wheels.py:17-25`. Both the nightly upload (`scripts/publish_dev.py:128`) and the tag release (`.github/workflows/publish.yml:77`) require the CI run's conclusion `success`.
- The Linux lane profiles run through `wrapper` chains ending in `scripts/platynui-robot-session.sh`. That script builds the egui fixture and the Inspector with Cargo (`:63-75`) and hands over the Python fixtures.

**Verified by experiment on 2026-12-07** (in containers; scripts and logs from that session, not in the repo):
- A `manylinux_2_28` build without Wayland, made in a scratch copy with the feature this design describes, needs only glibc 2.28 and passes `--auditwheel check`. `cargo tree -p platynui_native --no-default-features -i platynui-xkb-util` is empty.
- With both variants of one version in a find-links directory, pip and uv installed `manylinux_2_28` on Rocky Linux 8.6 and `manylinux_2_34` on Rocky Linux 9.
- On Rocky Linux 8.6 (at-spi2-core 2.28.0, at-spi2-atk 2.26.2, GTK 2.24.32, Mesa 21.3.4), the glibc 2.28 wheels in a uv-managed Python 3.12:
  - passed a BareMetal suite against a GTK 2 prototype app (menu, entry with umlauts, check box, combo box, button) and against zenity (GTK 3);
  - started the Inspector;
  - ran under `scripts/startxsession.sh --backend headless --no-window-manager` unchanged.
- A GTK 2 app is absent from the AT-SPI tree unless `GTK_MODULES=gail:atk-bridge` is set. The maintainer confirmed that the RHEL 8 desktops in use do not load the modules themselves.
- Mutter 3.32.2 from the 8.6 AppStream runs under Xvfb as `mutter --x11 --replace --sm-disable` once `gnome-settings-daemon` provides its settings schemas (93 extra packages; without them it aborts on the missing `org.gnome.settings-daemon.peripherals.touchscreen` schema). PlatynUI then finds an EWMH window manager named `Mutter`, and the GTK 2 prototype suite passed with window activation turned on. xfwm4 and icewm also run, but exist for EL8 only in EPEL, which is not frozen at 8.6.
- `startxsession.sh` inside the container warns about a missing `/run/user/0` unless `XDG_RUNTIME_DIR` is set.
- In a Wayland session the build without Wayland warns "no platform backend can serve this session … backends=["x11"]" and still answers tree queries; this change replaces that with a hard error (D2).
- `--auditwheel check` on the command line overrides the packages' `auditwheel = "skip"`. A build that links the system's `libxkbcommon` failed with "Your library requires copying the above external libraries".

**Verified while building the GTK 2 fixture** (details in `apps/test-app-gtk2/README.md`):
- GAIL keeps collapsed tree rows and closed combo items on the tree, out of view, so the GTK 2 catalog checks `IsInView` for those two tests instead of the nodes appearing; every other canonical test runs unchanged, and no test is skipped.
- Without `gsd-xsettings`, GTK 2 uses a 250 ms double-click time, shorter than the spacing PlatynUI leaves between two clicks (half its 500 ms default, `crates/runtime/src/pointer.rs:425-427`, since the X11 platform reports no double-click time of its own), so a double-click on a tree row only selects it. A GNOME session on RHEL 8 runs `gsd-xsettings`, which publishes GNOME's 400 ms.

## Goals / Non-Goals

**Goals:**
- A wheel set that installs and works on glibc 2.28 in X11 sessions, chosen automatically by installers.
- A lane that proves it on RHEL 8.6's own packages before anything is published.
- No behavior change for default builds, the `manylinux_2_34` wheels and the existing lanes.

**Non-Goals:**
- Making the `manylinux_2_34` wheels independent of the system's `libxkbcommon` (static linking was shown to work, see D1, but is a separate decision).
- Wayland on glibc 2.28 systems.
- The at-spi2-atk 2.26 `GetActions` crash (own change, see proposal).
- Running the GTK 2 suites on the other Linux lanes (decided with the maintainer).

## Decisions

### D1: Leave Wayland out of the glibc 2.28 variant with a Cargo feature

`platynui-platform-linux` gets `[features] default = ["wayland"]`, with `wayland = ["dep:platynui-platform-linux-wayland"]` and the dependency made optional. The whole Wayland factory block (`lib.rs:46-84`, factory, constants, registration and its tests) is compiled only with the feature.
- `packages/native`, `crates/cli` and `apps/inspector` depend on `platynui-platform-linux` with `default-features = false` and declare `default = ["wayland"]`, `wayland = ["platynui-platform-linux/wayland"]`.
- `packages/cli` and `packages/inspector` pass it on to `platynui-cli` and `platynui-inspector` in the same way.
- A build with `--no-default-features` thus drops Wayland and with it `platynui-xkb-util` and `libxkbcommon`.
- Verified in a scratch copy: both variants pass `cargo check`, and the dependency tree is as described.

`packages/native`'s `mock-provider` feature is unaffected. `--no-default-features` removes only `wayland`, because `default` held nothing before.

Alternatives considered:
- **Link libxkbcommon statically into the 2.28 variant:** works (verified), but adds a C library build to CI and ships a Wayland backend that cannot work on RHEL 8's GNOME 3.32 anyway.
- **Bundle libxkbcommon with `--auditwheel repair`:** rejected, because it crashes the Inspector. winit loads the system's `libxkbcommon` 0.9.1 with `dlopen`, and that library's internal calls bind to the bundled 1.7 copy in the executable's global scope. Backtrace: `atom_intern` ← `xkb_keymap_mod_get_index` (bundled) ← `xkb_state_mod_name_is_active` (`/lib64/libxkbcommon.so.0`).
- **Load libxkbcommon with `dlopen`:** needs a rewrite of `xkb-util` against raw FFI and still finds only 0.9.1 on RHEL 8.

### D2: Refuse a Wayland session with a stub `wayland` factory

Without the `wayland` feature, `platynui-platform-linux` registers a `wayland` factory that keeps the real factory's `can_serve` (`lib.rs:58-63`: the configured backend is `wayland`, or none is configured and the session is Wayland). Its `create` returns `PlatformError::UnsupportedPlatform` (`crates/core/src/platform/error.rs:10`). The details say that this build of PlatynUI supports X11 sessions only and recommend logging in to an X11 session (for example "GNOME on Xorg").

The runtime turns a failing `create` into `ProviderError::InitializationFailed` and does not start (`crates/runtime/src/runtime/mod.rs:421-426` for a detected session, `:415-418` for a configured backend). This is the maintainer's decision: a test run in the wrong session should fail at once with the reason, instead of running without input devices. A configured `x11` backend is unaffected, because the runtime looks up the configured factory by its ID (`:402`), so X11 applications under XWayland stay reachable.

- **Placement:** the stub lives next to `X11Factory` in the crate that knows the feature, and needs no change to the runtime or to the `PlatformFactory` trait.
- **Logging:** none of its own. The error travels to the caller (CLI exit, Robot keyword failure, Inspector startup error), as `dev-docs/error-handling.md`'s log-or-return rule asks.

Alternatives considered:
- **Warn once and keep the degraded runtime (tree reading only):** the first plan, rejected by the maintainer.
- **Leave the factory out entirely:** gives "no platform backend can serve this session" for a detected session, which does not name the cause, and "not registered" for a configured one.

### D3: Extend the existing wheel matrix instead of adding a job

`build-wheels-linux` gets two entries, `x86_64` and `aarch64`, with `variant: -manylinux_2_28`, the `manylinux_2_28` containers, no `before-script-linux` (no `libxkbcommon-devel`) and `extra: --no-default-features --auditwheel check`.
- The existing entries get `variant: ""`, `before: yum install -y libxkbcommon-devel` and `extra: ""`. They build exactly as before.
- The three maturin steps append `${{ matrix.extra }}` and use `${{ matrix.before }}`. The artifact name becomes `wheels-linux-${{ matrix.target }}${{ matrix.variant }}`.
- The runner OS stays `ubuntu-latest` / `ubuntu-24.04-arm`, because the glibc of the build comes from the container, not the runner.

`scripts/release_wheels.py`'s `ARTIFACTS` gains `wheels-linux-x86_64-manylinux_2_28` and `wheels-linux-aarch64-manylinux_2_28`. The test fixture `tests/publishing/conftest.py:19-20` maps them to their platform tags. The platform-consistency check (`PLATFORM_PROJECTS`) needs no change, because all three projects get both variants. The CI header comment, CONTRIBUTING §10 and the spec text move from seven to nine artifacts.

Alternative considered: a separate job that runs on tags only. Rejected, because the nightly dev upload publishes `main` runs and needs the complete set from every run.

### D4: Let the installers choose

The variants share name and version and differ only in the platform tag. pip and uv rank `manylinux_2_X` tags by descending X up to the target's glibc. Verified with `pip debug --verbose`: 24 manylinux tags starting at `2_28` on Rocky 8.6, 30 starting at `2_34` on Rocky 9. No marker, extra or separate project name is needed.

Alternative considered: a separate project (for example `platynui-native-legacy`). Rejected, because `robotframework-PlatynUI` pins `platynui-native` by exact version and name, and users would have to pick.

### D5: A C fixture with a Makefile

`apps/test-app-gtk2` holds `main.c`, a `Makefile` (`pkg-config gtk+-2.0`, output directory selectable through `BUILD_DIR`, because the repository is mounted read-only in the lane) and a README.
- **Why C:** PyGObject does not support GTK 2, and PyGTK is Python 2 only.
- **Workspace:** the directory is added to the Cargo workspace's `exclude` list (`Cargo.toml:9-13`) next to the other non-Rust fixtures.
- **Names:** the fixture names widgets through their ATK objects (`atk_object_set_name`) where GAIL does not take the label. Windows carry their titles.
- **Observables:** the status label and the last-action label put the observable into their text, which GAIL reports as the name.
- **Item names:** list, tree and combo-box items carry the canonical names as their text.
- **Accessibility check:** the fixture checks before showing its window that GAIL is loaded (the main window's accessible is not an `AtkNoOpObject`) and that `GTK_MODULES` names `atk-bridge`. Otherwise it exits non-zero with the remedy.
- **CLI:** parsed by hand (`--title`, `--auto-close`, `--open-modal`, `--app-id`). `--app-id` sets the program class (`g_set_prgname`) and names the log file in the launcher, as for GTK 3.

The suites mirror `tests/acceptance/gtk3`:
- `__init__.robot` with `acceptance real platform:rhel8`;
- `resources/gtk2app.resource`, which launches `PLATYNUI_TEST_APP_GTK2_BIN` directly, pins by ProcessId and fails, not skips, when the binary is missing;
- `catalog.robot` with the canonical test set;
- `modal.robot`.

GTK 3's header-bar and size tests (`gtk-test-app` capability) are not part of the blueprint and are not carried over.

Alternative considered: the small prototype app. Rejected by the maintainer in favour of a blueprint fixture.

### D6: The RHEL 8 lane is a profile with its own session tail

`robot.toml` gets `real-rhel8`, which inherits `real`, includes `platform:rhel8` and excludes `window-manager:none`. Its wrapper is `["scripts/startxsession.sh", "--window-manager", "mutter", "--", "scripts/platynui-rhel8-session.sh"]`. The four other lane profiles add `platform:rhel8` to their excludes.

`scripts/startxsession.sh` gets `--window-manager <icewm|mutter>`, default `icewm`. It starts the chosen manager where it starts `icewm-session` today (`scripts/startxsession.sh:303-317`), Mutter as `mutter --x11 --replace --sm-disable`, and logs it in the line that names the window manager (`:62-66`). `--no-window-manager` keeps working and wins over the option. An unknown name fails before the X server starts.

`platynui-rhel8-session.sh` does the following:
1. refuses a bare invocation;
2. runs `linux-a11y-enable.sh`;
3. builds the GTK 2 fixture with `make` into `${TMPDIR:-/tmp}/platynui-test-app-gtk2`;
4. exports `PLATYNUI_TEST_APP_GTK2_BIN` and `GTK_MODULES=gail:atk-bridge`;
5. starts `/usr/libexec/gsd-xsettings` in the background, as a GNOME session on RHEL 8 does, so GTK 2 gets GNOME's double-click time (found at implementation, see Context); it ends with the X server;
6. `exec`s the appended command.

Reasoning:
- **Why not `platynui-robot-session.sh`:** it builds Rust fixtures with Cargo, the container has no Rust, and the lane must test the wheels, not a source build.
- **Why Mutter:** it is the window manager of an RHEL 8.6 desktop, it ships in the frozen 8.6 AppStream, and it was verified in the container (Context). Window activation and window-manager tests therefore run as on the target system. xfwm4 and icewm need EPEL, whose packages keep moving past 8.6 (maintainer's decision).

Alternative considered: running plain `robot` with `--include platform:rhel8` in the container. Rejected, because the profile is the lane's entry point (capability `acceptance-lane-selection`), and with it `robotcode discover` shows the selection without starting anything.

### D7: One container script for CI and local runs

`scripts/rhel8-lane.sh` runs inside `docker.io/library/rockylinux:8.6`, the Docker official image, with the repository mounted read-only at `/src`, the wheels at `/wheels` and a writable `/results`. It does the following:
1. replaces the image's repositories with the 8.6 BaseOS and AppStream vault URLs, with `gpgcheck=1` against the image's `RPM-GPG-KEY-rockyofficial`;
2. installs `xorg-x11-server-Xvfb mutter gnome-settings-daemon at-spi2-core at-spi2-atk dbus-x11 gtk2-devel gcc make`, writes a machine ID (`dbus-uuidgen --ensure`), exports `XDG_RUNTIME_DIR` (a private directory under `/tmp`), and logs the distribution, the architecture, glibc and the versions of GTK 2, Mutter and the AT-SPI packages. The vault URLs take the architecture from `uname -m`;
3. installs the official uv build with its installer (the latest, as CI's `setup-uv` does) and with it:
   - `uv venv -p 3.12 /opt/venv`;
   - `uv pip install --no-index --find-links /wheels --no-deps` of `platynui-native`, `platynui-cli`, `platynui-inspector` and `robotframework-PlatynUI`, all pinned to the version of the newest `manylinux_2_28` `platynui-native` wheel in `/wheels` (so a newer dev version on PyPI stays out); this is where the installer chooses the variant;
   - then `uv pip install --find-links /wheels "robotframework-PlatynUI[cli,inspector]==<version>" "robotcode[runner]>=2.7.0"` for the dependencies, whose exact pins the first step already satisfies;

   Mounting the host's `uv` was the first plan; it fails where the host's uv is a distribution build that needs a newer glibc (found at implementation: CachyOS's uv needs glibc 2.39). The official build runs on glibc 2.28.
4. checks the installed `WHEEL` tags (`manylinux_2_28`), the import locations below `/opt/venv` and `platynui-cli --version`;
5. runs `cd /src && robotcode --profile real-rhel8 run -d /results`, with `PLATYNUI_BACKEND=headless` set by the caller;
6. writes `robotcode results summary --failed` to `/results/summary.md`.

CI job `acceptance-rhel8`:
- a matrix over `x86_64` (`ubuntu-latest`) and `aarch64` (`ubuntu-24.04-arm`), `needs: [build-wheels, build-wheels-linux]`, no branch or event condition, so it runs on every CI run including pull requests (maintainer's decision);
- the image `docker.io/library/rockylinux:8.6` lists `amd64` and `arm64/v8`, so the same image name serves both entries. `docker.io/rockylinux/rockylinux:8.6` was the first choice; its manifest lists the ARM image as `armv8`, and Docker on the arm64 runner found no matching manifest (found in the first CI run);
- steps: checkout, download `wheels-pure-python`, `wheels-linux-<arch>` and `wheels-linux-<arch>-manylinux_2_28` into `wheels/`, then `docker run` the script;
- on failure it uploads `results/` and the fixture log;
- the summary file goes to `$GITHUB_STEP_SUMMARY`. `just test-summary` is not used, because its `uv run` would sync the whole project environment on the runner.

Local recipes:
- `just test-acceptance-rhel8` runs the same `docker run`/`podman run` against `dist/` and `results/`. It prefers Podman over Docker, and checks before starting that `dist/` holds a `manylinux_2_28` `platynui-native` wheel and the pure-Python wheel.
- `just build-linux-wheels-manylinux_2_28` runs `maturin build --no-default-features --compatibility manylinux_2_28 --auditwheel check` for the three packages in `quay.io/pypa/manylinux_2_28_<host arch>`, with rustup installed in the container and Cargo's registry in a named volume.
- Both recipes are listed as heavy in AGENTS.md.

### D8: Keep the build without Wayland linted and tested

- `just clippy` adds `cargo clippy -p platynui-platform-linux --no-default-features --all-targets -- -D warnings`.
- `just test` adds `cargo nextest run -p platynui-platform-linux --no-default-features`.
- The new Rust tests live in `platynui-platform-linux`: the stub's X11-only error for a detected and for a configured Wayland session, and that a configured `x11` backend is still served. They run in a child process without a display, as the existing tests in `lib.rs` do.
- Only this crate has code under the feature; its dependents only forward it, and the glibc 2.28 wheel build compiles them in every CI run.

### D9: A visible lane and a debug shell, from one host-side script

Added after the first implementation, at the maintainer's request: GTK 2 is tested in the container only (no native GTK 2 lanes, no self-built AT-SPI bridge on hosts that dropped GTK 2), so debugging has to happen in the container too.

`scripts/rhel8-container.sh run [robotcode args…]` and `scripts/rhel8-container.sh shell` start the lane's container; `just test-acceptance-rhel8` and `just shell-rhel8` call them. The script owns what both need: Podman before Docker, the wheel checks, the mounts, handing results back under Docker, and the choice of backend:
- `PLATYNUI_BACKEND=headless` (set by the recipes when `headless=true`, the default under `CI`) or no X display → Xvfb, as before.
- Otherwise, for a local display `:N` whose socket exists, that one socket file goes into the container as `/tmp/.X11-unix/X99` with `DISPLAY=:99`, and the lane's `startxsession.sh` picks its nested backend: a Xephyr window on the host's display. Verified at implementation: a rootless Podman container reaches the host's XWayland display through the socket alone, because it runs as the host user.
  - **Never the host's `/tmp/.X11-unix` directory.** The first implementation mounted it, and the container's Xephyr, which picks its display number by the lock files in the container's own `/tmp`, took `:0`, replaced the host display's socket file and removed it on exit: the host's niri/Xwayland session kept only its abstract socket until the next login. A bind-mounted socket file cannot be removed, and the container's other display numbers stay private to it.
  - When `XAUTHORITY` names a cookie file and `xauth` is available, the script writes the display's cookie for `unix:99` under the host's name into a private temporary file, mounts it, and gives the container the host's hostname, which the cookie is keyed by.
  - Under Docker the container runs as root, which an X server that admits only the host user refuses; the script prints the `xhost +SI:localuser:root` hint before starting.
- The shell needs a terminal: `-it` when stdin is one, `-i` otherwise, so the shell also reads piped commands.

`scripts/rhel8-lane.sh` takes `PLATYNUI_RHEL8_MODE=run|shell`. Both modes install and check the same way; `shell` then `exec`s `startxsession.sh --window-manager mutter -- platynui-rhel8-session.sh bash`, so the shell inherits everything the session tail prepares, and the session ends with it. The lane installs `xorg-x11-server-Xephyr` for the nested backend. CI keeps its explicit `docker run` of `rhel8-lane.sh` (headless, mode `run`).

Alternative considered: running the container against the host's display directly, without Xephyr. Rejected: the session's window manager, keyboard layout and AT-SPI bus would mix with the host desktop's.

## Risks / Trade-offs

- **[Rocky's vault moves or is unreachable]** → The lane fails before any suite with the dnf error. The mirror URL lives in one place in `rhel8-lane.sh`; switching to `rockylinux:8` (8.10, same glibc) is a one-line fallback.
- **[GAIL does not expose a catalog behavior]** → Documented skip with the limitation named, as the blueprint allows. The fixture README records each one.
- **[A failing keyword lists all attributes and hits the at-spi2-atk `GetActions` crash]** → The fixture would die and hide the first failure. The GTK 2 suites read single attributes. If a failure message turns out to enumerate attributes, the follow-up `GetActions` change fixes it; until then the fixture's log shows the crash.
- **[glibc 2.28–2.33 distributions with wlroots compositors lose Wayland]** → Their GNOME versions have no libei anyway. The README names the limit, and source builds keep Wayland.
- **[Mutter needs more of GNOME than its own package]** → `gnome-settings-daemon` for its schemas, found by experiment. If a later run aborts on another missing schema, the lane fails at session start with Mutter's message; the fix is one more package in `rhel8-lane.sh`.
- **[A test run in a Wayland session now fails where it used to degrade]** → Intended (D2). The error names the remedy, and a configured `x11` backend remains as an explicit way out.
- **[Two more wheel builds and two lane runs per CI run, pull requests included]** → They run in parallel with the existing jobs; wall time grows by the lane's few minutes after the wheel stage, CI minutes grow accordingly.
- **[RHEL 8.6 is out of Red Hat's update support]** (EUS ended 2024-05-31, E4S 2026-05-31) → The lane pins 8.6 because that is the target system; the glibc floor stays valid for every RHEL 8 minor.

## Migration Plan

- **Additive:** nothing existing changes behavior. Default features keep Wayland, and the `manylinux_2_34` wheels, the existing lanes and local builds are unchanged.
- **Native rebuild:** only for the new variant, which CI builds. Developers need no rebuild.
- **Rollout:** a run on `main` produces nine artifacts. The next nightly upload publishes 23 wheels; the `manylinux_2_28` wheels appear next to the existing ones on PyPI.
- **Rollback:** remove the two matrix entries, the two artifact names, the `acceptance-rhel8` job and the profile's excludes. The Cargo feature can stay, because it is inert while on by default. Wheels already on PyPI stay there; installers on glibc 2.34+ keep choosing `manylinux_2_34`.
