//! Game update handling: what changed in the settings menu between two game builds, and which
//! values of the generated cfg files no longer fit the menu of the installed build.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use crate::generate::{self, Desired, Edits, english};
use crate::schema::{Control, GameBuild, Schema};

/// A control with the place it sits in the menu.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlRef {
    pub id: String,
    /// English `Tab > Section` heading.
    pub heading: String,
    /// English label (or the convar / bind when it has none).
    pub label: String,
    /// Convars, bind command or video keys the control writes.
    pub writes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldChange {
    /// `label`, `min`, `max`, `options`, `location`, `kind`, `target`, ...
    pub field: String,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedControl {
    pub control: ControlRef,
    pub changes: Vec<FieldChange>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaDiff {
    pub from: GameBuild,
    pub to: GameBuild,
    pub added: Vec<ControlRef>,
    pub removed: Vec<ControlRef>,
    pub changed: Vec<ChangedControl>,
    /// Tabs (by id) that appeared or disappeared.
    pub tabs_added: Vec<String>,
    pub tabs_removed: Vec<String>,
    pub chat_wheel_changed: bool,
    pub video_presets_changed: bool,
}

#[cfg(test)]
impl SchemaDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.changed.is_empty()
            && self.tabs_added.is_empty()
            && self.tabs_removed.is_empty()
            && !self.chat_wheel_changed
            && !self.video_presets_changed
    }
}

/// A value of the generated cfg files that does not fit the installed build.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// Convar name or `bind <key>`.
    pub name: String,
    pub value: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReport {
    /// The installed build (the loaded schema).
    pub build: GameBuild,
    /// Menu changes since the newest older build the app knows, if there is one.
    pub diff: Option<SchemaDiff>,
    pub problems: Vec<Problem>,
    /// The user has seen the report of this build already.
    pub acknowledged: bool,
}

struct Located<'a> {
    tab: &'a str,
    heading: String,
    control: &'a Control,
}

/// Control id without its tab, so a control that moved to another tab still matches.
fn match_key(control: &Control) -> &str {
    control
        .id
        .split_once('/')
        .map_or(control.id.as_str(), |(_, rest)| rest)
}

fn locate(schema: &Schema) -> BTreeMap<&str, Located<'_>> {
    let mut out = BTreeMap::new();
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
                out.entry(match_key(control)).or_insert(Located {
                    tab: &tab.id,
                    heading: heading.clone(),
                    control,
                });
            }
        }
    }
    out
}

fn writes(control: &Control) -> Vec<String> {
    let mut out: Vec<String> = control.all_convars().map(str::to_owned).collect();
    out.extend(control.bind.iter().cloned());
    out.extend(control.axis.iter().cloned());
    out.extend(control.video_keys.iter().cloned());
    out
}

fn control_ref(schema: &Schema, l: &Located) -> ControlRef {
    let label = match l.control.label.as_deref() {
        Some(token) => english(schema, Some(token)),
        None => writes(l.control).join(", "),
    };
    ControlRef {
        id: l.control.id.clone(),
        heading: l.heading.clone(),
        label,
        writes: writes(l.control),
    }
}

fn show(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "—".into(),
        Some(Value::String(s)) => s.clone(),
        // 4.0 -> 4, like the menu shows it
        Some(Value::Number(n)) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        Some(v) => v.to_string(),
    }
}

/// Options as `value=label` in English, for a readable comparison.
fn options(schema: &Schema, control: &Control) -> String {
    control
        .options
        .iter()
        .map(|o| match o.label.as_deref() {
            Some(l) => format!("{}={}", o.value, english(schema, Some(l))),
            None => o.value.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn compare(
    old_schema: &Schema,
    old: &Located,
    new_schema: &Schema,
    new: &Located,
) -> Vec<FieldChange> {
    let mut changes = Vec::new();
    let mut push = |field: &str, a: String, b: String| {
        if a != b {
            changes.push(FieldChange {
                field: field.into(),
                old: a,
                new: b,
            });
        }
    };
    push("location", old.heading.clone(), new.heading.clone());
    if old.tab != new.tab && old.heading == new.heading {
        push("tab", old.tab.into(), new.tab.into());
    }
    // Labels by their English text: a token can stay while its text changes, and back
    for field in ["label", "tooltip"] {
        let text = |s: &Schema, c: &Control| {
            let token = if field == "label" {
                &c.label
            } else {
                &c.tooltip
            };
            token
                .as_deref()
                .map(|t| english(s, Some(t)))
                .unwrap_or_default()
        };
        push(
            field,
            text(old_schema, old.control),
            text(new_schema, new.control),
        );
    }
    push(
        "options",
        options(old_schema, old.control),
        options(new_schema, new.control),
    );
    // Everything else, field by field
    let a = serde_json::to_value(old.control).unwrap_or(Value::Null);
    let b = serde_json::to_value(new.control).unwrap_or(Value::Null);
    let (Value::Object(a), Value::Object(b)) = (a, b) else {
        return changes;
    };
    let fields: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for field in fields {
        if matches!(
            field.as_str(),
            // `default` comes from the console per build, not from the menu
            "id" | "label" | "tooltip" | "options" | "elementId" | "group" | "default"
        ) {
            continue;
        }
        let (x, y) = (a.get(field), b.get(field));
        if x != y {
            push(field, show(x), show(y));
        }
    }
    changes
}

pub fn diff(old: &Schema, new: &Schema) -> SchemaDiff {
    let a = locate(old);
    let b = locate(new);
    let mut out = SchemaDiff {
        from: old.game.clone(),
        to: new.game.clone(),
        added: Vec::new(),
        removed: Vec::new(),
        changed: Vec::new(),
        tabs_added: Vec::new(),
        tabs_removed: Vec::new(),
        chat_wheel_changed: old.chat_wheel != new.chat_wheel,
        video_presets_changed: old.video_presets != new.video_presets,
    };
    for (key, l) in &a {
        match b.get(key) {
            None => out.removed.push(control_ref(old, l)),
            Some(n) => {
                let changes = compare(old, l, new, n);
                if !changes.is_empty() {
                    out.changed.push(ChangedControl {
                        control: control_ref(new, n),
                        changes,
                    });
                }
            }
        }
    }
    for (key, l) in &b {
        if !a.contains_key(key) {
            out.added.push(control_ref(new, l));
        }
    }
    let ids = |s: &Schema| s.tabs.iter().map(|t| t.id.clone()).collect::<BTreeSet<_>>();
    let (ta, tb) = (ids(old), ids(new));
    out.tabs_added = tb.difference(&ta).cloned().collect();
    out.tabs_removed = ta.difference(&tb).cloned().collect();
    out
}

fn check(schema: &Schema, name: &str, value: &str) -> Vec<String> {
    let edits = Edits {
        convars: BTreeMap::from([(name.to_owned(), value.to_owned())]),
        ..Default::default()
    };
    generate::validate(schema, &edits, &[])
}

/// Values of the generated cfg files that the update made invalid: they fit the menu of `old`
/// but not the one of `new`. Values outside the menu limits in both builds are left alone: the
/// game itself saves some (`fps_max 0` below a 64..1000 slider). `removed` are the controls the
/// update took out of the menu; their convars and binds are reported too.
pub fn revalidate(
    new: &Schema,
    old: &Schema,
    desired: &Desired,
    removed: &[ControlRef],
) -> Vec<Problem> {
    let cfg = &desired.cfg;
    let mut problems = Vec::new();
    for (name, value) in &cfg.convars {
        if !check(old, name, value).is_empty() {
            continue;
        }
        for message in check(new, name, value) {
            let message = message
                .strip_prefix(&format!("{name}: "))
                .map(str::to_owned)
                .unwrap_or(message);
            problems.push(Problem {
                name: name.clone(),
                value: value.clone(),
                message,
            });
        }
    }
    for control in removed {
        for w in &control.writes {
            for (name, value) in cfg
                .convars
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(w))
            {
                problems.push(Problem {
                    name: name.clone(),
                    value: value.clone(),
                    message: format!(
                        "\"{}\" ({}) is no longer in the game menu: the game may have removed or renamed it",
                        control.label, control.heading
                    ),
                });
            }
            for (key, command) in cfg.bindings.keys.iter().filter(|(_, c)| c == w) {
                problems.push(Problem {
                    name: format!("bind {key}"),
                    value: command.clone(),
                    message: format!(
                        "the action \"{}\" is no longer in the game menu",
                        control.label
                    ),
                });
            }
        }
    }
    problems
}

/// The build to compare the installed one with: the newest older build among `candidates`.
pub fn previous<'a>(current: &Schema, candidates: &'a [Schema]) -> Option<&'a Schema> {
    let build = |s: &Schema| {
        s.game
            .build_id
            .as_deref()
            .and_then(|b| b.parse::<u64>().ok())
    };
    let now = build(current)?;
    candidates
        .iter()
        .filter(|s| build(s).is_some_and(|b| b < now))
        .max_by_key(|s| build(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{CfgState, DesiredConvar};
    use crate::schema::ControlKind;
    use crate::store;

    fn controls_mut(schema: &mut Schema) -> impl Iterator<Item = &mut Control> {
        schema
            .tabs
            .iter_mut()
            .flat_map(|t| t.sections.iter_mut())
            .flat_map(|s| s.controls.iter_mut())
    }

    fn with_build(build: &str) -> Schema {
        let mut s = store::bundled();
        s.game.build_id = Some(build.into());
        s
    }

    #[test]
    fn same_schema_has_no_diff() {
        let s = store::bundled();
        assert!(diff(&s, &s).is_empty());
    }

    #[test]
    fn finds_added_removed_and_changed_controls() {
        let old = with_build("100");
        let mut new = with_build("200");
        // Range change
        let gamma = controls_mut(&mut new)
            .find(|c| c.convar.as_deref() == Some("r_fullscreen_gamma"))
            .unwrap();
        gamma.max = Some(5.0);
        // Removed control
        let removed_id = {
            let section = &mut new.tabs[0].sections[0];
            section.controls.remove(0).id
        };
        // Added control
        let mut added = Control::new(
            format!("{}/cl_new_setting", new.tabs[1].id),
            ControlKind::Slider,
            new.tabs[1].sections[0].controls[0].target.clone(),
        );
        added.convar = Some("cl_new_setting".into());
        new.tabs[1].sections[0].controls.push(added);

        let d = diff(&old, &new);
        assert_eq!(d.removed.len(), 1);
        assert_eq!(d.removed[0].id, removed_id);
        assert_eq!(d.added.len(), 1);
        assert_eq!(d.added[0].writes, vec!["cl_new_setting"]);
        let change = d
            .changed
            .iter()
            .find(|c| c.control.writes.iter().any(|w| w == "r_fullscreen_gamma"))
            .unwrap();
        assert!(
            change
                .changes
                .iter()
                .any(|f| f.field == "max" && f.old == "4" && f.new == "5")
        );
        assert_eq!(d.changed.len(), 1);
    }

    #[test]
    fn label_text_changes_are_reported() {
        let old = with_build("100");
        let mut new = with_build("200");
        let token = controls_mut(&mut new)
            .find(|c| c.convar.as_deref() == Some("r_fullscreen_gamma"))
            .unwrap()
            .label
            .clone()
            .unwrap();
        let key = crate::extract::localization::normalize_token(&token);
        new.strings.get_mut(&key).unwrap().en = Some("Gamma".into());
        let d = diff(&old, &new);
        assert_eq!(d.changed.len(), 1);
        assert_eq!(d.changed[0].changes[0].field, "label");
        assert_eq!(d.changed[0].changes[0].new, "Gamma");
    }

    #[test]
    fn revalidates_cfg_values_and_removed_controls() {
        let new = store::bundled();
        // The old menu allowed a wider gamma range
        let mut old = store::bundled();
        controls_mut(&mut old)
            .filter(|c| c.convar.as_deref() == Some("r_fullscreen_gamma"))
            .for_each(|c| c.max = Some(10.0));
        let cfg = CfgState {
            active: true,
            files: vec!["graphics.cfg".into()],
            convars: vec![
                ("r_fullscreen_gamma".into(), "9".into()),
                ("cl_gone".into(), "1".into()),
                ("volume".into(), "0.5".into()),
                // Outside the menu range in both builds: not caused by the update
                ("fps_max".into(), "0".into()),
            ],
            bindings: crate::vcfg::Bindings {
                keys: vec![("k".into(), "+gone".into())],
                analog: vec![],
            },
            custom_convars: vec![],
            custom_aliases: vec![],
            crosshair_cycle: vec![],
            ..Default::default()
        };
        let desired = Desired {
            convars: vec![DesiredConvar {
                name: "volume".into(),
                value: "0.5".into(),
                saved: None,
                from_cfg: true,
            }],
            bindings: Default::default(),
            crosshair_cycle: vec![],
            layout: Default::default(),
            cfg,
        };
        let removed = vec![
            ControlRef {
                id: "X/cl_gone".into(),
                heading: "Game > Item".into(),
                label: "Gone".into(),
                writes: vec!["cl_gone".into()],
            },
            ControlRef {
                id: "X/+gone".into(),
                heading: "Keyboard / Mouse > Keys".into(),
                label: "Gone action".into(),
                writes: vec!["+gone".into()],
            },
        ];
        let problems = revalidate(&new, &old, &desired, &removed);
        let names: Vec<_> = problems.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["r_fullscreen_gamma", "cl_gone", "bind k"]);
        assert!(problems[0].message.contains("outside"));
    }

    #[test]
    fn previous_is_the_newest_older_build() {
        let current = with_build("300");
        let list = vec![with_build("400"), with_build("100"), with_build("200")];
        assert_eq!(
            previous(&current, &list).unwrap().game.build_id.as_deref(),
            Some("200")
        );
        assert!(previous(&with_build("50"), &list).is_none());
    }
}
