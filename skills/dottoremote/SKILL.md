---
name: dottoremote
description: Use an already authorized DotToRemote or Dotlink connector to discover allowed capabilities and inspect project progress; do not create a tunnel or elevate permissions.
---

1. Use only the owner-approved connector for this machine. Do not treat a conversation nickname or bare project key as an authorization credential.
2. Initialize the MCP connection and use `tools/list` to read the effective schema. Example discovery request: `{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}`. Do not guess missing tools.
3. Resolve the intended project and verify that the connector is scoped to it. Start with read-only inspection and summarize the evidence, not unrelated files or raw secrets.
4. For a discovered task tool, validate what it actually does and which project owns the task. Do not assume task continuation, cancellation or persistent job recovery unless verified for that transport. Require separate approval for actions not already authorized.
5. Parallelize independent reads, but coordinate project writes and keep a revision check. On disconnect do not blindly retry a mutation; check resulting state before acting. On denial or revocation, stop and explain what remains.
6. Return what ran, what was verified, and where the project owner can see the result. Do not disclose private connector credentials.
