# Integrations

| Adapter | Status in this source audit | Validation needed |
| --- | --- | --- |
| Dotlink stdio | Existing code; ten fixture integration tests passed on CachyOS | Retest strict two-project isolation; single-profile tests are not per-Dot verification |
| Streamable HTTP / OpenAI Tunnel | Existing adapters; no live account or tunnel test | Compatibility on authorized, isolated settings; do not assume a per-Dot identity |
| Codex App Server | Proposed first adapter | Check installed protocol/version and read-only task discovery. Do not assume task-start or resume contracts |
| OMP / ACP and Orca | Planned | Consult version-specific public interfaces; distinguish local CLI from a remotely reachable API |
| Git, terminal, systemd, development servers | Existing runtime tooling must be audited before reuse; dedicated adapters not verified | Structured read-only discovery first; explicit policy for mutations or long-running tasks |
| AI-Memory Harmer | Optional, planned | Project-scoped references only; no synchronization or access to private agent context by default |
| Local declarative plugins | Local JSON registry. Explicitly scoped MCP read, no new runtime tool | Use the [local setup](../README.md#install-a-declarative-plugin); executable plugins, CUA and browser adapters are not implemented |

For authorized stdio discovery, initialize the MCP session, call `tools/list`, and use only tool names and schemas actually returned for that profile. Do not infer deployment or support from a README or a tool showing up in discovery. Record the installed version, fixture, exact entry point and verified behavior.

## Local agent-to-MCP simulation

DotToRemote already speaks MCP over stdio. An agent-side harness launches
`dotrm --stdio --no-tunnel --no-http --deny-shell --deny-network` as a child
process and exchanges newline-delimited JSON-RPC on stdin/stdout. For a
read-only test, start it in a temporary workdir with a clean environment,
temporary HOME/XDG directories, and `DOTLINK_CONFIG_FILE` pointing to a
dedicated fixture profile. The [read-only example](../examples/mcp/readonly-profile.json)
grants only the working directory’s `./fixture` subdirectory. Create it
inside the temporary workdir and put only synthetic files there. Set
`default_allow: false` and grant only
`allow_read` to the fixture directory; leave write, shell, network, HTTP,
OpenAI and ngrok disabled. Do not use a real account, profile, or project path.

Initialize the connection; send `notifications/initialized`; call
`tools/list`; then use the returned name and schema to read a synthetic
marker. Match the response by JSON-RPC ID. An ungranted sibling must return
an error without returning its marker. A profile with
`permissions.deny_data: true` refuses startup before any MCP frame.

A JSON-RPC response or request-scoped progress notification is not an
independent server-to-Dot message. For a future live integration, verify
the actual account's tool/connector permissions. The separate [OpenAI MCP
Events mechanism](https://developers.openai.com/plugins/build/mcp-events)
uses an explicit subscription on eligible surfaces. A webhook acceptance
does not prove the Dot acted. This simulation does not register an event,
open a listener or tunnel, or prove that a live ChatGPT Dot can connect.
