//! Offline trust policy. Only local, purpose-specific PKCS#1 DER public keys
//! authorize content. A certificate included by a sender never grants access.
use crate::format::{MAX_FEED, MAX_MANIFEST, Manifest};
use crate::planner::{Feed, VerifiedFeed};
use crate::{Digest, Error, Result, json};
use base64::{Engine, engine::general_purpose::STANDARD};
use cms::{content_info::ContentInfo, signed_data::SignedData};
use const_oid::db::{
    rfc5912::{ID_SHA_256, RSA_ENCRYPTION, SHA_256_WITH_RSA_ENCRYPTION},
    rfc6268::{ID_DATA, ID_SIGNED_DATA},
};
use der::Decode;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
use serde::Deserialize;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Scope {
    pub publisher: String,
    pub product: String,
    pub channel: String,
}

pub struct Policy<'a> {
    pub scope: Scope,
    pub manifest_keys: &'a [&'a [u8]],
    pub feed_keys: &'a [&'a [u8]],
}

#[derive(Debug)]
pub struct VerifiedManifest {
    value: Manifest,
    digest: Digest,
}

impl VerifiedManifest {
    pub fn value(&self) -> &Manifest {
        &self.value
    }
    pub fn digest(&self) -> Digest {
        self.digest
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    cms: String,
}

impl Policy<'_> {
    pub fn verify_manifest(&self, raw: &[u8], signature: &[u8]) -> Result<VerifiedManifest> {
        if raw.len() > MAX_MANIFEST {
            return Err(Error::Limit("manifest"));
        }
        verify(raw, signature, self.manifest_keys)?;
        let value = Manifest::parse(raw)?;
        if value.publisher_id != self.scope.publisher
            || value.product_id != self.scope.product
            || value.channel != self.scope.channel
        {
            return Err(Error::Identity);
        }
        Ok(VerifiedManifest {
            value,
            digest: Digest::of(raw),
        })
    }

    pub fn verify_feed(&self, bytes: &[u8]) -> Result<VerifiedFeed> {
        let envelope: Envelope = json(bytes, MAX_FEED)?;
        let raw = STANDARD
            .decode(envelope.payload)
            .map_err(|_| Error::Invalid("payload"))?;
        let signature = STANDARD
            .decode(envelope.cms)
            .map_err(|_| Error::Signature)?;
        verify(&raw, &signature, self.feed_keys)?;
        let feed: Feed = json(&raw, MAX_FEED)?;
        VerifiedFeed::new(feed, &self.scope, Digest::of(&raw))
    }
}

// v1 accepts a single detached CMS id-data signature over the exact payload.
// Signed attributes change the bytes to verify and are outside this profile.
fn verify(raw: &[u8], signature: &[u8], keys: &[&[u8]]) -> Result<()> {
    if signature.len() > 64 << 10 || keys.is_empty() {
        return Err(Error::Signature);
    }
    let outer = ContentInfo::from_der(signature).map_err(|_| Error::Signature)?;
    if outer.content_type != ID_SIGNED_DATA {
        return Err(Error::Signature);
    }
    let data = outer
        .content
        .decode_as::<SignedData>()
        .map_err(|_| Error::Signature)?;
    let [signer] = data.signer_infos.0.as_slice() else {
        return Err(Error::Signature);
    };
    if data.encap_content_info.econtent_type != ID_DATA
        || data.encap_content_info.econtent.is_some()
        || data.digest_algorithms.len() != 1
        || data.digest_algorithms.get(0).unwrap().oid != ID_SHA_256
        || signer.digest_alg.oid != ID_SHA_256
        || !matches!(
            signer.signature_algorithm.oid,
            RSA_ENCRYPTION | SHA_256_WITH_RSA_ENCRYPTION
        )
        || signer.signed_attrs.is_some()
        || signer.unsigned_attrs.is_some()
        || !keys.iter().any(|key| {
            UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, *key)
                .verify(raw, signer.signature.as_bytes())
                .is_ok()
        })
    {
        return Err(Error::Signature);
    }
    Ok(())
}
