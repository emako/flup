use crate::{Profile, bounded, checked_path, hash, mkdir, pe, plain, platform};
use anyhow::{Context, Result, ensure};
use flup_core::{
    format::{File as Entry, MAX_MANIFEST, WORKER},
    trust::VerifiedManifest,
};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
use walkdir::WalkDir;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub fn write(
    path: &Path,
    raw: &[u8],
    sig: &[u8],
    files: &[(Entry, impl AsRef<Path>)],
    base: Option<&VerifiedManifest>,
) -> Result<()> {
    let mut z = ZipWriter::new(File::create_new(path)?);
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);
    for (name, bytes) in [("manifest.json", raw), ("manifest.p7s", sig)] {
        z.start_file(name, opts)?;
        z.write_all(bytes)?;
    }
    for (entry, path) in files {
        if base.is_some_and(|b| unchanged(b, entry)) {
            continue;
        }
        z.start_file(&entry.path, opts)?;
        std::io::copy(&mut File::open(path)?, &mut z)?;
    }
    let file = z.finish()?;
    file.sync_all()?;
    ensure!(
        file.metadata()?.len() <= u32::MAX as u64,
        "ZIP32 size limit"
    );
    Ok(())
}

fn unchanged(base: &VerifiedManifest, entry: &Entry) -> bool {
    let files = &base.value().files;
    files
        .binary_search_by(|f| f.path.cmp(&entry.path))
        .is_ok_and(|i| files[i].sha256 == entry.sha256 && files[i].size == entry.size)
}

pub fn entry<'a>(m: &'a VerifiedManifest, name: &str) -> Result<&'a Entry> {
    m.value()
        .files
        .iter()
        .find(|f| f.path == name)
        .context("missing entry")
}

pub fn verify_file(path: &Path, f: &Entry) -> Result<()> {
    let meta = plain(path)?;
    ensure!(
        meta.is_file() && meta.len() == f.size && hash(File::open(path)?)? == f.sha256,
        "bad file: {}",
        f.path
    );
    Ok(())
}

fn check_binary(profile: &Profile, m: &VerifiedManifest, f: &Entry, path: &Path) -> Result<()> {
    if f.path == m.value().entry || f.path == WORKER {
        pe::check(path)?;
        platform::verify_pe(path, profile.signer)?;
        if f.path == WORKER {
            let host = pe::Host::open(path)?;
            ensure!(
                host.header.is_none() && &host.meta.profile == profile,
                "wrong Worker"
            );
        }
    }
    Ok(())
}

pub fn read_tree(profile: &Profile, root: &Path) -> Result<VerifiedManifest> {
    let raw = bounded(&root.join("manifest.json"), MAX_MANIFEST)?;
    let sig = bounded(&root.join("manifest.p7s"), 65536)?;
    profile.policy(|p| Ok(p.verify_manifest(&raw, &sig)?))
}

pub fn verify_tree(
    profile: &Profile,
    m: &VerifiedManifest,
    tree: &Path,
    worker: &Path,
) -> Result<()> {
    plain(tree)?;
    let mut count = 0;
    for item in WalkDir::new(tree).follow_links(false) {
        let item = item?;
        if plain(item.path())?.is_file() {
            count += 1;
        }
    }
    ensure!(
        count == m.value().files.len() + 1,
        "unexpected version contents"
    );
    for f in &m.value().files {
        let path = if f.path == WORKER {
            worker.to_owned()
        } else {
            checked_path(tree, &f.path)?
        };
        verify_file(&path, f)?;
        check_binary(profile, m, f, &path)?;
    }
    Ok(())
}

fn open(path: &Path) -> Result<ZipArchive<File>> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    ensure!((22..=u32::MAX as u64).contains(&size), "ZIP32 bounds");
    let mut e = [0; 22];
    file.seek(SeekFrom::End(-22))?;
    file.read_exact(&mut e)?;
    let count = u16::from_le_bytes(e[10..12].try_into()?) as usize;
    let bytes = u32::from_le_bytes(e[12..16].try_into()?) as u64;
    let offset = u32::from_le_bytes(e[16..20].try_into()?) as u64;
    ensure!(
        &e[..8] == b"PK\x05\x06\0\0\0\0"
            && e[8..10] == e[10..12]
            && e[20..] == [0, 0]
            && (2..=50002).contains(&count)
            && offset + bytes + 22 == size
            && bytes <= 16 << 20,
        "noncanonical ZIP32"
    );
    let z = ZipArchive::new(file)?;
    ensure!(
        z.offset() == 0 && z.len() == count && z.central_directory_start() == offset,
        "duplicate entry or unexpected overlay"
    );
    let mut raw = File::open(path)?;
    let mut next = 0;
    for i in 0..count {
        let f = z.by_index_data(i)?;
        ensure!(
            f.header_start() == next
                && f.is_file()
                && !f.encrypted()
                && !f.is_symlink()
                && f.unix_mode()
                    .is_none_or(|m| matches!(m & 0o170000, 0 | 0o100000))
                && matches!(
                    f.compression(),
                    CompressionMethod::Stored | CompressionMethod::Deflated
                )
                && f.name()?.as_bytes() == f.name_raw(),
            "invalid ZIP entry"
        );
        raw.seek(SeekFrom::Start(next))?;
        let mut local = [0; 30];
        raw.read_exact(&mut local)?;
        let n = u16::from_le_bytes(local[26..28].try_into()?) as usize;
        let mut name = vec![0; n];
        raw.read_exact(&mut name)?;
        ensure!(
            &local[..4] == b"PK\x03\x04"
                && local[6] & 9 == 0
                && name == f.name_raw()
                && u32::from_le_bytes(local[14..18].try_into()?) == f.crc32()
                && u32::from_le_bytes(local[18..22].try_into()?) as u64 == f.compressed_size()
                && u32::from_le_bytes(local[22..26].try_into()?) as u64 == f.size(),
            "inconsistent local header"
        );
        next = raw.stream_position()?
            + u16::from_le_bytes(local[28..30].try_into()?) as u64
            + f.compressed_size();
        ensure!(next <= offset, "ZIP overlap");
    }
    ensure!(next == offset, "unexpected ZIP data");
    Ok(z)
}

fn metadata(z: &mut ZipArchive<File>, i: usize, name: &str, max: usize) -> Result<Vec<u8>> {
    let f = z.by_index(i)?;
    ensure!(
        f.name()? == name && f.size() <= max as u64,
        "invalid metadata"
    );
    let size = f.size();
    let mut data = vec![];
    f.take(size + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 == size, "wrong metadata length");
    Ok(data)
}

pub struct Base<'a> {
    pub manifest: &'a VerifiedManifest,
    pub tree: &'a Path,
    pub worker: &'a Path,
}

pub fn inspect_manifest(profile: &Profile, path: &Path) -> Result<VerifiedManifest> {
    let mut z = open(path)?;
    let raw = metadata(&mut z, 0, "manifest.json", MAX_MANIFEST)?;
    let sig = metadata(&mut z, 1, "manifest.p7s", 65536)?;
    profile.policy(|p| Ok(p.verify_manifest(&raw, &sig)?))
}

/// Extract only the fixed, digest-pinned host. No ZIP name becomes a destination.
pub(crate) fn extract_host(
    full: &Path,
    dest: &Path,
    digest: crate::Digest,
    manifest: crate::Digest,
) -> Result<()> {
    let mut zip = open(full)?;
    let raw = metadata(&mut zip, 0, "manifest.json", MAX_MANIFEST)?;
    ensure!(
        crate::Digest::of(&raw) == manifest,
        "unexpected Setup manifest"
    );
    let worker = zip.by_name(WORKER)?;
    let len = worker.size();
    ensure!((1..=128 << 20).contains(&len), "invalid Worker size");
    let mut file = File::create_new(dest)?;
    ensure!(
        std::io::copy(&mut worker.take(len + 1), &mut file)? == len,
        "wrong Worker size"
    );
    drop(file);
    ensure!(hash(File::open(dest)?)? == digest, "Worker digest mismatch");
    Ok(())
}

pub fn compressed_app_bytes(full: &Path) -> Result<u64> {
    let z = ZipArchive::new(File::open(full)?)?;
    let mut bytes = 0;
    for i in 0..z.len() {
        let item = z.by_index_data(i)?;
        if item.name_raw().starts_with(b"app/") {
            bytes += item.compressed_size();
        }
    }
    Ok(bytes)
}

/// The destination is always a new private tree, never a live installation.
pub fn extract(
    profile: &Profile,
    path: &Path,
    dest: &Path,
    base: Option<Base<'_>>,
    mut progress: impl FnMut(u64, u64) -> Result<()>,
) -> Result<VerifiedManifest> {
    let mut z = open(path)?;
    let raw = metadata(&mut z, 0, "manifest.json", MAX_MANIFEST)?;
    let sig = metadata(&mut z, 1, "manifest.p7s", 65536)?;
    let m = profile.policy(|p| Ok(p.verify_manifest(&raw, &sig)?))?;
    let total = m.value().files.iter().map(|f| f.size).sum();
    fs::create_dir(dest)?;
    platform::space(dest, total)?;
    for (name, bytes) in [("manifest.json", raw), ("manifest.p7s", sig)] {
        let mut out = File::create_new(dest.join(name))?;
        out.write_all(&bytes)?;
        out.sync_all()?;
    }
    let mut i = 2;
    let mut done = 0;
    for f in &m.value().files {
        progress(done, total)?;
        let target = checked_path(dest, &f.path)?;
        mkdir(target.parent().unwrap())?;
        let mut out = File::create_new(&target)?;
        let mut input: Box<dyn Read + '_> =
            if let Some(b) = base.as_ref().filter(|b| unchanged(b.manifest, f)) {
                let from = if f.path == WORKER {
                    b.worker.to_owned()
                } else {
                    checked_path(b.tree, &f.path)?
                };
                plain(&from)?;
                Box::new(File::open(from)?)
            } else {
                let file = z.by_index(i)?;
                i += 1;
                ensure!(
                    file.name()? == f.path && file.size() == f.size,
                    "mismatched ZIP entry"
                );
                Box::new(file)
            };
        let mut remaining = f.size;
        let mut buffer = [0; 65536];
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            remaining = remaining.checked_sub(n as u64).context("oversized entry")?;
            out.write_all(&buffer[..n])?;
            done += n as u64;
            progress(done, total)?;
        }
        ensure!(remaining == 0, "short entry");
        out.sync_all()?;
        drop(out);
        verify_file(&target, f)?;
        check_binary(profile, &m, f, &target)?;
    }
    ensure!(i == z.len(), "unexpected ZIP entry");
    Ok(m)
}
