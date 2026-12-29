use crate::{Digest, Error, Result, json};
use semver::Version;
use serde::{Deserialize, Serialize};
use unicode_normalization::is_nfc;

pub const MAX_MANIFEST: usize = 8 << 20;
pub const MAX_FEED: usize = 4 << 20;
pub const WORKER: &str = "engine/Worker.exe";
pub const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};

fn device_name(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

pub fn valid_id(id: &str) -> bool {
    id.len() <= 63
        && id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !device_name(id)
}

/// Validate a runtime file name before joining it to any filesystem root.
pub fn validate_path(path: &str) -> Result<()> {
    if !(path == WORKER || path.starts_with("app/"))
        || path.encode_utf16().count() > 32767
        || !is_nfc(path)
        || path
            .chars()
            .any(|c| c.is_control() || r#"<>:"\|?*"#.contains(c))
        || path.split('/').any(|part| {
            part.is_empty()
                || part.ends_with([' ', '.'])
                || part.encode_utf16().count() > 255
                || device_name(part)
        })
    {
        return Err(Error::Invalid("runtime path"));
    }
    Ok(())
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub path: String,
    pub size: u64,
    pub sha256: Digest,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Shell {
    pub title: String,
    pub start_menu: bool,
    pub desktop: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub kind: String,
    pub publisher_id: String,
    pub product_id: String,
    pub version: Version,
    pub arch: String,
    pub channel: String,
    pub min_windows_build: u32,
    pub min_launcher_abi: u32,
    pub engine_abi: u32,
    pub entry: String,
    pub health: String,
    pub data_read: Vec<u32>,
    pub data_write: u32,
    pub shell: Shell,
    pub files: Vec<File>,
}

impl Manifest {
    pub fn can_read_writes_of(&self, writer: &Manifest) -> bool {
        self.data_read.contains(&writer.data_write)
    }

    /// Structural validation only. Use Policy for publisher authentication.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let m: Self = json(bytes, MAX_MANIFEST)?;
        if m.schema != 1
            || m.kind != "flup-manifest"
            || m.health != "ipc-v1"
            || m.min_launcher_abi != 1
            || m.engine_abi != 1
            || !m.data_read.contains(&m.data_write)
            || m.shell.title.trim().is_empty()
            || m.shell.title.chars().any(char::is_control)
        {
            return Err(Error::Invalid("manifest metadata"));
        }
        if m.arch != ARCH
            || ![&m.publisher_id, &m.product_id, &m.channel]
                .into_iter()
                .all(|s| valid_id(s))
        {
            return Err(Error::Identity);
        }
        if m.files.len() > 50_000 {
            return Err(Error::Limit("file count"));
        }
        if m.files.windows(2).any(|w| w[0].path >= w[1].path) {
            return Err(Error::Invalid("file order"));
        }
        let mut names = Vec::with_capacity(m.files.len());
        let mut total = 0u64;
        for file in &m.files {
            validate_path(&file.path)?;
            if file.size > 2 << 30 {
                return Err(Error::Limit("file size"));
            }
            total += file.size;
            if total > 8 << 30 {
                return Err(Error::Limit("expanded size"));
            }
            // A separator sorting before all legal characters puts every file
            // immediately before its descendants, even with intervening a.txt.
            names.push(file.path.to_uppercase().replace('/', "\0"));
        }
        names.sort_unstable();
        if names.windows(2).any(|w| {
            w[1].strip_prefix(&w[0])
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('\0'))
        }) {
            return Err(Error::Invalid("file collision"));
        }
        if !m.entry.starts_with("app/")
            || !m.entry.to_ascii_lowercase().ends_with(".exe")
            || ![m.entry.as_str(), WORKER]
                .iter()
                .all(|&p| m.files.iter().any(|f| f.path == p && f.size > 0))
        {
            return Err(Error::Invalid("entry or worker"));
        }
        Ok(m)
    }
}

/// The caller locates the unique .flup section and supplies the end of PE raw
/// data and the start of the certificate table (or EOF for an unsigned stub).
#[derive(Debug, PartialEq, Eq)]
pub struct SetupHeader {
    pub payload: std::ops::Range<u64>,
    pub full: Digest,
    pub manifest: Digest,
}

impl SetupHeader {
    pub fn parse(header: &[u8; 96], pe_end: u64, payload_limit: u64) -> Result<Self> {
        if &header[..16] != b"FLUPPKG1\x01\0\x60\0\0\0\0\0" {
            return Err(Error::Invalid("setup header"));
        }
        let offset = u64::from_le_bytes(header[16..24].try_into().unwrap());
        let length = u64::from_le_bytes(header[24..32].try_into().unwrap());
        if offset < pe_end
            || offset > payload_limit
            || length == 0
            || length > payload_limit - offset
        {
            return Err(Error::Invalid("setup bounds"));
        }
        Ok(Self {
            payload: offset..offset + length,
            full: Digest(header[32..64].try_into().unwrap()),
            manifest: Digest(header[64..].try_into().unwrap()),
        })
    }
}
