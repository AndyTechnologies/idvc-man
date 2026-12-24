# Versioning and Semantic Versioning

## Policy

`idvc-man` follows [SemVer 2.0.0](https://semver.org/spec/v2.0.0.html) and
[Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/).

The project is **not** v1.0.0 merely because its MVP specification is numbered
v1.0.0. Pre-1.0.0 development versions are used until the actual MVP acceptance
criteria are met.

## Version convention

- `0.MINOR.PATCH` during initial development (current: `0.1.0`).
- `1.0.0` only after the complete MVP release gate passes.

### Patch increment
Bug fixes, small internal changes that do not alter behavior.

### Minor increment
New backward-compatible functionality.

### Major increment
Breaking changes; `1.0.0` is the first major.

### Pre-release versions
`0.1.0-alpha.1`, `0.1.0-beta.2`, etc. as needed before `1.0.0`.

## Release tags

No release tag is created or published during bootstrap. A tag is created only
after the release process (see `docs/specification/MVP-v1.0.0.md`, section on
release discipline) is completed.

## Version consistency

Workspace package versions and distributed artifact metadata must stay in sync.
Do not change version numbers arbitrarily; changes go through the changelog and
release process.
