# ADR-005 — `.AppImage` / AppDir packaging strategy

## Status
Proposed (ODD-01.5 spike)

## Context
`idvc-man` must produce a portable `.AppImage` for distributions outside Debian/Ubuntu, including Arch Linux (spec sections 8.2, 17). The AppImage must include app-owned binaries/helpers and private libraries, while excluding `glibc`, the kernel, GPU drivers, and the host graphics stack. `usbmuxd` must NOT be included. No AppImage tooling is installed on this Arch host, and the binary does not currently build (not a workspace member), so a real `.AppImage` cannot be produced here.

## Decision
Build the AppDir by hand under `packaging/appimage/idvc-man.AppDir/` (AppRun, `.DirIcon`, `usr/bin/idvc-man`, `usr/share/applications/`, `usr/share/icons/`, plus justified private libraries), then assemble with **`appimagetool`**. Use **`linuxdeploy`** only as a cross-check/optional plugin source, not as the primary authoring tool, to avoid two redundant packaging systems.

## Rationale
- `appimagetool` (AppImageKit, reference implementation) takes a complete AppDir and produces a single `.AppImage` with an embedded runtime and read-only squashfs payload. It is the canonical tool for the final artifact and supports integrity verification.
- `linuxdeploy` can deploy Qt/Glib/Gtk app bundles and plugin-ify dependency resolution, but it is opinionated about desktop frameworks and adds redundancy when `appimagetool` already assembles a spec-compliant AppImage.
- Hand-authoring the AppDir makes the included/excluded library decision explicit and auditable, satisfying the spec's requirement to justify each library.

## Library policy (per library)
| Category | Libraries | Rule |
|---|---|---|
| Included | app binary, app-owned helpers, private libs | Justified per library in `packaging/appimage/LIBRARIES.md` |
| Excluded — system base | `glibc`, `libc` | Never package glibc; build on oldest supported base |
| Excluded — host graphics | X11, Wayland, EGL/OpenGL, Vulkan, GPU drivers, fontconfig, freetype, xkbcommon | Obtained from the host system |
| Excluded — host service | `usbmuxd`, libimobiledevice utils | Host dependency; detected read-only at runtime |

## Consequences
- AppDir layout is explicit and version-controlled under `packaging/appimage/`.
- No host-dependent absolute paths baked into the binary; verified by inspecting the built artifact.
- FUSE required for normal AppImage execution; `--appimage-extract-and-run` documented as fallback when FUSE is unavailable.
- On this Arch host (no `appimagetool`, binary not built), a real `.AppImage` cannot be assembled or executed here; CI must run the AppImage job on Arch + Ubuntu runners.
- GUI runtime not verified: the distributed binary currently runs only the CLI composition-root stub.

## Risks
- glibc ABI: must build on the oldest supported base and verify by running on that base; not deduced from build versions.
- Package startup verified ≠ GUI runtime verified.

## References
- AppImage best practices: https://docs.appimage.org/reference/best-practices.html
- AppDir spec: https://docs.appimage.org/reference/appdir.html
- appimagetool: https://github.com/AppImage/appimagetool
- linuxdeploy: https://github.com/linuxdeploy/linuxdeploy
- Spec sections 8.2, 17 (FR-18, acceptance criteria 14)
