//! Schema cache under the app data folder: `schemas/<buildid>.json`, one file per game build.
//! Older files are kept for the "Game updated" diff. If extraction fails, the newest cached
//! schema is used, and if there is none, the snapshot bundled with the app.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::extract;
use crate::schema::{GameBuild, SCHEMA_FORMAT, Schema};
use crate::steam::Environment;

/// Snapshot committed to the repo (`src-tauri/fixtures/schema/snapshot.json`).
const BUNDLED: &str = include_str!("../fixtures/schema/snapshot.json");
const FULLY_INSTALLED: u32 = 4;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SchemaSource {
    /// Read from the cache for the installed build.
    Cached,
    /// Extracted now from the game files.
    Extracted,
    /// The installed build could not be used; `reason` says why.
    Fallback { reason: String, from: FallbackFrom },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FallbackFrom {
    /// An older cached schema.
    Cache,
    /// The snapshot that ships with the app.
    Bundled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedSchema {
    pub schema: Schema,
    pub source: SchemaSource,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(app_data: &Path) -> Self {
        Self {
            dir: app_data.to_path_buf(),
        }
    }

    fn schema_dir(&self) -> PathBuf {
        self.dir.join("schemas")
    }

    fn schema_file(&self, build_id: &str) -> PathBuf {
        // Build ids are digits; anything else is replaced to keep the name a plain file name
        let safe: String = build_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.schema_dir().join(format!("{safe}.json"))
    }

    /// Build whose update report the user has seen (`seen_build.txt`).
    pub fn seen_build(&self) -> Option<String> {
        fs::read_to_string(self.dir.join("seen_build.txt"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    pub fn set_seen_build(&self, build_id: &str) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        fs::write(self.dir.join("seen_build.txt"), build_id).map_err(|e| e.to_string())
    }

    /// Schemas of other builds to compare with: the cache plus the bundled snapshot.
    pub fn known_builds(&self) -> Vec<Schema> {
        let mut all = self.cached();
        let snapshot = bundled();
        if !all
            .iter()
            .any(|s| s.game.build_id == snapshot.game.build_id)
        {
            all.push(snapshot);
        }
        all
    }

    pub fn log(&self, message: &str) {
        let dir = self.dir.join("logs");
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("extract.log"))
        {
            let _ = writeln!(f, "{} {message}", chrono::Utc::now().to_rfc3339());
        }
    }

    fn read(path: &Path) -> Option<Schema> {
        let text = fs::read_to_string(path).ok()?;
        let mut schema: Schema = serde_json::from_str(&text).ok()?;
        crate::schema::apply_overrides(&mut schema);
        (schema.format == SCHEMA_FORMAT).then_some(schema)
    }

    fn save(&self, schema: &Schema) -> Result<(), String> {
        let build = schema
            .game
            .build_id
            .as_deref()
            .ok_or("schema has no build id")?;
        fs::create_dir_all(self.schema_dir()).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(schema).map_err(|e| e.to_string())?;
        let path = self.schema_file(build);
        // Unique temp name: two loads can run at the same time (React strict mode)
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let tmp = path.with_extension(format!("json.{}-{nanos}.tmp", std::process::id()));
        fs::write(&tmp, json).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    /// Cached schemas, newest build first.
    pub fn cached(&self) -> Vec<Schema> {
        let Ok(entries) = fs::read_dir(self.schema_dir()) else {
            return Vec::new();
        };
        let mut schemas: Vec<Schema> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| Self::read(&e.path()))
            .collect();
        schemas.sort_by_key(|s| {
            std::cmp::Reverse(
                s.game
                    .build_id
                    .as_deref()
                    .and_then(|b| b.parse::<u64>().ok())
                    .unwrap_or(0),
            )
        });
        schemas
    }

    fn fallback(&self, reason: String) -> LoadedSchema {
        self.log(&format!("using fallback schema: {reason}"));
        if let Some(schema) = self.cached().into_iter().next() {
            return LoadedSchema {
                schema,
                source: SchemaSource::Fallback {
                    reason,
                    from: FallbackFrom::Cache,
                },
            };
        }
        LoadedSchema {
            schema: bundled(),
            source: SchemaSource::Fallback {
                reason,
                from: FallbackFrom::Bundled,
            },
        }
    }

    /// The schema for the installed game: cached, freshly extracted, or a fallback.
    pub fn load(&self, env: &Environment) -> LoadedSchema {
        let Some(build_id) = env.version.build_id.clone() else {
            return self.fallback("the game build id could not be read".into());
        };
        if let Some(schema) = Self::read(&self.schema_file(&build_id)) {
            return LoadedSchema {
                schema,
                source: SchemaSource::Cached,
            };
        }
        if env.version.state_flags != Some(FULLY_INSTALLED) {
            return self.fallback(format!(
                "Steam is still updating the game (StateFlags {:?})",
                env.version.state_flags
            ));
        }
        let game = GameBuild {
            build_id: Some(build_id),
            client_version: env.version.client_version.clone(),
            patch_version: env.version.patch_version.clone(),
        };
        match extract::extract(&env.game_dir, game) {
            Ok(mut schema) => {
                crate::schema::apply_overrides(&mut schema);
                if let Err(e) = self.save(&schema) {
                    self.log(&format!("could not cache the schema: {e}"));
                }
                LoadedSchema {
                    schema,
                    source: SchemaSource::Extracted,
                }
            }
            Err(e) => self.fallback(format!("extraction failed: {e}")),
        }
    }
}

pub fn bundled() -> Schema {
    let mut schema: Schema =
        serde_json::from_str(BUNDLED).expect("bundled schema snapshot is valid");
    crate::schema::apply_overrides(&mut schema);
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_snapshot_is_current_format() {
        let s = bundled();
        assert_eq!(s.format, SCHEMA_FORMAT);
        assert!(s.tabs.len() >= 5);
        assert!(s.game.build_id.is_some());
    }

    #[test]
    fn caches_by_build_and_lists_newest_first() {
        let dir = std::env::temp_dir().join(format!("aes-store-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::new(&dir);
        let mut a = bundled();
        a.game.build_id = Some("100".into());
        let mut b = bundled();
        b.game.build_id = Some("200".into());
        store.save(&a).unwrap();
        store.save(&b).unwrap();
        let cached = store.cached();
        assert_eq!(cached.len(), 2);
        assert_eq!(cached[0].game.build_id.as_deref(), Some("200"));

        let fb = store.fallback("test".into());
        assert!(matches!(
            fb.source,
            SchemaSource::Fallback {
                from: FallbackFrom::Cache,
                ..
            }
        ));
        assert_eq!(fb.schema.game.build_id.as_deref(), Some("200"));
        fs::remove_dir_all(&dir).unwrap();

        let empty = Store::new(&dir);
        let fb = empty.fallback("none".into());
        assert!(matches!(
            fb.source,
            SchemaSource::Fallback {
                from: FallbackFrom::Bundled,
                ..
            }
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
