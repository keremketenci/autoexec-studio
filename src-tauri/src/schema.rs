//! The settings schema: the in-game Settings menu as data (tabs > sections > controls), built
//! by `crate::extract` from the game files. Serialized as JSON for the UI and for the
//! per-build cache.
//!
//! Hand-written knowledge lives only in this file, in small tables that are checked against
//! the extracted data (the extraction report lists anything they do not cover):
//! - [`module_for_convar`]: which cfg module a convar is written to
//! - [`unsupported_reason`]: menu settings that cannot go into a cfg file
//! - [`VIDEO_CONTROLS`]: video controls that CS2 handles in C++ (no convar in the layout)

use std::collections::BTreeMap;

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Version of the JSON format below. Bump when the shape changes.
pub const SCHEMA_FORMAT: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Schema {
    pub format: u32,
    pub game: GameBuild,
    /// RFC 3339 time of extraction.
    pub extracted_at: String,
    pub tabs: Vec<Tab>,
    pub chat_wheel: Option<ChatWheel>,
    /// Video presets from `cfg/video_defaults_N.txt` (Low, Medium, High, Very High).
    pub video_presets: Vec<VideoPreset>,
    /// Localization: token (lower case, without `#`) -> text per language.
    pub strings: BTreeMap<String, LocalizedText>,
    /// Problems found while interpreting the menu (unknown control types, ...).
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameBuild {
    pub build_id: Option<String>,
    pub client_version: Option<String>,
    pub patch_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LocalizedText {
    pub en: Option<String>,
    pub tr: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    /// Tab id used by the game menu, for example `KeybdMouseSettings`.
    pub id: String,
    /// Localization token of the tab title, for example `#settings_keyboard_mouse`.
    pub label: String,
    /// Layout file the tab was read from, for example `settings_kbmouse`.
    pub source: String,
    /// Exists in the game files but the menu does not show it in this build.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    /// Panel id in the layout when present, else derived from the title token.
    pub id: String,
    pub label: Option<String>,
    pub controls: Vec<Control>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum ControlKind {
    Slider,
    Dropdown,
    KeyBinder,
    /// Dropdown that changes an analog binding (Reverse mouse: `MOUSE_Y pitch` / `!pitch`).
    AnalogBindDropdown,
    /// Colour picker for a group of `_r` `_g` `_b` `_a` convars (crosshair tab).
    Color,
    /// Chat wheel phrase editor.
    ChatWheel,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Module {
    Binds,
    Input,
    Crosshair,
    Viewmodel,
    Hud,
    Game,
    Chatwheel,
    Audio,
    Graphics,
    Misc,
}

/// Where a control's value is stored and written.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Target {
    /// Written as console commands into a cfg module.
    Cfg { module: Module },
    /// Edited directly in `cs2_video.txt` (listed in `graphics.cfg` as comments only).
    Video,
    /// Shown read-only; `reason` explains why it cannot go into a cfg file.
    Unsupported { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EnumOption {
    pub value: String,
    pub label: Option<String>,
    /// For video controls whose option sets several `cs2_video.txt` keys at once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub video_values: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    /// Unique within the schema: `<tab>/<convar|bind|panel id>`, with `#2` etc. for repeats.
    pub id: String,
    pub kind: ControlKind,
    /// Panel id in the layout, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    /// Id of a sub-panel that groups controls inside a section and is switched by another
    /// control (for example `SettingsMusicModeCasual`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// Console variable, for sliders and dropdowns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convar: Option<String>,
    /// Several convars edited together (colour picker channels, chat wheel slots).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub convars: Vec<String>,
    /// Command bound by a key binder, for example `+attack`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<String>,
    /// Analog axis for [`ControlKind::AnalogBindDropdown`], for example `mouse_y`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<String>,
    /// `cs2_video.txt` keys for video controls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub video_keys: Vec<String>,
    /// Convar that switches the feature on and off (grenade crosshair sliders).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_convar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Decimals shown by the game slider (game default when absent: 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_precision: Option<u32>,
    /// Slider shows its value as a percentage.
    #[serde(default, skip_serializing_if = "is_false")]
    pub percentage: bool,
    /// Volume slider with an audio gain curve.
    #[serde(default, skip_serializing_if = "is_false")]
    pub audio_gain: bool,
    /// Slider direction is reversed in the game menu.
    #[serde(default, skip_serializing_if = "is_false")]
    pub invert: bool,
    /// Value the game shows as 100 % on a percentage slider (`value100percent`; brightness: 2.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_100_percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<EnumOption>,
    /// Options are filled in at runtime by the game (monitors, resolutions, devices).
    #[serde(default, skip_serializing_if = "is_false")]
    pub dynamic_options: bool,
    /// Disabled in the layout (shown but not changeable in game).
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    pub target: Target,
    /// Default value, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Defaults of `convars` (colour channels, chat wheel slots), lower-case name -> value.
    /// Set from the console info when a schema is loaded, like `default`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub defaults: BTreeMap<String, String>,
    /// Values the game accepts outside the slider range (`fps_max 0` = no limit). Hand-written
    /// (`EXTRA_VALUES`), added when a schema is loaded, so cached schemas get them too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_values: Vec<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Control {
    pub fn new(id: String, kind: ControlKind, target: Target) -> Self {
        Self {
            id,
            kind,
            element_id: None,
            group: None,
            label: None,
            tooltip: None,
            convar: None,
            convars: Vec::new(),
            bind: None,
            axis: None,
            video_keys: Vec::new(),
            toggle_convar: None,
            min: None,
            max: None,
            step: None,
            display_precision: None,
            percentage: false,
            audio_gain: false,
            invert: false,
            value_100_percent: None,
            options: Vec::new(),
            dynamic_options: false,
            disabled: false,
            target,
            default: None,
            defaults: BTreeMap::new(),
            extra_values: Vec::new(),
        }
    }

    /// Every convar this control reads or writes.
    pub fn all_convars(&self) -> impl Iterator<Item = &str> {
        self.convar
            .iter()
            .chain(self.convars.iter())
            .chain(self.toggle_convar.iter())
            .map(String::as_str)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatWheel {
    /// Number of wheels (3) and slots per wheel (8).
    pub wheels: u32,
    pub slots: u32,
    /// Convar name pattern with `{wheel}` (0-based) and `{slot}` (1-based) placeholders.
    pub convar_pattern: String,
    /// Phrase groups in menu order.
    pub groups: Vec<ChatWheelGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatWheelGroup {
    pub label: String,
    pub phrases: Vec<ChatWheelPhrase>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatWheelPhrase {
    /// Token stored in the convar, for example `#Chatwheel_enemyspotted`.
    pub token: String,
    pub radio: String,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoPreset {
    pub level: u32,
    pub values: Vec<(String, String)>,
}

// ---------------------------------------------------------------------------------------------
// Cfg module rules (ported from cs2_autoexec_tool.ps1). First match wins, the rest is misc.
// ---------------------------------------------------------------------------------------------

static MODULE_RULES: LazyLock<Vec<(Module, Regex)>> = LazyLock::new(|| {
    [
        (
            Module::Crosshair,
            r"^(crosshair$|cl_crosshair|cl_grenadecrosshair|cl_sniper_|cl_ironsight_|cl_observed_bot_crosshair$|cl_show_observer_crosshair$)",
        ),
        (
            Module::Viewmodel,
            r"^(viewmodel_|cl_prefer_lefthanded$|cl_righthand$|cl_viewmodel)",
        ),
        (Module::Chatwheel, r"^cl_radial_radio_"),
        (
            Module::Audio,
            r"^(snd_|volume$|voice_|dsp_volume$|speaker_config$|sound_|cl_embedded_stream_audio|cl_enable_party_voice$|sv_voiceenable$|closecaption$|cc_)",
        ),
        (
            Module::Input,
            r"^(sensitivity|m_[a-z_]+$|zoom_sensitivity_ratio|option_duck_method$|option_speed_method$|cl_weapon_stealth_reload_toggle$|cl_debounce_zoom$|joy|joystick$|mouse_|input_|cl_joystick_enabled$|panorama_joystick_enabled$|player0_using_joystick$|cl_radialmenu_deadzone_size_joystick$|aim_|move_stick_|cl_inventory_radial_|lockmovecontrollerret$)",
        ),
        (
            Module::Graphics,
            r"^(fps_max|r_|mat_|csgo_map_preview_scale$|engine_)",
        ),
        (
            Module::Hud,
            r"^(cl_hud_|hud_|cl_radar_|cl_teamid_|cl_teammate_colors_show$|safezone|cl_teamcounter_|cl_show_clan_in_death_notice$|cl_weapon_selection_rarity_color$|cl_showloadout$|cl_force_spec_hud_color_to_team$|cl_scoreboard_|mapoverview_|cl_deathcampanel_|cl_draw_only_deathnotices$|cl_showfps$|cl_hide_avatar_images$|cl_allow_animated_avatars$|cl_show_equipped_character_for_player_avatars$|cl_sanitize_player_names$|cl_autohelp$|cl_versus_intro$|eom_|cl_disable_round_end_report$|cl_ping_fade_|cl_auto_cursor_scale$|cl_cursor_scale$|cl_color$)",
        ),
        (
            Module::Game,
            r"^(cl_buy|cl_silencer_mode$|cl_dm_|cl_use_|cl_autowepswitch$|cl_quickinventory_|con_enable$|mm_|lobby_|cl_invites_|ui_setting_advertiseforhire_auto$|ui_steam_overlay_|spec_|cl_obs_|cl_net_buffer_ticks$|cl_predict_|cl_mute_|cl_player_ping_mute$|cl_itemimages_|player_nevershow_communityservermessage$|cl_timeout$|rate$|install_dlc_)",
        ),
    ]
    .into_iter()
    .map(|(m, re)| (m, Regex::new(re).expect("valid module rule")))
    .collect()
});

/// Saved by the game but not a setting: UI state, caches, timestamps, map lists.
/// These go into `misc.cfg` as comments so nothing is dropped silently.
static INTERNAL_RULE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(cachedvalue_|ui_playsettings_|ui_news_|ui_deepstats_|ui_inspect_bkgnd_|ui_mainmenu_bkgnd_|ui_popup_|ui_show_subscription_alert$|ui_nearbylobbies_|ui_vanitysetting_|ui_setting_advertiseforhire_auto_last$|cl_redemption_|cl_promoted_settings_|panorama_console_|panorama_debug|panorama_toggledebugger|cl_inv_volatile_limits$|cl_inventory_saved_|cl_loadout_saved_sort$|player_competitive_maplist_|player_survival_list_|player_teamplayedlast$|player_botdifflast_s$|name$|trusted_launch$|key_bind_version$|cl_radial_radio_version_reset$|cl_new_user_phase$|imgui_|debugoverlay_|sv_unlockedchapters$|sv_skyname$|cl_import_csgo_config$|cl_quickinventory_filename$|skill$|cl_ent_|ent_|cl_latch_report$|cl_interpolate_report$|rr_thenany_score_slop$|snd_steamaudio_source_pathing_debug$|adsp_debug$)|(_dont_show_again$|_recommendation_dont_show)",
    )
    .expect("valid internal rule")
});

pub fn module_for_convar(name: &str) -> Module {
    let name = name.to_ascii_lowercase();
    MODULE_RULES
        .iter()
        .find(|(_, re)| re.is_match(&name))
        .map(|(m, _)| *m)
        .unwrap_or(Module::Misc)
}

/// UI state and caches: listed in `misc.cfg` as comments only.
pub fn is_internal_convar(name: &str) -> bool {
    INTERNAL_RULE.is_match(&name.to_ascii_lowercase())
}

/// Menu settings that cannot be written to a cfg file, with the reason shown in the UI.
pub fn unsupported_reason(convar: &str) -> Option<&'static str> {
    let c = convar.to_ascii_lowercase();
    if c.starts_with("snd_eq_") {
        return Some("Per-mode audio EQ profiles are not saved in the settings files.");
    }
    if c == "sound_device_override" || c == "voice_device_override" {
        return Some("Audio and voice device selection is stored by the system, not in a cfg.");
    }
    if c == "thread_pool_option" {
        return Some("Applied by the game launcher on restart; not stored in the settings files.");
    }
    if c.starts_with("aim_stick_")
        || c.starts_with("aim_flickstick_")
        || c.starts_with("aim_gyro_")
        || c.starts_with("aim_touchpad_")
        || c.starts_with("move_stick_")
    {
        return Some(
            "Steam Input controller settings are stored by Steam, not in the settings files.",
        );
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Video controls handled in C++ (`CSGOVideoSettings`). The layout gives the panel id and the
// options; the mapping to `cs2_video.txt` keys is not in the game data and lives here.
// ---------------------------------------------------------------------------------------------

pub struct VideoControl {
    /// Panel id in `settings_video` (`id` attribute of the dropdown).
    pub element_id: &'static str,
    /// `cs2_video.txt` keys the control writes.
    pub keys: &'static [&'static str],
    /// Options the game builds in code (the layout only has placeholders), as
    /// (label token, key/value pairs). Empty: the layout options are used, value goes to `keys[0]`.
    pub code_options: &'static [(&'static str, &'static [(&'static str, &'static str)])],
    /// Options depend on the PC (monitors, resolutions, refresh rates).
    pub dynamic: bool,
    /// Not stored anywhere (preview helpers, presets); shown read-only with this reason.
    pub unsupported: Option<&'static str>,
}

/// Values allowed outside a slider's menu range. Only values the game itself uses and that are
/// known to be safe: `fps_max 0` turns the frame limit off.
pub static EXTRA_VALUES: &[(&str, &[&str])] = &[("fps_max", &["0"])];

/// Menu convars the game does not have, and the convar it uses instead (checked with `help` in
/// the console on build 27215354).
pub static CONVAR_ALIASES: &[(&str, &str)] =
    &[("lobby_default_privacy_bits", "lobby_default_privacy_bits2")];

/// Hand-written fixes applied to every loaded schema (cached ones too): `CONVAR_ALIASES` and
/// `Control::extra_values` from `EXTRA_VALUES`.
pub fn apply_overrides(schema: &mut Schema) {
    for control in schema
        .tabs
        .iter_mut()
        .flat_map(|t| t.sections.iter_mut())
        .flat_map(|s| s.controls.iter_mut())
    {
        if let Some((_, to)) = control.convar.as_deref().and_then(|c| {
            CONVAR_ALIASES
                .iter()
                .find(|(from, _)| from.eq_ignore_ascii_case(c))
        }) {
            control.convar = Some((*to).to_owned());
        }
        // Cached schemas and the bundled snapshot get the current code-built video options
        if let Some(v) = control.element_id.as_deref().and_then(|id| {
            VIDEO_CONTROLS
                .iter()
                .find(|v| v.element_id == id && !v.code_options.is_empty())
        }) && control.target == Target::Video
            && control.options.len() == v.code_options.len()
        {
            control.video_keys = v.keys.iter().map(|k| (*k).to_owned()).collect();
            for (o, (_, values)) in control.options.iter_mut().zip(v.code_options) {
                o.video_values = values
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect();
            }
        }
        let Some(convar) = control.convar.as_deref() else {
            continue;
        };
        if let Some((_, values)) = EXTRA_VALUES
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(convar))
        {
            control.extra_values = values.iter().map(|v| (*v).to_owned()).collect();
        }
    }
}

pub static VIDEO_CONTROLS: &[VideoControl] = &[
    VideoControl {
        element_id: "DisplayEnum",
        keys: &["setting.monitor_index"],
        code_options: &[],
        dynamic: true,
        unsupported: None,
    },
    VideoControl {
        element_id: "DisplayModeEnum",
        // As the game saves them (build 27215354): Fullscreen Windowed needs coop_fullscreen 1
        // (without it the game opens a window), Fullscreen leaves nowindowborder as it was.
        // Windowed is not checked in game yet.
        keys: &[
            "setting.fullscreen",
            "setting.nowindowborder",
            "setting.coop_fullscreen",
        ],
        code_options: &[
            (
                "#SFUI_Settings_Windowed",
                &[
                    ("setting.fullscreen", "0"),
                    ("setting.nowindowborder", "0"),
                    ("setting.coop_fullscreen", "0"),
                ],
            ),
            (
                "#SFUI_Settings_Fullscreen",
                &[
                    ("setting.fullscreen", "1"),
                    ("setting.coop_fullscreen", "0"),
                ],
            ),
            (
                "#SFUI_Settings_Fullscreen_Windowed",
                &[
                    ("setting.fullscreen", "0"),
                    ("setting.nowindowborder", "1"),
                    ("setting.coop_fullscreen", "1"),
                ],
            ),
        ],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "AspectRatioEnum",
        keys: &["setting.aspectratiomode"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "ResolutionEnum",
        keys: &["setting.defaultres", "setting.defaultresheight"],
        code_options: &[],
        dynamic: true,
        unsupported: None,
    },
    VideoControl {
        element_id: "RefreshEnum",
        keys: &[
            "setting.refreshrate_numerator",
            "setting.refreshrate_denominator",
        ],
        code_options: &[],
        dynamic: true,
        unsupported: None,
    },
    VideoControl {
        element_id: "VSync",
        keys: &["setting.mat_vsync"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "GSync",
        keys: &[],
        code_options: &[],
        dynamic: false,
        unsupported: Some("NVIDIA G-SYNC is a driver setting; the game only shows its state."),
    },
    VideoControl {
        element_id: "Reflex",
        keys: &["setting.r_low_latency"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "Presets",
        keys: &[],
        code_options: &[],
        dynamic: false,
        unsupported: Some("A shortcut that sets the detail options below; not stored itself."),
    },
    VideoControl {
        element_id: "AAMode",
        keys: &["setting.msaa_samples", "setting.r_csgo_cmaa_enable"],
        code_options: &[
            (
                "#SFUI_Settings_None",
                &[
                    ("setting.msaa_samples", "0"),
                    ("setting.r_csgo_cmaa_enable", "0"),
                ],
            ),
            (
                "#SFUI_Settings_CMAA",
                &[
                    ("setting.msaa_samples", "0"),
                    ("setting.r_csgo_cmaa_enable", "1"),
                ],
            ),
            (
                "#SFUI_Settings_2X_MSAA",
                &[
                    ("setting.msaa_samples", "2"),
                    ("setting.r_csgo_cmaa_enable", "0"),
                ],
            ),
            (
                "#SFUI_Settings_4X_MSAA",
                &[
                    ("setting.msaa_samples", "4"),
                    ("setting.r_csgo_cmaa_enable", "0"),
                ],
            ),
            (
                "#SFUI_Settings_8X_MSAA",
                &[
                    ("setting.msaa_samples", "8"),
                    ("setting.r_csgo_cmaa_enable", "0"),
                ],
            ),
        ],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "CSMQualityLevel",
        keys: &["setting.videocfg_shadow_quality"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "DynamicShadows",
        keys: &["setting.videocfg_dynamic_shadows"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "ModelTextureDetail",
        keys: &["setting.videocfg_texture_detail"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "FilteringMode",
        keys: &["setting.r_texturefilteringquality"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "ShaderDetail",
        keys: &["setting.shaderquality"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "ParticleDetail",
        keys: &["setting.videocfg_particle_detail"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "AOProxy",
        keys: &["setting.videocfg_ao_detail"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "ParallaxDetail",
        keys: &["setting.videocfg_parallax_detail"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "HDR",
        keys: &["setting.videocfg_hdr_detail"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "FSR",
        keys: &["setting.videocfg_fsr_detail"],
        code_options: &[],
        dynamic: false,
        unsupported: None,
    },
    VideoControl {
        element_id: "MagMode",
        keys: &[],
        code_options: &[],
        dynamic: false,
        unsupported: Some("Only changes the map preview in the video menu."),
    },
];

/// Video dropdowns that are really convars, identified by panel id.
pub static VIDEO_CONVAR_CONTROLS: &[(&str, &str)] =
    &[("PlayerContrast", "r_player_visibility_mode")];

/// `cs2_video.txt` keys that are written by the game itself (hardware detection, file
/// version) and are never shown in the menu. They are kept as they are.
pub static VIDEO_INTERNAL_KEYS: &[&str] = &[
    "Version",
    "VendorID",
    "DeviceID",
    "Autoconfig",
    "setting.cpu_level",
    "setting.gpu_level",
    "setting.gpu_mem_level",
    "setting.knowndevice",
];

pub fn video_control(element_id: &str) -> Option<&'static VideoControl> {
    VIDEO_CONTROLS.iter().find(|v| v.element_id == element_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_modules() {
        assert_eq!(module_for_convar("cl_crosshairsize"), Module::Crosshair);
        assert_eq!(module_for_convar("sensitivity"), Module::Input);
        assert_eq!(module_for_convar("m_yaw"), Module::Input);
        assert_eq!(module_for_convar("viewmodel_fov"), Module::Viewmodel);
        assert_eq!(
            module_for_convar("cl_radial_radio_tab_0_text_1"),
            Module::Chatwheel
        );
        assert_eq!(module_for_convar("snd_musicvolume"), Module::Audio);
        assert_eq!(module_for_convar("fps_max"), Module::Graphics);
        assert_eq!(module_for_convar("hud_scaling"), Module::Hud);
        assert_eq!(module_for_convar("rate"), Module::Game);
        assert_eq!(module_for_convar("cl_something_new"), Module::Misc);
    }

    #[test]
    fn detects_internal_convars() {
        assert!(is_internal_convar("ui_playsettings_maps_official_casual"));
        assert!(is_internal_convar("cl_foo_dont_show_again"));
        assert!(is_internal_convar("name"));
        assert!(!is_internal_convar("sensitivity"));
        assert!(!is_internal_convar("username")); // anchored
    }

    #[test]
    fn knows_unsupported_settings() {
        assert!(unsupported_reason("snd_eq_competitive").is_some());
        assert!(unsupported_reason("thread_pool_option").is_some());
        assert!(unsupported_reason("aim_stick_rate_yaw").is_some());
        assert!(unsupported_reason("sensitivity").is_none());
    }

    #[test]
    fn video_options_cover_their_keys() {
        for v in VIDEO_CONTROLS {
            for (_, values) in v.code_options {
                // Every option sets only keys of its control (Fullscreen leaves nowindowborder)
                assert!(!values.is_empty(), "{}", v.element_id);
                for (k, _) in *values {
                    assert!(v.keys.contains(k), "{}: {k}", v.element_id);
                }
            }
        }
    }
}
