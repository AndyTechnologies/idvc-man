# ADR-004 — `.deb` packaging strategy for Debian/Ubuntu

## Status
Proposed (ODD-01.5 spike)

## Context
`idvc-man` must produce a `.deb` for Debian/Ubuntu whose native runtime dependencies are resolved by APT (spec sections 8.1, 17). The crate `app/desktop` is the composition root (binary `idvc-man`) but is not currently a workspace member, so the binary does not build from `cargo check --workspace` and its dynamic library dependencies cannot yet be inspected. The GPUI GUI is optional and disabled by default; only the CLI composition-root stub exists. No `LICENSE` file exists, so public redistribution cannot be claimed.

## Decision
Use **`dpkg-deb` + a hand-written `debian/` control tree** as the authoritative `.deb` authoring path, with `dpkg-shlibdeps` used to generate shared-library `Depends`. Do not adopt `cargo-deb` as the single packaging system, and do not introduce two redundant packaging systems.

## Rationale
- `cargo-deb` (v3.8.0, MIT) automates `.deb` generation from Cargo metadata but does not compute ELF shared-library dependencies itself; it still needs `dpkg`, `dpkg-dev`, and `liblzma-dev`, and its generated `Depends` must be reviewed/supplemented for native deps (`usbmuxd`, `libimobiledevice`, `libudev`, GPUI libs). cargo-deb alone does not satisfy the spec's `dpkg-shlibdeps` requirement.
- `debhelper`/`dh` is the conventional Debian path and integrates cleanly with `dpkg-shlibdeps`, lintian, and multiple Debian/Ubuntu targets, but it is heavier to configure and requires the Debian toolchain (`dpkg-dev`, `debhelper`, `build-essential`), which is unavailable on this Arch host and cannot be installed without root.
- `dpkg-deb` directly builds a `.deb` from a prepared `DEBIAN/` control tree and filesystem root; it is the lowest-level, most transparent tool and pairs naturally with `dpkg-shlibdeps` for ELF dependency generation. It produces a real, inspectable `.deb` without presuming a particular higher-level framework.

The chosen approach: author `debian/control`, `debian/*.install` files and maintainer scripts by hand; build with `dpkg-deb --build`; run `dpkg-shlibdeps` against the staged binaries to derive `Depends`; run `lintian` for validation. `cargo-deb` remains an optional convenience and is not adopted as the authoritative system.

## Consequences
- Packaging metadata lives under `packaging/deb/` (control, install files, maintainer scripts) — auditable and version-controlled.
- Shared-library dependencies are derived from real ELF `NEEDED` entries via `dpkg-shlibdeps`, not assumed.
- No second `usbmuxd` daemon; `usbmuxd` declared as a mandatory `Depends` only after verifying its package name on each target.
- No maintainer scripts with network, downloads, source compilation, or root execution.
- On this Arch Linux host (no root, no `dpkg`/`debhelper`/`lintian`), a real `.deb` cannot be built or installed here; CI must run the `.deb` job on a Debian/Ubuntu runner.

## Risks
- `cargo-deb` not adopted means some automation is manual; mitigated by CI validating the hand-authored tree.
- The entrypoint discrepancy (binary not a workspace member, GPUI disabled) means "package startup verified" applies only to the CLI stub, not a GUI runtime. Tracked separately.

## References
- cargo-deb v3.8.0: https://github.com/kornelski/cargo-deb
- Debian Policy ch. sharedlibs: https://www.debian.org/doc/debian-policy/ch-sharedlibs.html
- dpkg-shlibdeps: https://manpages.debian.org/dpkg-shlibdeps
- Spec sections 8.1, 17 (FR-17, acceptance criteria 13, 15)
