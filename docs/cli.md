# CLI reference

The current executable is `dotrm` (Cargo.toml). This reference comes from the Clap declarations in src/main.rs. The compiled executable's `--help` is the complete, version-specific reference after the baseline builds.

| Area | Existing surface |
| --- | --- |
| Offline build report | `dotrm doctor`, `dotrm doctor --json`; no profile or connectivity check |
| Offline terminal dashboard | `dotrm tui`, or `dotrm tui --no-color`. Opens no runtime or profile. |
| Help and profile selection | `dotrm --help`, `dotrm -p NAME --help` |
| Setup | `dotrm --setup` (interactive) |
| Profile inspection | `dotrm profile list`, `dotrm profile show NAME` |
| Profile administration | `dotrm profile --help`; create, edit, delete, allow/remove-allow, deny/remove-deny, enable/disable |
| Local declarative plugins | `dotrm plugin --registry DIR install MANIFEST\|list\|show ID\|remove ID`; see [setup](../README.md#install-a-declarative-plugin) |
| OAuth inspection | `dotrm oauth status`, `dotrm oauth clients`; select the profile with its documented `-p` option |
| OAuth administration | `dotrm oauth --help`; revoke, revoke-all, trust-aw-bridge, untrust-aw-bridge |
| Transport switches | see `dotrm --help`; stdio and HTTP have paired enable/disable flags, and `--no-tunnel` keeps this run from opening the OpenAI Tunnel |

This is not authorization to start a listener or change a profile. Prefer stdio fixtures for baseline verification. Explicitly test denial outside fixture roots; --no-default-allow disables the implicit launch-directory grant, not existing explicit rules or unrelated permissions. The broader application-harness command tree and executable plugins are planned. The offline `doctor` and declarative `plugin` commands above are implemented.

The public command is now `dotrm`. Existing `DOTLINK_*` variables and state paths are compatibility identifiers, not commands.

### Saved profile feedback

`dotrm profile disable NAME SETTING --json` emits one schema-versioned JSON object after saving the existing disable operation. The setting name is canonical, even if the caller used a CLI alias.

```json
{"schema_version":1,"scope":"profile_config","setting":"network","persisted_enabled":false,"runtime_applied":false,"next_step":"restart_with_same_profile_and_check_effective_policy"}
```

This receipt does not report a running process's policy and does not revoke any live access. Restart an existing process with the same profile and check its effective policy, since environment and CLI options can override profile defaults. Without `--json`, the existing confirmation text is unchanged. A failed save does not emit a success receipt.

### Pausing serving for one profile

To pause serving with a profile, set `"deny_data": true` inside that profile's existing `"permissions"` object. The default remains unchanged: omitting the field, or setting it to `false`, does not pause the profile.

While paused, that profile cannot start a serving runtime or advertise tools via `--list-tools`. The gate runs before runtime credential selection and cannot be overridden by allow flags or environment permissions. Local profile management, `--setup`, and `--print-id` retain their existing behavior; they do not themselves serve requests.

This is a saved, per-profile startup gate, not live revocation. Stop existing processes using the profile to end their current access; other profiles and the rest of the host are unaffected. To resume, the local owner can remove the field or set it to `false`, review the remaining permissions, and start the same profile again.

Older strict-schema binaries do not recognize `deny_data` and reject the profile even when the value is explicitly `false`. If an unpaused profile must work with such a binary, remove the key rather than setting it to `false`. Use a version supporting the gate to enforce a saved pause.

### Terminal dashboard

The dashboard shows build and platform information, not live connectivity or job status. In a wide terminal its cards sit side by side; in a smaller window they stack. Navigate between Overview, Doctor, and Help by clicking a tab, pressing 1/2/3, using Tab/Shift+Tab, or pressing Left/Right. Scroll the current panel with the wheel, Up/Down or Page Up/Page Down. Press Q, Esc, or Ctrl+C to exit.

The orange accent is optional; the active tab also has a text marker. Mouse actions require a terminal that reports mouse events. Keyboard controls work without the mouse. The dashboard does not connect to a tunnel, load a profile, or change configuration. Use `dotrm doctor --json` for scripts. Normal exit restores the terminal; forced process termination is not covered.

The success receipt is not a complete profile diff: existing disable rules can
also clear dependent settings. If output delivery fails after a write, inspect
the saved profile instead of assuming the command made no change.
