# idvc-man — Agent Instructions

This file is the authoritative repository-wide instruction for coding agents.
**Agents must read AGENTS.md before performing implementation work.**

## 1. Product context

`idvc-man` is a Linux desktop application for managing iPhones. The MVP v1.0.0
prioritizes data safety and reliability over feature quantity.

Canonical specification: `docs/specification/MVP-v1.0.0.md`.
Source planning documents (do not modify):
- `docs/specification/source/iphone-manager-mvp-v1-report.md`
- `docs/specification/source/iphone-manager-mvp-v1-report-v2.md`

## 2. Where the canonical specification lives

`docs/specification/MVP-v1.0.0.md`. It consolidates product scope, functional
and non-functional requirements, security/safety invariants, architecture,
technology choices, native dependencies, packaging requirements, testing
requirements, MVP exclusions, operational limitations, ODD phase sequence, and
release acceptance criteria.

## 3. Architecture boundaries

Hexagonal / Ports and Adapters. Dependency rule points inward:

```text
GPUI Presentation
       |
       v
Application / Use Cases
       |
       v
Domain

Infrastructure Adapters ---> Domain Ports
```

- `crates/iphone-domain` — entities, value objects, invariants, typed errors,
  safety policies. **Must not depend on** GPUI, libimobiledevice, idevicerestore,
  HTTP implementations, Linux-specific APIs, or concrete filesystem types.
- `crates/iphone-application` — use cases, ports (traits), coordinator, policies.
- `crates/iphone-adapters` — native CLI, HTTP, filesystem, udev, host integration.
- `crates/iphone-gpui` — presentation only. Never place authoritative safety
  logic exclusively in the UI.
- `app/desktop` — composition root (binary `idvc-man`).

## 4. Dependency rules

- Every dependency must be justified in `docs/architecture/DEPENDENCIES.md`.
- No Tokio, Tauri, web frameworks, database engines, or process-management
  frameworks merely because they are common.
- No native iOS dependencies in the domain crate.
- Domain must not depend on GPUI, libimobiledevice, idevicerestore, filesystem
  implementations, or OS process types.
- Pin dependency versions intentionally; `Cargo.lock` is committed.
- `rust-toolchain.toml` pins `1.100.1`.

## 5. TDD requirements

TDD is mandatory: RED → GREEN → REFACTOR → VERIFY.

- Write one RED test per requested rule, then implement to GREEN, then refactor.
- For every existing command or option the change touches, add one test proving
  its previous behavior still holds; add no other cases.
- Every feature must include tests for: normal operation, boundaries, invalid
  input, error handling, cancellation, partial failure, unsupported behavior,
  security invariants, and regression scenarios.
- Tests run without a physical iPhone (deterministic fakes and adapters).
- Never perform destructive device operations in unit tests or CI.

## 6. Error-handling conventions

- Domain errors are typed (`thiserror`), never raw strings.
- Ports expose typed results, progress, and classified failures — never
  `std::process::Output` parsed inside the domain.
- No secret material (UDID, passcode, password, paths) in error messages.

## 7. Native process integration rules

- `Command::new` + structured argument list. Never `sh -c` or string
  interpolation.
- Allowlist of executables (see `crates/iphone-adapters/src/process_runner.rs`).
- Sanitize inherited environment (`env_clear` + minimal allowlist).
- No `sudo`, `apt`, `pacman`, `dnf`, or privileged scripts from the app flow.
- No `--erase`, `--remove`, `--system`, `--latest` in safe flows.
- No passwords in argv, environment, logs, or persisted in v1.

## 8. Security invariants (non-negotiable)

See `SECURITY.md` and spec section 4. Highlights:
- Every network operation requires prior explicit user authorization.
- Every destructive/potentially data-losing operation requires explicit confirmation.
- No automatic restore after a failed update.
- No silent `--erase`.
- Sanitize UDID, serial, credentials in logs/reports.

## 9. Testing requirements

See `docs/development/TESTING.md`.

- Unit tests (no hardware, no network).
- Contract tests of processes (inject `ProcessRunnerPort`).
- Integration tests (mock HTTP server, ZIP fixtures, backup fixtures, fake USB).
- GPUI Kit headless UI integration tests.
- E2E `FakeDeviceLab` without iPhone.
- Hardware-in-the-loop is a separate release requirement.

## 10. CodeGraph requirements

CodeGraph is initialized at `.codegraph/` (runtime data, not committed). It is
a development/architecture-intelligence tool, not a runtime dependency.

- Index freshness must be verified before relying on symbol searches.
- Exclude generated files, Cargo build outputs, binary artifacts.
- Document init/update commands in `CONTRIBUTING.md` / development docs.
- Do not confuse CodeGraph with the application's domain graph.

## 11. GitHub workflow

`Issue → Worktree → Implementation → Tests → Pull Request → Review → Merge`

- Branch formats: `feat/<issue>-<slug>`, `fix/<issue>-<slug>`, `docs/...`,
  `refactor/...`, `test/...`.
- Worktrees outside the main repository directory (e.g. `../idvc-man-worktrees/`).
- Conventional Commits (`feat(domain): ...`, `fix(backup): ...`, etc.).
- Every independently reviewable change has a GitHub Issue.
- PRs linked to issues, with test results and changelog impact.
- Do not merge your own PR without required approval.

## 12. Changelog and SemVer requirements

- `CHANGELOG.md` follows Keep a Changelog with an `Unreleased` section.
- Version `0.MINOR.PATCH` during initial development; `1.0.0` only after the
  MVP acceptance gate passes.
- Delegate changelog/SemVer to the `changelog-generator` skill; never invent a
  version.

## 13. Documentation maintenance

- `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`,
  `llms.txt`, `llms-full.txt` are mandatory and must stay consistent with the
  actual documentation and code.
- When adding/changing a command, option, or message, update help text and
  docs that describe it.

## 14. Completion-report requirements

Before reporting a task complete, verify:
- `cargo check --workspace --all-targets` passes.
- `cargo clippy --workspace --all-targets -- -D warnings` passes.
- `cargo fmt --all -- --check` passes.
- `cargo test --workspace` passes.
- Relevant docs updated.
- Changelog `Unreleased` updated when applicable.
- Risk line recorded: `Risk: item N (reason)` or `Risk: none`.

Never claim success without exit code and output.
