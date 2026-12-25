# Changelog

## [Unreleased]

### Added
- Initial repository bootstrap: Git repository on `main`, `.gitignore`,
  `rust-toolchain.toml` (Rust 1.100.1), `Cargo.toml` workspace, `Cargo.lock`.
- Domain crate `iphone-domain`: device, backup, firmware, operation, consent,
  and error models.
- Application crate `iphone-application`: ports, use cases, coordinator,
  consent gate, device lock.
- Adapters crate `iphone-adapters`: process runner (allowlist, sanitized env),
  HTTP client, firmware downloader, IPSW inspector, backup adapter, device
  adapter, host integration, stub adapters.
- GPUI crate `iphone-gpui`: presentation stubs (dashboard, consent dialog).
- Desktop binary `app/desktop`: composition root (`idvc-man`).
- Canonical product specification `docs/specification/MVP-v1.0.0.md` consolidating
  MVP v1 and v2 planning documents (sources preserved under
  `docs/specification/source/`).
- Governance docs: `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `SECURITY.md`,
  `CHANGELOG.md`, `llms.txt`, `llms-full.txt`.
- Architecture docs: `docs/architecture/` directory scaffold.
- Development docs: `docs/development/` directory scaffold.
- GitHub issue templates, PR template, dependabot scaffold.
- CI workflows scaffold (`.github/workflows/`).
- CodeGraph initialized at `.codegraph/` (runtime data, not committed).
- ODD-02 completion (issue #8, PR #9):
  - `crates/iphone-domain/src/operation.rs`: `Operation::transition()` enforces
    `allowed_transition()`; prohibited transitions return
    `DomainError::OperationNotAllowed` without state/journal changes;
    `completed_at` set on terminal states; journal closes previous phase.
  - `crates/iphone-domain/src/consent.rs`: `ApprovalToken::is_valid()` fail-closed
    (`now >= expires_at` => expired).
  - `crates/iphone-domain/src/device.rs`: `ProductType` inner field private;
    `as_str()` accessor; constructor validates non-empty.
  - `crates/iphone-domain/src/lib.rs`: new `NativeTool` enum exported.
  - `crates/iphone-application/src/policy.rs`: `DefaultConsentGate::token_valid()`
    validates token (not revoked, not expired, bound to `operation_id`);
    `DeviceLock` keyed by `DeviceId`; `DeviceLockGuard` RAII auto-unlock.
  - `crates/iphone-application/src/ports.rs`: `ProcessRunnerPort::run_tool()`
    takes `NativeTool` identity, never an arbitrary filesystem path.
  - `crates/iphone-application/src/use_cases.rs`: device-related use cases use
    `DeviceId` (keep `OperationId` for `GetOperationHistory`).
  - `crates/iphone-application/src/coordinator.rs`: real operation orchestration
    (preflight, consent, destructive approval, device lock, port delegation,
    state FSM/journal, lock release on success and failure).
  - `crates/iphone-adapters/src/process_runner.rs`: implements `run_tool()` via
    `TrustedExecutableRegistry`.
