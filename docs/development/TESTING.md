# Testing Strategy

## Method

TDD is mandatory: RED → GREEN → REFACTOR → VERIFY.

- Write one RED test per requested rule, implement to GREEN, refactor, verify.
- For every existing command or option the change touches, add one regression
  test proving previous behavior still holds; add no other cases.
- Every feature includes tests for: normal operation, boundaries, invalid
  input, error handling, cancellation, partial failure, unsupported behavior,
  security invariants, regression scenarios.

## Testability without hardware

The project must be testable without a physical iPhone. Deterministic fakes and
adapters replace:
- Device discovery (`DeviceDiscoveryPort`)
- Device info (`DeviceInfoPort`)
- Pairing (`PairingPort`)
- Backup (`BackupPort`)
- Firmware catalog/download (`FirmwareCatalogPort`, `FirmwareDownloadPort`)
- IPSW inspection (`IpswInspectionPort`)
- Process runner (`ProcessRunnerPort`)
- Filesystem (`FileSystemPort`)
- USB events (`UsbEventPort`)
- Network consent (`NetworkConsentPort`)
- Destructive approval (`DestructiveApprovalPort`)
- Clock (`ClockPort`)
- Operation journal (`OperationJournalPort`)

## Unit tests (no hardware, no network)

- Normalization/validation of `ProductType`, board, build.
- JSON catalog parsing: missing fields, malformed hash, non-HTTPS URL,
  identifier mismatch, empty list.
- Firmware selection/order by date/version/build; `signed=false` never enables
  update.
- SHA-256 correct/incorrect, incomplete size, missing checksum.
- `BuildManifest.plist` inspection, product/board compatibility,
  `Customer Upgrade Install` variant, `Update` ramdisk presence/absence.
- Operation state machine transitions (allowed/prohibited), consent rules.
- Approval tokens: exact operation, expiry, reuse.
- Backup directory generation: collisions, timezone, safe names, no overwrite.
- Backup states: Partial, Complete, Corrupt, Incompatible, Encrypted, Unknown.
- Native error classification; recovery rules: never auto-erase/auto-restore.

## Contract tests of processes

Inject `ProcessRunnerPort` with fake executables reproducing:
- Missing binary, unsupported version, permission denied.
- Valid/partial output, non-UTF-8 stderr, non-zero exit code.
- Hung process, unexpected close, device disconnection, timeout.
- Output changing between CLI versions.
- Incremental progress, messages containing UDID/password/paths (redaction).
- Prohibited invocation of `--erase`/`--remove`/`--system`.

## Integration tests

- Mock HTTP server: catalog, download, redirects, truncation, timeout,
  cancellation, wrong checksum.
- Small IPSW/ZIP fixtures: controlled manifests, corrupt, malicious,
  compatible/incompatible.
- Fake backup directories: recognizable/unrecognizable Finder/iTunes structures,
  encrypted and unencrypted.
- Temp filesystem: disk full, low space, symlinks, permissions, interrupted
  process, atomic rename.
- Fake USB/device adapter: connect, disconnect, re-enumerate, pairing required,
  device locked, Recovery, DFU.
- Concurrency: no two mutating operations on the same device.

## GPUI Kit UI integration tests

Headless GPUI Kit tests for:
- Dashboard without device, device detected/disconnected.
- Pairing/trust states and tool errors.
- Backup list/ordering, filtering invalid backups.
- Restore dialog with correct device and backup.
- Firmware list, signed/unsigned, outdated-status warning.
- Network consents, risk confirmations.
- Blocked progress without consent.
- Progress, safe cancellation, interruption, recovery panel.
- Accessibility, keyboard, focus, disabled controls in critical operations.

## E2E without iPhone

`FakeDeviceLab` replaces devices, tools, USB and TSS with fake adapters and
walks the full flow from GPUI to application/ports (10 sequences per ODD plan).

## Hardware-in-the-loop (release requirement)

Simulated tests cannot demonstrate real USB/firmware stack safety. Before
tagging v1.0.0 with update enabled, run a controlled matrix on dedicated test
devices: backup/restore compatible, no-erase upgrade, re-enumeration,
recovery, connection failures, on representative devices of each supported
family. Never use a user's primary phone.

**Never perform destructive device operations in unit tests or CI.**
