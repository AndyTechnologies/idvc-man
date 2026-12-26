# Packaging

## Distribution artifacts (v1.0.0)

- `.deb` for Debian/Ubuntu.
- `.AppImage` portable for other distributions (e.g. Arch).

---

## `.deb` (Debian/Ubuntu) — ODD-01.5 spike result

**Strategy (ADR-004):** hand-authored `debian/` control tree built with `dpkg-deb`,
with shared-library dependencies derived by `dpkg-shlibdeps`. `cargo-deb`
(v3.8.0) was evaluated but not adopted as the authoritative system because it
does not compute ELF shared-library dependencies itself and still requires
`dpkg`/`dpkg-dev`/`liblzma-dev`. No two redundant packaging systems are
introduced.

### Package metadata (`packaging/deb/DEBIAN/control`)
- `Package: idvc-man`, `Version: 0.1.0`, `Architecture: amd64`.
- `Depends: usbmuxd, libimobiledevice6, libusbmuxd6, libudev1, libfontconfig1, libfreetype6, libxkbcommon0`.
- `Recommends: libimobiledevice-glue, libirecovery`.
- `usbmuxd` declared as a mandatory dependency only after verifying its exact
  package name per target (never bundled, never a second daemon).

### Maintainer scripts (`packaging/deb/DEBIAN/{postinst,prerm,postrm}`)
- Minimal, idempotent, non-interactive.
- No downloads, no source compilation, no Internet contact, no root execution,
  no host service/udev modifications, no pairing-record or backup access.
- Scripts are executable (755); no interactive prompts, no network, no package
  manager operations, no user data modification.

### Spike status
On this Arch Linux host, the `idvc-man` binary builds via `cargo build -p idvc-man --release`.
The binary can be staged under `packaging/deb/` and a `.deb` directory structure
is viable. A real `.deb` cannot be built or installed here (no `dpkg`/`debhelper`/`lintian`,
no root). The `.deb` CI job runs on Debian/Ubuntu runners and validates:
  - Binary build and staging
  - `dpkg-deb --build` and `--contents`
  - `dpkg-shlibdeps` for shared-library dependencies
  - `lintian` validation
  - Simulated clean install in a disposable root directory
  - Binary execution and uninstall
  - Verification that external data is preserved

The spike limitation is partially resolved: the binary build and staging steps are
now verifiable on any host with Cargo; the dpkg-deb and lintian steps require a
Debian/Ubuntu target.

---

## `.AppImage` (portable) — ODD-01.5 spike result

**Strategy (ADR-005):** hand-authored AppDir under `packaging/appimage/idvc-man.AppDir/`
(AppRun, `.DirIcon`, `usr/bin/idvc-man`, `usr/share/applications/`,
`usr/share/icons/`, plus justified private libraries), assembled with
`appimagetool`. `linuxdeploy` is a cross-check only, not a second packaging
system.

### Library policy (`packaging/appimage/LIBRARIES.md`)
Each library is classified as included / excluded-system-base /
excluded-host-graphics / excluded-host-service / pending-validation. glibc,
kernel, GPU drivers, host graphics stack, and usbmuxd are never bundled.

### Spike status
The `idvc-man` binary builds via `cargo build -p idvc-man --release` and is
available under `packaging/appimage/idvc-man.AppDir/usr/bin/idvc-man`.
AppRun and LIBRARIES.md are now tracked (previously unignored). The AppImage
CI job runs on Arch + Ubuntu runners and validates:
  - Binary build and staging into AppDir
  - Download pinned appimagetool with SHA-256 checksum verification
  - AppDir assembly with `appimagetool`
  - ELF/NEEDED inspection via `readelf`/`objdump`
  - Smoke test execution

The spike limitation is partially resolved: the binary build and AppDir staging
steps are now verifiable on this host; the appimagetool download and .AppImage
assembly steps require CI runners with FUSE and appimagetool.

---

## PackageKit / D-Bus host integration — ODD-01.5 spike result

**Strategy (ADR-006):** read-only investigation only. No `InstallPackages`,
no host modification, no real transaction, no production Rust D-Bus dependency
(`zbus` not added). A future phase must choose a D-Bus binding and justify it
(MSRV 1.100.1, license, async model, no transversal Tokio, GPUI compatibility,
testing without PackageKit installed).

The allowlist design lives in `packaging/packagekit/ALLOWLIST.md`: package
names/IDs defined by the application per distribution+release, never derived
from remote text or arbitrary UI input, checked before any query.

All PackageKit acceptance criteria are documented as investigated capabilities;
none were exercised against a real PackageKit daemon (absent on this host).

---

## Cross-cutting rules (unchanged, non-negotiable)

- No `sudo`, `apt`, `pacman`, `dnf` from the app flow.
- No second `usbmuxd` daemon; no udev/systemd modifications.
- No maintainer-script network traffic.
- No user data/pairing records/backups touched during install/remove.
- No glibc, kernel, or GPU drivers in any artifact.