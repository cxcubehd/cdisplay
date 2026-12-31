//! A low-latency viewer for capture cards.

#![windows_subsystem = "windows"]

mod audio;
mod capture;
mod devices;
mod fullscreen;
mod inputs;
mod render;
mod settings;
mod source;
mod surface;
mod viewer;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_LITE, MFStartup};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{Result, w};
use windows_reactor::App;

fn main() -> Result<()> {
    if is_running() {
        return Ok(());
    }
    unsafe {
        // Lets every thread use COM without setting it up first.
        CoIncrementMTAUsage()?;
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
    }
    App::run_application::<inputs::Inputs>(())
}

/// Whether cdisplay is open already. A second copy would compete with the first for the devices.
fn is_running() -> bool {
    unsafe {
        _ = CreateMutexW(None, false, w!("cdisplay"));
        GetLastError() == ERROR_ALREADY_EXISTS
    }
}

/// The path of the app's icon, which ships next to the executable.
fn icon() -> String {
    let app = std::env::current_exe().expect("the app runs from a file");
    app.with_file_name("cdisplay.ico").to_string_lossy().into_owned()
}

/// A menu label with room for a check mark in front. Menu items can't be checked themselves.
fn checked(on: bool, label: &str) -> String {
    let mark = if on { '\u{2713}' } else { '\u{2003}' };
    format!("{mark}\u{2002}{label}")
}
