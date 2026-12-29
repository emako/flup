use crate::Digest;
use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};
use windows::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        Foundation::HWND,
        Security::WinTrust::*,
        Storage::FileSystem::*,
        System::{Com::*, SystemInformation::OSVERSIONINFOW},
        UI::Shell::*,
    },
    core::{GUID, HSTRING, Interface, PCWSTR},
};

pub fn known(id: &GUID) -> Result<PathBuf> {
    // SHGetKnownFolderPath allocates its string with the COM task allocator.
    unsafe {
        let value = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = value.to_string();
        CoTaskMemFree(Some(value.0.cast()));
        Ok(PathBuf::from(path?))
    }
}

pub fn local() -> Result<PathBuf> {
    let path = known(&FOLDERID_LocalAppData)?;
    let root = path.ancestors().last().unwrap();
    let drive = HSTRING::from(root.as_os_str());
    let mut name = [0u16; 32];
    unsafe {
        ensure!(GetDriveTypeW(&drive) == 3, "requires a fixed local drive");
        GetVolumeInformationW(&drive, None, None, None, None, Some(&mut name))?;
    }
    ensure!(name.starts_with(&[78, 84, 70, 83, 0]), "requires NTFS");
    Ok(path)
}

pub fn build() -> Result<u32> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    unsafe {
        RtlGetVersion(&mut info).ok()?;
    }
    Ok(info.dwBuildNumber)
}

pub fn space(dir: &Path, needed: u64) -> Result<()> {
    let mut available = 0;
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(dir.as_os_str()),
            Some(&mut available),
            None,
            None,
        )?;
    }
    ensure!(
        available >= needed.saturating_add(16 << 20),
        "insufficient disk space"
    );
    Ok(())
}

pub fn shortcut(path: &Path, exe: &Path) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| -> Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap().as_os_str()))?;
            let persist: IPersistFile = link.cast()?;
            persist.Save(&HSTRING::from(path.as_os_str()), true)?;
            Ok(())
        })();
        CoUninitialize();
        result
    }
}

pub fn verify_pe(path: &Path, signer: Option<Digest>) -> Result<()> {
    let Some(pin) = signer else { return Ok(()) };
    let name = HSTRING::from(path.as_os_str());
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(name.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // The certificate is borrowed from the provider until STATEACTION_CLOSE.
    unsafe {
        let status = WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
        let found = (|| {
            if status != 0 {
                return None;
            }
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            provider.as_ref()?;
            let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
            signer.as_ref()?;
            let leaf = WTHelperGetProvCertFromChain(signer, 0)
                .as_ref()?
                .pCert
                .as_ref()?;
            if leaf.pbCertEncoded.is_null() {
                return None;
            }
            Some(Digest::of(std::slice::from_raw_parts(
                leaf.pbCertEncoded,
                leaf.cbCertEncoded as usize,
            )))
        })();
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
        ensure!(
            found == Some(pin),
            "Authenticode validation failed ({status:#x})"
        );
    }
    Ok(())
}
