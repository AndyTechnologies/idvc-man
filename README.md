# idvc-man

iPhone manager for Linux — a native desktop application for managing iPhones.

## Product objectives

`idvc-man` is a Linux desktop application for managing iPhones, built with safety and reliability as the top priorities. The MVP v1.0.0 scope includes:

- Automatic iPhone connection/disconnection detection.
- Device identification and information retrieval (`ProductType`, version, build).
- Local backups: create, list, validate, import, restore (with explicit confirmation).
- IPSW firmware catalog browsing through `ipsw.me`.
- IPSW download with SHA-256 verification and atomic publish.
- Safe iOS update operations with explicit safety controls (strict no-erase mode).
- Recovery workflows that prioritize user data and require explicit authorization.
- Explicit user authorization before every network-dependent operation.
- Explicit user authorization before destructive or potentially data-losing operations.

## Current development status

**Pre-v1.0.0 bootstrap.** The repository is being initialized. No release has been published. Unimplemented features are not claimed as available. See `docs/specification/MVP-v1.0.0.md` for the canonical specification.

## MVP scope (v1.0.0)

Included: device detection/identification, pairing/trust UI, backups (create/list/validate/import/restore), IPSW catalog query, IPSW download + SHA-256 verification, preflight checks, non-erasing update with TSS authorization, operation journal, explicit consent/confirmation gates.

Excluded: downgrade to unsigned firmware, SHSH blobs, jailbreak, custom firmware, Activation Lock bypass, media/app sync, iCloud backup, password recovery for backups, automatic restore after update failure, background firmware checks, telemetry, Windows/macOS support, Arch `.pkg.tar.zst` or RPM packages.

See `docs/specification/MVP-v1.0.0.md` (sections 2.1 and 2.2) for the complete inclusion/exclusion lists.

## Architecture overview

Hexagonal / Ports and Adapters with the dependency rule pointing inward:

```text
GPUI Presentation
       |
       v
Application / Use Cases
       |
       v
Domain

Infrastructure Adapters ---> Domain Ports
       |
       v
Native tools / HTTP / Filesystem / Linux
```

- **Domain** (`crates/iphone-domain`): core entities, value objects, invariants, typed errors, safety policies. No GPUI, no native iOS tooling, no OS-specific APIs.
- **Application** (`crates/iphone-application`): use cases, ports, operation coordinator, consent gates.
- **Adapters** (`crates/iphone-adapters`): native CLI, HTTP, filesystem, udev, host integration.
- **GPUI** (`crates/iphone-gpui`): presentation and user interaction only. No authoritative safety logic in the UI.

The desktop application (`app/desktop`) is the composition root.

## Technology stack

| Layer | Choice |
|-------|--------|
| Language | Rust 1.100.1+ (pinned via `rust-toolchain.toml`) |
| Desktop UI | GPUI Kit 1.1.0 |
| Architecture | Hexagonal / Ports and Adapters |
| Serialization | serde + serde_json |
| Hashing | sha2 (SHA-256) |
| HTTP client | ureq (TLS, consent-gated) |
| Build system | Cargo (workspace, `Cargo.lock` committed) |

Native system dependencies (runtime, managed by the host or packages): `usbmuxd`, `libimobiledevice` utilities (`idevice_id`, `ideviceinfo`, `idevicepair`, `idevicebackup2`, `idevicerestore`, `ideviceenterrecovery`), `libirecovery`/`irecovery`, `libudev`.

## Linux support and distribution formats

- `.deb` for Debian/Ubuntu — native dependencies resolved by APT.
- `.AppImage` portable for other distributions (e.g. Arch) — includes app-owned libraries/helpers; detects host `usbmuxd` integration; optional PackageKit/PolicyKit-assisted installation.

See `docs/development/PACKAGING.md` and `docs/architecture/DEPENDENCIES.md`.

## Development prerequisites

- Rust 1.100.1 or newer (`rust-toolchain.toml` pins `1.100.1`).
- `cargo`, `rustc`.
- For native integration (not required to compile the workspace stubs): `usbmuxd`, `libimobiledevice`, `idevicerestore`, `libudev` development headers.
- GPUI Kit compatible Linux desktop environment.

## Build instructions

```bash
# Check the workspace compiles
cargo check --workspace --all-targets

# Run tests
cargo test --workspace

# Run clippy (warnings denied)
cargo clippy --workspace --all-targets -- -D warnings

# Format check
cargo fmt --all -- --check
```

## Test instructions

```bash
cargo test --workspace
```

Tests must run without a physical iPhone and without network access (deterministic fakes and adapters). Hardware-in-the-loop validation is a separate release requirement.

## Packaging instructions

Not implemented in bootstrap. Packaging technical spike occurs in ODD phase ODD-01.5. See `docs/development/PACKAGING.md`.

## Security principles

- No silent `--erase` or equivalent fallback.
- No automatic destructive compensation after a failed update.
- No automatic restore from backup after an error.
- Every network operation requires prior explicit user authorization.
- Every destructive operation requires explicit confirmation.
- Native commands use explicit executable paths and structured argument lists (never `sh -c`).
- No logging of backup contents, pairing records, or credentials.

See `SECURITY.md` and `docs/architecture/SECURITY.md`.

## Links to project documentation

- `docs/specification/MVP-v1.0.0.md` — canonical product specification
- `docs/architecture/ARCHITECTURE.md` — architecture overview
- `docs/architecture/DEPENDENCIES.md` — dependency decisions
- `docs/development/TESTING.md` — testing strategy
- `docs/development/WORKFLOW.md` — development workflow
- `docs/development/PACKAGING.md` — packaging
- `docs/development/VERSIONING.md` — versioning and SemVer
- `AGENTS.md` — instructions for coding agents
- `CONTRIBUTING.md` — contribution workflow
- `SECURITY.md` — security policy
- `CHANGELOG.md` — changelog

## Contribution workflow

`Issue → Worktree → Implementation → Tests → Pull Request → Review → Merge`

See `CONTRIBUTING.md` for branch naming, commit conventions, acceptance criteria, and required checks.

## License

To be determined. See `LICENSE` (not yet added).
