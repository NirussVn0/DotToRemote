use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::{Value, json};

const NAME: &str = "paused-fixture";
const TUNNEL_ID: &str = "tunnel_0123456789abcdef0123456789abcdef";
const REVISION: &str = "0123456789abcdef0123456789abcdef";
const PAUSED: &str = "data access is disabled for the selected profile (permissions.deny_data)";

fn profile(root: &Path, deny_data: Option<Value>) -> PathBuf {
    let dir = root.join("config/abird/dotlink");
    fs::create_dir_all(&dir).unwrap();
    let mut value = json!({
        "version": 12,
        "transports": {"openai": true, "http": false, "stdio": false},
        "tunnel_id": TUNNEL_ID,
        "runtime_key_revision": REVISION,
        "permissions": {"default_allow": true, "allow_shell": true, "allow_network": true},
    });
    if let Some(deny_data) = deny_data {
        value["permissions"]["deny_data"] = deny_data;
    }
    let path = dir.join(format!("config.{NAME}.jsonc"));
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    path
}

fn dotrm(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dotrm"));
    command
        .env_clear()
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .current_dir(root);
    #[cfg(windows)]
    if let Some(windows) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", windows);
    }
    command
}

fn assert_paused(output: &Output, root: &Path) {
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(PAUSED), "{stderr}");
    assert!(!stderr.contains(TUNNEL_ID), "{stderr}");
    assert!(!stderr.contains(REVISION), "{stderr}");
    assert!(!root.join("state").exists());
}

#[test]
fn paused_runtime_rejects_allow_flags_before_reading_its_missing_key() {
    let root = tempfile::tempdir().unwrap();
    let path = profile(root.path(), Some(json!(true)));
    let before = fs::read(&path).unwrap();
    let output = dotrm(root.path())
        .args([
            "-p",
            NAME,
            "--stdio",
            "--allow-rw",
            "--allow-shell",
            "--allow-network",
        ])
        .output()
        .unwrap();
    assert_paused(&output, root.path());
    assert_eq!(output.status.code(), Some(78));
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn paused_http_start_stops_before_malformed_key_and_environment_overrides() {
    let root = tempfile::tempdir().unwrap();
    profile(root.path(), Some(json!(true)));
    let malformed = root.path().join("synthetic-credential-file");
    fs::write(&malformed, [0xff, 0xfe]).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&malformed, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let output = dotrm(root.path())
        .args(["-p", NAME, "--http", "--http-bind", "127.0.0.1:0"])
        .env("DOTLINK_API_KEY_FILE", &malformed)
        .env("DOTLINK_ALLOW_NETWORK", "invalid-boolean-fixture")
        .output()
        .unwrap();
    assert_paused(&output, root.path());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("synthetic-credential-file"), "{stderr}");
    assert!(!stderr.contains("invalid-boolean-fixture"), "{stderr}");
    assert_eq!(fs::read(malformed).unwrap(), [0xff, 0xfe]);
}

#[test]
fn paused_profile_hides_tools_but_keeps_local_tunnel_id_inspection() {
    let root = tempfile::tempdir().unwrap();
    profile(root.path(), Some(json!(true)));
    let tools = dotrm(root.path())
        .args(["-p", NAME, "--list-tools", "--allow-rw"])
        .env("DOTLINK_ALLOW_SHELL", "invalid-boolean-fixture")
        .output()
        .unwrap();
    assert_paused(&tools, root.path());

    let id = dotrm(root.path())
        .args(["-p", NAME, "--print-id"])
        .output()
        .unwrap();
    assert!(id.status.success(), "{id:?}");
    assert_eq!(String::from_utf8(id.stdout).unwrap().trim(), TUNNEL_ID);
    assert!(!root.path().join("state").exists());
}

#[test]
fn paused_explicit_config_refuses_runtime_and_tool_inspection() {
    let root = tempfile::tempdir().unwrap();
    let path = profile(root.path(), Some(json!(true)));
    let before = fs::read(&path).unwrap();
    for mode in ["--stdio", "--list-tools"] {
        let output = dotrm(root.path())
            .args([mode, "--allow-rw", "--allow-shell"])
            .env("DOTLINK_CONFIG_FILE", &path)
            .env("DOTLINK_ALLOW_NETWORK", "invalid-boolean-fixture")
            .output()
            .unwrap();
        assert_paused(&output, root.path());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("invalid-boolean-fixture"));
    }
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn missing_or_false_data_gate_preserves_normal_preflight() {
    for enabled in [None, Some(json!(false))] {
        let root = tempfile::tempdir().unwrap();
        profile(root.path(), enabled);
        let output = dotrm(root.path())
            .args(["-p", NAME, "--stdio"])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("selected runtime key is missing"),
            "{stderr}"
        );
        assert!(!stderr.contains(PAUSED), "{stderr}");
        let tools = dotrm(root.path())
            .args(["-p", NAME, "--list-tools", "--deny-shell", "--deny-network"])
            .output()
            .unwrap();
        assert!(tools.status.success(), "{tools:?}");
        assert!(!tools.stdout.is_empty());
        assert!(!root.path().join("state").exists());
    }
}

#[test]
fn malformed_data_gate_is_not_treated_as_an_open_gate() {
    for value in [json!("false"), Value::Null] {
        let root = tempfile::tempdir().unwrap();
        profile(root.path(), Some(value));
        let output = dotrm(root.path())
            .args(["-p", NAME, "--stdio"])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("expected a boolean"), "{stderr}");
        assert!(
            !stderr.contains("selected runtime key is missing"),
            "{stderr}"
        );
        assert!(!root.path().join("state").exists());
    }
}

#[test]
fn existing_local_profile_edit_preserves_the_data_gate_and_key_selector() {
    for paused in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let path = profile(root.path(), Some(json!(paused)));
        let changed = dotrm(root.path())
            .args(["profile", "disable", NAME, "network", "--json"])
            .output()
            .unwrap();
        assert!(changed.status.success(), "{changed:?}");
        let report: Value = serde_json::from_slice(&changed.stdout).unwrap();
        assert_eq!(report["setting"], "network");
        let text = fs::read_to_string(path).unwrap();
        let body = text
            .lines()
            .skip_while(|line| line.starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let persisted: Value = serde_json::from_str(&body).unwrap();
        let gate = persisted["permissions"].get("deny_data");
        if paused {
            assert_eq!(gate, Some(&Value::Bool(true)));
        } else {
            assert!(
                gate.is_none(),
                "unpaused config should omit the opt-in field"
            );
        }
        assert_eq!(persisted["permissions"]["allow_network"], false);
        assert_eq!(persisted["runtime_key_revision"], REVISION);
        assert!(!root.path().join("state").exists());
    }
}
