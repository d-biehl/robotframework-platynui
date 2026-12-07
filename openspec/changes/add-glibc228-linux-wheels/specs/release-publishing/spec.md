# Spec Delta

## MODIFIED Requirements

### Requirement: Dev builds of main are published to PyPI every night

Every night, and when the maintainer starts it by hand, CI SHALL upload the wheels of the latest CI run for a push to `main` to PyPI as a dev version. It SHALL do so only when that run succeeded and PyPI does not have that version yet. A run that built a version without a `dev` label SHALL NOT be uploaded this way, because its tag publishes it.

#### Scenario: New dev build

- **GIVEN** the latest CI run for a push to `main` succeeded and built the wheels of version `0.14.0.dev12`, and PyPI does not have that version of `robotframework-PlatynUI`
- **WHEN** the nightly upload runs
- **THEN** PyPI SHALL have version `0.14.0.dev12` of all five projects, with all 23 wheels of that run, including the `manylinux_2_34` and the `manylinux_2_28` wheels of each Linux architecture
- **NOTE:** The decision and the file selection are verified by pytest with a stubbed `gh` and stubbed uploads. The upload itself is verified once by a manual start of the workflow.

#### Scenario: Nothing new since the last upload

- **GIVEN** PyPI already has the version that the latest successful run on `main` built
- **WHEN** the nightly upload runs
- **THEN** it SHALL upload nothing, say so in its log, and succeed

#### Scenario: Release commit on main

- **GIVEN** the latest run on `main` built the release version `1.0.0` from the commit that the tag `v1.0.0` points to
- **WHEN** the nightly upload runs
- **THEN** it SHALL upload nothing and say that the tag publishes this version

#### Scenario: Push to main

- **GIVEN** a push to `main`
- **WHEN** its CI run succeeds
- **THEN** that run SHALL upload nothing itself, and the next nightly upload publishes its wheels if it is still the latest run on `main`

### Requirement: Every publish uploads one complete set of one version

A dev build or a release SHALL be uploaded only as the complete set that one CI run built: the wheels of all its wheel artifacts (today nine artifacts with 23 wheels, among them the `manylinux_2_34` and the `manylinux_2_28` Linux wheels of x86_64 and aarch64), covering all five projects and carrying one version. If an artifact or project is missing, or versions are mixed, CI SHALL upload nothing and fail the run with a message naming the problem.

#### Scenario: Missing wheel artifact

- **GIVEN** a successful run whose artifacts lack the wheels of one platform
- **WHEN** the upload prepares that run's wheels
- **THEN** it SHALL upload nothing and fail with a message naming the missing artifact

#### Scenario: Missing glibc 2.28 wheels

- **GIVEN** a successful run whose artifacts include `wheels-linux-x86_64` but lack `wheels-linux-x86_64-manylinux_2_28`
- **WHEN** the upload prepares that run's wheels
- **THEN** it SHALL upload nothing and fail with a message naming `wheels-linux-x86_64-manylinux_2_28`
- **NOTE:** pytest in `tests/publishing`.

#### Scenario: Mixed versions

- **GIVEN** a download directory with a wheel of `0.14.0.dev11` next to the wheels of `0.14.0.dev12`
- **WHEN** the upload prepares the wheels
- **THEN** it SHALL upload nothing and fail with a message naming both versions
