# Measured Linux baseline

- Host: CachyOS, Intel Core i5-10400, 12 logical CPUs. Rust 1.98.1. Offline debug build with pinned dependencies previously downloaded in a temporary workspace.
- Original comparator: the supplied Dotlink 0.14.3 source snapshot before the doctor patch, not an independently reconstructed upstream Git ref. Source extraction had no Git history. All work used the same host, toolchain and synthetic stdio fixture.
- Run `python3 scripts/bench_stdio.py /absolute/path/to/dotrm --idle 10` for the short smoke comparison below. Use the default 60-second idle sample and release binaries for a release comparison.
- Startup: ten new processes, measured through MCP initialize response. Calls: 200 `tools/list` requests per case; concurrency 4 sends groups of four requests. RSS is measured after the serial call sample. CPU tick resolution and a single short sample limit precision.

| Debug metric | Snapshot | Doctor candidate |
| --- | ---: | ---: |
| Startup p50 / p95, ms | 5.63 / 6.04 | 8.45 / 10.67 |
| tools/list serial p50 / p95, ms | 5.31 / 6.38 | 5.61 / 8.48 |
| tools/list ×4 p50 / p95, ms | 14.36 / 27.92 | 12.53 / 18.57 |
| RSS, MiB | 33.3 | 33.0 |
| Binary size, MiB | 108.4 | 108.4 |
| Process idle CPU, 10-second sample | 0.0% | 0.0% |

These are smoke numbers, not an improvement claim. They do not cover tunnel RTT, tool execution latency, desktop integration, or low-memory production behavior.

## Tests and release blockers

- Original: formatting check, offline debug build and Clippy passed. Unit suite: 707 passed, 2 failed, 1 ignored.
- Doctor candidate: Clippy passed; the same 707 unit tests passed with the same 2 failures and 1 ignored. All seven integration binaries passed, 44 tests total, including the 2 new doctor tests.
- In both versions the failing tests are `jobs::tests::unproven_cancel_or_timeout_preserves_reason_as_fail_incomplete` and `mcp::tools::shell::tests::bubblewrap_materializes_sealed_shell_with_ro_bind_data`. No fixes or assumptions about causes here.
- Next: resolve or properly classify the inherited cancellation and Linux runner checks, repeat on a pinned upstream Git baseline and release build, then prove separate authenticated connectors and read-only project isolation. Nothing was deployed and no real tunnel was opened.
