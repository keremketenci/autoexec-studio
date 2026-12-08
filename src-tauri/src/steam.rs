//! Finds the CS2 install, the Steam accounts that have CS2 settings, and the game version.
//! OS-specific lookups (Steam root folder) go through `crate::platform`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::keyvalues;
use crate::platform;

pub const CS2_APP_ID: &str = "730";
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;
const GAME_FOLDER: &str = "Counter-Strike Global Offensive";
/// Per-account convars file; its modification time picks the default account.
pub const USER_CONVARS_FILE: &str = "cs2_user_convars_0_slot0.vcfg";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// 32-bit account id, the folder name under `userdata`.
    pub account_id: u32,
    pub steam_id64: String,
    /// Display name from `loginusers.vdf`, if the account ever logged in on this PC.
    pub persona_name: Option<String>,
    /// `<Steam>\userdata\<accountId>\730\local\cfg`
    pub cfg_dir: PathBuf,
    /// Last write of `cs2_user_convars_0_slot0.vcfg` in milliseconds since the Unix epoch.
    pub last_saved_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameVersion {
    /// `buildid` from `appmanifest_730.acf`.
    pub build_id: Option<String>,
    /// `StateFlags` from the manifest; 4 means fully installed.
    pub state_flags: Option<u32>,
    /// `ClientVersion` from `game\csgo\steam.inf`.
    pub client_version: Option<String>,
    /// `PatchVersion` from `game\csgo\steam.inf`.
    pub patch_version: Option<String>,
}

/// Folders chosen in the app settings when automatic detection fails or picks the wrong one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathOverrides {
    /// Steam folder (has `userdata`, `config`, `steamapps`).
    #[serde(default)]
    pub steam_root: Option<PathBuf>,
    /// The `Counter-Strike Global Offensive` folder.
    #[serde(default)]
    pub game_dir: Option<PathBuf>,
}

static OVERRIDES: RwLock<PathOverrides> = RwLock::new(PathOverrides {
    steam_root: None,
    game_dir: None,
});

pub fn overrides() -> PathOverrides {
    OVERRIDES.read().map(|o| o.clone()).unwrap_or_default()
}

pub fn set_overrides(overrides: PathOverrides) {
    if let Ok(mut o) = OVERRIDES.write() {
        *o = overrides;
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub steam_root: PathBuf,
    /// Steam library folder that holds CS2.
    pub library: PathBuf,
    /// `<library>\steamapps\common\Counter-Strike Global Offensive`
    pub game_dir: PathBuf,
    /// `<game_dir>\game\csgo\cfg`, where the generated cfg files go.
    pub cfg_dir: PathBuf,
    pub version: GameVersion,
    /// Accounts sorted by last save, newest first. The first one is the default.
    pub accounts: Vec<Account>,
    /// Folders set by hand in the app settings (the rest was detected).
    pub overrides: PathOverrides,
}

/// Library folders listed in `steamapps\libraryfolders.vdf`, plus the Steam root itself.
pub fn library_folders(steam_root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam_root.to_path_buf()];
    let file = steam_root.join("steamapps").join("libraryfolders.vdf");
    let doc = read_kv(&file);
    let entries = doc
        .as_ref()
        .and_then(|d| d.get("libraryfolders"))
        .map(|r| r.entries())
        .unwrap_or_default();
    for (_, lib) in entries {
        if let Some(p) = lib.get("path").and_then(|p| p.as_str()) {
            let p = PathBuf::from(p);
            if !libs.iter().any(|l| same_path(l, &p)) {
                libs.push(p);
            }
        }
    }
    libs
}

/// The library that has `appmanifest_730.acf` and the CS2 game folder.
pub fn find_cs2_library(libraries: &[PathBuf]) -> Option<PathBuf> {
    libraries
        .iter()
        .find(|lib| {
            let apps = lib.join("steamapps");
            apps.join(format!("appmanifest_{CS2_APP_ID}.acf")).is_file()
                && apps.join("common").join(GAME_FOLDER).is_dir()
        })
        .cloned()
}

pub fn read_game_version(library: &Path, game_dir: &Path) -> GameVersion {
    let manifest = read_kv(
        &library
            .join("steamapps")
            .join(format!("appmanifest_{CS2_APP_ID}.acf")),
    );
    let field = |k: &str| {
        manifest
            .as_ref()
            .and_then(|m| m.path(&["AppState", k]))
            .and_then(|v| v.as_str())
    };

    let inf = fs::read_to_string(game_dir.join("game").join("csgo").join("steam.inf"))
        .unwrap_or_default();
    let inf_field = |k: &str| parse_steam_inf(&inf, k);

    GameVersion {
        build_id: field("buildid").map(str::to_owned),
        state_flags: field("StateFlags").and_then(|s| s.parse().ok()),
        client_version: inf_field("ClientVersion"),
        patch_version: inf_field("PatchVersion"),
    }
}

fn parse_steam_inf(content: &str, key: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case(key)
            .then(|| v.trim().to_owned())
    })
}

pub fn account_id_from_steam_id64(id: u64) -> Option<u32> {
    id.checked_sub(STEAM_ID64_BASE)
        .and_then(|v| u32::try_from(v).ok())
}

/// Accounts under `userdata` that have a CS2 cfg folder, newest save first.
pub fn find_accounts(steam_root: &Path) -> Vec<Account> {
    let personas = read_kv(&steam_root.join("config").join("loginusers.vdf"))
        .and_then(|doc| doc.get("users").cloned())
        .map(|users| {
            users
                .entries()
                .iter()
                .filter_map(|(id, user)| {
                    let account = account_id_from_steam_id64(id.parse().ok()?)?;
                    let name = user.get("PersonaName")?.as_str()?.to_owned();
                    Some((account, name))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let Ok(entries) = fs::read_dir(steam_root.join("userdata")) else {
        return Vec::new();
    };
    let mut accounts: Vec<Account> = entries
        .flatten()
        .filter_map(|entry| {
            let account_id: u32 = entry.file_name().to_str()?.parse().ok()?;
            if account_id == 0 {
                return None;
            }
            let cfg_dir = entry.path().join(CS2_APP_ID).join("local").join("cfg");
            if !cfg_dir.is_dir() {
                return None;
            }
            let last_saved_ms = fs::metadata(cfg_dir.join(USER_CONVARS_FILE))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64);
            Some(Account {
                account_id,
                steam_id64: (u64::from(account_id) + STEAM_ID64_BASE).to_string(),
                persona_name: personas
                    .iter()
                    .find(|(id, _)| *id == account_id)
                    .map(|(_, n)| n.clone()),
                cfg_dir,
                last_saved_ms,
            })
        })
        .collect();
    accounts.sort_by_key(|a| std::cmp::Reverse(a.last_saved_ms));
    accounts
}

pub fn detect() -> Result<Environment, String> {
    detect_with(&overrides())
}

/// `<library>` of a `<library>/steamapps/common/<game>` folder.
fn library_of(game_dir: &Path) -> Option<PathBuf> {
    let common = game_dir.parent()?;
    let steamapps = common.parent()?;
    let named = |p: &Path, name: &str| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    };
    (named(common, "common") && named(steamapps, "steamapps"))
        .then(|| steamapps.parent().map(Path::to_path_buf))
        .flatten()
}

/// Checks a hand-picked game folder.
pub fn check_game_dir(dir: &Path) -> Result<(), String> {
    if dir.join("game").join("csgo").join("cfg").is_dir() {
        Ok(())
    } else {
        Err(format!(
            "{} is not the CS2 folder (it has no game/csgo/cfg); choose the \"{GAME_FOLDER}\" folder",
            dir.display()
        ))
    }
}

/// Checks a hand-picked Steam folder.
pub fn check_steam_root(dir: &Path) -> Result<(), String> {
    if dir.join("userdata").is_dir() {
        Ok(())
    } else {
        Err(format!(
            "{} is not the Steam folder (it has no userdata folder)",
            dir.display()
        ))
    }
}

pub fn detect_with(overrides: &PathOverrides) -> Result<Environment, String> {
    // A chosen game folder inside the Steam folder also gives the Steam folder
    let picked_library = overrides.game_dir.as_deref().and_then(library_of);
    let steam_root = match &overrides.steam_root {
        Some(root) => {
            check_steam_root(root)?;
            root.clone()
        }
        None => platform::steam_root()
            .or_else(|| {
                picked_library
                    .clone()
                    .filter(|l| l.join("userdata").is_dir())
            })
            .ok_or("Steam installation not found: choose the Steam folder in the settings")?,
    };
    let (library, game_dir) = match &overrides.game_dir {
        Some(dir) => {
            check_game_dir(dir)?;
            (picked_library.unwrap_or_else(|| dir.clone()), dir.clone())
        }
        None => {
            let libraries = library_folders(&steam_root);
            let library = find_cs2_library(&libraries).ok_or(
                "Counter-Strike 2 was not found in any Steam library: choose its folder in the settings",
            )?;
            let game_dir = library.join("steamapps").join("common").join(GAME_FOLDER);
            (library, game_dir)
        }
    };
    let cfg_dir = game_dir.join("game").join("csgo").join("cfg");
    let version = read_game_version(&library, &game_dir);
    let accounts = find_accounts(&steam_root);
    Ok(Environment {
        steam_root,
        library,
        game_dir,
        cfg_dir,
        version,
        accounts,
        overrides: overrides.clone(),
    })
}

fn read_kv(path: &Path) -> Option<keyvalues::Value> {
    let text = fs::read_to_string(path).ok()?;
    keyvalues::parse(&text).ok()
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .replace('/', "\\")
        .eq_ignore_ascii_case(&b.to_string_lossy().replace('/', "\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_steam_id64() {
        assert_eq!(account_id_from_steam_id64(76_561_197_960_265_729), Some(1));
        assert_eq!(account_id_from_steam_id64(5), None);
    }

    #[test]
    fn reads_steam_inf() {
        let inf = "ClientVersion=2000951\r\nPatchVersion=1.42.0.1\r\n";
        assert_eq!(
            parse_steam_inf(inf, "ClientVersion").as_deref(),
            Some("2000951")
        );
        assert_eq!(
            parse_steam_inf(inf, "patchversion").as_deref(),
            Some("1.42.0.1")
        );
        assert_eq!(parse_steam_inf(inf, "Missing"), None);
    }

    #[test]
    fn uses_hand_picked_folders() {
        let root = std::env::temp_dir().join(format!("aes-steam-pick-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let steam = root.join("Steam");
        let game = root
            .join("Lib")
            .join("steamapps")
            .join("common")
            .join(GAME_FOLDER);
        fs::create_dir_all(game.join("game/csgo/cfg")).unwrap();
        fs::create_dir_all(steam.join("userdata")).unwrap();
        fs::write(
            root.join("Lib/steamapps/appmanifest_730.acf"),
            r#""AppState" { "buildid" "123" "StateFlags" "4" }"#,
        )
        .unwrap();

        let env = detect_with(&PathOverrides {
            steam_root: Some(steam.clone()),
            game_dir: Some(game.clone()),
        })
        .unwrap();
        assert_eq!(env.steam_root, steam);
        assert_eq!(env.library, root.join("Lib"));
        assert_eq!(env.cfg_dir, game.join("game").join("csgo").join("cfg"));
        assert_eq!(env.version.build_id.as_deref(), Some("123"));

        let wrong = detect_with(&PathOverrides {
            steam_root: Some(steam.clone()),
            game_dir: Some(root.join("Lib")),
        });
        assert!(wrong.unwrap_err().contains("not the CS2 folder"));
        let wrong = detect_with(&PathOverrides {
            steam_root: Some(root.join("Lib")),
            game_dir: Some(game),
        });
        assert!(wrong.unwrap_err().contains("not the Steam folder"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reads_library_folders_and_accounts() {
        let root = std::env::temp_dir().join(format!("aes-steam-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            r#""libraryfolders" { "0" { "path" "X:\\Lib" } }"#,
        )
        .unwrap();
        fs::write(
            root.join("config/loginusers.vdf"),
            r#""users" { "76561197960265830" { "PersonaName" "Tester" } }"#,
        )
        .unwrap();
        let cfg = root.join("userdata/102/730/local/cfg");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(cfg.join(USER_CONVARS_FILE), "").unwrap();
        fs::create_dir_all(root.join("userdata/0")).unwrap();

        let libs = library_folders(&root);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[1], PathBuf::from("X:\\Lib"));

        let accounts = find_accounts(&root);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_id, 102);
        assert_eq!(accounts[0].persona_name.as_deref(), Some("Tester"));
        assert!(accounts[0].last_saved_ms.is_some());

        fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod local_install {
    /// Smoke test against the real Steam install on this PC: `cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn detects_local_install() {
        let env = super::detect().expect("detection failed");
        println!("{env:#?}");
        assert!(env.cfg_dir.is_dir());
        assert!(!env.accounts.is_empty());
    }
}
