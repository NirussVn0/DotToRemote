# Dashboard design

`dotrm tui` remains local and read-only. Tabs 1–5 open Overview,
Doctor, Help, Logs and Settings. Tab, reverse Tab, arrows and mouse are
alternatives. Resize to expand the panels, scroll with arrows/Page keys,
and quit with q, Esc or Ctrl+C. Selection works without color and the TUI
restores the terminal without changing runtime state.

For live diagnostics, launch the authorized runtime with
`DOTRM_LOCAL_AUDIT=1`. Run the dashboard under the same account and XDG
state root, with `DOTRM_AUDIT_PID` set to the runtime PID. The worker
publishes the most recent 64 events in a private `audit-<PID>.json`
snapshot under the Dotlink state directory. Press p to pause/follow and f to filter failures. Only fixed outcome labels,
timestamps and a known-operation flag enter this file; arguments, paths,
payloads, responses and credentials do not. Queue overflow and write
failures can drop events. This is not a compliance log or a liveness
check. Review timestamps and remove old snapshots when no longer needed.

Use the same `DOTRM_ACCESS_POLICY` as the runtime to see UTC window status
in Settings. The dashboard never opens a connection, starts a service or
modifies credentials or project permissions.
