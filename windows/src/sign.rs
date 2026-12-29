use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use cms::{
    content_info::{CmsVersion, ContentInfo},
    signed_data::{EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo, SignerInfos},
};
use const_oid::db::{
    rfc5912::{ID_SHA_256, RSA_ENCRYPTION},
    rfc6268::{ID_DATA, ID_SIGNED_DATA},
};
use der::{
    Any, Encode,
    asn1::{OctetString, SetOfVec},
};
use flup::bounded;
use flup_core::Digest;
use ring::{
    rand::SystemRandom,
    signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair},
};
use spki::AlgorithmIdentifierOwned;
use std::path::Path;
use x509_cert::ext::pkix::SubjectKeyIdentifier;

pub struct Key(RsaKeyPair);
impl Key {
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = bounded(path, 16384)?;
        let pair = RsaKeyPair::from_pkcs8(&bytes)
            .ok()
            .context("expected RSA PKCS#8 DER key")?;
        ensure!(pair.public().modulus_len() >= 256, "RSA key too small");
        Ok(Self(pair))
    }
    pub fn public(&self) -> String {
        STANDARD.encode(self.0.public_key().as_ref())
    }

    pub fn sign(&self, raw: &[u8]) -> Result<Vec<u8>> {
        let mut sig = vec![0; self.0.public().modulus_len()];
        self.0
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), raw, &mut sig)
            .ok()
            .context("signing failed")?;
        let digest = AlgorithmIdentifierOwned {
            oid: ID_SHA_256,
            parameters: None,
        };
        let key_id = Digest::of(self.0.public_key().as_ref());
        let signer = SignerInfo {
            version: CmsVersion::V3,
            sid: SignerIdentifier::SubjectKeyIdentifier(SubjectKeyIdentifier(OctetString::new(
                key_id.0.to_vec(),
            )?)),
            digest_alg: digest.clone(),
            signed_attrs: None,
            unsigned_attrs: None,
            signature_algorithm: AlgorithmIdentifierOwned {
                oid: RSA_ENCRYPTION,
                parameters: Some(Any::null()),
            },
            signature: OctetString::new(sig)?,
        };
        let data = SignedData {
            version: CmsVersion::V3,
            digest_algorithms: SetOfVec::try_from(vec![digest])?,
            encap_content_info: EncapsulatedContentInfo {
                econtent_type: ID_DATA,
                econtent: None,
            },
            certificates: None,
            crls: None,
            signer_infos: SignerInfos(SetOfVec::try_from(vec![signer])?),
        };
        Ok(ContentInfo {
            content_type: ID_SIGNED_DATA,
            content: Any::encode_from(&data)?,
        }
        .to_der()?)
    }
}
