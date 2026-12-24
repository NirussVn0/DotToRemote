//! Native descriptor-rooted backend regression: private staging, publication,
//! and copy retain precisely the original non-privileged permission semantics.
#![cfg(unix)]

use aw_tools_fs_unix::scoped_fs::{Root, ScopedError};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

#[test]
fn private_stage_replace_and_copy_keep_file_mode() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("tree")).unwrap();
    let original = temp.path().join("tree/original.txt");
    let copied = temp.path().join("tree-copy/original.txt");
    fs::write(&original, b"before").unwrap();
    fs::set_permissions(&original, fs::Permissions::from_mode(0o640)).unwrap();
    let original_meta = fs::metadata(&original).unwrap();
    let root = Root::open(temp.path()).unwrap();
    {
        let _lock = root
            .lock_mutations(&["tree/original.txt".to_owned()])
            .unwrap();
        let expected = (6, <[u8; 32]>::from(Sha256::digest(b"before")));
        let staged = root
            .stage_stream_update(
                "tree/original.txt",
                expected,
                |file| {
                    assert_eq!(file.metadata()?.mode() & 0o7777, 0o600);
                    assert_eq!(fs::read(&original)?, b"before");
                    file.write_all(b"after")?;
                    Ok(())
                },
                &|| false,
            )
            .unwrap();
        assert_eq!(fs::read(&original).unwrap(), b"before");
        staged.commit().unwrap();
    }
    let final_meta = fs::metadata(&original).unwrap();
    assert_eq!(final_meta.mode() & 0o7777, 0o640);
    assert_eq!(
        (final_meta.uid(), final_meta.gid()),
        (original_meta.uid(), original_meta.gid())
    );
    assert_eq!(fs::read(&original).unwrap(), b"after");
    root.copy_path("tree", "tree-copy", true, &|| false)
        .unwrap();
    assert_eq!(fs::read(&copied).unwrap(), b"after");
    assert_eq!(fs::metadata(copied).unwrap().mode() & 0o7777, 0o640);
}

#[test]
fn privileged_mode_is_still_refused_without_publication() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("tree")).unwrap();
    let source = temp.path().join("tree/protected.txt");
    fs::write(&source, b"original").unwrap();
    // Non-executable synthetic regular file; no elevated operation or process.
    fs::set_permissions(&source, fs::Permissions::from_mode(0o4640)).unwrap();
    assert_eq!(fs::metadata(&source).unwrap().mode() & 0o7777, 0o4640);
    let root = Root::open(temp.path()).unwrap();
    {
        let _lock = root
            .lock_mutations(&["tree/protected.txt".to_owned()])
            .unwrap();
        assert!(matches!(
            root.stage_replace("tree/protected.txt", b"new", &|| false),
            Err(ScopedError::Denied(_))
        ));
    }
    assert!(matches!(
        root.copy_path("tree", "tree-copy", true, &|| false),
        Err(ScopedError::Denied(_))
    ));
    assert_eq!(fs::read(&source).unwrap(), b"original");
    assert_eq!(fs::metadata(source).unwrap().mode() & 0o7777, 0o4640);
    assert!(!temp.path().join("tree-copy").exists());
}
