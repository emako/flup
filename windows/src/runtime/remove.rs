use super::*;
use flup_core::state::Phase;
use std::{thread, time::Duration};

fn remove_file(path: &Path) -> Result<()> {
    if path.try_exists()? {
        ensure!(plain(path)?.is_file(), "unexpected directory");
        fs::remove_file(path)?;
    }
    Ok(())
}
fn empty(path: &Path) -> Result<()> {
    if path.try_exists()? && plain(path)?.is_dir() && path.read_dir()?.next().is_none() {
        fs::remove_dir(path)?;
    }
    Ok(())
}
fn digest_name(path: &Path) -> Option<Digest> {
    path.file_stem()?.to_str()?.to_owned().try_into().ok()
}

impl Install {
    pub fn remove(&self) -> Result<()> {
        let _download = lock(
            &self
                .base
                .join("locks")
                .join(format!("{}.stage", hex(self.key))),
        )?;
        self.idle()?;
        let dir = self.clean_dir();
        mkdir(&dir)?;
        let cleaner = dir.join("Cleanup.exe");
        let launcher = self.root.join("Launcher.exe");
        let content = bounded(&launcher, 128 << 20)?;
        ensure!(
            pe::Host::open(&launcher)?.meta.profile == self.profile,
            "launcher ownership"
        );
        platform::verify_pe(&launcher, self.profile.signer)?;
        atomic(&cleaner, &content)?;
        save(&self.receipt(), &self.id)?;
        if let Some(mut r) = self.latest()?
            && r.phase != Phase::Removing
        {
            r.generation = r.generation.checked_add(1).context("generation overflow")?;
            r.phase = Phase::Removing;
            self.persist(&r)?;
        }
        Command::new(cleaner)
            .args(["--maintenance", "cleanup", "--quiet"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        println!("{}", json!({"status":"removing","receipt":self.receipt()}));
        Ok(())
    }

    pub fn cleanup(&mut self) -> Result<()> {
        let mut guard = None;
        for _ in 0..100 {
            if let Ok(lock) = self.guard() {
                guard = Some(lock);
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _guard = guard.context("Busy")?;
        self.open(false)?;
        ensure!(
            read::<Uuid>(&self.receipt())? == self.id,
            "invalid removal receipt"
        );
        self.idle()?;
        let launcher = self.root.join("Launcher.exe");
        for _ in 0..100 {
            if !launcher.try_exists()? || File::options().write(true).open(&launcher).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        self.prune(&[])?;
        let cache = self.root.join("cache");
        for item in cache.read_dir()? {
            let path = item?.path();
            if matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("delta" | "full")
            ) && let Some(d) = digest_name(&path)
                && plain(&path)?.is_file()
                && hash(File::open(&path)?)? == d
            {
                remove_file(&path)?;
            }
        }
        self.remove_shell()?;
        if launcher.try_exists()? {
            ensure!(
                pe::Host::open(&launcher)?.meta.profile == self.profile,
                "changed launcher"
            );
            remove_file(&launcher)?;
        }
        for name in [
            "running.lock",
            "state.0",
            "state.1",
            "feed.json",
            "shell.json",
            "ticket.json",
            "unprobed.json",
            "pending.json",
        ] {
            remove_file(&self.state(name))?;
        }
        for item in self.root.join("state").read_dir()? {
            let p = item?.path();
            if p.extension().is_some_and(|s| s == "failed") && digest_name(&p).is_some() {
                remove_file(&p)?;
            }
        }
        remove_file(&self.root.join("logs/events.jsonl"))?;
        remove_file(&self.root.join("logs/diagnostics.json"))?;
        for name in ["cache", "state", "engines", "versions", "stage", "logs"] {
            empty(&self.root.join(name))?;
        }
        remove_file(&self.root.join("installation.json"))?;
        empty(&self.root)?;
        remove_file(&self.receipt())?;
        Ok(())
    }

    pub fn prune(&self, keep: &[flup_core::state::Pair]) -> Result<()> {
        let versions = self.root.join("versions");
        let stage = self.root.join("stage");
        for item in versions.read_dir()?.chain(stage.read_dir()?) {
            let root = item?.path();
            if !plain(&root)?.is_dir() {
                continue;
            }
            let Ok(m) = archive::read_tree(&self.profile, &root) else {
                continue;
            };
            let isolated = root.parent() == Some(stage.as_path())
                && root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| Uuid::parse_str(s).is_ok());
            if !isolated
                && (self.tree(m.digest()) != root || keep.iter().any(|p| p.tree == m.digest()))
            {
                continue;
            }
            let mut dirs = std::collections::BTreeSet::new();
            for f in &m.value().files {
                if f.path == WORKER {
                    continue;
                }
                let path = checked_path(&root, &f.path)?;
                if path.try_exists()? && archive::verify_file(&path, f).is_ok() {
                    remove_file(&path)?;
                }
                for dir in path.ancestors().skip(1).take_while(|d| *d != root) {
                    dirs.insert(dir.to_path_buf());
                }
            }
            for dir in dirs.into_iter().rev() {
                empty(&dir)?;
            }
            for name in ["manifest.p7s", "manifest.json"] {
                remove_file(&root.join(name))?;
            }
            empty(&root)?;
        }
        for item in self.root.join("engines").read_dir()? {
            let root = item?.path();
            if !plain(&root)?.is_dir() {
                continue;
            }
            let file = root.join("Worker.exe");
            if let Some(d) = digest_name(&root)
                && self.worker(d) == file
                && !keep.iter().any(|p| p.engine == d)
                && file.try_exists()?
                && plain(&file)?.is_file()
                && hash(File::open(&file)?)? == d
                && pe::Host::open(&file)?.meta.profile == self.profile
            {
                remove_file(&file)?;
                empty(&root)?;
            }
        }
        Ok(())
    }
}
