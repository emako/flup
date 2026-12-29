use super::*;
use flup_core::state::Record;
use std::{
    io::Read,
    process::{Child, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

fn response(mut pipe: impl Read) -> Result<serde_json::Value> {
    let mut len = [0; 4];
    pipe.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len);
    ensure!((1..=65536).contains(&n), "invalid frame length");
    let mut bytes = vec![0; n as usize];
    pipe.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}
fn send(child: &mut Child, message: serde_json::Value) -> Result<()> {
    let bytes = serde_json::to_vec(&message)?;
    let pipe = child.stdin.as_mut().context("missing trial pipe")?;
    pipe.write_all(&(bytes.len() as u32).to_le_bytes())?;
    pipe.write_all(&bytes)?;
    pipe.flush()?;
    Ok(())
}
impl Install {
    fn command(&self, m: &VerifiedManifest, args: &[OsString]) -> Result<Command> {
        let root = self.tree(m.digest());
        let path = checked_path(&root, &m.value().entry)?;
        let data = self.data();
        mkdir(&data)?;
        let mut app = Command::new(&path);
        app.current_dir(path.parent().unwrap())
            .args(args)
            .env("FLUP_LEASE", self.state("running.lock"))
            .env("FLUP_DATA", &data)
            .env("FLUP_LAUNCHER", self.root.join("Launcher.exe"))
            .env("FLUP_VERSION", m.value().version.to_string())
            .env_remove("FLUP_TRIAL")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Ok(app)
    }
    pub fn launch(&self, m: &VerifiedManifest, args: &[OsString]) -> Result<()> {
        self.command(m, args)?.spawn()?;
        Ok(())
    }
    pub fn trial(&self, m: &VerifiedManifest, record: &Record, args: &[OsString]) -> Result<()> {
        let mut child = self
            .command(m, args)?
            .env("FLUP_TRIAL", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut message = json!({"type":"Prepare","protocol":1,"tx":record.tx,"manifest":m.digest(),"dataSchema":record.data_schema});
        let result = (|| -> Result<()> {
            let out = child.stdout.take().context("missing response pipe")?;
            let (tx, rx) = mpsc::sync_channel(1);
            thread::spawn(move || {
                let _ = tx.send(response(out));
            });
            send(&mut child, message.clone())?;
            let ready = rx
                .recv_timeout(Duration::from_secs(30))
                .context("Ready timeout")??;
            message["type"] = json!("Ready");
            ensure!(
                ready == message && child.try_wait()?.is_none(),
                "invalid Ready response"
            );
            self.persist(record)?;
            message["type"] = json!("Commit");
            send(&mut child, message)?;
            Ok(())
        })();
        if result.is_err() {
            drop(child.stdin.take());
            for _ in 0..40 {
                if child.try_wait()?.is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            ensure!(child.try_wait()?.is_some(), "Busy");
        }
        result
    }
}
