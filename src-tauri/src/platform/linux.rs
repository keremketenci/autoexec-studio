use std::env;
use std::path::PathBuf;

pub const GAME_PROCESS_NAME: &str = "cs2";

/// Steam's data folder: the native package, the `~/.steam/steam` link, Flatpak and Snap.
/// Returns the resolved path, so `.steam/steam` (a symlink) and its target compare equal.
pub fn steam_root() -> Option<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from)?;
    let data_home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let candidates = [
        data_home.join("Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join("snap/steam/common/.local/share/Steam"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("steamapps").is_dir())
        .map(|p| p.canonicalize().unwrap_or(p))
}
