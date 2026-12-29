mod process;
mod remove;
mod shell;
mod store;
mod update;
use crate::{
    Profile, archive, atomic, bounded, checked_path, hash, hex, lock, mkdir, pe, plain, platform,
};
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use flup_core::{
    Digest,
    format::WORKER,
    state::{Pair, Phase},
    trust::VerifiedManifest,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use store::{Install, pair, read, save};
use time::OffsetDateTime;
use uuid::Uuid;
use xdialog::{ProgressDialogProxy, XDialogIcon};

#[derive(Parser)]
#[command(disable_help_flag = true)]
struct Args {
    #[arg(long)]
    quiet: bool,
    #[arg(long)]
    no_launch: bool,
    #[arg(long)]
    repair: bool,
    #[arg(long)]
    log: Option<PathBuf>,
    #[arg(long)]
    maintenance: Option<String>,
    #[arg(long)]
    protocol: Option<u32>,
    #[arg(long)]
    operation: Option<String>,
    #[arg(long)]
    defer: bool,
    #[arg(long)]
    handoff: Option<Uuid>,
    #[arg(last = true)]
    args: Vec<OsString>,
}

fn text(en: &'static str, cn: &'static str, tw: &'static str, ja: &'static str) -> &'static str {
    match unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } {
        0x0404 | 0x0c04 | 0x1404 => tw,
        lang if lang & 0x3ff == 4 => cn,
        lang if lang & 0x3ff == 17 => ja,
        _ => en,
    }
}

pub struct Ui {
    progress: RefCell<Option<ProgressDialogProxy>>,
    cancel: Arc<AtomicBool>,
    last: Cell<Option<Instant>>,
}
impl Ui {
    fn new(quiet: bool, title: &str) -> Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let progress = if quiet {
            None
        } else {
            Some(xdialog::show_progress_with_callback(
                xdialog::XDialogOptions {
                    title: title.into(),
                    main_instruction: text(
                        "Preparing files",
                        "正在准备文件",
                        "正在準備檔案",
                        "ファイルを準備しています",
                    )
                    .into(),
                    message: text(
                        "Verifying package",
                        "正在验证安装包",
                        "正在驗證安裝套件",
                        "パッケージを検証しています",
                    )
                    .into(),
                    icon: XDialogIcon::Information,
                    icon_source: None,
                    buttons: vec![text("Cancel", "取消", "取消", "キャンセル").into()],
                },
                move |_, _| {
                    flag.store(true, Ordering::Release);
                    true
                },
            )?)
        };
        Ok(Self {
            progress: RefCell::new(progress),
            cancel,
            last: Cell::new(None),
        })
    }
    fn phase(&self, text: &str) {
        if let Some(p) = self.progress.borrow().as_ref() {
            let _ = p.set_text(text);
            let _ = p.set_indeterminate();
        }
        self.last.set(None);
    }
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Acquire), "Canceled");
        Ok(())
    }
    fn progress(&self, done: u64, total: u64) -> Result<()> {
        self.check()?;
        if let Some(p) = self.progress.borrow().as_ref()
            && total > 0
            && (done == total
                || self
                    .last
                    .get()
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(100)))
        {
            let _ = p.set_value(done as f32 / total as f32);
            self.last.set(Some(Instant::now()));
        }
        Ok(())
    }
    fn switching(&self) -> Result<()> {
        if let Some(p) = self.progress.take() {
            let _ = p.close();
        }
        self.check()
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        if let Some(p) = self.progress.take() {
            let _ = p.close();
        }
    }
}

fn confirm(quiet: bool, title: &str, question: &str, details: &str) -> Result<()> {
    if quiet {
        return Ok(());
    }
    let choice = xdialog::show_message(xdialog::XDialogOptions {
        title: title.into(),
        main_instruction: question.into(),
        message: details.into(),
        icon: XDialogIcon::Information,
        icon_source: None,
        buttons: vec![
            text("Cancel", "取消", "取消", "キャンセル").into(),
            text("Continue", "继续", "繼續", "続ける").into(),
        ],
    })
    .wait()?;
    ensure!(
        choice == xdialog::XDialogResult::ButtonPressed(1),
        "Canceled"
    );
    Ok(())
}

impl Install {
    fn setup(&mut self, launcher: &Path, args: &Args) -> Result<()> {
        let full = launcher.with_file_name("package.full");
        let incoming = archive::inspect_manifest(&self.profile, &full)?;
        archive::verify_file(launcher, archive::entry(&incoming, WORKER)?)?;
        let manifest = incoming.digest();
        let title = &self.profile.product;
        let note = if self.profile.signer.is_some() {
            text(
                "Install for the current user",
                "仅为当前用户安装",
                "僅為目前使用者安裝",
                "現在のユーザーにインストールします",
            )
        } else {
            text(
                "Development package without Authenticode. Only continue if you trust its source.",
                "这是未使用 Authenticode 签名的开发包，仅在信任来源时继续。",
                "這是未使用 Authenticode 簽署的開發套件，僅在信任來源時繼續。",
                "Authenticode 署名のない開発用パッケージです。信頼できる場合のみ続けてください。",
            )
        };
        confirm(
            args.quiet,
            title,
            &format!(
                "{} {title}",
                text("Install", "安装", "安裝", "インストール")
            ),
            note,
        )?;
        let ui = Ui::new(args.quiet, title)?;
        let digest = hash(File::open(&full)?)?;
        ensure!(
            incoming.value().min_windows_build <= platform::build()?,
            "unsupported Windows build"
        );
        let _guard = self.guard()?;
        ensure!(!self.receipt().try_exists()?, "uninstall pending");
        let fresh = !self.root.join("installation.json").try_exists()?;
        self.open(true)?;
        if fresh {
            atomic(&self.state("feed.json"), b"first")?;
        }
        if let Some(r) = self.latest()? {
            ensure!(r.phase != Phase::Removing, "uninstall pending");
            if r.phase == Phase::Stable && r.active != pair(&incoming)? {
                let current = self.verify(r.active)?;
                ensure!(
                    incoming
                        .value()
                        .version
                        .cmp_precedence(&current.value().version)
                        .is_gt()
                        && current.value().can_read_writes_of(incoming.value())
                        && incoming.value().can_read_writes_of(current.value()),
                    "incompatible upgrade"
                );
            }
        }
        let path = self.root.join("Launcher.exe");
        if !path.try_exists()? || args.repair {
            self.idle()?;
            atomic(&path, &bounded(launcher, 128 << 20)?)?;
        }
        ensure!(
            pe::Host::open(&path)?.meta.profile == self.profile,
            "wrong Launcher, use --repair"
        );
        let cache = self.cache(digest);
        if !cache.try_exists()? || hash(File::open(&cache)?)? != digest {
            let mut out = tempfile::NamedTempFile::new_in(self.root.join("cache"))?;
            std::io::copy(&mut File::open(&full)?, &mut out)?;
            out.as_file().sync_all()?;
            out.persist(&cache)?;
        }
        let m = self.stage(&cache, manifest, &ui, None)?;
        ui.switching()?;
        let mut old = self.latest()?;
        if old.as_ref().is_some_and(|r| r.phase == Phase::Trial) {
            if old.as_ref().unwrap().previous.is_some() {
                old = Some(self.recover()?);
            } else {
                self.idle()?;
                let failed = old.take().unwrap();
                fs::remove_file(self.state(&format!("state.{}", failed.slot())))?;
            }
        }
        if let Some(r) = &old {
            ensure!(r.phase == Phase::Stable, "uninstall pending");
            if r.active == pair(&m)? {
                self.integrate(&m)?;
                if !args.no_launch && !args.quiet {
                    self.launch(&m, &args.args)?;
                }
                return Ok(());
            }
            let current = self.verify(r.active)?;
            ensure!(
                m.value()
                    .version
                    .cmp_precedence(&current.value().version)
                    .is_gt(),
                "downgrade or conflicting version"
            );
            if args.no_launch || args.quiet {
                save(&self.state("pending.json"), &(r.generation, pair(&m)?))?;
                return Ok(());
            }
        }
        ensure!(
            fresh || old.is_some() || args.repair || self.slots()? == [None, None],
            "RepairRequired"
        );
        self.activate(
            old.as_ref(),
            &m,
            !args.no_launch && !args.quiet,
            &args.args,
            Uuid::new_v4(),
        )?;
        Ok(())
    }

    fn repair(&self, ui: &Ui) -> Result<()> {
        let r = self.latest()?.context("RepairRequired")?;
        ensure!(r.phase == Phase::Stable, "RepairRequired");
        if self.verify(r.active).is_err() {
            self.idle()?;
            for item in self.root.join("cache").read_dir()? {
                let path = item?.path();
                if path.extension().is_some_and(|e| e == "full")
                    && plain(&path)?.is_file()
                    && path.file_stem().unwrap().to_string_lossy() == hex(hash(File::open(&path)?)?)
                    && self.stage(&path, r.active.tree, ui, None).is_ok()
                {
                    break;
                }
                ui.check()?;
            }
        }
        self.integrate(&self.verify(r.active).context("RepairRequired")?)
    }

    fn run(&mut self, exe: &Path, args: &Args) -> Result<i32> {
        if exe.file_name().is_some_and(|s| s == "Installer.exe") {
            ensure!(
                args.operation.is_none() && args.protocol.is_none(),
                "bad Setup options"
            );
            if args.maintenance.as_deref() == Some("uninstall") {
                if !self.root.join("installation.json").try_exists()? {
                    return Ok(0);
                }
                let _guard = self.guard()?;
                self.open(false)?;
                confirm(
                    args.quiet,
                    &self.profile.product,
                    text(
                        "Uninstall?",
                        "确认卸载？",
                        "確認解除安裝？",
                        "アンインストールしますか？",
                    ),
                    text(
                        "Application data will be kept.",
                        "将保留应用数据。",
                        "將保留應用程式資料。",
                        "アプリのデータは保持されます。",
                    ),
                )?;
                self.remove()?;
            } else {
                ensure!(args.maintenance.is_none(), "unknown Setup operation");
                self.setup(exe, args)?;
            }
            return Ok(0);
        }
        if exe == self.clean_dir().join("Cleanup.exe")
            && args.maintenance.as_deref() == Some("cleanup")
        {
            self.cleanup()?;
            return Ok(0);
        }
        let is_launcher = exe == self.root.join("Launcher.exe");
        ensure!(
            is_launcher || (args.protocol == Some(1) && args.operation.is_some()),
            "invalid host location"
        );
        let op = if is_launcher {
            ensure!(
                args.protocol.is_none() && args.operation.is_none(),
                "worker arguments on Launcher"
            );
            args.maintenance.as_deref().unwrap_or("launch")
        } else {
            args.operation.as_deref().unwrap()
        };
        ensure!(
            matches!(
                op,
                "launch"
                    | "check"
                    | "stage"
                    | "apply"
                    | "repair"
                    | "uninstall"
                    | "status"
                    | "gc"
                    | "diagnostics"
                    | "self-test"
            ),
            "unknown operation"
        );
        if op == "self-test" && !is_launcher {
            return Ok(0);
        }
        let guard = self.guard()?;
        self.open(false)?;
        if op == "uninstall" && is_launcher {
            confirm(
                args.quiet,
                &self.profile.product,
                text(
                    "Uninstall?",
                    "确认卸载？",
                    "確認解除安裝？",
                    "アンインストールしますか？",
                ),
                text(
                    "Application data will be kept.",
                    "将保留应用数据。",
                    "將保留應用程式資料。",
                    "アプリのデータは保持されます。",
                ),
            )?;
            self.remove()?;
            return Ok(0);
        }
        ensure!(!self.receipt().try_exists()?, "uninstall pending");
        if op == "repair" && is_launcher {
            self.repair(&Ui::new(args.quiet, &self.profile.product)?)?;
            return Ok(0);
        }
        if op == "diagnostics" || op == "status" {
            let record = self.latest()?;
            let value = record.as_ref().and_then(|r| self.verify(r.active).ok());
            let info = json!({"record":record,"version":value.as_ref().map(|m|&m.value().version),"verified":value.is_some(),
                "ticket":read::<serde_json::Value>(&self.state("ticket.json")).ok(),"pending":self.state("pending.json").exists(),
                "unprobed":self.state("unprobed.json").exists()});
            if op == "diagnostics" {
                let path = self.root.join("logs/diagnostics.json");
                let log =
                    bounded(&self.root.join("logs/events.jsonl"), 2 << 20).unwrap_or_default();
                save(
                    &path,
                    &json!({"status":info,"events":String::from_utf8_lossy(&log)}),
                )?;
                println!("{}", path.display());
            } else {
                println!("{info}");
            }
            return Ok(0);
        }
        let r = self.recover()?;
        let worker = self.worker(r.active.engine);
        if op == "launch" && is_launcher {
            let pending = self.state("pending.json");
            if pending.try_exists()? {
                let (generation, target): (u64, Pair) = read(&pending)?;
                if generation == r.generation
                    && !self.state(&format!("{}.failed", hex(target.tree))).exists()
                {
                    let m = self.verify(target)?;
                    self.activate(Some(&r), &m, true, &args.args, Uuid::new_v4())?;
                    fs::remove_file(pending)?;
                    return Ok(0);
                }
                fs::remove_file(pending)?;
            }
            if self.deferred() {
                drop(guard);
                let result = Command::new(worker)
                    .args(["--protocol", "1", "--operation", "apply", "--quiet", "--"])
                    .args(&args.args)
                    .status()?;
                if result.success() || result.code() == Some(40) {
                    return Ok(result.code().unwrap());
                }
                let _guard = self.guard()?;
                let current = self.recover()?;
                self.launch(&self.verify(current.active)?, &args.args)?;
                return Ok(0);
            }
            let m = self.verify(r.active)?;
            let unprobed = self.state("unprobed.json");
            if unprobed.try_exists()? && read::<Pair>(&unprobed)? == r.active {
                let mut confirmed = r;
                confirmed.generation = confirmed
                    .generation
                    .checked_add(1)
                    .context("generation overflow")?;
                confirmed.tx = Uuid::new_v4();
                self.trial(&m, &confirmed, &args.args)
                    .context("RepairRequired")?;
                fs::remove_file(unprobed)?;
            } else {
                self.launch(&m, &args.args)?;
            }
            return Ok(0);
        }
        if is_launcher {
            drop(guard);
            let mut cmd = Command::new(worker);
            cmd.args(["--protocol", "1", "--operation", op]);
            if args.quiet {
                cmd.arg("--quiet");
            }
            if args.defer {
                cmd.arg("--defer");
            }
            if let Some(tx) = args.handoff {
                cmd.arg("--handoff").arg(tx.to_string());
            }
            let status = cmd.arg("--").args(&args.args).status()?;
            return Ok(status.code().unwrap_or(41));
        }
        ensure!(exe == worker, "StalePlan");
        if op == "gc" {
            ensure!(
                !self.state("ticket.json").exists() && !self.state("pending.json").exists(),
                "Busy"
            );
            self.idle()?;
            self.prune(&[r.active, r.previous.unwrap_or(r.active)])?;
        } else {
            ensure!(
                matches!(op, "check" | "stage" | "apply"),
                "invalid worker operation"
            );
            drop(guard);
            let ui = Ui::new(args.quiet || op == "check", &self.profile.product)?;
            ensure!(
                args.handoff.is_none() || (op == "apply" && !args.defer),
                "invalid handoff"
            );
            self.update(op, &ui, args.defer, args.handoff, &args.args)?;
        }
        Ok(0)
    }
}

fn run() -> Result<i32> {
    let args = Args::try_parse()?;
    let path = std::env::current_exe()?;
    let host = pe::Host::open(&path)?;
    platform::verify_pe(&path, host.meta.profile.signer)?;
    let mut install = Install::new(host.meta.profile.clone())?;
    let mut log = args.log.as_ref().map(File::create_new).transpose()?;
    let start = Instant::now();
    let result = install.run(&path, &args);
    if let Some(out) = log.as_mut() {
        let _ = writeln!(
            out,
            "{}",
            json!({"utc":OffsetDateTime::now_utc().unix_timestamp(),
            "installKey":install.key,"elapsedMs":start.elapsed().as_millis(),
            "result":result.as_ref().copied().unwrap_or_else(error_code)})
        );
    }
    result
}

pub fn quiet() -> bool {
    std::env::args_os()
        .skip(1)
        .take_while(|s| s != "--")
        .any(|s| s == "--quiet")
}

fn error_code(error: &anyhow::Error) -> i32 {
    if error.chain().any(|e| e.to_string() == "Canceled") {
        return 10;
    }
    match error.to_string().as_str() {
        "Busy" => 11,
        "StalePlan" => 12,
        "unsupported Windows build" => 20,
        "insufficient disk space" => 22,
        "DownloadFailed" => 23,
        "RolledBack" => 40,
        "RepairRequired" => 41,
        "ShellPending" => 42,
        "uninstall pending" => 43,
        _ if error.downcast_ref::<flup_core::Error>().is_some() => 30,
        _ => 31,
    }
}

pub fn entry() -> i32 {
    match run() {
        Ok(code) => code,
        Err(error) => {
            let msg = format!("{error:#}");
            let code = error_code(&error);
            eprintln!("{}", json!({"error":msg,"code":code}));
            if !quiet() && code != 10 {
                let _ = xdialog::show_message_error_ok(
                    "flup",
                    text(
                        "Operation failed",
                        "操作失败",
                        "操作失敗",
                        "操作に失敗しました",
                    ),
                    msg,
                );
            }
            code
        }
    }
}
