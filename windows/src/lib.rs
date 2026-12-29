//! Windows packaging and installation primitives for flup.
pub mod archive;
pub mod pe;
pub mod platform;
pub mod runtime;

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use flup_core::{
    Digest,
    format::{ARCH, valid_id},
    trust::{Policy, Scope},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Profile {
    pub publisher: String,
    pub product: String,
    pub channel: String,
    pub instance: String,
    pub source: String,
    pub arch: String,
    pub manifest_key: String,
    pub feed_key: String,
    pub signer: Option<Digest>,
}

impl Profile {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.arch == ARCH
                && [
                    &self.publisher,
                    &self.product,
                    &self.channel,
                    &self.instance
                ]
                .into_iter()
                .all(|x| valid_id(x)),
            "invalid profile"
        );
        ensure!(
            self.manifest_key != self.feed_key,
            "use separate signing keys"
        );
        ensure!(
            self.source.starts_with("https://")
                || (self.signer.is_none() && Path::new(&self.source).is_absolute()),
            "expected HTTPS source or development directory"
        );
        Ok(())
    }
    pub fn policy<T>(&self, f: impl FnOnce(Policy<'_>) -> Result<T>) -> Result<T> {
        self.validate()?;
        let a = STANDARD.decode(&self.manifest_key)?;
        let b = STANDARD.decode(&self.feed_key)?;
        f(Policy {
            scope: Scope {
                publisher: self.publisher.clone(),
                product: self.product.clone(),
                channel: self.channel.clone(),
            },
            manifest_keys: &[&a],
            feed_keys: &[&b],
        })
    }
    pub fn feed_path(&self) -> String {
        format!(
            "{}/{}/{}/{}/feed.json",
            self.publisher, self.product, self.channel, self.arch
        )
    }
}

pub fn hex(d: Digest) -> String {
    d.into()
}

pub fn hash(mut r: impl Read) -> Result<Digest> {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0; 65536];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    Ok(Digest(ctx.finish().as_ref().try_into().unwrap()))
}

pub fn plain(path: &Path) -> Result<fs::Metadata> {
    let m = path
        .symlink_metadata()
        .with_context(|| format!("stat {}", path.display()))?;
    ensure!(
        m.file_attributes() & 0x400 == 0,
        "reparse point: {}",
        path.display()
    );
    Ok(m)
}

pub fn mkdir(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        mkdir(parent)?;
    }
    if !path.try_exists()? {
        match fs::create_dir(path) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            result => result?,
        }
    }
    ensure!(plain(path)?.is_dir(), "invalid directory");
    Ok(())
}

pub fn checked_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let mut p = root.to_owned();
    plain(&p)?;
    for part in relative.split('/') {
        ensure!(
            !part.is_empty() && !matches!(part, "." | "..") && !part.contains([':', '\\']),
            "invalid component"
        );
        p.push(part);
        if p.try_exists()? {
            plain(&p)?;
        }
    }
    Ok(p)
}

pub fn bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    ensure!(plain(path)?.is_file(), "not a file");
    let mut data = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= limit, "size limit exceeded");
    Ok(data)
}

pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("invalid output")?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

pub fn lock(path: &Path) -> Result<File> {
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .custom_flags(0x00200000)
        .open(path)
        .context("Busy")
}
