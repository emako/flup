use crate::format::{Manifest, valid_id};
use crate::trust::{Scope, VerifiedManifest};
use crate::{Digest, Error, Result};
use semver::Version;
use serde::Deserialize;
use std::{cmp::Ordering, collections::HashSet};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Feed {
    schema: u32,
    kind: String,
    publisher_id: String,
    product_id: String,
    arch: String,
    channel: String,
    sequence: u64,
    expires_utc: String,
    releases: Vec<Release>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Release {
    pub version: Version,
    pub manifest: Digest,
    pub full: Object,
    #[serde(default)]
    pub deltas: Vec<Delta>,
    rollout_basis_points: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    pub sha256: Digest,
    pub size: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delta {
    pub from: Digest,
    pub to: Digest,
    pub size: u64,
    pub sha256: Digest,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Checkpoint {
    pub scope: Scope,
    pub sequence: u64,
    pub payload: Digest,
}

pub enum TrustState<'a> {
    FirstUse,
    Saved(&'a Checkpoint),
    Damaged,
}

#[derive(Debug)]
pub struct VerifiedFeed {
    checkpoint: Checkpoint,
    expires: OffsetDateTime,
    releases: Vec<Release>,
}

pub struct Snapshot<'a> {
    pub current: &'a VerifiedManifest,
    pub installation_id: [u8; 16],
    pub quarantined: &'a HashSet<Digest>,
}

#[derive(Debug)]
pub struct Plan<'a> {
    current: &'a Manifest,
    target: &'a Release,
}

impl VerifiedFeed {
    pub(crate) fn new(mut feed: Feed, scope: &Scope, payload: Digest) -> Result<Self> {
        if feed.kind != "flup-feed" || feed.schema != 1 || feed.sequence == 0 {
            return Err(Error::Invalid("feed metadata"));
        }
        if feed.arch != crate::format::ARCH
            || feed.publisher_id != scope.publisher
            || feed.product_id != scope.product
            || feed.channel != scope.channel
            || ![&feed.publisher_id, &feed.product_id, &feed.channel]
                .into_iter()
                .all(|s| valid_id(s))
        {
            return Err(Error::Identity);
        }
        let expires = OffsetDateTime::parse(&feed.expires_utc, &Rfc3339)
            .map_err(|_| Error::Invalid("expiration"))?;
        if !feed.expires_utc.ends_with('Z') {
            return Err(Error::Invalid("UTC expiration"));
        }
        feed.releases
            .sort_unstable_by(|a, b| a.version.cmp_precedence(&b.version));
        if feed
            .releases
            .windows(2)
            .any(|w| w[0].version.cmp_precedence(&w[1].version).is_eq())
        {
            return Err(Error::Invalid("duplicate release precedence"));
        }
        let mut seen = HashSet::new();
        for r in &feed.releases {
            if !seen.insert(r.manifest)
                || r.rollout_basis_points > 10000
                || !(1..=u32::MAX as u64).contains(&r.full.size)
                || r.deltas
                    .iter()
                    .any(|d| d.from == d.to || d.to != r.manifest || d.size == 0)
            {
                return Err(Error::Invalid("release"));
            }
        }
        Ok(Self {
            checkpoint: Checkpoint {
                scope: scope.clone(),
                sequence: feed.sequence,
                payload,
            },
            expires,
            releases: feed.releases,
        })
    }

    pub fn releases(&self) -> &[Release] {
        &self.releases
    }

    /// Persist this value under the feed lock before passing it to plan().
    pub fn checkpoint(&self, prior: TrustState<'_>, now: OffsetDateTime) -> Result<&Checkpoint> {
        if now >= self.expires {
            return Err(Error::Expired);
        }
        let next = &self.checkpoint;
        match prior {
            TrustState::FirstUse => Ok(next),
            TrustState::Saved(old)
                if old.scope == next.scope
                    && old.sequence != 0
                    && (old.sequence < next.sequence || old == next) =>
            {
                Ok(next)
            }
            _ => Err(Error::Replay),
        }
    }

    /// V1 always selects a Full object. None means keep the installed release.
    pub fn plan<'a>(
        &'a self,
        saved: &Checkpoint,
        now: OffsetDateTime,
        local: &Snapshot<'a>,
    ) -> Result<Option<Plan<'a>>> {
        if saved != &self.checkpoint {
            return Err(Error::Replay);
        }
        if now >= self.expires {
            return Err(Error::Expired);
        }
        let current = local.current.value();
        if current.product_id != saved.scope.product
            || current.publisher_id != saved.scope.publisher
            || current.channel != saved.scope.channel
        {
            return Err(Error::Identity);
        }
        let mut selected = None;
        for release in &self.releases {
            match release.version.cmp_precedence(&current.version) {
                Ordering::Equal
                    if release.manifest != local.current.digest()
                        || release.version != current.version =>
                {
                    return Err(Error::Mismatch);
                }
                Ordering::Less | Ordering::Greater
                    if release.manifest == local.current.digest() =>
                {
                    return Err(Error::Mismatch);
                }
                Ordering::Greater
                    if !local.quarantined.contains(&release.manifest)
                        && bucket(&local.installation_id, release.manifest)
                            < release.rollout_basis_points =>
                {
                    selected = Some(Plan {
                        current,
                        target: release,
                    });
                }
                _ => {}
            }
        }
        Ok(selected)
    }
}

fn bucket(id: &[u8; 16], target: Digest) -> u16 {
    let mut input = [0; 48];
    input[..16].copy_from_slice(id);
    input[16..].copy_from_slice(&target.0);
    let hash = Digest::of(&input);
    (u64::from_be_bytes(hash.0[..8].try_into().unwrap()) % 10000) as u16
}

impl Plan<'_> {
    pub fn delta(&self, from: Digest) -> Option<&Delta> {
        self.target
            .deltas
            .iter()
            .filter(|d| {
                d.from == from
                    && d.size < self.target.full.size
                    && d.size * 10 < self.target.full.size * 7
            })
            .min_by_key(|d| d.size)
    }
    pub fn target(&self) -> &Release {
        self.target
    }

    pub fn check_manifest(&self, candidate: &VerifiedManifest, windows_build: u32) -> Result<()> {
        let m = candidate.value();
        if m.product_id != self.current.product_id
            || m.publisher_id != self.current.publisher_id
            || m.channel != self.current.channel
            || m.version != self.target.version
            || candidate.digest() != self.target.manifest
        {
            return Err(Error::Mismatch);
        }
        if m.min_windows_build > windows_build {
            return Err(Error::Invalid("Windows build"));
        }
        if !self.current.can_read_writes_of(m) || !m.can_read_writes_of(self.current) {
            return Err(Error::Invalid("rollback data compatibility"));
        }
        Ok(())
    }
}
