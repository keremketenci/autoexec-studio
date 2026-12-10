//! Writing the cfg files: preview (what would change), apply (backup, then write), restore of a
//! backup and the autoexec on / off switch. Nothing under `Steam\userdata` is written while
//! CS2 runs or while that cannot be checked.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::backup::{BackupInfo, Backups};
use crate::cfgfile;
use crate::generate::{
    self, AUTOEXEC, AUTOEXEC_DISABLED, CUSTOM, CYCLE, Edits, LEGACY_CUSTOM, Layout, MODULES,
    RenderInput, without_date,
};
use crate::schema::Schema;
use crate::state::{AccountSettings, CurrentConvar, VIDEO};
use crate::steam::{Account, Environment};
use crate::vcfg;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum FileAction {
    Create,
    Update,
    Unchanged,
    Remove,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedFile {
    pub name: String,
    pub path: PathBuf,
    pub action: FileAction,
    pub old: Option<String>,
    /// `None` for removed files.
    pub new: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub files: Vec<PlannedFile>,
    /// Problems that block writing.
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// Identifies this exact set of changes; apply refuses if it no longer matches.
    pub fingerprint: String,
}

pub struct Context<'a> {
    pub env: &'a Environment,
    pub account: &'a Account,
    pub schema: &'a Schema,
    pub settings: &'a AccountSettings,
    pub edits: &'a Edits,
    pub crosshairs: &'a [crate::crosshairs::Crosshair],
    pub game_running: Option<bool>,
}

fn is_generated(text: &str) -> bool {
    cfgfile::parse(text).generated_by.is_some()
}

/// Edits that set a convar to the value the game saved itself are not checked against the menu:
/// the game wrote that value, so it accepts it (`viewmodel_presetpos 0` is outside the menu
/// options). Values with characters that would break the cfg line are still checked.
fn without_saved_values(edits: &Edits, saved: &[CurrentConvar]) -> Edits {
    let mut out = edits.clone();
    out.convars.retain(|name, value| {
        let from_game = saved
            .iter()
            .any(|c| c.name.eq_ignore_ascii_case(name) && generate::same_value(&c.value, value));
        !from_game || value.contains(['"', '\n', '\r', ';'])
    });
    out
}

pub fn plan(ctx: &Context) -> Plan {
    let cfg_dir = &ctx.env.cfg_dir;
    let checked = without_saved_values(ctx.edits, &ctx.settings.convars);
    let mut errors = generate::validate(ctx.schema, &checked, &ctx.settings.video);
    let mut warnings = Vec::new();
    let desired = generate::apply_edits(&ctx.settings.desired, ctx.edits);
    let video = generate::apply_video(&ctx.settings.video, ctx.edits);
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let single = desired.layout == Layout::Single;

    let read = |name: &str| fs::read_to_string(cfg_dir.join(name)).ok();
    let disabled = read(AUTOEXEC_DISABLED);
    let current_autoexec = read(AUTOEXEC).or_else(|| disabled.clone());
    let legacy_custom = read(LEGACY_CUSTOM);
    let custom_exists = cfg_dir.join(CUSTOM).is_file() || legacy_custom.is_some();
    let hand_made_autoexec = current_autoexec.as_deref().filter(|t| !is_generated(t));
    // One file: custom.cfg is only made when there is something to carry over into it
    let has_commands = |t: &str| {
        t.lines()
            .map(str::trim)
            .any(|l| !l.is_empty() && !l.starts_with("//"))
    };
    // One file and the user deletes the subfolder: no custom.cfg any more
    let remove_folder = single && ctx.edits.remove_leftover;
    let create_custom = !remove_folder
        && !cfg_dir.join(CUSTOM).is_file()
        && (!single || legacy_custom.is_some() || hand_made_autoexec.is_some_and(has_commands));
    let exec_custom = !remove_folder && (cfg_dir.join(CUSTOM).is_file() || create_custom);

    let rendered = generate::render(&RenderInput {
        schema: ctx.schema,
        account: ctx.account,
        desired: &desired,
        stock: &ctx.settings.stock_bindings,
        game: &ctx.settings.bindings,
        video: &video,
        crosshairs: ctx.crosshairs,
        exec_custom,
        now: &now,
    });
    errors.extend(rendered.errors);

    let mut files = Vec::new();
    for (name, new) in rendered.files {
        let path = cfg_dir.join(&name);
        let old = if name == AUTOEXEC {
            current_autoexec.clone()
        } else {
            read(&name)
        };
        let action = match &old {
            None => FileAction::Create,
            Some(o) if without_date(o) == without_date(&new) && path.is_file() => {
                FileAction::Unchanged
            }
            Some(_) => FileAction::Update,
        };
        let note = match &old {
            Some(o) if !is_generated(o) => Some(if name == AUTOEXEC && !custom_exists {
                "Hand-made file: its commands are carried over to the new custom.cfg.".to_owned()
            } else if name == AUTOEXEC {
                "Hand-made file: replaced. Move your own commands to custom.cfg (a backup is kept)."
                    .to_owned()
            } else {
                "Not made by a generator: replaced (a backup is kept).".to_owned()
            }),
            _ => None,
        };
        let new = if action == FileAction::Unchanged {
            old.clone()
        } else {
            Some(new)
        };
        files.push(PlannedFile {
            name,
            path,
            action,
            old,
            new,
            note,
        });
    }
    // One file: the subfolder stays unless the user asked to delete it
    if remove_folder {
        for name in generate::folder_files(cfg_dir) {
            let text = fs::read(cfg_dir.join(&name))
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            let note = if name == CUSTOM {
                if has_commands(&text) {
                    warnings.push(
                        "custom.cfg is deleted: its own commands no longer run (they stay in the backup)."
                            .into(),
                    );
                }
                "Your own file: deleted at your request (kept in the backup)."
            } else if name == crate::defaults::HELP_CFG {
                "Made again when needed (Advanced > Default values)."
            } else {
                "Not used with one autoexec.cfg."
            };
            files.push(PlannedFile {
                path: cfg_dir.join(&name),
                name,
                action: FileAction::Remove,
                old: Some(text),
                new: None,
                note: Some(note.into()),
            });
        }
    }
    // Cycle files no longer needed (shorter cycle or none)
    let entries = if single {
        None
    } else {
        fs::read_dir(cfg_dir.join(generate::DIR)).ok()
    };
    if let Some(entries) = entries {
        let mut stale: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|f| {
                generate::is_cycle_step_file(f) || format!("{}/{f}", generate::DIR) == CYCLE
            })
            .map(|f| format!("{}/{f}", generate::DIR))
            .filter(|name| !files.iter().any(|p: &PlannedFile| &p.name == name))
            .collect();
        stale.sort();
        for name in stale {
            let Some(text) = read(&name) else { continue };
            if !is_generated(&text) {
                continue;
            }
            files.push(PlannedFile {
                path: cfg_dir.join(&name),
                name,
                action: FileAction::Remove,
                old: Some(text),
                new: None,
                note: Some("Not part of the crosshair cycle any more.".into()),
            });
        }
    }
    let cycle_in_custom = desired
        .cfg
        .custom_aliases
        .iter()
        .any(|a| a.eq_ignore_ascii_case(generate::CYCLE_ALIAS));
    if !desired.crosshair_cycle.is_empty() && cycle_in_custom {
        warnings.push(format!(
            "custom.cfg also defines the alias {}: it runs last and replaces the app's crosshair cycle.",
            generate::CYCLE_ALIAS
        ));
    }
    if let Some(text) = disabled {
        warnings.push("Autoexec is turned off; writing turns it on again.".into());
        files.push(PlannedFile {
            name: AUTOEXEC_DISABLED.into(),
            path: cfg_dir.join(AUTOEXEC_DISABLED),
            action: FileAction::Remove,
            old: Some(text),
            new: None,
            note: Some("Replaced by autoexec.cfg.".into()),
        });
    }
    if create_custom {
        let (new, note) = match &legacy_custom {
            Some(text) => (
                text.clone(),
                "Yours: moved from cfg/custom.cfg, content unchanged.",
            ),
            None => (
                generate::render_custom(&now, hand_made_autoexec),
                "Yours: created once, never overwritten.",
            ),
        };
        files.push(PlannedFile {
            name: CUSTOM.into(),
            path: cfg_dir.join(CUSTOM),
            action: FileAction::Create,
            old: None,
            new: Some(new),
            note: Some(note.into()),
        });
        if let Some(text) = legacy_custom {
            files.push(PlannedFile {
                name: LEGACY_CUSTOM.into(),
                path: cfg_dir.join(LEGACY_CUSTOM),
                action: FileAction::Remove,
                old: Some(text),
                new: None,
                note: Some(format!("Moved to {CUSTOM}.")),
            });
        }
    }
    // Files from before the subfolder: generated ones move, hand-made ones stay untouched
    for module in MODULES {
        let name = module.file_name();
        let Some(text) = read(&name) else { continue };
        if is_generated(&text) {
            let to = if single {
                AUTOEXEC.to_owned()
            } else {
                module.path()
            };
            files.push(PlannedFile {
                path: cfg_dir.join(&name),
                note: Some(format!("Moved to {to}.")),
                name,
                action: FileAction::Remove,
                old: Some(text),
                new: None,
            });
        } else {
            warnings.push(format!(
                "cfg/{name} is not made by the app: it is left as it is, but autoexec.cfg no longer runs it."
            ));
        }
    }
    if let Some(text) = read(crate::defaults::LEGACY_HELP_CFG) {
        files.push(PlannedFile {
            name: crate::defaults::LEGACY_HELP_CFG.into(),
            path: cfg_dir.join(crate::defaults::LEGACY_HELP_CFG),
            action: FileAction::Remove,
            old: Some(text),
            new: None,
            note: Some(format!(
                "Old place of the help file; it is made again as {} when needed.",
                crate::defaults::HELP_CFG
            )),
        });
    }
    if video != ctx.settings.video {
        let path = ctx.account.cfg_dir.join(VIDEO);
        match fs::read_to_string(&path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|old| {
                let changes: Vec<(String, String)> = ctx
                    .edits
                    .video
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                vcfg::set_video_values(&old, &changes).map(|new| (old, new))
            }) {
            Ok((old, new)) => {
                if ctx.game_running != Some(false) {
                    errors.push(
                        "Close CS2 to change video settings: cs2_video.txt is not written while the game runs."
                            .into(),
                    );
                }
                files.push(PlannedFile {
                    name: VIDEO.into(),
                    path,
                    action: FileAction::Update,
                    old: Some(old),
                    new: Some(new),
                    note: Some("Video settings of this Steam account.".into()),
                });
            }
            Err(e) => errors.push(e),
        }
    }
    if ctx.game_running != Some(false) {
        warnings.push(
            "CS2 is running (or its state is unknown): the new files apply at the next game start."
                .into(),
        );
    }
    for name in &ctx.settings.desired.cfg.custom_convars {
        if ctx
            .edits
            .convars
            .keys()
            .any(|k| k.eq_ignore_ascii_case(name))
        {
            warnings.push(format!(
                "{name} is also set in custom.cfg, which runs last and wins over this change."
            ));
        }
    }

    let mut hasher = DefaultHasher::new();
    for f in &files {
        (&f.name, f.action, &f.new.as_deref().map(without_date)).hash(&mut hasher);
    }
    Plan {
        files,
        errors,
        warnings,
        fingerprint: format!("{:016x}", hasher.finish()),
    }
}

/// Refuses paths under `Steam\userdata` unless CS2 is known not to run.
pub fn check_writable(
    env: &Environment,
    path: &Path,
    game_running: Option<bool>,
) -> Result<(), String> {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let userdata = norm(&env.steam_root.join("userdata"));
    if norm(path).starts_with(&userdata) && game_running != Some(false) {
        return Err(format!(
            "{}: CS2 is running (or its state is unknown), files under Steam\\userdata are not written",
            path.display()
        ));
    }
    Ok(())
}

pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("aes-tmp");
    fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    pub backup: Option<BackupInfo>,
    pub written: Vec<String>,
    pub removed: Vec<String>,
}

/// `also_backup`: app files the caller changes together with this write (the active profile),
/// so one restore brings both back.
pub fn apply(
    ctx: &Context,
    backups: &Backups,
    fingerprint: &str,
    also_backup: &[PathBuf],
) -> Result<ApplyResult, String> {
    let plan = plan(ctx);
    if !plan.errors.is_empty() {
        return Err(plan.errors.join("\n"));
    }
    if plan.fingerprint != fingerprint {
        return Err("The files changed since the preview. Review the changes again.".into());
    }
    let changed: Vec<&PlannedFile> = plan
        .files
        .iter()
        .filter(|f| f.action != FileAction::Unchanged)
        .collect();
    for f in &changed {
        check_writable(ctx.env, &f.path, ctx.game_running)?;
    }
    if changed.is_empty() {
        return Ok(ApplyResult {
            backup: None,
            written: vec![],
            removed: vec![],
        });
    }
    // custom.cfg is the user's from now on: a restore must not remove it
    let to_backup: Vec<PathBuf> = changed
        .iter()
        .filter(|f| !(f.name == CUSTOM && f.action == FileAction::Create))
        .map(|f| f.path.clone())
        .chain(also_backup.iter().filter(|p| p.is_file()).cloned())
        .collect();
    let backup = backups.create(&to_backup, "Write cfg files")?;

    let mut written = Vec::new();
    let mut removed = Vec::new();
    // autoexec.cfg last, so it never execs a file that is not written yet
    let mut order = changed.clone();
    order.sort_by_key(|f| f.name == AUTOEXEC);
    for f in order {
        match (&f.action, &f.new) {
            (FileAction::Remove, _) => {
                fs::remove_file(&f.path).map_err(|e| format!("{}: {e}", f.path.display()))?;
                removed.push(f.name.clone());
            }
            (_, Some(text)) => {
                if f.name == CUSTOM && f.path.exists() {
                    continue;
                }
                if let Some(dir) = f.path.parent() {
                    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                write_atomic(&f.path, text)?;
                written.push(f.name.clone());
            }
            _ => {}
        }
    }
    // Only removed when empty (custom.cfg or the help file keep it)
    if !removed.is_empty() {
        let _ = fs::remove_dir(ctx.env.cfg_dir.join(generate::DIR));
    }
    Ok(ApplyResult {
        backup: Some(backup),
        written,
        removed,
    })
}

/// Puts the files of a backup back. The current files are backed up first, and files the
/// backed-up write created are removed (except `custom.cfg`).
pub fn restore(
    env: &Environment,
    backups: &Backups,
    id: &str,
    game_running: Option<bool>,
) -> Result<BackupInfo, String> {
    let info = backups
        .get(id)
        .ok_or_else(|| format!("backup {id} not found"))?;
    let created: Vec<&PathBuf> = info
        .created_files
        .iter()
        .filter(|p| p.file_name().is_none_or(|n| n != LEGACY_CUSTOM))
        .collect();
    let mut targets: Vec<PathBuf> = info.files.iter().map(|f| f.original.clone()).collect();
    targets.extend(created.iter().map(|p| (*p).clone()));
    for p in &targets {
        check_writable(env, p, game_running)?;
    }
    let safety = backups.create(&targets, &format!("Before restoring {id}"))?;
    for f in &info.files {
        let text = fs::read(info.dir.join(&f.stored)).map_err(|e| format!("{}: {e}", f.stored))?;
        if let Some(dir) = f.original.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = f.original.with_extension("aes-tmp");
        fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        fs::rename(&tmp, &f.original).map_err(|e| format!("{}: {e}", f.original.display()))?;
    }
    for p in created {
        if p.is_file() {
            fs::remove_file(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    Ok(safety)
}

/// Renames `autoexec.cfg` <-> `autoexec.cfg.disabled`.
pub fn set_autoexec(cfg_dir: &Path, enabled: bool) -> Result<(), String> {
    let on = cfg_dir.join(AUTOEXEC);
    let off = cfg_dir.join(AUTOEXEC_DISABLED);
    let (from, to) = if enabled { (&off, &on) } else { (&on, &off) };
    if to.is_file() && !from.is_file() {
        return Ok(());
    }
    if !from.is_file() {
        return Err("There is no autoexec.cfg yet. Write the cfg files first.".into());
    }
    if to.is_file() {
        return Err(format!(
            "Both autoexec.cfg and autoexec.cfg.disabled exist in {}. Remove one of them.",
            cfg_dir.display()
        ));
    }
    fs::rename(from, to).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{CfgState, Desired};
    use crate::schema::{GameBuild, SCHEMA_FORMAT};
    use crate::steam::GameVersion;
    use crate::vcfg::Bindings;
    use std::collections::BTreeMap;

    struct Fixture {
        root: PathBuf,
        env: Environment,
        account: Account,
        schema: Schema,
        settings: AccountSettings,
    }

    fn fixture(tag: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("aes-writer-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let cfg_dir = root.join("game").join("cfg");
        fs::create_dir_all(&cfg_dir).unwrap();
        let account = Account {
            account_id: 1,
            steam_id64: "76561197960265729".into(),
            persona_name: Some("Tester".into()),
            cfg_dir: root.join("steam").join("userdata").join("1"),
            last_saved_ms: None,
        };
        let env = Environment {
            steam_root: root.join("steam"),
            library: root.clone(),
            game_dir: root.join("game"),
            cfg_dir,
            version: GameVersion {
                build_id: None,
                state_flags: None,
                client_version: None,
                patch_version: None,
            },
            accounts: vec![account.clone()],
            overrides: Default::default(),
        };
        let schema = Schema {
            format: SCHEMA_FORMAT,
            game: GameBuild {
                build_id: None,
                client_version: None,
                patch_version: None,
            },
            extracted_at: String::new(),
            tabs: vec![],
            chat_wheel: None,
            video_presets: vec![],
            strings: BTreeMap::new(),
            warnings: vec![],
        };
        let saved = vec![("sensitivity".to_owned(), "1.5".to_owned(), "user")];
        let bindings = Bindings {
            keys: vec![("SPACE".into(), "+jump".into())],
            analog: vec![],
        };
        let desired: Desired = generate::desired(&saved, &bindings, CfgState::default());
        let settings = AccountSettings {
            account_id: 1,
            convars: vec![],
            bindings: bindings.clone(),
            user_bindings: Bindings::default(),
            video: vec![],
            desired,
            stock_bindings: bindings,
            files: vec![],
            errors: vec![],
        };
        Fixture {
            root,
            env,
            account,
            schema,
            settings,
        }
    }

    #[test]
    fn writes_backs_up_and_restores() {
        let f = fixture("apply");
        let cfg = &f.env.cfg_dir;
        fs::write(
            cfg.join("autoexec.cfg"),
            "alias nextcross \"x\"\nexec binds\n",
        )
        .unwrap();
        fs::write(cfg.join("input.cfg"), "sensitivity 3\n").unwrap();
        let backups = Backups::new(&f.root.join("data"));
        let edits = Edits::default();
        let ctx = Context {
            env: &f.env,
            account: &f.account,
            schema: &f.schema,
            settings: &f.settings,
            edits: &edits,
            crosshairs: &[],
            game_running: Some(true),
        };
        let p = plan(&ctx);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let custom = p.files.iter().find(|x| x.name == CUSTOM).unwrap();
        assert!(
            custom
                .new
                .as_ref()
                .unwrap()
                .contains("alias nextcross \"x\"")
        );
        // The hand-made input.cfg at the top is left alone
        assert!(p.warnings.iter().any(|w| w.contains("cfg/input.cfg")));
        assert!(!p.files.iter().any(|x| x.name == "input.cfg"));

        assert!(apply(&ctx, &backups, "wrong", &[]).is_err());
        let result = apply(&ctx, &backups, &p.fingerprint, &[]).unwrap();
        assert!(
            result
                .written
                .contains(&"autoexec_studio/binds.cfg".to_owned())
        );
        assert!(
            fs::read_to_string(cfg.join("autoexec_studio/input.cfg"))
                .unwrap()
                .contains("sensitivity                                      1.5")
        );
        let custom_text = fs::read_to_string(cfg.join(CUSTOM)).unwrap();

        // A second run with the same values changes nothing
        let again = plan(&ctx);
        assert!(
            again
                .files
                .iter()
                .all(|x| x.action == FileAction::Unchanged),
            "{:?}",
            again
                .files
                .iter()
                .map(|x| (&x.name, x.action))
                .collect::<Vec<_>>()
        );

        // Restore puts the hand-made files back and removes the new ones, but keeps custom.cfg
        let id = result.backup.unwrap().id;
        restore(&f.env, &backups, &id, Some(true)).unwrap();
        assert_eq!(
            fs::read_to_string(cfg.join("autoexec.cfg")).unwrap(),
            "alias nextcross \"x\"\nexec binds\n"
        );
        assert_eq!(
            fs::read_to_string(cfg.join("input.cfg")).unwrap(),
            "sensitivity 3\n"
        );
        assert!(!cfg.join("autoexec_studio/binds.cfg").exists());
        assert_eq!(fs::read_to_string(cfg.join(CUSTOM)).unwrap(), custom_text);
        assert_eq!(backups.list().len(), 2);
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn moves_old_files_into_the_subfolder() {
        let f = fixture("move");
        let cfg = &f.env.cfg_dir;
        fs::write(
            cfg.join("binds.cfg"),
            "// @generated by Autoexec Studio v0.1.0\nbind a b\n",
        )
        .unwrap();
        fs::write(cfg.join("custom.cfg"), "alias mine \"x\"\n").unwrap();
        fs::write(cfg.join("autoexec_studio_help.cfg"), "help fps_max\n").unwrap();
        let backups = Backups::new(&f.root.join("data"));
        let edits = Edits::default();
        let ctx = Context {
            env: &f.env,
            account: &f.account,
            schema: &f.schema,
            settings: &f.settings,
            edits: &edits,
            crosshairs: &[],
            game_running: Some(false),
        };
        let p = plan(&ctx);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let action = |name: &str| p.files.iter().find(|x| x.name == name).map(|x| x.action);
        assert_eq!(action("binds.cfg"), Some(FileAction::Remove));
        assert_eq!(action("custom.cfg"), Some(FileAction::Remove));
        assert_eq!(action("autoexec_studio_help.cfg"), Some(FileAction::Remove));
        assert_eq!(action(CUSTOM), Some(FileAction::Create));
        apply(&ctx, &backups, &p.fingerprint, &[]).unwrap();

        assert!(!cfg.join("binds.cfg").exists());
        assert!(!cfg.join("custom.cfg").exists());
        assert!(!cfg.join("autoexec_studio_help.cfg").exists());
        assert_eq!(
            fs::read_to_string(cfg.join(CUSTOM)).unwrap(),
            "alias mine \"x\"\n"
        );
        let autoexec = fs::read_to_string(cfg.join(AUTOEXEC)).unwrap();
        assert!(autoexec.contains("exec autoexec_studio/binds"));
        assert!(cfg.join("autoexec_studio/binds.cfg").is_file());
        // Nothing left to do
        assert!(
            plan(&ctx)
                .files
                .iter()
                .all(|x| x.action == FileAction::Unchanged)
        );
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn backs_up_the_active_profile_with_the_write() {
        let f = fixture("profile");
        let backups = Backups::new(&f.root.join("data"));
        let profile = f.root.join("data").join("p.json");
        fs::create_dir_all(profile.parent().unwrap()).unwrap();
        fs::write(&profile, "before").unwrap();
        let edits = Edits::default();
        let ctx = Context {
            env: &f.env,
            account: &f.account,
            schema: &f.schema,
            settings: &f.settings,
            edits: &edits,
            crosshairs: &[],
            game_running: Some(false),
        };
        let p = plan(&ctx);
        let result = apply(
            &ctx,
            &backups,
            &p.fingerprint,
            std::slice::from_ref(&profile),
        )
        .unwrap();
        // The caller saves the profile after the write; a restore brings the old one back
        fs::write(&profile, "after").unwrap();
        let id = result.backup.unwrap().id;
        restore(&f.env, &backups, &id, Some(false)).unwrap();
        assert_eq!(fs::read_to_string(&profile).unwrap(), "before");
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn unbinds_keys_the_game_saved_itself() {
        let mut f = fixture("unbind");
        // Bound in the game's own key file, not a stock binding
        let enter = ("ENTER".to_owned(), "messagemode2".to_owned());
        f.settings.bindings.keys.push(enter.clone());
        f.settings.desired.bindings.keys.push(enter);
        let edits = Edits {
            binds: [("ENTER".to_owned(), String::new())].into(),
            ..Default::default()
        };
        let ctx = Context {
            env: &f.env,
            account: &f.account,
            schema: &f.schema,
            settings: &f.settings,
            edits: &edits,
            crosshairs: &[],
            game_running: Some(false),
        };
        let p = plan(&ctx);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        let binds = p
            .files
            .iter()
            .find(|x| x.name == "autoexec_studio/binds.cfg")
            .and_then(|x| x.new.clone())
            .unwrap();
        assert!(binds.contains("unbind \"ENTER\""), "{binds}");
        assert!(!binds.contains("messagemode2"));
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn switches_between_one_file_and_modules() {
        use crate::crosshairs::Crosshair;
        let mut f = fixture("layout");
        let cfg = f.env.cfg_dir.clone();
        let backups = Backups::new(&f.root.join("data"));
        let list = vec![
            Crosshair {
                id: "a".into(),
                name: "Small".into(),
                values: vec![
                    ("cl_crosshair_gap".into(), "-2".into()),
                    ("cl_crosshairstyle".into(), "4".into()),
                ],
            },
            Crosshair {
                id: "b".into(),
                name: "Dot".into(),
                values: vec![("cl_crosshairdot".into(), "1".into())],
            },
        ];
        let saved = vec![("sensitivity".to_owned(), "1.5".to_owned(), "user")];
        let reread = |f: &mut Fixture| {
            let state = generate::read_cfg_state(&cfg, &f.settings.stock_bindings);
            f.settings.desired = generate::desired(&saved, &f.settings.bindings, state.clone());
            state
        };
        let run = |f: &Fixture, edits: Edits| {
            let ctx = Context {
                env: &f.env,
                account: &f.account,
                schema: &f.schema,
                settings: &f.settings,
                edits: &edits,
                crosshairs: &list,
                game_running: Some(false),
            };
            let p = plan(&ctx);
            assert!(p.errors.is_empty(), "{:?}", p.errors);
            apply(&ctx, &backups, &p.fingerprint, &[]).unwrap();
            p
        };

        // Modules with a cycle first
        run(
            &f,
            Edits {
                crosshair_cycle: Some(vec!["a".into(), "b".into()]),
                ..Default::default()
            },
        );
        assert!(cfg.join("autoexec_studio/binds.cfg").is_file());
        reread(&mut f);

        // One file: everything in autoexec.cfg, the separate files are left alone
        let p = run(
            &f,
            Edits {
                layout: Some(Layout::Single),
                ..Default::default()
            },
        );
        assert!(!p.files.iter().any(|x| x.action == FileAction::Remove));
        let text = fs::read_to_string(cfg.join(AUTOEXEC)).unwrap();
        assert!(text.contains("// Layout    : single file"));
        assert!(text.contains("sensitivity                                      1.5"));
        assert!(text.contains("bind \"SPACE\" \"+jump\""));
        assert!(text.contains("alias aes_xhair_1_1 \"cl_crosshair_gap -2; cl_crosshairstyle 4\""));
        assert!(text.contains(
            "alias aes_xhair_2 \"aes_xhair_2_1; echo [autoexec] crosshair 2/2: Dot; alias nextcross aes_xhair_1\""
        ));
        assert!(text.contains("exec autoexec_studio/custom"));
        assert!(!text.contains("exec autoexec_studio/binds"));
        assert!(!text.contains(
            "loaded\"
// ===="
        ));
        let state = reread(&mut f);
        assert_eq!(state.layout, Layout::Single);
        assert_eq!(state.files, vec![AUTOEXEC.to_owned()]);
        assert_eq!(state.crosshair_cycle, vec!["a", "b"]);
        assert!(
            state
                .convars
                .iter()
                .any(|(n, v)| n == "sensitivity" && v == "1.5")
        );
        assert!(
            state
                .leftover
                .contains(&"autoexec_studio/binds.cfg".to_owned())
        );
        assert!(state.leftover.contains(&CYCLE.to_owned()));
        assert!(!generate::cycle_outdated(&cfg, &list));
        let mut changed = list.clone();
        changed[1].values[0].1 = "0".into();
        assert!(generate::cycle_outdated(&cfg, &changed));

        // Written again without changes: nothing to do
        let p = run(&f, Edits::default());
        assert!(p.files.iter().all(|x| x.action == FileAction::Unchanged));

        // Deleting the unused files keeps custom.cfg
        let p = run(
            &f,
            Edits {
                remove_leftover: true,
                ..Default::default()
            },
        );
        assert!(p.files.iter().any(|x| x.action == FileAction::Remove));
        // The whole subfolder goes, custom.cfg included, and autoexec.cfg no longer runs it
        assert!(
            p.files
                .iter()
                .any(|x| x.name == CUSTOM && x.action == FileAction::Remove)
        );
        assert!(!cfg.join(generate::DIR).exists());
        let text = fs::read_to_string(cfg.join(AUTOEXEC)).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("exec ")));
        assert!(reread(&mut f).leftover.is_empty());
        // Written again: custom.cfg is not made again with one file
        let p = run(&f, Edits::default());
        assert!(p.files.iter().all(|x| x.action == FileAction::Unchanged));

        // And back to the modules
        run(
            &f,
            Edits {
                layout: Some(Layout::Modules),
                ..Default::default()
            },
        );
        let state = reread(&mut f);
        assert_eq!(state.layout, Layout::Modules);
        assert!(cfg.join("autoexec_studio/binds.cfg").is_file());
        assert_eq!(state.crosshair_cycle, vec!["a", "b"]);
        assert!(
            fs::read_to_string(cfg.join(AUTOEXEC))
                .unwrap()
                .contains("exec autoexec_studio/binds")
        );
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn one_file_without_custom_cfg() {
        let f = fixture("single");
        let cfg = &f.env.cfg_dir;
        let backups = Backups::new(&f.root.join("data"));
        let edits = Edits {
            layout: Some(Layout::Single),
            ..Default::default()
        };
        let ctx = Context {
            env: &f.env,
            account: &f.account,
            schema: &f.schema,
            settings: &f.settings,
            edits: &edits,
            crosshairs: &[],
            game_running: Some(false),
        };
        let p = plan(&ctx);
        assert_eq!(
            p.files.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec![AUTOEXEC]
        );
        apply(&ctx, &backups, &p.fingerprint, &[]).unwrap();
        let text = fs::read_to_string(cfg.join(AUTOEXEC)).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("exec ")));
        assert!(!cfg.join(generate::DIR).exists());
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn writes_and_removes_the_crosshair_cycle() {
        use crate::crosshairs::Crosshair;
        let mut f = fixture("cycle");
        let cfg = f.env.cfg_dir.clone();
        let backups = Backups::new(&f.root.join("data"));
        let xhair = |id: &str, gap: &str| Crosshair {
            id: id.into(),
            name: format!("Gap {gap}"),
            values: vec![("cl_crosshair_gap".into(), gap.into())],
        };
        let list = vec![xhair("a", "0"), xhair("b", "3"), xhair("c", "-1")];
        let run = |f: &Fixture, cycle: &[&str]| {
            let edits = Edits {
                crosshair_cycle: Some(cycle.iter().map(|s| s.to_string()).collect()),
                ..Default::default()
            };
            let ctx = Context {
                env: &f.env,
                account: &f.account,
                schema: &f.schema,
                settings: &f.settings,
                edits: &edits,
                crosshairs: &list,
                game_running: Some(false),
            };
            let p = plan(&ctx);
            assert!(p.errors.is_empty(), "{:?}", p.errors);
            apply(&ctx, &backups, &p.fingerprint, &[]).unwrap();
            p
        };

        // Unknown ids are skipped
        run(&f, &["b", "gone", "a"]);
        let cycle = fs::read_to_string(cfg.join(CYCLE)).unwrap();
        assert!(cycle.contains(
            "alias aes_xhair_1 \"exec autoexec_studio/xhair_1; alias nextcross aes_xhair_2\""
        ));
        assert!(cycle.contains(
            "alias aes_xhair_2 \"exec autoexec_studio/xhair_2; alias nextcross aes_xhair_1\""
        ));
        assert!(cycle.contains("alias nextcross aes_xhair_1"));
        let step1 = fs::read_to_string(cfg.join("autoexec_studio/xhair_1.cfg")).unwrap();
        assert!(step1.contains("cl_crosshair_gap                                 3"));
        let autoexec = fs::read_to_string(cfg.join(AUTOEXEC)).unwrap();
        assert!(autoexec.contains("exec autoexec_studio/xhair_cycle\nexec autoexec_studio/custom"));
        // The selection is read back from the cycle file
        let state = generate::read_cfg_state(&cfg, &Bindings::default());
        assert_eq!(state.crosshair_cycle, vec!["b", "a"]);
        // Just written: up to date; a changed crosshair makes the files outdated
        assert!(!generate::cycle_outdated(&cfg, &list));
        let mut changed = list.clone();
        changed[1].values[0].1 = "5".into();
        assert!(generate::cycle_outdated(&cfg, &changed));
        let mut renamed = list.clone();
        renamed[0].name = "Other".into();
        assert!(generate::cycle_outdated(&cfg, &renamed));

        f.settings.desired.crosshair_cycle = state.crosshair_cycle;
        let p = run(&f, &["c"]);
        let action = |name: &str| p.files.iter().find(|x| x.name == name).map(|x| x.action);
        assert_eq!(
            action("autoexec_studio/xhair_1.cfg"),
            Some(FileAction::Update)
        );
        assert_eq!(
            action("autoexec_studio/xhair_2.cfg"),
            Some(FileAction::Remove)
        );
        assert!(!cfg.join("autoexec_studio/xhair_2.cfg").exists());

        run(&f, &[]);
        assert!(!cfg.join(CYCLE).exists());
        assert!(!cfg.join("autoexec_studio/xhair_1.cfg").exists());
        assert!(
            !fs::read_to_string(cfg.join(AUTOEXEC))
                .unwrap()
                .contains("xhair")
        );
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn game_saved_values_pass_the_menu_check() {
        let saved = vec![CurrentConvar {
            name: "viewmodel_presetpos".into(),
            key: "viewmodel_presetpos".into(),
            value: "0".into(),
            source: "user",
        }];
        let mut edits = Edits::default();
        edits
            .convars
            .insert("viewmodel_presetpos".into(), "0".into());
        let schema = crate::store::bundled();
        assert_eq!(generate::validate(&schema, &edits, &[]).len(), 1);
        let checked = without_saved_values(&edits, &saved);
        assert!(generate::validate(&schema, &checked, &[]).is_empty());
        // Another value outside the options is still refused
        edits
            .convars
            .insert("viewmodel_presetpos".into(), "7".into());
        let checked = without_saved_values(&edits, &saved);
        assert_eq!(generate::validate(&schema, &checked, &[]).len(), 1);
    }

    #[test]
    fn toggles_autoexec() {
        let f = fixture("toggle");
        let cfg = &f.env.cfg_dir;
        assert!(set_autoexec(cfg, true).is_err());
        fs::write(cfg.join(AUTOEXEC), "exec x").unwrap();
        set_autoexec(cfg, true).unwrap();
        set_autoexec(cfg, false).unwrap();
        assert!(cfg.join(AUTOEXEC_DISABLED).is_file());
        assert!(!cfg.join(AUTOEXEC).exists());
        set_autoexec(cfg, true).unwrap();
        assert!(cfg.join(AUTOEXEC).is_file());
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn blocks_userdata_while_the_game_runs() {
        let f = fixture("guard");
        let video = f.account.cfg_dir.join("cs2_video.txt");
        assert!(check_writable(&f.env, &video, Some(true)).is_err());
        assert!(check_writable(&f.env, &video, None).is_err());
        assert!(check_writable(&f.env, &video, Some(false)).is_ok());
        assert!(check_writable(&f.env, &f.env.cfg_dir.join("binds.cfg"), Some(true)).is_ok());
        fs::remove_dir_all(&f.root).unwrap();
    }
}

/// Read-only: previews a write against the real install and puts the planned files into
/// `target/preview/` for inspection. Run with `cargo test preview_local -- --ignored`.
#[cfg(test)]
mod local_install {
    use super::*;

    #[test]
    #[ignore]
    fn preview_local() {
        let env = crate::steam::detect().expect("CS2 install");
        let account = env.accounts.first().expect("an account");
        let settings = crate::state::read_account(&env, account);
        let schema = crate::store::bundled();
        // AES_PREVIEW_LAYOUT=single previews the one-file layout
        let edits = Edits {
            layout: std::env::var("AES_PREVIEW_LAYOUT")
                .is_ok_and(|v| v == "single")
                .then_some(Layout::Single),
            ..Default::default()
        };
        let app_data = std::env::var("APPDATA")
            .map(|d| PathBuf::from(d).join("com.keremketenci.autoexecstudio"))
            .unwrap_or_default();
        let crosshairs = crate::crosshairs::Crosshairs::new(&app_data).list();
        let p = plan(&Context {
            env: &env,
            account,
            schema: &schema,
            settings: &settings,
            edits: &edits,
            crosshairs: &crosshairs,
            game_running: crate::platform::is_game_running(),
        });
        let out = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("preview");
        fs::create_dir_all(&out).unwrap();
        for f in &p.files {
            println!("{:<24} {:?} {:?}", f.name, f.action, f.note);
            if let Some(text) = &f.new {
                let path = out.join(&f.name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
        }
        println!(
            "cfg state: active {} files {:?}",
            settings.desired.cfg.active, settings.desired.cfg.files
        );
        println!(
            "from cfg: {:?}",
            settings
                .desired
                .convars
                .iter()
                .filter(|c| c.from_cfg)
                .map(|c| (&c.name, &c.value, &c.saved))
                .collect::<Vec<_>>()
        );
        println!("warnings: {:#?}", p.warnings);
        println!("errors: {:#?}", p.errors);
        assert!(p.errors.is_empty());
    }
}
