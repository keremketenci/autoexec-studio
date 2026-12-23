mod backup;
mod cfgfile;
mod crosshair;
mod crosshairs;
mod defaults;
mod extract;
mod generate;
mod keyvalues;
mod platform;
mod portable;
#[cfg(windows)]
mod portable_update;
mod profile;
mod report;
mod schema;
mod state;
mod steam;
mod store;
mod update;
mod vcfg;
mod writer;

use std::sync::Mutex;

use tauri::Manager;
use tauri::utils::config::AppDirectoriesOverride;

struct AppState {
    store: store::Store,
    backups: backup::Backups,
    defaults: defaults::DefaultsStore,
    profiles: profile::Profiles,
    crosshairs: crosshairs::Crosshairs,
    schema: Mutex<Option<store::LoadedSchema>>,
}

impl AppState {
    /// The cached schema, or loads it.
    fn schema(&self, refresh: bool) -> store::LoadedSchema {
        if !refresh && let Some(loaded) = self.schema.lock().unwrap().clone() {
            return loaded;
        }
        let mut loaded = match steam::detect() {
            Ok(env) => self.store.load(&env),
            Err(e) => store::LoadedSchema {
                schema: store::bundled(),
                source: store::SchemaSource::Fallback {
                    reason: e,
                    from: store::FallbackFrom::Bundled,
                },
            },
        };
        let info = match &loaded.schema.game.build_id {
            Some(build) => self.defaults.load(build),
            None => defaults::bundled(),
        };
        defaults::apply(&mut loaded.schema, &info);
        *self.schema.lock().unwrap() = Some(loaded.clone());
        loaded
    }
}

/// Finds Steam, the CS2 install, its version and the accounts with CS2 settings.
#[tauri::command]
async fn detect_environment() -> Result<steam::Environment, String> {
    steam::detect()
}

/// App data folder. For the portable build `run` moves it to `data` next to the exe
/// (`portable::data_dir`), the same folder older versions used there.
fn data_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

fn paths_file(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(data_dir(app)?.join("paths.json"))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallInfo {
    version: String,
    portable: bool,
    /// This copy can update itself: on Windows (the portable build with `portable_update.rs`) or
    /// as an AppImage. Otherwise a new version is only offered as a download link.
    self_update: bool,
    data_dir: String,
}

#[tauri::command]
fn install_info(app: tauri::AppHandle) -> Result<InstallInfo, String> {
    let self_update =
        cfg!(windows) || (cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some());
    Ok(InstallInfo {
        version: app.package_info().version.to_string(),
        portable: portable::data_dir().is_some(),
        self_update,
        data_dir: data_dir(&app)?.to_string_lossy().into_owned(),
    })
}

/// Folders chosen by hand (`null` = detect automatically). A wrong folder is refused; when only
/// automatic detection fails, the choice is kept so the other folder can be set next.
#[tauri::command]
async fn set_paths(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    overrides: steam::PathOverrides,
) -> Result<(), String> {
    if let Some(dir) = &overrides.game_dir {
        steam::check_game_dir(dir)?;
    }
    if let Some(dir) = &overrides.steam_root {
        steam::check_steam_root(dir)?;
    }
    let file = paths_file(&app)?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&overrides).map_err(|e| e.to_string())?;
    std::fs::write(&file, json).map_err(|e| e.to_string())?;
    state.store.log(&format!("paths set: {overrides:?}"));
    steam::set_overrides(overrides);
    // The schema may belong to another install now
    *state.schema.lock().unwrap() = None;
    Ok(())
}

/// The folders chosen by hand, even when detection fails with them.
#[tauri::command]
fn get_paths() -> steam::PathOverrides {
    steam::overrides()
}

/// The settings schema for the installed game (cached per build, extracted when missing).
#[tauri::command]
async fn load_schema(
    state: tauri::State<'_, AppState>,
    refresh: Option<bool>,
) -> Result<store::LoadedSchema, String> {
    Ok(state.schema(refresh.unwrap_or(false)))
}

/// Compares the schema with the settings CS2 saved for an account (default: newest).
#[tauri::command]
async fn extraction_report(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
) -> Result<report::Report, String> {
    let env = steam::detect()?;
    let account = find_account(&env, account_id)?;
    let loaded = state.schema(false);
    let saved = report::SavedFiles::read(&account.cfg_dir, &env.cfg_dir);
    Ok(report::build(&loaded.schema, &saved))
}

fn find_account(
    env: &steam::Environment,
    account_id: Option<u32>,
) -> Result<&steam::Account, String> {
    match account_id {
        Some(id) => env.accounts.iter().find(|a| a.account_id == id),
        None => env.accounts.first(),
    }
    .ok_or_else(|| "no Steam account with CS2 settings found".to_owned())
}

/// Current values CS2 saved for an account (default: newest).
#[tauri::command]
async fn account_settings(account_id: Option<u32>) -> Result<state::AccountSettings, String> {
    let env = steam::detect()?;
    let account = find_account(&env, account_id)?;
    Ok(state::read_account(&env, account))
}

/// Game running, autoexec enabled, last generated.
#[tauri::command]
async fn app_status() -> Result<state::Status, String> {
    let env = steam::detect()?;
    Ok(state::status(&env.cfg_dir))
}

/// What writing the cfg files would change, with validation errors and warnings.
#[tauri::command]
async fn preview_write(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
    edits: generate::Edits,
) -> Result<writer::Plan, String> {
    let env = steam::detect()?;
    let account = find_account(&env, account_id)?;
    let settings = state::read_account(&env, account);
    let loaded = state.schema(false);
    let crosshair_list = state.crosshairs.list();
    Ok(writer::plan(&writer::Context {
        env: &env,
        account,
        schema: &loaded.schema,
        settings: &settings,
        edits: &edits,
        crosshairs: &crosshair_list,
        game_running: platform::is_game_running(),
    }))
}

/// Backs up and writes the files of a preview. `fingerprint` must match the preview.
#[tauri::command]
async fn apply_write(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
    edits: generate::Edits,
    fingerprint: String,
    profile: Option<String>,
) -> Result<writer::ApplyResult, String> {
    let env = steam::detect()?;
    let account = find_account(&env, account_id)?;
    let settings = state::read_account(&env, account);
    let loaded = state.schema(false);
    let crosshair_list = state.crosshairs.list();
    let ctx = writer::Context {
        env: &env,
        account,
        schema: &loaded.schema,
        settings: &settings,
        edits: &edits,
        crosshairs: &crosshair_list,
        game_running: platform::is_game_running(),
    };
    // Writing keeps the active profile up to date: it is what the files hold from now on.
    // A profile switch writes that profile's values, so there is nothing to save then.
    let keep = if profile.is_none() {
        state.profiles.active()
    } else {
        None
    };
    let also: Vec<std::path::PathBuf> = keep.iter().map(|id| state.profiles.path(id)).collect();
    let result = writer::apply(&ctx, &state.backups, &fingerprint, &also);
    if let (Ok(r), Some(id)) = (&result, &keep)
        && r.backup.is_some()
    {
        let snapshot = profile::capture(&loaded.schema, &settings.desired, &settings.video, &edits);
        match state.profiles.set_state(id, snapshot) {
            Ok(p) => state
                .store
                .log(&format!("saved the write to profile {} ({})", p.id, p.name)),
            Err(e) => state
                .store
                .log(&format!("saving the write to profile {id} failed: {e}")),
        }
    }
    match &result {
        Ok(r) => state.store.log(&format!(
            "wrote {:?}, removed {:?}, backup {:?}",
            r.written,
            r.removed,
            r.backup.as_ref().map(|b| &b.id)
        )),
        Err(e) => state.store.log(&format!("write failed: {e}")),
    }
    if result.is_ok() {
        // A profile switch: the written state is now that profile
        if let Some(id) = profile
            && let Err(e) = state.profiles.set_active(&id)
        {
            state
                .store
                .log(&format!("marking profile {id} active failed: {e}"));
        }
        prune_backups(&state);
    }
    result
}

fn prune_backups(state: &AppState) {
    match state.backups.prune(backup::KEEP) {
        Ok(0) => {}
        Ok(n) => state.store.log(&format!(
            "deleted {n} old backups (keeping {})",
            backup::KEEP
        )),
        Err(e) => state
            .store
            .log(&format!("deleting old backups failed: {e}")),
    }
}

/// Turns autoexec on or off by renaming `autoexec.cfg`.
#[tauri::command]
async fn set_autoexec(enabled: bool) -> Result<state::Status, String> {
    let env = steam::detect()?;
    writer::set_autoexec(&env.cfg_dir, enabled)?;
    Ok(state::status(&env.cfg_dir))
}

#[tauri::command]
async fn list_backups(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<backup::BackupInfo>, String> {
    Ok(state.backups.list())
}

/// The user's own files the app replaced (hand-made `autoexec.cfg`), kept outside the backups.
#[tauri::command]
async fn list_originals(state: tauri::State<'_, AppState>) -> Result<Vec<String>, String> {
    let dir = state.backups.originals_dir();
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    Ok(files)
}

/// Deletes backups by id; returns how many were deleted.
#[tauri::command]
async fn delete_backups(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<usize, String> {
    let result = state.backups.delete(&ids);
    state.store.log(&match &result {
        Ok(n) => format!("deleted {n} backups: {ids:?}"),
        Err(e) => format!("deleting backups {ids:?} failed: {e}"),
    });
    result
}

/// Restores a backup; returns the backup made of the files it replaced.
#[tauri::command]
async fn restore_backup(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<backup::BackupInfo, String> {
    let env = steam::detect()?;
    let result = writer::restore(&env, &state.backups, &id, platform::is_game_running());
    state.store.log(&match &result {
        Ok(b) => format!("restored {id}, previous files in {}", b.id),
        Err(e) => format!("restore of {id} failed: {e}"),
    });
    if result.is_ok() {
        prune_backups(&state);
    }
    result
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfilesView {
    profiles: Vec<profile::ProfileSummary>,
    active: Option<String>,
    /// Settings that differ between the active profile and what is set now (pending edits
    /// included); 0 when there is no active profile.
    active_changes: usize,
    max: usize,
}

/// Desired state and video of an account, for profiles.
fn account_state(account_id: Option<u32>) -> Result<state::AccountSettings, String> {
    let env = steam::detect()?;
    let account = find_account(&env, account_id)?;
    Ok(state::read_account(&env, account))
}

/// The profile with crosshairs deleted from the list dropped from its cycle: they cannot be
/// written, so they must not count as a difference.
fn known_crosshairs(state: &AppState, p: &profile::ProfileState) -> profile::ProfileState {
    let mut out = p.clone();
    if let Some(cycle) = &mut out.crosshair_cycle {
        let list = state.crosshairs.list();
        cycle.retain(|id| list.iter().any(|c| &c.id == id));
    }
    out
}

fn count(e: &generate::Edits) -> usize {
    e.convars.len()
        + e.binds.len()
        + e.analog.len()
        + e.video.len()
        + usize::from(e.crosshair_cycle.is_some())
        + usize::from(e.layout.is_some())
        + usize::from(e.remove_leftover)
}

#[tauri::command]
async fn list_profiles(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
    edits: generate::Edits,
) -> Result<ProfilesView, String> {
    let list = state.profiles.list();
    let active = state.profiles.active();
    let mut active_changes = 0;
    if let Some(p) = active
        .as_ref()
        .and_then(|id| list.iter().find(|p| &p.id == id))
    {
        let settings = account_state(account_id)?;
        let now = generate::apply_edits(&settings.desired, &edits);
        let video = generate::apply_video(&settings.video, &edits);
        let target = known_crosshairs(&state, &p.state);
        active_changes = count(&profile::edits_to(&now, &video, &target));
    }
    Ok(ProfilesView {
        profiles: list.iter().map(Into::into).collect(),
        active,
        active_changes,
        max: profile::MAX_PROFILES,
    })
}

/// Saves what is set now (pending edits included) as a new profile.
#[tauri::command]
async fn create_profile(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
    edits: generate::Edits,
    name: String,
    activate: Option<bool>,
) -> Result<profile::ProfileSummary, String> {
    let settings = account_state(account_id)?;
    let loaded = state.schema(false);
    let snapshot = profile::capture(&loaded.schema, &settings.desired, &settings.video, &edits);
    let p = state.profiles.create(&name, snapshot)?;
    // Only active when it matches the written files, or when the caller leaves the edits
    // pending (welcome: the chosen layout), so the next write saves into it
    if profile::is_empty(&edits) || activate == Some(true) {
        state.profiles.set_active(&p.id)?;
    }
    state
        .store
        .log(&format!("created profile {} ({})", p.id, p.name));
    Ok((&p).into())
}

/// Overwrites a profile with what is set now (pending edits included).
#[tauri::command]
async fn save_profile(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
    edits: generate::Edits,
    id: String,
) -> Result<profile::ProfileSummary, String> {
    let settings = account_state(account_id)?;
    let loaded = state.schema(false);
    let snapshot = profile::capture(&loaded.schema, &settings.desired, &settings.video, &edits);
    let p = state.profiles.overwrite(&id, snapshot, &state.backups)?;
    if profile::is_empty(&edits) {
        state.profiles.set_active(&p.id)?;
    }
    state
        .store
        .log(&format!("saved profile {} ({})", p.id, p.name));
    prune_backups(&state);
    Ok((&p).into())
}

/// Copies a profile under a new name.
#[tauri::command]
async fn duplicate_profile(
    state: tauri::State<'_, AppState>,
    id: String,
    name: String,
) -> Result<profile::ProfileSummary, String> {
    let p = state.profiles.duplicate(&id, &name)?;
    state
        .store
        .log(&format!("duplicated profile {id} as {} ({})", p.id, p.name));
    Ok((&p).into())
}

#[tauri::command]
async fn rename_profile(
    state: tauri::State<'_, AppState>,
    id: String,
    name: String,
) -> Result<profile::ProfileSummary, String> {
    let p = state.profiles.rename(&id, &name, &state.backups)?;
    prune_backups(&state);
    Ok((&p).into())
}

#[tauri::command]
async fn delete_profile(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    state.profiles.delete(&id, &state.backups)?;
    state.store.log(&format!("deleted profile {id}"));
    prune_backups(&state);
    Ok(())
}

/// Edits that turn the written settings into a profile. When there is nothing to change, the
/// profile becomes the active one right away.
#[tauri::command]
async fn profile_edits(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
    id: String,
) -> Result<generate::Edits, String> {
    let p = state.profiles.get(&id)?;
    let settings = account_state(account_id)?;
    let target = known_crosshairs(&state, &p.state);
    let edits = profile::edits_to(&settings.desired, &settings.video, &target);
    if profile::is_empty(&edits) {
        state.profiles.set_active(&id)?;
    }
    Ok(edits)
}

/// What the last game update changed in the menu, and cfg values that no longer fit it.
#[tauri::command]
async fn game_update(
    state: tauri::State<'_, AppState>,
    account_id: Option<u32>,
) -> Result<update::UpdateReport, String> {
    let env = steam::detect()?;
    let account = find_account(&env, account_id)?;
    let loaded = state.schema(false);
    let schema = &loaded.schema;
    // A fallback schema is not the installed build: nothing to compare
    // Same console info on the older builds, so it does not show up as a menu change
    let info = match &schema.game.build_id {
        Some(build) => state.defaults.load(build),
        None => defaults::bundled(),
    };
    let mut known = state.store.known_builds();
    for s in &mut known {
        defaults::apply(s, &info);
    }
    let old = match loaded.source {
        store::SchemaSource::Fallback { .. } => None,
        _ => update::previous(schema, &known),
    };
    let diff = old.map(|old| update::diff(old, schema));
    let problems = match (old, &diff) {
        (Some(old), Some(d)) => {
            let settings = state::read_account(&env, account);
            update::revalidate(schema, old, &settings.desired, &d.removed)
        }
        _ => Vec::new(),
    };
    let acknowledged =
        schema.game.build_id.is_some() && state.store.seen_build() == schema.game.build_id;
    Ok(update::UpdateReport {
        build: schema.game.clone(),
        diff,
        problems,
        acknowledged,
    })
}

/// Hides the update notice of a build.
#[tauri::command]
async fn acknowledge_update(
    state: tauri::State<'_, AppState>,
    build_id: String,
) -> Result<(), String> {
    state.store.set_seen_build(&build_id)
}

/// Writes `autoexec_studio/help.cfg` (`help` for every menu convar) into the game cfg folder.
#[tauri::command]
async fn write_help_cfg(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let env = steam::detect()?;
    let loaded = state.schema(false);
    let path = env.cfg_dir.join(defaults::HELP_CFG);
    writer::check_writable(&env, &path, platform::is_game_running())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    writer::write_atomic(
        &path,
        &defaults::render_help_cfg(&loaded.schema, generate::TOOL),
    )?;
    state.store.log(&format!("wrote {}", path.display()));
    Ok(path.display().to_string())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DefaultsImport {
    /// Defaults found in the pasted text.
    found: usize,
    /// Names the console did not know.
    missing: usize,
}

/// Reads convar defaults from pasted console output and keeps them for the installed build.
#[tauri::command]
async fn import_defaults(
    state: tauri::State<'_, AppState>,
    text: String,
) -> Result<DefaultsImport, String> {
    let found = defaults::parse(&text);
    if found.is_empty() {
        return Err("no `help` output found in the text".into());
    }
    let loaded = state.schema(false);
    let build = loaded
        .schema
        .game
        .build_id
        .clone()
        .ok_or("the game build is not known")?;
    state.defaults.save(&build, &found)?;
    state.store.log(&format!(
        "imported {} defaults, {} unknown names for build {build}",
        found.defaults.len(),
        found.missing.len()
    ));
    // Next load applies them
    *state.schema.lock().unwrap() = None;
    Ok(DefaultsImport {
        found: found.defaults.len(),
        missing: found.missing.len(),
    })
}

/// Convars set by a crosshair share code (CS2 `CS...` or older `CSGO-...`).
#[tauri::command]
fn crosshair_decode(code: String) -> Result<Vec<(String, String)>, String> {
    crosshair::decode(&code)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CrosshairsView {
    items: Vec<crosshairs::Crosshair>,
    max: usize,
    /// The written cycle files are older than the list: writing updates them.
    outdated: bool,
}

#[tauri::command]
async fn list_crosshairs(state: tauri::State<'_, AppState>) -> Result<CrosshairsView, String> {
    let items = state.crosshairs.list();
    let outdated = steam::detect()
        .map(|env| generate::cycle_outdated(&env.cfg_dir, &items))
        .unwrap_or(false);
    Ok(CrosshairsView {
        items,
        max: crosshairs::MAX_CROSSHAIRS,
        outdated,
    })
}

#[tauri::command]
async fn add_crosshair(
    state: tauri::State<'_, AppState>,
    name: String,
    values: Vec<(String, String)>,
) -> Result<crosshairs::Crosshair, String> {
    state.crosshairs.add(&name, values)
}

#[tauri::command]
async fn update_crosshair(
    state: tauri::State<'_, AppState>,
    id: String,
    values: Vec<(String, String)>,
) -> Result<crosshairs::Crosshair, String> {
    let c = state.crosshairs.update(&id, values, &state.backups)?;
    prune_backups(&state);
    Ok(c)
}

#[tauri::command]
async fn rename_crosshair(
    state: tauri::State<'_, AppState>,
    id: String,
    name: String,
) -> Result<crosshairs::Crosshair, String> {
    let c = state.crosshairs.rename(&id, &name, &state.backups)?;
    prune_backups(&state);
    Ok(c)
}

#[tauri::command]
async fn delete_crosshair(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    state.crosshairs.delete(&id, &state.backups)?;
    state.store.log(&format!("deleted crosshair {id}"));
    prune_backups(&state);
    Ok(())
}

#[tauri::command]
async fn reorder_crosshairs(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<Vec<crosshairs::Crosshair>, String> {
    state.crosshairs.reorder(&ids)
}

/// Monitors and the display modes Windows offers (for the resolution list).
#[tauri::command]
async fn display_modes() -> Vec<platform::Display> {
    platform::displays()
}

/// CS2 share code for the given crosshair convar values.
#[tauri::command]
fn crosshair_encode(values: std::collections::HashMap<String, String>) -> String {
    crosshair::encode(|name| values.get(name).cloned())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    portable_update::clean_up();

    let mut context = tauri::generate_context!();
    // Portable build: every `app.path().app_*_dir()` and the webview's data (localStorage) go
    // into `<exe dir>/data`, so the settings travel with the profiles and backups
    if let Some(dir) = portable::data_dir() {
        context.config_mut().app.app_directories_override = Some(AppDirectoriesOverride::Root(dir));
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let data = data_dir(app.handle())?;
            if let Some(o) = std::fs::read_to_string(data.join("paths.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<steam::PathOverrides>(&t).ok())
            {
                steam::set_overrides(o);
            }
            app.manage(AppState {
                store: store::Store::new(&data),
                backups: backup::Backups::new(&data),
                defaults: defaults::DefaultsStore::new(&data),
                profiles: profile::Profiles::new(&data),
                crosshairs: crosshairs::Crosshairs::new(&data),
                schema: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            detect_environment,
            load_schema,
            extraction_report,
            account_settings,
            app_status,
            preview_write,
            apply_write,
            set_autoexec,
            list_backups,
            list_originals,
            install_info,
            #[cfg(windows)]
            portable_update::portable_update_problem,
            #[cfg(windows)]
            portable_update::download_portable_update,
            #[cfg(windows)]
            portable_update::install_portable_update,
            restore_backup,
            delete_backups,
            list_profiles,
            create_profile,
            save_profile,
            rename_profile,
            duplicate_profile,
            delete_profile,
            profile_edits,
            crosshair_decode,
            crosshair_encode,
            list_crosshairs,
            add_crosshair,
            update_crosshair,
            rename_crosshair,
            delete_crosshair,
            reorder_crosshairs,
            display_modes,
            game_update,
            acknowledge_update,
            write_help_cfg,
            import_defaults,
            set_paths,
            get_paths
        ])
        .run(context)
        .expect("error while running tauri application");
}
