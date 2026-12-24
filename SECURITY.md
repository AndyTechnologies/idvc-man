# Security Policy

## Threat model entry points

- USB connection of an iPhone to the host (device enumeration, pairing/trust).
- Network access to `api.ipsw.me` (firmware catalog) and Apple TSS services
  during firmware update.
- Local filesystem (backup storage, IPSW cache, operation journal).
- Native helper processes (`idevice_id`, `idevicebackup2`, `idevicerestore`,
  `idevicepair`, `irecovery`, `usbmuxd`).

## User-data protection

- Backups are stored under `$XDG_DATA_HOME/<app-id>/backups/` with a per-day
  folder, UTC timestamp, and random UUID to avoid collisions.
- Backup integrity is verified via locally recorded file hashes; a backup is
  marked `Complete` only after structural validation, never solely by exit code.
- The UDID/serial is never logged; the UI may show it partially or allow the
  user to copy it on explicit action.
- Backup contents, secrets, pairing records, and credentials are never logged.
- Backups are never overwritten; interrupted backups are `.partial`/quarantined
  and never listed as restorable.
- Passwords are not persisted in v1 and never passed via argv/environment.

## Native process execution restrictions

- Native helper commands use explicit executable paths and structured argument
  lists (`Command::new` + args). Never `sh -c` or string interpolation.
- An allowlist of executables is enforced (`crates/iphone-adapters/src/process_runner.rs`).
- The inherited environment is sanitized (`env_clear` + minimal allowlist).
- `sudo`, `apt`, `pacman`, `dnf`, and privileged scripts are never executed
  from the application flow.
- No second `usbmuxd` daemon is started; no udev/systemd rules are modified.
- `--erase`, `--remove`, `--system`, and `--latest` are never used in safe flows.

## Backup integrity

- Backup integrity means local files match recorded hashes and structure is
  readable. It does **not** demonstrate that Apple allows restoring every item
  nor that all iPhone data is included.
- Restoration works on a copy of the source backup when viable.
- Restoring requires explicit confirmation of destination device and operation.

## Firmware verification

- IPSW is downloaded to a `.part` temporary file; SHA-256 is computed and
  compared with catalog metadata before atomic publish.
- `BuildManifest.plist` is inspected (without full extraction) for
  product/board compatibility and presence of the `Customer Upgrade Install`
  variant and `Update` ramdisk.
- No IPSW that does not match the device/board exactly, or that lacks a
  verified no-erase path, can reach the update port.
- `signed` status from `ipsw.me` is an observation, not authoritative; TSS
  authorization from Apple is required at update time.

## Explicit consent requirements

- Every network-dependent operation requires prior explicit user authorization,
  specifying the operation and its scope (`IpswCatalogQuery`, `IpswDownload`,
  `AppleTssRequest`).
- Every destructive or potentially data-losing operation requires explicit
  confirmation (`DestructiveApprovalPort`).
- No permanent permissions by default. The user can reject without starting the
  operation.

## Vulnerability reporting

A security contact address has not yet been established. Report suspected
security issues through the repository's issue tracker using the security
concern template (`.github/ISSUE_TEMPLATE/security.yml`), which routes to a
restricted reporting path rather than encouraging public disclosure of
vulnerabilities.

This document will be updated once a security contact is established.
