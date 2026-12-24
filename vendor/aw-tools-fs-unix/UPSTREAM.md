# Upstream provenance and compatibility patch

This directory contains the six tracked files of upstream
[aw-tools-fs-unix 0.15.0](https://github.com/abird-ai/aw/tree/20a63a4d4547cc20b2a154787823125b82f5e385/crates/aw-tools-fs-unix)
from commit `20a63a4d4547cc20b2a154787823125b82f5e385`, plus its
unchanged upstream MIT LICENSE. The repository remains pinned to this
AW revision; there is no new registry or Git provider.

The only source edits convert three already-masked `u32` permission modes to
`libc::mode_t` before `fchmod`: preserve metadata (07777), narrow the
in-flight stage (0600), and publish copied files (0777). Each masked value
fits both Linux's u32 and Darwin's u16. No file-type bits, privileged bit
guard, owner/ACL checks, or write/publish order change.

The standalone manifest resolves its former sibling dependency at the same
exact AW Git revision and expands the upstream workspace's development-only
serde_json version. The application lockfile selects this path replacement;
all other AW crates retain the original revision. Remove the local override
only after a reviewed upstream revision includes the equivalent fix and
native permission tests pass.
