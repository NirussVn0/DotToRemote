//! Drives the plugin registry through the real, locally invoked dotrm binary.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};

use serde_json::{Value, json};

struct Lab {
    root: tempfile::TempDir,
    registry: PathBuf,
}

impl Lab {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let registry = root.path().join("plugin registry");
        Self { root, registry }
    }

    fn command(&self, action: &str) -> Command {
        let root = self.root.path();
        let mut command = Command::new(env!("CARGO_BIN_EXE_dotrm"));
        command
            .env_clear()
            .env("HOME", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_STATE_HOME", root.join("state"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .current_dir(root)
            .stdin(Stdio::null())
            .args(["plugin", "--registry"])
            .arg(&self.registry)
            .arg(action);
        #[cfg(windows)]
        {
            command.env("LOCALAPPDATA", root.join("local-app-data"));
            if let Some(windows) = std::env::var_os("SystemRoot") {
                command.env("SystemRoot", windows);
            }
        }
        command
    }

    fn install(&self, path: &Path) -> Output {
        self.command("install").arg(path).output().unwrap()
    }

    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.root.path().join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn write_manifest(&self, name: &str, value: &Value) -> PathBuf {
        self.write(name, serde_json::to_vec_pretty(value).unwrap())
    }

    fn show(&self, id: &str) -> Output {
        self.command("show").arg(id).output().unwrap()
    }

    fn remove(&self, id: &str) -> Output {
        self.command("remove").arg(id).output().unwrap()
    }

    fn list(&self) -> Value {
        assert_json(self.command("list").output().unwrap())
    }

    fn record(&self, id: &str) -> PathBuf {
        self.registry.join(format!("plugin-{id}.json"))
    }

    fn file_names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.registry)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort_unstable();
        names
    }
}

fn manifest(id: &str, body: &str) -> Value {
    json!({
        "schema_version": 1,
        "id": id,
        "description": "Synthetic test document",
        "content": body,
    })
}

fn assert_json(output: Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap_or_else(|err| panic!("{err}: {output:?}"))
}

fn assert_refused(output: Output) {
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!output.stderr.is_empty(), "{output:?}");
}

#[test]
fn registry_lifecycle_preserves_unrelated_files_and_profile() {
    let lab = Lab::new();
    let profile = json!({
        "version": 12,
        "transports": {"openai": false, "http": false, "stdio": false},
        "permissions": {"deny_data": true, "default_allow": false},
    });
    let profile_path = lab.write_manifest("paused-profile.json", &profile);
    let profile_before = fs::read(&profile_path).unwrap();
    assert_eq!(lab.list(), json!([]));
    assert_refused(lab.show("alpha"));
    assert_refused(lab.remove("alpha"));
    assert!(!lab.registry.exists());

    let zeta = manifest(
        "zeta",
        "Read-only document: 中文 with \"quotes\"\nline two\\end",
    );
    let zeta_path = lab.write_manifest("zeta.json", &zeta);
    assert_eq!(
        assert_json(
            lab.command("install")
                .env("DOTLINK_CONFIG_FILE", &profile_path)
                .arg(&zeta_path)
                .output()
                .unwrap()
        ),
        json!({"id":"zeta","status":"installed"})
    );
    assert_eq!(assert_json(lab.show("zeta")), zeta);
    let alpha = manifest("alpha", "Another static document");
    let alpha_path = lab.write_manifest("alpha.json", &alpha);
    assert_eq!(
        assert_json(lab.install(&alpha_path)),
        json!({"id":"alpha","status":"installed"})
    );
    let unrelated = lab.registry.join("keep.txt");
    fs::write(&unrelated, b"unrelated fixture").unwrap();

    assert_eq!(lab.list(), json!(["alpha", "zeta"]));
    let mut expected_files = lab.file_names();
    assert!(expected_files.iter().any(|file| file == "plugin-zeta.json"));
    expected_files.retain(|file| file != "plugin-zeta.json");
    assert_eq!(
        assert_json(lab.remove("zeta")),
        json!({"id":"zeta","status":"removed"})
    );
    assert_refused(lab.show("zeta"));
    assert_refused(lab.remove("zeta"));
    assert_eq!(lab.list(), json!(["alpha"]));
    assert_eq!(assert_json(lab.show("alpha")), alpha);
    assert_eq!(fs::read(unrelated).unwrap(), b"unrelated fixture");
    assert_eq!(lab.file_names(), expected_files);
    assert_eq!(fs::read(profile_path).unwrap(), profile_before);
    for directory in ["config", "state", "data", "cache", "local-app-data"] {
        assert!(!lab.root.path().join(directory).exists(), "{directory}");
    }
}

#[test]
fn equivalent_reinstall_is_a_noop_and_conflict_preserves_saved_bytes() {
    let lab = Lab::new();
    let initial = manifest("stable", "original");
    let first = lab.write_manifest("initial.json", &initial);
    let same = lab.write("equivalent.json", serde_json::to_vec(&initial).unwrap());
    let changed = lab.write_manifest("changed.json", &manifest("stable", "different"));

    assert_eq!(
        assert_json(lab.install(&first)),
        json!({"id":"stable","status":"installed"})
    );
    let saved = fs::read(lab.record("stable")).unwrap();
    let original_files = lab.file_names();
    assert_eq!(
        assert_json(lab.install(&same)),
        json!({"id":"stable","status":"unchanged"})
    );
    assert_eq!(fs::read(lab.record("stable")).unwrap(), saved);
    assert_refused(lab.install(&changed));
    assert_eq!(fs::read(lab.record("stable")).unwrap(), saved);
    assert_eq!(lab.file_names(), original_files);
    assert_eq!(lab.list(), json!(["stable"]));
    assert_eq!(assert_json(lab.show("stable")), initial);
}

#[test]
fn invalid_packages_are_rejected_without_creating_registry() {
    let lab = Lab::new();
    let valid = manifest("bounded", "synthetic");
    let valid_json = serde_json::to_vec(&valid).unwrap();
    let mut too_many_bytes = vec![b' '; 64 * 1024];
    too_many_bytes.extend_from_slice(&valid_json);
    let mut unknown = valid.clone();
    unknown["permissions"] = json!({"allow_shell": false});
    let mut unsupported = valid.clone();
    unsupported["schema_version"] = json!(2);
    let mut long_description = valid.clone();
    long_description["description"] = json!("é".repeat(129));

    let cases = [
        lab.write("bad-json.json", b"{"),
        lab.write(
            "duplicate.json",
            br#"{"schema_version":1,"id":"one","id":"two","description":"fixture","content":"fixture"}"#,
        ),
        lab.write_manifest("unknown.json", &unknown),
        lab.write_manifest("unsupported.json", &unsupported),
        lab.write_manifest("invalid-id.json", &manifest("Bad/Name", "synthetic")),
        lab.write_manifest("long-id.json", &manifest(&"a".repeat(49), "synthetic")),
        lab.write_manifest("long-description.json", &long_description),
        lab.write_manifest(
            "long-content.json",
            &manifest("bounded", &"x".repeat(8 * 1024 + 1)),
        ),
        lab.write("too-many-bytes.json", too_many_bytes),
        lab.root.path().join("missing.json"),
        lab.root.path().to_owned(),
    ];

    for path in cases {
        assert_refused(lab.install(&path));
        assert!(!lab.registry.exists(), "{path:?}");
    }
    assert_eq!(lab.list(), json!([]));
}

#[tokio::test]
async fn concurrent_different_installs_publish_one_complete_record() {
    for _ in 0..4 {
        let lab = Lab::new();
        let first = manifest("contended", &"A".repeat(8 * 1024));
        let second = manifest("contended", &"B".repeat(8 * 1024));
        let first_path = lab.write_manifest("first.json", &first);
        let second_path = lab.write_manifest("second.json", &second);
        let mut first_install = tokio::process::Command::from(lab.command("install"));
        let mut second_install = tokio::process::Command::from(lab.command("install"));
        first_install.arg(first_path).kill_on_drop(true);
        second_install.arg(second_path).kill_on_drop(true);

        let (left, right) = tokio::time::timeout(Duration::from_secs(15), async {
            tokio::join!(first_install.output(), second_install.output())
        })
        .await
        .expect("concurrent plugin installs did not terminate");
        let left = left.unwrap();
        let right = right.unwrap();
        let expected = match (left.status.success(), right.status.success()) {
            (true, false) => {
                assert_eq!(
                    assert_json(left),
                    json!({"id":"contended","status":"installed"})
                );
                assert_refused(right);
                first
            }
            (false, true) => {
                assert_refused(left);
                assert_eq!(
                    assert_json(right),
                    json!({"id":"contended","status":"installed"})
                );
                second
            }
            _ => panic!("exactly one install must succeed: {left:?} {right:?}"),
        };

        assert_eq!(lab.list(), json!(["contended"]));
        assert_eq!(assert_json(lab.show("contended")), expected);
    }
}

#[test]
fn mismatched_registry_record_is_not_shown_or_removed() {
    let lab = Lab::new();
    let package = lab.write_manifest("intended.json", &manifest("intended", "original"));
    assert_json(lab.install(&package));
    let record = lab.record("intended");
    let swapped = serde_json::to_vec(&manifest("other", "unrelated fixture")).unwrap();
    fs::write(&record, &swapped).unwrap();

    assert_refused(lab.show("intended"));
    assert_refused(lab.command("list").output().unwrap());
    assert_refused(lab.remove("intended"));
    assert_eq!(fs::read(record).unwrap(), swapped);
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_not_used_as_packages_or_registry_records() {
    use std::os::unix::fs::symlink;

    let lab = Lab::new();
    let target = lab.write_manifest("target.json", &manifest("linked", "synthetic"));
    let before = fs::read(&target).unwrap();
    let source_link = lab.root.path().join("source-link.json");
    symlink(&target, &source_link).unwrap();

    assert_refused(lab.install(&source_link));
    assert!(!lab.registry.exists());

    assert_json(lab.install(&target));
    let record = lab.record("linked");
    fs::remove_file(&record).unwrap();
    symlink(&target, &record).unwrap();
    assert_refused(lab.show("linked"));
    assert_refused(lab.remove("linked"));
    assert!(fs::symlink_metadata(record).unwrap().is_symlink());
    assert_eq!(fs::read(target).unwrap(), before);
}
