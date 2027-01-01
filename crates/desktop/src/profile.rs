// SPDX-License-Identifier: MPL-2.0
//! The desktop host owns the lock until after Servo shuts down.
use sha2::{Digest, Sha256};
use std::env;
use std::fs::{self, File};
use std::io::{self, Error, ErrorKind, Write};
use std::path::{Path, PathBuf};

fn root() -> io::Result<PathBuf> {
    let absolute = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        absolute("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        absolute("HOME").map(|p| p.join("Library/Application Support"))
    } else {
        absolute("XDG_DATA_HOME").or_else(|| absolute("HOME").map(|p| p.join(".local/share")))
    };
    Ok(base
        .ok_or_else(|| Error::other("No user data directory"))?
        .join("Aether"))
}

fn directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    let created = {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    };
    #[cfg(not(unix))]
    let created = fs::create_dir(path);
    if let Err(e) = created
        && e.kind() != ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() {
        return Err(Error::other("Expected a profile directory, refusing links"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(Error::other("Profile directory must be private"));
        }
    }
    Ok(())
}

pub struct Profile {
    _lock: File,
    sites: PathBuf,
}

impl Profile {
    fn open(base: &Path, name: &str) -> io::Result<Self> {
        if name.is_empty()
            || name.len() > 32
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(Error::other(
                "Use 1-32 lowercase letters, digits or hyphens",
            ));
        }
        fs::create_dir_all(base.parent().unwrap())?;
        directory(base)?;
        let path = base.join(format!("profile-{name}"));
        directory(&path)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.join("lock"))?;
        lock.try_lock()
            .map_err(|_| Error::other("Profile busy or locking unavailable"))?;
        let version = path.join("version");
        let sites = path.join("sites");
        // Only an empty profile can migrate from the unversioned layout.
        if !version.try_exists()? {
            for item in path.read_dir()? {
                if item?.file_name() != "lock" {
                    return Err(Error::other(
                        "Missing profile version. Preserve this profile and use another name",
                    ));
                }
            }
            let pending = path.join("version.new");
            let mut file = File::create_new(&pending)?;
            file.write_all(b"1\n")?;
            file.sync_all()?;
            drop(file);
            fs::rename(pending, &version)?;
        }
        let metadata = version.symlink_metadata()?;
        if !metadata.is_file() || metadata.len() != 2 || fs::read(version)? != b"1\n" {
            return Err(Error::other(
                "Unknown or damaged profile version. Use another profile",
            ));
        }
        directory(&sites)?;
        Ok(Self { _lock: lock, sites })
    }

    fn partition(&self, origin: &str) -> io::Result<PathBuf> {
        let url = aether_core::web_address(origin)
            .ok_or_else(|| Error::other("Expected HTTP(S) origin"))?;
        let canonical = url.origin().ascii_serialization();
        if origin != canonical && origin != format!("{canonical}/") {
            return Err(Error::other(
                "Use a canonical origin without path, query or fragment",
            ));
        }
        Ok(self
            .sites
            .join(format!("{:x}", Sha256::digest(canonical.as_bytes()))))
    }

    // Compare exact origins, including port. Never store a path or query.
    fn exception(&self, top: &str, embedded: &str) -> io::Result<PathBuf> {
        let site = self.partition(top)?;
        let target = self.partition(embedded)?;
        if site == target || !top.starts_with("https://") || !embedded.starts_with("https://") {
            return Err(Error::other("Use two distinct canonical HTTPS origins"));
        }
        Ok(site.join("exceptions").join(target.file_name().unwrap()))
    }

    fn embed_allowed(&self, top: &str, embedded: &str) -> io::Result<bool> {
        let rule = self.exception(top, embedded)?;
        if !rule.try_exists()? {
            return Ok(false);
        }
        let metadata = rule.symlink_metadata()?;
        Ok(metadata.is_file() && metadata.len() == 2 && fs::read(rule)? == b"1\n")
    }

    fn set_embed(&self, top: &str, embedded: &str, allow: bool) -> io::Result<()> {
        let rule = self.exception(top, embedded)?;
        if allow {
            directory(&self.partition(top)?)?;
            directory(rule.parent().unwrap())?;
            if !self.embed_allowed(top, embedded)? {
                let mut file = File::create_new(rule)?;
                file.write_all(b"1\n")?;
                file.sync_all()?;
            }
        } else if rule.try_exists()? {
            fs::remove_file(rule)?;
        }
        Ok(())
    }

    fn clear(&self, target: &str) -> io::Result<()> {
        let path = if target == "all" {
            self.sites.clone()
        } else {
            self.partition(target)?
        };
        if path.try_exists()? {
            fs::remove_dir_all(path)?;
        }
        Ok(())
    }

    pub fn configure(&self, options: &mut servo::Opts, origin: Option<&str>) -> io::Result<()> {
        let path = match origin {
            Some(origin) => self.partition(origin)?,
            None => self.sites.join("bundled"),
        };
        directory(&path)?;
        options.config_dir = Some(path);
        options.temporary_storage = false;
        Ok(())
    }
}

pub enum Startup {
    Run(Option<Profile>),
    Done,
}

pub fn startup() -> io::Result<Startup> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if !args.iter().any(|a| {
        a == "--profile" || a == "--clear-site-data" || a.as_encoded_bytes().ends_with(b"-embed")
    }) {
        return Ok(Startup::Run(None));
    }
    let usage = || {
        Error::other(
            "Use --profile NAME [--clear-site-data ORIGIN|all] or --profile NAME --{allow,check,revoke}-embed TOP THIRD",
        )
    };
    let [flag, name, rest @ ..] = args.as_slice() else {
        return Err(usage());
    };
    if flag != "--profile" {
        return Err(usage());
    }
    let name = name.to_str().ok_or_else(usage)?;
    match rest {
        [] => Ok(Startup::Run(Some(Profile::open(&root()?, name)?))),
        [clear, target] if clear == "--clear-site-data" => {
            Profile::open(&root()?, name)?.clear(target.to_str().ok_or_else(usage)?)?;
            Ok(Startup::Done)
        }
        [action, top, third]
            if matches!(
                action.to_str(),
                Some("--allow-embed" | "--revoke-embed" | "--check-embed")
            ) =>
        {
            let profile = Profile::open(&root()?, name)?;
            let top = top.to_str().ok_or_else(usage)?;
            let third = third.to_str().ok_or_else(usage)?;
            if action != "--check-embed" {
                profile.set_embed(top, third, action == "--allow-embed")?;
            }
            if profile.embed_allowed(top, third)? {
                println!("Exact origin pair excepted. Offline policy still blocks remote loads.");
            } else {
                println!("Blocked by default: cross-origin content can share identifiers.");
            }
            Ok(Startup::Done)
        }
        _ => Err(usage()),
    }
}

#[cfg(test)]
mod tests;
