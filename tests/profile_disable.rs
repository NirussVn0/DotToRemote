use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use serde_json::{Value, json};

const PROFILE: &str = "offline-fixture";

fn write_profile(root: &Path) -> PathBuf {
    let config = root.join("config/abird/dotlink");
    fs::create_dir_all(&config).unwrap();
    let path = config.join(format!("config.{PROFILE}.jsonc"));
    fs::write(
        &path,
        serde_json::to_vec(&json!({
            "version": 12,
            "transports": {"openai": false, "http": false, "stdio": true},
            "permissions": {
                "allow_shell": true,
                "allow_network": true,
                "allow_read": [root.join("synthetic-allowed-path")],
                "default_allow": true,
            },
        }))
        .unwrap(),
    )
    .unwrap();
    path
}

fn disable(root: &Path, setting: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dotrm"));
    command
        .env_clear()
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .current_dir(root)
        .args(["profile", "disable", PROFILE, setting]);
    #[cfg(windows)]
    if let Some(windows) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", windows);
    }
    command
}

fn assert_success(output: &Output) {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

fn read_profile(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap();
    let json = text
        .lines()
        .skip_while(|line| line.starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::from_str(&json).unwrap()
}

#[test]
fn disable_json_reports_saved_state_without_starting_runtime() {
    let root = tempfile::tempdir().unwrap();
    let path = write_profile(root.path());
    let output = disable(root.path(), "network")
        .arg("--json")
        .output()
        .unwrap();
    assert_success(&output);
    assert!(output.stdout.len() <= 256);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({
            "schema_version": 1,
            "scope": "profile_config",
            "setting": "network",
            "persisted_enabled": false,
            "runtime_applied": false,
            "next_step": "restart_with_same_profile_and_check_effective_policy",
        })
    );
    let saved = read_profile(&path);
    assert_eq!(saved["permissions"]["allow_network"], false);
    assert_eq!(saved["permissions"]["allow_shell"], true);
    assert_eq!(saved["permissions"]["default_allow"], true);
    assert_eq!(
        saved["permissions"]["allow_read"],
        json!([root.path().join("synthetic-allowed-path")])
    );
    assert_eq!(saved["transports"]["openai"], false);
    assert_eq!(saved["transports"]["http"], false);
    assert_eq!(saved["transports"]["stdio"], true);
    assert!(!root.path().join("state").exists());
}

#[test]
fn disable_legacy_text_and_setting_alias_are_preserved() {
    let root = tempfile::tempdir().unwrap();
    let path = write_profile(root.path());
    let output = disable(root.path(), "network").output().unwrap();
    assert_success(&output);
    assert_eq!(
        std::str::from_utf8(&output.stdout).unwrap(),
        format!("Profile {PROFILE:?} updated.\n")
    );
    let output = disable(root.path(), "default-read")
        .arg("--json")
        .output()
        .unwrap();
    assert_success(&output);
    let report = serde_json::from_slice::<Value>(&output.stdout).unwrap();
    assert_eq!(report["setting"], "default-allow");
    assert_eq!(read_profile(&path)["permissions"]["default_allow"], false);
    assert!(!root.path().join("state").exists());
}

#[test]
fn a_refused_save_does_not_emit_success_feedback() {
    let root = tempfile::tempdir().unwrap();
    let path = write_profile(root.path());
    let before = fs::read(&path).unwrap();
    let output = disable(root.path(), "network")
        .arg("--json")
        .env("DOTLINK_CONFIG_FILE", &path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("an explicit config file is set"));
    assert_eq!(fs::read(path).unwrap(), before);
    assert!(!root.path().join("state").exists());
}
