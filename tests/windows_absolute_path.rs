//! Actual Windows capability regression: canonical drive names must agree
//! with the absolute model spelling, while explicit exclusions stay binding.
#![cfg(windows)]

use aw_tools::filesystem::{operations, status::Primary, walk::Backend as _};
use aw_tools_fs_win::scoped_fs::capability::{CapabilitySet, ExclusionSpec, GrantSpec};
use std::{fs, path::Path};

fn model_root(path: &Path) -> String {
    let native = path.to_str().expect("synthetic temp path is Unicode");
    if let Some(rest) = native.strip_prefix(r"\\?\UNC\") {
        format!("//{}", rest.replace('\\', "/"))
    } else {
        native
            .strip_prefix(r"\\?\")
            .expect("canonical Windows temp path has a verbatim prefix")
            .replace('\\', "/")
    }
}

#[test]
fn canonical_windows_root_accepts_absolute_requests_but_not_excluded_entries() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let allowed = base.join("Visible");
    let denied = base.join("Protected");
    fs::create_dir(&allowed).unwrap();
    fs::create_dir(&denied).unwrap();
    fs::write(allowed.join("marker.txt"), b"visible").unwrap();
    fs::write(denied.join("marker.txt"), b"private").unwrap();
    let set = CapabilitySet::open_with_exclusions(
        &base,
        [GrantSpec::read_write(&base)],
        [ExclusionSpec::read_write(&denied)],
    )
    .unwrap();
    let root = model_root(&base);
    let visible = format!("{root}/Visible/marker.txt");
    let output = format!("{root}/Visible/result.txt");
    let protected = format!("{root}/pROTECTED/marker.txt");

    assert_eq!(set.read_bytes(&visible, 64).unwrap(), b"visible");
    assert_eq!(
        operations::write_bytes(&set, &output, b"result", 64, &|| false).unwrap(),
        Primary::Ok
    );
    assert_eq!(fs::read(allowed.join("result.txt")).unwrap(), b"result");
    assert!(set.read_bytes(&protected, 64).is_err());
    assert!(operations::write_bytes(&set, &protected, b"forbidden", 64, &|| false).is_err());
    assert_eq!(fs::read(denied.join("marker.txt")).unwrap(), b"private");
}
