# ADR-006 — PackageKit / D-Bus host integration (optional, read-only)

## Status
Proposed (ODD-01.5 spike)

## Context
The `.AppImage` should optionally detect missing host integration (e.g. `usbmuxd`) and, only when PackageKit D-Bus is available and its backend supports the operation, guide the user through installing the required package via PackageKit/PolicyKit (spec sections 6, 8.2). No application-side package installer is built in this phase. This phase is read-only research: no `InstallPackages`, no host modification, no real transaction.

## Decision
Do not add a production D-Bus dependency (e.g. `zbus`) in ODD-01.5. Define a future port `HostIntegrationPort` in the application layer with an adapter implemented behind it in a later phase. Document the PackageKit D-Bus interfaces and capabilities investigated here, plus a per-distribution package allowlist. All PackageKit interaction is read-only queries (`Resolve`, `GetDetails`, `SearchNames`, capability discovery); mutation methods (`InstallPackages`, update/remove transactions) are explicitly prohibited.

## Rationale
- PackageKit exposes three D-Bus interfaces: `org.freedesktop.PackageKit` (daemon), `org.freedesktop.PackageKit.Transaction` (per-transaction), and `org.freedesktop.PackageKit.Repository`. `Resolve` turns a package name into a `package_id`; it is not installation.
- Backends announce capabilities; detecting the service does not prove the backend supports a desired operation. Read-only capability detection is the safe surface for this phase.
- Adding `zbus` would pull a transversal async runtime (Tokio or zbus's own), which the project deliberately avoids without architectural justification (spec section 6, DEPENDENCIES "What we deliberately do NOT add").
- The application must never derive package identifiers from remote text or arbitrary UI input; a fixed allowlist per distribution/release is required.

## Consequences
- `packaging/packagekit/` documents the D-Bus interface map, read-only vs. mutant methods, backend capability matrix, and the allowlist design.
- No new Cargo dependency is introduced in this phase.
- `HostIntegrationChecker` (AppImage) performs read-only detection of `usbmuxd`, socket, service, udev rules/permissions, pairing.
- If PackageKit is absent, the AppImage shows the required package and verified instructions without installing anything.

## Risks
- Backend capability variance across distributions is not yet measured; only documented as a risk.
- No `zbus` means no compile-time D-Bus contract; a future phase must choose a D-Bus binding and justify it (MSRV, license, async model, GPUI compatibility, no Tokio).

## References
- PackageKit D-Bus Transaction: https://packagekit.freedesktop.org/doc/dbus-org.freedesktop.packagekit1.Transaction.html
- PackageKit concepts: https://packagekit.freedesktop.org/doc/concepts.html
- D-Bus spec: https://dbus.freedesktop.org/doc/dbus-specification.html
- Spec sections 6, 8.2; acceptance criteria 16
