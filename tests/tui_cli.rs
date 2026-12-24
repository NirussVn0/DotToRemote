use std::{
    path::Path,
    process::{Command, Stdio},
};

fn offline_command(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dotrm"));
    command
        .current_dir(root)
        .env("DOTLINK_CONFIG_FILE", root.join("absent.jsonc"))
        .env("DOTLINK_VERBOSITY", "intentionally-invalid")
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CACHE_HOME", root.join("cache"));
    command
}

#[test]
fn tui_help_describes_read_only_dashboard_and_color_opt_out() {
    let root = tempfile::tempdir().unwrap();
    let output = offline_command(root.path())
        .args(["tui", "--help"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("read-only"), "{help}");
    assert!(help.contains("--no-color"), "{help}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn tui_without_tty_stays_offline_and_points_to_doctor() {
    let root = tempfile::tempdir().unwrap();
    let output = offline_command(root.path())
        .args(["tui", "--no-color"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("interactive terminal"), "{error}");
    assert!(error.contains("dotrm doctor"), "{error}");
    assert!(!error.contains("intentionally-invalid"), "{error}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}
