//! Shared v1 format, trust, planning and recovery decisions for flup.
#![forbid(unsafe_code)]

pub mod format;
pub mod planner;
pub mod state;
pub mod trust;

use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid {0}")]
    Invalid(&'static str),
    #[error("limit exceeded: {0}")]
    Limit(&'static str),
    #[error("untrusted detached signature")]
    Signature,
    #[error("unexpected publisher, product, channel or architecture")]
    Identity,
    #[error("expired feed")]
    Expired,
    #[error("feed sequence or digest conflicts with local trust state")]
    Replay,
    #[error("release does not match the signed feed")]
    Mismatch,
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Digest(pub [u8; 32]);

impl Digest {
    pub fn of(bytes: &[u8]) -> Self {
        use ring::digest::{SHA256, digest};
        Self(digest(&SHA256, bytes).as_ref().try_into().unwrap())
    }
}

impl TryFrom<String> for Digest {
    type Error = Error;

    fn try_from(s: String) -> Result<Self> {
        let mut bytes = [0; 32];
        if s.bytes().any(|b| b.is_ascii_uppercase()) || hex::decode_to_slice(s, &mut bytes).is_err()
        {
            return Err(Error::Invalid("SHA-256"));
        }
        Ok(Self(bytes))
    }
}

impl From<Digest> for String {
    fn from(value: Digest) -> Self {
        hex::encode(value.0)
    }
}

pub(crate) fn json<T: serde::de::DeserializeOwned>(raw: &[u8], limit: usize) -> Result<T> {
    if raw.len() > limit {
        return Err(Error::Limit("JSON"));
    }
    if raw.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(Error::Invalid("JSON object"));
    }
    Ok(serde_json::from_slice(raw)?)
}
