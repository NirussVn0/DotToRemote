# Upstream provenance and compatibility patch

This directory contains the six tracked files of upstream
[aw-tools-fs-win 0.15.0](https://github.com/abird-ai/aw/tree/20a63a4d4547cc20b2a154787823125b82f5e385/crates/aw-tools-fs-win)
from commit `20a63a4d4547cc20b2a154787823125b82f5e385`, plus the original MIT
LICENSE. The sibling `aw-tools` dependency resolves to the same exact Git
revision; no newer upstream dependency is selected.

The original canonical-path conversion treated Windows' `\\?\C:\...`
verbatim drive spelling as generic UNC before handling the drive prefix. This
made absolute DOS model names disagree with the prepared capability namespace
and made a canonical drive root invalid. Handle recognized extended UNC and
drive spellings first, reject unknown verbatim/device forms, and allow the one
optional final separator on an UNC share root before normal path validation.
Do not loosen exact grant matching, exclusion matching, or pinned handle
checks. The existing path validator still rejects path traversal and repeated
separators. Pure conversion tests cover the original drive and new UNC/device
cases; application integration tests use a temporary, explicitly scoped
Windows root to exercise absolute read, write and denial.

Remove the local override only after a reviewed upstream commit includes the
equivalent fix and native permission tests pass.
