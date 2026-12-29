use crate::{Digest, Profile, bounded, hash};
use anyhow::{Context, Result, ensure};
use flup_core::format::SetupHeader;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

pub const SECTION: usize = 16384;

pub const fn stub(magic: &[u8; 8]) -> [u8; SECTION] {
    let mut data = [0; SECTION];
    let mut i = 0;
    while i < 8 {
        data[i] = magic[i];
        i += 1;
    }
    data
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metadata {
    pub profile: Profile,
    /// Zero length reuses Full's Worker. A nonzero length denotes a legacy
    /// Launcher placed between the PE and the Full archive.
    pub launcher: Option<(u64, Digest)>,
}

struct Image {
    end: u64,
    limit: u64,
    section: Option<u64>,
    signed: bool,
}

fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}
fn dword(b: &[u8], at: usize) -> u64 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as u64
}

fn image(file: &mut File) -> Result<Image> {
    let size = file.metadata()?.len();
    let mut dos = [0; 64];
    file.read_exact(&mut dos)?;
    ensure!(&dos[..2] == b"MZ", "invalid DOS header");
    let offset = dword(&dos, 60);
    file.seek(SeekFrom::Start(offset))?;
    let mut pe = [0; 24];
    file.read_exact(&mut pe)?;
    let machine = if cfg!(target_arch = "aarch64") {
        0xaa64
    } else {
        0x8664
    };
    ensure!(
        &pe[..4] == b"PE\0\0" && word(&pe, 4) == machine && word(&pe, 22) & 0x2002 == 2,
        "not a native target executable"
    );
    let count = word(&pe, 6);
    let n = word(&pe, 20) as usize;
    ensure!(
        (1..=96).contains(&count) && (152..=4096).contains(&n),
        "invalid PE table"
    );
    let mut opt = vec![0; n];
    file.read_exact(&mut opt)?;
    ensure!(
        word(&opt, 0) == 0x20b && dword(&opt, 108) >= 5,
        "expected PE32+"
    );
    let cert = dword(&opt, 144);
    let len = dword(&opt, 148);
    ensure!(
        (cert == 0 && len == 0) || (cert > 0 && len >= 8 && cert + len == size),
        "invalid certificate range"
    );
    let limit = if cert == 0 { size } else { cert };
    let headers = dword(&opt, 60);
    ensure!(
        headers >= offset + 24 + n as u64 + 40 * count as u64 && headers <= limit,
        "bad header bounds"
    );
    let mut end = headers;
    let mut section = None;
    let mut ranges = Vec::new();
    for _ in 0..count {
        let mut s = [0; 40];
        file.read_exact(&mut s)?;
        let at = dword(&s, 20);
        let len = dword(&s, 16);
        if len > 0 {
            ensure!(
                at >= headers
                    && at + len <= limit
                    && ranges.iter().all(|&(a, b)| at >= b || at + len <= a),
                "bad PE section range"
            );
            ranges.push((at, at + len));
            end = end.max(at + len);
        }
        if &s[..8] == b".flup\0\0\0" {
            ensure!(
                section.is_none() && len >= SECTION as u64,
                "invalid .flup section"
            );
            section = Some(at);
        }
    }
    Ok(Image {
        end,
        limit,
        section,
        signed: cert != 0,
    })
}

pub fn check(path: &Path) -> Result<()> {
    image(&mut File::open(path)?).with_context(|| format!("PE {}", path.display()))?;
    Ok(())
}

pub fn template(path: &Path, meta: &Metadata) -> Result<(Vec<u8>, usize)> {
    let info = image(&mut File::open(path)?)?;
    ensure!(
        !info.signed && info.limit == info.end,
        "expected unsigned host without overlay"
    );
    let mut data = bounded(path, 128 << 20)?;
    let pos = info.section.context("missing .flup section")? as usize;
    let magic = if meta.launcher.is_some() {
        b"FLUPBOOT"
    } else {
        b"FLUPBIN2"
    };
    ensure!(
        &data[pos..pos + 8] == magic,
        "wrong or configured PE template"
    );
    // Keep configured hosts readable by the previous Launcher.
    data[pos..pos + 8].copy_from_slice(b"FLUPSTUB");
    let raw = serde_json::to_vec(meta)?;
    ensure!(raw.len() + 100 <= SECTION, "profile too large");
    data[pos + 96..pos + 100].copy_from_slice(&(raw.len() as u32).to_le_bytes());
    data[pos + 100..pos + 100 + raw.len()].copy_from_slice(&raw);
    Ok((data, pos))
}

pub fn bundle(
    stub: &Path,
    profile: Profile,
    launcher: &Path,
    full: &Path,
    manifest: Digest,
    output: &Path,
) -> Result<()> {
    let (mut data, pos) = template(
        stub,
        &Metadata {
            profile,
            launcher: Some((0, hash(File::open(launcher)?)?)),
        },
    )?;
    let at = data.len() as u64;
    let h = &mut data[pos..pos + 96];
    h[..16].copy_from_slice(b"FLUPPKG1\x01\0\x60\0\0\0\0\0");
    h[16..24].copy_from_slice(&at.to_le_bytes());
    h[24..32].copy_from_slice(&full.metadata()?.len().to_le_bytes());
    h[32..64].copy_from_slice(&hash(File::open(full)?)?.0);
    h[64..].copy_from_slice(&manifest.0);
    let mut out = File::create_new(output)?;
    out.write_all(&data)?;
    std::io::copy(&mut File::open(full)?, &mut out)?;
    out.sync_all()?;
    Ok(())
}

pub struct Host {
    pub meta: Metadata,
    pub header: Option<SetupHeader>,
    file: File,
    end: u64,
}

impl Host {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let info = image(&mut file)?;
        file.seek(SeekFrom::Start(info.section.context("missing .flup")?))?;
        let mut h = [0; SECTION];
        file.read_exact(&mut h)?;
        let n = dword(&h, 96) as usize;
        ensure!((1..=SECTION - 100).contains(&n), "unconfigured flup host");
        let meta: Metadata = serde_json::from_slice(&h[100..100 + n])?;
        meta.profile.validate()?;
        let header = if let Some((len, _)) = meta.launcher {
            let head = SetupHeader::parse(h[..96].try_into()?, info.end, info.limit)?;
            ensure!(
                head.payload.start - info.end == len
                    && len <= 128 << 20
                    && head.payload.end - head.payload.start <= u32::MAX as u64
                    && info.limit - head.payload.end < 8,
                "unexpected payload range"
            );
            Some(head)
        } else {
            ensure!(
                &h[..8] == b"FLUPSTUB" && info.limit - info.end < 8,
                "unexpected host overlay"
            );
            None
        };
        Ok(Self {
            meta,
            header,
            file,
            end: info.end,
        })
    }

    pub fn extract(&mut self, launcher: &Path, full: &Path) -> Result<()> {
        let h = self.header.as_ref().context("not a Setup")?;
        let (len, sum) = self.meta.launcher.context("missing launcher")?;
        self.file.seek(SeekFrom::Start(self.end))?;
        for (path, size, digest) in [
            (launcher, len, sum),
            (full, h.payload.end - h.payload.start, h.full),
        ] {
            if size == 0 {
                continue;
            }
            let mut target = File::create_new(path)?;
            ensure!(
                std::io::copy(&mut (&mut self.file).take(size), &mut target)? == size,
                "short payload"
            );
            target.sync_all()?;
            drop(target);
            ensure!(
                hash(File::open(path)?)? == digest,
                "payload digest mismatch"
            );
        }
        if len == 0 {
            crate::archive::extract_host(full, launcher, sum, h.manifest)?;
        }
        let installed = Self::open(launcher)?;
        ensure!(
            installed.header.is_none() && installed.meta.profile == self.meta.profile,
            "launcher identity mismatch"
        );
        Ok(())
    }
}
