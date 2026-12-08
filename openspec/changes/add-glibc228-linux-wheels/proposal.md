# Proposal

## Why

PlatynUI's Linux wheels cannot be installed on RHEL 8 and its rebuilds, which a user needs for testing a GTK 2 application on RHEL 8.6. The wheels are tagged `manylinux_2_34`, and RHEL 8 has glibc 2.28, so pip and uv reject them. Retagging alone does not help either. The wheels link the system's `libxkbcommon` and use a symbol that first appeared in libxkbcommon 1.0 (`xkb_keymap_key_get_mods_for_level`, [reverse_lookup.rs:198](../../../crates/xkb-util/src/reverse_lookup.rs)). RHEL 8 ships 0.9.1, so a `manylinux_2_28` build fails at import with `version 'V_1.0.0' not found`.

Only the Wayland backend needs libxkbcommon, and RHEL 8's GNOME 3.32 offers no input path for it anyway (libei arrives with GNOME 45, [platform-linux-wayland.md](../../../dev-docs/platform-linux-wayland.md) §4.3). A second wheel variant without Wayland therefore needs nothing beyond glibc 2.28. The investigation that led here (2026-12-07) built and ran exactly that in containers, and it passed a GTK 2 and a GTK 3 Robot Framework test on Rocky Linux 8.6.

## What Changes

- **A Cargo feature `wayland`, on by default.** `platynui-platform-linux` registers its Wayland backend only with this feature. `platynui_native`, `platynui-cli`, `platynui-inspector` and their wheel packages pass it through. Default builds, local development and the existing wheels stay exactly as they are.
- **A second set of Linux wheels.** CI also builds `platynui-native`, `platynui-cli` and `platynui-inspector` for x86_64 and aarch64 as `manylinux_2_28`, without the `wayland` feature:
  - The build fails if a wheel needs any library outside the manylinux policy (`--auditwheel check`).
  - Both variants carry the same version. pip and uv choose between them by the target's glibc: `manylinux_2_34` on glibc 2.34 and later, `manylinux_2_28` on glibc 2.28 to 2.33. Users never choose.
  - The existing `manylinux_2_34` wheels do not change.
- **The glibc 2.28 wheels support X11 sessions only.** In a Wayland session, a runtime from these wheels does not start: it fails with an error saying that this build supports X11 sessions only and naming an X11 session as the remedy (decided by the maintainer over a warning plus degraded operation). An explicitly configured `x11` backend, for example under XWayland, keeps working.
- **Publishing grows from seven to nine wheel artifacts (17 to 23 wheels).** The new artifacts are `wheels-linux-x86_64-manylinux_2_28` and `wheels-linux-aarch64-manylinux_2_28`. `scripts/release_wheels.py` lists them, and its tests cover them. A dev build or release still uploads only the complete set of one CI run.
- **A GTK 2 blueprint fixture, `apps/test-app-gtk2`.** It is written in C, because Python 3 has no GTK 2 binding, and implements the blueprint's core tier plus slider, progress bar and tab control. It has its own catalog and modal suites under `tests/acceptance/gtk2`.
- **An RHEL 8.6 acceptance lane** (`real-rhel8` profile, tag `platform:rhel8`):
  - It runs in a Rocky Linux 8.6 container with 8.6's packages, from the Rocky vault, on x86_64 and on aarch64.
  - It installs the glibc 2.28 wheels as a user would, with a uv-managed Python 3.12.
  - It checks the import and the CLI, then runs the GTK 2 suites in an X11 session through `scripts/startxsession.sh`, with Mutter 3.32 from the 8.6 packages as window manager, as on an RHEL 8.6 desktop.
  - CI runs it on every run, pull requests included, after the wheel builds. A failure fails the CI run, so neither a dev build nor a release is published.
  - A `just` recipe runs the same lane locally with Podman or Docker. On a desktop it runs visibly by default: the lane's X11 session opens in a Xephyr window on the host's display, as the other lanes do outside CI; `headless=true` keeps it in Xvfb.
  - A second recipe opens an interactive shell in the same container and session, for debugging against RHEL 8.6 (running a suite or the CLI, starting the fixture, `robotcode repl`).
  - The GTK 2 suites run only on this lane; every other lane profile excludes `platform:rhel8`.
- **Docs:** README, platform support matrix, testing strategy, CONTRIBUTING and AGENTS.md describe:
  - the two wheel variants and the X11-only limit;
  - that GTK 2 applications must be started with `GTK_MODULES=gail:atk-bridge` (the maintainer confirmed that the RHEL 8 desktops in use do not load these modules themselves);
  - the new lane and fixture.
- **Not in scope:** the at-spi2-atk 2.26 crash on RHEL 8. There, `org.a11y.atspi.Action.GetActions` aborts the target application, and PlatynUI calls it when it lists all attributes of a node (Inspector attribute panel, `platynui-cli query`/`snapshot`). It gets its own change. The GTK 2 suites use BareMetal keywords, which read single attributes and do not trigger it.
- **Not BREAKING.** No existing wheel, build or lane changes behavior.

## Capabilities

### New Capabilities

- `linux-wheel-variants`: which Linux wheel variants exist, what each supports and depends on, how an installer chooses between them, and how the glibc 2.28 variant refuses a Wayland session.
- `gtk2-test-app`: the GTK 2 blueprint fixture: its catalog, CLI, accessibility-module prerequisite, build, and how its suites launch it.
- `rhel8-acceptance-lane`: the lane that runs the glibc 2.28 wheels on RHEL 8.6 in CI and locally, and its effect on publishing.

### Modified Capabilities

- `acceptance-lane-selection`: adds the `platform:rhel8` tag and the `real-rhel8` profile. Every other lane profile excludes the tag, and the new profile has a session tail of its own instead of `scripts/platynui-robot-session.sh`.
- `release-publishing`: the complete set becomes nine artifacts with 23 wheels.

## Impact

- **Rust:**
  - `crates/platform-linux` gets the feature and, without it, a `wayland` backend that refuses Wayland sessions with the X11-only error; `crates/platform-linux-wayland` and `crates/xkb-util` are no longer built without the feature.
  - `packages/native`, `crates/cli`, `apps/inspector`, `packages/cli` and `packages/inspector` pass the feature through.
  - A native rebuild is needed only for the new variant; default builds are unchanged.
  - `just check` additionally lints `platynui-platform-linux` without default features.
- **Python/RF:**
  - No library code changes. The glibc 2.28 wheels carry the same Python package.
  - New suites under `tests/acceptance/gtk2`.
  - `robot.toml` gains the `real-rhel8` profile and adds `platform:rhel8` to the other lane profiles' excludes.
- **Fixtures:** new C fixture `apps/test-app-gtk2`, excluded from the Cargo workspace.
- **CI:**
  - `build-wheels-linux` gets two matrix entries.
  - A new job `acceptance-rhel8` runs after the wheel builds.
  - The CI header comment and `scripts/release_wheels.py` name nine artifacts.
  - `tests/publishing` covers the new set.
- **Scripts and recipes:**
  - `scripts/platynui-rhel8-session.sh` is the lane's session tail; `scripts/rhel8-lane.sh` sets up the container.
  - `scripts/startxsession.sh` gets a `--window-manager <icewm|mutter>` option; its default stays icewm.
  - `just build-linux-wheels-manylinux_2_28`, `just test-acceptance-rhel8` and `just shell-rhel8` are new recipes that need Podman or Docker; `scripts/rhel8-container.sh` starts the lane's container for the last two.
- **Platforms:** Linux only. Windows, macOS and the `manylinux_2_34` wheels are unaffected. Wayland support stays with the `manylinux_2_34` wheels and source builds.
- **Docs:** README (requirements, platform support), `dev-docs/architecture.md` §10, `dev-docs/testing-strategy.md` (§2.6 lanes, §5.1 fixture matrix), CONTRIBUTING §10 (artifact set), AGENTS.md (fixture list, heavy recipes).
