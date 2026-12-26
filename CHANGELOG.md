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
