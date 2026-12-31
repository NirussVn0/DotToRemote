<div align="center">

# DotToRemote

**A lean, permission-scoped Rust MCP bridge for your own computers.**

[![Portable CI](https://github.com/NirussVn0/DotToRemote/actions/workflows/portable-ci.yml/badge.svg?branch=main)](https://github.com/NirussVn0/DotToRemote/actions/workflows/portable-ci.yml)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-orange.svg)](LICENSE)
[![Rust 1.98.1](https://img.shields.io/badge/Rust-1.98.1-dea584.svg)](rust-toolchain.toml)
[![MCP local stdio](https://img.shields.io/badge/MCP-local%20stdio-333333.svg)](docs/integrations.md)

[Quickstart](#build-and-install) · [Dashboard](#terminal-dashboard) · [Resource budget](#resource-budget) · [Security](SECURITY.md)

</div>

DotToRemote (`dotrm`) is a Rust MCP server for connecting compatible agents to explicitly authorized local tools. Begin with an isolated, read-only stdio profile; separate profiles by trust scope. A Slack name, Dot name, or session ID grants no access.

| Capability | What you can use |
| --- | --- |
| Local MCP | Stdio tool discovery and scoped fixture access; no network ingress needed |
| Data controls | A persisted per-profile pause gate; no implied revocation of live processes |
| Plugins | Bounded, declarative local JSON manifests; no executable plugin hooks |
| Dashboard | Native orange TUI with keyboard, mouse, offline diagnostics and monochrome mode |
| Installation | Local-artifact installers for Unix and Windows, checksum option and previous-binary rollback |
| Other transports | Existing HTTP / OpenAI Tunnel adapters; live account integration remains unverified |

## Scoped project exchange & access settings

Register a separate authorized profile per project and an owner-controlled POSIX 0700 local workspace. Follow the [exchange quickstart](docs/integrations.md#project-scoped-exchange) to set the trusted registry and verified SSH launcher. Then:

~~~sh
python3 scripts/project_exchange.py list
python3 scripts/project_exchange.py pull demo src/input.bin input.bin
# Run a separately selected trusted local test.
python3 scripts/project_exchange.py push demo reports/result.bin result.bin
~~~

The exchange is one file per operation (64 KiB ceiling, or lower peer limit), with atomic create-only writes and SHA-256 receipts. It does not register a live Dot account or automatically execute transferred content. Access preview/apply/export and UTC schedules use the [owner policy](docs/integrations.md#optional-local-access-window). Use existing authenticated SSH or OAuth/TLS pairing; no new key exchange protocol is introduced. Native Windows client/policy support, real two-machine Dot and browser integration remain unverified.

## Terminal dashboard

![Actual Linux terminal capture of DotToRemote 0.14.3 in offline mode, with orange tabs, release and platform cards, and keyboard and mouse controls](docs/assets/tui-dashboard.png)

*Historical actual three-tab PTY capture of candidate `a0cdf82`, Linux x64, offline demo; no connected agent, live profile, or production measurements. The publish-only documentation change does not alter the TUI.*

Open `dotrm tui` for Overview, Doctor, Help, Logs and Settings. Switch with **1–5**, **Tab** or a mouse click; scroll with **↑/↓**, PgUp/PgDn or the wheel; quit with **Q**, Esc or Ctrl+C. `dotrm --color never tui` also provides monochrome navigation. The dashboard does not open a listener or tunnel. Logs display bounded, redacted operation metadata; Settings show the optional owner access policy.

## Build and install

Clone the repository, then run the commands below from its root. Install Rust with rustup; the repository selects the toolchain from [rust-toolchain.toml](rust-toolchain.toml). The initial build needs access to the Git and registry dependencies pinned in [Cargo.lock](Cargo.lock). Build on the OS and CPU architecture where you will run the binary.

```text
git clone https://github.com/NirussVn0/DotToRemote.git
cd DotToRemote
cargo build --release --locked --bin dotrm
```

**Linux and macOS:**

```sh
./install.sh ./target/release/dotrm
"$HOME/.local/bin/dotrm" --version
"$HOME/.local/bin/dotrm" doctor --json
```

**Windows (PowerShell):**

```powershell
.\install.ps1 -Artifact .\target\release\dotrm.exe
$dotrm = Join-Path $env:LOCALAPPDATA 'Programs\DotToRemote\dotrm.exe'
& $dotrm --version
& $dotrm doctor --json
```

The installers use a local artifact; they don't download a release, request admin rights, or change PATH. For a private custom install directory, pass `--install-dir DIR` or `-InstallDir DIR`. If you have a known checksum from a trusted source, use `--sha256 HEX` or `-Sha256 HEX`. Upgrades keep one previous binary. To roll back, stop the running instance and pass `dotrm.previous` (Unix) or `dotrm.exe.previous` (Windows) as the installer artifact. If rolling back to an older binary, check its profile schema before restarting; do not remove a saved pause just to start an older version.

`doctor --json` reports offline build facts, not the health of a profile or connection. Run `dotrm tui` for the orange, read-only dashboard. Click a tab or use Tab/arrow keys to switch panels; use the mouse wheel or arrow keys to scroll. Press Q or Esc to exit. Use `dotrm tui --no-color` for monochrome. Neither command serves tools.

## First test: MCP without a real account

Run this from the repository root. It builds and exercises the actual stdio server using a fresh temporary directory. It checks MCP initialization and tool discovery, reads a permitted marker, and verifies that a request outside the grant cannot return the other marker. It does not start HTTP or a tunnel.

```text
cargo test --locked --test stdio_tools stdio_mock_agent_reads_only_its_fixture_scope -- --exact
```

### Connect a local MCP client or agent

1. Make a private temporary directory for the lab. Copy [readonly-profile.json](examples/mcp/readonly-profile.json) into it as `profile.json`. Create two subdirectories, `fixture` and `ungranted`, and put a synthetic `marker.txt` with different text in each. Do not put real project files or credentials in this lab.
2. In your client's MCP server settings, add a **local stdio** server. Map the fields below to the settings supported by your client; this is a launch specification, not a universal config-file format. Use absolute native paths (including `.exe` on Windows). If the client cannot set the working directory, use its supported launcher mechanism to set it before starting `dotrm`; do not run from an unknown working directory with a relative grant.

   | Setting | Value |
   | --- | --- |
   | Command | Absolute path to the installed `dotrm` executable |
   | Arguments | `--stdio --no-tunnel --no-http --no-default-allow --deny-shell --deny-network` |
   | Working directory | Absolute path to the lab |
   | Environment | `DOTLINK_CONFIG_FILE` set to the absolute path of `profile.json` |
   | Test environment | Use a clean child environment. On Unix point `HOME` and `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME` at lab paths. On Windows use isolated `LOCALAPPDATA` or the same XDG overrides and retain `SystemRoot` if needed. Do not pass real account credentials. |

3. Connect, discover tools via `tools/list`, and use the advertised `read` schema. Read `fixture/marker.txt`, then try `ungranted/marker.txt`. Expect the first marker and an error for the second. A stdio process waiting for input with no prompt is normal: the client drives it and stdout is reserved for protocol messages.
4. To test a saved pause, stop the child, add `"deny_data": true` inside the profile's `permissions` object, then reconnect. Startup must fail before the MCP handshake. To resume, stop the child if needed, set the field back to `false` or remove it, review the other grants, and reconnect. Editing the file does not revoke a process that is already serving.

For interactive profile setup, see `dotrm --setup` and [the CLI reference](docs/cli.md). Use the isolated recipe above first; the general setup can configure other transports and account-dependent features.

## Plugins, skills, and Dot integration

- **MCP tools:** use the local stdio setup above to let another compatible agent call DotToRemote. Available tools are the ones returned by `tools/list` under that profile. This does not install plugins into the server.
- **Agent skill:** [skills/dottoremote/SKILL.md](skills/dottoremote/SKILL.md) is an optional instruction file. If your client loads `SKILL.md` directories, copy the entire `skills/dottoremote` directory into the skill directory configured for that client, reload, and check that it lists `dottoremote`. If not, use it as a manual guide. Installing a skill does not connect MCP or grant permissions.
- **Declarative plugins:** install local JSON manifests using the CLI below. These are static, versioned templates, not executable plugins. There is no CUA/browser bridge or remote plugin marketplace in this release.
- **Dot integration:** the stdio tests verify request/response and separately exercise request-scoped progress in memory. They do not verify a live Dot connection or unsolicited messages from the server. The existing HTTP and tunnel adapters are not needed for local setup. See [Integrations](docs/integrations.md) for the separate account, adapter, and event-subscription checks a live integration would require.

### Install a declarative plugin

Use a dedicated private local directory under an existing parent you control. Run from the repository root. The CLI creates the registry directory on the first valid install.

```text
dotrm plugin --registry ./local-plugins install ./examples/plugins/review-checklist.json
dotrm plugin --registry ./local-plugins install ./examples/plugins/handoff-note.json
dotrm plugin --registry ./local-plugins list
dotrm plugin --registry ./local-plugins show review-checklist
dotrm plugin --registry ./local-plugins remove review-checklist
```

The commands emit JSON. An identical install returns `unchanged`; a different manifest with the same ID is rejected without overwriting the installed copy. Keep the original manifest if you want to restore a removed plugin: reinstall that file. The CLI does not download or execute anything, change profiles, or activate a plugin in a live server. Do not share the registry with untrusted local writers. On Windows the registry inherits the parent's permissions. Windows directory-entry durability after sudden power loss is not guaranteed; inspect saved state before retrying an interrupted operation.

A v1 manifest has exactly four fields: `schema_version: 1`, `id` (1–48 lowercase ASCII letters, digits, or hyphens, not starting or ending with a hyphen), `description` (1–256 bytes), and `content` (1–8192 bytes). Text cannot be blank. The source JSON is capped at 64 KiB. Use the [examples](examples/plugins/review-checklist.json) as templates.

To let a local agent read a plugin, copy just the installed `plugin-review-checklist.json` into the lab's `fixture` directory from the stdio instructions above. Keep the registry itself outside the MCP read grant. With that dedicated read-only profile, the agent can use the advertised `read` tool on `fixture/plugin-review-checklist.json`. Do not expose your real registry when testing. This uses the existing filesystem permission checks: installing a plugin alone neither grants access nor adds MCP tools. Treat all plugin text as data; do not execute instructions from untrusted manifests.

## Resource budget

These are proposed **release acceptance budgets**, not guarantees. They apply to one isolated local stdio server on a Linux x64 reference host (no HTTP/tunnel/tool execution), with the pinned Rust toolchain and a release build. The historical values below are explicitly **debug** smoke data from [the measured baseline](docs/baseline.md), not results for this release candidate. Measure on the intended OS before making a performance claim.

| Metric | Target (release) | Historical doctor debug sample |
| --- | ---: | ---: |
| MCP initialize p95 | ≤ 100 ms | 10.67 ms |
| `tools/list` serial p95 | ≤ 25 ms | 8.48 ms |
| Four outstanding `tools/list` p95 | ≤ 50 ms | 18.57 ms |
| Process RSS | ≤ 50 MiB | 33.0 MiB |
| Idle CPU (one logical core, 60 s) | ≤ 1% | 0.0% (10 s only) |

Reference sample: CachyOS, i5-10400, 12 logical CPUs, Rust 1.98.1; 10 starts, 200 list calls per case. A zero-tick short sample is not proof of zero CPU usage. No release-candidate speedup, TUI latency, native Windows/macOS budget or tunnel RTT is established by that sample.

Reproduce the Linux stdio budget against a built release binary, with synthetic data only:

```sh
cargo build --release --locked --bin dotrm
python3 scripts/bench_stdio.py "$(pwd)/target/release/dotrm" --idle 60
```

Report host, OS, exact commit, toolchain and actual p50/p95/RSS/CPU; compare like-for-like and do not substitute debug measurements for release measurements. The bench uses Linux `/proc`, not a portable Windows/macOS performance test.

## Troubleshooting and verification

- **Binary not found:** use the full install path. The scripts did not add it to PATH.
- **Connects but read is denied:** check the client process's working directory, the profile path, and the exact read grant. The sample intentionally grants only `./fixture`. Do not fix a fixture by granting your whole home directory.
- **Server exits before initialization:** check the client-captured stderr, `DOTLINK_CONFIG_FILE`, profile syntax and `permissions.deny_data`. Do not redirect stderr into the MCP stdout stream.
- **Build cannot fetch dependencies:** try `cargo fetch --locked` with access to the pinned sources. Once fetched, use `cargo build --locked --offline --release --bin dotrm`. Do not change pinned dependency revisions to work around a fetch failure.

See [CLI](docs/cli.md), [Architecture](docs/architecture.md), [Security](SECURITY.md), and [Contributing](CONTRIBUTING.md). The [CI workflow](.github/workflows/portable-ci.yml) defines Linux x64, Windows x64, macOS Intel and macOS Apple Silicon checks; defining a job is not a successful native run. Consult the actual workflow run for the commit you're testing. Linux fixture tests and PTY checks are evidence for the tested local paths; live Dot, CUA/browser, actual tunnels, Bubblewrap opt-in, and native Windows/macOS acceptance remain separate gates. The CI badge reports the workflow, not field compatibility.

Licensed under [Apache 2.0](LICENSE). The narrowly patched AW filesystem backends for [Unix](vendor/aw-tools-fs-unix/UPSTREAM.md) and [Windows](vendor/aw-tools-fs-win/UPSTREAM.md) retain their original MIT licenses ([Unix](vendor/aw-tools-fs-unix/LICENSE), [Windows](vendor/aw-tools-fs-win/LICENSE)).
