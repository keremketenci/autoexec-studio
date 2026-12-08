//! Readers for the files CS2 saves settings into:
//! `cs2_user_convars_0_slot0.vcfg` / `cs2_machine_convars.vcfg` (section `config/convars`),
//! `cs2_user_keys_0_slot0.vcfg` and `user_keys_default.vcfg` (`config/bindings` and
//! `config/analogbindings`) and `cs2_video.txt` (section `video.cfg`).
//! All of them are KeyValues text without escape sequences.

use std::path::Path;

use serde::Serialize;

use crate::keyvalues;

/// Marks a stock binding the user removed.
pub const UNBOUND: &str = "<unbound>";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedConvar {
    /// Key as stored, for example `hud_scaling$3`.
    pub key: String,
    /// Console name without the `$N` version suffix, for example `hud_scaling`.
    pub name: String,
    /// Value as stored (`true` / `false` for bools).
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bindings {
    /// Key name -> command, in file order.
    pub keys: Vec<(String, String)>,
    /// Analog axis (`MOUSE_X`) -> command (`yaw`).
    pub analog: Vec<(String, String)>,
}

/// Console name for a stored key: drops a `$N` version suffix.
pub fn console_name(key: &str) -> &str {
    match key.rsplit_once('$') {
        Some((name, version))
            if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()) =>
        {
            name
        }
        _ => key,
    }
}

fn read(path: &Path) -> Result<keyvalues::Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    keyvalues::parse_raw(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn string_pairs(section: Option<&keyvalues::Value>) -> Vec<(String, String)> {
    section
        .map(|s| s.entries())
        .unwrap_or_default()
        .iter()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
        .collect()
}

pub fn parse_convars(text: &str) -> Result<Vec<SavedConvar>, String> {
    let doc = keyvalues::parse_raw(text).map_err(|e| e.to_string())?;
    Ok(string_pairs(doc.path(&["config", "convars"]))
        .into_iter()
        .map(|(key, value)| SavedConvar {
            name: console_name(&key).to_owned(),
            key,
            value,
        })
        .collect())
}

pub fn read_convars(path: &Path) -> Result<Vec<SavedConvar>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_convars(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_bindings(path: &Path) -> Result<Bindings, String> {
    let doc = read(path)?;
    Ok(Bindings {
        keys: string_pairs(doc.path(&["config", "bindings"])),
        analog: string_pairs(doc.path(&["config", "analogbindings"])),
    })
}

/// Stock bindings with the user's changes applied. A user entry replaces the stock entry for
/// the same key (case-insensitive); `<unbound>` removes it. Order: stock order, then new keys.
pub fn merge_bindings(stock: &Bindings, user: &Bindings) -> Bindings {
    fn merge(stock: &[(String, String)], user: &[(String, String)]) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = stock.to_vec();
        for (key, command) in user {
            let existing = out.iter().position(|(k, _)| k.eq_ignore_ascii_case(key));
            match (existing, command.as_str()) {
                (Some(i), UNBOUND) => {
                    out.remove(i);
                }
                (Some(i), _) => out[i] = (key.clone(), command.clone()),
                (None, UNBOUND) => {}
                (None, _) => out.push((key.clone(), command.clone())),
            }
        }
        out
    }
    Bindings {
        keys: merge(&stock.keys, &user.keys),
        analog: merge(&stock.analog, &user.analog),
    }
}

pub fn read_video(path: &Path) -> Result<Vec<(String, String)>, String> {
    let doc = read(path)?;
    let section = doc
        .get("video.cfg")
        .ok_or_else(|| format!("{}: missing \"video.cfg\" section", path.display()))?;
    Ok(string_pairs(Some(section)))
}

/// Changes values in `cs2_video.txt` text in place, keeping layout and line endings. Keys that
/// are not in the file are added before the closing brace of the `video.cfg` block.
pub fn set_video_values(text: &str, changes: &[(String, String)]) -> Result<String, String> {
    if let Some((k, v)) = changes
        .iter()
        .find(|(k, v)| k.contains(['"', '\n', '\r']) || v.contains(['"', '\n', '\r']))
    {
        return Err(format!("cs2_video.txt: invalid entry {k:?} = {v:?}"));
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(eol).map(str::to_owned).collect();
    let mut done = vec![false; changes.len()];
    for line in lines.iter_mut() {
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        // `"key"<ws>"value"`: no escapes in this file
        let mut parts = trimmed.split('"');
        let (Some(""), Some(key), Some(gap), Some(_value), Some(rest)) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            continue;
        };
        if !gap.trim().is_empty() || parts.next().is_some() {
            continue;
        }
        if let Some(i) = changes
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case(key))
        {
            *line = format!("{indent}\"{key}\"{gap}\"{}\"{rest}", changes[i].1);
            done[i] = true;
        }
    }
    let missing: Vec<String> = changes
        .iter()
        .zip(&done)
        .filter(|(_, d)| !**d)
        .map(|((k, v), _)| format!("\t\"{k}\"\t\t\"{v}\""))
        .collect();
    if !missing.is_empty() {
        let close = lines
            .iter()
            .rposition(|l| l.trim() == "}")
            .ok_or("cs2_video.txt: no closing brace")?;
        lines.splice(close..close, missing);
    }
    Ok(lines.join(eol))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_video_values_in_place() {
        let text = "\"video.cfg\"\r\n{\r\n\t\"setting.fullscreen\"\t\t\"0\"\r\n\t\"setting.mat_vsync\"\t\t\"1\"\r\n}\r\n";
        let out = set_video_values(
            text,
            &[
                ("setting.fullscreen".into(), "1".into()),
                ("setting.new_key".into(), "2".into()),
            ],
        )
        .unwrap();
        assert_eq!(
            out,
            "\"video.cfg\"\r\n{\r\n\t\"setting.fullscreen\"\t\t\"1\"\r\n\t\"setting.mat_vsync\"\t\t\"1\"\r\n\t\"setting.new_key\"\t\t\"2\"\r\n}\r\n"
        );
        assert!(set_video_values(text, &[("a".into(), "x\"y".into())]).is_err());
        let parsed = keyvalues::parse_raw(&out).unwrap();
        assert_eq!(
            parsed
                .path(&["video.cfg", "setting.fullscreen"])
                .and_then(|v| v.as_str()),
            Some("1")
        );
    }

    #[test]
    fn strips_version_suffix() {
        assert_eq!(console_name("hud_scaling$3"), "hud_scaling");
        assert_eq!(console_name("sensitivity"), "sensitivity");
        assert_eq!(console_name("odd$name"), "odd$name");
        assert_eq!(console_name("trailing$"), "trailing$");
    }

    #[test]
    fn parses_convars() {
        let text = "\"config\"\n{\n\t\"convars\"\n\t{\n\t\t\"hud_scaling$3\"\t\t\"0.95\"\n\t\t\"cl_crosshairdot\"\t\t\"false\"\n\t}\n}\n";
        let convars = parse_convars(text).unwrap();
        assert_eq!(convars.len(), 2);
        assert_eq!(convars[0].name, "hud_scaling");
        assert_eq!(convars[0].key, "hud_scaling$3");
        assert_eq!(convars[1].value, "false");
    }

    fn b(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn merges_user_bindings_over_stock() {
        let stock = Bindings {
            keys: b(&[
                ("w", "+forward"),
                ("z", "radio"),
                ("MOUSE1", "+attack"),
                ("`", "toggleconsole"),
            ]),
            analog: b(&[("MOUSE_X", "yaw"), ("MOUSE_Y", "pitch")]),
        };
        let user = Bindings {
            keys: b(&[
                ("Z", "<unbound>"),
                ("`", "nextcross"),
                ("\\", "toggleconsole"),
                ("k", "<unbound>"),
            ]),
            analog: b(&[("MOUSE_Y", "!pitch")]),
        };
        let merged = merge_bindings(&stock, &user);
        assert_eq!(
            merged.keys,
            b(&[
                ("w", "+forward"),
                ("MOUSE1", "+attack"),
                ("`", "nextcross"),
                ("\\", "toggleconsole")
            ])
        );
        assert_eq!(
            merged.analog,
            b(&[("MOUSE_X", "yaw"), ("MOUSE_Y", "!pitch")])
        );
    }
}
