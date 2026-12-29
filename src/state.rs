//! Slot decisions under the instance lock. No I/O or process launches here.
use crate::{Digest, Error, Result, json};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const MAGIC: &[u8; 8] = b"FLUPSTA1";
const MAX_RECORD: usize = 64 << 10;
const HEADER: usize = 8 + 4 + 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub tree: Digest,
    pub engine: Digest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Stable,
    Trial,
    Removing,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Record {
    pub schema: u32,
    pub install_key: Digest,
    pub generation: u64,
    pub phase: Phase,
    pub tx: Uuid,
    pub active: Pair,
    pub previous: Option<Pair>,
    pub launch_abi: u32,
    pub data_schema: u32,
}

impl Record {
    pub fn slot(&self) -> usize {
        (self.generation % 2) as usize
    }

    fn validate(&self) -> Result<()> {
        if self.schema != 1
            || self.launch_abi != 1
            || self.generation == 0
            || self.tx.is_nil()
            || self.previous.is_some_and(|p| p.tree == self.active.tree)
        {
            return Err(Error::Invalid("state record"));
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let raw = serde_json::to_vec(self)?;
        let mut out = Vec::with_capacity(HEADER + raw.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&Digest::of(&raw).0);
        out.extend_from_slice(&raw);
        Ok(out)
    }

    // Torn writes are ignorable. An intact but incompatible record must
    // block startup even if the other slot contains a usable older version.
    pub fn decode(bytes: &[u8], key: Digest, slot: usize) -> Result<Option<Self>> {
        if bytes.len() < HEADER {
            return Ok(None);
        }
        if &bytes[..8] != MAGIC {
            return Err(Error::Invalid("state magic"));
        }
        let len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        if len > MAX_RECORD {
            return Err(Error::Limit("state"));
        }
        let raw = &bytes[HEADER..];
        if raw.len() != len || Digest::of(raw).0 != bytes[12..HEADER] {
            return Ok(None);
        }
        let record: Self = json(raw, MAX_RECORD)?;
        record.validate()?;
        if record.install_key != key || record.slot() != slot {
            return Err(Error::Invalid("state key or slot"));
        }
        Ok(Some(record))
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum Decision {
    Fresh,
    Launch(Pair),
    /// Persist and read back the replacement before launching its active pair.
    Rollback {
        replacement: Record,
        quarantine: Pair,
    },
    Busy,
    Remove,
    Repair,
}

pub struct Snapshot<'a> {
    pub install_key: Digest,
    /// None means absent. Read failures must stop recovery before calling it.
    pub slots: [Option<&'a [u8]>; 2],
    pub existing_install: bool,
    pub removal_receipt: bool,
    pub candidate_stopped: bool,
}

/// can_run must check the signed tree and matching engine, plus compatibility
/// with the actual data on disk. An intact state checksum grants no trust.
pub fn recover(state: &Snapshot<'_>, can_run: impl Fn(Pair, u32) -> bool) -> Decision {
    if state.removal_receipt {
        return Decision::Remove;
    }
    let mut records = Vec::with_capacity(2);
    for (slot, bytes) in state.slots.iter().enumerate() {
        if let Some(bytes) = bytes {
            match Record::decode(bytes, state.install_key, slot) {
                Ok(Some(record)) => records.push(record),
                Ok(None) => {}
                Err(_) => return Decision::Repair,
            }
        }
    }
    records.sort_unstable_by_key(|r| r.generation);
    let Some(latest) = records.pop() else {
        return if !state.existing_install && state.slots == [None, None] {
            Decision::Fresh
        } else {
            Decision::Repair
        };
    };
    if latest.phase == Phase::Removing {
        return Decision::Remove;
    }
    if let Some(old) = records.pop() {
        let rollback = Some(latest.active) == old.previous && latest.previous.is_none();
        let consistent = match (old.phase, latest.phase) {
            (Phase::Stable, Phase::Trial) => latest.previous == Some(old.active),
            (Phase::Trial, Phase::Stable) => {
                rollback
                    || (latest.active == old.active
                        && latest.previous == old.previous
                        && latest.tx == old.tx)
            }
            (Phase::Stable, Phase::Stable) => rollback || latest.active == old.active,
            _ => false,
        };
        if latest.generation - old.generation != 1 || !consistent {
            return Decision::Repair;
        }
    }
    if latest.phase == Phase::Stable && can_run(latest.active, latest.data_schema) {
        return Decision::Launch(latest.active);
    }
    if !state.candidate_stopped {
        return Decision::Busy;
    }
    let Some(previous) = latest.previous.filter(|p| can_run(*p, latest.data_schema)) else {
        return Decision::Repair;
    };
    let Some(generation) = latest.generation.checked_add(1) else {
        return Decision::Repair;
    };
    Decision::Rollback {
        quarantine: latest.active,
        replacement: Record {
            generation,
            phase: Phase::Stable,
            active: previous,
            previous: None,
            ..latest
        },
    }
}
