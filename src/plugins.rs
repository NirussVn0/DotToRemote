//! Offline, local registry for bounded declarative manifests.
//!
//! This is not an execution or permission surface. The owner supplies a
//! dedicated private local directory under a trusted parent. Cooperating
//! writers are serialized; the registry is not a sandbox for local users
//! or processes that can replace its paths or edit its contents directly.

use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

const SCHEMA_VERSION: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_DESCRIPTION_BYTES: usize = 256;
const MAX_CONTENT_BYTES: usize = 8 * 1024;
const MAX_ID_BYTES: usize = 48;
const FILE_PREFIX: &str = "plugin-";
const FILE_SUFFIX: &str = ".json";
const LOCK_FILE: &str = ".dotrm-plugins.lock";
const LOCK_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Command {
    /// Install a local JSON manifest; refuse to replace a different manifest.
    Install {
        #[arg(value_name = "MANIFEST")]
        manifest: PathBuf,
    },
    /// List installed IDs in sorted order.
    List,
    /// Print one installed manifest as JSON.
    Show {
        #[arg(value_name = "ID")]
        id: String,
    },
    /// Remove one installed manifest.
    Remove {
        #[arg(value_name = "ID")]
        id: String,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    id: String,
    description: String,
    content: String,
}

impl Manifest {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let manifest: Self = serde_json::from_slice(bytes).map_err(|error| {
            // Serde error strings can include a field name or input value.
            anyhow::anyhow!(
                "invalid plugin manifest JSON (line {}, column {})",
                error.line(),
                error.column()
            )
        })?;
        if manifest.schema_version != SCHEMA_VERSION {
            bail!("unsupported plugin manifest schema_version; expected {SCHEMA_VERSION}");
        }
        validate_id(&manifest.id)?;
        if manifest.description.trim().is_empty()
            || manifest.description.len() > MAX_DESCRIPTION_BYTES
        {
            bail!(
                "plugin description must be nonblank and at most {MAX_DESCRIPTION_BYTES} UTF-8 bytes"
            );
        }
        if manifest.content.trim().is_empty() || manifest.content.len() > MAX_CONTENT_BYTES {
            bail!("plugin content must be nonblank and at most {MAX_CONTENT_BYTES} UTF-8 bytes");
        }
        Ok(manifest)
    }
}

#[derive(Serialize)]
struct MutationReceipt<'a> {
    id: &'a str,
    status: MutationStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum MutationStatus {
    Installed,
    Unchanged,
    Removed,
}

pub(crate) fn run(directory: &Path, command: &Command) -> Result<()> {
    match command {
        Command::Install { manifest } => {
            // Reject invalid input before touching the registry.
            let bytes =
                read_manifest_file(manifest)?.context("plugin manifest file does not exist")?;
            let manifest = Manifest::parse(&bytes)?;
            let status = Registry::at(directory)?.install(&manifest)?;
            print_json(&MutationReceipt {
                id: &manifest.id,
                status,
            })
        }
        Command::List => print_json(&Registry::at(directory)?.list()?),
        Command::Show { id } => {
            validate_id(id)?;
            print_json(&Registry::at(directory)?.show(id)?)
        }
        Command::Remove { id } => {
            validate_id(id)?;
            Registry::at(directory)?.remove(id)?;
            print_json(&MutationReceipt {
                id,
                status: MutationStatus::Removed,
            })
        }
    }
}

fn print_json(value: &impl Serialize) -> Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, value).context("cannot write plugin output")?;
    writeln!(output).context("cannot finish plugin output")?;
    output.flush().context("cannot flush plugin output")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_BYTES
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn validate_id(id: &str) -> Result<()> {
    if !valid_id(id) {
        bail!(
            "plugin ID must be 1–{MAX_ID_BYTES} lowercase ASCII letters, digits or hyphens, with no leading or trailing hyphen"
        );
    }
    Ok(())
}

struct Registry {
    root: PathBuf,
}

impl Registry {
    fn at(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .context("plugin registry must name a dedicated directory")?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let parent = parent
            .canonicalize()
            .context("plugin registry parent directory must already exist")?;
        Ok(Self {
            root: parent.join(name),
        })
    }

    fn exists(&self) -> Result<bool> {
        let Some(metadata) = path_metadata(&self.root).context("cannot inspect plugin registry")?
        else {
            return Ok(false);
        };
        if !metadata.is_dir() || is_indirect(&metadata) {
            bail!("plugin registry must be a real directory, not a link");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            // SAFETY: geteuid takes no arguments and cannot fail.
            if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o022 != 0 {
                bail!(
                    "plugin registry must be owned by the current user and not writable by other users"
                );
            }
        }
        Ok(true)
    }

    fn create(&self) -> Result<()> {
        if self.exists()? {
            return Ok(());
        }
        #[cfg(unix)]
        let created = {
            use std::os::unix::fs::DirBuilderExt as _;
            fs::DirBuilder::new().mode(0o700).create(&self.root)
        };
        #[cfg(not(unix))]
        let created = fs::create_dir(&self.root);
        match created {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).context("cannot create plugin registry"),
        }
        self.exists()?
            .then_some(())
            .context("plugin registry disappeared during creation")
    }

    fn path(&self, id: &str) -> PathBuf {
        self.root.join(format!("{FILE_PREFIX}{id}{FILE_SUFFIX}"))
    }

    fn read(&self, id: &str) -> Result<Option<Manifest>> {
        read_manifest_file(&self.path(id))
            .and_then(|bytes| {
                let Some(bytes) = bytes else {
                    return Ok(None);
                };
                let manifest = Manifest::parse(&bytes)?;
                if manifest.id != id {
                    bail!("manifest ID does not match the registered ID");
                }
                Ok(Some(manifest))
            })
            .with_context(|| format!("cannot read registered plugin {id:?}"))
    }

    fn show(&self, id: &str) -> Result<Manifest> {
        if !self.exists()? {
            bail!("plugin {id:?} is not installed");
        }
        self.read(id)?
            .with_context(|| format!("plugin {id:?} is not installed"))
    }

    fn list(&self) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        if !self.exists()? {
            return Ok(ids);
        }
        for entry in fs::read_dir(&self.root).context("cannot list plugin registry")? {
            let entry = entry.context("cannot read plugin registry entry")?;
            let name = entry.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|name| name.strip_prefix(FILE_PREFIX))
                .and_then(|name| name.strip_suffix(FILE_SUFFIX))
                .filter(|id| valid_id(id))
            else {
                continue;
            };
            // A parallel remove can make this entry disappear. Bad records
            // still fail rather than being silently reported as installed.
            if self.read(id)?.is_some() {
                ids.push(id.to_owned());
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    fn install(&self, manifest: &Manifest) -> Result<MutationStatus> {
        let mut bytes = serde_json::to_vec(manifest).context("cannot encode plugin manifest")?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            bail!("encoded plugin manifest exceeds {MAX_MANIFEST_BYTES} bytes");
        }

        self.create()?;
        let _lock = self.lock()?;
        // Another installer may have created the leaf before we took the
        // lock. Sync its parent even when the leaf was already visible.
        if let Some(parent) = self.root.parent() {
            sync_directory(parent).context("cannot sync plugin registry parent directory")?;
        }
        if let Some(existing) = self.read(&manifest.id)? {
            if &existing != manifest {
                bail!(
                    "plugin {:?} is already installed with a different manifest; remove it to replace it",
                    manifest.id
                );
            }
            self.sync_after_change()?;
            return Ok(MutationStatus::Unchanged);
        }

        let mut stage = tempfile::NamedTempFile::new_in(&self.root)
            .context("cannot create plugin staging file")?;
        stage
            .write_all(&bytes)
            .context("cannot write plugin staging file")?;
        stage
            .as_file()
            .sync_all()
            .context("cannot sync plugin staging file")?;
        stage
            .persist_noclobber(self.path(&manifest.id))
            .map_err(|error| error.error)
            .context("cannot publish plugin manifest without replacing an existing file")?;
        self.sync_after_change()?;
        Ok(MutationStatus::Installed)
    }

    fn remove(&self, id: &str) -> Result<()> {
        if !self.exists()? {
            bail!("plugin {id:?} is not installed");
        }
        let _lock = self.lock()?;
        self.read(id)?
            .with_context(|| format!("plugin {id:?} is not installed"))?;
        fs::remove_file(self.path(id)).with_context(|| format!("cannot remove plugin {id:?}"))?;
        self.sync_after_change()
    }

    fn sync_after_change(&self) -> Result<()> {
        sync_directory(&self.root)
            .context("plugin registry is visible but durability is unconfirmed; inspect the registry before retrying")
    }

    fn lock(&self) -> Result<File> {
        let path = self.root.join(LOCK_FILE);
        if let Some(metadata) =
            path_metadata(&path).context("cannot inspect plugin registry lock")?
        {
            require_lock_file(&metadata)?;
        }
        let mut options = no_follow_options();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let lock = options
            .open(path)
            .context("cannot open plugin registry lock")?;
        require_lock_file(
            &lock
                .metadata()
                .context("cannot inspect opened registry lock")?,
        )?;

        // Leave this stable lock file in place, including after the last
        // removal. The OS releases the lock when the handle closes or dies.
        let deadline = Instant::now() + LOCK_TIMEOUT;
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(lock),
                Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(fs::TryLockError::WouldBlock) => {
                    bail!("plugin registry is busy; retry");
                }
                Err(fs::TryLockError::Error(error))
                    if error.kind() == io::ErrorKind::Interrupted && Instant::now() < deadline => {}
                Err(fs::TryLockError::Error(error)) => {
                    return Err(error).context("cannot lock plugin registry");
                }
            }
        }
    }
}

fn path_metadata(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn no_follow_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        // Do not follow a last-component link or block if a path is replaced
        // by a FIFO between inspection and open.
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options
}

fn is_indirect(metadata: &Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn require_lock_file(metadata: &Metadata) -> Result<()> {
    if !metadata.is_file() || is_indirect(metadata) || metadata.len() != 0 {
        bail!("invalid plugin registry lock file");
    }
    Ok(())
}

fn require_manifest_file(metadata: &Metadata) -> Result<()> {
    if !metadata.is_file() || is_indirect(metadata) {
        bail!("plugin manifest must be a regular file, not a link");
    }
    if metadata.len() > MAX_MANIFEST_BYTES {
        bail!("plugin manifest exceeds {MAX_MANIFEST_BYTES} bytes");
    }
    Ok(())
}

fn read_manifest_file(path: &Path) -> Result<Option<Vec<u8>>> {
    let Some(metadata) = path_metadata(path).context("cannot inspect plugin manifest file")? else {
        return Ok(None);
    };
    require_manifest_file(&metadata)?;
    let file = match no_follow_options().read(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("cannot open plugin manifest file"),
    };
    require_manifest_file(
        &file
            .metadata()
            .context("cannot inspect opened plugin manifest")?,
    )?;
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .context("cannot read plugin manifest file")?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        bail!("plugin manifest exceeds {MAX_MANIFEST_BYTES} bytes");
    }
    Ok(Some(bytes))
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> io::Result<()> {
    // The staged file is flushed before publication. There is no portable
    // directory fsync on Windows; do not promise crash-durable names there.
    Ok(())
}
