//! Extraction report: what the schema contains and how it lines up with the settings CS2 has
//! saved for an account.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::schema::{self, ControlKind, GameBuild, Module, Schema, Target};
use crate::vcfg::{self, Bindings, SavedConvar};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub game: GameBuild,
    pub tabs: Vec<TabSummary>,
    /// Controls that are not written to a cfg file (video file or nothing).
    pub not_in_cfg: Vec<ControlRef>,
    /// Convars used by menu controls that the account's settings files do not contain.
    pub menu_convars_not_saved: Vec<String>,
    /// Saved convars that no menu control uses, with the cfg module they go to.
    pub saved_not_in_menu: Vec<SavedOnly>,
    pub binds: BindSummary,
    pub video: VideoSummary,
    pub warnings: Vec<String>,
    /// Files that could not be read (the rest of the report is still filled).
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabSummary {
    pub id: String,
    pub label: String,
    pub hidden: bool,
    pub sections: usize,
    pub controls: usize,
    pub by_kind: BTreeMap<ControlKind, usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlRef {
    pub tab: String,
    pub id: String,
    pub label: Option<String>,
    pub kind: ControlKind,
    pub target: Target,
    pub video_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedOnly {
    pub name: String,
    /// `user` or `machine`.
    pub source: &'static str,
    pub value: String,
    pub module: Module,
    /// UI state or cache: written as a comment only.
    pub internal: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BindSummary {
    pub menu_actions: usize,
    /// Menu actions without any key.
    pub unbound_actions: Vec<String>,
    /// Bound commands that are not a menu action (custom binds), as (key, command).
    pub custom_binds: Vec<(String, String)>,
    pub analog: Vec<(String, String)>,
    pub total_keys: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoSummary {
    pub keys_in_file: usize,
    /// Keys in `cs2_video.txt` that no video control and no internal-key rule covers.
    pub unknown_keys: Vec<String>,
    /// Keys the video controls use that the file does not have.
    pub missing_keys: Vec<String>,
}

pub struct SavedFiles {
    pub user_convars: Result<Vec<SavedConvar>, String>,
    pub machine_convars: Result<Vec<SavedConvar>, String>,
    pub stock_binds: Result<Bindings, String>,
    pub user_binds: Result<Bindings, String>,
    pub video: Result<Vec<(String, String)>, String>,
}

impl SavedFiles {
    pub fn read(account_cfg: &Path, game_cfg: &Path) -> Self {
        Self {
            user_convars: vcfg::read_convars(&account_cfg.join("cs2_user_convars_0_slot0.vcfg")),
            machine_convars: vcfg::read_convars(&account_cfg.join("cs2_machine_convars.vcfg")),
            stock_binds: vcfg::read_bindings(&game_cfg.join("user_keys_default.vcfg")),
            user_binds: vcfg::read_bindings(&account_cfg.join("cs2_user_keys_0_slot0.vcfg")),
            video: vcfg::read_video(&account_cfg.join("cs2_video.txt")),
        }
    }
}

fn ok_or_log<T: Clone + Default>(r: &Result<T, String>, errors: &mut Vec<String>) -> T {
    match r {
        Ok(v) => v.clone(),
        Err(e) => {
            errors.push(e.clone());
            T::default()
        }
    }
}

pub fn build(schema: &Schema, saved: &SavedFiles) -> Report {
    let mut errors = Vec::new();
    let user = ok_or_log(&saved.user_convars, &mut errors);
    let machine = ok_or_log(&saved.machine_convars, &mut errors);
    let stock = ok_or_log(&saved.stock_binds, &mut errors);
    let user_binds = ok_or_log(&saved.user_binds, &mut errors);
    let video = ok_or_log(&saved.video, &mut errors);

    let mut tabs = Vec::new();
    let mut not_in_cfg = Vec::new();
    let mut menu_convars = BTreeSet::new();
    let mut menu_binds = BTreeSet::new();
    let mut video_keys = BTreeSet::new();
    for tab in &schema.tabs {
        let mut by_kind = BTreeMap::new();
        let mut controls = 0;
        for c in tab.sections.iter().flat_map(|s| &s.controls) {
            controls += 1;
            *by_kind.entry(c.kind).or_insert(0) += 1;
            if let Some(b) = &c.bind {
                menu_binds.insert(b.to_ascii_lowercase());
            }
            video_keys.extend(c.video_keys.iter().cloned());
            if !matches!(c.target, Target::Unsupported { .. }) {
                menu_convars.extend(c.all_convars().map(str::to_ascii_lowercase));
            }
            if !matches!(c.target, Target::Cfg { .. }) {
                not_in_cfg.push(ControlRef {
                    tab: tab.id.clone(),
                    id: c.id.clone(),
                    label: c.label.clone(),
                    kind: c.kind,
                    target: c.target.clone(),
                    video_keys: c.video_keys.clone(),
                });
            }
        }
        tabs.push(TabSummary {
            id: tab.id.clone(),
            label: tab.label.clone(),
            hidden: tab.hidden,
            sections: tab.sections.len(),
            controls,
            by_kind,
        });
    }

    let saved_names: BTreeSet<String> = user
        .iter()
        .chain(&machine)
        .map(|c| c.name.to_ascii_lowercase())
        .collect();
    let menu_convars_not_saved = menu_convars
        .iter()
        .filter(|c| !saved_names.contains(*c))
        .cloned()
        .collect();

    let mut saved_not_in_menu: Vec<SavedOnly> = user
        .iter()
        .map(|c| ("user", c))
        .chain(machine.iter().map(|c| ("machine", c)))
        .filter(|(_, c)| !menu_convars.contains(&c.name.to_ascii_lowercase()))
        .map(|(source, c)| SavedOnly {
            name: c.name.clone(),
            source,
            value: c.value.clone(),
            module: schema::module_for_convar(&c.name),
            internal: schema::is_internal_convar(&c.name),
        })
        .collect();
    saved_not_in_menu.sort_by(|a, b| (a.module, &a.name).cmp(&(b.module, &b.name)));

    let merged = vcfg::merge_bindings(&stock, &user_binds);
    let bound: BTreeSet<String> = merged
        .keys
        .iter()
        .map(|(_, cmd)| cmd.to_ascii_lowercase())
        .collect();
    let binds = BindSummary {
        menu_actions: menu_binds.len(),
        unbound_actions: menu_binds
            .iter()
            .filter(|b| !bound.contains(*b))
            .cloned()
            .collect(),
        custom_binds: merged
            .keys
            .iter()
            .filter(|(_, cmd)| !menu_binds.contains(&cmd.to_ascii_lowercase()))
            .cloned()
            .collect(),
        analog: merged.analog.clone(),
        total_keys: merged.keys.len(),
    };

    let file_keys: BTreeSet<&str> = video.iter().map(|(k, _)| k.as_str()).collect();
    let video = VideoSummary {
        keys_in_file: video.len(),
        unknown_keys: video
            .iter()
            .map(|(k, _)| k)
            .filter(|k| {
                !video_keys.contains(*k) && !schema::VIDEO_INTERNAL_KEYS.contains(&k.as_str())
            })
            .cloned()
            .collect(),
        missing_keys: video_keys
            .iter()
            .filter(|k| !file_keys.contains(k.as_str()))
            .cloned()
            .collect(),
    };

    Report {
        game: schema.game.clone(),
        tabs,
        not_in_cfg,
        menu_convars_not_saved,
        saved_not_in_menu,
        binds,
        video,
        warnings: schema.warnings.clone(),
        errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Control, Section, Tab};

    fn schema() -> Schema {
        let mut sens = Control::new(
            "K/sensitivity".into(),
            ControlKind::Slider,
            Target::Cfg {
                module: Module::Input,
            },
        );
        sens.convar = Some("sensitivity".into());
        let mut fire = Control::new(
            "K/bind:+attack".into(),
            ControlKind::KeyBinder,
            Target::Cfg {
                module: Module::Binds,
            },
        );
        fire.bind = Some("+attack".into());
        let mut jump = Control::new(
            "K/bind:+jump".into(),
            ControlKind::KeyBinder,
            Target::Cfg {
                module: Module::Binds,
            },
        );
        jump.bind = Some("+jump".into());
        let mut aa = Control::new("V/AAMode".into(), ControlKind::Dropdown, Target::Video);
        aa.video_keys = vec!["setting.msaa_samples".into()];
        let mut tp = Control::new(
            "G/thread_pool_option".into(),
            ControlKind::Dropdown,
            Target::Unsupported { reason: "x".into() },
        );
        tp.convar = Some("thread_pool_option".into());
        let mut gap = Control::new(
            "C/cl_crosshair_gap".into(),
            ControlKind::Slider,
            Target::Cfg {
                module: Module::Crosshair,
            },
        );
        gap.convar = Some("cl_crosshair_gap".into());
        Schema {
            format: schema::SCHEMA_FORMAT,
            game: GameBuild::default(),
            extracted_at: String::new(),
            tabs: vec![Tab {
                id: "K".into(),
                label: "#k".into(),
                source: "k".into(),
                hidden: false,
                sections: vec![Section {
                    id: "s".into(),
                    label: None,
                    controls: vec![sens, fire, jump, aa, tp, gap],
                }],
            }],
            chat_wheel: None,
            video_presets: vec![],
            strings: Default::default(),
            warnings: vec![],
        }
    }

    fn convar(name: &str, value: &str) -> SavedConvar {
        SavedConvar {
            key: name.into(),
            name: vcfg::console_name(name).into(),
            value: value.into(),
        }
    }

    fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn reports_coverage() {
        let saved = SavedFiles {
            user_convars: Ok(vec![
                convar("sensitivity", "1.2"),
                convar("cl_crosshairsize$2", "2"),
                convar("ui_playsettings_maps", "x"),
            ]),
            machine_convars: Ok(vec![convar("fps_max", "400")]),
            stock_binds: Ok(Bindings {
                keys: pairs(&[("MOUSE1", "+attack"), ("SPACE", "+jump")]),
                analog: pairs(&[("MOUSE_X", "yaw")]),
            }),
            user_binds: Ok(Bindings {
                keys: pairs(&[("SPACE", "<unbound>"), ("`", "nextcross")]),
                analog: vec![],
            }),
            video: Err("cs2_video.txt: missing".into()),
        };
        let r = build(&schema(), &saved);
        assert_eq!(r.tabs[0].controls, 6);
        assert_eq!(r.not_in_cfg.len(), 2); // video + unsupported
        assert_eq!(r.menu_convars_not_saved, vec!["cl_crosshair_gap"]);
        let names: Vec<&str> = r
            .saved_not_in_menu
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["cl_crosshairsize", "fps_max", "ui_playsettings_maps"]
        );
        assert!(r.saved_not_in_menu[2].internal);
        assert_eq!(r.binds.unbound_actions, vec!["+jump"]);
        assert_eq!(r.binds.custom_binds, pairs(&[("`", "nextcross")]));
        assert_eq!(r.errors.len(), 1);
    }
}

#[cfg(test)]
mod local_install {
    /// Report for the newest account on this PC, written to `target/report_local.json`:
    /// `cargo test report_local -- --ignored`
    #[test]
    #[ignore]
    fn report_local() {
        let env = crate::steam::detect().expect("game not found");
        let account = env.accounts.first().expect("no account");
        let schema = crate::store::bundled();
        let saved = super::SavedFiles::read(&account.cfg_dir, &env.cfg_dir);
        let report = super::build(&schema, &saved);
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/report_local.json");
        std::fs::write(&out, serde_json::to_string_pretty(&report).unwrap()).unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
    }
}
