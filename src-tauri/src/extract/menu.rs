//! Interprets the settings layouts (panel trees) as tabs, sections and controls.
//!
//! Rules, from the structure of `panorama/layout/settings/*.vxml`:
//! - A `Label` with class `SettingsSectionTitleLabel` starts a new section.
//! - Controls are the `CSGOSettings*` panels. A dropdown's label is its `text` attribute or the
//!   `half-width` `Label` next to it; the tooltip comes from the nearest `TooltipPanel`.
//! - Parts the game builds in JavaScript are read from the tab's scripts: the crosshair colour
//!   pickers and the chat wheel phrase list.

use std::collections::HashMap;

use regex::Regex;

use super::layout::Panel;
use crate::schema::{
    self, ChatWheel, ChatWheelGroup, ChatWheelPhrase, Control, ControlKind, EnumOption, Module,
    Section, Tab, Target,
};

/// Panel types that are controls.
const SLIDER: &str = "CSGOSettingsSlider";
/// Slider of the frame time telemetry threshold (same attributes as a slider).
const FRAME_TIME_SLIDER: &str = "CSGOFrameTimeSlider";
const DROPDOWN: &str = "CSGOSettingsEnumDropDown";
const ANALOG_DROPDOWN: &str = "CCSGOSettingsEnumDropDownBind";
const KEY_BINDER: &str = "CSGOSettingsKeyBinder";

/// Panel types that look like settings but are containers or visuals; their children are
/// still searched for controls.
const KNOWN_NON_CONTROLS: &[&str] = &[
    "CSGOVideoSettings",
    "CSGOAudioSettings",
    "CSGOAudioMeter",
    "CSGOCrosshairPreview",
    "CSGOSettingsEnum",
    "CrosshairPreviewControls",
    "MapGraphicsSettingsPanel",
    "MapPreviewMagnifier",
];

/// JavaScript of the tab, used for the parts the layout does not describe.
#[derive(Default)]
pub struct Scripts {
    pub sources: Vec<String>,
}

impl Scripts {
    fn all(&self) -> impl Iterator<Item = &str> {
        self.sources.iter().map(String::as_str)
    }
}

pub struct TabInput<'a> {
    pub id: String,
    pub label: String,
    pub source: String,
    pub root: &'a Panel,
    pub scripts: Scripts,
}

struct Walker<'a> {
    tab_id: &'a str,
    sections: Vec<Section>,
    ids: HashMap<String, usize>,
    warnings: &'a mut Vec<String>,
    scripts: &'a Scripts,
    chat_wheel: &'a mut Option<ChatWheel>,
}

#[derive(Clone, Default)]
struct Context<'p> {
    tooltip: Option<&'p str>,
    label: Option<&'p str>,
    background_id: Option<&'p str>,
    /// Sub-panel with several controls inside a section (music volumes per game mode).
    group: Option<&'p str>,
}

fn is_control(kind: &str) -> bool {
    matches!(kind, SLIDER | DROPDOWN | ANALOG_DROPDOWN | KEY_BINDER)
}

fn count_controls(panel: &Panel) -> usize {
    panel
        .children
        .iter()
        .map(|c| usize::from(is_control(&c.kind)) + count_controls(c))
        .sum()
}

pub fn interpret_tab(
    input: TabInput,
    warnings: &mut Vec<String>,
    chat_wheel: &mut Option<ChatWheel>,
) -> Tab {
    let mut walker = Walker {
        tab_id: &input.id,
        sections: Vec::new(),
        ids: HashMap::new(),
        warnings,
        scripts: &input.scripts,
        chat_wheel,
    };
    walker.walk(input.root, Context::default());
    let mut sections = walker.sections;
    sections.retain(|s| !s.controls.is_empty());
    Tab {
        id: input.id,
        label: input.label,
        source: input.source,
        hidden: false,
        sections,
    }
}

impl<'a> Walker<'a> {
    fn walk<'p>(&mut self, panel: &'p Panel, parent: Context<'p>) {
        let mut ctx = parent;
        if panel.has_class("SettingsBackground") {
            ctx.background_id = panel.attr("id").filter(|id| !id.is_empty());
            ctx.group = None;
        } else if ctx.background_id.is_some()
            && !is_control(&panel.kind)
            && count_controls(panel) > 1
            && let Some(id) = panel.attr("id").filter(|id| !id.is_empty())
        {
            ctx.group = Some(id);
        }
        if panel.kind == "TooltipPanel" {
            ctx.tooltip = panel.attr("tooltip").or(ctx.tooltip);
        }
        // A container with a "half-width" label names the dropdown inside it; without one,
        // a plain label right before a dropdown does
        let half_width = panel
            .children
            .iter()
            .find(|c| c.kind == "Label" && c.has_class("half-width"))
            .and_then(|l| l.attr("text"));
        let before_dropdown = panel.children.windows(2).find_map(|w| {
            (w[0].kind == "Label"
                && !w[0].has_class("SettingsSectionTitleLabel")
                && matches!(w[1].kind.as_str(), DROPDOWN | ANALOG_DROPDOWN))
            .then(|| w[0].attr("text"))
            .flatten()
        });
        if let Some(label) = half_width.or(before_dropdown) {
            ctx.label = Some(label);
        }

        if panel.kind == "Label" && panel.has_class("SettingsSectionTitleLabel") {
            if let Some(text) = panel.attr("text").filter(|t| !t.is_empty()) {
                let id = ctx
                    .background_id
                    .filter(|id| !self.sections.iter().any(|s| s.id == *id))
                    .map(str::to_owned)
                    .unwrap_or_else(|| text.trim_start_matches('#').to_owned());
                self.sections.push(Section {
                    id,
                    label: Some(text.to_owned()),
                    controls: Vec::new(),
                });
            }
            return;
        }

        match panel.kind.as_str() {
            SLIDER | FRAME_TIME_SLIDER => return self.slider(panel, &ctx),
            DROPDOWN => return self.dropdown(panel, &ctx),
            ANALOG_DROPDOWN => return self.analog_dropdown(panel, &ctx),
            KEY_BINDER => return self.key_binder(panel, &ctx),
            _ => {}
        }
        if let Some(id) = panel.attr("id") {
            if id.ends_with("ColorPicker") && id.starts_with("Xhair") {
                self.color_picker(panel, id, &ctx);
                return;
            }
            if id == "SettingsChatWheel" {
                // Key binders for the wheels are inside; the phrase editor is added after them
                for child in &panel.children {
                    self.walk(child, ctx.clone());
                }
                self.chat_wheel_control(panel);
                return;
            }
        }
        if (panel.kind.starts_with("CSGO") || panel.kind.starts_with("CCSGO"))
            && !KNOWN_NON_CONTROLS.contains(&panel.kind.as_str())
        {
            self.warnings.push(format!(
                "{}: unknown panel type {} (id {:?}) was skipped",
                self.tab_id,
                panel.kind,
                panel.attr("id")
            ));
        }
        for child in &panel.children {
            self.walk(child, ctx.clone());
        }
    }

    fn push(&mut self, mut control: Control) {
        let count = self.ids.entry(control.id.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            control.id = format!("{}#{}", control.id, count);
        }
        if self.sections.is_empty() {
            self.sections.push(Section {
                id: "general".into(),
                label: None,
                controls: Vec::new(),
            });
        }
        self.sections.last_mut().unwrap().controls.push(control);
    }

    fn base(
        &self,
        panel: &Panel,
        kind: ControlKind,
        key: &str,
        target: Target,
        ctx: &Context,
    ) -> Control {
        let mut c = Control::new(format!("{}/{}", self.tab_id, key), kind, target);
        c.element_id = panel
            .attr("id")
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        c.label = panel
            .attr("text")
            .filter(|s| !s.is_empty())
            .or(ctx.label)
            .map(str::to_owned);
        c.tooltip = ctx.tooltip.map(str::to_owned);
        c.group = ctx.group.map(str::to_owned);
        c.disabled = panel.attr("disabled") == Some("true");
        c
    }

    fn convar_target(convar: &str) -> Target {
        match schema::unsupported_reason(convar) {
            Some(reason) => Target::Unsupported {
                reason: reason.to_owned(),
            },
            None => Target::Cfg {
                module: schema::module_for_convar(convar),
            },
        }
    }

    fn slider(&mut self, panel: &Panel, ctx: &Context) {
        let Some(convar) = panel.attr("convar").filter(|c| !c.is_empty()) else {
            self.warnings.push(format!(
                "{}: slider {:?} has no convar",
                self.tab_id,
                panel.attr("id")
            ));
            return;
        };
        let mut c = self.base(
            panel,
            ControlKind::Slider,
            convar,
            Self::convar_target(convar),
            ctx,
        );
        c.convar = Some(convar.to_owned());
        c.min = num(panel.attr("min"));
        c.max = num(panel.attr("max"));
        c.step = num(panel.attr("step"));
        c.display_precision = panel.attr("displayprecision").and_then(|v| v.parse().ok());
        c.percentage = panel.attr("percentage") == Some("true");
        c.audio_gain = panel.attr("audiogain") == Some("true");
        c.invert = panel.attr("invert") == Some("true");
        c.value_100_percent = num(panel.attr("value100percent"));
        c.toggle_convar = panel.attr("toggleconvar").map(str::to_owned);
        if c.min.is_none() || c.max.is_none() {
            self.warnings
                .push(format!("{}: slider {convar} has no min/max", self.tab_id));
        }
        self.push(c);
    }

    fn options(panel: &Panel) -> Vec<EnumOption> {
        panel
            .children
            .iter()
            .filter(|o| o.kind == "Label")
            .filter_map(|o| {
                Some(EnumOption {
                    value: o.attr("value")?.to_owned(),
                    label: o.attr("text").filter(|t| !t.is_empty()).map(str::to_owned),
                    video_values: Vec::new(),
                })
            })
            .collect()
    }

    fn dropdown(&mut self, panel: &Panel, ctx: &Context) {
        let options = Self::options(panel);
        let element_id = panel.attr("id").unwrap_or_default();
        let convar = panel.attr("convar").filter(|c| !c.is_empty()).or_else(|| {
            schema::VIDEO_CONVAR_CONTROLS
                .iter()
                .find(|(id, _)| *id == element_id)
                .map(|(_, cv)| *cv)
        });

        if let Some(convar) = convar {
            let mut c = self.base(
                panel,
                ControlKind::Dropdown,
                convar,
                Self::convar_target(convar),
                ctx,
            );
            c.convar = Some(convar.to_owned());
            c.dynamic_options = options.is_empty() || options.iter().any(|o| o.label.is_none());
            c.options = options;
            self.push(c);
            return;
        }

        if let Some(video) = schema::video_control(element_id) {
            let target = match video.unsupported {
                Some(reason) => Target::Unsupported {
                    reason: reason.to_owned(),
                },
                None => Target::Video,
            };
            let mut c = self.base(panel, ControlKind::Dropdown, element_id, target, ctx);
            c.video_keys = video.keys.iter().map(|k| k.to_string()).collect();
            c.dynamic_options = video.dynamic;
            c.options = if video.code_options.is_empty() {
                options
                    .into_iter()
                    .map(|mut o| {
                        if let Some(key) = video.keys.first() {
                            o.video_values = vec![(key.to_string(), o.value.clone())];
                        }
                        o
                    })
                    .collect()
            } else {
                video
                    .code_options
                    .iter()
                    .enumerate()
                    .map(|(i, (label, values))| EnumOption {
                        value: i.to_string(),
                        label: Some(label.to_string()),
                        video_values: values
                            .iter()
                            .map(|(k, v)| (k.to_string(), v.to_string()))
                            .collect(),
                    })
                    .collect()
            };
            if video.dynamic {
                c.options.retain(|o| o.label.is_some());
            }
            self.push(c);
            return;
        }

        // Driven by game code without a convar; nothing to write
        let key = if element_id.is_empty() {
            "dropdown"
        } else {
            element_id
        };
        let mut c = self.base(
            panel,
            ControlKind::Dropdown,
            key,
            Target::Unsupported {
                reason: "Set by game code without a console variable.".into(),
            },
            ctx,
        );
        c.dynamic_options = options.iter().any(|o| o.label.is_none());
        c.options = options;
        self.push(c);
    }

    fn analog_dropdown(&mut self, panel: &Panel, ctx: &Context) {
        let Some(axis) = panel.attr("bindkey").filter(|a| !a.is_empty()) else {
            self.warnings.push(format!(
                "{}: analog bind dropdown without bindkey",
                self.tab_id
            ));
            return;
        };
        let mut c = self.base(
            panel,
            ControlKind::AnalogBindDropdown,
            &format!("analog:{axis}"),
            Target::Cfg {
                module: Module::Binds,
            },
            ctx,
        );
        c.axis = Some(axis.to_owned());
        c.options = Self::options(panel);
        self.push(c);
    }

    fn key_binder(&mut self, panel: &Panel, ctx: &Context) {
        let Some(bind) = panel.attr("bind").filter(|b| !b.is_empty()) else {
            self.warnings.push(format!(
                "{}: key binder {:?} has no bind",
                self.tab_id,
                panel.attr("id")
            ));
            return;
        };
        let mut c = self.base(
            panel,
            ControlKind::KeyBinder,
            &format!("bind:{bind}"),
            Target::Cfg {
                module: Module::Binds,
            },
            ctx,
        );
        c.bind = Some(bind.to_owned());
        self.push(c);
    }

    /// Colour pickers are built in JS: find the `<prefix>_r/_g/_b/_a` convars it reads.
    fn color_picker(&mut self, panel: &Panel, id: &str, ctx: &Context) {
        let re = Regex::new(r#"GetSettingString\(\s*['"]([a-z0-9_]+)_r['"]\s*\)"#).unwrap();
        let mut prefixes: Vec<String> = self
            .scripts
            .all()
            .flat_map(|js| re.captures_iter(js).map(|c| c[1].to_owned()))
            .collect();
        prefixes.dedup();
        prefixes.sort();
        prefixes.dedup();
        let want_outline = id.to_ascii_lowercase().contains("outline");
        let Some(prefix) = prefixes
            .iter()
            .find(|p| p.contains("outline") == want_outline)
        else {
            self.warnings.push(format!(
                "{}: colour picker {id}: no matching convars found in the scripts",
                self.tab_id
            ));
            return;
        };
        let convars: Vec<String> = ["r", "g", "b", "a"]
            .iter()
            .map(|ch| format!("{prefix}_{ch}"))
            .collect();
        let mut c = self.base(
            panel,
            ControlKind::Color,
            prefix,
            Self::convar_target(prefix),
            ctx,
        );
        // The label is the panel's own "Title" label
        c.label = panel
            .children
            .iter()
            .find(|l| l.kind == "Label")
            .and_then(|l| l.attr("text"))
            .map(str::to_owned);
        c.convars = convars;
        c.min = Some(0.0);
        c.max = Some(255.0);
        c.display_precision = Some(0);
        self.push(c);
    }

    fn chat_wheel_control(&mut self, panel: &Panel) {
        match parse_chat_wheel(panel, self.scripts) {
            Ok(wheel) => {
                let convars: Vec<String> = (0..wheel.wheels)
                    .flat_map(|w| {
                        let pattern = wheel.convar_pattern.clone();
                        (1..=wheel.slots).map(move |s| {
                            pattern
                                .replace("{wheel}", &w.to_string())
                                .replace("{slot}", &s.to_string())
                        })
                    })
                    .collect();
                let module = schema::module_for_convar(&convars[0]);
                let mut c = Control::new(
                    format!("{}/chatwheel", self.tab_id),
                    ControlKind::ChatWheel,
                    Target::Cfg { module },
                );
                c.label = panel
                    .find(&|p| {
                        p.has_class("SettingsSectionTitleLabel")
                            && p.attr("text").is_some_and(|t| t.contains("phrases"))
                    })
                    .and_then(|p| p.attr("text"))
                    .map(str::to_owned);
                c.convars = convars;
                self.push(c);
                *self.chat_wheel = Some(wheel);
            }
            Err(e) => self
                .warnings
                .push(format!("{}: chat wheel: {e}", self.tab_id)),
        }
    }
}

fn num(v: Option<&str>) -> Option<f64> {
    v.and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|f| f.is_finite())
}

/// Chat wheel: wheels from the layout tabs, slots from the segment buttons, phrases and the
/// convar name from `settingsmenu_chatwheel` JS.
fn parse_chat_wheel(panel: &Panel, scripts: &Scripts) -> Result<ChatWheel, String> {
    fn count(panel: &Panel, pred: &dyn Fn(&Panel) -> bool) -> u32 {
        panel
            .children
            .iter()
            .map(|c| u32::from(pred(c)) + count(c, pred))
            .sum()
    }
    let wheels = count(panel, &|p| {
        p.attr("onactivate")
            .is_some_and(|a| a.contains("ActivateChatwheel("))
    });
    let slots = count(panel, &|p| {
        p.attr("id")
            .is_some_and(|id| id.starts_with("radio-segment-"))
    });
    if wheels == 0 || slots == 0 {
        return Err("wheel tabs or segments not found in the layout".into());
    }

    let convar_re = Regex::new(
        r#"GetSettingString\(\s*'([a-z_]+)'\s*\+\s*\w+\s*\+\s*'([a-z_]+)'\s*\+\s*\(\s*i\s*\+\s*1\s*\)\s*\)"#,
    )
    .unwrap();
    let entry_re = Regex::new(
        r#"\{\s*text:\s*"([^"]+)"\s*,\s*(?:title:\s*1|radio:\s*"([^"]+)"\s*,\s*icon:\s*"([^"]*)")\s*\}"#,
    )
    .unwrap();

    let js = scripts
        .all()
        .find(|js| convar_re.is_match(js))
        .ok_or("chat wheel script with the convar name not found")?;
    let caps = convar_re.captures(js).unwrap();
    let convar_pattern = format!("{}{{wheel}}{}{{slot}}", &caps[1], &caps[2]);

    let mut groups: Vec<ChatWheelGroup> = Vec::new();
    for c in entry_re.captures_iter(js) {
        match (c.get(2), c.get(3)) {
            (Some(radio), Some(icon)) => {
                let phrase = ChatWheelPhrase {
                    token: c[1].to_owned(),
                    radio: radio.as_str().to_owned(),
                    icon: icon.as_str().to_owned(),
                };
                match groups.last_mut() {
                    Some(g) => g.phrases.push(phrase),
                    None => groups.push(ChatWheelGroup {
                        label: String::new(),
                        phrases: vec![phrase],
                    }),
                }
            }
            _ => groups.push(ChatWheelGroup {
                label: c[1].to_owned(),
                phrases: Vec::new(),
            }),
        }
    }
    if groups.iter().all(|g| g.phrases.is_empty()) {
        return Err("no phrases found in the script".into());
    }
    Ok(ChatWheel {
        wheels,
        slots,
        convar_pattern,
        groups,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(kind: &str, attrs: &[(&str, &str)], children: Vec<Panel>) -> Panel {
        Panel {
            kind: kind.into(),
            attrs: attrs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            children,
        }
    }

    fn label(attrs: &[(&str, &str)]) -> Panel {
        p("Label", attrs, vec![])
    }

    fn sample_tab() -> Panel {
        p(
            "Panel",
            &[],
            vec![p(
                "Panel",
                &[
                    ("id", "SettingsKeyboardMouse"),
                    ("class", "SettingsBackground"),
                ],
                vec![
                    label(&[
                        ("class", "SettingsSectionTitleLabel"),
                        ("text", "#section_mouse"),
                    ]),
                    p(
                        "TooltipPanel",
                        &[("tooltip", "#tip_duck")],
                        vec![
                            label(&[("text", "#duck_mode"), ("class", "half-width")]),
                            p(
                                DROPDOWN,
                                &[("convar", "option_duck_method")],
                                vec![
                                    label(&[("text", "#hold"), ("value", "0")]),
                                    label(&[("text", "#toggle"), ("value", "1")]),
                                ],
                            ),
                        ],
                    ),
                    p(
                        SLIDER,
                        &[
                            ("text", "#sens"),
                            ("min", "0.1"),
                            ("max", "8.0"),
                            ("displayprecision", "2"),
                            ("convar", "sensitivity"),
                        ],
                        vec![],
                    ),
                    p(
                        KEY_BINDER,
                        &[("text", "#fire"), ("bind", "+attack")],
                        vec![],
                    ),
                    p(
                        ANALOG_DROPDOWN,
                        &[("bindkey", "mouse_y")],
                        vec![label(&[("value", "pitch")]), label(&[("value", "!pitch")])],
                    ),
                    p(DROPDOWN, &[("id", "VoiceEnable")], vec![]),
                    p("CSGOSettingsSomethingNew", &[], vec![]),
                    label(&[
                        ("class", "SettingsSectionTitleLabel"),
                        ("text", "#section_empty"),
                    ]),
                ],
            )],
        )
    }

    #[test]
    fn interprets_controls_and_sections() {
        let root = sample_tab();
        let mut warnings = Vec::new();
        let mut wheel = None;
        let tab = interpret_tab(
            TabInput {
                id: "KeybdMouseSettings".into(),
                label: "#settings_keyboard_mouse".into(),
                source: "settings_kbmouse".into(),
                root: &root,
                scripts: Scripts::default(),
            },
            &mut warnings,
            &mut wheel,
        );
        // The empty second section is dropped
        assert_eq!(tab.sections.len(), 1);
        let s = &tab.sections[0];
        assert_eq!(s.id, "SettingsKeyboardMouse");
        assert_eq!(s.controls.len(), 5);

        let duck = &s.controls[0];
        assert_eq!(duck.kind, ControlKind::Dropdown);
        assert_eq!(duck.label.as_deref(), Some("#duck_mode"));
        assert_eq!(duck.tooltip.as_deref(), Some("#tip_duck"));
        assert_eq!(duck.options.len(), 2);
        assert_eq!(
            duck.target,
            Target::Cfg {
                module: Module::Input
            }
        );

        let sens = &s.controls[1];
        assert_eq!(
            (sens.min, sens.max, sens.display_precision),
            (Some(0.1), Some(8.0), Some(2))
        );
        assert_eq!(sens.tooltip, None);

        assert_eq!(s.controls[2].bind.as_deref(), Some("+attack"));
        assert_eq!(s.controls[2].id, "KeybdMouseSettings/bind:+attack");
        assert_eq!(s.controls[3].axis.as_deref(), Some("mouse_y"));
        assert!(matches!(s.controls[4].target, Target::Unsupported { .. }));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("CSGOSettingsSomethingNew"));
    }

    #[test]
    fn maps_video_dropdowns() {
        let root = p(
            "Panel",
            &[],
            vec![
                label(&[("class", "SettingsSectionTitleLabel"), ("text", "#video")]),
                p(
                    DROPDOWN,
                    &[("id", "AAMode")],
                    vec![label(&[("value", "0")]), label(&[("value", "1")])],
                ),
                p(
                    DROPDOWN,
                    &[("id", "FilteringMode")],
                    vec![label(&[("text", "#bilinear"), ("value", "0")])],
                ),
                p(
                    DROPDOWN,
                    &[("id", "PlayerContrast")],
                    vec![label(&[("text", "#on"), ("value", "1")])],
                ),
            ],
        );
        let mut warnings = Vec::new();
        let tab = interpret_tab(
            TabInput {
                id: "VideoSettings".into(),
                label: "#settings_video".into(),
                source: "settings_video".into(),
                root: &root,
                scripts: Scripts::default(),
            },
            &mut warnings,
            &mut None,
        );
        let c = &tab.sections[0].controls;
        assert_eq!(c[0].target, Target::Video);
        assert_eq!(c[0].options.len(), 5); // None, CMAA2, 2x, 4x, 8x MSAA from the code table
        assert_eq!(
            c[0].options[1].video_values[1],
            ("setting.r_csgo_cmaa_enable".into(), "1".into())
        );
        assert_eq!(
            c[1].options[0].video_values,
            vec![("setting.r_texturefilteringquality".into(), "0".into())]
        );
        assert_eq!(c[2].convar.as_deref(), Some("r_player_visibility_mode"));
        assert!(warnings.is_empty());
    }

    #[test]
    fn reads_chat_wheel_and_colors_from_scripts() {
        let js = r##"
            let m_options = [
                { text: "#Chatwheel_section_prepare", title: 1 },
                { text: "#Chatwheel_requestspend", radio: "CW.SpendRound", icon: "icons/ui/a.svg" },
                { text: "#Chatwheel_section_move", title: 1 },
                { text: "#Chatwheel_gogogo", radio: "CW.GoGoGo", icon: "icons/ui/b.svg" },
            ];
            let strText = GameInterfaceAPI.GetSettingString('cl_radial_radio_tab_' + m_chatwheelName + '_text_' + (i + 1));
            GameInterfaceAPI.GetSettingString('cl_crosshaircolor_r');
            GameInterfaceAPI.GetSettingString('cl_crosshairoutline_r');
        "##;
        let segments: Vec<Panel> = (0..8)
            .map(|i| p("Button", &[("id", &format!("radio-segment-{i}"))], vec![]))
            .collect();
        let tabs: Vec<Panel> = (0..3)
            .map(|i| {
                p(
                    "RadioButton",
                    &[(
                        "onactivate",
                        &format!("SettingsMenuChatwheel.ActivateChatwheel({i})"),
                    )],
                    vec![],
                )
            })
            .collect();
        let root = p(
            "Panel",
            &[],
            vec![
                label(&[("class", "SettingsSectionTitleLabel"), ("text", "#xhair")]),
                p(
                    "Panel",
                    &[("id", "XhairOutlineColorPicker")],
                    vec![label(&[("id", "Title"), ("text", "#outline_color")])],
                ),
                p(
                    "Panel",
                    &[("id", "SettingsChatWheel")],
                    vec![
                        p(KEY_BINDER, &[("bind", "+radialradio")], vec![]),
                        p("Panel", &[], tabs),
                        p("Panel", &[], segments),
                    ],
                ),
            ],
        );
        let mut warnings = Vec::new();
        let mut wheel = None;
        let tab = interpret_tab(
            TabInput {
                id: "T".into(),
                label: "#t".into(),
                source: "t".into(),
                root: &root,
                scripts: Scripts {
                    sources: vec![js.into()],
                },
            },
            &mut warnings,
            &mut wheel,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let c = &tab.sections[0].controls;
        assert_eq!(c[0].kind, ControlKind::Color);
        assert_eq!(c[0].convars[0], "cl_crosshairoutline_r");
        assert_eq!(c[0].label.as_deref(), Some("#outline_color"));
        assert_eq!(c[1].bind.as_deref(), Some("+radialradio"));
        assert_eq!(c[2].kind, ControlKind::ChatWheel);
        assert_eq!(c[2].convars.len(), 24);
        assert_eq!(c[2].convars[23], "cl_radial_radio_tab_2_text_8");
        let wheel = wheel.unwrap();
        assert_eq!((wheel.wheels, wheel.slots), (3, 8));
        assert_eq!(wheel.groups.len(), 2);
        assert_eq!(wheel.groups[1].phrases[0].radio, "CW.GoGoGo");
    }
}
