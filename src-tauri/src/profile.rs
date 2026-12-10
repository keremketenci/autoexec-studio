//! Profiles: named snapshots of the settings the app writes (convars, binds, analog binds and the
//! video settings of the menu), stored as `<app data>/profiles/<id>.json`. Switching to a profile
//! only turns it into pending edits; writing goes through the usual review, backup and write.
//! Overwriting, renaming and deleting a profile backs its file up first (`Backups`), so a
//! restore in Advanced > Backups brings it back. `active.txt` holds the profile last written.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backup::Backups;
use crate::generate::{self, Desired, Edits};
use crate::schema::{Schema, Target, is_internal_convar};

pub const MAX_PROFILES: usize = 10;
const MAX_NAME: usize = 40;
const ACTIVE: &str = "active.txt";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileState {
    #[serde(default)]
    pub convars: Vec<(String, String)>,
    #[serde(default)]
    pub binds: Vec<(String, String)>,
    #[serde(default)]
    pub analog: Vec<(String, String)>,
    /// `cs2_video.txt` keys of the menu.
    #[serde(default)]
    pub video: Vec<(String, String)>,
    /// Crosshair list ids of the cycle; `None` (profiles from before the list) keeps the cycle.
    #[serde(default)]
    pub crosshair_cycle: Option<Vec<String>>,
    /// File layout; `None` (profiles from before the setting) keeps the written one.
    #[serde(default)]
    pub layout: Option<generate::Layout>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Local time, `YYYY-MM-DD HH:MM:SS`.
    pub created: String,
    pub updated: String,
    pub state: ProfileState,
}

/// What the UI lists (without the values).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub created: String,
    pub updated: String,
}

impl From<&Profile> for ProfileSummary {
    fn from(p: &Profile) -> Self {
        Self {
            id: p.id.clone(),
            name: p.name.clone(),
            created: p.created.clone(),
            updated: p.updated.clone(),
        }
    }
}

/// The current settings: saved / cfg state with the pending edits applied.
pub fn capture(
    schema: &Schema,
    desired: &Desired,
    video: &[(String, String)],
    edits: &Edits,
) -> ProfileState {
    let d = generate::apply_edits(desired, edits);
    let video_keys: Vec<&str> = schema
        .tabs
        .iter()
        .flat_map(|t| &t.sections)
        .flat_map(|s| &s.controls)
        .filter(|c| c.target == Target::Video)
        .flat_map(|c| c.video_keys.iter().map(String::as_str))
        .collect();
    ProfileState {
        convars: d
            .convars
            .iter()
            .filter(|c| !is_internal_convar(&c.name))
            .map(|c| (c.name.clone(), c.value.clone()))
            .collect(),
        binds: d.bindings.keys.clone(),
        analog: d.bindings.analog.clone(),
        video: generate::apply_video(video, edits)
            .into_iter()
            .filter(|(k, _)| video_keys.iter().any(|v| v.eq_ignore_ascii_case(k)))
            .collect(),
        crosshair_cycle: Some(d.crosshair_cycle),
        layout: Some(d.layout),
    }
}

/// Edits that turn `desired` / `video` into `target`. Convars the profile does not have are
/// left alone (there is no "unset"); keys it does not bind are unbound.
pub fn edits_to(desired: &Desired, video: &[(String, String)], target: &ProfileState) -> Edits {
    let mut e = Edits::default();
    for (name, value) in &target.convars {
        let now = desired
            .convars
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
            .map(|c| c.value.as_str());
        if now.is_none_or(|v| !generate::same_value(v, value)) {
            e.convars.insert(name.to_ascii_lowercase(), value.clone());
        }
    }
    let keys = &desired.bindings.keys;
    for (key, command) in &target.binds {
        let now = keys.iter().find(|(k, _)| k.eq_ignore_ascii_case(key));
        if now.is_none_or(|(_, c)| c != command) {
            e.binds.insert(key.clone(), command.clone());
        }
    }
    for (key, _) in keys {
        if !target
            .binds
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case(key))
        {
            e.binds.insert(key.clone(), String::new());
        }
    }
    for (axis, command) in &target.analog {
        let now = desired
            .bindings
            .analog
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(axis));
        if now.is_none_or(|(_, c)| c != command) {
            e.analog.insert(axis.to_ascii_lowercase(), command.clone());
        }
    }
    for (key, value) in &target.video {
        let now = video.iter().find(|(k, _)| k.eq_ignore_ascii_case(key));
        if now.is_none_or(|(_, v)| !generate::same_value(v, value)) {
            e.video.insert(key.clone(), value.clone());
        }
    }
    if let Some(cycle) = &target.crosshair_cycle
        && *cycle != desired.crosshair_cycle
    {
        e.crosshair_cycle = Some(cycle.clone());
    }
    if let Some(layout) = target.layout
        && layout != desired.layout
    {
        e.layout = Some(layout);
    }
    e
}

pub fn is_empty(e: &Edits) -> bool {
    e.convars.is_empty()
        && e.binds.is_empty()
        && e.analog.is_empty()
        && e.video.is_empty()
        && e.crosshair_cycle.is_none()
        && e.layout.is_none()
        && !e.remove_leftover
}

pub struct Profiles {
    dir: PathBuf,
}

impl Profiles {
    pub fn new(app_data: &Path) -> Self {
        Self {
            dir: app_data.join("profiles"),
        }
    }

    pub fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    /// Sorted by creation time.
    pub fn list(&self) -> Vec<Profile> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut list: Vec<Profile> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok())
            .collect();
        list.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
        list
    }

    pub fn get(&self, id: &str) -> Result<Profile, String> {
        self.list()
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("profile {id} not found"))
    }

    /// The profile last written, if it still exists.
    pub fn active(&self) -> Option<String> {
        let id = fs::read_to_string(self.dir.join(ACTIVE)).ok()?;
        let id = id.trim();
        self.list()
            .iter()
            .any(|p| p.id == id)
            .then(|| id.to_owned())
    }

    pub fn set_active(&self, id: &str) -> Result<(), String> {
        self.get(id)?;
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        fs::write(self.dir.join(ACTIVE), id).map_err(|e| e.to_string())
    }

    fn check_name(&self, name: &str, except: Option<&str>) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("The profile name is empty.".into());
        }
        if name.chars().count() > MAX_NAME {
            return Err(format!(
                "The profile name is longer than {MAX_NAME} characters."
            ));
        }
        if self
            .list()
            .iter()
            .any(|p| Some(p.id.as_str()) != except && p.name.to_lowercase() == name.to_lowercase())
        {
            return Err(format!("There is already a profile named \"{name}\"."));
        }
        Ok(name.to_owned())
    }

    fn write(&self, p: &Profile) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
        crate::writer::write_atomic(&self.path(&p.id), &json)
    }

    /// Copy of a profile under a new name (not the active one).
    pub fn duplicate(&self, id: &str, name: &str) -> Result<Profile, String> {
        let source = self.get(id)?;
        self.create(name, source.state)
    }

    /// New profile from `state`. The caller decides whether it becomes the active one.
    pub fn create(&self, name: &str, state: ProfileState) -> Result<Profile, String> {
        if self.list().len() >= MAX_PROFILES {
            return Err(format!(
                "There are already {MAX_PROFILES} profiles. Delete one first."
            ));
        }
        let name = self.check_name(name, None)?;
        let now = chrono::Local::now();
        let base = now.format("%Y%m%d-%H%M%S").to_string();
        let mut id = base.clone();
        let mut n = 2;
        while self.path(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        let stamp = now.format("%Y-%m-%d %H:%M:%S").to_string();
        let p = Profile {
            id,
            name,
            created: stamp.clone(),
            updated: stamp,
            state,
        };
        self.write(&p)?;
        Ok(p)
    }

    /// Replaces the values of a profile (backed up first).
    pub fn overwrite(
        &self,
        id: &str,
        state: ProfileState,
        backups: &Backups,
    ) -> Result<Profile, String> {
        let p = self.get(id)?;
        backups.create(&[self.path(id)], &format!("Profile \"{}\": save", p.name))?;
        self.set_state(id, state)
    }

    /// Replaces the values of a profile without a backup of its own (the caller backs the file
    /// up together with the cfg files it writes).
    pub fn set_state(&self, id: &str, state: ProfileState) -> Result<Profile, String> {
        let mut p = self.get(id)?;
        p.state = state;
        p.updated = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.write(&p)?;
        Ok(p)
    }

    pub fn rename(&self, id: &str, name: &str, backups: &Backups) -> Result<Profile, String> {
        let mut p = self.get(id)?;
        let name = self.check_name(name, Some(id))?;
        backups.create(
            &[self.path(id)],
            &format!("Profile \"{}\": rename to \"{name}\"", p.name),
        )?;
        p.name = name;
        self.write(&p)?;
        Ok(p)
    }

    pub fn delete(&self, id: &str, backups: &Backups) -> Result<(), String> {
        let p = self.get(id)?;
        backups.create(&[self.path(id)], &format!("Profile \"{}\": delete", p.name))?;
        fs::remove_file(self.path(id)).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{CfgState, DesiredConvar};
    use crate::vcfg::Bindings;

    fn desired(convars: &[(&str, &str)], keys: &[(&str, &str)]) -> Desired {
        Desired {
            convars: convars
                .iter()
                .map(|(n, v)| DesiredConvar {
                    name: (*n).into(),
                    value: (*v).into(),
                    saved: Some((*v).into()),
                    from_cfg: false,
                })
                .collect(),
            bindings: Bindings {
                keys: keys
                    .iter()
                    .map(|(k, c)| ((*k).into(), (*c).into()))
                    .collect(),
                analog: vec![("MOUSE_Y".into(), "pitch".into())],
            },
            crosshair_cycle: vec![],
            layout: Default::default(),
            cfg: CfgState::default(),
        }
    }

    #[test]
    fn edits_turn_one_state_into_another() {
        let schema = crate::store::bundled();
        let a = desired(
            &[("sensitivity", "1.5"), ("fps_max", "400")],
            &[("w", "+forward"), ("f", "+lookatweapon")],
        );
        let video = vec![
            ("setting.shaderquality".into(), "0".into()),
            ("Version".into(), "16".into()),
        ];
        let target = capture(&schema, &a, &video, &Edits::default());
        assert_eq!(
            target.video,
            vec![("setting.shaderquality".into(), "0".into())]
        );

        let b = desired(
            &[("sensitivity", "2"), ("fps_max", "400")],
            &[("w", "+forward"), ("g", "drop")],
        );
        let other_video = vec![("setting.shaderquality".into(), "1".into())];
        let e = edits_to(&b, &other_video, &target);
        assert_eq!(
            e.convars.get("sensitivity").map(String::as_str),
            Some("1.5")
        );
        assert!(!e.convars.contains_key("fps_max"));
        assert_eq!(e.binds.get("f").map(String::as_str), Some("+lookatweapon"));
        assert_eq!(e.binds.get("g").map(String::as_str), Some(""));
        assert!(!e.binds.contains_key("w"));
        assert!(e.analog.is_empty());
        assert_eq!(
            e.video.get("setting.shaderquality").map(String::as_str),
            Some("0")
        );

        // Applying the edits gives the profile back: nothing left to change
        let after = generate::apply_edits(&b, &e);
        let after_video = generate::apply_video(&other_video, &e);
        assert!(is_empty(&edits_to(&after, &after_video, &target)));
    }

    #[test]
    fn creates_renames_deletes_with_backups() {
        let root = std::env::temp_dir().join(format!("aes-profiles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let profiles = Profiles::new(&root);
        let backups = Backups::new(&root);
        let x = profiles.create("X", ProfileState::default()).unwrap();
        assert!(profiles.create("x", ProfileState::default()).is_err());
        assert!(profiles.create("  ", ProfileState::default()).is_err());
        let y = profiles.create("Y", ProfileState::default()).unwrap();
        let copy = profiles.duplicate(&x.id, "X copy").unwrap();
        assert_eq!(copy.state, x.state);
        assert!(profiles.duplicate(&x.id, "y").is_err());
        profiles.delete(&copy.id, &backups).unwrap();
        backups.delete(&[backups.list()[0].id.clone()]).unwrap();
        profiles.set_active(&x.id).unwrap();
        assert_eq!(profiles.active(), Some(x.id.clone()));

        assert!(profiles.rename(&y.id, "X", &backups).is_err());
        assert_eq!(profiles.rename(&y.id, "Z", &backups).unwrap().name, "Z");
        profiles.delete(&x.id, &backups).unwrap();
        assert_eq!(profiles.list().len(), 1);
        assert_eq!(profiles.active(), None);
        // rename + delete were backed up
        let list = backups.list();
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|b| b.reason == "Profile \"X\": delete"));

        for i in 0..MAX_PROFILES - 1 {
            profiles
                .create(&format!("P{i}"), ProfileState::default())
                .unwrap();
        }
        assert!(
            profiles
                .create("one too many", ProfileState::default())
                .is_err()
        );
        fs::remove_dir_all(&root).unwrap();
    }

    /// Reads the real install only: a profile of the current state needs no edits.
    #[test]
    #[ignore]
    fn roundtrip_local() {
        let env = crate::steam::detect().unwrap();
        let account = env.accounts.first().unwrap();
        let settings = crate::state::read_account(&env, account);
        let schema = crate::store::bundled();
        let snap = capture(
            &schema,
            &settings.desired,
            &settings.video,
            &Edits::default(),
        );
        println!(
            "{} convars, {} binds, {} analog, {} video",
            snap.convars.len(),
            snap.binds.len(),
            snap.analog.len(),
            snap.video.len()
        );
        let e = edits_to(&settings.desired, &settings.video, &snap);
        assert!(is_empty(&e), "{e:?}");
        // and an empty switch passes validation
        let errors = generate::validate(&schema, &e, &settings.video);
        assert!(errors.is_empty(), "{errors:?}");
    }
}
