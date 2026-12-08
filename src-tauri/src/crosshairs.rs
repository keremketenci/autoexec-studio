//! The crosshair list: named crosshairs (full sets of `cl_crosshair*` values) shared by all
//! accounts and profiles, stored in order in `<app data>/crosshairs.json`. Which of them the
//! cycle key steps through is part of the written state (`Edits::crosshair_cycle`), so profiles
//! keep their own selection. Changes that drop data (update, rename, delete) back the file up
//! first, so a restore in Advanced > Backups brings it back.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backup::Backups;

pub const MAX_CROSSHAIRS: usize = 50;
const MAX_NAME: usize = 40;
const FILE: &str = "crosshairs.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crosshair {
    pub id: String,
    pub name: String,
    /// Convar -> value, in the order they are written.
    pub values: Vec<(String, String)>,
}

/// Convars a crosshair is made of.
pub fn is_crosshair_convar(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("cl_crosshair") || n.starts_with("cl_ironsight")
}

/// Keeps crosshair convars with values that are safe on a cfg line, sorted by name.
fn clean(values: Vec<(String, String)>) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, value) in values {
        if !is_crosshair_convar(&name) {
            continue;
        }
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(format!("{name}: not a convar name"));
        }
        if value.contains(['"', ';', '\n', '\r']) {
            return Err(format!("{name}: the value contains \", ; or a line break"));
        }
        let name = name.to_ascii_lowercase();
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some(entry) => entry.1 = value,
            None => out.push((name, value)),
        }
    }
    if out.is_empty() {
        return Err("No crosshair values.".into());
    }
    out.sort();
    Ok(out)
}

fn check_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The crosshair name is empty.".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!(
            "The crosshair name is longer than {MAX_NAME} characters."
        ));
    }
    Ok(name.to_owned())
}

pub struct Crosshairs {
    path: PathBuf,
}

impl Crosshairs {
    pub fn new(app_data: &Path) -> Self {
        Self {
            path: app_data.join(FILE),
        }
    }

    pub fn list(&self) -> Vec<Crosshair> {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write(&self, list: &[Crosshair]) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        crate::writer::write_atomic(&self.path, &json)
    }

    fn find(list: &[Crosshair], id: &str) -> Result<usize, String> {
        list.iter()
            .position(|c| c.id == id)
            .ok_or_else(|| format!("crosshair {id} not found"))
    }

    /// Adds a crosshair at the end of the list.
    pub fn add(&self, name: &str, values: Vec<(String, String)>) -> Result<Crosshair, String> {
        let mut list = self.list();
        if list.len() >= MAX_CROSSHAIRS {
            return Err(format!(
                "There are already {MAX_CROSSHAIRS} crosshairs. Delete one first."
            ));
        }
        // Ids are never reused: profiles may still name a deleted one in their cycle
        let mut stamp = chrono::Local::now().timestamp_millis();
        while list.iter().any(|c| c.id == format!("x{stamp}")) {
            stamp += 1;
        }
        let c = Crosshair {
            id: format!("x{stamp}"),
            name: check_name(name)?,
            values: clean(values)?,
        };
        list.push(c.clone());
        self.write(&list)?;
        Ok(c)
    }

    /// Replaces the values of a crosshair (backed up first).
    pub fn update(
        &self,
        id: &str,
        values: Vec<(String, String)>,
        backups: &Backups,
    ) -> Result<Crosshair, String> {
        let mut list = self.list();
        let i = Self::find(&list, id)?;
        let values = clean(values)?;
        backups.create(
            std::slice::from_ref(&self.path),
            &format!("Crosshair \"{}\": update", list[i].name),
        )?;
        list[i].values = values;
        self.write(&list)?;
        Ok(list[i].clone())
    }

    pub fn rename(&self, id: &str, name: &str, backups: &Backups) -> Result<Crosshair, String> {
        let mut list = self.list();
        let i = Self::find(&list, id)?;
        let name = check_name(name)?;
        backups.create(
            std::slice::from_ref(&self.path),
            &format!("Crosshair \"{}\": rename to \"{name}\"", list[i].name),
        )?;
        list[i].name = name;
        self.write(&list)?;
        Ok(list[i].clone())
    }

    pub fn delete(&self, id: &str, backups: &Backups) -> Result<(), String> {
        let mut list = self.list();
        let i = Self::find(&list, id)?;
        backups.create(
            std::slice::from_ref(&self.path),
            &format!("Crosshair \"{}\": delete", list[i].name),
        )?;
        list.remove(i);
        self.write(&list)
    }

    /// New order of the list; `ids` must name every crosshair once.
    pub fn reorder(&self, ids: &[String]) -> Result<Vec<Crosshair>, String> {
        let list = self.list();
        if ids.len() != list.len() {
            return Err("The new order does not list every crosshair.".into());
        }
        let mut out = Vec::with_capacity(list.len());
        for id in ids {
            let i = Self::find(&list, id)?;
            if out.iter().any(|c: &Crosshair| &c.id == id) {
                return Err(format!("crosshair {id} is listed twice"));
            }
            out.push(list[i].clone());
        }
        self.write(&out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(n, v)| ((*n).into(), (*v).into()))
            .collect()
    }

    #[test]
    fn keeps_only_safe_crosshair_values() {
        let out = clean(v(&[
            ("cl_crosshair_gap", "3"),
            ("sensitivity", "2"),
            ("CL_CROSSHAIRDOT", "1"),
        ]))
        .unwrap();
        assert_eq!(
            out,
            v(&[("cl_crosshair_gap", "3"), ("cl_crosshairdot", "1")])
        );
        assert!(clean(v(&[("cl_crosshair_gap", "3; quit")])).is_err());
        assert!(clean(v(&[("sensitivity", "2")])).is_err());
    }

    #[test]
    fn adds_updates_renames_reorders_deletes() {
        let root = std::env::temp_dir().join(format!("aes-crosshairs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = Crosshairs::new(&root);
        let backups = Backups::new(&root);
        let a = store.add("Dot", v(&[("cl_crosshair_gap", "0")])).unwrap();
        let b = store.add("Cross", v(&[("cl_crosshair_gap", "3")])).unwrap();
        assert_ne!(a.id, b.id);
        assert!(store.add(" ", v(&[("cl_crosshair_gap", "0")])).is_err());

        store
            .update(&a.id, v(&[("cl_crosshair_gap", "1")]), &backups)
            .unwrap();
        store.rename(&b.id, "Big", &backups).unwrap();
        let order = store.reorder(&[b.id.clone(), a.id.clone()]).unwrap();
        assert_eq!(order[0].name, "Big");
        assert_eq!(order[1].values, v(&[("cl_crosshair_gap", "1")]));
        assert!(store.reorder(std::slice::from_ref(&a.id)).is_err());

        store.delete(&b.id, &backups).unwrap();
        assert_eq!(store.list().len(), 1);
        // Ids are not reused after a delete
        let c = store.add("New", v(&[("cl_crosshair_gap", "2")])).unwrap();
        assert_ne!(c.id, b.id);
        assert_eq!(backups.list().len(), 3);
        fs::remove_dir_all(&root).unwrap();
    }
}
