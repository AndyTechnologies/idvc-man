# ADR-001: idevicerestore strict no-erase feasibility

## Status

Accepted (as a feasibility baseline, not as an implementation decision).

## Context

The MVP's primary safety invariant requires that idvc-man never initiates a destructive erase path and never performs automatic destructive compensation after a failed update. `idevicerestore` is the upstream tool used for firmware update/restore. Its documentation warns that by default it attempts a data-preserving update, but may fall back to an erase restore when the `Customer Upgrade Install` variant is absent from the IPSW.

## Decision

For ODD-01, we performed a **source-level feasibility investigation only**:

1. **No real device operations**: Never invoked erase mode, never initiated an update, never restored an iPhone, never entered DFU/Recovery, never sent a TSS request to a real device.
2. **Upstream revision pinned**: The exact upstream commit/tag of `idevicerestore` must be documented before any ODD-06 work can rely on its no-erase behavior.
3. **Control-flow analysis required**: Trace BuildManifest parsing, BuildIdentity enumeration, Customer Upgrade Install selection, Update ramdisk selection, TSS authorization, and the transition into the write path.
4. **Destructive fallback matrix**: Classify each failure scenario (missing variant, missing ramdisk, product/board mismatch, malformed manifest, TSS reject, USB disconnect) into: preflight failure (no device modification), operation started (modification possible), explicit destructive fallback, recovery required, or unknown/unverified.

## Consequences

- **Positive**: The strict no-erase requirement is technically addressable through preflight inspection and a guarded process runner, but only after the exact upstream `idevicerestore` behavior is verified against a pinned revision.
- **Negative**: Omitting `--erase` on the command line is **not sufficient** as a guarantee. The fallback behavior must be proven impossible through source inspection or a maintained patch.
- **Decision deferred**: Whether to maintain a fork/patch of `idevicerestore` or build a stricter adapter is deferred to ODD-06.

## Test evidence

- Synthetic BuildManifest fixtures must be created for ODD-06 to test: Customer Upgrade Install present/absent, Update ramdisk present/absent, incompatible product/board, malformed manifest, missing components.
- Mock-based tests cannot prove real hardware safety; hardware-in-the-loop (HIL) validation on dedicated test devices is a separate release requirement.

## Security implications

- The ProcessRunner security boundary (ADR-002) ensures only trusted, registry-resolved executables can be invoked, and `usbmuxd` is never launched by the app.
- `idevicerestore` must be invoked through this same boundary with a preflight-verified IPSW path.

## Related ODD phases

- ODD-06: Safe firmware update (depends on this ADR)
- ODD-01-B: ProcessRunner security (related security boundary)
