<!-- Keep under ~2 printed pages. Quickstart for automated agents; AGENTS.md and CONTRIBUTING.md are authoritative. -->
# Copilot Coding Agent Instructions

This file is a quickstart. [AGENTS.md](../AGENTS.md) (orientation and task routing for automated contributors) and [CONTRIBUTING.md](../CONTRIBUTING.md) (the full contributor workflow) are authoritative and win on any conflict. Read AGENTS.md before non-trivial work.

## 1. Purpose & Summary
PlatynUI is a preview-stage cross‑platform UI automation toolkit for Robot Framework. The core (UI tree model, XPath engine, runtime, platform and provider backends) lives in Rust crates; Python provides the Robot Framework library (`PlatynUI.BareMetal` today; the high-level `PlatynUI` library is still being migrated), the native bindings (`maturin`), and the CLI/Inspector/Java-agent wheels.

## 2. Tech & Tooling
Languages: Rust 2024 edition (MSRV 1.95), Python >=3.12 (pinned via `.python-version`, managed by `uv` 0.11.7+), Robot Framework >=7.3, Java 8+ only for the Java agent and the Swing test app.
Primary tools: `just` (task runner — ALWAYS prefer its recipes), `uv` (Python environment; never `pip install`), `cargo` with `cargo-nextest`, `maturin`, `ruff` (lint), `mypy` (strict mode, a mandatory gate).
Run `just` without arguments to list the recipes; CONTRIBUTING.md §5 describes them.

## 3. Repository Layout
The full layout — Rust crates, apps, Python packages, the Java agent, and the non-Cargo test apps — is in AGENTS.md › *Quick Orientation*. Do not duplicate it here.
Generated / artifacts: `target/` (Rust), `.venv/` (virtual env), `results/` (Robot output), `dist/` (wheels).

## 4. Bootstrap & Environment
```bash
just bootstrap        # exact `uv sync` of dev tools and third-party deps; installs no workspace package
just build-native     # native module with the real desktop providers (needed for real-desktop runs)
```
`just bootstrap` removes what other recipes installed into `.venv` (native module, CLI, Inspector, `platynui-provider-java`); rebuild afterwards. The test recipes and every push (`pre-push` runs `just pre-commit`) leave the `mock-provider` build installed — run `just build-native` again before real-desktop work, and `just install-provider-java` for Java agent work. Run other Python commands with `uv run --no-sync …` so uv does not replace that build.

## 5. Core Commands
| Goal | Recipe |
|---|---|
| Format Rust | `just fmt` (the commit hook runs `just fmt-check`) |
| Lint + type-check | `just check` (fmt, clippy with `-D warnings`, ruff, strict mypy) |
| Rust tests | `just test`, or `just test-crate <package>` |
| Python tests | `just test-python` (builds the `mock-provider` native module first) |
| BareMetal RF mock suites | `just test-baremetal` |
| Full local gate | `just pre-commit` (bootstrap, check, Rust tests, pytest) |

Acceptance lanes (`just test-acceptance*`) drive real desktops and are run separately; see CONTRIBUTING.md §8.

## 6. Adding / Modifying Code
Rust public API: update inside the specific crate, then re-export in its `lib.rs` if part of the external surface. Error types follow `dev-docs/error-handling.md`; avoid panics in normal flows.
XPath engine changes: modify the relevant module in `crates/xpath/src/` (`parser/`, `compiler/`, `engine/`, `xdm/`, `model/`); add focused tests in `crates/xpath/tests/it/` mirroring existing naming (e.g., `evaluator_<feature>.rs` or `parser_<aspect>.rs`) and declare each new file in `crates/xpath/tests/it/main.rs`.
New Rust crate: place under `crates/`; the root `Cargo.toml` `crates/*` glob picks it up.
Robot Framework keywords: the keyword surface in use is `PlatynUI.BareMetal` (`src/PlatynUI/BareMetal/`); document keywords in their docstrings (libdoc publishes them). Keep keyword names stable.
New Python package: place it under `packages/` (the `[tool.uv.workspace].members` glob picks it up), then `just bootstrap`.
Rust ↔ Python boundary changes: confine to `packages/native/`. Don’t mix binding code into core logic crates.
Larger changes (new behavior, design decisions) are planned as an OpenSpec change first; see CONTRIBUTING.md §3.

## 7. Style & Conventions
Rust: Edition 2024. Follow existing naming (snake_case functions, PascalCase types). Use `serde` for (de)serialization — do NOT add alternate JSON libs. `rustfmt.toml` sets `max_width = 120`.
Workspace lints (enforced via `Cargo.toml`): `unsafe_code = "deny"`, `unused_must_use = "deny"`, `clippy::pedantic = "warn"`, plus `clippy.toml`'s disallowed types/methods. If `unsafe` is unavoidable (FFI, shared memory), add `#[allow(unsafe_code)]` at the narrowest scope with a `// SAFETY:` comment.
Python: 3.12+; minimal dependencies. ruff (line length 120) covers lint; strict mypy must pass (`just mypy`).
Commits: Conventional Commits, `type(scope): subject` ≤ 72 chars; scope = an existing component, never a path; no `!`/`BREAKING CHANGE:` while PlatynUI is 0.x (CONTRIBUTING.md §4).

## 8. Testing Notes
Prefer small, deterministic tests close to the changed behavior; layering and conventions are in `dev-docs/testing-strategy.md`. Robot Framework suites follow `.claude/skills/robot-test-style/SKILL.md`.
Mock-Provider Feature: the mock provider (`platynui-provider-mock` + `platynui-platform-mock`) is gated behind the Cargo feature `mock-provider`. Rust `[dev-dependencies]` include the mock crates, so `just test` needs no extra flags. For Python/RF mock tests the native module must be built with the feature (`just build-native-mock`; `just test-python` and `just test-baremetal` do it themselves). Without it, `Runtime.new_with_mock()` (used by `PlatynUI.BareMetal` with `use_mock=True`) fails.

## 9. Dependency & Version Management
Python: modify `pyproject.toml`, then run `just bootstrap` (not a plain `uv sync`), and commit both `pyproject.toml` and the updated `uv.lock`.
Rust: add dependencies to the crate's own `Cargo.toml`; build to regenerate `Cargo.lock`. Do NOT use `[workspace.dependencies]` for `tracing` (maturin incompatibility). Never hand‑edit lock files.
Avoid heavyweight dependencies without clear need. Before pulling in an external crate, check whether `std` already offers it for the workspace's `rust-version`; `once_cell`/`lazy_static`-style backports are rejected by `clippy::disallowed_types` and `clippy::non_std_lazy_statics` (see `clippy.toml`).
Git dependencies are pinned to a full commit hash with a comment naming its upstream date (CONTRIBUTING.md §7).

## 10. Common Pitfalls / Remedies
A real-desktop run finds only the desktop node and warns that `platynui_native` is a test build: the `mock-provider` build is installed — run `just build-native`.
Native packages are built by the recipes (`just build-native`, `just build-cli`, `just build-inspector`); they call `maturin develop --uv` through `uv run`.
A rebuilt Java agent JAR is not a delivered one: use `just install-provider-java` (AGENTS.md › *Task Routing*).
Stray `pip install` usage desyncs the environment — never do this; use `uv add <pkg>` (edits pyproject + lock), then `just bootstrap`.

## 11. Logging & Tracing
Use the `tracing` crate for all Rust diagnostic output. Each crate specifies its own dep: `tracing = { version = "0.1", default-features = false, features = ["std"] }`.
Rules and concept: `.github/instructions/logging.instructions.md` (checklist) and `dev-docs/logging.md` — library crates never install a subscriber (the CLI and the Inspector do so through `platynui-log-filter`, the Python extension installs a queueing subscriber that feeds Python `logging`), a failure that is returned is logged at most at `debug`, and fallbacks that are normal in some sessions are `debug`, not `warn`.

## 12. Submission Checklist (Agent MUST follow)
1. Update code & tests (and docs when behavior, commands, or platform support change).
2. Run the smallest recipes that cover the change (`just check`, `just test-crate <package>`, `just test-python`, …); before pushing non-trivial changes, `just pre-commit`.
3. Remove accidental debug prints / unwraps.
4. Summarize changes + rationale clearly in the PR (CONTRIBUTING.md §4 lists what a PR description includes).

## 13. Maintain This Document
Adjust when toolchain versions or mandatory steps materially change. Keep it short and point to AGENTS.md and CONTRIBUTING.md instead of repeating them.
