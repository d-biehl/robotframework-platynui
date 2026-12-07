# PlatynUI development task runner
# See CONTRIBUTING.md for contributor workflow details.

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# XDG data directory for local installs (only meaningful on Linux)
xdg_data_home := if os() == "linux" { env("XDG_DATA_HOME", env("HOME") / ".local" / "share") } else { "" }
python_executable := if os() == "windows" { justfile_directory() / ".venv" / "Scripts" / "python.exe" } else { justfile_directory() / ".venv" / "bin" / "python" }
export PYO3_PYTHON := env("PYO3_PYTHON", python_executable)
windows_rust_target := env("PLATYNUI_WINDOWS_TARGET", "x86_64-pc-windows-gnu")
windows_rust_packages := "--package platynui-core --package platynui-log-filter --package platynui-process --package platynui-link --package platynui-xpath --package platynui-runtime --package platynui-platform-windows --package platynui-provider-windows-uia --package platynui-provider-java-jab --package platynui-provider-java --package platynui-cli --package platynui-inspector --package platynui-cli-bin --package platynui-inspector-bin --package platynui-win32-test-window"
macos_arm_rust_target := env("PLATYNUI_MACOS_ARM_TARGET", "aarch64-apple-darwin")
macos_rust_packages := "--package platynui-core --package platynui-log-filter --package platynui-process --package platynui-link --package platynui-xpath --package platynui-runtime --package platynui-platform-macos --package platynui-provider-macos-ax --package platynui-cli --package platynui-inspector --package platynui-cli-bin --package platynui-inspector-bin"
# Built platynui-test-app-egui binary the acceptance suites launch (via PLATYNUI_TEST_APP_BIN).
egui_test_app := justfile_directory() / "target" / "debug" / if os() == "windows" { "platynui-test-app-egui.exe" } else { "platynui-test-app-egui" }
# The 32-bit Win32 test window the Windows lane launches (via PLATYNUI_WIN32_TEST_WINDOW_X86).
win32_test_window_x86 := justfile_directory() / "target" / "i686-pc-windows-msvc" / "debug" / "platynui-win32-test-window.exe"
# Built platynui-inspector-rs binary the inspector-picker acceptance suite launches (via PLATYNUI_INSPECTOR_BIN).
inspector_bin := justfile_directory() / "target" / "debug" / if os() == "windows" { "platynui-inspector-rs.exe" } else { "platynui-inspector-rs" }
# Qt test app on Windows (handed over via PLATYNUI_TEST_APP_QT_*). Paths must be ABSOLUTE — a relative
# interpreter fails CreateProcess with FileNotFoundError. The project venv holds PySide6 (from the
# build-native sync), but its python.exe is a uv TRAMPOLINE: launching it spawns the real interpreter as a
# CHILD with a different PID, which breaks the tests' @ProcessId window-pinning (and orphans the child on
# teardown). The recipe below therefore launches the BASE interpreter directly and redirects it into the venv
# via __PYVENV_LAUNCHER__ (the mechanism the trampoline itself uses), so the launched PID owns the window.
qt_venv_python := justfile_directory() / ".venv" / "Scripts" / "python.exe"
qt_app_main := justfile_directory() / "apps" / "test-app-qt" / "main.py"
# QML (Qt Quick) test app — same launch mechanics as the Qt Widgets app (base
# interpreter + __PYVENV_LAUNCHER__ redirect, handed over via PLATYNUI_TEST_APP_QML_*).
qml_app_main := justfile_directory() / "apps" / "test-app-qml" / "main.py"
# PlatynUI Java agent (self-contained Gradle product project — see java/agent/README.md).
# Built only by `just build-java-agent` and the recipes that need it; `build-native`
# stays JDK-free on purpose (a missing JAR is a runtime diagnostic, not a build failure).
java_agent_dir := justfile_directory() / "java" / "agent"
java_agent_jar := java_agent_dir / "build" / "libs" / "platynui-agent.jar"
# Where the JAR is staged so the platynui-provider-java wheel carries it.
provider_java_agent_dir := justfile_directory() / "packages" / "provider-java" / "src" / "platynui_provider_java" / "agent"
# Swing test app (self-contained Gradle project — see apps/test-app-swing/README.md).
# The build writes the provisioned JVM paths (java8 = default launch runtime,
# java21 = compile toolchain) to java-launchers.properties; the run/acceptance
# recipes resolve the launch JVM from there and fall back to the PATH `java`.
swing_app_dir := justfile_directory() / "apps" / "test-app-swing"
swing_app_classes := swing_app_dir / "build" / "classes" / "java" / "main"
swing_app_launchers := swing_app_dir / "build" / "java-launchers.properties"
# headless runs the Linux acceptance lane with no visible window (compositor uses
# its headless backend, X11 runs under Xvfb). Defaults to true under CI (the
# conventional `CI` env var is set); override anywhere with `just headless=… …`.
headless := if env("CI", "") != "" { "true" } else { "false" }

# When "true", the build recipes that default to debug — `build` (cargo) and the
# maturin-develop installs (build-native, build-cli, build-inspector,
# build-native-mock) — compile in release mode. The *-wheel recipes always use
# the `dist` profile (release plus LTO and stripping, see the root Cargo.toml) and
# ignore this. Override per-invocation, e.g. `just release=true build`.
release := "false"

pre_push_cross_command := if os() == "linux" {
    "if [ \"$(git config --bool platynui.pre-push-cross-targets || true)\" != \"true\" ]; then echo \"Skipping optional Linux cross-target checks. Enable with: just hooks-cross-enable\"; else just cross-target-checks; fi"
} else {
    "echo \"Skipping optional Linux cross-target checks on " + os() + ".\""
}

# ─── Default ────────────────────────────────────────────────────────────────────

# List available recipes
default:
    @just --list

# ─── Bootstrap ──────────────────────────────────────────────────────────────────

# Bootstrap the full development environment
bootstrap: _check-pygobject-build-deps
    uv sync --dev --all-packages --all-groups --all-extras --no-install-workspace

# PyGObject (the GTK test apps' bindings) has no Linux wheels, so `uv sync` builds
# it from source. Check its build dependencies first, so a missing one is named
# here instead of failing deep inside the meson log of the build.
[linux]
_check-pygobject-build-deps:
    #!/usr/bin/env bash
    set -euo pipefail
    missing=()
    command -v cc >/dev/null || missing+=("a C compiler (gcc)")
    if ! command -v pkg-config >/dev/null; then
        missing+=("pkg-config")
    else
        pkg-config --exists girepository-2.0 || missing+=("girepository-2.0 >= GLib 2.80 (libgirepository-2.0-dev)")
        pkg-config --exists cairo || missing+=("cairo (libcairo2-dev)")
    fi
    if (( ${#missing[@]} )); then
        list=$(printf '%s, ' "${missing[@]}")
        echo "PyGObject is built from source on Linux and needs: ${list%, }." >&2
        echo "On Debian/Ubuntu: sudo apt install libgirepository-2.0-dev libcairo2-dev pkg-config gcc" >&2
        exit 1
    fi

[windows]
_check-pygobject-build-deps:
    @Write-Output "PyGObject is Linux-only; nothing to check."

[macos]
_check-pygobject-build-deps:
    @echo "PyGObject is Linux-only; nothing to check."

# ─── Build ──────────────────────────────────────────────────────────────────────

# Build all Rust crates
build:
    cargo build --workspace --all-targets {{ if release == "true" { "--release" } else { "" } }}

# Build native Python package (with optional features)
build-native *FEATURES:
    uv run maturin develop -m packages/native/Cargo.toml --uv {{ if release == "true" { "--release" } else { "" } }} {{ if FEATURES != "" { "--features " + FEATURES } else { "" } }}

# Build release wheel for native Python package
build-native-wheel *ARGS:
    uv run --no-sync maturin build --profile dist -m packages/native/Cargo.toml -o dist {{ ARGS }}

# Build CLI Python package
build-cli:
    uv run maturin develop -m packages/cli/Cargo.toml --uv {{ if release == "true" { "--release" } else { "" } }}

# Build release wheel for CLI Python package
build-cli-wheel *ARGS:
    uv run --no-sync maturin build --profile dist -m packages/cli/Cargo.toml -o dist {{ ARGS }}

# Build Inspector Python package
build-inspector:
    uv run maturin develop -m packages/inspector/Cargo.toml --uv {{ if release == "true" { "--release" } else { "" } }}

# Build release wheel for Inspector Python package
build-inspector-wheel *ARGS:
    uv run --no-sync maturin build --profile dist -m packages/inspector/Cargo.toml -o dist {{ ARGS }}

# Build release wheel for robotframework-PlatynUI package
build-platynui-wheel:
    uv build --wheel -o dist

# The wheels for glibc 2.28 systems such as RHEL 8 (X11 only: built without the
# `wayland` feature, so they need no libxkbcommon). They are built in the
# manylinux_2_28 container of this machine's architecture, with Podman or Docker;
# the Rust toolchain, Cargo's registry and the build output stay in the volume
# `platynui-manylinux_2_28-cache` between runs. Heavy: takes minutes.
# Build the manylinux_2_28 (glibc 2.28, X11-only) wheels of native, CLI and Inspector
[linux]
build-linux-wheels-manylinux_2_28 profile="dist":
    #!/usr/bin/env bash
    set -euo pipefail
    engine="$(command -v podman || command -v docker || true)"
    if [ -z "$engine" ]; then
        echo "build-linux-wheels-manylinux_2_28 needs Podman or Docker on PATH." >&2
        exit 1
    fi
    mkdir -p dist
    # Rootless Podman maps the container's root to this user already; Docker's
    # root is the host's, so only Docker needs the wheels handed back.
    owner=()
    if [ "$(basename "$engine")" = docker ]; then
        owner=(-e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)")
    fi
    "$engine" run --rm \
        -v "$PWD:/io" -w /io \
        -v platynui-manylinux_2_28-cache:/cache \
        "${owner[@]}" \
        "quay.io/pypa/manylinux_2_28_$(uname -m):latest" \
        bash scripts/build-wheels-manylinux_2_28.sh "{{ profile }}"

# Stages java/agent/build/libs/platynui-agent.jar into the package so the wheel
# carries it. The JAR is a build artifact and is never committed — a stale
# committed copy is the one drift the exact-version handshake cannot catch.
# Build the Java agent JAR and stage it into its delivery package
[unix]
build-provider-java: build-java-agent
    mkdir -p "{{ provider_java_agent_dir }}"
    cp "{{ java_agent_jar }}" "{{ provider_java_agent_dir }}/platynui-agent.jar"

# Stages java/agent/build/libs/platynui-agent.jar into the package so the wheel
# carries it. The JAR is a build artifact and is never committed — a stale
# committed copy is the one drift the exact-version handshake cannot catch.
# Build the Java agent JAR and stage it into its delivery package
[windows]
build-provider-java: build-java-agent
    New-Item -ItemType Directory -Force -Path "{{ provider_java_agent_dir }}" | Out-Null; Copy-Item -Force "{{ java_agent_jar }}" "{{ provider_java_agent_dir }}\platynui-agent.jar"

# Installing this package IS the consent for in-JVM instrumentation, so nothing
# else installs it for you — not `build-native`, not `build-inspector`. Which
# means a developer who builds from source and then looks at a Swing app sees the
# Access Bridge, correctly and confusingly: the agent backend is there, it just
# finds no JAR to inject. `--no-deps` keeps this additive, so it cannot disturb
# the editable maturin installs in the same environment.
# Install the agent's delivery package into the dev environment (enables the agent backend)
install-provider-java: build-provider-java
    uv pip install --no-deps -e packages/provider-java

# The JAR is MANDATORY here: a release wheel without it would install as a
# working package that silently provides no Java support.
# Build release wheel for the platynui-provider-java package (carries the agent JAR)
build-provider-java-wheel: build-provider-java
    uv build --wheel packages/provider-java -o dist

# Build all Python packages (native + CLI + Inspector)
build-all-python: build-native build-cli build-inspector

# Build all release wheels
build-all-wheels: build-platynui-wheel build-native-wheel build-cli-wheel build-inspector-wheel build-provider-java-wheel

# Build native Python package with mock-provider feature
build-native-mock:
    uv run maturin develop -m packages/native/Cargo.toml --uv {{ if release == "true" { "--release" } else { "" } }} --features mock-provider

# Remove local build and test artifacts, keeping .venv and tool caches
clean:
    cargo clean
    git clean -fdX -- build dist wheelhouse wheels results .pytest_cache ':(glob)packages/*/target' ':(glob)packages/*/build' ':(glob)packages/*/dist'

# ─── Documentation ──────────────────────────────────────────────────────────────

# Build Rust API documentation
doc:
    cargo doc --workspace --no-deps --exclude platynui-cli-bin --exclude platynui-inspector-bin

# ─── Check ──────────────────────────────────────────────────────────────────────

# Format all Rust code
fmt:
    cargo fmt --all

# Check Rust formatting without applying changes
fmt-check:
    cargo fmt --all -- --check

# Run clippy with strict warnings
clippy: _clippy-without-wayland
    cargo clippy --workspace --all-targets -- -D warnings

# The manylinux_2_28 wheels build the Linux platform without its default `wayland`
# feature. platynui-platform-linux is the only crate with code under that feature,
# so lint and test it in that form too; its dependents only forward the feature.
[linux]
_clippy-without-wayland:
    cargo clippy -p platynui-platform-linux --no-default-features --all-targets -- -D warnings

[windows]
_clippy-without-wayland:
    @Write-Output "The wayland feature is Linux-only; nothing to lint."

[macos]
_clippy-without-wayland:
    @echo "The wayland feature is Linux-only; nothing to lint."

# Type-check Windows-relevant Rust crates for Windows from Linux
[linux]
check-windows: _check-windows-cross-tools
    cargo check --all-targets --target {{ windows_rust_target }} {{ windows_rust_packages }}

# Type-check macOS ARM-relevant Rust crates from Linux
[linux]
check-macos-arm: _check-macos-cross-tools
    cargo check --all-targets --target {{ macos_arm_rust_target }} {{ macos_rust_packages }}

# Run clippy for Windows-relevant Rust crates from Linux
[linux]
clippy-windows: _check-windows-cross-tools
    cargo clippy --all-targets --target {{ windows_rust_target }} {{ windows_rust_packages }} -- -D warnings

# Run clippy for macOS ARM-relevant Rust crates from Linux
[linux]
clippy-macos-arm: _check-macos-cross-tools
    cargo clippy --all-targets --target {{ macos_arm_rust_target }} {{ macos_rust_packages }} -- -D warnings

# Lint Python code
ruff:
    uv run ruff check

# Type-check Python code (scope comes from [tool.mypy] files in pyproject.toml).
# The Python fixture apps are standalone PEP 723 scripts that all share the module
# name "main", so each needs its own mypy invocation (see the note in pyproject.toml).
mypy:
    uv run mypy
    uv run mypy --no-warn-unused-configs apps/test-app-qt/main.py
    uv run mypy --no-warn-unused-configs apps/test-app-qml/main.py
    uv run mypy --no-warn-unused-configs apps/test-app-gtk3/main.py
    uv run mypy --no-warn-unused-configs apps/test-app-gtk4/main.py
    uv run mypy --no-warn-unused-configs apps/large-tree-qt/main.py apps/large-tree-qt/measure_snapshot_memory.py

# Run all checks (format, clippy, ruff, mypy)
check: fmt clippy ruff mypy
    @echo "All checks passed."

# ─── Git Hooks ─────────────────────────────────────────────────────────────────

# Install pre-commit, commit-msg, and pre-push hooks
hooks-install:
    uv run pre-commit install --install-hooks

# Alias for explicit push-gate setup
hooks-install-push: hooks-install
    @echo "pre-push is installed by hooks-install."

# Run pre-commit stage hooks against all files
hooks-run:
    uv run pre-commit run --all-files

# Run the pre-push hook manually
hooks-run-push:
    uv run pre-commit run --hook-stage pre-push --all-files

# Run Linux cross-target checks manually
[linux]
hooks-run-cross:
    just cross-target-checks

# Enable optional Linux cross-target checks before each push
hooks-cross-enable:
    git config platynui.pre-push-cross-targets true
    @echo "Optional Linux cross-target pre-push checks enabled."

# Disable optional Linux cross-target checks before each push
hooks-cross-disable:
    git config --unset platynui.pre-push-cross-targets || true
    @echo "Optional Linux cross-target pre-push checks disabled."

# Run optional Linux cross-target checks from the pre-push hook when enabled
hooks-pre-push-cross:
    @{{ pre_push_cross_command }}

# Update remote pre-commit hook revisions
hooks-update:
    uv run pre-commit autoupdate

# Remove installed git hooks managed by pre-commit
hooks-uninstall:
    uv run pre-commit uninstall --hook-type pre-commit
    uv run pre-commit uninstall --hook-type commit-msg
    uv run pre-commit uninstall --hook-type pre-push

# ─── Test ───────────────────────────────────────────────────────────────────────

# Run all Rust tests
test: _test-without-wayland
    cargo nextest run --workspace --no-fail-fast

# See _clippy-without-wayland.
[linux]
_test-without-wayland:
    cargo nextest run -p platynui-platform-linux --no-default-features --no-fail-fast

[windows]
_test-without-wayland:
    @Write-Output "The wayland feature is Linux-only; nothing to test."

[macos]
_test-without-wayland:
    @echo "The wayland feature is Linux-only; nothing to test."

# Run tests for a specific crate
test-crate crate:
    cargo nextest run -p {{ crate }} --no-fail-fast

# Unprivileged user namespaces are a HARD prerequisite — a missing one fails the
# run rather than silently skipping the coverage. Deliberately not part of
# `just test`: the test is `#[ignore]`d because not every machine allows them
# (AppArmor blocks them on stock Ubuntu 24.04).
# Run the compositor's PID-namespace checks (a client the compositor cannot see)
[linux]
test-compositor-pidns:
    cargo nextest run -p platynui-wayland-compositor --run-ignored ignored-only -E 'binary(pidns_tests)'

# `unshare` with unprivileged user namespaces, control over the next PID inside
# them (/proc/sys/kernel/ns_last_pid) and the selected bus daemon are HARD
# prerequisites — a missing one fails the run rather than silently skipping the
# coverage; dbus-broker additionally needs a user session. Local only and
# deliberately not part of `just test`. Covering both implementations means one
# run each: `just test-atspi-pidns dbus-daemon`, `just test-atspi-pidns dbus-broker`.
# Run the AT-SPI process-identity checks across PID namespaces (DAEMON: dbus-daemon | dbus-broker)
[linux]
test-atspi-pidns DAEMON:
    PLATYNUI_PIDNS_DAEMON={{ DAEMON }} cargo nextest run -p platynui-provider-atspi --lib --run-ignored ignored-only -E 'test(/^pidns_harness::/)' --no-capture

# `unshare` with unprivileged user namespaces and `Xvfb` are HARD prerequisites —
# a missing one fails the run rather than silently skipping the coverage. Local
# only and deliberately not part of `just test`.
# Run the X11 hit-test's own-window checks across PID namespaces
[linux]
test-x11-pidns:
    cargo nextest run -p platynui-platform-linux-x11 --run-ignored ignored-only -E 'binary(pidns_tests)' --no-capture

# `unshare` with unprivileged user namespaces (on distributions that restrict
# them, e.g. stock Ubuntu 24.04: `sudo sysctl -w
# kernel.apparmor_restrict_unprivileged_userns=0`), `dbus-run-session`, the
# AT-SPI binaries and PyGObject with libatspi's typelib are HARD prerequisites —
# a missing one fails the run rather than silently skipping the coverage. Drives
# scripts/wayland-sidecar-harness.sh.
# Local only and deliberately not part of `just test`.
# Run the Wayland compositor identification checks from a sibling PID namespace
[linux]
test-wayland-pidns:
    cargo build -p platynui-wayland-compositor -p platynui-wayland-compositor-ctl -p platynui-test-app-egui
    cargo build -p platynui-cli --bin platynui-cli-rs
    cargo nextest run -p platynui-platform-linux-wayland --run-ignored ignored-only -E 'binary(pidns_tests)' --no-capture

# Run Python tests (builds native package with mock-provider first)
test-python: build-native-mock
    uv run pytest -v --tb=short --maxfail=3

# Run the mock-backed BareMetal Robot Framework suites via the `mock` profile (tag
# `mock`, paths tests/BareMetal). They use the built-in mock tree (use_mock=True),
# so they need no display and run on any OS; builds the mock-provider native module
# first. ARGS pass through to robotcode.
test-baremetal *ARGS: build-native-mock
    uv run robotcode --profile mock run {{ ARGS }}

# Print a Markdown summary of the most recent Robot Framework run (results/output.xml).
# Reads only the output file (no build needed); feed a CI step summary with
# `just test-summary >> "$GITHUB_STEP_SUMMARY"`. ARGS pass through to robotcode results.
test-summary *ARGS:
    @uv run robotcode results summary --failed {{ ARGS }}

# Run all tests (Rust + Python)
test-all: test test-python

# ─── Acceptance (real desktop, needs the non-mock build) ──────────────────────────
#
# The acceptance lane (tests/acceptance, tags `acceptance` + `real`) drives the real platform
# provider against the test apps there. Each recipe rebuilds the non-mock
# native module first (a mock-provider build would silently resolve the built-in
# mock tree instead). Robot Framework launches the app instance(s) itself. Each
# recipe runs its lane profile (`real-wayland`, `real-x11`, `real-windows`), which
# excludes foreign `platform:*` tags — see robot.toml. On Linux the profile's
# `wrapper` brings the session up and extra ARGS are appended to
# `robotcode --profile … run`; on Windows they replace the default command.
#
# headless defaults to true under CI (the `CI` env var) and runs the Linux backends
# with no visible window — the compositor uses its headless backend and X11 runs
# under Xvfb (needs a GPU render node or Mesa software GL so egui can render). Force
# it anywhere with `just headless=true …`, or disable in CI with `headless=false`.

# The compositor lane runs first; like any `just` dependency chain, a failing lane stops
# the run, so the X11 lane only runs once the compositor lane has passed.
# Run the egui acceptance lane on this OS (Linux: compositor, X11, and X11 without a
# window manager). Honors headless.
[linux]
test-acceptance: test-acceptance-compositor test-acceptance-x11 test-acceptance-x11-bare

# Run the egui acceptance lane on this OS (Windows: the real desktop).
[windows]
test-acceptance: test-acceptance-windows

# Run the egui acceptance lane under the PlatynUI Wayland compositor.
# The session comes from the profile's `wrapper` (robot.toml) — robotcode brings
# the compositor session up around the run itself, so this is a plain robotcode
# invocation and the same command works from the IDE or the debugger.
[linux]
test-acceptance-compositor *ARGS: build-native
    {{ if headless == "true" { "PLATYNUI_BACKEND=headless " } else { "" } }}uv run robotcode --profile real-wayland run {{ ARGS }}

# Run the egui acceptance lane under an isolated X11 session (Xephyr; Xvfb when headless).
[linux]
test-acceptance-x11 *ARGS: build-native
    {{ if headless == "true" { "PLATYNUI_BACKEND=headless " } else { "" } }}uv run robotcode --profile real-x11 run {{ ARGS }}

# Run the acceptance lane under an isolated X11 session in which no window manager runs.
[linux]
test-acceptance-x11-bare *ARGS: build-native
    {{ if headless == "true" { "PLATYNUI_BACKEND=headless " } else { "" } }}uv run robotcode --profile real-x11-bare run {{ ARGS }}

# The RHEL 8 lane (profile `real-rhel8`): the manylinux_2_28 wheels from dist/ on
# Rocky Linux 8.6 with RHEL 8.6's packages, the GTK 2 suites in a headless X11
# session managed by Mutter. It runs in a container of this machine's architecture
# (Podman or Docker) with the repository mounted read-only, exactly as CI's
# acceptance-rhel8 job does (scripts/rhel8-lane.sh); results land in results/.
# Build the wheels first: `just build-linux-wheels-manylinux_2_28` and
# `just build-platynui-wheel`. ARGS pass through to `robotcode run`, e.g.
# `--suite '*.Gtk2.Modal' -X`. Heavy: takes minutes.
# Run the RHEL 8.6 acceptance lane (manylinux_2_28 wheels, GTK 2) in a container
[linux]
test-acceptance-rhel8 *ARGS:
    #!/usr/bin/env bash
    set -euo pipefail
    engine="$(command -v podman || command -v docker || true)"
    if [ -z "$engine" ]; then
        echo "test-acceptance-rhel8 needs Podman or Docker on PATH." >&2
        exit 1
    fi
    native="$(find dist -maxdepth 1 -name 'platynui_native-*-manylinux_2_28_*.whl' 2>/dev/null | sort -V | tail -1)"
    if [ -z "$native" ]; then
        echo "dist/ holds no manylinux_2_28 platynui-native wheel; build it with \`just build-linux-wheels-manylinux_2_28\`." >&2
        exit 1
    fi
    version="$(basename "$native" | cut -d- -f2)"
    if [ ! -f "dist/robotframework_platynui-$version-py3-none-any.whl" ]; then
        echo "dist/ holds no robotframework_platynui $version wheel to go with $(basename "$native"); build it with \`just build-platynui-wheel\`." >&2
        exit 1
    fi
    mkdir -p results
    # Rootless Podman maps the container's root to this user; Docker's root is the
    # host's, so only Docker needs results/ handed back.
    owner=()
    if [ "$(basename "$engine")" = docker ]; then
        owner=(-e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)")
    fi
    "$engine" run --rm \
        -v "$PWD:/src:ro" -v "$PWD/dist:/wheels:ro" -v "$PWD/results:/results" \
        -e PLATYNUI_BACKEND=headless -e PLATYNUI_RHEL8_RUN_ARGS="{{ ARGS }}" \
        "${owner[@]}" \
        docker.io/rockylinux/rockylinux:8.6 bash /src/scripts/rhel8-lane.sh

# Run the acceptance lane on the native Windows desktop (UIA + Java providers).
# No isolated session — the suites launch the apps on the real desktop. Builds
# the egui test app AND the Inspector binary (the inspector-picker suite
# launches it); PySide6 (a dev dependency) is already in the project venv from
# the build-native sync. All fixtures are handed over via the
# PLATYNUI_TEST_APP_* / PLATYNUI_INSPECTOR_BIN env vars (Robot Framework
# launches them). The Swing fixture (Gradle wrapper, self-provisioned JVMs) is
# a HARD prerequisite: a failed build fails the lane — the swing suites are
# selected by the real-windows profile and never skip. The fixture runs on the
# provisioned Java 8 runtime (PLATYNUI_TEST_APP_SWING_JAVA, from
# java-launchers.properties). The 32-bit Win32 test window is a hard
# prerequisite as well (PLATYNUI_WIN32_TEST_WINDOW_X86); it needs the Rust
# target i686-pc-windows-msvc.
[windows]
test-acceptance-windows *ARGS: build-native
    cargo build -p platynui-test-app-egui -p platynui-inspector
    just build-test-app-swing
    just build-win32-test-window-x86
    just build-java-agent
    just test-java-agent
    $env:PLATYNUI_WIN32_TEST_WINDOW_X86 = "{{ win32_test_window_x86 }}"; $env:PLATYNUI_TEST_APP_SWING_CLASSES = "{{ swing_app_classes }}"; if (Test-Path "{{ swing_app_launchers }}") { $env:PLATYNUI_TEST_APP_SWING_JAVA = ((Get-Content -Raw "{{ swing_app_launchers }}") | ConvertFrom-StringData).java8 }; $env:PLATYNUI_JAVA_AGENT_JAR = "{{ java_agent_jar }}"; cargo nextest run -p platynui-provider-java -p platynui-java-agent -p platynui-process --run-ignored ignored-only
    $qtBasePy = & "{{ qt_venv_python }}" -c "import sys; print(sys._base_executable)"; $env:PLATYNUI_WIN32_TEST_WINDOW_X86 = "{{ win32_test_window_x86 }}"; $env:PLATYNUI_TEST_APP_BIN = "{{ egui_test_app }}"; $env:PLATYNUI_INSPECTOR_BIN = "{{ inspector_bin }}"; $env:PLATYNUI_TEST_APP_QT_PYTHON = $qtBasePy; $env:PLATYNUI_TEST_APP_QT_PYVENV_LAUNCHER = "{{ qt_venv_python }}"; $env:PLATYNUI_TEST_APP_QT_MAIN = "{{ qt_app_main }}"; $env:PLATYNUI_TEST_APP_QML_PYTHON = $qtBasePy; $env:PLATYNUI_TEST_APP_QML_PYVENV_LAUNCHER = "{{ qt_venv_python }}"; $env:PLATYNUI_TEST_APP_QML_MAIN = "{{ qml_app_main }}"; $env:PLATYNUI_TEST_APP_SWING_CLASSES = "{{ swing_app_classes }}"; if (Test-Path "{{ swing_app_launchers }}") { $env:PLATYNUI_TEST_APP_SWING_JAVA = ((Get-Content -Raw "{{ swing_app_launchers }}") | ConvertFrom-StringData).java8 }; uv run --no-sync robotcode {{ if ARGS != "" { ARGS } else { "--profile real-windows run" } }}

# The 32-bit process of the process-attribute suite: its bitness follows the
# build target. Needs `rustup target add i686-pc-windows-msvc` and the MSVC x86
# libraries (the x64/x86 build tools of Visual Studio's C++ workload).
# Build the Win32 test window for 32-bit x86
[windows]
build-win32-test-window-x86:
    cargo build -p platynui-win32-test-window --target i686-pc-windows-msvc

# Run the QML (Qt Quick) test app on the project venv (PySide6 is a dev
# dependency, installed by `uv sync`). Extra args are forwarded to the app.
run-test-app-qml *ARGS:
    uv run python apps/test-app-qml/main.py {{ ARGS }}

# Positional arguments keep a quoted value, such as a title with spaces, whole.
# Run the GTK 3 test app (Linux; PyGObject comes with `just bootstrap`)
[linux]
[positional-arguments]
run-test-app-gtk3 *ARGS:
    uv run --no-sync python apps/test-app-gtk3/main.py "$@"

# Positional arguments keep a quoted value, such as a title with spaces, whole.
# Run the GTK 4 test app (Linux; PyGObject comes with `just bootstrap`)
[linux]
[positional-arguments]
run-test-app-gtk4 *ARGS:
    uv run --no-sync python apps/test-app-gtk4/main.py "$@"

# ─── Java Agent (the artifact loaded INTO a target JVM) ────────────────────────

# Needs only a `java` 8+ on PATH: the Gradle daemon JVM and the JDK 21 compile
# toolchain are auto-provisioned — network access required on the first build.
# Output: java/agent/build/libs/platynui-agent.jar.
# Build the PlatynUI Java agent JAR (the artifact loaded into a target JVM)
[unix]
build-java-agent:
    cd "{{ java_agent_dir }}" && ./gradlew --console=plain agentJar

# Covers the agent-side logic that has no Rust counterpart: the weak-reference
# element registry, the toolkit-thread deadline (a wedged thread must be
# abandoned, not interrupted), and the hand-rolled JSON layer. JUnit is a
# test-scope dependency and never reaches the JAR.
# Run the Java agent's own unit tests
[unix]
test-java-agent:
    cd "{{ java_agent_dir }}" && ./gradlew --console=plain test

# Covers the agent-side logic that has no Rust counterpart: the weak-reference
# element registry, the toolkit-thread deadline (a wedged thread must be
# abandoned, not interrupted), and the hand-rolled JSON layer. JUnit is a
# test-scope dependency and never reaches the JAR.
# Run the Java agent's own unit tests
[windows]
test-java-agent:
    Set-Location "{{ java_agent_dir }}"; & .\gradlew.bat --console=plain test; exit $LASTEXITCODE

# Needs only a `java` 8+ on PATH: the Gradle daemon JVM and the JDK 21 compile
# toolchain are auto-provisioned — network access required on the first build.
# Output: java/agent/build/libs/platynui-agent.jar.
# Build the PlatynUI Java agent JAR (the artifact loaded into a target JVM)
[windows]
build-java-agent:
    Set-Location "{{ java_agent_dir }}"; & .\gradlew.bat --console=plain agentJar; exit $LASTEXITCODE

# Builds the real wheel and installs it into a throwaway virtual environment: an
# entry point that resolves in the source tree but not from an installed wheel
# would pass every cheaper test and fail every user.
# Verify the agent's delivery package end to end (wheel → venv → discovery)
test-provider-java-delivery: build-java-agent
    cargo nextest run -p platynui-java-agent --run-ignored ignored-only -E 'binary(delivery)'

# Both the agent JAR and the Swing fixture are HARD prerequisites — a missing
# artifact fails the run rather than silently skipping the coverage. Also part
# of the Windows acceptance lane.
# Run the agent transport's live checks against a real JVM
[windows]
test-java-agent-live: build-java-agent test-java-agent build-test-app-swing
    $env:PLATYNUI_JAVA_AGENT_JAR = "{{ java_agent_jar }}"; $env:PLATYNUI_TEST_APP_SWING_CLASSES = "{{ swing_app_classes }}"; if (Test-Path "{{ swing_app_launchers }}") { $env:PLATYNUI_TEST_APP_SWING_JAVA = ((Get-Content -Raw "{{ swing_app_launchers }}") | ConvertFrom-StringData).java8 }; cargo nextest run -p platynui-java-agent --run-ignored ignored-only

# Both the agent JAR and the Swing fixture are HARD prerequisites — a missing
# artifact fails the run rather than silently skipping the coverage.
# Run the agent transport's live checks against a real JVM
[unix]
test-java-agent-live: build-java-agent test-java-agent build-test-app-swing
    PLATYNUI_JAVA_AGENT_JAR="{{ java_agent_jar }}" \
    PLATYNUI_TEST_APP_SWING_CLASSES="{{ swing_app_classes }}" \
    PLATYNUI_TEST_APP_SWING_JAVA="$(sed -n 's/^java8=//p' "{{ swing_app_launchers }}" 2>/dev/null || echo java)" \
    cargo nextest run -p platynui-java-agent --run-ignored ignored-only

# ─── Swing Test App (Java fixture for the JAB provider work) ───────────────────

# The `swing-test-app` capability requires the built classes to run unmodified on
# a genuine Java 8 AND on the JDK 21 toolchain — the reason `java21` sits in
# build/java-launchers.properties at all. Nothing checked it until now, which is
# how "the compile toolchain for the dual-runtime smoke" ended up describing a
# smoke that did not exist. Each runtime starts the fixture, renders its control
# set and honours --auto-close; a non-zero exit from either fails the recipe.
# Check the fixture starts on both provisioned runtimes (Java 8 and JDK 21)
[windows]
test-test-app-swing-runtimes: build-test-app-swing
    $launchers = (Get-Content -Raw "{{ swing_app_launchers }}") | ConvertFrom-StringData;     foreach ($name in 'java8', 'java21') {         $exe = $launchers.$name;         if (-not $exe) { throw "$name missing from {{ swing_app_launchers }}" };         Write-Host "--- $name ($exe)";         & $exe -cp "{{ swing_app_classes }}" platynui.testapp.Main --title "runtime smoke $name" --auto-close 3;         if ($LASTEXITCODE -ne 0) { throw "the fixture failed on $name (exit $LASTEXITCODE)" }     }

# See the Windows twin above for why this exists.
# Check the fixture starts on both provisioned runtimes (Java 8 and JDK 21)
[unix]
test-test-app-swing-runtimes: build-test-app-swing
    #!/usr/bin/env bash
    set -euo pipefail
    for name in java8 java21; do
        exe="$(sed -n "s/^$name=//p" "{{ swing_app_launchers }}")"
        [ -n "$exe" ] || { echo "$name missing from {{ swing_app_launchers }}" >&2; exit 1; }
        echo "--- $name ($exe)"
        "$exe" -cp "{{ swing_app_classes }}" platynui.testapp.Main --title "runtime smoke $name" --auto-close 3
    done


# Build the Swing test app via its Gradle wrapper (needs only a `java` 8+ on
# PATH: the Gradle daemon JVM, the JDK 21 compile toolchain and the Java 8
# launch runtime are all auto-provisioned — network access required on the
# first build).
[unix]
build-test-app-swing:
    cd "{{ swing_app_dir }}" && ./gradlew --console=plain classes writeJavaLaunchers

# Build the Swing test app via its Gradle wrapper (needs only a `java` 8+ on
# PATH: the Gradle daemon JVM, the JDK 21 compile toolchain and the Java 8
# launch runtime are all auto-provisioned — network access required on the
# first build).
[windows]
build-test-app-swing:
    Set-Location "{{ swing_app_dir }}"; & .\gradlew.bat --console=plain classes writeJavaLaunchers; exit $LASTEXITCODE

# Run the Swing test app (Gradle `run` task: provisioned Java 8 runtime; on
# Windows the Java Access Bridge is enabled for this process only — no
# jabswitch, no persistent config; Linux ATK-wrapper enablement is documented
# in the app README). ARGS mirror the Qt/egui apps.
[windows]
run-test-app-swing *ARGS:
    Set-Location "{{ swing_app_dir }}"; & .\gradlew.bat --console=plain run {{ if ARGS != "" { '"--args=' + ARGS + '"' } else { "" } }}; exit $LASTEXITCODE

# Run the Swing test app (Gradle `run` task: provisioned Java 8 runtime; on
# Windows the Java Access Bridge is enabled for this process only — no
# jabswitch, no persistent config; Linux ATK-wrapper enablement is documented
# in the app README). ARGS mirror the Qt/egui apps.
[unix]
run-test-app-swing *ARGS:
    cd "{{ swing_app_dir }}" && ./gradlew --console=plain run {{ if ARGS != "" { "--args='" + ARGS + "'" } else { "" } }}

# ─── Desktop Integration ────────────────────────────────────────────────────────

# Install .desktop files and icons into XDG directories
[linux]
install-desktop: (_install-desktop-files) (_install-icons)
    @echo "Desktop files and icons installed to {{ xdg_data_home }}"
    @echo "Run 'just update-icon-cache' if icons don't appear immediately."

# Uninstall .desktop files and icons from XDG directories
[linux]
uninstall-desktop: (_uninstall-desktop-files) (_uninstall-icons)
    @echo "Desktop files and icons removed from {{ xdg_data_home }}"

# Update the icon cache (run after install/uninstall)
[linux]
update-icon-cache:
    gtk-update-icon-cache -f -t "{{ xdg_data_home }}/icons/hicolor" 2>/dev/null || true

[linux]
_install-desktop-files:
    install -Dm644 assets/org.platynui.compositor.desktop "{{ xdg_data_home }}/applications/org.platynui.compositor.desktop"
    install -Dm644 assets/org.platynui.inspector.desktop  "{{ xdg_data_home }}/applications/org.platynui.inspector.desktop"

[linux]
_install-icons:
    install -Dm644 apps/wayland-compositor/assets/icon.png "{{ xdg_data_home }}/icons/hicolor/256x256/apps/org.platynui.compositor.png"
    install -Dm644 apps/inspector/assets/icon.png          "{{ xdg_data_home }}/icons/hicolor/256x256/apps/org.platynui.inspector.png"

[linux]
_uninstall-desktop-files:
    rm -f "{{ xdg_data_home }}/applications/org.platynui.compositor.desktop"
    rm -f "{{ xdg_data_home }}/applications/org.platynui.inspector.desktop"

[linux]
_uninstall-icons:
    rm -f "{{ xdg_data_home }}/icons/hicolor/256x256/apps/org.platynui.compositor.png"
    rm -f "{{ xdg_data_home }}/icons/hicolor/256x256/apps/org.platynui.inspector.png"

# Verify Linux -> Windows GNU cross-compilation prerequisites
[linux]
_check-windows-cross-tools:
    rustup target list --installed | grep -qx '{{ windows_rust_target }}' || \
        (echo 'Missing Rust target {{ windows_rust_target }}. Run: rustup target add {{ windows_rust_target }}' >&2; exit 1)
    command -v x86_64-w64-mingw32-gcc >/dev/null || \
        (echo 'Missing MinGW cross-compiler x86_64-w64-mingw32-gcc. Install mingw-w64-gcc.' >&2; exit 1)
    command -v llvm-rc >/dev/null || \
        (echo 'Missing llvm-rc. Install llvm.' >&2; exit 1)

# Verify Linux -> macOS ARM cross-check prerequisites
[linux]
_check-macos-cross-tools:
    rustup target list --installed | grep -qx '{{ macos_arm_rust_target }}' || \
        (echo 'Missing Rust target {{ macos_arm_rust_target }}. Run: rustup target add {{ macos_arm_rust_target }}' >&2; exit 1)

# ─── Full CI Sequence ───────────────────────────────────────────────────────────

# Run the full pre-commit check sequence
pre-commit: bootstrap check test-all
    @echo "Pre-commit checks passed. Ready to commit!"

# Run Linux cross-target checks (Windows + macOS ARM)
[linux]
cross-target-checks: check-windows clippy-windows check-macos-arm clippy-macos-arm
    @echo "All cross-target checks passed."

# Run pre-commit checks plus cross-target checks (Windows + macOS ARM)
[linux]
pre-commit-cross: pre-commit cross-target-checks
    @echo "All pre-commit and cross-target checks passed."
