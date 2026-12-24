# ADR-003: Native tooling inventory and detection

## Status

Accepted (read-only inventory, no host modification).

## Context

idvc-man depends on native system tools (`usbmuxd`, `idevice_id`, `ideviceinfo`, `idevicepair`, `idevicebackup2`, `idevicerestore`, `ideviceenterrecovery`, `irecovery`) and shared libraries (`libimobiledevice`, `libusbmuxd`, `libplist`, libudev). These must be detected at runtime without modifying the host.

## Decision

Implement a read-only `HostIntegration` diagnostics abstraction that distinguishes:
- Missing executable / inaccessible executable
- Unsupported version / version not detectable
- Available executable
- Missing shared library / service unavailable / socket inaccessible / USB permission problem

## Evidence (host observation)

| Tool | Status | Path |
|------|--------|------|
| usbmuxd | Present | /usr/bin/usbmuxd |
| idevice_id | Present | /usr/bin/idevice_id |
| ideviceinfo | Present | /usr/bin/ideviceinfo |
| idevicepair | Present | /usr/bin/idevicepair |
| idevicebackup2 | Present | /usr/bin/idevicebackup2 |
| idevicerestore | Not found | — |
| ideviceenterrecovery | Present | /usr/bin/ideviceenterrecovery |
| irecovery | Not found | — |

| Library | Status | Version |
|---------|--------|---------|
| libudev | Present | 262 |
| libimobiledevice | Not found (no .pc) | — |
| libusbmuxd | Not found (no .pc) | — |
| libplist | Not found (no .pc) | — |
| libimobiledevice-glue | Not found (no .pc) | — |
| libirecovery | Not found (no .pc) | — |
| libtatsu | Not found (no .pc) | — |

**usbmuxd service**: exists but inactive (static), no socket at `/var/run/usbmuxd`.

## Consequences

- **Positive**: Detection is read-only; no host modification required.
- **Negative**: `idevicerestore` and `irecovery` are absent on this host; ODD-06 cannot proceed until they are available or a stricter adapter is built.
- **Negative**: Shared library `.pc` files are absent; runtime linking against `libimobiledevice` stack requires host packages.

## Security implications

- idvc-man coexists with the host's `usbmuxd` without replacing, launching, or reconfiguring it.
- No udev rules, no systemd changes, no pairing record access.

## Related ODD phases

- ODD-03: Device discovery (uses this inventory)
- ODD-06: Firmware update (requires `idevicerestore`)
