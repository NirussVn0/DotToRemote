# CLI reference

The current executable is `dotrm` (Cargo.toml). This reference comes from the Clap declarations in src/main.rs. The compiled executable's `--help` is the complete, version-specific reference after the baseline builds.

| Area | Existing surface |
| --- | --- |
| Offline build report | `dotrm doctor`, `dotrm doctor --json`; no profile or connectivity check |
| Help and profile selection | `dotrm --help`, `dotrm -p NAME --help` |
| Setup | `dotrm --setup` (interactive) |
| Profile inspection | `dotrm profile list`, `dotrm profile show NAME` |
| Profile administration | `dotrm profile --help`; create, edit, delete, allow/remove-allow, deny/remove-deny, enable/disable |
| OAuth inspection | `dotrm oauth status`, `dotrm oauth clients`; select the profile with its documented `-p` option |
| OAuth administration | `dotrm oauth --help`; revoke, revoke-all, trust-aw-bridge, untrust-aw-bridge |
| Transport switches | see `dotrm --help`; stdio and HTTP have paired enable/disable flags, and `--no-tunnel` keeps this run from opening the OpenAI Tunnel |

This is not authorization to start a listener or change a profile. Prefer stdio fixtures for baseline verification. Explicitly test denial outside fixture roots; --no-default-allow disables the implicit launch-directory grant, not existing explicit rules or unrelated permissions. The proposed JSON `status/doctor/device/agent/project/task/plugin` command tree and optional TUI are planned, not verified existing features.

The public command is now `dotrm`. Existing `DOTLINK_*` variables and state paths are compatibility identifiers, not commands.
