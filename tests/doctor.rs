use std::{fs, process::Command};

#[test]
fn doctor_json_works_without_runtime_configuration() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("broken.jsonc");
    let state = root.path().join("never-created");
    fs::write(&config, "deliberately invalid json").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_dotrm"))
        .args(["doctor", "--json"])
        .current_dir(root.path())
        .env("DOTLINK_CONFIG", &config)
        .env("DOTLINK_VERBOSITY", "invalid-test-value")
        .env("DOTLINK_API_KEY", "test-credential-must-not-appear")
        .env("XDG_STATE_HOME", &state)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let info: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        info,
        serde_json::json!({
            "schema_version": 1,
            "version": env!("CARGO_PKG_VERSION"),
            "target_os": std::env::consts::OS,
            "target_arch": std::env::consts::ARCH,
            "per_dot_identity": "not_supported",
            "connectivity": "not_checked"
        })
    );
    assert!(!state.exists());
    assert_eq!(
        fs::read_to_string(config).unwrap(),
        "deliberately invalid json"
    );
}

#[test]
fn doctor_text_and_help_are_available() {
    let bin = env!("CARGO_BIN_EXE_dotrm");
    for (args, expected) in [
        (&["doctor"][..], "Connectivity: not checked"),
        (&["doctor", "--help"][..], "--json"),
    ] {
        let output = Command::new(bin).args(args).output().unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8(output.stdout).unwrap().contains(expected));
    }
}
