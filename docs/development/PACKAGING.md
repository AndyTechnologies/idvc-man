# Packaging

## Distribution artifacts (v1.0.0)

- `.deb` for Debian/Ubuntu.
- `.AppImage` portable for other distributions (e.g. Arch).

## `.deb` (Debian/Ubuntu)

- Native dependencies resolved by APT (declared in `Depends`/`Recommends`).
- `usbmuxd` declared as mandatory dependency (exact names/versions verified per
  release target).
- Dynamic library dependencies generated via `dpkg-shlibdeps`; review
  `Depends`, `Recommends`, `Breaks`, `Conflicts` per target.
- `idevicerestore` helper (audited build) in `libexec` private; never rely on a
  PATH-found unvalidated version.
- Maintainer scripts minimal, idempotent, non-interactive. No downloads, no
  source compilation, no Internet contact from `postinst`. Never run the app as
  root.
- No second `usbmuxd` daemon; no udev/systemd rule modifications. The official
  `usbmuxd` package owns its service, socket, user, and udev rules.
- Remove only files owned by our package; never touch user pairing records,
  backups, or data during upgrade/remove.

## `.AppImage` (portable)

- Single-application portable artifact (AppRun, desktop/icons, helper
  executables, private libraries).
- `usbmuxd` outside the payload: host daemon tied to USB, udev, permissions.
  Use the system socket; never start a second instance by default.
- `HostIntegrationChecker`: read-only detection of `usbmuxd`, socket, service,
  udev rules/permissions, pairing.
- If `usbmuxd` is missing, offer an explicit "Install USB integration" button
  only when PackageKit D-Bus is available and its backend supports the
  operation. Show package candidates, simulate/resolve if allowed, show summary
  before `InstallPackages`. Uses PackageKit/PolicyKit; never shell commands or
  `sudo`.
- PackageKit is optional. If absent, the AppImage shows the required package
  and verified instructions without installing anything.
- Allowlist of package names/IDs per distribution; PackageKit never receives
  names derived from remote text or arbitrary input.
- Build on the oldest supported base system; explicit inventory of included vs
  excluded libraries. No `glibc`, kernel, GPU drivers, or host graphics stack.

## Rule of product

- `.deb` = dependency resolved automatically by APT.
- `.AppImage` = portable app + host diagnosis + optional PackageKit installation.
- "Automatic installation on all distributions" is not a promise of the AppImage
  by itself.

Packaging technical spike occurs in ODD phase ODD-01.5.
