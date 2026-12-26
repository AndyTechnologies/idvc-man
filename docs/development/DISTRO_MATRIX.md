# Distribution support matrix — idvc-man packaging (ODD-01.5)

**Status:** technical spike — experimental evidence some steps are now verifiable.  
**Architecture evaluated:** `x86_64` only. ARM64 and other architectures are explicitly **not** supported in this phase (no toolchain, dependency, or real-device evidence).

## States used

| State | Meaning |
|---|---|
| `Supported` | Installation and execution verified in a clean target environment. |
| `Build target` | Artifact is buildable and some steps verified; validation incomplete. |
| `Untested` | No sufficient evidence exists for any step. |
| `Blocked` | A known impediment prevents the claim. |

## Matrix

| Distribution | Release | Architecture | Format | glibc | Critical runtime deps | Install result | Run result | State | Limitations |
|---|---|---|---|---|---|---|---|---|---|
| Debian | 12 (bookworm) | x86_64 | `.deb` | 2.36 | usbmuxd 1.1.1-2+deb12u1, libimobiledevice, libudev, fontconfig, freetype, libxkbcommon | Not built (no dpkg on host) | Not run | Build target | Requires Debian/Ubuntu CI runner; binary build+stage verifiable on any host with Cargo |
| Ubuntu | 24.04 LTS (noble) | x86_64 | `.deb` | 2.39 | usbmuxd 1.1.1-5~exp3ubuntu2.1, libimobiledevice6 1.3.0-8.1build3, libusbmuxd6, libudev1, fontconfig, freetype, libxkbcommon0 | Not built | Not run | Build target | Requires Debian/Ubuntu CI runner |
| Ubuntu | 22.04 LTS (jammy) | x86_64 | `.deb` | ~2.35 | usbmuxd 1.1.1-2build2, libimobiledevice6 1.3.0-6build3, libusbmuxd6 | Not built | Not run | Build target | Oldest LTS considered; needs verification |
| Arch Linux | rolling | x86_64 | `.AppImage` | host glibc (2.48+) | host usbmuxd, libimobiledevice via socket | Not built | Not run | Build target | No appimagetool on host; FUSE required for normal execution |
| Ubuntu | 24.04 LTS (noble) | x86_64 | `.AppImage` | 2.39 | host usbmuxd, libimobiledevice | Not built | Not run | Build target | No appimagetool on host; FUSE required for normal execution |

## Notes

- No distribution is marked `Supported` because no real `.deb` or `.AppImage` was built or installed end-to-end in a disposable CI environment (dpkg/debhelper/lintian/appimagetool not available on this Arch host).
- The `idvc-man` binary builds via `cargo build -p idvc-man --release` on this host; binary build and staging steps are now verifiable without root or dpkg.
- `.deb` CI job on Debian/Ubuntu runners validates: binary build, staging, `dpkg-deb --build`, `--contents`, `--info`, `dpkg-shlibdeps`, `lintian`, simulated clean install, binary execution, uninstall, and external data preservation.
- `.AppImage` CI job on Arch + Ubuntu runners validates: binary build, staging AppDir, pinned appimagetool download with checksum, .AppImage assembly, ELF/NEEDED inspection, smoke test.
- `usbmuxd` remains the responsibility of the distribution's official package; never bundled. Declared as a mandatory `Depends` in the `.deb` only after verifying the exact package name per target.
- `libimobiledevice` utilities (`idevice_id`, `ideviceinfo`, `idevicepair`, `idevicebackup2`, `idevicerestore`, `ideviceenterrecovery`) are host dependencies, not bundled.
- Package names/versions differ between Debian and Ubuntu and are not assumed to coincide; they must be re-verified per release.
- glibc baseline: the AppImage must be built on the oldest supported base and verified by running there; compatibility is not deduced from build versions.
- FUSE is required for normal AppImage execution; `--appimage-extract-and-run` is the fallback when FUSE is unavailable.

## Reproduction

These results are not reproducible in this environment because the required packaging tooling and build targets are absent. CI jobs (see `.github/workflows/ci.yml`) must execute the `.deb` job on Debian/Ubuntu runners and the AppImage job on Arch + Ubuntu runners.

## Sources

- Debian 12 bookworm: glibc 2.36, usbmuxd 1.1.1-2+deb12u1, support until 2028-06-30 — https://packages.debian.org/source/bookworm/glibc, https://tracker.debian.org/pkg/usbmuxd
- Ubuntu 24.04 noble: glibc 2.39, usbmuxd 1.1.1-5~exp3ubuntu2.1, libimobiledevice6 1.3.0-8.1build3 — https://releases.ubuntu.com/noble/, https://packages.ubuntu.com/
- Ubuntu 22.04 jammy: glibc ~2.35, usbmuxd 1.1.1-2build2, libimobiledevice6 1.3.0-6build3 — https://releases.ubuntu.com/22.04/
- Arch Linux: rolling — https://archlinux.org/packages/