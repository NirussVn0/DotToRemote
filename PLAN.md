# DotToRemote · PLAN

Status: M0 documents, first offline CLI increment, and preliminary baseline verified. The release gate is still open. See docs/baseline.md for test counts, two inherited unit failures, and measured debug-build results.

## Baseline
- Input: extracted Dotlink 0.14.3 tree in the requested directory. Preserve existing CLI, MIT attribution, and pinned AW dependencies until a verified comparison warrants a change.
- This working directory has no Git metadata. Record the exact upstream release/commit and the input tree hash before changing source. Use a separate development branch/worktree on an authorized checkout, not a rewrite of the supplied snapshot.
- Source pins Rust 1.98.1. The preliminary debug measurements and test results are in docs/baseline.md. For the release gate, rerun in a writable test workspace: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --locked`, and `cargo test --locked`; report toolchain and failing commands, not assumed results.
- Owners: architecture, authorization, and QA were reviewed independently; the CLI diagnostics patch was reviewed separately. Next open owner: runtime investigation of the two inherited failures, before any multi-principal writes.
- License change: owner: project maintainer; task: use Apache-2.0 for the project while retaining the inherited MIT notice. Acceptance: license text, package metadata, and README agree; blocker: rights to any third-party contributions have not been independently verified. Next: maintainers verify contribution provenance before distribution.
- Benchmark the original and candidate on the same host/build profile: 10 cold starts; 60 seconds idle CPU/RSS after warmup; 200 read-only stdio calls at concurrency 1 and 4 (p50/p95); binary size. Keep tunnel RTT a separate measurement; no live tunnel needed for local baseline. Record median and ranges, hardware, commit, and profile.

## Main tasks

### M0 · document and freeze behavior
- Architecture agent: map existing CLI/profile/OAuth, transport, authorization, task and filesystem boundaries in docs/architecture.md.
- QA agent: establish baseline and check existing stdio, HTTP, OAuth, task restart and platform tests. No test uses real account secrets.
- Delivery: README, CONTRIBUTING, AGENTS, PLAN, CHANGELOG and SECURITY plus CLI and integrations references. Mark every adapter as verified, planned, or unsupported. Describe upstream attribution.

### M1 · safe multi-agent MVP (Linux, headless)
- Security agent: define a server-verified connector principal; never trust a Dot display name. Document separate credentials or tunnels and per-project access.
- Runtime agent: keep authentication, policy, and transport separate. Prefer a narrow capability registry and independently authorized read-only project and task inspection before any write or task start. Keep current Dotlink tool and CLI compatibility.
- Acceptance: two fixture principals read independently; a principal cannot enumerate another project's files or tasks; revoked test access cannot invoke further protected operations; a restart cannot expose ownership. Keep the service private and test against synthetic fixture projects.
- Do not expand privileges, expose arbitrary shell by default, change live connectors, or deploy during this milestone.

### M2 · scoped mutations and adapters
- Implement optimistic revision checks and scoped write coordination after M1 passes. Distinguish project lease from task owner. No side effect on denied or stale requests.
- Prioritize one read-only Codex App Server adapter against the actual installed protocol before adding OMP/ACP, Orca, Git, systemd or Harmer. Document supported commands and capability gaps. Keep GUI optional and gated by separate local consent.
- Only after core integration tests: task start/resume/cancel with persistent ownership, bounded output and explicit enablement; then manifest validation, optional TUI, and agent SKILL.md.

## Release gate
- Independent reviewer reruns permissions, concurrency, conflict, cancellation, retry/restart and compatibility checks against existing behavior.
- Publish measured baseline and comparison, known gaps and rollback. No production migration or protocol rename until compatibility is demonstrated.

