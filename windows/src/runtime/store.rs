use super::*;
use flup_core::state::{self, Decision, Pair, Phase, Record};
use std::os::windows::fs::OpenOptionsExt;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Owner {
    profile: Profile,
    id: Uuid,
}

pub struct Install {
    pub profile: Profile,
    pub key: Digest,
    pub root: PathBuf,
    pub base: PathBuf,
    pub id: Uuid,
}

pub fn pair(m: &VerifiedManifest) -> Result<Pair> {
    Ok(Pair {
        tree: m.digest(),
        engine: archive::entry(m, WORKER)?.sha256,
    })
}

pub fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    atomic(path, &serde_json::to_vec(value)?)
}

pub fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&bounded(path, 65536)?)?)
}

impl Install {
    pub fn new(profile: Profile) -> Result<Self> {
        let local = platform::local()?;
        let base = local.join("Flup");
        mkdir(&base)?;
        let key = Digest::of(&serde_json::to_vec(&(
            &local,
            &profile.publisher,
            &profile.product,
            &profile.instance,
        ))?);
        let root = checked_path(
            &base,
            &format!(
                "apps/{}/{}/{}",
                profile.publisher, profile.product, profile.instance
            ),
        )?;
        mkdir(&base.join("locks"))?;
        Ok(Self {
            profile,
            key,
            root,
            base,
            id: Uuid::nil(),
        })
    }
    pub fn guard(&self) -> Result<File> {
        lock(
            &self
                .base
                .join("locks")
                .join(format!("{}.lock", hex(self.key))),
        )
    }
    pub fn clean_dir(&self) -> PathBuf {
        self.base.join("cleanup").join(hex(self.key))
    }
    pub fn receipt(&self) -> PathBuf {
        self.clean_dir().join("removing.json")
    }
    pub fn state(&self, name: &str) -> PathBuf {
        self.root.join("state").join(name)
    }
    pub fn tree(&self, d: Digest) -> PathBuf {
        self.root.join("versions").join(hex(d))
    }
    pub fn worker(&self, d: Digest) -> PathBuf {
        self.root.join("engines").join(hex(d)).join("Worker.exe")
    }
    pub fn cache(&self, d: Digest) -> PathBuf {
        self.root.join("cache").join(format!("{}.full", hex(d)))
    }
    pub fn data(&self) -> PathBuf {
        let p = &self.profile;
        self.base
            .parent()
            .unwrap()
            .join(&p.publisher)
            .join(&p.product)
            .join(&p.instance)
            .join("Data")
    }

    pub fn open(&mut self, create: bool) -> Result<()> {
        let owner = self.root.join("installation.json");
        if !owner.try_exists()? && create {
            mkdir(&self.root)?;
            ensure!(
                self.root.read_dir()?.next().is_none(),
                "refusing nonempty foreign root"
            );
            save(
                &owner,
                &Owner {
                    profile: self.profile.clone(),
                    id: Uuid::new_v4(),
                },
            )?;
        }
        let info: Owner = read(&owner)?;
        ensure!(
            info.profile == self.profile && !info.id.is_nil(),
            "wrong installation identity or signing policy"
        );
        self.id = info.id;
        for name in ["state", "versions", "engines", "cache", "stage", "logs"] {
            let p = checked_path(&self.root, name)?;
            if create {
                mkdir(&p)?;
            } else if p.try_exists()? {
                ensure!(plain(&p)?.is_dir(), "invalid installation");
            }
        }
        let lease = self.state("running.lock");
        if create && !lease.try_exists()? {
            File::create_new(&lease)?;
        }
        Ok(())
    }
    pub fn log(&self, op: &str, tx: Uuid, code: i32) {
        let path = self.root.join("logs/events.jsonl");
        let _ = (|| -> Result<()> {
            if path.try_exists()? && plain(&path)?.len() > 1024 * 1024 {
                fs::remove_file(&path)?;
            }
            let mut file = File::options()
                .append(true)
                .create(true)
                .custom_flags(0x00200000)
                .open(path)?;
            writeln!(
                file,
                "{}",
                json!({"utc":OffsetDateTime::now_utc().unix_timestamp(),"tx":tx,"installKey":self.key,"phase":op,"code":code,"generation":self.latest().ok().flatten().map(|r|r.generation)})
            )?;
            Ok(())
        })();
    }
    pub fn slots(&self) -> Result<[Option<Vec<u8>>; 2]> {
        let mut slots = [None, None];
        for (n, s) in slots.iter_mut().enumerate() {
            let path = self.state(&format!("state.{n}"));
            if path.try_exists()? {
                *s = Some(bounded(&path, 65536 + 44)?);
            }
        }
        Ok(slots)
    }
    pub fn latest(&self) -> Result<Option<Record>> {
        let mut latest = None;
        for (i, slot) in self.slots()?.iter().enumerate() {
            if let Some(bytes) = slot
                && let Some(r) = Record::decode(bytes, self.key, i)?
                && latest
                    .as_ref()
                    .is_none_or(|x: &Record| r.generation > x.generation)
            {
                latest = Some(r);
            }
        }
        Ok(latest)
    }
    pub fn persist(&self, r: &Record) -> Result<()> {
        let path = self.state(&format!("state.{}", r.slot()));
        let bytes = r.encode()?;
        atomic(&path, &bytes)?;
        ensure!(bounded(&path, 65536)? == bytes, "state readback failure");
        Ok(())
    }
    pub fn verify(&self, p: Pair) -> Result<VerifiedManifest> {
        let tree = checked_path(&self.root, &format!("versions/{}", hex(p.tree)))?;
        let worker = checked_path(&self.root, &format!("engines/{}/Worker.exe", hex(p.engine)))?;
        let m = archive::read_tree(&self.profile, &tree)?;
        ensure!(
            pair(&m)? == p && m.value().min_windows_build <= platform::build()?,
            "release mismatch"
        );
        archive::verify_tree(&self.profile, &m, &tree, &worker)?;
        Ok(m)
    }
    pub fn idle(&self) -> Result<()> {
        let lease = self.state("running.lock");
        if lease.try_exists()? {
            plain(&lease)?;
            File::options()
                .read(true)
                .share_mode(0)
                .open(lease)
                .context("Busy")?;
        }
        for item in self.root.join("versions").read_dir()? {
            let path = item?.path();
            if !plain(&path)?.is_dir() {
                continue;
            }
            if let Ok(m) = archive::read_tree(&self.profile, &path) {
                let exe = checked_path(&path, &m.value().entry)?;
                if exe.try_exists()? {
                    File::options().write(true).open(exe).context("Busy")?;
                }
            }
        }
        Ok(())
    }
    pub fn quarantine(&self, d: Digest) -> Result<()> {
        save(&self.state(&format!("{}.failed", hex(d))), &d)
    }
    pub fn recover(&self) -> Result<Record> {
        let slots = self.slots()?;
        let snapshot = state::Snapshot {
            slots: [slots[0].as_deref(), slots[1].as_deref()],
            install_key: self.key,
            existing_install: true,
            removal_receipt: self.receipt().try_exists()?,
            candidate_stopped: self.idle().is_ok(),
        };
        match state::recover(&snapshot, |p, s| {
            self.verify(p)
                .is_ok_and(|m| m.value().data_read.contains(&s))
        }) {
            Decision::Launch(_) => self.latest()?.context("RepairRequired"),
            Decision::Rollback {
                replacement,
                quarantine,
            } => {
                self.quarantine(quarantine.tree)?;
                self.persist(&replacement)?;
                self.log("rollback", replacement.tx, 40);
                let _ = self.integrate(&self.verify(replacement.active)?);
                Ok(replacement)
            }
            Decision::Busy => bail!("Busy"),
            _ => bail!("RepairRequired"),
        }
    }

    pub fn seal(&self, stage: &Path, m: &VerifiedManifest) -> Result<Pair> {
        let target = pair(m)?;
        ensure!(
            platform::build()? >= m.value().min_windows_build,
            "unsupported Windows build"
        );
        let tree = self.tree(target.tree);
        let worker = self.worker(target.engine);
        let entry = archive::entry(m, WORKER)?;
        let dir = worker.parent().unwrap();
        mkdir(dir)?;
        if worker.try_exists()? && archive::verify_file(&worker, entry).is_err() {
            self.idle()?;
            fs::rename(
                &worker,
                self.root.join("stage").join(Uuid::new_v4().to_string()),
            )?;
        }
        if !worker.try_exists()? {
            fs::rename(stage.join(WORKER), &worker)?;
        } else {
            fs::remove_file(stage.join(WORKER))?;
        }
        fs::remove_dir(stage.join("engine"))?;
        if tree.try_exists()? && self.verify(target).is_err() {
            self.idle()?;
            plain(&tree)?;
            fs::rename(
                &tree,
                self.root.join("stage").join(Uuid::new_v4().to_string()),
            )?;
        }
        if !tree.try_exists()? {
            fs::rename(stage, &tree)?;
        }
        self.verify(target)?;
        ensure!(
            Command::new(worker)
                .args(["--protocol", "1", "--operation", "self-test", "--quiet"])
                .status()?
                .success(),
            "Worker self-test failed"
        );
        Ok(target)
    }

    pub fn stage(
        &self,
        path: &Path,
        expected: Digest,
        ui: &Ui,
        base: Option<archive::Base<'_>>,
    ) -> Result<VerifiedManifest> {
        let tmp = tempfile::tempdir_in(self.root.join("stage"))?;
        let stage = tmp.path().join("version");
        let m = archive::extract(&self.profile, path, &stage, base, |done, total| {
            ui.progress(done, total)
        })?;
        ensure!(m.digest() == expected, "wrong release");
        ui.check()?;
        self.seal(&stage, &m)?;
        Ok(m)
    }

    pub fn activate(
        &self,
        old: Option<&Record>,
        m: &VerifiedManifest,
        launch: bool,
        args: &[OsString],
        tx: Uuid,
    ) -> Result<()> {
        self.idle()?;
        let target = pair(m)?;
        self.verify(target)?;
        if let Some(old) = old {
            let a = self.verify(old.active)?;
            ensure!(
                m.value().version.cmp_precedence(&a.value().version).is_gt()
                    && m.value().can_read_writes_of(a.value())
                    && a.value().can_read_writes_of(m.value())
                    && m.value().data_read.contains(&old.data_schema),
                "incompatible activation"
            );
            ensure!(launch, "existing installations require a trial");
        }
        let generation = self
            .latest()?
            .map_or(0, |r| r.generation)
            .checked_add(1)
            .context("generation overflow")?;
        let mut r = Record {
            schema: 1,
            install_key: self.key,
            generation,
            phase: Phase::Stable,
            tx,
            active: target,
            previous: old.map(|o| o.active),
            launch_abi: 1,
            data_schema: m.value().data_write,
        };
        if launch {
            ensure!(generation < u64::MAX, "generation overflow");
            r.phase = Phase::Trial;
            self.persist(&r)?;
            r.phase = Phase::Stable;
            r.generation += 1;
            if let Err(e) = self.trial(m, &r, args) {
                // A failed flush or lost Commit is ambiguous. Never overwrite a valid commit.
                if self.latest()?.is_some_and(|s| s.phase == Phase::Trial) {
                    self.quarantine(target.tree)?;
                    if old.is_some() {
                        let restored = self.recover()?;
                        self.launch(&self.verify(restored.active)?, args)?;
                        return Err(e.context("RolledBack"));
                    }
                    return Err(e.context("RepairRequired"));
                }
                return Err(e);
            }
        } else {
            save(&self.state("unprobed.json"), &target)?;
            self.persist(&r)?;
        }
        if launch && self.state("unprobed.json").try_exists()? {
            fs::remove_file(self.state("unprobed.json"))?;
        }
        self.integrate(m).context("ShellPending")?;
        self.log("stable", tx, 0);
        Ok(())
    }
}
