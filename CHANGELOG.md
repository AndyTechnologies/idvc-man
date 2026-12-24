# Changelog

## [Unreleased]

### Added
- Initial repository bootstrap: Git repository on `main`, `.gitignore`,
  `rust-toolchain.toml` (Rust 1.100.1), `Cargo.toml` workspace, `Cargo.lock`.
- Domain crate `iphone-domain`: device, backup, firmware, operation, consent,
  and error models.
- Application crate `iphone-application`: ports, use cases, coordinator,
  consent gate, device lock.
- Adapters crate `iphone-adapters`: process runner (allowlist, sanitized env),
  HTTP client, firmware downloader, IPSW inspector, backup adapter, device
  adapter, host integration, stub adapters.
- GPUI crate `iphone-gpui`: presentation stubs (dashboard, consent dialog).
- Desktop binary `app/desktop`: composition root (`idvc-man`).
- Canonical product specification `docs/specification/MVP-v1.0.0.md` consolidating
  MVP v1 and v2 planning documents (sources preserved under
  `docs/specification/source/`).
- Governance docs: `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `SECURITY.md`,
  `CHANGELOG.md`, `llms.txt`, `llms-full.txt`.
- Architecture docs: `docs/architecture/` directory scaffold.
- Development docs: `docs/development/` directory scaffold.
- GitHub issue templates, PR template, dependabot scaffold.
- CI workflows scaffold (`.github/workflows/`).
- CodeGraph initialized at `.codegraph/` (runtime data, not committed).
