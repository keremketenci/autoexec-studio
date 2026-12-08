//! Everything that depends on the operating system lives behind this module:
//! where Steam is installed and the name of the game process.
//! Windows (`windows.rs`, registry) and Linux (`linux.rs`, the usual Steam folders) are
//! implemented; other systems only work with folders chosen in the app settings.

use std::path::PathBuf;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as imp;

#[cfg(not(any(windows, target_os = "linux")))]
mod unsupported;
#[cfg(not(any(windows, target_os = "linux")))]
use unsupported as imp;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

/// A monitor and its display modes (largest first).
#[derive(Debug, Clone, serde::Serialize)]
pub struct Display {
    /// Adapter name as Windows reports it.
    pub name: String,
    pub primary: bool,
    pub current: Option<DisplayMode>,
    pub modes: Vec<DisplayMode>,
}

/// Monitors and their modes, in desktop order. Empty where the system cannot tell (the UI then
/// only offers number fields).
pub fn displays() -> Vec<Display> {
    #[cfg(windows)]
    return imp::displays();
    #[cfg(not(windows))]
    Vec::new()
}

/// Root folder of the Steam client (the one that holds `steamapps`, `userdata`, `config`).
pub fn steam_root() -> Option<PathBuf> {
    imp::steam_root()
}

/// Whether CS2 is running, `None` if the process list cannot be read (callers that guard
/// writes must treat that as running). Only reads the process list.
pub fn is_game_running() -> Option<bool> {
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    Some(
        system
            .processes()
            .values()
            .any(|p| p.name().eq_ignore_ascii_case(imp::GAME_PROCESS_NAME)),
    )
}
