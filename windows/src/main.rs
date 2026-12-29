mod sign;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use clap::{Parser, Subcommand};
use flup::{Profile, archive, atomic, bounded, hash, hex, lock, mkdir, pe, plain, platform};
use flup_core::{
    Digest,
    format::{ARCH, File as Entry, Manifest, Shell, WORKER, valid_id, validate_path},
    planner::TrustState,
};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sign::Key;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
};
use time::OffsetDateTime;
use walkdir::WalkDir;

#[derive(Parser)]
#[command(version, about = "Build and publish flup Windows packages")]
struct Args {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Sign a publish directory and build an offline Setup
    Pack {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        version: Version,
        #[arg(long)]
        base: Option<PathBuf>,
        #[arg(long)]
        host: Option<PathBuf>,
        #[arg(long)]
        dev: bool,
    },
    /// Inspect a Setup and optionally materialize the entire signed tree
    Inspect {
        #[arg(long)]
        setup: PathBuf,
        #[arg(long)]
        verify: bool,
        #[arg(long)]
        dev: bool,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Publish immutable files first, then replace the static feed
    Publish {
        #[arg(long)]
        plan: PathBuf,
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        if_match: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    publisher_id: String,
    product_id: String,
    title: String,
    entry: String,
    channel: String,
    instance: String,
    source: String,
    manifest_key: PathBuf,
    feed_key: PathBuf,
    sequence: u64,
    expires_utc: String,
    #[serde(default)]
    desktop: bool,
    #[serde(default)]
    start_menu: bool,
    #[serde(default)]
    rollout_basis_points: Option<u16>,
    min_windows_build: u32,
    data_read: Vec<u32>,
    data_write: u32,
    signer: Option<Digest>,
    thumbprint: Option<String>,
    signtool: Option<PathBuf>,
}
impl Config {
    fn read(path: &Path) -> Result<Self> {
        let mut c: Config = toml::from_str(&fs::read_to_string(path)?)?;
        let dir = path.parent().unwrap();
        c.manifest_key = dir.join(c.manifest_key);
        c.feed_key = dir.join(c.feed_key);
        if !c.source.starts_with("https://") {
            c.source = std::path::absolute(dir.join(&c.source))?
                .to_str()
                .context("invalid source")?
                .into();
        }
        Ok(c)
    }
    fn profile(&self) -> Result<Profile> {
        let p = Profile {
            publisher: self.publisher_id.clone(),
            product: self.product_id.clone(),
            channel: self.channel.clone(),
            instance: self.instance.clone(),
            source: self.source.clone(),
            arch: ARCH.into(),
            manifest_key: Key::read(&self.manifest_key)?.public(),
            feed_key: Key::read(&self.feed_key)?.public(),
            signer: self.signer,
        };
        p.validate()?;
        Ok(p)
    }
    fn sign_pe(&self, path: &Path) -> Result<()> {
        if self.signer.is_some() {
            let tool = self.signtool.as_ref().context("missing signtool")?;
            ensure!(tool.is_absolute(), "set absolute signtool path");
            let status = Command::new(tool)
                .args([
                    "sign",
                    "/fd",
                    "SHA256",
                    "/sha1",
                    self.thumbprint.as_deref().context("missing thumbprint")?,
                ])
                .arg(path)
                .status()?;
            ensure!(status.success(), "signtool failed");
            platform::verify_pe(path, self.signer)?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Publication {
    profile: Profile,
    feed: Digest,
    full: Digest,
    delta: Option<Digest>,
}

fn object(path: &Path) -> Result<(Digest, u64)> {
    Ok((hash(File::open(path)?)?, path.metadata()?.len()))
}

fn make_entry(name: String, path: PathBuf) -> Result<(Entry, PathBuf)> {
    validate_path(&name)?;
    let (sha256, size) = object(&path)?;
    Ok((
        Entry {
            path: name,
            size,
            sha256,
        },
        path,
    ))
}

fn inspect(setup: &Path, verify: bool, dev: bool, expected: Option<&Profile>) -> Result<()> {
    let mut host = pe::Host::open(setup)?;
    let profile = host.meta.profile.clone();
    ensure!(
        profile.signer.is_some() || dev,
        "use --dev for a development Setup"
    );
    if let Some(p) = expected {
        ensure!(p == &profile, "unexpected Setup profile");
    }
    platform::verify_pe(setup, profile.signer)?;
    let h = host.header.as_ref().context("expected Setup")?;
    let manifest = h.manifest;
    let mut result = json!({"product":profile.product,"arch":profile.arch,"full":h.full,"manifest":manifest,
        "bytes":h.payload.end-h.payload.start,"authenticode":profile.signer.is_some(),"verified":verify});
    if verify {
        let tmp = tempfile::tempdir()?;
        let launcher = tmp.path().join("Launcher.exe");
        let full = tmp.path().join("package.full");
        host.extract(&launcher, &full)?;
        platform::verify_pe(&launcher, profile.signer)?;
        let m = archive::extract(&profile, &full, &tmp.path().join("test"), None, |_, _| {
            Ok(())
        })?;
        ensure!(m.digest() == manifest, "manifest mismatch");
        result["version"] = json!(m.value().version);
        result["files"] = json!(m.value().files.len());
        let app_bytes = archive::compressed_app_bytes(&full)?;
        let setup_bytes = setup.metadata()?.len();
        result["setupBytes"] = json!(setup_bytes);
        result["compressedAppBytes"] = json!(app_bytes);
        result["flupBytes"] = json!(
            setup_bytes
                .checked_sub(app_bytes)
                .context("invalid package size")?
        );
    }
    println!("{result}");
    Ok(())
}

fn pack(
    c: Config,
    input: &Path,
    out: &Path,
    version: Version,
    base: Option<&Path>,
    stub: &Path,
    dev: bool,
) -> Result<()> {
    ensure!(
        c.signer.is_some() || dev,
        "set production signing policy or explicitly select --dev"
    );
    let p = c.profile()?;
    ensure!(valid_id(&p.product), "invalid product");
    let input = input.canonicalize()?;
    let entry = format!("app/{}", c.entry);
    validate_path(&entry)?;
    ensure!(
        !c.manifest_key.canonicalize()?.starts_with(&input)
            && !c.feed_key.canonicalize()?.starts_with(&input),
        "private keys inside input"
    );
    let tmp = tempfile::tempdir()?;
    let launcher = tmp.path().join("Launcher.exe");
    let (image, _) = pe::template(
        stub,
        &pe::Metadata {
            profile: p.clone(),
            launcher: None,
        },
    )?;
    fs::write(&launcher, image)?;
    c.sign_pe(&launcher)?;
    let mut files = vec![make_entry(WORKER.into(), launcher.clone())?];
    for item in WalkDir::new(&input).follow_links(false) {
        let item = item?;
        let path = item.path();
        let meta = plain(path)?;
        if meta.is_dir() {
            continue;
        }
        ensure!(
            meta.is_file() && meta.len() <= 2 << 30 && files.len() < 50000,
            "invalid input"
        );
        let name = path
            .strip_prefix(&input)?
            .to_str()
            .context("invalid filename")?
            .replace('\\', "/");
        ensure!(
            !name.to_ascii_lowercase().ends_with(".pk8"),
            "refusing private key"
        );
        if name.to_ascii_lowercase().ends_with(".exe")
            || name.to_ascii_lowercase().ends_with(".dll")
        {
            platform::verify_pe(path, p.signer)?;
        }
        files.push(make_entry(format!("app/{name}"), path.into())?);
    }
    files.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    let raw = serde_json::to_vec(&json!({
        "schema":1,"kind":"flup-manifest","publisherId":p.publisher,"productId":p.product,
        "version":version,"channel":p.channel,"arch":ARCH,
        "minWindowsBuild":c.min_windows_build,"minLauncherAbi":1,"engineAbi":1,
        "entry":entry,"health":"ipc-v1","dataRead":c.data_read,"dataWrite":c.data_write,
        "shell":Shell{title:c.title.clone(),start_menu:c.start_menu,desktop:c.desktop},
        "files":files.iter().map(|(f,_)|f).collect::<Vec<_>>()
    }))?;
    Manifest::parse(&raw)?;
    let sig = Key::read(&c.manifest_key)?.sign(&raw)?;
    let m = p.policy(|policy| Ok(policy.verify_manifest(&raw, &sig)?))?;
    let full = tmp.path().join("package.full");
    archive::write(&full, &raw, &sig, &files, None)?;
    let (digest, size) = object(&full)?;
    let setup = tmp.path().join(format!("{}-Setup.exe", p.product));
    let bootstrap = std::env::current_exe()?.with_file_name("flup-setup.exe");
    pe::bundle(&bootstrap, p.clone(), &launcher, &full, m.digest(), &setup)?;
    c.sign_pe(&setup)?;
    inspect(&setup, true, dev, Some(&p))?;
    let mut deltas = vec![];
    let mut delta = None;
    let mut outputs = vec![full, setup];
    if let Some(previous) = base {
        let tree = tmp.path().join("previous");
        let a = archive::extract(&p, previous, &tree, None, |_, _| Ok(()))?;
        ensure!(
            version.cmp_precedence(&a.value().version).is_gt(),
            "expected earlier base"
        );
        let path = tmp.path().join("package.delta");
        archive::write(&path, &raw, &sig, &files, Some(&a))?;
        let worker = tree.join(WORKER);
        let source = archive::Base {
            manifest: &a,
            tree: &tree,
            worker: &worker,
        };
        let replay = archive::extract(
            &p,
            &path,
            &tmp.path().join("replay"),
            Some(source),
            |_, _| Ok(()),
        )?;
        ensure!(replay.digest() == m.digest(), "delta mismatch");
        let (sum, len) = object(&path)?;
        deltas.push(json!({"from":a.digest(),"to":m.digest(),"sha256":sum,"size":len}));
        delta = Some(sum);
        outputs.push(path);
    }
    let payload = serde_json::to_vec(&json!({
        "schema":1,"kind":"flup-feed","publisherId":p.publisher,"productId":p.product,"channel":p.channel,"arch":p.arch,
        "sequence":c.sequence,"expiresUtc":c.expires_utc,"releases":[{"version":version,"manifest":m.digest(),
        "full":{"sha256":digest,"size":size},"deltas":deltas,"rolloutBasisPoints":c.rollout_basis_points.unwrap_or(10000)}]
    }))?;
    let signature = Key::read(&c.feed_key)?.sign(&payload)?;
    let feed = serde_json::to_vec(
        &json!({"payload":STANDARD.encode(payload),"cms":STANDARD.encode(signature)}),
    )?;
    let signed = p.policy(|policy| Ok(policy.verify_feed(&feed)?))?;
    signed.checkpoint(TrustState::FirstUse, OffsetDateTime::now_utc())?;
    let plan = Publication {
        profile: p,
        feed: Digest::of(&feed),
        full: digest,
        delta,
    };
    for (file, data) in [
        ("feed.json", feed),
        ("publish.json", serde_json::to_vec_pretty(&plan)?),
    ] {
        let path = tmp.path().join(file);
        fs::write(&path, data)?;
        outputs.push(path);
    }
    fs::create_dir_all(out)?;
    ensure!(
        !out.canonicalize()?.starts_with(&input) && out.read_dir()?.next().is_none(),
        "output must be empty and outside input"
    );
    for path in outputs {
        fs::copy(&path, out.join(path.file_name().unwrap()))?;
    }
    Ok(())
}

fn publish(plan: &Path, root: &Path, etag: Option<String>) -> Result<()> {
    let spec: Publication = serde_json::from_slice(&bounded(plan, 65536)?)?;
    let p = &spec.profile;
    p.validate()?;
    let dir = plan.parent().unwrap();
    let feed = bounded(&dir.join("feed.json"), 4 << 20)?;
    ensure!(Digest::of(&feed) == spec.feed, "feed changed");
    let next = p.policy(|policy| Ok(policy.verify_feed(&feed)?))?;
    let [release] = next.releases() else {
        anyhow::bail!("expected a single release")
    };
    ensure!(
        release.full.sha256 == spec.full
            && release.deltas.len() == usize::from(spec.delta.is_some())
            && release.deltas.first().map(|d| d.sha256) == spec.delta,
        "publish plan differs from signed feed"
    );
    let dest = root.join(p.feed_path());
    let objects = root.join("objects/sha256");
    mkdir(&objects)?;
    mkdir(dest.parent().unwrap())?;
    let _guard = lock(&root.join(".flup-publish.lock"))?;
    let now = OffsetDateTime::now_utc();
    if dest.try_exists()? {
        let old = bounded(&dest, 4 << 20)?;
        let current = hex(Digest::of(&old));
        ensure!(
            etag.as_deref() == Some(&current),
            "feed changed, current ETag {current}"
        );
        let signed = p.policy(|policy| Ok(policy.verify_feed(&old)?))?;
        let cp = signed.checkpoint(TrustState::FirstUse, OffsetDateTime::UNIX_EPOCH)?;
        next.checkpoint(TrustState::Saved(cp), now)?;
    } else {
        ensure!(etag.is_none(), "no prior feed");
        next.checkpoint(TrustState::FirstUse, now)?;
    }
    for (name, digest) in [
        ("package.full", Some(spec.full)),
        ("package.delta", spec.delta),
    ] {
        let Some(digest) = digest else { continue };
        let path = objects.join(hex(digest));
        if !path.try_exists()? {
            let mut temp = tempfile::NamedTempFile::new_in(&objects)?;
            std::io::copy(&mut File::open(dir.join(name))?, &mut temp)?;
            temp.as_file().sync_all()?;
            ensure!(object(temp.path())?.0 == digest, "changed release object");
            temp.persist_noclobber(&path)?;
        }
        let size = if name == "package.full" {
            release.full.size
        } else {
            release.deltas[0].size
        };
        ensure!(object(&path)? == (digest, size), "stored object corrupt");
    }
    atomic(&dest, &feed)?;
    println!("{}", hex(spec.feed));
    Ok(())
}

fn main() -> Result<()> {
    match Args::parse().command {
        Action::Pack {
            config,
            input,
            output,
            version,
            base,
            host,
            dev,
        } => {
            let stub = host.unwrap_or(std::env::current_exe()?.with_file_name("flup-host.exe"));
            pack(
                Config::read(&config)?,
                &input,
                &output,
                version,
                base.as_deref(),
                &stub,
                dev,
            )
        }
        Action::Inspect {
            setup,
            verify,
            dev,
            config,
        } => {
            let p = config
                .map(|path| Config::read(&path)?.profile())
                .transpose()?;
            inspect(&setup, verify, dev, p.as_ref())
        }
        Action::Publish {
            plan,
            root,
            if_match,
        } => publish(&plan, &root, if_match),
    }
}
