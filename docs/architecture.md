# Architecture

## Implemented in the inspected snapshot

`src/main.rs` selects one effective profile and starts the existing transport/runtime. `src/transports/` separates stdio, HTTP and the OpenAI adapter. `src/mcp.rs` owns the canonical tool inventory and profile-scoped authorization through LocalMachine and AccessPolicy. Filesystem enforcement and durable private state belong to the existing primitives, not to an adapter. Jobs are currently tied to the runtime/session rather than a generic cross-Dot principal namespace.

`src/requester.rs` provides admission accounting, not authenticated user identity. HTTP Remote Start authorization in `src/remote_start.rs` is a specialized lease and does not imply verified identity for other tool calls or the OpenAI Tunnel. The existing OpenAI adapter serves one effective LocalMachine. The inherited default_allow setting can grant launch-directory reads; it is separate from explicit project grants. The snapshot's private artifact mutation registry is not a cross-project write lease.

## Extension sequence

1. Preserve the existing execution data plane. Keep ingress identity, project authorization, and tool adapters distinct.
2. Only bind principals from a trusted credential or a separately authenticated connector boundary. Represent decisions internally as principal + project + action + policy revision. Default to deny on missing provenance.
3. Start with a read-only capability directory. Authorize every lookup, including jobs and their results. Never add new transport reachability just to achieve concurrent reads.
4. Introduce durable task ownership, scoped revision checks and write coordination only after isolation tests. Use independent reads, per-project coordination for conflicting writes, and bounded error/output handling.
5. Put CLI/TUI and plugin manifests above that same policy. Neither interfaces nor plugin declarations constitute security checks.

## Optional local operator controls

The access window checks MCP admission independently of authentication,
project scope and tool policy. Read-only local dashboard snapshots cannot
authorize operations. See [Dashboard design](DesignTUI.md) and
[Integration setup](integrations.md).
