# AppImage library inclusion/exclusion inventory (ODD-01.5 spike)
#
# Each library is classified as: included / excluded-system-base /
# excluded-host-graphics / excluded-host-service / pending-validation.
#
# Rules (spec sections 8.2, 17):
#   - Never package glibc, kernel, or GPU drivers.
#   - Never include the host graphics stack indiscriminately.
#   - Never include usbmuxd.
#   - Never distribute an unaudited helper.

| Library | Category | Version | Origin | License | Reason included | Reason not host |
|---|---|---|---|---|---|---|
| idvc-man (binary) | included | 0.1.0 | app build | MIT/Apache (pending LICENSE) | The application executable | N/A (app-owned) |
| glibc / libc | excluded-system-base | host | host | LGPL | n/a | Never package glibc (AppImage rule) |
| libstdc++ | excluded-system-base | host | host | GPL/Runtime exception | n/a | Obtained from host base system |
| libgcc_s | excluded-system-base | host | host | GPL/Runtime exception | n/a | Obtained from host base system |
| libfontconfig | excluded-host-graphics | host | host | MIT | n/a | Part of host graphics stack |
| libfreetype | excluded-host-graphics | host | host | GPL/BSD-like | n/a | Part of host graphics stack |
| libxkbcommon | excluded-host-graphics | host | host | MIT | n/a | Part of host graphics stack |
| libwayland / libEGL / libGL / libvulkan | excluded-host-graphics | host | host | MIT | n/a | Host graphics drivers; never bundled |
| GPU drivers (nvidia/amd/intel) | excluded-host-graphics | host | host | vendor | n/a | Never package GPU drivers |
| usbmuxd | excluded-host-service | host | distro pkg | GPL | n/a | Host-owned daemon; never bundled, never started by app |
| libimobiledevice utils | excluded-host-service | host | distro pkg | LGPL | n/a | Host dependency; detected read-only at runtime |

Pending validation:
- GPUI Kit runtime libraries (fontconfig/freetype/xkbcommon/Wayland/X11): the
  current binary does not build GPUI (feature disabled, app/desktop not a
  workspace member), so no ELF NEEDED set exists yet to classify. Once GPUI is
  enabled (ODD-01/Odd-07), inspect `ldd`/`readelf -d` on the real binary and
  move each library to included or excluded with justification.

No absolute host-dependent paths are compiled into the AppDir binaries (to be
verified by `readelf`/`objdump` on the real artifact in CI).
