# Security model

DotToRemote is intended for machines and projects explicitly authorized by their owners. Authentication, when present, establishes who is connecting. Authorization decides which action that caller may take. Stdio inherits the trust boundary of its launching process; HTTP OAuth is optional. No transport choice alone proves a Dot identity.

## Current scope

Dotlink derives tool exposure and filesystem scope from one selected runtime profile. A shared tunnel or runtime is not proof of independent Dot identities. An OAuth client credential and its revocation are not in themselves per-project authorization. Task IDs are not ownership proof. Until isolation is verified, use separately authorized connector/profile boundaries, non-overlapping roots, and only the minimum capabilities. No public ingress, shell, root, or GUI permission should be granted by default. The inherited default_allow policy can grant read access to the launch directory. Use synthetic fixtures or explicitly scoped roots; disabling the implicit grant does not remove other policy rules.

## Release gate for new capabilities

- Test two separately authenticated owners/agents and two projects, including attempted cross-project enumeration, reads, writes and use of task metadata or results.
- Verify denying unidentified principals and requests outside scope. Use the same policy checks for results, cancellation, reconnect and recovery.
- Verify credential revocation and project-grant revocation separately, including queued operations and calls after restart. No new side effects after denial.
- Confirm no secrets in logs, diagnostics, environment inheritance or archived artifacts. Keep output and task queues bounded.
- Changes to permissions must be reviewed independently. GUI and network access require separate consent and must remain optional.

Report suspected issues privately to the project maintainer through an authorized security contact. Do not publish tokens, private host information or real project data. An issue report should include the affected version, environment, scope and observed impact.
