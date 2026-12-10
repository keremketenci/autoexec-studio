//! Desired settings and cfg generation.
//!
//! The desired state starts from what CS2 saved (`.vcfg` files). When autoexec is enabled, the
//! generated module files run at every game start, so their values win over the saved ones.
//! Pending edits from the UI go on top. From that state every module file, `autoexec.cfg` and
//! (once) `custom.cfg` are rendered, and a ledger checks that every saved entry ends up in
//! exactly one file.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::cfgfile;
use crate::crosshairs::Crosshair;
use crate::extract::localization::normalize_token;
use crate::schema::{
    Control, ControlKind, Module, Schema, Target, is_internal_convar, module_for_convar,
    unsupported_reason,
};
use crate::steam::Account;
use crate::vcfg::{self, Bindings, UNBOUND};

pub const TOOL: &str = concat!("Autoexec Studio v", env!("CARGO_PKG_VERSION"));
pub const AUTOEXEC: &str = "autoexec.cfg";
pub const AUTOEXEC_DISABLED: &str = "autoexec.cfg.disabled";
/// Subfolder of the cfg folder for the module files, `custom.cfg` and the help file. Only
/// `autoexec.cfg` stays at the top, because the game runs it from there.
pub const DIR: &str = "autoexec_studio";
/// Paths below are relative to the cfg folder (`/` works with `Path::join` on every system).
pub const CUSTOM: &str = "autoexec_studio/custom.cfg";
/// Where `custom.cfg` and the modules were before the subfolder; moved on the next write.
pub const LEGACY_CUSTOM: &str = "custom.cfg";
/// Crosshair cycle: the alias chain, with the selected list ids in its header.
pub const CYCLE: &str = "autoexec_studio/xhair_cycle.cfg";
/// Alias the cycle key is bound to (the name of the old hand-made cycles, so binds keep working).
pub const CYCLE_ALIAS: &str = "nextcross";
const CYCLE_HEADER: &str = "// Cycle     : ";
/// Header line of a one-file `autoexec.cfg`.
const LAYOUT_HEADER: &str = "// Layout    : ";
const LAYOUT_SINGLE: &str = "single file";
/// Lines of `header()`: dropped from the modules when they go into one file.
const HEADER_LINES: usize = 6;

/// How the generated settings are laid out in the cfg folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// `autoexec.cfg` execs one file per module in `autoexec_studio/`.
    #[default]
    Modules,
    /// Everything in `autoexec.cfg` (only `custom.cfg` stays separate, when there is one).
    Single,
}

/// Layout of a generated `autoexec.cfg` (hand-made or missing ones count as modules).
pub fn read_layout(autoexec: &str) -> Layout {
    let single = cfgfile::parse(autoexec).generated_by.is_some()
        && autoexec
            .lines()
            .any(|l| l.strip_prefix(LAYOUT_HEADER) == Some(LAYOUT_SINGLE));
    if single {
        Layout::Single
    } else {
        Layout::Modules
    }
}

/// Every file in the subfolder (modules, crosshair cycle, `custom.cfg`, help file). With one
/// `autoexec.cfg` the user can delete the whole folder.
pub fn folder_files(cfg_dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(cfg_dir.join(DIR)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| format!("{DIR}/{}", e.file_name().to_string_lossy()))
        .collect();
    out.sort();
    out
}

/// File with the values of the `n`th crosshair of the cycle (1-based).
pub fn cycle_step_path(n: usize) -> String {
    format!("{DIR}/xhair_{n}.cfg")
}

/// Generated cycle step files are `xhair_<n>.cfg` in the subfolder.
pub fn is_cycle_step_file(file_name: &str) -> bool {
    file_name
        .strip_prefix("xhair_")
        .and_then(|r| r.strip_suffix(".cfg"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Module files in exec order.
pub const MODULES: [Module; 10] = [
    Module::Binds,
    Module::Input,
    Module::Crosshair,
    Module::Viewmodel,
    Module::Hud,
    Module::Game,
    Module::Chatwheel,
    Module::Audio,
    Module::Graphics,
    Module::Misc,
];

impl Module {
    pub fn name(self) -> &'static str {
        match self {
            Module::Binds => "binds",
            Module::Input => "input",
            Module::Crosshair => "crosshair",
            Module::Viewmodel => "viewmodel",
            Module::Hud => "hud",
            Module::Game => "game",
            Module::Chatwheel => "chatwheel",
            Module::Audio => "audio",
            Module::Graphics => "graphics",
            Module::Misc => "misc",
        }
    }

    pub fn file_name(self) -> String {
        format!("{}.cfg", self.name())
    }

    /// Path relative to the cfg folder.
    pub fn path(self) -> String {
        format!("{DIR}/{}", self.file_name())
    }

    fn description(self) -> &'static str {
        match self {
            Module::Binds => "Key bindings (Settings > Keyboard / Mouse)",
            Module::Input => "Mouse, keyboard and controller input",
            Module::Crosshair => "Crosshair, grenade crosshair, sniper and ironsight",
            Module::Viewmodel => "Viewmodel position, FOV and weapon hand",
            Module::Hud => "HUD, radar, scoreboard and team id",
            Module::Game => "Game tab: buy menu, spectator, matchmaking, communication",
            Module::Chatwheel => "Chat wheel phrases (Settings > Keyboard / Mouse > Chat Wheel)",
            Module::Audio => "Volumes, music and voice",
            Module::Graphics => "Frame rate limits, brightness; video settings as comments",
            Module::Misc => "Everything else the game saves; internal state as comments",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------------------------

/// Bools are saved as `true` / `false`; cfg files use `1` / `0`.
pub fn normalize(value: &str) -> String {
    let v = value.trim();
    if v.eq_ignore_ascii_case("true") {
        "1".into()
    } else if v.eq_ignore_ascii_case("false") {
        "0".into()
    } else {
        v.to_owned()
    }
}

pub fn same_value(a: &str, b: &str) -> bool {
    let (x, y) = (normalize(a), normalize(b));
    match (x.parse::<f64>(), y.parse::<f64>()) {
        (Ok(nx), Ok(ny)) if !x.is_empty() && !y.is_empty() => (nx - ny).abs() < 1e-6,
        _ => x.eq_ignore_ascii_case(&y),
    }
}

/// What the generated cfg files set, read when autoexec is enabled.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfgState {
    /// `autoexec.cfg` exists (not `.disabled`), so the module files run at game start.
    pub active: bool,
    /// Module files with a `@generated` header that were read.
    pub files: Vec<String>,
    /// Convars set by those files.
    pub convars: Vec<(String, String)>,
    /// Binds of `binds.cfg` in vcfg style (`<unbound>` for `unbind`).
    pub bindings: Bindings,
    /// Convars set at top level in `custom.cfg` (they run last and win).
    pub custom_convars: Vec<String>,
    /// Aliases defined in `custom.cfg` (`nextcross` for the crosshair cycle key).
    pub custom_aliases: Vec<String>,
    /// Crosshair list ids of the written cycle (header of `xhair_cycle.cfg`).
    pub crosshair_cycle: Vec<String>,
    /// Layout of the written files.
    pub layout: Layout,
    /// Files in the subfolder; one file: deleted on request (`Edits::remove_leftover`).
    pub leftover: Vec<String>,
}

fn is_analog_key(key: &str, known: &Bindings) -> bool {
    known
        .analog
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case(key))
}

/// Adds the top-level commands of a generated file.
fn add_commands(state: &mut CfgState, name: String, text: &str, stock: &Bindings) {
    let cmds = cfgfile::parse(text);
    if cmds.generated_by.is_none() {
        return;
    }
    state.files.push(name);
    state.convars.extend(cmds.convars);
    for (key, command) in cmds.binds {
        if is_analog_key(&key, stock) {
            state.bindings.analog.push((key, command));
        } else {
            state.bindings.keys.push((key, command));
        }
    }
    for key in cmds.unbinds {
        state.bindings.keys.push((key, UNBOUND.to_owned()));
    }
}

pub fn read_cfg_state(cfg_dir: &Path, stock: &Bindings) -> CfgState {
    let mut state = CfgState {
        active: cfg_dir.join(AUTOEXEC).is_file(),
        ..Default::default()
    };
    let autoexec = fs::read_to_string(cfg_dir.join(AUTOEXEC))
        .or_else(|_| fs::read_to_string(cfg_dir.join(AUTOEXEC_DISABLED)))
        .ok();
    state.layout = autoexec.as_deref().map(read_layout).unwrap_or_default();
    let custom = fs::read_to_string(cfg_dir.join(CUSTOM))
        .or_else(|_| fs::read_to_string(cfg_dir.join(LEGACY_CUSTOM)));
    if let Ok(text) = custom {
        let parsed = cfgfile::parse(&text);
        state.custom_convars = parsed.convars.into_iter().map(|(n, _)| n).collect();
        state.custom_aliases = parsed.aliases;
    }
    // Read even with autoexec off: nothing in the game keeps the selection
    let cycle = match state.layout {
        Layout::Single => autoexec.clone(),
        Layout::Modules => fs::read_to_string(cfg_dir.join(CYCLE)).ok(),
    };
    if let Some(text) = cycle {
        state.crosshair_cycle = read_cycle_ids(&text);
    }
    state.leftover = folder_files(cfg_dir);
    if !state.active {
        return state;
    }
    if state.layout == Layout::Single {
        if let Some(text) = &autoexec {
            add_commands(&mut state, AUTOEXEC.to_owned(), text, stock);
        }
        return state;
    }
    for module in MODULES {
        // The subfolder, or the cfg folder itself for files written before it existed
        let found = [module.path(), module.file_name()]
            .into_iter()
            .find_map(|name| Some((fs::read_to_string(cfg_dir.join(&name)).ok()?, name)));
        if let Some((text, name)) = found {
            add_commands(&mut state, name, &text, stock);
        }
    }
    state
}

/// Ids in the header of a generated `xhair_cycle.cfg`.
pub fn read_cycle_ids(text: &str) -> Vec<String> {
    if cfgfile::parse(text).generated_by.is_none() {
        return Vec::new();
    }
    text.lines()
        .find_map(|l| l.strip_prefix(CYCLE_HEADER))
        .map(|ids| ids.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesiredConvar {
    pub name: String,
    /// Value to write (`1` / `0` for bools).
    pub value: String,
    /// Value CS2 saved, if any.
    pub saved: Option<String>,
    /// The value comes from a generated cfg file and differs from the saved one (or is not saved).
    pub from_cfg: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Desired {
    /// Sorted by name.
    pub convars: Vec<DesiredConvar>,
    pub bindings: Bindings,
    /// Crosshair list ids the cycle key steps through, in order.
    pub crosshair_cycle: Vec<String>,
    pub layout: Layout,
    pub cfg: CfgState,
}

pub fn desired(
    saved_convars: &[(String, String, &'static str)],
    saved_bindings: &Bindings,
    cfg: CfgState,
) -> Desired {
    let mut map: BTreeMap<String, DesiredConvar> = BTreeMap::new();
    // Machine values first so per-account values with the same name win
    let mut ordered: Vec<_> = saved_convars.iter().collect();
    ordered.sort_by_key(|(_, _, source)| *source == "user");
    for (name, value, _) in ordered {
        map.insert(
            name.to_ascii_lowercase(),
            DesiredConvar {
                name: name.clone(),
                value: normalize(value),
                saved: Some(value.clone()),
                from_cfg: false,
            },
        );
    }
    for (name, value) in &cfg.convars {
        let key = name.to_ascii_lowercase();
        match map.get_mut(&key) {
            Some(d) => {
                if !same_value(&d.value, value) {
                    d.value = normalize(value);
                    d.from_cfg = true;
                }
            }
            None => {
                map.insert(
                    key,
                    DesiredConvar {
                        name: name.clone(),
                        value: normalize(value),
                        saved: None,
                        from_cfg: true,
                    },
                );
            }
        }
    }
    Desired {
        convars: map.into_values().collect(),
        bindings: vcfg::merge_bindings(saved_bindings, &cfg.bindings),
        crosshair_cycle: cfg.crosshair_cycle.clone(),
        layout: cfg.layout,
        cfg,
    }
}

// ---------------------------------------------------------------------------------------------
// Edits and validation
// ---------------------------------------------------------------------------------------------

/// Pending changes from the UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edits {
    #[serde(default)]
    pub convars: BTreeMap<String, String>,
    /// Analog axis (`MOUSE_Y`) -> command (`pitch` / `!pitch`).
    #[serde(default)]
    pub analog: BTreeMap<String, String>,
    /// Key -> command; an empty command unbinds the key.
    #[serde(default)]
    pub binds: BTreeMap<String, String>,
    /// `cs2_video.txt` key -> value.
    #[serde(default)]
    pub video: BTreeMap<String, String>,
    /// New crosshair cycle (list ids in order); `None` keeps the written one.
    #[serde(default)]
    pub crosshair_cycle: Option<Vec<String>>,
    /// New file layout; `None` keeps the written one.
    #[serde(default)]
    pub layout: Option<Layout>,
    /// One-file layout: delete the whole subfolder (`custom.cfg` included, backed up).
    #[serde(default)]
    pub remove_leftover: bool,
}

/// Where a control sits in the menu, for headings and comments.
struct MenuEntry<'a> {
    heading: String,
    label: String,
    control: &'a Control,
}

struct MenuIndex<'a> {
    /// Lower-case convar -> controls using it, in menu order.
    by_convar: HashMap<String, Vec<MenuEntry<'a>>>,
    /// Convars in menu order (first appearance).
    order: Vec<String>,
    key_binders: Vec<MenuEntry<'a>>,
}

pub fn english(schema: &Schema, token: Option<&str>) -> String {
    let Some(token) = token else {
        return String::new();
    };
    if !token.starts_with('#') {
        return token.to_owned();
    }
    schema
        .strings
        .get(&normalize_token(token))
        .and_then(|t| t.en.clone())
        .map(|t| t.replace(['\n', '\r'], " "))
        .unwrap_or_else(|| token.to_owned())
}

impl<'a> MenuIndex<'a> {
    fn new(schema: &'a Schema) -> Self {
        let mut index = MenuIndex {
            by_convar: HashMap::new(),
            order: Vec::new(),
            key_binders: Vec::new(),
        };
        for tab in &schema.tabs {
            for section in &tab.sections {
                let heading = match &section.label {
                    Some(l) => format!(
                        "{} > {}",
                        english(schema, Some(&tab.label)),
                        english(schema, Some(l))
                    ),
                    None => english(schema, Some(&tab.label)),
                };
                for control in &section.controls {
                    let entry = || MenuEntry {
                        heading: heading.clone(),
                        label: english(schema, control.label.as_deref()),
                        control,
                    };
                    if control.kind == ControlKind::KeyBinder {
                        index.key_binders.push(entry());
                    }
                    for convar in control.all_convars() {
                        let key = convar.to_ascii_lowercase();
                        let list = index.by_convar.entry(key.clone()).or_default();
                        if list.is_empty() {
                            index.order.push(key);
                        }
                        list.push(entry());
                    }
                }
            }
        }
        index
    }
}

/// Characters that would break out of a cfg command.
fn unsafe_value(value: &str) -> Option<&'static str> {
    if value.contains('"') {
        Some("contains a quote character")
    } else if value.contains(['\n', '\r', '\0']) {
        Some("contains a line break")
    } else if value.contains(';') {
        Some("contains a semicolon")
    } else if value.len() > 255 {
        Some("is longer than 255 characters")
    } else {
        None
    }
}

/// Why `value` is not valid for `control` (as the control writing `convar`), if it is not.
fn check_control(control: &Control, convar: &str, value: &str) -> Result<(), String> {
    if let Target::Unsupported { reason } = &control.target {
        return Err(reason.clone());
    }
    let v = normalize(value);
    let number = || {
        v.parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("\"{value}\" is not a number"))
    };
    if control
        .toggle_convar
        .as_deref()
        .is_some_and(|t| t.eq_ignore_ascii_case(convar))
    {
        return if v == "0" || v == "1" {
            Ok(())
        } else {
            Err(format!("\"{value}\" must be 0 or 1"))
        };
    }
    match control.kind {
        ControlKind::Slider => {
            if control.extra_values.iter().any(|x| same_value(x, &v)) {
                return Ok(());
            }
            let n = number()?;
            let (min, max) = (
                control.min.unwrap_or(f64::MIN),
                control.max.unwrap_or(f64::MAX),
            );
            if n < min - 1e-6 || n > max + 1e-6 {
                return Err(format!("{value} is outside {min} – {max}"));
            }
            Ok(())
        }
        ControlKind::Dropdown => {
            if control.options.is_empty()
                || control.dynamic_options
                || control.options.iter().any(|o| same_value(&o.value, &v))
            {
                Ok(())
            } else {
                Err(format!("\"{value}\" is not one of the menu options"))
            }
        }
        ControlKind::Color => {
            let n = number()?;
            if n.fract() == 0.0 && (0.0..=255.0).contains(&n) {
                Ok(())
            } else {
                Err(format!("{value} must be a whole number from 0 to 255"))
            }
        }
        ControlKind::ChatWheel => {
            if v.is_empty() {
                Err("a chat wheel phrase cannot be empty".into())
            } else {
                Ok(())
            }
        }
        ControlKind::KeyBinder | ControlKind::AnalogBindDropdown => Ok(()),
    }
}

pub fn validate(schema: &Schema, edits: &Edits, video: &[(String, String)]) -> Vec<String> {
    let index = MenuIndex::new(schema);
    let mut errors = Vec::new();
    for (name, value) in &edits.convars {
        if let Some(why) = unsafe_value(value) {
            errors.push(format!("{name}: the value {why}"));
            continue;
        }
        let key = name.to_ascii_lowercase();
        match index.by_convar.get(&key) {
            // Two sliders can share a convar (crosshair gap per style): one accepting is enough
            Some(entries) => {
                let results: Vec<_> = entries
                    .iter()
                    .map(|e| check_control(e.control, name, value))
                    .collect();
                if !results.iter().any(Result::is_ok)
                    && let Some(Err(e)) = results.into_iter().next()
                {
                    errors.push(format!("{name}: {e}"));
                }
            }
            None if is_internal_convar(name) => {
                errors.push(format!("{name}: internal game state, not a setting"))
            }
            None => {
                if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    errors.push(format!("{name}: not a console variable name"));
                }
            }
        }
    }
    for (axis, command) in &edits.analog {
        let control = schema
            .tabs
            .iter()
            .flat_map(|t| &t.sections)
            .flat_map(|s| &s.controls)
            .find(|c| {
                c.kind == ControlKind::AnalogBindDropdown
                    && c.axis
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(axis))
            });
        match control {
            Some(c) if c.options.iter().any(|o| o.value == *command) => {}
            Some(_) => errors.push(format!(
                "{axis}: \"{command}\" is not one of the menu options"
            )),
            None => errors.push(format!("{axis}: not an analog binding in the menu")),
        }
    }
    for (key, command) in &edits.binds {
        if key.is_empty() || key.contains(['"', ' ', '\t', '\n', '\r', ';']) {
            errors.push(format!("bind {key:?}: not a key name"));
        } else if command.contains(['"', '\n', '\r', '\0']) {
            errors.push(format!(
                "bind {key}: the command contains a quote or line break"
            ));
        } else if command.len() > 255 {
            errors.push(format!(
                "bind {key}: the command is longer than 255 characters"
            ));
        }
    }
    errors.extend(validate_video(schema, edits, video));
    errors
}

/// Video edits: known keys only, and every option control must end up on one of its options.
fn validate_video(schema: &Schema, edits: &Edits, video: &[(String, String)]) -> Vec<String> {
    let mut errors = Vec::new();
    if edits.video.is_empty() {
        return errors;
    }
    let controls: Vec<&Control> = schema
        .tabs
        .iter()
        .flat_map(|t| &t.sections)
        .flat_map(|s| &s.controls)
        .filter(|c| c.target == Target::Video)
        .collect();
    let after = apply_video(video, edits);
    let current = |k: &str| {
        after
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    };
    for (key, value) in &edits.video {
        if value.is_empty() || value.contains(['"', '\n', '\r']) {
            errors.push(format!("{key}: invalid value {value:?}"));
            continue;
        }
        let owners: Vec<&&Control> = controls
            .iter()
            .filter(|c| c.video_keys.iter().any(|k| k.eq_ignore_ascii_case(key)))
            .collect();
        if owners.is_empty() {
            errors.push(format!("{key}: not a video setting of the menu"));
            continue;
        }
        for c in owners {
            let with_values: Vec<_> = c
                .options
                .iter()
                .filter(|o| !o.video_values.is_empty())
                .collect();
            if c.dynamic_options || with_values.is_empty() {
                if value.parse::<i64>().is_err() {
                    errors.push(format!("{key}: \"{value}\" is not a whole number"));
                }
                continue;
            }
            let matches = with_values.iter().any(|o| {
                o.video_values
                    .iter()
                    .all(|(k, v)| current(k).is_some_and(|cur| same_value(cur, v)))
            });
            if !matches {
                errors.push(format!("{key}: \"{value}\" is not one of the menu options"));
            }
        }
    }
    errors
}

/// `cs2_video.txt` values with the edits applied (new keys appended).
pub fn apply_video(video: &[(String, String)], edits: &Edits) -> Vec<(String, String)> {
    let mut out = video.to_vec();
    for (key, value) in &edits.video {
        match out.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            Some(entry) => entry.1 = value.clone(),
            None => out.push((key.clone(), value.clone())),
        }
    }
    out
}

/// Desired state with the edits applied.
pub fn apply_edits(desired: &Desired, edits: &Edits) -> Desired {
    let mut out = desired.clone();
    for (name, value) in &edits.convars {
        match out
            .convars
            .iter_mut()
            .find(|c| c.name.eq_ignore_ascii_case(name))
        {
            Some(c) => c.value = normalize(value),
            None => out.convars.push(DesiredConvar {
                name: name.clone(),
                value: normalize(value),
                saved: None,
                from_cfg: false,
            }),
        }
    }
    out.convars.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    for (axis, command) in &edits.analog {
        match out
            .bindings
            .analog
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(axis))
        {
            Some(entry) => entry.1 = command.clone(),
            None => out.bindings.analog.push((axis.clone(), command.clone())),
        }
    }
    for (key, command) in &edits.binds {
        let existing = out
            .bindings
            .keys
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case(key));
        match (existing, command.is_empty()) {
            (Some(i), true) => {
                out.bindings.keys.remove(i);
            }
            (Some(i), false) => out.bindings.keys[i].1 = command.clone(),
            (None, true) => {}
            (None, false) => out.bindings.keys.push((key.clone(), command.clone())),
        }
    }
    if let Some(cycle) = &edits.crosshair_cycle {
        out.crosshair_cycle = cycle.clone();
    }
    if let Some(layout) = edits.layout {
        out.layout = layout;
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------------------------

pub struct RenderInput<'a> {
    pub schema: &'a Schema,
    pub account: &'a Account,
    pub desired: &'a Desired,
    pub stock: &'a Bindings,
    /// What the game has bound before the cfg files run (stock plus the binds it saved).
    pub game: &'a Bindings,
    pub video: &'a [(String, String)],
    /// The crosshair list; `desired.crosshair_cycle` picks from it.
    pub crosshairs: &'a [Crosshair],
    /// `autoexec.cfg` runs `custom.cfg` (always with modules; with one file only if it exists).
    pub exec_custom: bool,
    /// `YYYY-MM-DD HH:MM:SS`
    pub now: &'a str,
}

/// Counts how often each saved entry is written, to prove nothing is dropped or doubled.
#[derive(Default)]
struct Ledger {
    seen: HashMap<String, usize>,
}

impl Ledger {
    fn add(&mut self, kind: &str, name: &str) {
        *self
            .seen
            .entry(format!("{kind}:{}", name.to_ascii_lowercase()))
            .or_default() += 1;
    }
}

fn header(input: &RenderInput, file: &str, description: &str) -> Vec<String> {
    let name = input
        .account
        .persona_name
        .clone()
        .unwrap_or_else(|| "unknown".into());
    vec![
        format!("// @generated by {TOOL} -- do not edit, change settings in the app instead"),
        format!("// Generated : {}", input.now),
        format!("// Account   : {name} ({})", input.account.account_id),
        format!("// File      : {file} - {description}"),
        "// Own aliases / scripts belong in custom.cfg, which the app never overwrites.".into(),
        String::new(),
    ]
}

fn quote_if_needed(value: &str) -> String {
    let plain =
        !value.is_empty() && value.parse::<f64>().is_ok() && !value.contains(char::is_whitespace);
    if plain {
        value.to_owned()
    } else {
        format!("\"{value}\"")
    }
}

fn with_comment(line: String, comment: &str) -> String {
    if comment.is_empty() {
        line
    } else {
        format!("{line:<64} // {comment}")
    }
}

fn convar_line(name: &str, value: &str) -> String {
    format!("{name:<48} {}", quote_if_needed(value))
}

/// Where a convar goes and whether it is written as a command or as a comment.
enum Placement {
    Active,
    Comment(String),
}

fn placement(name: &str, index: &MenuIndex) -> (Module, Placement) {
    let key = name.to_ascii_lowercase();
    if let Some(entries) = index.by_convar.get(&key) {
        for e in entries {
            match &e.control.target {
                Target::Cfg { module } => return (*module, Placement::Active),
                Target::Unsupported { reason } => {
                    return (module_for_convar(name), Placement::Comment(reason.clone()));
                }
                Target::Video => {}
            }
        }
    }
    if is_internal_convar(name) {
        return (Module::Misc, Placement::Comment("internal".into()));
    }
    if let Some(reason) = unsupported_reason(name) {
        return (module_for_convar(name), Placement::Comment(reason.into()));
    }
    (module_for_convar(name), Placement::Active)
}

fn render_convar_module(
    module: Module,
    input: &RenderInput,
    index: &MenuIndex,
    ledger: &mut Ledger,
) -> Vec<String> {
    let mut lines = header(input, &module.file_name(), module.description());
    let by_name: HashMap<String, &DesiredConvar> = input
        .desired
        .convars
        .iter()
        .map(|c| (c.name.to_ascii_lowercase(), c))
        .collect();
    let mut written: HashSet<String> = HashSet::new();
    let mut comments: Vec<String> = Vec::new();
    let mut internal: Vec<String> = Vec::new();

    let mut emit = |c: &DesiredConvar, label: &str, out: &mut Vec<String>, ledger: &mut Ledger| {
        let (m, place) = placement(&c.name, index);
        if m != module {
            return false;
        }
        ledger.add("convar", &c.name);
        match place {
            Placement::Active => match unsafe_value(&c.value) {
                None => out.push(with_comment(convar_line(&c.name, &c.value), label)),
                Some(why) => comments.push(format!(
                    "// {}  (value {why}, cannot be written)",
                    convar_line(&c.name, &c.value)
                )),
            },
            Placement::Comment(reason) if reason == "internal" => {
                internal.push(format!("// {}", convar_line(&c.name, &c.value)))
            }
            Placement::Comment(reason) => comments.push(with_comment(
                format!("// {}", convar_line(&c.name, &c.value)),
                &reason,
            )),
        }
        true
    };

    // Settings from the menu, in menu order and grouped like the menu
    let mut current_heading = String::new();
    for key in &index.order {
        let Some(c) = by_name.get(key) else { continue };
        let entry = &index.by_convar[key][0];
        if !matches!(placement(&c.name, index), (m, Placement::Active) if m == module) {
            continue;
        }
        if entry.heading != current_heading {
            if !current_heading.is_empty() {
                lines.push(String::new());
            }
            lines.push(format!("// ----- {} -----", entry.heading));
            current_heading = entry.heading.clone();
        }
        emit(c, &entry.label, &mut lines, ledger);
        written.insert(key.clone());
    }
    if !current_heading.is_empty() {
        lines.push(String::new());
    }

    // Saved settings that are not in the menu
    let mut others = Vec::new();
    for c in &input.desired.convars {
        let key = c.name.to_ascii_lowercase();
        if written.contains(&key) {
            continue;
        }
        if emit(c, "", &mut others, ledger) {
            written.insert(key);
        }
    }
    if !others.is_empty() {
        lines.push("// ----- Not in the settings menu -----".into());
        lines.extend(others);
        lines.push(String::new());
    }
    if !comments.is_empty() {
        lines.push("// ----- Saved, but not settable from a cfg file -----".into());
        lines.extend(comments);
        lines.push(String::new());
    }
    if !internal.is_empty() {
        lines.push(
            "// ----- Internal state saved by the game (UI state, caches, timestamps) -----".into(),
        );
        lines.push("// Not settings, so they are not applied. Listed so nothing the game saved is left out.".into());
        lines.extend(internal);
        lines.push(String::new());
    }
    if module == Module::Graphics {
        lines.extend(render_video_comments(input, ledger));
    }
    lines.push(format!("echo \"[autoexec] {} loaded\"", module.file_name()));
    lines
}

fn render_video_comments(input: &RenderInput, ledger: &mut Ledger) -> Vec<String> {
    let mut labels: HashMap<String, String> = HashMap::new();
    for c in input
        .schema
        .tabs
        .iter()
        .flat_map(|t| &t.sections)
        .flat_map(|s| &s.controls)
    {
        for k in &c.video_keys {
            labels
                .entry(k.clone())
                .or_insert_with(|| english(input.schema, c.label.as_deref()));
        }
    }
    let mut lines = vec![
        "// ----- Video settings (cs2_video.txt) -----".into(),
        "// CS2 reads these from cs2_video.txt, not from the console. Edit them in the app.".into(),
    ];
    for (k, v) in input.video {
        ledger.add("video", k);
        let line = format!("// {k:<40} \"{v}\"");
        lines.push(match labels.get(k) {
            Some(l) => format!("{line:<64} {l}"),
            None => line,
        });
    }
    lines.push(String::new());
    lines
}

/// Key name in console syntax. The backslash key stays unquoted so `"\"` can never be read as
/// an escaped quote.
fn key_name(key: &str) -> String {
    if key == "\\" {
        key.to_owned()
    } else {
        format!("\"{key}\"")
    }
}

fn bind_line(key: &str, command: &str) -> String {
    format!("bind {} \"{command}\"", key_name(key))
}

fn push_bind(lines: &mut Vec<String>, key: &str, command: &str, label: &str) {
    if command.contains('"') {
        lines.push(format!(
            "// {}  (command contains a quote character, cannot be written)",
            bind_line(key, command)
        ));
        return;
    }
    let rebinds = command.split(';').any(|part| {
        let mut words = part.split_whitespace();
        words.any(|w| w.eq_ignore_ascii_case("bind") || w.eq_ignore_ascii_case("unbind"))
    });
    if rebinds {
        lines.push(
            "// NOTE: the next bind runs \"bind\" when pressed and changes other keys.".into(),
        );
    }
    lines.push(with_comment(bind_line(key, command), label));
}

fn render_binds(input: &RenderInput, index: &MenuIndex, ledger: &mut Ledger) -> Vec<String> {
    let mut lines = header(input, "binds.cfg", Module::Binds.description());
    lines.push(
        "// Every key binding the game uses: the stock bindings with your changes applied.".into(),
    );
    lines.push("// Menu actions without a key are listed as comments.".into());
    lines.push(String::new());

    let binds = &input.desired.bindings.keys;
    let mut used: HashSet<String> = HashSet::new();
    let mut current_heading = String::new();
    let mut seen_actions: HashSet<String> = HashSet::new();
    for entry in &index.key_binders {
        let Some(action) = entry.control.bind.as_deref() else {
            continue;
        };
        if !seen_actions.insert(action.to_ascii_lowercase()) {
            continue;
        }
        if entry.heading != current_heading {
            if !current_heading.is_empty() {
                lines.push(String::new());
            }
            lines.push(format!("// ----- {} -----", entry.heading));
            current_heading = entry.heading.clone();
        }
        let mut any = false;
        for (key, command) in binds {
            if used.contains(&key.to_ascii_lowercase()) {
                continue;
            }
            let first = command.split(';').next().unwrap_or("").trim();
            if command.trim().eq_ignore_ascii_case(action) || first.eq_ignore_ascii_case(action) {
                ledger.add("bind", key);
                used.insert(key.to_ascii_lowercase());
                let label = if command.trim().eq_ignore_ascii_case(action) {
                    entry.label.clone()
                } else {
                    format!("{} (+ more commands)", entry.label)
                };
                push_bind(&mut lines, key, command, &label);
                any = true;
            }
        }
        if !any {
            lines.push(with_comment(
                format!("// (not bound)  {action}"),
                &entry.label,
            ));
        }
    }
    if !current_heading.is_empty() {
        lines.push(String::new());
    }

    let others: Vec<_> = binds
        .iter()
        .filter(|(k, _)| !used.contains(&k.to_ascii_lowercase()))
        .collect();
    if !others.is_empty() {
        lines.push("// ----- Other bindings (not in the settings menu) -----".into());
        for (key, command) in others {
            ledger.add("bind", key);
            push_bind(&mut lines, key, command, "");
        }
        lines.push(String::new());
    }

    // Keys the game binds on its own (stock, or saved in its own key file) that should be
    // free: without an `unbind` they keep their binding
    let mut removed: Vec<&String> = Vec::new();
    for (key, _) in input.stock.keys.iter().chain(&input.game.keys) {
        let wanted = binds.iter().any(|(b, _)| b.eq_ignore_ascii_case(key));
        let listed = removed.iter().any(|r| r.eq_ignore_ascii_case(key));
        if !wanted && !listed {
            removed.push(key);
        }
    }
    if !removed.is_empty() {
        lines.push("// ----- Keys you unbound (the game binds them otherwise) -----".into());
        for key in removed {
            ledger.add("unbind", key);
            lines.push(format!("unbind {}", key_name(key)));
        }
        lines.push(String::new());
    }

    lines.push("// ----- Mouse axes (MOUSE_Y \"!pitch\" = inverted mouse) -----".into());
    for (axis, command) in &input.desired.bindings.analog {
        ledger.add("analog", axis);
        lines.push(bind_line(axis, command));
    }
    lines.push(String::new());
    lines.push("echo \"[autoexec] binds.cfg loaded\"".into());
    lines
}

fn render_autoexec(input: &RenderInput) -> Vec<String> {
    let mut lines = header(
        input,
        AUTOEXEC,
        "Runs at game start and execs all setting files",
    );
    lines.push(
        "// Turn autoexec off in the app before changing settings in game, then take the".into(),
    );
    lines.push("// game's values over in the app and write the files again.".into());
    lines.push(String::new());
    for m in MODULES {
        lines.push(format!("exec {DIR}/{}", m.name()));
    }
    if !cycle_items(input).is_empty() {
        lines.push(format!("exec {}", CYCLE.trim_end_matches(".cfg")));
    }
    if input.exec_custom {
        lines.push(format!("exec {DIR}/custom"));
    }
    lines.push(String::new());
    lines.push("echo \"[autoexec] all settings loaded\"".into());
    lines
}

/// One-file layout: the module contents (without their headers and `loaded` echos), the
/// crosshair cycle as aliases, and `custom.cfg` last when there is one.
fn render_single(input: &RenderInput, modules: &[(Module, Vec<String>)]) -> Vec<String> {
    let mut lines = header(input, AUTOEXEC, "Runs at game start and holds all settings");
    let custom_note = if input.exec_custom {
        "// Own aliases / scripts belong in autoexec_studio/custom.cfg, which runs last."
    } else {
        "// Own aliases / scripts: create autoexec_studio/custom.cfg and write the files again."
    };
    lines[HEADER_LINES - 2] = custom_note.into();
    lines.insert(HEADER_LINES - 2, format!("{LAYOUT_HEADER}{LAYOUT_SINGLE}"));
    lines.push(
        "// Turn autoexec off in the app before changing settings in game, then take the".into(),
    );
    lines.push("// game's values over in the app and write the files again.".into());
    lines.push(String::new());
    let rule = format!("// {}", "=".repeat(90));
    for (module, body) in modules {
        lines.push(rule.clone());
        lines.push(format!("// {} - {}", module.name(), module.description()));
        lines.push(rule.clone());
        let body = &body[HEADER_LINES.min(body.len())..];
        let body = match body.last() {
            Some(l) if l.starts_with("echo ") => &body[..body.len() - 1],
            _ => body,
        };
        lines.extend(body.iter().cloned());
        if lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(String::new());
        }
    }
    let cycle = render_cycle_inline(&cycle_items(input));
    if !cycle.is_empty() {
        lines.push(rule.clone());
        lines.push("// crosshair cycle - Crosshairs of the app's list for the cycle key".into());
        lines.push(rule);
        lines.extend(cycle);
        lines.push(String::new());
    }
    if input.exec_custom {
        lines.push(format!("exec {DIR}/custom"));
        lines.push(String::new());
    }
    lines.push("echo \"[autoexec] all settings loaded\"".into());
    lines
}

/// Longest alias body of the one-file cycle, well below the console's line limit.
const ALIAS_BODY_MAX: usize = 200;

/// The crosshair cycle inside `autoexec.cfg`: the values of each step go into short aliases
/// (`aes_xhair_<n>_<part>`), and `aes_xhair_<n>` runs them and moves `nextcross` on.
fn render_cycle_inline(items: &[&Crosshair]) -> Vec<String> {
    let mut lines = Vec::new();
    if items.is_empty() {
        return lines;
    }
    lines.push(format!(
        "{CYCLE_HEADER}{}",
        items
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ));
    let n = items.len();
    for (i, c) in items.iter().enumerate() {
        let step = i + 1;
        lines.push(format!("// ----- {step}/{n}: {} -----", echo_text(&c.name)));
        let mut parts: Vec<String> = Vec::new();
        let mut current = String::new();
        for (name, value) in &c.values {
            if value.is_empty() || value.contains(char::is_whitespace) {
                lines.push(format!(
                    "// {}  (value cannot go into an alias)",
                    convar_line(name, value)
                ));
                continue;
            }
            let command = format!("{name} {value}");
            if !current.is_empty() && current.len() + 2 + command.len() > ALIAS_BODY_MAX {
                parts.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push_str("; ");
            }
            current.push_str(&command);
        }
        if !current.is_empty() {
            parts.push(current);
        }
        let mut run: Vec<String> = Vec::new();
        for (p, body) in parts.iter().enumerate() {
            let alias = format!("aes_xhair_{step}_{}", p + 1);
            lines.push(format!("alias {alias} \"{body}\""));
            run.push(alias);
        }
        run.push(format!(
            "echo [autoexec] crosshair {step}/{n}: {}",
            echo_text(&c.name)
        ));
        run.push(format!("alias {CYCLE_ALIAS} aes_xhair_{}", step % n + 1));
        lines.push(format!("alias aes_xhair_{step} \"{}\"", run.join("; ")));
    }
    lines.push(format!("alias {CYCLE_ALIAS} aes_xhair_1"));
    lines
}

/// First version of `custom.cfg`. Commands of a hand-made `autoexec.cfg` are carried over
/// so aliases such as `nextcross` keep working.
pub fn render_custom(now: &str, previous_autoexec: Option<&str>) -> String {
    let mut lines = vec![
        "// custom.cfg - your own aliases, scripts and extra commands.".to_owned(),
        format!("// Created by {TOOL} on {now}. The app never overwrites this file."),
        "// It runs last from autoexec.cfg, so anything here wins over the generated files.".into(),
        String::new(),
    ];
    if let Some(text) = previous_autoexec {
        lines.push(format!(
            "// Carried over from your previous hand-made autoexec.cfg on {now}"
        ));
        let generated: HashSet<String> = MODULES
            .iter()
            .map(|m| m.name().to_owned())
            .chain(["autoexec".to_owned(), "custom".to_owned()])
            .collect();
        for line in text.lines() {
            let t = line.trim();
            let is_exec_of_ours = t
                .strip_prefix("exec ")
                .map(|f| {
                    let f = f.trim().trim_matches('"').trim_end_matches(".cfg");
                    let f = f.strip_prefix(&format!("{DIR}/")).unwrap_or(f);
                    f.to_ascii_lowercase()
                })
                .is_some_and(|f| generated.contains(&f));
            if is_exec_of_ours {
                lines.push(format!("// {line}   (now run by autoexec.cfg)"));
            } else {
                lines.push(line.to_owned());
            }
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

/// Crosshairs of the cycle, in order; ids missing from the list are skipped.
fn cycle_items<'a>(input: &RenderInput<'a>) -> Vec<&'a Crosshair> {
    input
        .desired
        .crosshair_cycle
        .iter()
        .filter_map(|id| input.crosshairs.iter().find(|c| &c.id == id))
        .collect()
}

/// Text safe inside a quoted `echo`.
fn echo_text(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '"' | ';' | '\n' | '\r'))
        .collect()
}

/// The cycle files: `xhair_<n>.cfg` sets the values of the nth crosshair, `xhair_cycle.cfg`
/// chains them with aliases (`nextcross` runs step 1 first). Values live in files, not in the
/// alias bodies, which keeps the aliases short. Empty when no crosshair is selected.
pub fn render_cycle(
    items: &[&Crosshair],
    header: &dyn Fn(&str, &str) -> Vec<String>,
) -> Vec<(String, String)> {
    let mut files = Vec::new();
    if items.is_empty() {
        return files;
    }
    let n = items.len();
    for (i, c) in items.iter().enumerate() {
        let path = cycle_step_path(i + 1);
        let mut lines = header(&path, &format!("Crosshair {} of the cycle", i + 1));
        lines.push(format!("// ----- {} -----", echo_text(&c.name)));
        for (name, value) in &c.values {
            lines.push(convar_line(name, value));
        }
        lines.push(String::new());
        lines.push(format!(
            "echo \"[autoexec] crosshair {}/{n}: {}\"",
            i + 1,
            echo_text(&c.name)
        ));
        files.push((path, lines.join("\n") + "\n"));
    }
    let mut lines = header(CYCLE, "Crosshair cycle of the app's crosshair list");
    lines.push(format!(
        "{CYCLE_HEADER}{}",
        items
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ));
    lines.push(String::new());
    for (i, c) in items.iter().enumerate() {
        let step = cycle_step_path(i + 1);
        lines.push(with_comment(
            format!(
                "alias aes_xhair_{} \"exec {}; alias {CYCLE_ALIAS} aes_xhair_{}\"",
                i + 1,
                step.trim_end_matches(".cfg"),
                (i + 1) % n + 1
            ),
            &echo_text(&c.name),
        ));
    }
    lines.push(format!("alias {CYCLE_ALIAS} aes_xhair_1"));
    files.push((CYCLE.to_owned(), lines.join("\n") + "\n"));
    files
}

/// The written cycle files no longer match the list (a crosshair of the cycle was changed,
/// renamed or deleted since the last write). Comments and blank lines are ignored.
pub fn cycle_outdated(cfg_dir: &Path, list: &[Crosshair]) -> bool {
    let autoexec = fs::read_to_string(cfg_dir.join(AUTOEXEC))
        .or_else(|_| fs::read_to_string(cfg_dir.join(AUTOEXEC_DISABLED)));
    if let Ok(text) = &autoexec
        && read_layout(text) == Layout::Single
    {
        let ids = read_cycle_ids(text);
        let items: Vec<&Crosshair> = ids
            .iter()
            .filter_map(|id| list.iter().find(|c| &c.id == id))
            .collect();
        if items.len() != ids.len() {
            return true;
        }
        let have: HashSet<&str> = text.lines().map(str::trim).collect();
        return render_cycle_inline(&items)
            .iter()
            .any(|l| !l.starts_with("//") && !have.contains(l.as_str()));
    }
    let Ok(text) = fs::read_to_string(cfg_dir.join(CYCLE)) else {
        return false;
    };
    let ids = read_cycle_ids(&text);
    let items: Vec<&Crosshair> = ids
        .iter()
        .filter_map(|id| list.iter().find(|c| &c.id == id))
        .collect();
    if items.len() != ids.len() {
        return true;
    }
    let body = |t: &str| {
        t.lines()
            .map(str::trim)
            // The header (comments and the blank line after it) is not compared
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    render_cycle(&items, &|_, _| Vec::new())
        .iter()
        .any(|(name, new)| {
            fs::read_to_string(cfg_dir.join(name)).map_or(true, |old| body(&old) != body(new))
        })
}

pub struct Rendered {
    /// File name in the cfg folder -> content.
    pub files: Vec<(String, String)>,
    pub errors: Vec<String>,
}

/// Renders the module files and `autoexec.cfg`, and checks that every saved entry was written
/// exactly once.
pub fn render(input: &RenderInput) -> Rendered {
    let index = MenuIndex::new(input.schema);
    let mut ledger = Ledger::default();
    let mut files = Vec::new();
    let modules: Vec<(Module, Vec<String>)> = MODULES
        .into_iter()
        .map(|module| {
            let lines = if module == Module::Binds {
                render_binds(input, &index, &mut ledger)
            } else {
                render_convar_module(module, input, &index, &mut ledger)
            };
            (module, lines)
        })
        .collect();
    match input.desired.layout {
        Layout::Modules => {
            for (module, lines) in &modules {
                files.push((module.path(), lines.join("\n") + "\n"));
            }
            files.extend(render_cycle(&cycle_items(input), &|file, description| {
                header(input, file, description)
            }));
            files.push((
                AUTOEXEC.to_owned(),
                render_autoexec(input).join("\n") + "\n",
            ));
        }
        Layout::Single => files.push((
            AUTOEXEC.to_owned(),
            render_single(input, &modules).join("\n") + "\n",
        )),
    }

    let mut expected: Vec<String> = Vec::new();
    expected.extend(
        input
            .desired
            .convars
            .iter()
            .map(|c| format!("convar:{}", c.name)),
    );
    expected.extend(
        input
            .desired
            .bindings
            .keys
            .iter()
            .map(|(k, _)| format!("bind:{k}")),
    );
    expected.extend(
        input
            .desired
            .bindings
            .analog
            .iter()
            .map(|(k, _)| format!("analog:{k}")),
    );
    expected.extend(input.video.iter().map(|(k, _)| format!("video:{k}")));
    let expected: HashSet<String> = expected.iter().map(|e| e.to_ascii_lowercase()).collect();
    let mut errors = Vec::new();
    for e in &expected {
        match ledger.seen.get(e) {
            None => errors.push(format!("{e} was not written to any file")),
            Some(1) => {}
            Some(n) => errors.push(format!("{e} was written {n} times")),
        }
    }
    for e in ledger.seen.keys() {
        if !expected.contains(e) && !e.starts_with("unbind:") {
            errors.push(format!("{e} was written but is not a saved setting"));
        }
    }
    errors.sort();
    Rendered { files, errors }
}

/// Content without the `// Generated :` line, to tell real changes from a new date.
pub fn without_date(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("// Generated :") && !l.starts_with("// Created by "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use crate::schema::{self, EnumOption, GameBuild, LocalizedText, Section, Tab};

    fn schema() -> Schema {
        let mut sens = Control::new(
            "Kb/sensitivity".into(),
            ControlKind::Slider,
            Target::Cfg {
                module: Module::Input,
            },
        );
        sens.convar = Some("sensitivity".into());
        sens.label = Some("#Sens".into());
        sens.min = Some(0.0);
        sens.max = Some(8.0);
        let mut duck = Control::new(
            "Kb/duck".into(),
            ControlKind::Dropdown,
            Target::Cfg {
                module: Module::Input,
            },
        );
        duck.convar = Some("option_duck_method".into());
        duck.options = vec![
            EnumOption {
                value: "0".into(),
                label: None,
                video_values: vec![],
            },
            EnumOption {
                value: "1".into(),
                label: None,
                video_values: vec![],
            },
        ];
        let mut eq = Control::new(
            "Audio/eq".into(),
            ControlKind::Dropdown,
            Target::Unsupported {
                reason: "not stored".into(),
            },
        );
        eq.convar = Some("snd_eq_profile".into());
        let mut jump = Control::new(
            "Kb/jump".into(),
            ControlKind::KeyBinder,
            Target::Cfg {
                module: Module::Binds,
            },
        );
        jump.bind = Some("+jump".into());
        jump.label = Some("Jump".into());
        let mut attack = jump.clone();
        attack.id = "Kb/attack".into();
        attack.bind = Some("+attack".into());
        attack.label = Some("Fire".into());
        let mut pitch = Control::new(
            "Kb/pitch".into(),
            ControlKind::AnalogBindDropdown,
            Target::Cfg {
                module: Module::Binds,
            },
        );
        pitch.axis = Some("MOUSE_Y".into());
        pitch.options = ["pitch", "!pitch"]
            .iter()
            .map(|v| EnumOption {
                value: (*v).into(),
                label: None,
                video_values: vec![],
            })
            .collect();
        let mut strings = BTreeMap::new();
        strings.insert(
            "sens".into(),
            LocalizedText {
                en: Some("Mouse Sensitivity".into()),
                tr: None,
            },
        );
        Schema {
            format: schema::SCHEMA_FORMAT,
            game: GameBuild {
                build_id: Some("1".into()),
                client_version: None,
                patch_version: None,
            },
            extracted_at: String::new(),
            tabs: vec![Tab {
                id: "Kb".into(),
                label: "Keyboard".into(),
                source: String::new(),
                hidden: false,
                sections: vec![Section {
                    id: "s".into(),
                    label: Some("Mouse".into()),
                    controls: vec![sens, duck, eq, jump, attack, pitch],
                }],
            }],
            chat_wheel: None,
            video_presets: vec![],
            strings,
            warnings: vec![],
        }
    }

    fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    fn account() -> Account {
        Account {
            account_id: 1,
            steam_id64: "76561197960265729".into(),
            persona_name: Some("Tester".into()),
            cfg_dir: PathBuf::new(),
            last_saved_ms: None,
        }
    }

    fn saved() -> Vec<(String, String, &'static str)> {
        [
            ("sensitivity", "1.5", "user"),
            ("option_duck_method", "false", "user"),
            ("snd_eq_profile", "2", "user"),
            ("cachedvalue_count_teammates", "123", "user"),
            ("cl_custom_thing", "hello world", "user"),
            ("fps_max", "400", "machine"),
        ]
        .iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), *c))
        .collect()
    }

    #[test]
    fn cfg_values_win_when_active() {
        let cfg = CfgState {
            active: true,
            convars: pairs(&[("sensitivity", "2"), ("fps_max", "400.0")]),
            bindings: Bindings {
                keys: pairs(&[("z", UNBOUND), ("`", "nextcross")]),
                analog: vec![],
            },
            ..Default::default()
        };
        let saved_binds = Bindings {
            keys: pairs(&[("z", "radio"), ("SPACE", "+jump")]),
            analog: pairs(&[("MOUSE_Y", "pitch")]),
        };
        let d = desired(&saved(), &saved_binds, cfg);
        let sens = d.convars.iter().find(|c| c.name == "sensitivity").unwrap();
        assert_eq!(sens.value, "2");
        assert!(sens.from_cfg);
        let fps = d.convars.iter().find(|c| c.name == "fps_max").unwrap();
        assert!(
            !fps.from_cfg,
            "same value written differently is not a change"
        );
        let duck = d
            .convars
            .iter()
            .find(|c| c.name == "option_duck_method")
            .unwrap();
        assert_eq!(duck.value, "0");
        assert_eq!(
            d.bindings.keys,
            pairs(&[("SPACE", "+jump"), ("`", "nextcross")])
        );
    }

    #[test]
    fn validates_edits_against_the_menu() {
        let s = schema();
        let mut edits = Edits::default();
        edits.convars.insert("sensitivity".into(), "3.5".into());
        assert!(validate(&s, &edits, &[]).is_empty());
        // fps_max 0 (no limit) is allowed below the slider range, other values are not
        let real = crate::store::bundled();
        let one = |name: &str, value: &str| Edits {
            convars: BTreeMap::from([(name.to_owned(), value.to_owned())]),
            ..Default::default()
        };
        assert!(validate(&real, &one("fps_max", "0"), &[]).is_empty());
        assert_eq!(validate(&real, &one("fps_max", "10"), &[]).len(), 1);
        assert_eq!(
            validate(&real, &one("csgo_map_preview_scale", "0"), &[]).len(),
            1
        );
        edits.convars.insert("sensitivity".into(), "9".into());
        edits
            .convars
            .insert("option_duck_method".into(), "5".into());
        edits.convars.insert("snd_eq_profile".into(), "1".into());
        edits
            .convars
            .insert("cl_custom_thing".into(), "a\"; quit".into());
        edits.analog.insert("MOUSE_Y".into(), "!pitch".into());
        let errors = validate(&s, &edits, &[]);
        assert_eq!(errors.len(), 4, "{errors:?}");
        assert!(errors.iter().any(|e| e.starts_with("sensitivity:")));
        assert!(errors.iter().any(|e| e.contains("not stored")));
        assert!(errors.iter().any(|e| e.contains("quote")));
    }

    #[test]
    fn renders_every_entry_exactly_once() {
        let s = schema();
        let stock = Bindings {
            keys: pairs(&[("SPACE", "+jump"), ("MOUSE1", "+attack"), ("z", "radio")]),
            analog: pairs(&[("MOUSE_X", "yaw"), ("MOUSE_Y", "pitch")]),
        };
        let saved_binds = Bindings {
            keys: pairs(&[
                ("SPACE", "+jump"),
                ("MOUSE1", "+attack"),
                ("`", "nextcross"),
                ("\\", "toggleconsole"),
            ]),
            analog: pairs(&[("MOUSE_X", "yaw"), ("MOUSE_Y", "pitch")]),
        };
        let d = desired(&saved(), &saved_binds, CfgState::default());
        let mut edits = Edits::default();
        edits.convars.insert("sensitivity".into(), "2.25".into());
        edits.analog.insert("MOUSE_Y".into(), "!pitch".into());
        let d = apply_edits(&d, &edits);
        let video = pairs(&[("setting.fullscreen", "1")]);
        let acc = account();
        let input = RenderInput {
            schema: &s,
            account: &acc,
            desired: &d,
            stock: &stock,
            game: &stock,
            video: &video,
            crosshairs: &[],
            exec_custom: true,
            now: "2026-12-07 22:00:00",
        };
        let r = render(&input);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let file = |n: &str| {
            &r.files
                .iter()
                .find(|(f, _)| f == n || f.ends_with(&format!("/{n}")))
                .unwrap()
                .1
        };

        let input_cfg = file("input.cfg");
        assert!(input_cfg.starts_with("// @generated by Autoexec Studio"));
        assert!(input_cfg.contains("// ----- Keyboard > Mouse -----"));
        assert!(input_cfg.contains("sensitivity                                      2.25"));
        assert!(input_cfg.contains("// Mouse Sensitivity"));
        assert!(input_cfg.contains("option_duck_method                               0"));

        let audio = file("audio.cfg");
        assert!(audio.contains("// snd_eq_profile"));
        assert!(audio.contains("not stored"));

        let misc = file("misc.cfg");
        assert!(misc.contains("cl_custom_thing                                  \"hello world\""));
        assert!(misc.contains("// cachedvalue_count_teammates"));

        let graphics = file("graphics.cfg");
        assert!(graphics.contains("fps_max                                          400"));
        assert!(graphics.contains("// setting.fullscreen"));

        let binds = file("binds.cfg");
        assert!(binds.contains("bind \"SPACE\" \"+jump\""));
        assert!(binds.contains("bind \"`\" \"nextcross\""));
        assert!(binds.contains(r#"bind \ "toggleconsole""#));
        assert!(binds.contains("unbind \"z\""));
        assert!(binds.contains("bind \"MOUSE_Y\" \"!pitch\""));

        let autoexec = file("autoexec.cfg");
        assert!(autoexec.contains("exec autoexec_studio/binds\nexec autoexec_studio/input"));
        assert!(autoexec.contains("exec autoexec_studio/misc\nexec autoexec_studio/custom"));
    }

    #[test]
    fn reads_back_what_it_writes() {
        let s = schema();
        let stock = Bindings {
            keys: pairs(&[("SPACE", "+jump"), ("z", "radio")]),
            analog: pairs(&[("MOUSE_X", "yaw"), ("MOUSE_Y", "pitch")]),
        };
        let saved_binds = Bindings {
            keys: pairs(&[("SPACE", "+jump")]),
            analog: pairs(&[("MOUSE_X", "yaw"), ("MOUSE_Y", "!pitch")]),
        };
        let d = desired(&saved(), &saved_binds, CfgState::default());
        let acc = account();
        let input = RenderInput {
            schema: &s,
            account: &acc,
            desired: &d,
            stock: &stock,
            game: &stock,
            video: &[],
            crosshairs: &[],
            exec_custom: true,
            now: "2026-12-07 22:00:00",
        };
        let r = render(&input);
        let dir = std::env::temp_dir().join(format!("aes-gen-test-{}", std::process::id()));
        fs::create_dir_all(dir.join(DIR)).unwrap();
        for (name, text) in &r.files {
            fs::write(dir.join(name), text).unwrap();
        }
        let cfg = read_cfg_state(&dir, &stock);
        assert!(cfg.active);
        assert_eq!(cfg.files.len(), 10);
        let again = desired(&saved(), &saved_binds, cfg);
        assert!(
            again.convars.iter().all(|c| !c.from_cfg),
            "{:?}",
            again.convars
        );
        assert_eq!(again.bindings, d.bindings);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn applies_bind_edits() {
        let saved_binds = Bindings {
            keys: pairs(&[("SPACE", "+jump"), ("z", "radio")]),
            analog: vec![],
        };
        let d = desired(&saved(), &saved_binds, CfgState::default());
        let mut edits = Edits::default();
        edits.binds.insert("Z".into(), String::new());
        edits.binds.insert("SPACE".into(), "+duck".into());
        edits.binds.insert("F9".into(), "say hi".into());
        let out = apply_edits(&d, &edits);
        assert_eq!(
            out.bindings.keys,
            pairs(&[("SPACE", "+duck"), ("F9", "say hi")])
        );
        edits.binds.insert("bad key".into(), "x".into());
        edits.binds.insert("F8".into(), "say \"hi\"".into());
        assert_eq!(validate(&schema(), &edits, &[]).len(), 2);
    }

    #[test]
    fn fullscreen_keeps_nowindowborder_like_the_game() {
        // The game saves Fullscreen as fullscreen 1 with nowindowborder still 1
        let real = crate::store::bundled();
        let video = pairs(&[
            ("setting.fullscreen", "0"),
            ("setting.nowindowborder", "1"),
            ("setting.coop_fullscreen", "1"),
        ]);
        let mut edits = Edits::default();
        edits.video.insert("setting.fullscreen".into(), "1".into());
        edits
            .video
            .insert("setting.coop_fullscreen".into(), "0".into());
        assert!(validate(&real, &edits, &video).is_empty());
        // fullscreen 0 without coop_fullscreen is a window, not Fullscreen Windowed
        let mode = real
            .tabs
            .iter()
            .flat_map(|t| &t.sections)
            .flat_map(|s| &s.controls)
            .find(|c| c.element_id.as_deref() == Some("DisplayModeEnum"))
            .unwrap();
        let fsw = &mode.options[2].video_values;
        assert!(fsw.contains(&("setting.coop_fullscreen".into(), "1".into())));
    }

    #[test]
    fn validates_video_combinations() {
        let mut s = schema();
        let mut mode = Control::new("Video/mode".into(), ControlKind::Dropdown, Target::Video);
        mode.video_keys = vec!["setting.fullscreen".into(), "setting.nowindowborder".into()];
        mode.options = [("0", "0"), ("1", "0"), ("0", "1")]
            .iter()
            .enumerate()
            .map(|(i, (f, b))| EnumOption {
                value: i.to_string(),
                label: None,
                video_values: pairs(&[("setting.fullscreen", f), ("setting.nowindowborder", b)]),
            })
            .collect();
        let mut res = Control::new("Video/res".into(), ControlKind::Dropdown, Target::Video);
        res.video_keys = vec!["setting.defaultres".into()];
        res.dynamic_options = true;
        s.tabs[0].sections[0].controls.extend([mode, res]);
        let video = pairs(&[
            ("setting.fullscreen", "0"),
            ("setting.nowindowborder", "1"),
            ("setting.defaultres", "1440"),
        ]);

        let mut ok = Edits::default();
        ok.video.insert("setting.nowindowborder".into(), "0".into());
        ok.video.insert("setting.fullscreen".into(), "1".into());
        ok.video.insert("setting.defaultres".into(), "1920".into());
        assert!(validate(&s, &ok, &video).is_empty());
        assert_eq!(apply_video(&video, &ok)[0].1, "1");

        let mut bad = Edits::default();
        bad.video.insert("setting.fullscreen".into(), "1".into()); // 1 + borderless is no option
        bad.video.insert("setting.defaultres".into(), "wide".into());
        bad.video.insert("setting.unknown".into(), "1".into());
        assert_eq!(validate(&s, &bad, &video).len(), 3);
    }

    #[test]
    fn custom_cfg_carries_over_hand_made_autoexec() {
        let text = render_custom(
            "2026-12-07 22:00:00",
            Some("alias nextcross \"default\"\nexec binds\nexec mystuff\n"),
        );
        assert!(text.contains("alias nextcross \"default\""));
        assert!(text.contains("// exec binds   (now run by autoexec.cfg)"));
        assert!(text.contains("\nexec mystuff\n"));
    }
}
