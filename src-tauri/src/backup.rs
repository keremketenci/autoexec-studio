//! Backups under `<app data>/backups/<YYYY-MM-DD_HH-MM-SS>/`: a copy of every file before it is
//! overwritten or removed, plus `manifest.json` with the original paths and the files the write
//! created (so a restore can remove them again).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MANIFEST: &str = "manifest.json";
/// Backups kept by `prune` (the newest ones).
pub const KEEP: usize = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub original: PathBuf,
    /// File name inside the backup folder.
    pub stored: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    /// Local time, `YYYY-MM-DD HH:MM:SS`.
    pub created: String,
    /// What the backup was made for ("Write cfg files", "Restore ...").
    pub reason: String,
    pub files: Vec<BackupFile>,
    /// Files that did not exist before the write.
    #[serde(default)]
    pub created_files: Vec<PathBuf>,
    #[serde(skip_deserializing)]
    pub dir: PathBuf,
    /// Bytes on disk (filled by `list`).
    #[serde(skip_deserializing)]
    pub size: u64,
}

pub struct Backups {
    dir: PathBuf,
}

impl Backups {
    pub fn new(app_data: &Path) -> Self {
        Self {
            dir: app_data.join("backups"),
        }
    }

    /// Copies the existing files among `paths`; the others are recorded as created.
    pub fn create(&self, paths: &[PathBuf], reason: &str) -> Result<BackupInfo, String> {
        let now = chrono::Local::now();
        let base = now.format("%Y-%m-%d_%H-%M-%S").to_string();
        // Two writes in the same second get a suffix
        let mut id = base.clone();
        let mut n = 2;
        while self.dir.join(&id).exists() {
            id = format!("{base}_{n}");
            n += 1;
        }
        let dir = self.dir.join(&id);
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut files = Vec::new();
        let mut created_files = Vec::new();
        for (i, path) in paths.iter().enumerate() {
            if path.is_file() {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "file".into());
                let stored = format!("{i:02}_{name}");
                fs::copy(path, dir.join(&stored))
                    .map_err(|e| format!("backup of {}: {e}", path.display()))?;
                files.push(BackupFile {
                    original: path.clone(),
                    stored,
                });
            } else {
                created_files.push(path.clone());
            }
        }
        let info = BackupInfo {
            id,
            created: now.format("%Y-%m-%d %H:%M:%S").to_string(),
            reason: reason.to_owned(),
            files,
            created_files,
            dir: dir.clone(),
            size: 0,
        };
        let json = serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?;
        fs::write(dir.join(MANIFEST), json).map_err(|e| e.to_string())?;
        Ok(info)
    }

    /// Newest first.
    pub fn list(&self) -> Vec<BackupInfo> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut list: Vec<BackupInfo> = entries
            .flatten()
            .filter_map(|e| {
                let text = fs::read_to_string(e.path().join(MANIFEST)).ok()?;
                let mut info: BackupInfo = serde_json::from_str(&text).ok()?;
                info.dir = e.path();
                info.size = dir_size(&info.dir);
                Some(info)
            })
            .collect();
        list.sort_by(|a, b| b.id.cmp(&a.id));
        list
    }

    pub fn get(&self, id: &str) -> Option<BackupInfo> {
        self.list().into_iter().find(|b| b.id == id)
    }

    /// Deletes the backups with these ids (only folders listed by `list`, so nothing outside
    /// the backups folder). Returns how many were deleted.
    pub fn delete(&self, ids: &[String]) -> Result<usize, String> {
        let mut deleted = 0;
        for b in self.list().into_iter().filter(|b| ids.contains(&b.id)) {
            if b.dir.parent() != Some(self.dir.as_path()) {
                return Err(format!("{} is not a backup folder", b.dir.display()));
            }
            fs::remove_dir_all(&b.dir).map_err(|e| format!("{}: {e}", b.dir.display()))?;
            deleted += 1;
        }
        Ok(deleted)
    }
}

impl Backups {
    /// Deletes all but the newest `keep` backups. Called after an operation is complete (never
    /// while a backup is being restored); returns how many were deleted.
    /// Folder with the user's own files the app replaced (a hand-made `autoexec.cfg`). Never
    /// pruned, unlike the backups.
    pub fn originals_dir(&self) -> PathBuf {
        self.dir
            .parent()
            .map_or_else(|| self.dir.join("originals"), |p| p.join("originals"))
    }

    /// Keeps a copy of a hand-made file in `originals_dir` as `<date_time>_<name>`; nothing is
    /// added when the same content is there already.
    pub fn keep_original(&self, name: &str, content: &[u8]) -> Result<PathBuf, String> {
        let dir = self.originals_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                if fs::read(e.path()).is_ok_and(|c| c == content) {
                    return Ok(e.path());
                }
            }
        }
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let path = dir.join(format!("{stamp}_{name}"));
        fs::write(&path, content).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    pub fn prune(&self, keep: usize) -> Result<usize, String> {
        let old: Vec<String> = self.list().into_iter().skip(keep).map(|b| b.id).collect();
        if old.is_empty() {
            return Ok(0);
        }
        self.delete(&old)
    }
}

fn dir_size(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| e.metadata().ok())
                .filter(|m| m.is_file())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_lists_backups() {
        let root = std::env::temp_dir().join(format!("aes-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let existing = root.join("binds.cfg");
        fs::write(&existing, "bind a b").unwrap();
        let missing = root.join("hud.cfg");

        let backups = Backups::new(&root.join("data"));
        let a = backups
            .create(&[existing.clone(), missing.clone()], "test")
            .unwrap();
        let b = backups
            .create(std::slice::from_ref(&existing), "second")
            .unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(a.files.len(), 1);
        assert_eq!(a.created_files, vec![missing]);
        assert_eq!(
            fs::read_to_string(a.dir.join(&a.files[0].stored)).unwrap(),
            "bind a b"
        );
        let list = backups.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, b.id);
        assert!(backups.get(&a.id).is_some());
        assert!(list[0].size > 0);
        assert_eq!(backups.delete(&[a.id.clone(), "nope".into()]).unwrap(), 1);
        assert!(backups.get(&a.id).is_none());
        assert!(!a.dir.exists());
        assert_eq!(backups.list().len(), 1);
        for i in 0..3 {
            backups
                .create(std::slice::from_ref(&existing), &format!("more {i}"))
                .unwrap();
        }
        assert_eq!(backups.prune(2).unwrap(), 2);
        let left = backups.list();
        assert_eq!(left.len(), 2);
        assert_eq!(left[0].reason, "more 2");
        fs::remove_dir_all(&root).unwrap();
    }
}
