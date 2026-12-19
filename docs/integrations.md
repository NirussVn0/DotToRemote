# Integrations

| Adapter | Status in this source audit | Validation needed |
| --- | --- | --- |
| Dotlink stdio | Existing code; ten fixture integration tests passed on CachyOS | Retest strict two-project isolation; single-profile tests are not per-Dot verification |
| Streamable HTTP / OpenAI Tunnel | Existing adapters; no live account or tunnel test | Compatibility on authorized, isolated settings; do not assume a per-Dot identity |
| Codex App Server | Proposed first adapter | Check installed protocol/version and read-only task discovery. Do not assume task-start or resume contracts |
| OMP / ACP and Orca | Planned | Consult version-specific public interfaces; distinguish local CLI from a remotely reachable API |
| Git, terminal, systemd, development servers | Existing runtime tooling must be audited before reuse; dedicated adapters not verified | Structured read-only discovery first; explicit policy for mutations or long-running tasks |
| AI-Memory Harmer | Optional, planned | Project-scoped references only; no synchronization or access to private agent context by default |
| GUI and plugins | Optional, planned | OS-level local consent and separate capability review; no bypass of host policy |

For authorized stdio discovery, initialize the MCP session, call `tools/list`, and use only tool names and schemas actually returned for that profile. Do not infer deployment or support from a README or a tool showing up in discovery. Record the installed version, fixture, exact entry point and verified behavior.
