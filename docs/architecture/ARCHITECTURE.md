# idvc-man Architecture

## Dependency direction (rule: inward)

```text
GPUI Presentation
       | commands / view models
       v
Application / Use Cases
       | ports (traits)
       v
Domain
       ^
       | adapters implement ports
Infrastructure Adapters ---> Domain Ports
       |
       v
Native tools / HTTP / Filesystem / Linux
```

## Layers

### Domain (`crates/iphone-domain`)

Owns: core entities, value objects, domain invariants, operation states, typed
errors, safety policies.

Must NOT depend on: GPUI, libimobiledevice, idevicerestore, usbmuxd, HTTP
implementations, Linux-specific APIs, concrete filesystem implementations.

Key models:
- `Device`, `DeviceId`, `ProductType`, `DeviceState`
- `Backup`, `BackupId`, `BackupState`, `BackupKind`
- `Firmware`, `FirmwareId`, `FirmwareBuild`, `SignedState`
- `Operation`, `OperationId`, `OperationState`, `OperationPhase`, `OperationKind`, `OperationRisk`
- `ConsentGrant`, `ConsentScope`, `ApprovalToken`
- `DomainError` (typed errors)

### Application (`crates/iphone-application`)

Owns: use cases, operation orchestration, consent coordination, safety
preconditions, port definitions, progress and cancellation contracts.

Ports:
- `DeviceDiscoveryPort`, `DeviceInfoPort`, `PairingPort`
- `BackupPort`, `BackupInspectionPort`, `BackupCatalogPort`
- `FirmwareCatalogPort`, `FirmwareDownloadPort`, `IpswInspectionPort`
- `RestorePort`, `ProcessRunnerPort`, `FileSystemPort`, `UsbEventPort`
- `NetworkConsentPort`, `DestructiveApprovalPort`, `ClockPort`, `OperationJournalPort`

### Adapters (`crates/iphone-adapters`)

Owns: native process integration, HTTP clients, device discovery, backup
filesystem operations, IPSW validation, host integration.

Adapters implement the ports defined in `iphone-application`.

### GPUI (`crates/iphone-gpui`)

Owns: presentation, view state, user interaction, explicit confirmation UX,
operation progress. Never place authoritative safety logic exclusively in the UI.

### Composition root (`app/desktop`)

Wires adapters into use cases and presents them through GPUI.

## Operation state machine

```text
Created → Preflight → WaitingForConsent → WaitingForConfirmation
       → Running → Verifying → Succeeded
                          └→ Failed / Interrupted / RecoveryRequired
```

Update subphases: `DeviceCheck`, `BackupCheck`, `FirmwareCheck`,
`TssAuthorization`, `Prepare`, `Write`, `Reboot`, `Reconnect`, `PostVerify`.

Only one mutating operation per device at a time.

## Crate boundaries

```
crates/
  iphone-domain/          # domain (no GUI, no native iOS, no OS APIs)
  iphone-application/     # use cases + ports
  iphone-adapters/        # infrastructure adapters
  iphone-gpui/            # presentation (GPUI)

app/
  desktop/                # composition root
```

No crate per domain entity. Split adapters into separate crates only via ADR
when there is a concrete reason.

## Initial architecture diagram

See `docs/architecture/ARCHITECTURE.md` (this file). A visual diagram can be
added in ODD-07 when GPUI views are built.
