# PackageKit / D-Bus host integration — allowlist and capability matrix (ODD-01.5)

## Scope
Read-only investigation only. No `InstallPackages`, no host modification, no real
transaction. This phase does not add a Rust D-Bus dependency.

## PackageKit D-Bus interfaces investigated

| Interface | Bus name | Object path | Purpose |
|---|---|---|---|
| org.freedesktop.PackageKit | org.freedesktop.PackageKit | /org/freedesktop/PackageKit | Daemon state + transaction creation |
| org.freedesktop.PackageKit.Transaction | org.freedesktop.PackageKit | /org/freedesktop/PackageKit/Transaction/{tid} | Per-transaction operations |
| org.freedesktop.PackageKit.Repository | org.freedesktop.PackageKit | /org/freedesktop/PackageKit/Repository | Repository metadata |

## Read-only methods (permitted in this phase)
- `org.freedesktop.PackageKit.GetDetails` / package details queries
- `org.freedesktop.PackageKit.Resolve` — turns a package name into a `package_id` (not installation)
- `org.freedesktop.PackageKit.SearchNames` — name search
- Capability discovery: backend filters, `BackendAuthor`, supported actions

## Mutant methods (prohibited — never invoked by idvc-man)
- `InstallPackages` and equivalent install operations
- Update / removal transactions
- Any operation that modifies the host

## Allowlist design (future phase)
- Package names/IDs defined by the application, fixed per distribution + release.
- Never derive package identifiers from remote text or arbitrary UI input.
- Check package against the allowlist before any query.
- Reject unknown or ambiguous identifiers.
- Document handling for distributions whose backend does not recognize an expected package.

## Backend capability variance
PackageKit backends announce available capabilities; detecting the service does not
prove a backend supports a desired operation. Read-only capability detection is the
safe surface for this phase.

## No new Rust dependency
`zbus` is not added. A future phase must choose a D-Bus binding and justify it
(MSRV 1.100.1, license, async model, no transversal Tokio, GPUI compatibility,
testing without PackageKit installed).

## Sources
- PackageKit D-Bus Transaction: https://packagekit.freedesktop.org/doc/dbus-org.freedesktop.packagekit1.Transaction.html
- PackageKit concepts: https://packagekit.freedesktop.org/doc/concepts.html
- D-Bus spec: https://dbus.freedesktop.org/doc/dbus-specification.html
