# Contributing to idvc-man

## Workflow

Every change follows:

```text
Issue → Worktree → Implementation → Tests → Pull Request → Review → Merge
```

### 1. Issue

Every independently reviewable feature, bug fix, or architectural modification
must have a GitHub Issue. Use the templates under `.github/ISSUE_TEMPLATE/`.
Issues must describe: objective, context, scope, out-of-scope work, requirements,
acceptance criteria, testing requirements, dependencies, risks, relevant
product/architecture clauses, and changelog impact.

### 2. Worktree

Implementation takes place in a dedicated Git worktree, outside the main
repository directory:

```text
~/Proyectos/
├── idvc-man/
└── idvc-man-worktrees/
    └── feat-<issue>-<slug>/
```

Branch naming: `feat/<issue-number>-<slug>`, `fix/<issue-number>-<slug>`,
`docs/<issue-number>-<slug>`, `refactor/<issue-number>-<slug>`,
`test/<issue-number>-<slug>`.

Before creating a worktree:
- Validate Git status.
- Validate the base branch (`main`).
- Check that the branch does not already exist.
- Check that the issue exists.
- Read the issue acceptance criteria.

Never implement features directly on `main`. Never share one worktree between
unrelated tasks.

### 3. Implementation

Follow `AGENTS.md` and the canonical specification
(`docs/specification/MVP-v1.0.0.md`). TDD is mandatory: RED → GREEN →
REFACTOR → VERIFY.

Commit units are reviewable slices (~400 authored changed lines) on the feature
branch, using Conventional Commits:

```text
feat(domain): define device identity model
fix(backup): reject incomplete backup manifests
test(firmware): cover checksum mismatch handling
docs(architecture): document adapter boundaries
refactor(application): isolate operation coordinator
build(packaging): add deb control metadata
ci: add Rust quality gates
```

Reference the associated issue. No meaningless commits.

### 4. Tests

Run before opening a PR:

```bash
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo test --workspace
```

### 5. Pull Request

Open a PR for every implementation task. The PR must include:

- Associated issue reference.
- Objective.
- Implementation summary.
- Architectural decisions.
- Dependency changes.
- Security implications.
- Tests added.
- Actual test results.
- Documentation changes.
- Changelog impact.
- Remaining limitations.
- Acceptance criteria checklist.

Use the PR template at `.github/PULL_REQUEST_TEMPLATE.md`.

PRs must be reviewable independently and must not combine unrelated tasks.

### 6. Review and merge

A PR may be merged only when:

- All mandatory CI checks pass.
- Review requirements are satisfied.
- No unresolved blocking security findings exist.
- The issue acceptance criteria are fulfilled.
- Documentation is consistent.
- Changelog changes are correct.

Do not merge your own PR without the required approval. Do not bypass branch
protections or CI. The selected merge strategy is squash merge (fits the
commit and release conventions).

## CodeGraph

CodeGraph is initialized at `.codegraph/` (not committed). Before searching
symbols, verify index freshness. Documentation of init/update commands lives
here; see `docs/development/WORKFLOW.md`.
