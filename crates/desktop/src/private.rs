// SPDX-License-Identifier: MPL-2.0
//! One supervised process per private window. Never pass a persistent config_dir.
use std::env;
use std::fs::{self, File, TryLockError};
use std::io::{self, Error};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const PATHS: &[&str] = &[
    "HOME",
    "TMPDIR",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
];

fn root() -> io::Result<PathBuf> {
    let uid = rustix::process::geteuid().as_raw();
    let root = PathBuf::from(format!("/dev/shm/aether-private-{uid}"));
    if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&root)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    let meta = root.symlink_metadata()?;
    // Linux TMPFS_MAGIC. Never fall back to a disk-backed temp directory.
    if !meta.is_dir()
        || meta.uid() != uid
        || meta.mode() & 0o077 != 0
        || rustix::fs::statfs(&root)?.f_type != 0x0102_1994
    {
        return Err(Error::other("Private storage unavailable"));
    }
    Ok(root)
}

// Both supervisor and window hold shared locks. Only an orphan can be
// exclusively locked. Serialize cleanup and creation to avoid startup races.
pub(crate) fn session(base: &Path) -> io::Result<(tempfile::TempDir, File)> {
    let guard = File::open(base)?;
    guard.lock()?;
    for entry in base.read_dir()? {
        let entry = entry?;
        if !entry.file_type()?.is_dir()
            || !entry.file_name().as_encoded_bytes().starts_with(b"window-")
        {
            continue;
        }
        let dir = match File::open(entry.path()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            result => result?,
        };
        match dir.try_lock() {
            Ok(()) => fs::remove_dir_all(entry.path())?,
            Err(TryLockError::WouldBlock) => (),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
    let temp = tempfile::Builder::new()
        .prefix("window-")
        .tempdir_in(base)?;
    let lock = File::open(temp.path())?;
    lock.lock_shared()?;
    Ok((temp, lock))
}

pub(crate) fn isolate(child: &mut Command, path: &Path) {
    // Preserve the display credential location before redirecting HOME.
    if env::var_os("XAUTHORITY").is_none()
        && let Some(home) = env::var_os("HOME")
    {
        child.env("XAUTHORITY", Path::new(&home).join(".Xauthority"));
    }
    for key in PATHS {
        child.env(key, path);
    }
    child.env("MESA_SHADER_CACHE_DISABLE", "true");
}

pub fn join() -> io::Result<File> {
    join_in(&root()?)
}

pub(crate) fn join_in(base: &Path) -> io::Result<File> {
    let path = env::temp_dir();
    if path.parent() != Some(base)
        || !path
            .file_name()
            .is_some_and(|s| s.as_encoded_bytes().starts_with(b"window-"))
        || !path.symlink_metadata()?.is_dir()
        || PATHS
            .iter()
            .any(|k| env::var_os(k).as_deref() != Some(path.as_os_str()))
    {
        return Err(Error::other("Missing private window workspace"));
    }
    let lock = File::open(&path)?;
    lock.try_lock_shared()?;
    File::create_new(path.join("started"))?;
    Ok(lock)
}

pub fn launch(lifecycle: bool) -> io::Result<()> {
    let (temp, _lock) = session(&root()?)?;
    let mut child = Command::new(env::current_exe()?);
    isolate(&mut child, temp.path());
    child.arg("--private-window");
    if lifecycle {
        child.arg("--lifecycle-test");
    }
    let status = child.status()?;
    temp.close()?;
    if !status.success() {
        return Err(Error::other("Private window exited unsuccessfully"));
    }
    Ok(())
}
