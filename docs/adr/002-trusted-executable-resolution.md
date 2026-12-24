# ADR-002: Native executable identity and trusted path resolution

## Status

Accepted.

## Context

The existing `ProcessRunner` checked only the executable's basename against an allowlist (`idevice_id`, `idevicebackup2`, `usbmuxd`, etc.) and then executed the caller-supplied path. This is insufficient because:

1. An untrusted executable named `idevice_id` in `/tmp` would pass the basename check.
2. A symlink pointing outside trusted locations would pass.
3. `usbmuxd` was in the allowlist, but idvc-man must never launch or restart a competing privileged daemon — it must reuse the host-managed instance.

## Decision

Introduce a `TrustedExecutableRegistry` that maps `NativeToolIdentity` values to canonical absolute paths. Callers supply a `NativeToolIdentity`, never a filesystem path. The registry is populated once at startup from a trusted source and canonicalizes paths.

- `usbmuxd` is **removed** from application launch permissions.
- Allowed identities: `idevice_id`, `ideviceinfo`, `idevicepair`, `idevicebackup2`, `idevicerestore`, `ideviceenterrecovery`, `irecovery`.
- Process invocation remains shell-free (`Command::new` + structured args), with sanitized environment (`env_clear` + minimal allowlist).

## Consequences

- **Positive**: Basename spoofing and symlink escape are impossible at the API level.
- **Positive**: `usbmuxd` cannot be launched through ordinary application operations.
- **Negative**: Callers must register trusted paths at startup; an unregistered tool returns `NotImplemented` rather than executing an untrusted path.
- **Negative**: Distribution-specific paths must be discovered at startup (not hardcoded).

## Test evidence

Six regression tests cover: disallowed executable, untrusted same-named executable, untrusted symlink, `usbmuxd` rejection, unregistered tool rejection, and trusted registration/resolution. All pass.

## Related ODD phases

- ODD-03: Device discovery (depends on ProcessRunner security)
- ODD-04: Backup/restore (depends on ProcessRunner security)
