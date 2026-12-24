# Development Workflow

## Mandatory model

```text
Issue → Worktree → Implementation → Tests → Pull Request → Review → Merge
```

See `CONTRIBUTING.md` for the full workflow.

## Branch formats

- `feat/<issue-number>-<slug>`
- `fix/<issue-number>-<slug>`
- `docs/<issue-number>-<slug>`
- `refactor/<issue-number>-<slug>`
- `test/<issue-number>-<slug>`

## Worktree location

Worktrees live outside the main repository directory, e.g.
`~/Proyectos/idvc-man-worktrees/feat-12-initial-foundation/`.

## CodeGraph

CodeGraph is initialized at `.codegraph/` (runtime data, not committed). It is
a development/architecture-intelligence tool. Verify index freshness before
relying on symbol searches. Init/update commands are documented here once the
spike validates the exact commands.

## Quality gates

Before any PR:

```bash
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo test --workspace
```

## ODD phases

See `docs/specification/MVP-v1.0.0.md`, section 10 (ODD phase sequence).
