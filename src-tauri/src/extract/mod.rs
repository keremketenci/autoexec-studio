//! Builds the settings schema from the game files.
//!
//! Sources inside `game\csgo\pak01_dir.vpk`:
//! - `panorama/layout/settings/settings.vxml_c`: tab buttons (order and titles)
//! - `panorama/scripts/settingsmenu.vts_c`: which layout file each tab loads
//! - `panorama/layout/settings/settings_<tab>.vxml_c`: the controls of each tab
//! - the scripts each layout includes: colour pickers, chat wheel
//! - `cfg/video_defaults_N.txt`: video presets
//! - `resource/csgo_english.txt`, `resource/csgo_turkish.txt`: labels

pub mod kv3;
pub mod layout;
pub mod localization;
pub mod menu;
pub mod resource;
pub mod vpk;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use regex::Regex;

use crate::keyvalues;
use crate::schema::{GameBuild, LocalizedText, SCHEMA_FORMAT, Schema, Tab, VideoPreset};
use layout::Layout;
use localization::{Localization, normalize_token};
use menu::{Scripts, TabInput};
use vpk::Vpk;

#[derive(Debug)]
pub enum ExtractError {
    Io {
        context: String,
        source: std::io::Error,
    },
    Format {
        what: &'static str,
        message: String,
    },
    Missing(String),
}

impl ExtractError {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    pub fn format(what: &'static str, message: impl Into<String>) -> Self {
        Self::Format {
            what,
            message: message.into(),
        }
    }
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { context, source } => write!(f, "{context}: {source}"),
            Self::Format { what, message } => write!(f, "{what}: {message}"),
            Self::Missing(path) => write!(f, "file not found in the game package: {path}"),
        }
    }
}

impl std::error::Error for ExtractError {}

const SETTINGS_DIR: &str = "panorama/layout/settings/";
/// Tabs that only show settings from other tabs.
const SKIPPED_TABS: &[&str] = &["Promoted", "Search"];
const STEAM_INPUT_LAYOUT: &str = "settings_steaminput";

pub fn vpk_path(game_dir: &Path) -> std::path::PathBuf {
    game_dir.join("game").join("csgo").join("pak01_dir.vpk")
}

struct Package {
    vpk: Vpk,
}

impl Package {
    fn layout(&self, name: &str) -> Result<Layout, ExtractError> {
        let path = format!("{SETTINGS_DIR}{name}.vxml_c");
        let data = self.vpk.read(&path)?;
        let block = resource::find_block(&data, b"LaCo")?
            .ok_or_else(|| ExtractError::format("layout", format!("{path} has no LaCo block")))?;
        let doc = kv3::parse(block)
            .map_err(|e| ExtractError::format("layout", format!("{path}: {e}")))?;
        layout::from_kv3(&doc)
    }

    /// Source of a compiled script (`panorama/scripts/x.vts` -> text of `x.vts_c`).
    fn script(&self, name: &str) -> Result<String, ExtractError> {
        let path = format!("{}_c", name.trim_end_matches("_c"));
        let data = self.vpk.read(&path)?;
        let block = resource::find_block(&data, b"DATA")?
            .ok_or_else(|| ExtractError::format("script", format!("{path} has no DATA block")))?;
        Ok(String::from_utf8_lossy(block).into_owned())
    }

    fn text(&self, path: &str) -> Result<String, ExtractError> {
        let data = self.vpk.read(path)?;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }
}

/// Tab order and titles from the tab bar, and the layout each tab loads.
fn tab_list(pkg: &Package) -> Result<Vec<(String, String, String)>, ExtractError> {
    let bar = pkg.layout("settings")?;
    let nav_re = Regex::new(r#"NavigateToTab\(\s*["']([A-Za-z0-9_]+)["']\s*\)"#).unwrap();
    let info_re =
        Regex::new(r#"(?s)([A-Za-z0-9_]+)\s*:\s*\{\s*xml\s*:\s*["']([A-Za-z0-9_]+)["']"#).unwrap();

    let mut scripts = String::new();
    for s in &bar.scripts {
        scripts.push_str(&pkg.script(s)?);
    }
    let xml_for: BTreeMap<String, String> = info_re
        .captures_iter(&scripts)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect();
    if xml_for.is_empty() {
        return Err(ExtractError::format(
            "settings menu",
            "tab table (TabInfo) not found in the settings menu script",
        ));
    }

    let mut tabs = Vec::new();
    collect_tabs(&bar.root, &nav_re, &xml_for, &mut tabs);
    if tabs.is_empty() {
        return Err(ExtractError::format(
            "settings menu",
            "no tab buttons found",
        ));
    }
    Ok(tabs)
}

fn collect_tabs(
    panel: &layout::Panel,
    nav_re: &Regex,
    xml_for: &BTreeMap<String, String>,
    out: &mut Vec<(String, String, String)>,
) {
    if panel.kind == "RadioButton"
        && let Some(id) = panel
            .attr("onactivate")
            .and_then(|a| nav_re.captures(a))
            .map(|c| c[1].to_owned())
        && let Some(xml) = xml_for.get(&id)
        && !SKIPPED_TABS.contains(&id.as_str())
    {
        let label = panel
            .find(&|p| p.kind == "Label" && p.attr("text").is_some())
            .and_then(|l| l.attr("text"))
            .unwrap_or(&id)
            .to_owned();
        out.push((id, label, xml.clone()));
    }
    for child in &panel.children {
        collect_tabs(child, nav_re, xml_for, out);
    }
}

fn interpret(
    pkg: &Package,
    id: String,
    label: String,
    xml: &str,
    warnings: &mut Vec<String>,
    chat_wheel: &mut Option<crate::schema::ChatWheel>,
) -> Result<Tab, ExtractError> {
    let layout = pkg.layout(xml)?;
    let mut scripts = Scripts::default();
    for s in &layout.scripts {
        match pkg.script(s) {
            Ok(js) => scripts.sources.push(js),
            Err(e) => warnings.push(format!("{xml}: script {s} could not be read: {e}")),
        }
    }
    Ok(menu::interpret_tab(
        TabInput {
            id,
            label,
            source: xml.to_owned(),
            root: &layout.root,
            scripts,
        },
        warnings,
        chat_wheel,
    ))
}

fn video_presets(pkg: &Package) -> Vec<VideoPreset> {
    (0..10)
        .map_while(|level| {
            let text = pkg.text(&format!("cfg/video_defaults_{level}.txt")).ok()?;
            let doc = keyvalues::parse_raw(&text).ok()?;
            let values = doc
                .get("config")?
                .entries()
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect();
            Some(VideoPreset { level, values })
        })
        .collect()
}

fn collect_tokens(schema: &Schema) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    let mut add = |t: &Option<String>| {
        if let Some(t) = t.as_deref().filter(|t| t.starts_with('#')) {
            tokens.insert(t.to_owned());
        }
    };
    for tab in &schema.tabs {
        add(&Some(tab.label.clone()));
        for section in &tab.sections {
            add(&section.label);
            for c in &section.controls {
                add(&c.label);
                add(&c.tooltip);
                for o in &c.options {
                    add(&o.label);
                }
            }
        }
    }
    if let Some(wheel) = &schema.chat_wheel {
        for g in &wheel.groups {
            add(&Some(g.label.clone()));
            for p in &g.phrases {
                add(&Some(p.token.clone()));
            }
        }
    }
    tokens
}

/// Extracts the schema from the game installed in `game_dir`.
pub fn extract(game_dir: &Path, game: GameBuild) -> Result<Schema, ExtractError> {
    let pkg = Package {
        vpk: Vpk::open(&vpk_path(game_dir))?,
    };
    let mut warnings = Vec::new();
    let mut chat_wheel = None;
    let mut tabs = Vec::new();
    for (id, label, xml) in tab_list(&pkg)? {
        tabs.push(interpret(
            &pkg,
            id,
            label,
            &xml,
            &mut warnings,
            &mut chat_wheel,
        )?);
    }

    // The controller tab replaces Keyboard / Mouse when a controller is in use
    if pkg
        .vpk
        .contains(&format!("{SETTINGS_DIR}{STEAM_INPUT_LAYOUT}.vxml_c"))
    {
        let mut tab = interpret(
            &pkg,
            "SteamInputSettings".into(),
            String::new(),
            STEAM_INPUT_LAYOUT,
            &mut warnings,
            &mut chat_wheel,
        )?;
        // Its title is the first section title (that section itself has no controls)
        tab.label = pkg
            .layout(STEAM_INPUT_LAYOUT)?
            .root
            .find(&|p| p.has_class("SettingsSectionTitleLabel") && p.attr("text").is_some())
            .and_then(|p| p.attr("text"))
            .unwrap_or("#settings_controller_section")
            .to_owned();
        tab.hidden = true;
        tabs.push(tab);
    }

    let mut schema = Schema {
        format: SCHEMA_FORMAT,
        game,
        extracted_at: chrono::Utc::now().to_rfc3339(),
        tabs,
        chat_wheel,
        video_presets: video_presets(&pkg),
        strings: BTreeMap::new(),
        warnings,
    };

    let en = Localization::parse(&pkg.text("resource/csgo_english.txt")?)?;
    let tr = match pkg
        .text("resource/csgo_turkish.txt")
        .and_then(|t| Localization::parse(&t))
    {
        Ok(tr) => Some(tr),
        Err(e) => {
            schema
                .warnings
                .push(format!("Turkish texts unavailable: {e}"));
            None
        }
    };
    for token in collect_tokens(&schema) {
        let text = LocalizedText {
            en: en.get(&token).map(str::to_owned),
            tr: tr.as_ref().and_then(|l| l.get(&token)).map(str::to_owned),
        };
        if text.en.is_none() {
            schema.warnings.push(format!("no English text for {token}"));
        }
        schema.strings.insert(normalize_token(&token), text);
    }
    Ok(schema)
}

#[cfg(test)]
mod local_install {
    /// Extracts the schema from the real game on this PC and writes it to `target/`:
    /// `cargo test extract_local -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn extract_local() {
        let env = crate::steam::detect().expect("game not found");
        let build = crate::schema::GameBuild {
            build_id: env.version.build_id.clone(),
            client_version: env.version.client_version.clone(),
            patch_version: env.version.patch_version.clone(),
        };
        let schema = super::extract(&env.game_dir, build).expect("extraction failed");
        let json = serde_json::to_string_pretty(&schema).unwrap();
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/schema_local.json");
        std::fs::write(&out, json).unwrap();
        for tab in &schema.tabs {
            let n: usize = tab.sections.iter().map(|s| s.controls.len()).sum();
            println!(
                "{:<22} {:>3} controls in {} sections",
                tab.id,
                n,
                tab.sections.len()
            );
        }
        for w in &schema.warnings {
            println!("warning: {w}");
        }
        println!("written to {}", out.display());
    }
}
