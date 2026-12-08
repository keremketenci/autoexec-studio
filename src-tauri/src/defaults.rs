//! Convar defaults from the game console. They are compiled into the game DLLs, so a helper cfg
//! runs `help <convar>` for every menu convar and the user pastes the console output into the app.
//! The app ships the result for one build (`fixtures/schema/console.json`); an import replaces it.
//!
//! Console line format (CS2 build 27215354):
//! `[Console] fps_max = 0 (default 400) [archive] - Frame rate limiter.`
//! `[Console] sensitivity = 1.59 (default 1.25, min 0.0001, max 8) [client archive ...] - ...`
//! `[Console] lobby_default_privacy_bits2 = 1 () [client archive] - ...` (value is the default)
//! `[Console] help:  no cvar or command named snd_eq_casual` (the menu names a convar that the
//! game does not have)

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::schema::{Schema, Target};

/// Helper cfg, relative to the cfg folder; run with `exec autoexec_studio/help`.
pub const HELP_CFG: &str = "autoexec_studio/help.cfg";
/// Where the helper cfg was before the subfolder; removed on the next write.
pub const LEGACY_HELP_CFG: &str = "autoexec_studio_help.cfg";

const BUNDLED: &str = include_str!("../fixtures/schema/console.json");

static HELP_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:\[[^\]]*\]\s*)*([A-Za-z_][A-Za-z0-9_.]*) = (.*?) \(([^()]*)\)(?:\s|$)")
        .expect("valid regex")
});

static MISSING_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"no cvar or command named ([A-Za-z_][A-Za-z0-9_.]*)").expect("valid regex")
});

/// What the console said about the menu convars of one build.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleInfo {
    #[serde(default)]
    pub build: Option<String>,
    /// Lower-case convar -> default value.
    #[serde(default)]
    pub defaults: BTreeMap<String, String>,
    /// Lower-case names `help` did not know.
    #[serde(default)]
    pub missing: BTreeSet<String>,
}

impl ConsoleInfo {
    pub fn is_empty(&self) -> bool {
        self.defaults.is_empty() && self.missing.is_empty()
    }

    fn merge(&mut self, other: &ConsoleInfo) {
        for (k, v) in &other.defaults {
            self.missing.remove(k);
            self.defaults.insert(k.clone(), v.clone());
        }
        for k in &other.missing {
            self.defaults.remove(k);
            self.missing.insert(k.clone());
        }
    }
}

/// Defaults and unknown names from console text; other lines are ignored.
pub fn parse(text: &str) -> ConsoleInfo {
    let mut out = ConsoleInfo::default();
    for line in text.lines() {
        let line = line.trim();
        if let Some(c) = MISSING_LINE.captures(line) {
            out.missing.insert(c[1].to_ascii_lowercase());
            continue;
        }
        let Some(c) = HELP_LINE.captures(line) else {
            continue;
        };
        let (name, value, info) = (&c[1], c[2].trim(), c[3].trim());
        let default = info
            .split(',')
            .map(str::trim)
            .find_map(|part| part.strip_prefix("default "))
            .map(str::trim)
            // No default listed: the convar is at its default
            .unwrap_or(value);
        out.defaults.insert(
            name.to_ascii_lowercase(),
            default.trim_matches('"').to_owned(),
        );
    }
    out
}

/// Every convar of the menu, sorted and without repeats.
pub fn menu_convars(schema: &Schema) -> Vec<String> {
    let mut names: Vec<String> = schema
        .tabs
        .iter()
        .flat_map(|t| &t.sections)
        .flat_map(|s| &s.controls)
        .flat_map(|c| c.all_convars())
        .map(str::to_ascii_lowercase)
        .collect();
    names.sort();
    names.dedup();
    names
}

pub fn render_help_cfg(schema: &Schema, tool: &str) -> String {
    let mut out = format!(
        "// {tool}: prints the defaults of the menu convars.\n\
         // Run `exec autoexec_studio/help` in the console, copy the console text and paste it\n\
         // into the app (Advanced > Default values). This file changes no setting.\n"
    );
    for name in menu_convars(schema) {
        out.push_str(&format!("help {name}\n"));
    }
    out
}

pub fn bundled() -> ConsoleInfo {
    serde_json::from_str(BUNDLED).expect("bundled console info is valid")
}

/// Imported console info per game build: `<app data>/defaults/<build>.json`.
pub struct DefaultsStore {
    dir: PathBuf,
}

impl DefaultsStore {
    pub fn new(app_data: &Path) -> Self {
        Self {
            dir: app_data.join("defaults"),
        }
    }

    fn file(&self, build: &str) -> PathBuf {
        let safe: String = build
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.dir.join(format!("{safe}.json"))
    }

    /// Imported info of `build`, else the bundled one (defaults rarely change between builds).
    pub fn load(&self, build: &str) -> ConsoleInfo {
        let text = fs::read_to_string(self.file(build)).ok();
        let imported = text.as_deref().and_then(|t| {
            serde_json::from_str::<ConsoleInfo>(t).ok().or_else(|| {
                // First format: a plain name -> default map
                serde_json::from_str::<BTreeMap<String, String>>(t)
                    .ok()
                    .map(|defaults| ConsoleInfo {
                        defaults,
                        ..Default::default()
                    })
            })
        });
        let mut info = bundled();
        if let Some(imported) = imported {
            info.merge(&imported);
        }
        info.build = Some(build.to_owned());
        info
    }

    /// Merges `found` into the imported info of `build`.
    pub fn save(&self, build: &str, found: &ConsoleInfo) -> Result<ConsoleInfo, String> {
        let mut all = self.load(build);
        all.merge(found);
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
        fs::write(self.file(build), json).map_err(|e| e.to_string())?;
        Ok(all)
    }
}

/// Sets `Control::default`, and turns controls whose convar the game does not have into
/// unsupported ones (writing them would only print "Unknown command").
pub fn apply(schema: &mut Schema, info: &ConsoleInfo) {
    for control in schema
        .tabs
        .iter_mut()
        .flat_map(|t| t.sections.iter_mut())
        .flat_map(|s| s.controls.iter_mut())
    {
        for name in &control.convars {
            let name = name.to_ascii_lowercase();
            if let Some(d) = info.defaults.get(&name) {
                control.defaults.insert(name, d.clone());
            }
        }
        let Some(convar) = control.convar.as_deref().map(str::to_ascii_lowercase) else {
            continue;
        };
        if let Some(d) = info.defaults.get(&convar) {
            control.default = Some(d.clone());
        }
        if info.missing.contains(&convar) && matches!(control.target, Target::Cfg { .. }) {
            control.target = Target::Unsupported {
                reason: "the game has no console variable with this name (checked with help)"
                    .into(),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_console_help_output() {
        let text = "\
> help fps_max
[Console] fps_max = 0 (default 400) [archive] - Frame rate limiter.  0=no limit.
> help sensitivity
[Console] sensitivity = 1.59 (default 1.25, min 0.0001, max 8) [client archive userinfo per_user] - Mouse sensitivity.
> help lobby_default_privacy_bits
[Console] help:  no cvar or command named lobby_default_privacy_bits
[Console] lobby_default_privacy_bits2 = 1 () [client archive] - Lobby default permissions (0: private, 1: public)
[Console] sound_device_override = \"\" () [archive] - ID of the sound device to use
[Console] bind [player 0]: \"CAPSLOCK\" = \"\"
";
        let d = parse(text);
        assert_eq!(d.defaults.get("fps_max").map(String::as_str), Some("400"));
        assert_eq!(
            d.defaults.get("sensitivity").map(String::as_str),
            Some("1.25")
        );
        assert_eq!(
            d.defaults
                .get("lobby_default_privacy_bits2")
                .map(String::as_str),
            Some("1")
        );
        assert_eq!(
            d.defaults.get("sound_device_override").map(String::as_str),
            Some("")
        );
        assert_eq!(d.defaults.len(), 4);
        assert!(d.missing.contains("lobby_default_privacy_bits"));
        assert_eq!(d.missing.len(), 1);
    }

    #[test]
    fn picks_help_lines_out_of_a_whole_console_copy() {
        // "Copy all text" of the console: connection noise, other commands, echoes
        let text = "[Client] CL:  Connected to 'loopback'
[SteamNetSockets] Ping measurement completed
> bind CAPSLOCK
[Console] bind scancode57 \"\" // US English key name \"CAPSLOCK\"
> help cl_hud_telemetry_frametime_poor
[Console] cl_hud_telemetry_frametime_poor = 100 (min 1, max 100) [client archive] - Frame time greater than this is considered 'poor'.
[Console] Unknown command: foo
[Console] [autoexec] loaded
> fps_max 300
[Console] help:  no cvar or command named snd_eq_rush
";
        let d = parse(text);
        assert_eq!(d.defaults.len(), 1);
        assert_eq!(
            d.defaults
                .get("cl_hud_telemetry_frametime_poor")
                .map(String::as_str),
            Some("100")
        );
        assert_eq!(d.missing.len(), 1);
    }

    #[test]
    fn help_cfg_lists_menu_convars_once() {
        let schema = crate::store::bundled();
        let cfg = render_help_cfg(&schema, "Autoexec Studio");
        assert!(cfg.contains("\nhelp fps_max\n"));
        assert_eq!(cfg.matches("\nhelp sensitivity\n").count(), 1);
        assert!(!cfg.contains("help lobby_default_privacy_bits\n"));
    }

    #[test]
    fn bundled_info_covers_the_menu() {
        let info = bundled();
        let schema = crate::store::bundled();
        for name in menu_convars(&schema) {
            assert!(
                info.defaults.contains_key(&name) || info.missing.contains(&name),
                "{name} is neither a known default nor missing"
            );
        }
        assert_eq!(
            info.defaults.get("fps_max").map(String::as_str),
            Some("400")
        );
        assert!(info.missing.contains("snd_eq_casual"));
    }

    #[test]
    fn stores_merges_and_applies() {
        let dir = std::env::temp_dir().join(format!("aes-defaults-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = DefaultsStore::new(&dir);
        let found = parse(
            "[Console] fps_max = 0 (default 300) [archive] - x\n\
             [Console] help:  no cvar or command named sensitivity\n",
        );
        let all = store.save("1", &found).unwrap();
        assert_eq!(all.defaults.get("fps_max").map(String::as_str), Some("300"));
        assert!(all.missing.contains("sensitivity"));
        assert!(!all.defaults.contains_key("sensitivity"));

        let mut schema = crate::store::bundled();
        apply(&mut schema, &store.load("1"));
        let find = |convar: &str| {
            schema
                .tabs
                .iter()
                .flat_map(|t| &t.sections)
                .flat_map(|s| &s.controls)
                .find(|c| c.convar.as_deref() == Some(convar))
                .cloned()
                .unwrap()
        };
        assert_eq!(find("fps_max").default.as_deref(), Some("300"));
        let colour = schema
            .tabs
            .iter()
            .flat_map(|t| &t.sections)
            .flat_map(|s| &s.controls)
            .find(|c| c.convars.iter().any(|v| v == "cl_crosshaircolor_r"))
            .unwrap();
        assert_eq!(colour.defaults.len(), 4);
        assert!(matches!(
            find("snd_eq_casual").target,
            Target::Unsupported { .. }
        ));
        assert!(matches!(
            find("sensitivity").target,
            Target::Unsupported { .. }
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
