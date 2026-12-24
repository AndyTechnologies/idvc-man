# Dependency Decisions

## Governance

Every dependency must be justified before introduction, documenting:
- Problem it solves.
- Why the standard library or an existing dependency is insufficient.
- Alternatives considered.
- Maintenance status.
- License.
- Security implications.
- MSRV compatibility (Rust 1.100.1).
- Compilation implications.
- Testing implications.

## Dependency classification

### Core / domain

| Crate | Version | Justification | License |
|-------|---------|---------------|---------|
| serde | 1 | Serialization of domain models and JSON | MIT/Apache |
| serde_json | 1 | JSON for IPSW catalog and manifests | MIT/Apache |
| thiserror | 1 | Typed domain errors | MIT/Apache |
| sha2 | 0.10 | SHA-256 for IPSW and backup integrity | MIT/Apache |
| time | 0.3 | Stable UTC timestamps | Apache/MIT |
| uuid | 1 | Random UUID per backup to avoid collisions | MIT/Apache |
| tracing | 0.1 | Structured operation traces | MIT |

### Application

| Crate | Version | Justification | License |
|-------|---------|---------------|---------|
| directories | 5 | Resolve XDG data/cache/config paths | Unlicense/MIT/Apache |

### Infrastructure / adapters

| Crate | Version | Justification | License |
|-------|---------|---------------|---------|
| ureq | 2 | Consent-gated HTTP for IPSW catalog + download | MIT |
| zip | 0.6 | Inspect BuildManifest.plist without full extraction | Apache/MIT |
| tempfile | 3 | Secure temp files + atomic publish | Apache/MIT |
| udev | 0.9 | Linux USB hotplug event subscription | MIT/LGPL |
| plist | 1.2 | Read Info.plist / Manifest.plist / BuildManifest.plist | MIT |

### Presentation / GPUI

| Crate | Version | Justification | License |
|-------|---------|---------------|---------|
| gpui-kit | 1.1.0 | Native Rust desktop UI with headless tests | Apache-2.0 |

### Development / testing

Not yet added (placeholders in workspace). Candidate: `insta`, `proptest`.

## Native system dependencies (runtime)

| Component | Use | Classification |
|-----------|-----|----------------|
| usbmuxd | USB multiplexing for iOS | Host dependency (package-managed) |
| libimobiledevice + utils | discovery, info, pairing, backup | Host dependency |
| idevicerestore | IPSW update/restore | Critical binary; pinned commit, strict no-erase |
| libirecovery / irecovery | recovery/DFU states | Host dependency |
| libudev | USB device monitoring | Host dependency (dev headers for build) |

## What we deliberately do NOT add

- Tokio, async-trait (no transversal async runtime).
- Tauri, React, Electron, or unrelated desktop frameworks.
- SQLite, ORM, plugin runtime.
- `idevice` Rust crate (0.1.x) as backend core (research software, unstable).
- Un audited FFI bindings.
- `anyhow` in the domain (loses error classification).

## MSRV

Rust 1.100.1. Verify each dependency compiles with this toolchain before
adoption.
