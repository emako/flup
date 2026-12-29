use super::*;
use std::collections::BTreeMap;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE},
};

impl Install {
    fn uninstall_key(&self) -> String {
        format!(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\flup-{}",
            hex(self.key)
        )
    }
    fn links(&self) -> Result<[(String, PathBuf); 2]> {
        let p = &self.profile;
        let name = if p.instance == "main" {
            format!("{}.lnk", p.product)
        } else {
            format!("{}-{}.lnk", p.product, p.instance)
        };
        Ok([
            (
                "start".into(),
                platform::known(&FOLDERID_Programs)?.join(&name),
            ),
            (
                "desktop".into(),
                platform::known(&FOLDERID_Desktop)?.join(&name),
            ),
        ])
    }

    pub fn integrate(&self, m: &VerifiedManifest) -> Result<()> {
        let launcher = self.root.join("Launcher.exe");
        let key = self.uninstall_key();
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let cmd = format!("\"{}\" --maintenance uninstall", launcher.display());
        let (reg, disposition) = hkcu.create_subkey(&key)?;
        if disposition == winreg::enums::REG_OPENED_EXISTING_KEY {
            ensure!(
                reg.get_value::<String, _>("FlupId")? == self.id.to_string(),
                "foreign uninstall key"
            );
        }
        reg.set_value("FlupId", &self.id.to_string())?;
        let shell = &m.value().shell;
        reg.set_value("DisplayName", &shell.title)?;
        reg.set_value("Publisher", &self.profile.publisher)?;
        reg.set_value("DisplayVersion", &m.value().version.to_string())?;
        reg.set_value("DisplayIcon", &launcher.to_string_lossy().to_string())?;
        reg.set_value("InstallLocation", &self.root.to_string_lossy().to_string())?;
        reg.set_value("UninstallString", &cmd)?;
        reg.set_value("QuietUninstallString", &format!("{cmd} --quiet"))?;
        let bytes: u64 = m.value().files.iter().map(|f| f.size).sum();
        reg.set_value("EstimatedSize", &(bytes.div_ceil(1024) as u32))?;
        let state = self.state("shell.json");
        let mut created: BTreeMap<String, Digest> = if state.try_exists()? {
            read(&state)?
        } else {
            Default::default()
        };
        for ((kind, path), enabled) in self
            .links()?
            .into_iter()
            .zip([shell.start_menu, shell.desktop])
        {
            if enabled && !created.contains_key(&kind) && !path.try_exists()? {
                let dir = tempfile::tempdir_in(path.parent().unwrap())?;
                let temp = dir.path().join("new.lnk");
                platform::shortcut(&temp, &launcher)?;
                let sum = hash(File::open(&temp)?)?;
                let mut out = File::create_new(&path)?;
                std::io::copy(&mut File::open(&temp)?, &mut out)?;
                out.sync_all()?;
                created.insert(kind, sum);
                save(&state, &created)?;
            }
        }
        save(&state, &created)
    }

    pub fn remove_shell(&self) -> Result<()> {
        let state = self.state("shell.json");
        if state.try_exists()? {
            let links: BTreeMap<String, Digest> = read(&state)?;
            for (kind, path) in self.links()? {
                if let Some(d) = links.get(&kind)
                    && path.try_exists()?
                    && plain(&path)?.is_file()
                    && hash(File::open(&path)?)? == *d
                {
                    fs::remove_file(path)?;
                }
            }
        }
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let key = self.uninstall_key();
        match root.open_subkey_with_flags(&key, KEY_READ | KEY_WRITE) {
            Ok(reg) if reg.get_value::<String, _>("FlupId").ok() == Some(self.id.to_string()) => {
                drop(reg);
                root.delete_subkey(&key)?;
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => (),
        }
        Ok(())
    }
}
