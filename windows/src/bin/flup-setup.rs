#![windows_subsystem = "windows"]

use anyhow::{Context, Result};
use flup::{pe, platform};
use std::{env, fs::File, os::windows::fs::OpenOptionsExt, process::Command};
use windows::{
    Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    core::{HSTRING, w},
};

#[used]
#[unsafe(link_section = ".flup")]
static STUB: [u8; pe::SECTION] = pe::stub(b"FLUPBOOT");

fn run() -> Result<i32> {
    let path = env::current_exe()?;
    let mut host = pe::Host::open(&path)?;
    let signer = host.meta.profile.signer;
    platform::verify_pe(&path, signer)?;
    let tmp = tempfile::tempdir()?;
    let installer = tmp.path().join("Installer.exe");
    let full = tmp.path().join("package.full");
    host.extract(&installer, &full)?;
    // Keep both files read-only until the child has finished using them.
    let read_lock = |p: &std::path::Path| File::options().read(true).share_mode(1).open(p);
    let _image = read_lock(&installer)?;
    let _package = read_lock(&full)?;
    platform::verify_pe(&installer, signer)?;
    Command::new(&installer)
        .args(env::args_os().skip(1))
        .status()?
        .code()
        .context("installer terminated")
}

fn main() {
    std::hint::black_box(&STUB);
    let code = run().unwrap_or_else(|err| {
        eprintln!("{err:#}");
        if !flup::runtime::quiet() {
            unsafe {
                let _ = MessageBoxW(
                    None,
                    &HSTRING::from(format!("{err:#}")),
                    w!("flup Setup"),
                    MB_ICONERROR,
                );
            }
        }
        31
    });
    std::process::exit(code);
}
