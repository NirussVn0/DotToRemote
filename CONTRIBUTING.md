# Contributing

Work from an authorized Git checkout with an identified upstream baseline; keep the extracted source snapshot intact unless the owner explicitly requests edits there. Separate docs, tests and runtime changes. Keep existing tool names, public CLI output and configuration compatible unless a migration and rollback are reviewed.

1. Use the Rust version pinned by `rust-toolchain.toml` and Cargo.lock. Obtain pinned dependencies in approved locations; do not substitute dependency revisions merely to pass a build.
2. Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --locked`, and `cargo test --locked`. Prefer temporary fixtures and loopback/stdio for integration tests.
3. Test behavior through the caller's actual interface. Write positive and negative assertions; distinguish a test not run from a test passed.
4. For performance changes, collect same-host paired runs and record compiler, build profile, dataset, p50/p95, RSS, and deviations.
5. A review should include intent, changed trust boundaries, test output, regression risks, rollback, and a short changelog entry. Do not run real tunnels, credentials or services for unit tests.

Changes to access windows or local audit need synthetic MCP fixtures and proof that payloads do not enter the local snapshot.
