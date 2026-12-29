use super::*;
use flup_core::state::Record;
use flup_core::{
    format::MAX_FEED,
    planner::{Snapshot, TrustState, VerifiedFeed},
};
use std::{collections::HashSet, io::Read, time::Duration};

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Ticket {
    install: Uuid,
    generation: u64,
    sequence: u64,
    payload: Digest,
    target: Digest,
    tx: Uuid,
    deferred: bool,
}

struct Response {
    reader: Box<dyn Read>,
    etag: Option<String>,
    resumed: bool,
}

fn stream(profile: &Profile, relative: &str, resume: Option<(&str, u64, u64)>) -> Result<Response> {
    if profile.source.starts_with("https://") {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(300)))
            .build();
        let url = format!("{}/{}", profile.source.trim_end_matches('/'), relative);
        let mut request = ureq::Agent::new_with_config(config)
            .get(&url)
            .header("Accept-Encoding", "identity");
        if let Some((tag, start, _)) = resume {
            request = request
                .header("Range", format!("bytes={start}-"))
                .header("If-Range", tag);
        }
        let response = request.call()?;
        let headers = response.headers();
        let etag = headers
            .get("etag")
            .and_then(|h| h.to_str().ok())
            .filter(|s| s.len() > 2 && s.starts_with('"') && s.ends_with('"'))
            .map(str::to_owned);
        let resumed = response.status() == 206;
        if resumed {
            let (tag, start, total) = resume.context("unrequested range")?;
            let range = format!("bytes {start}-{}/{total}", total - 1);
            ensure!(
                etag.as_deref() == Some(tag)
                    && headers
                        .get("content-range")
                        .is_some_and(|h| h == range.as_str()),
                "invalid resume"
            );
        } else {
            ensure!(response.status() == 200, "unexpected response");
        }
        Ok(Response {
            reader: Box::new(response.into_body().into_reader()),
            etag,
            resumed,
        })
    } else {
        Ok(Response {
            reader: Box::new(File::open(checked_path(
                Path::new(&profile.source),
                relative,
            )?)?),
            etag: None,
            resumed: false,
        })
    }
}

impl Install {
    fn accept(&self, bytes: &[u8]) -> Result<VerifiedFeed> {
        let p = &self.profile;
        let feed = p.policy(|policy| Ok(policy.verify_feed(bytes)?))?;
        let path = self.state("feed.json");
        let old = bounded(&path, MAX_FEED).context("missing trust state")?;
        let prior = if old == b"first" {
            None
        } else {
            Some(p.policy(|policy| Ok(policy.verify_feed(&old)?))?)
        };
        let state = match &prior {
            Some(old) => {
                TrustState::Saved(old.checkpoint(TrustState::FirstUse, OffsetDateTime::UNIX_EPOCH)?)
            }
            None => TrustState::FirstUse,
        };
        feed.checkpoint(state, OffsetDateTime::now_utc())?;
        if bytes != old {
            atomic(&path, bytes)?;
            ensure!(bounded(&path, MAX_FEED)? == bytes, "trust readback failed");
        }
        Ok(feed)
    }

    fn fetch(&self, d: Digest, size: u64, ext: &str, ui: &Ui) -> Result<PathBuf> {
        let dir = self.root.join("cache");
        let dest = dir.join(format!("{}.{ext}", hex(d)));
        if dest.try_exists()? && plain(&dest)?.len() == size && hash(File::open(&dest)?)? == d {
            return Ok(dest);
        }
        platform::space(&dir, size)?;
        let relative = format!("objects/sha256/{}", hex(d));
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        let mut buf = [0; 65536];
        let mut done = 0;
        let mut etag: Option<String> = None;
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(250 * attempt));
            }
            ui.check()?;
            let resume = etag
                .as_deref()
                .filter(|_| done > 0 && done < size)
                .map(|tag| (tag, done, size));
            let mut response = match stream(&self.profile, &relative, resume) {
                Ok(r) => r,
                Err(_) if attempt < 2 => continue,
                Err(e) => return Err(e),
            };
            if !response.resumed && done > 0 {
                use std::io::Seek;
                tmp.as_file().set_len(0)?;
                tmp.rewind()?;
                done = 0;
            }
            etag = response.etag;
            loop {
                ui.progress(done, size)?;
                let n = match response.reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(_) if done < size && attempt < 2 => break,
                    Err(e) => return Err(e.into()),
                };
                done += n as u64;
                ensure!(done <= size, "oversized object");
                tmp.write_all(&buf[..n])?;
            }
            if done == size {
                break;
            }
        }
        tmp.as_file().sync_all()?;
        ensure!(
            done == size && hash(File::open(tmp.path())?)? == d,
            "bad download"
        );
        tmp.persist(&dest)?;
        Ok(dest)
    }

    pub fn update(
        &mut self,
        op: &str,
        ui: &Ui,
        defer: bool,
        handoff: Option<Uuid>,
        args: &[OsString],
    ) -> Result<()> {
        let mut bytes = Vec::new();
        stream(&self.profile, &self.profile.feed_path(), None)
            .context("DownloadFailed")?
            .reader
            .take(MAX_FEED as u64 + 1)
            .read_to_end(&mut bytes)?;
        let guard = self.guard()?;
        self.open(false)?;
        let old = self.recover()?;
        let current = self.verify(old.active)?;
        let feed = self.accept(&bytes)?;
        let mut quarantined = HashSet::new();
        for item in self.root.join("state").read_dir()? {
            let path = item?.path();
            if path.extension().is_some_and(|e| e == "failed") {
                quarantined.insert(read::<Digest>(&path)?);
            }
        }
        let now = OffsetDateTime::now_utc();
        let checkpoint = feed.checkpoint(TrustState::FirstUse, now)?;
        let snapshot = Snapshot {
            current: &current,
            installation_id: *self.id.as_bytes(),
            quarantined: &quarantined,
        };
        let Some(plan) = feed.plan(checkpoint, now, &snapshot)? else {
            ensure!(op != "apply", "StalePlan");
            println!(
                "{}",
                json!({"status":"current","version":current.value().version})
            );
            return Ok(());
        };
        let release = plan.target();
        if op == "check" {
            println!(
                "{}",
                json!({"status":"available","version":release.version,"manifest":release.manifest,"bytes":release.full.size})
            );
            return Ok(());
        }
        let ticket_path = self.state("ticket.json");
        let mut ticket = Ticket {
            install: self.id,
            generation: old.generation,
            sequence: checkpoint.sequence,
            payload: checkpoint.payload,
            target: release.manifest,
            tx: Uuid::new_v4(),
            deferred: defer,
        };
        if op == "stage" {
            let _download = lock(
                &self
                    .base
                    .join("locks")
                    .join(format!("{}.stage", hex(self.key))),
            )?;
            drop(guard);
            let delta = plan.delta(old.active.tree);
            let mut use_delta = false;
            let mut download = None;
            if let Some(d) = delta
                && let Ok(path) = self.fetch(d.sha256, d.size, "delta", ui)
            {
                download = Some(path);
                use_delta = true;
            }
            ui.check()?;
            let full = || self.fetch(release.full.sha256, release.full.size, "full", ui);
            let path = match download {
                Some(path) => path,
                None => full().context("DownloadFailed")?,
            };
            let _guard = self.guard()?;
            self.revalidate(&ticket, &bytes)?;
            ui.phase(text(
                "Verifying files",
                "正在校验文件",
                "正在驗證檔案",
                "ファイルを検証しています",
            ));
            let manifest = if use_delta {
                let tree = self.tree(old.active.tree);
                let worker = self.worker(old.active.engine);
                let base = archive::Base {
                    manifest: &current,
                    tree: &tree,
                    worker: &worker,
                };
                match self.stage(&path, ticket.target, ui, Some(base)) {
                    Ok(m) => m,
                    Err(_) => {
                        ui.check()?;
                        use_delta = false;
                        self.stage(&full()?, ticket.target, ui, None)?
                    }
                }
            } else {
                self.stage(&path, ticket.target, ui, None)?
            };
            plan.check_manifest(&manifest, platform::build()?)?;
            feed.checkpoint(TrustState::Saved(checkpoint), OffsetDateTime::now_utc())?;
            save(&ticket_path, &ticket)?;
            self.log("staged", ticket.tx, 0);
            println!(
                "{}",
                json!({"status":"staged","tx":ticket.tx,"delta":use_delta,"version":release.version})
            );
            return Ok(());
        }
        let stored: Ticket = read(&ticket_path).context("StalePlan")?;
        ticket.tx = stored.tx;
        ticket.deferred = stored.deferred;
        ensure!(stored == ticket, "StalePlan");
        let manifest = archive::read_tree(&self.profile, &self.tree(ticket.target))?;
        plan.check_manifest(&manifest, platform::build()?)?;
        self.verify(pair(&manifest)?)?;
        if defer {
            ticket.deferred = true;
            save(&ticket_path, &ticket)?;
            return Ok(());
        }
        if let Some(tx) = handoff {
            ensure!(tx == ticket.tx, "StalePlan");
            let mut out = std::io::stdout().lock();
            writeln!(out, "{}", json!({"status":"accepted","tx":tx}))?;
            out.flush()?;
            drop(out);
            let deadline = Instant::now() + Duration::from_secs(60);
            while self.idle().is_err() {
                ensure!(Instant::now() < deadline, "Busy");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        self.idle()?;
        ui.switching()?;
        feed.checkpoint(TrustState::Saved(checkpoint), OffsetDateTime::now_utc())?;
        let result = self.activate(Some(&old), &manifest, true, args, ticket.tx);
        if self
            .latest()?
            .is_some_and(|s| s.generation != ticket.generation)
        {
            fs::remove_file(ticket_path)?;
        }
        result?;
        if handoff.is_none() {
            println!("{}", json!({"status":"active","version":release.version}));
        }
        Ok(())
    }

    fn revalidate(&self, t: &Ticket, raw: &[u8]) -> Result<()> {
        let owner: serde_json::Value = read(&self.root.join("installation.json"))?;
        let old: Record = self.recover()?;
        ensure!(
            owner["id"] == json!(t.install)
                && old.generation == t.generation
                && bounded(&self.state("feed.json"), MAX_FEED)? == raw,
            "StalePlan"
        );
        Ok(())
    }

    pub fn deferred(&self) -> bool {
        read::<Ticket>(&self.state("ticket.json")).is_ok_and(|t| t.deferred)
    }
}
