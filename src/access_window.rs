//! Local, opt-in policy that can only restrict existing MCP grants.
use anyhow::{Result, bail};
use chrono::{DateTime, Datelike, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::{fs::OpenOptions, io::Read, path::Path};

const ENV: &str = "DOTRM_ACCESS_POLICY";
const LIMIT: u64 = 8192;
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    version: u32,
    paused: bool,
    windows: Vec<Window>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Window {
    weekday: u32,
    start: u32,
    end: u32,
}

pub(crate) fn bounded_file(path: &Path) -> Result<Vec<u8>> {
    if !path.is_absolute() {
        bail!("local settings path must be absolute")
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = opts.open(path)?;
    let md = file.metadata()?;
    if !md.is_file() || md.file_type().is_symlink() || md.len() > LIMIT {
        bail!("expected bounded regular file")
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no arguments or side effects.
        if md.uid() != unsafe { libc::geteuid() } || md.mode() & 0o022 != 0 {
            bail!("local settings must be owner-controlled")
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if md.file_attributes() & 0x400 != 0 {
            bail!("local settings cannot be a reparse point")
        }
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        bail!("local settings exceed size limit")
    }
    Ok(bytes)
}
fn load(path: &Path) -> Result<Policy> {
    if cfg!(windows) {
        bail!("configured access policy is not supported on Windows without ACL verification");
    }
    let p: Policy = serde_json::from_slice(&bounded_file(path)?)
        .map_err(|_| anyhow::anyhow!("invalid access policy JSON"))?;
    if p.version != 1
        || p.windows.len() > 32
        || p.windows.iter().any(|w| {
            !(1..=7).contains(&w.weekday) || w.start >= 1440 || w.end > 1440 || w.start == w.end
        })
    {
        bail!("invalid UTC access policy")
    }
    Ok(p)
}
fn allowed(p: &Policy, now: DateTime<Utc>) -> bool {
    let day = now.weekday().number_from_monday();
    let prev = if day == 1 { 7 } else { day - 1 };
    let min = now.hour() * 60 + now.minute();
    !p.paused
        && p.windows.iter().any(|w| {
            if w.start < w.end {
                day == w.weekday && (w.start..w.end).contains(&min)
            } else {
                (day == w.weekday && min >= w.start) || (prev == w.weekday && min < w.end)
            }
        })
}
/// The runtime guards the whole private policy directory, not just its file.
pub(crate) fn protected_directory() -> Result<Option<std::path::PathBuf>> {
    let Some(path) = std::env::var_os(ENV) else {
        return Ok(None);
    };
    if cfg!(windows) {
        return Ok(None);
    }
    let dir = crate::private_state::state_dir()?.join("access-policy-v1");
    if Path::new(&path) != dir.join("policy.json") || dir.canonicalize()? != dir {
        bail!("access policy must be in the canonical private Dotlink access-policy-v1 directory");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let md = std::fs::symlink_metadata(&dir)?;
        // SAFETY: geteuid has no arguments or side effects.
        if !md.is_dir() || md.uid() != unsafe { libc::geteuid() } || md.mode() & 0o077 != 0 {
            bail!("access policy directory must be owned by this user and private");
        }
    }
    Ok(Some(dir))
}

pub(crate) async fn admission() -> bool {
    let Some(path) = std::env::var_os(ENV) else {
        return true;
    };
    tokio::task::spawn_blocking(move || {
        protected_directory().is_ok_and(|dir| dir.is_some())
            && load(Path::new(&path)).is_ok_and(|p| allowed(&p, Utc::now()))
    })
    .await
    .unwrap_or(false)
}
pub(crate) fn summary() -> &'static str {
    match std::env::var_os(ENV) {
        None => "Access window: not configured (normal permissions apply)",
        Some(_) if protected_directory().is_err() => "Access window: invalid; calls denied",
        Some(path) => match load(Path::new(&path)) {
            Ok(p) if p.paused => "Access window: paused by owner",
            Ok(p) if allowed(&p, Utc::now()) => "Access window: open (UTC)",
            Ok(_) => "Access window: closed (UTC)",
            Err(_) => "Access window: invalid; calls denied",
        },
    }
}
pub(crate) fn preview(path: &Path) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&load(path)?)?);
    Ok(())
}

pub(crate) fn export() -> Result<()> {
    let dir = protected_directory()?
        .ok_or_else(|| anyhow::anyhow!("no supported private access policy configured"))?;
    preview(&dir.join("policy.json"))
}

pub(crate) fn apply(source: &Path) -> Result<()> {
    let dir = protected_directory()?
        .ok_or_else(|| anyhow::anyhow!("no supported private access policy configured"))?;
    let candidate = load(source)?;
    let bytes = serde_json::to_vec_pretty(&candidate)?;
    crate::private_state::write_durable(&dir.join("policy.json"), &bytes)?;
    println!("Applied local UTC access policy; grants and credentials unchanged.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utc_rollover_edges_and_pause() {
        let mut p = Policy {
            version: 1,
            paused: false,
            windows: vec![Window {
                weekday: 7,
                start: 1380,
                end: 60,
            }],
        };
        let at = |v: &str| v.parse::<DateTime<Utc>>().unwrap();
        assert!(!allowed(&p, at("2026-12-27T22:59:59Z")));
        assert!(allowed(&p, at("2026-12-27T23:00:00Z")));
        assert!(allowed(&p, at("2026-12-28T00:59:59Z")));
        assert!(!allowed(&p, at("2026-12-28T01:00:00Z")));
        p.paused = true;
        assert!(!allowed(&p, at("2026-12-28T00:59:59Z")));
    }
    #[test]
    fn reject_imported_capabilities() {
        assert!(
            serde_json::from_str::<Policy>(
                r#"{"version":1,"paused":false,"windows":[],"allow_rw":["/"]}"#
            )
            .is_err()
        );
    }
}
