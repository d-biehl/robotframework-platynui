# Spec Delta

## Purpose

Defines the two variants of PlatynUI's Linux wheels: a full variant for current distributions and an X11-only variant for glibc 2.28 systems such as RHEL 8. It covers what each variant supports and depends on, how installers choose between them, and how the X11-only variant behaves in a Wayland session.

## ADDED Requirements

### Requirement: Every Linux wheel exists in two variants

For each of `platynui-native`, `platynui-cli` and `platynui-inspector` and each Linux architecture (x86_64, aarch64), one CI run SHALL build two wheels of the same version:
- a `manylinux_2_34` wheel with X11 and Wayland support;
- a `manylinux_2_28` wheel with X11 support only.

#### Scenario: A CI run builds both variants

- **GIVEN** a successful CI run
- **WHEN** its Linux wheel artifacts are listed
- **THEN** each of the three projects has, for x86_64 and for aarch64, exactly one `manylinux_2_34` wheel and one `manylinux_2_28` wheel
- **AND** all of them carry the run's version
- **NOTE** Checked by `scripts/release_wheels.py` when it prepares an upload, and by its pytest suite.

### Requirement: The glibc 2.28 variant depends only on the manylinux 2.28 policy

A `manylinux_2_28` wheel SHALL need no shared library beyond those the manylinux 2.28 policy allows, and no glibc symbol newer than 2.28. In particular, it SHALL NOT need `libxkbcommon`. A build of this variant that would need anything else SHALL fail and name the library, so that CI uploads none of its wheels.

#### Scenario: The wheel passes the manylinux 2.28 audit

- **GIVEN** a `manylinux_2_28` wheel from CI
- **WHEN** `auditwheel show` inspects it
- **THEN** it reports the wheel as consistent with `manylinux_2_28` for its architecture, without external libraries

#### Scenario: A library outside the policy fails the build

- **GIVEN** the glibc 2.28 variant is built while a crate links a library outside the policy, such as `libxkbcommon`
- **WHEN** the wheel build audits the result
- **THEN** the build fails with a non-zero exit code and a message naming that library, and the CI job uploads no artifact
- **NOTE** Verified once by hand at implementation, by building the variant with the `wayland` feature enabled. maturin still writes the wheel file before it fails, so a local `dist/` can hold it; only the failed exit code is authoritative.

### Requirement: Installers choose the variant by the target's glibc

The two variants SHALL differ only in their platform tag and their Wayland support, so that pip and uv pick the variant without any user input. On glibc 2.34 or later they SHALL pick the `manylinux_2_34` wheel. On glibc 2.28 to 2.33 they SHALL pick the `manylinux_2_28` wheel.

#### Scenario: RHEL 8.6 gets the glibc 2.28 variant

- **GIVEN** a package source that offers both variants of one version
- **AND** a Python 3.12 on Rocky Linux 8.6 (glibc 2.28)
- **WHEN** `uv pip install platynui-native platynui-cli platynui-inspector` runs
- **THEN** each installed wheel's `WHEEL` metadata carries a `manylinux_2_28` tag
- **NOTE** Verified on the `real-rhel8` lane, which installs from a directory holding both variants.

#### Scenario: A current distribution gets the full variant

- **GIVEN** the same package source
- **AND** a Python 3.12 on a system with glibc 2.34 or later
- **WHEN** pip or uv installs the three projects
- **THEN** each installed wheel carries a `manylinux_2_34` tag
- **NOTE** Verified once by hand at implementation on Rocky Linux 9.

### Requirement: The glibc 2.28 variant serves X11 sessions completely

In an X11 session, the `manylinux_2_28` wheels SHALL offer everything the full variant offers there: the accessibility tree, pointer and keyboard input, screenshots, highlighting and window management.

#### Scenario: A GTK 2 application is driven on RHEL 8.6

- **GIVEN** the `manylinux_2_28` wheels installed on Rocky Linux 8.6 in an X11 session
- **WHEN** the GTK 2 catalog suite runs
- **THEN** it passes
- **NOTE** Real provider only; the `real-rhel8` lane.

### Requirement: The glibc 2.28 variant refuses a Wayland session

When the `manylinux_2_28` variant detects a Wayland session, or is configured to use the `wayland` backend, its runtime SHALL NOT start. It SHALL fail with an error saying that this build supports X11 sessions only and naming an X11 session as the remedy. An explicitly configured `x11` backend SHALL still be used, so that X11 applications under XWayland stay reachable.

#### Scenario: A detected Wayland session fails the runtime start

- **GIVEN** a build without the `wayland` feature
- **AND** `XDG_SESSION_TYPE=wayland`
- **WHEN** a runtime starts
- **THEN** it fails with an error saying that this build supports X11 sessions only and recommending an X11 session
- **NOTE** Rust test in `platynui-platform-linux`, run without default features; by hand once with `platynui-cli info`.

#### Scenario: A configured Wayland backend fails the same way

- **GIVEN** a build without the `wayland` feature
- **WHEN** a runtime starts with the platform backend set to `wayland`
- **THEN** it fails with the same X11-only error

#### Scenario: Robot Framework reports the error

- **GIVEN** the `manylinux_2_28` wheels in a Wayland session
- **WHEN** a suite that imports `PlatynUI.BareMetal` runs its first keyword
- **THEN** the keyword fails with the X11-only error
- **NOTE** Verified once by hand at implementation.

#### Scenario: A configured X11 backend still works under XWayland

- **GIVEN** a build without the `wayland` feature in a Wayland session that also offers an X display
- **WHEN** a runtime starts with the platform backend set to `x11`
- **THEN** it starts with the X11 backend
- **NOTE** Verified once by hand at implementation.

### Requirement: Source builds keep Wayland by default

A build without explicit feature selection SHALL include the Wayland backend, so that development builds, `just` recipes and the `manylinux_2_34` wheels keep their present behavior. Leaving Wayland out SHALL require disabling default features explicitly.

#### Scenario: A default build contains the Wayland backend

- **GIVEN** the default features
- **WHEN** the dependency tree of `platynui_native` is listed
- **THEN** it contains `platynui-platform-linux-wayland` and `platynui-xkb-util`
- **NOTE** `cargo tree`, checked at implementation.

#### Scenario: A build without default features leaves Wayland out

- **GIVEN** `--no-default-features`
- **WHEN** the dependency tree of `platynui_native` is listed
- **THEN** it contains neither `platynui-platform-linux-wayland` nor `platynui-xkb-util`
- **NOTE** `cargo tree`, checked at implementation; the glibc 2.28 wheel build's audit fails if `libxkbcommon` comes back.
