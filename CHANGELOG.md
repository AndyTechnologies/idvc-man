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
- ODD-02 security hardening (issue #8, PR #9 continuation):
  - `crates/iphone-domain/src/consent.rs`: `ConsentScope` validated against a
    closed set of recognized scopes (rejects arbitrary scopes such as
    `Network("...")`); `ConsentGrant::is_granted_by()` ties each grant to an
    exact scope; `ApprovalToken` carries `device_id` for device binding.
  - `crates/iphone-application/src/policy.rs`: `DefaultConsentGate::token_valid()`
    now validates revocation, expiry (`now < expires_at`), `operation_id`,
    `device_id`, AND that each required grant authorizes the token's scope
    (fail closed); `required_grants()` exposes grants per `OperationRisk`.
  - `crates/iphone-application/src/policy.rs`: `DeviceLock` rewritten with
    interior mutability (`Mutex<HashSet<DeviceId>>`) for thread safety and
    correct RAII `DeviceLockGuard` (auto-release on drop/panic); `with_lock()`
    runs a closure while holding the lock without borrow conflicts.
  - `crates/iphone-application/src/coordinator.rs`: `execute_mutating_operation()`
    verifies operation-device binding before any port/side effect; uses
    `DeviceLockGuard`/RAII lock release; transitions through
    WaitingForConsent → WaitingForConfirmation → Running → Verifying → Succeeded
    (or Failed), journaling each terminal outcome; fails closed on missing or
    insufficient consent.
  - `crates/iphone-domain/src/operation.rs`: FSM now permits Preflight→Failed,
    WaitingForConsent→Failed, WaitingForConfirmation→Failed for coherent
    terminal states on rejection paths.
- ODD-01.5 packaging & host integration spike:
  - `docs/adr/004-deb-packaging-strategy.md`: `.deb` strategy (dpkg-deb +
    `dpkg-shlibdeps`; cargo-deb evaluated, not adopted as single system).
  - `docs/adr/005-appimage-packaging-strategy.md`: `.AppImage` strategy
    (hand-authored AppDir + appimagetool; linuxdeploy as cross-check only).
  - `docs/adr/006-packagekit-dbus-host-integration.md`: read-only PackageKit
    D-Bus investigation; allowlist design; no production D-Bus dependency.
  - `docs/development/DISTRO_MATRIX.md`: distribution/release/architecture
    matrix (Debian 12, Ubuntu 22.04/24.04 LTS, Arch; x86_64 only).
  - `packaging/deb/DEBIAN/{control,postinst,prerm,postrm}` and
    `packaging/deb/idvc-man.install`: `.deb` control tree + minimal
    maintainer scripts.
  - `packaging/appimage/idvc-man.AppDir/{AppRun,.desktop}` and
    `packaging/appimage/LIBRARIES.md`: AppDir scaffolding + library
    inclusion/exclusion inventory.
  - `packaging/packagekit/ALLOWLIST.md`: PackageKit allowlist + capability
    matrix.
  - `crates/iphone-adapters/src/packaging_metadata.rs`: debian control
    metadata validation + allowlist checks (11 unit tests).
  - CI: `.deb` and `.AppImage` job definitions in `.github/workflows/ci.yml`.
  - All acceptance criteria marked as spike-limited: no real `.deb` or
    `.AppImage` was built on this Arch host (no root, no dpkg tooling,
    binary does not yet build); GUI runtime not verified.
- ODD-03 (issue #10): device detection and identification:
  - `crates/iphone-domain/src/device.rs`: `Device` identification fields
    (`product_type`, `product_version`, `build_version`) are now `Option`
    so Recovery/DFU/unidentified devices are representable; new `paired`
    flag orthogonal to `DeviceState` so a device can be `Connected` and
    paired at the same time; `is_usable()` semantics unchanged. No UDID
    stored in the domain.
  - `crates/iphone-application/src/ports.rs`: `usb_event::Event` now carries
    `Option<DeviceId>` (never UDID): `DeviceConnected`,
    `DeviceDisconnected`, `DeviceUpdated`, `DeviceReenumerated`,
    `DiscoveryUnavailable`, `DiscoveryRecovered`; `DeviceInfoPort`
    documented as the read-only identification port
    (`ProductType`/`ProductVersion`/`BuildVersion` per `DeviceId`).
  - `crates/iphone-adapters/src/device_adapter.rs`: `discover_devices()`
    correlates udev enumeration (signal only, never trusted alone) with
    `idevice_id -l`, `ideviceinfo -u --simple` and `idevicepair -u
    validate` via `ProcessRunnerPort`; udev code feature-gated behind
    `udev-backend`; UDID -> `DeviceId` mapping kept private in the
    adapter (stable across reconnects); no UDID in errors, logs, or UI;
    usbmuxd never launched.
  - `crates/iphone-adapters/src/usb_monitor.rs`: new udev netlink monitor
    with subscribe/cancel/stop/drop lifecycle over std threads; no
    orphaned threads.
  - `crates/iphone-adapters/src/lib.rs`: new `usb_monitor` module exported.
  - `crates/iphone-application/src/coordinator.rs`: read-only
    `discover_devices()` and `identify_device()`; `WatchForDevices` and
    `IdentifyDevice` use cases wired.
- ODD-04 (issue #14): backup management:
  - `crates/iphone-domain/src/backup.rs`: `Backup` model with `BackupKind`
    (Own/External), `BackupState` (Partial/Verified/Corrupt/Incompatible/
    Unknown), `IntegrityManifest`, `compatible_with`; `ProductType`,
    `product_version`, `build_version` are `Option`; `is_restorable()`
    requires Verified state + manifest + compatible product type, and
    returns false for encrypted backups in v1. `ProductType` deserialization
    is validated (cannot bypass `new()` via serde).
  - `crates/iphone-adapters/src/backup_adapter.rs`: `create_backup()` runs
    `idevicebackup2` into a `.partial` staging dir via injected
    `ProcessRunnerPort` with timeout, writes an integrity manifest, and
    publishes atomically; `discover_devices()`/`identify_device()` implement
    `DeviceDiscoveryPort`/`DeviceInfoPort`; `inspect_backup()` is read-only
    and never exposes UDID; `BackupCatalogPort::list_backups()` and
    `BackupInspectionPort::inspect_backup()` defined.
  - `crates/iphone-application/src/coordinator.rs`: `restore_backup()`
    enforces consent + destructive approval + exclusive `DeviceId` lock
    (RAII) + journal; verifies backup is restorable and compatible with
    target device before delegating to `BackupPort::restore_backup`.
  - `crates/iphone-adapters/src/process_runner.rs`: `run_tool_with_timeout()`
    enforces a real deadline, kills hung tools, caps captured output, never
    leaks paths/args in errors.
  - `app/desktop/src/main.rs`: composition root wires `BackupAdapter` with
    injected runner/filesystem/clock; `TrustedExecutableRegistry` populated
    from `PATH` at startup (no usbmuxd); all components share one runner.
  - `crates/iphone-adapters/src/backup_adapter.rs`: `create_backup()` now
    returns `Verified` with a real SHA-256 integrity manifest; `restore_backup()`
    runs `idevicebackup2 restore` with timeout; `list_backups()` scans the
    managed root skipping `.partial`; `inspect_backup()` returns `Unknown`
    state for external backups; `calculate_manifest()` hashes files recursively.
  - `crates/iphone-application/src/coordinator.rs`: `create_backup()` operation
    wired (preflight, consent, DeviceLock RAII, delegate to port); `delegate_operation()`
    handles `CreateBackup`.
  - `crates/iphone-application/src/ports.rs`: `FileSystemPort` gains `read_dir()`
    for recursive manifest calculation.
- ODD-04 remediation (this PR #15): filesystem contract, manifest
  cryptographic integrity, restore authorization, journal fail-closed,
  DeviceLock, external backup import, last_seen update:
  - `crates/iphone-adapters/src/filesystem_adapter.rs` (new): implements
    `FileSystemPort` with `std::fs`; enforces relative paths under a
    managed root; rejects absolute paths, traversal (`..`), symlinks in any
    component; exclusive creation via `create_new`; atomic non-overwriting
    publish using `renameat2(RENAME_NOREPLACE)` on Linux (fails explicitly
    when unavailable); propagates `read_dir` errors; incremental
    `read_chunk()`; errors sanitized to not leak private paths.
  - `crates/iphone-domain/src/backup.rs`: `IntegrityManifest` canonical JSON
    serialization (excludes `manifest_hash` and `verified_at`); SHA-256
    recomputed and compared; rejects 64-zero hash, unknown schema,
    malformed hash, `BackupId` mismatch, file count/size mismatch,
    overflow, invalid/duplicate/traversal/absolute paths, unsorted entries;
    `VerifiedIntegrityManifest` cannot be deserialized directly (deserialize
    bypass returns error, must use `verify(expected_backup_id)`).
  - `crates/iphone-domain/src/consent.rs`: `ApprovalToken.backup_id` made
    required for restore (removed `Option`); `token_valid` rejects token
    without `backup_id`; `restore_backup` enforces exact `BackupId` match.
  - `crates/iphone-application/src/coordinator.rs`: journal fail-closed
    (no `let _ =` on `transition`/`append`; errors propagate before native
    tool execution); operation intent, device, backup, and phase persisted
    before `idevicebackup2` invocation.
  - `crates/iphone-application/src/policy.rs`: `DeviceLock` RAII guard
    (`DeviceLockGuard`) auto-releases on success, error, and panic;
    operations on different `DeviceId`s execute concurrently.
  - `crates/iphone-application/src/ports.rs`: `BackupInspectionPort` gains
    `import_backup(source_path)` for external backup import.
  - `crates/iphone-adapters/src/backup_adapter.rs`:
    `copy_external_to_staging()` copies external backup incrementally
    (64 KiB chunks), computes per-file SHA-256 and manifest hash (same
    canonical format as `create_backup`), rejects symlinks/traversal/special
    files, atomic publish; `import_backup()` validates structure
    (`apple-backup/` + valid `Info.plist` header), then delegates to
    `copy_external_to_staging`, returns `Verified` backup with manifest.
  - `crates/iphone-adapters/src/udid_registry.rs`: `device_id_for()`
    updates `last_seen` on every UDID hit; `expire_older_than()` and
    `remove()`/`shutdown()` respect active devices; tests with deterministic
    clock.
  - Packaging (PR #13): `packaging/deb/debian/control` Maintainer fixed to
    `Andy <garciandy579@gmail.com>` (matches ODD-04); `Depends` includes
    `${shlibs:Depends}`; `packaging/deb/debian/changelog` author line fixed
    to valid email; CI workflow triggers on `main`, `feat/**`, `fix/**`,
    and `workflow_dispatch`; maintains `contents: read`, `actionlint`,
    `zizmor`.
