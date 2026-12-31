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

## Project-scoped exchange

The optional POSIX Python 3.10+ client uses the existing stdio MCP transport, not
a new service or ChatGPT connector. Create an owner-controlled registry
outside every shared workspace (0700 parent, 0600 file). Register a separate authorized host profile
and non-overlapping local workspace per alias. Registry argv is trusted
configuration: never import it from a peer, agent, or project file.

~~~json
{
  "demo": {
    "argv": ["/usr/bin/ssh", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "verified-host", "dotrm --profile demo --stdio --no-http --no-tunnel --deny-shell --deny-network"],
    "workspace": "/absolute/local/demo"
  }
}
~~~

Verify the SSH host key and establish authentication separately. Set the
server working directory to the intended project, choose
default_allow=false, grant only its root and disable shell/network tools.
The client chooses an alias, not authority or a live Dot identity. For a
local fixture the argv can launch a trusted wrapper with scoped settings.

~~~sh
export DOTRM_PROJECT_REGISTRY=/private/config/projects.json
python3 scripts/project_exchange.py list
python3 scripts/project_exchange.py pull demo src/input.bin input.bin
# Run an independently selected local test/browser check.
python3 scripts/project_exchange.py push demo reports/result.bin result.bin
~~~

Use an owner-controlled 0700 local directory. The client pins its directory
handle across the exchange and uses a minimal child environment. Configure
SSH identity/agent explicitly in the trusted launcher if required. Do not
expose registry or launcher environment selection as an agent tool argument.
Native Windows client is not supported; existing server behavior is unchanged.
The local name is a sole filename and pull creates it without overwrite.
Remote paths are relative, without hidden or parent-traversal components.
The descriptor-scoped server policy remains authoritative, including its
existing treatment of in-scope read aliases. A request is bounded to one
file and 64 KiB raw or the smaller peer response ceiling; partial pulls are
refused. Receipts contain size and SHA-256; push hashes submitted bytes,
not a separate remote readback. Pull hashes received bytes. Push requires an advertised
bwrite.create_only operation and never overwrites a preexisting file, even
if the bytes match. `create_only` is an optional Dotlink host projection
extension of AW's canonical `bwrite` schema; omit it or pass boolean false
to keep the existing replacement behavior, and nonboolean values are
rejected before mutation. All other schema fields, metadata and authority
checks remain unchanged. If a reply is lost, inspect the destination before
retrying; the client never retries writes automatically. No credentials,
automatic execution of downloaded content, or browser automation is included.

## Optional local access window

Set `DOTRM_ACCESS_POLICY` to the canonical absolute path
`$XDG_STATE_HOME/abird/dotlink/access-policy-v1/policy.json` (the default
state root is `~/.local/state`). Create its owner-only directory with mode
0700. The MCP runtime blocks access to the policy directory even if the
profile allows a containing root, and refuses shell-enabled profiles
with a configured window. Do not expose private state via other services. This
policy is supported on Unix only: a configured policy fails closed on
Windows until native ACL verification is available. Without
that variable, existing behavior is unchanged. A configured missing,
malformed or unreadable policy denies incoming MCP tool calls, native
task result reads, updates and cancellation before dispatch. A queued
ordinary tool call is checked again when it reaches dispatch. Already
admitted operations can finish; this is not a listener shutdown or a
credential revocation. Host-local runtime controls are unchanged.

```json
{"version":1,"paused":false,"windows":[{"weekday":1,"start":540,"end":1020}]}
```

Monday is 1, Sunday is 7. Minutes are UTC from midnight, start inclusive
and end exclusive. Overnight windows wrap to the next weekday.
`paused:true` overrides the windows. Preview and print canonical
portable JSON with `dotrm access-preview /absolute/policy.json`. With the same environment, use
`dotrm access-export > backup.json` to save portable settings and
`dotrm access-apply /absolute/reviewed.json` to explicitly apply a
validated replacement atomically in the protected directory. To roll
back, apply the saved backup. Run these commands directly as the local
owner. No transport credentials, keys,
identity, paths or grants can be imported through this schema.

For pairing use the existing OAuth flow over TLS or explicitly approved
SSH stdio with a verified host key. Use `dotrm oauth` to inspect and
revoke approved clients. Do not expose a public listener or include
secrets in portable settings.
