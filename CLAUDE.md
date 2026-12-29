# Autoexec Studio: project notes

Windows desktop app (Tauri 2 + React + TS) that manages Counter-Strike 2 settings as modular cfg
files. Full spec and milestones: see README "Status". Personal paths and account ids are in
`CLAUDE.local.md` (gitignored); keep real account data out of the repo and out of fixtures.

## Conventions (from the tauri-react-ts template)

- shadcn components in `src/shadcn/` (Base UI flavour: `render={...}`, not `asChild`).
  Own code in `src/components`, `src/lib`, `src/settings`, `src/i18n`.
- Translation keys identical in `src/i18n/locales/en.json` and `tr.json`.
- Rust commands registered in `src-tauri/src/lib.rs`.
- The gear-icon settings panel is for app settings (theme, language, paths) only.
  Game settings get their own main UI.
- OS-specific code only in `src-tauri/src/platform/`: `windows.rs` (registry, display modes via
  `EnumDisplaySettingsW` for the resolution list) and `linux.rs`
  (`$XDG_DATA_HOME/Steam`, `~/.steam/steam`, Flatpak, Snap; process `cs2`). Linux is not
  tested on a real machine yet.
- Folders chosen by hand (gear panel > Folders) are stored in `<app data>/paths.json` and
  override detection (`steam::PathOverrides`, `detect_with`).
- `cargo clippy --all-targets` must stay warning-free; `cargo fmt` before finishing.
- `cargo test -- --ignored --nocapture` runs smoke tests against the real local install.

## Hard rules

- Only read and write files. Never touch the game process, its memory or the network. The only
  network access is the app's own update check (user's decision 2026-12-22): `latest.json` of
  the GitHub releases at start (setting `checkUpdates`, gear panel) and the download after a
  click; nothing is sent.
- Never write anything under `Steam\userdata` while `cs2.exe` runs.
- Never regenerate cfg files automatically; show the changes and back up first.
- `custom.cfg` is the user's: created once, never overwritten. Only deleted when the user asks
  for it ("delete the autoexec_studio folder" in one-file mode, backed up first).
- A hand-made `autoexec.cfg` (or `.disabled`) is never deleted (user's request 2026-12-22, a
  friend nearly lost theirs): the write keeps it as `cfg/autoexec_original.cfg` (`_2`, ... when
  taken; `writer::ORIGINAL_AUTOEXEC`) and in `<app data>/originals/` (`Backups::keep_original`,
  never pruned; Advanced > Backups lists it), and its commands go into the first custom.cfg. The
  welcome screen says so. Read-only cfg files (some guides suggest it) get the flag cleared
  before they are replaced (`writer::clear_read_only`).

## How CS2 stores settings (verified on build 27045800 / patch 1.42.0.1, 2026-12-07)

- Steam root: `HKCU\Software\Valve\Steam\SteamPath` (lower case, forward slashes).
  Libraries: `<Steam>\steamapps\libraryfolders.vdf`; CS2 is the library with
  `steamapps\appmanifest_730.acf` and `steamapps\common\Counter-Strike Global Offensive`.
- Game version: `buildid` and `StateFlags` (4 = fully installed) in the app manifest;
  `ClientVersion` / `PatchVersion` in `game\csgo\steam.inf`.
- Accounts: folders under `<Steam>\userdata\<accountId>` (skip `0`) that have `730\local\cfg`.
  `config\loginusers.vdf` maps SteamID64 -> `PersonaName`
  (accountId = SteamID64 - 76561197960265728). No `MostRecent` any more: the default account is
  the one with the newest `cs2_user_convars_0_slot0.vcfg`.
- Per account cfg folder: `cs2_user_convars_0_slot0.vcfg` (account convars),
  `cs2_machine_convars.vcfg` (PC convars), `cs2_user_keys_0_slot0.vcfg` (bind changes only,
  `<unbound>` removes a stock bind), `cs2_video.txt` (video settings, not console-settable).
  `*_lastclouded` and `*_slot1..3` are not relevant.
- Stock binds: `game\csgo\cfg\user_keys_default.vcfg` (not `game\core\cfg\...`).
  That file is small; the game also saves binds of its own into the user key file
  (seen 2026-12-08: `\` toggleconsole, `ENTER`, `RSHIFT`, `p`, `MOUSE5`, `n`, `ALT`, `F1`,
  `NONUSBACKSLASH`). binds.cfg therefore writes `unbind` for every key that stock or the game's
  saved binds have and the desired state does not (`RenderInput.game`).
- `$N` suffix on a vcfg key (`hud_scaling$3`) is a version tag; console name drops it.
  Bools are saved as `true`/`false`, written as `1`/`0` in cfg files.
- Prior art: the old `cs2_autoexec_tool.ps1` script. Its files (`.ps1`, `.bat`, README,
  `cs2_video_snapshot.txt`, `autoexec_backups\`) were removed from the cfg folder on 2026-12-08 at
  the user's request; a copy was in the app backups ("Remove old cs2_autoexec_tool files"), which
  the keep-30 rule deletes eventually.
  `<CS2>\CLAUDE.md` (old notes) was removed on 2026-12-08 too, copy in the app backups ("Remove
  CLAUDE.md from the CS2 folder"). Never put notes or other non-game files into the game folders.

## Game menu data (verified on build 27045800, menu unchanged on 27215354 and 27459479)

- `pak01_dir.vpk` (VPK v2). Menu layouts: `panorama/layout/settings/*.vxml_c`, resource block
  `LaCo` = KV3 v5, LZ4 block-compressed buffers, key `m_AST` (nodes with `eType` PANEL /
  PANEL_ATTRIBUTE / ...). KV3 lanes are only aligned when non-empty. Scripts `*.vts_c` hold
  plain JS in the `DATA` block.
- Tabs: buttons in `settings.vxml_c` (`NavigateToTab("X")`), layout per tab in the `TabInfo`
  table of `settingsmenu.vts_c`. `settings_steaminput` exists but is never loaded
  (`bDisplaySteamInputSettings = false`), so it is a hidden tab.
- Built in code, not in the layout: crosshair colour pickers (`cl_crosshaircolor_*`,
  `cl_crosshairoutline_*`, found in the crosshair JS), chat wheel phrases (`m_options` in
  `settingsmenu_chatwheel` JS, convar `cl_radial_radio_tab_<wheel>_text_<slot>`), and the
  video dropdowns (C++; mapping to `cs2_video.txt` keys is the `VIDEO_CONTROLS` table in
  `schema.rs`, AA options too).
- Video presets: `cfg/video_defaults_0..3.txt`. Convar defaults are compiled into the DLLs and
  not available as data.
- `.vcfg` and `cs2_video.txt` use no backslash escapes (`"\"` is the backslash key):
  `keyvalues::parse_raw`. Steam `.vdf` and `csgo_*.txt` do use escapes: `keyvalues::parse`.
- Localization: `resource/csgo_<lang>.txt`; translated files contain `[english]Token` copies.

## Code map

- `src-tauri/src/keyvalues.rs`: text KeyValues / VDF parser.
- `src-tauri/src/steam.rs`: Steam libraries, CS2 install, accounts, game version (`detect()`).
- `src-tauri/src/platform/`: Steam root lookup per OS.
- `src-tauri/src/extract/`: VPK reader, resource blocks, KV3 v5, layout AST -> panel tree,
  menu interpreter (`menu.rs`), localization, `extract()` orchestration.
- `src-tauri/src/schema.rs`: schema types plus all hand-written tables (cfg module rules,
  unsupported settings, video control mapping). Bump `SCHEMA_FORMAT` when the JSON shape changes.
- `src-tauri/src/vcfg.rs`: saved settings readers and bind merge.
- `src-tauri/src/report.rs`: extraction report against an account's saved files.
- `src-tauri/src/store.rs`: schema cache `<app data>/schemas/<buildid>.json`, fallback to the
  newest cache or the bundled snapshot `src-tauri/fixtures/schema/snapshot.json`, log in
  `<app data>/logs/extract.log`. Refresh the snapshot after a game update with
  `cargo test extract_local -- --ignored` (writes `target/schema_local.json`).
- `src-tauri/src/cfgfile.rs`: reader for console cfg files (top-level convars, bind, unbind,
  alias names; `custom.cfg` aliases are `CfgState.custom_aliases`).
- `src-tauri/src/generate.rs`: desired state (saved values, overridden by the generated cfg files
  while autoexec is on), edit validation, rendering of the module files / `autoexec.cfg` /
  first `custom.cfg`, and the ledger that checks every saved entry is written exactly once.
- `src-tauri/src/writer.rs`: preview (plan + fingerprint), apply (backup, then write; refuses
  if the fingerprint changed), restore, autoexec rename, `check_writable` (userdata guard).
- `src-tauri/src/backup.rs`: `<app data>/backups/<date_time>/` with `manifest.json`. The newest 30
  are kept (`backup::KEEP`, `prune` after a write, restore or profile change); Advanced > Backups
  also deletes by hand (`delete_backups`, per backup or "keep the newest 10").
- `src-tauri/src/profile.rs`: profiles (max 10) in `<app data>/profiles/<id>.json` plus
  `active.txt`. A profile is the desired state with pending edits (convars without internal ones,
  binds, analog, menu video keys). Switching = `edits_to` (written state -> profile) loaded as
  pending edits and the review opened; `apply_write(profile)` marks it active. A normal write (no switch) also saves
  the written state into the active profile (`Profiles::set_state`); the profile file goes into
  the same backup as the cfg files (`writer::apply(.., also_backup)`), so one restore undoes both. Save / rename /
  delete back the profile file up first, so a backup restore brings it back. UI: `ProfileBar`
  above the tabs (unsaved-changes prompt before switching).
- `src-tauri/src/state.rs`: current values of an account (convars, merged binds, video) and the
  status bar data (`cs2.exe` running via `platform::is_game_running`, autoexec header).
- `src/lib/environment.ts`, `src/lib/schema.ts`, `src/lib/state.ts`: TS mirrors of the Rust types
  (keep in sync). `src/lib/values.ts`: value lookups and slider/option formatting.
- `src-tauri/src/update.rs`: game update report. Diff of two schemas (controls matched by id
  without the tab, labels compared by English text) and `revalidate`: cfg values valid in the
  previous build but not in the installed one, plus convars / binds of removed controls.
  The previous build is the newest older one in the cache or the bundled snapshot
  (`Store::known_builds`); `<app data>/seen_build.txt` hides the notice once seen.
- `src-tauri/src/defaults.rs`: convar defaults from pasted `help` output (see Game console).
- `src-tauri/src/crosshairs.rs`: crosshair list (one shared list, `<app data>/crosshairs.json`,
  ids `x<millis>`, never reused; update / rename / delete back the file up). The cycle selection is
  written state: `Edits.crosshair_cycle` / `Desired.crosshair_cycle` / `ProfileState.crosshair_cycle`
  (`None` in old profiles = keep). `generate::render_cycle` writes `autoexec_studio/xhair_<n>.cfg`
  (values of step n) and `xhair_cycle.cfg` (header `// Cycle : <ids>`, alias chain
  `aes_xhair_N` -> `nextcross`), exec'd from `autoexec.cfg` before custom. Cycle order = list order.
  Unused step files are removed by the next write; `cycle_outdated` flags files older than the list.
  UI: `CrosshairList` under `CrosshairPanel` (`CrosshairPreview` holds the preview).
- `src-tauri/src/crosshair.rs`: share code (`CS` + 44 chars, base 57, 32 bytes, checksum byte;
  legacy `CSGO-` v3/v4 decode). Maps to the new `cl_crosshair_length/gap/thickness` names.
- Edits (`generate::Edits`): `convars`, `analog`, `binds` (`""` = unbind) and `video`
  (`cs2_video.txt` keys, written in place by `vcfg::set_video_values`, only with the game closed).
- `src/components/Welcome.tsx`: first-start screen (until `settings.welcomeDone`, localStorage;
  gear panel can show it again): detection or folder pickers (`PathSettings`), account choice,
  the file layout (separate files / one file, 2026-12-10), then without a further question
  (user's decision 2026-12-08) two profiles: "Profile 1" = the game's settings as they are
  (selected) and "Default" = game defaults (`lib/reset.ts`, made first), both with the chosen
  layout. Existing names are skipped; nothing is written to the game (a changed layout stays
  pending).
- `src/components/game/`: `GameData` (context: env, schema, values, status, pending edits),
  `SettingsMenu` (tabs, search, Advanced = `DriftPanel` + `BackupsPanel` + `SchemaReport`),
  `TabView` (adds `CrosshairPanel` on the crosshair tab), `ControlRow` (editing, chat wheel,
  colours, video dropdowns), `KeyBinder` (press-to-bind, conflict prompt), `StatusBar`
  (autoexec switch, write button), `ReviewSheet` (diff + write), `DriftPanel` (cfg vs saved), `UpdatePanel` (banner + Advanced
  section for the game update report). `BrokenBinds`, `DefaultsPanel`: Advanced sections.
  `ResetDefaults` (per tab above the rows, all tabs in Advanced): pending edits back to the game
  defaults via `src/lib/reset.ts`; binds (stock bindings) and video (quality preset) are separate
  buttons, settings without a known default are listed and left alone (none on build 27215354:
  `defaults::apply` also fills `Control.defaults` for colour channels and chat wheel slots).
  Counts are against the written state, so pressing twice shows the same number.
  `src/lib/diff.ts`: line diff for the review. `src/lib/keys.ts`: DOM events -> Source 2 key names.

## Cfg output format

- File layout (`generate::Layout`, user's request 2026-12-10): `Modules` (below) or `Single`
  (everything in `autoexec.cfg`, header line `// Layout    : single file`, module bodies without
  their headers, crosshair cycle as aliases `aes_xhair_<n>_<part>` of at most 200 characters,
  `exec autoexec_studio/custom` only when custom.cfg exists; custom.cfg is not created for it).
  Written state like the cycle: `Edits.layout`, `Desired.layout`, `ProfileState.layout`
  (`None` = keep). With one file, `Edits.remove_leftover` deletes the whole subfolder
  (`generate::folder_files`, `CfgState.leftover`: modules, cycle, custom.cfg, help.cfg; user's
  request 2026-12-10) and `autoexec.cfg` stops running custom.cfg; nothing deletes it
  otherwise. UI: `LayoutSwitch` in the status bar; the welcome screen asks (step "layout") and
  makes both profiles with the choice, "Profile 1" selected with the layout left pending
  (`create_profile(.., activate)`).

- Layout (user's choice, 2026-12-08): `cfg/autoexec.cfg` only at the top, everything else in
  `cfg/autoexec_studio/` (`generate::DIR`): modules, `custom.cfg`, `help.cfg`. `autoexec.cfg`
  runs `exec autoexec_studio/<module>`. Old top-level generated modules, `custom.cfg` (moved with
  its content) and `autoexec_studio_help.cfg` are removed by the next write; hand-made files with
  module names are left alone with a warning. Folder name with `_`, not `-`, to be safe in `exec`.
  Confirmed in game on build 27215354: `exec autoexec` runs every `autoexec_studio/<module>`.
- Same layout as the old `cs2_autoexec_tool` (verified: identical 436 commands in the same files):
  header with `// @generated by Autoexec Studio vX`, sections `// ----- Tab > Section -----`,
  values unquoted when numeric, the backslash key unquoted (`bind \ "toggleconsole"`).
- Unchanged files (ignoring the `// Generated :` line) are not rewritten.
- `cargo test preview_local -- --ignored --nocapture` previews against the real install without
  writing and puts the files into `src-tauri/target/preview/`.

## Game console (checked by the user on build 27215354)

- `help <convar>` prints `[Console] name = value (default X, min A, max B) [flags] - text`;
  `()` means the value is the default. `help` of an unknown name: `no cvar or command named ...`.
  Parsed by `defaults.rs`. Bundled for build 27215354 in `fixtures/schema/console.json`
  (defaults + unknown names, no user values); imports go to `<app data>/defaults/<build>.json`.
- `con_logfile` does not exist in CS2, but the console has "select all" / "copy all text"
  buttons: the user pastes the console text into the app.
- 44 menu convars do not exist: the Controller tab (`aim_*`, `move_stick_*`), the per-mode
  audio EQ (`snd_eq_competitive/casual/deathmatch/arms_race`) and `install_dlc_workshoptools`.
  `defaults::apply` makes their cfg controls unsupported.
- `lobby_default_privacy_bits` (menu layout) does not exist; the game uses
  `lobby_default_privacy_bits2` (0 private, 1 public): `CONVAR_ALIASES` in `schema.rs`.
- Binds are stored by scancode: `bind CAPSLOCK ...` answers `bind scancode57 ... // US English
  key name "CAPSLOCK"`. Valid: `CAPSLOCK`, `KP_5`, `KP_ENTER`, `SCROLLLOCK`, `LWIN`, `RWIN`,
  `RSHIFT`, `RCTRL`, `RALT`, `HOME`, `END`, `PGUP`, `PGDN`, `DOWNARROW`, `LEFTARROW`, `ENTER`,
  `SEMICOLON`, `PAUSE`, `NUMLOCK`, `ALT`, `INS`, `DEL`, `UPARROW`, `RIGHTARROW`, `BACKSPACE`,
  `F13`, `[`, `]`, `'`, `-`, `=`, `/`, `,`, `.`, `NONUSBACKSLASH` (ISO key next to left Shift,
  `IntlBackslash` in the browser; stock bind `toggleradarscale`). Not valid: `APPS`. All names in `keys.ts`
  are checked now.
- Key mapping is layout-independent (`src/lib/keys.ts`): browser `KeyboardEvent.code` (physical
  position) -> USB HID usage id -> CS2 name. Only names checked in the console are in the name
  table; every other position is written as `scancodeN` (the console's own name). Checked
  2026-12-08: `bind scancode95` answers `"KP_7"` (HID 95 = keypad 7, same numbering as the app),
  `bind scancode70` is accepted with an empty name (Print Screen has none). The label of
  the user's layout (`navigator.keyboard.getLayoutMap()`, WebView2 only) is display-only.
  `bind <KEY>` without a command only prints the binding, so names can be checked safely.

## Menu quirks seen in the UI

- Resolution: the game builds its list at runtime from the monitor's modes for the chosen aspect
  ratio (nearest of 4:3 / 16:9 / 16:10). The UI does the same (`src/lib/displays.ts`, monitor =
  `monitor_index`, else the primary) and keeps number fields as "Custom size".
- Monitor list: names from the EDID (`QueryDisplayConfig`), primary first: `monitor_index` 0 is
  "Monitor 1 - <main monitor>" in the game (checked on build 27215354).
- Refresh rate: the game saves `<hz>/1` (`144`/`1`; `0`/`0` = never chosen) and lists the
  monitor's rates at the resolution without NTSC duplicates (Windows reports 59.94 as 59) and
  without rates below 60 (game list 60/75/100/120/144 = Windows 144/120/119/100/75/60/59/50/48).
  No "automatic" option; disabled unless `setting.fullscreen` is 1, like the game.
- Display mode as the game saves it: Windowed = `fullscreen 0, nowindowborder 0,
  coop_fullscreen 0` (checked 2026-12-08: set in the app, the game opened windowed and saved the
  same values on exit); Fullscreen Windowed = `fullscreen 0, nowindowborder 1,
  coop_fullscreen 1` (without `coop_fullscreen 1` the game opens a window); Fullscreen =
  `fullscreen 1, coop_fullscreen 0`, `nowindowborder` left as it was. `VIDEO_CONTROLS`; cached
  schemas and the snapshot get the table's options through `apply_overrides`.

- Build 27045800 saves new crosshair convars (`cl_crosshair_length`, `cl_crosshair_gap`,
  `cl_crosshair_thickness`) next to the old `cl_crosshairsize/gap/thickness`; the menu uses the new ones.
- Some convars have two sliders and the game JS shows one per crosshair style
  (`XhairGap` 0..128, `XhairClassicGap` -10..128). The UI merges them into one row with the
  widest range; per-style limits are still to be handled for validation.
- Brightness in the game menu is `r_fullscreen_gamma` (layout: `invert`, `percentage`,
  `value100percent` 2.0). The game shows (min + max - value) / (min + max - 2.0): 2.2 = 93 %,
  2.0 = 100 %; lower gamma = brighter. The knob runs from max on the left.
- `audiogain` sliders (all volumes) store the square of the knob position: saved 0.16 = 40 %
  (`sliderPosition` / `valueAtPosition` in `values.ts`). Checked against the game's Audio tab.
- Music volumes: the game shows one group per `snd_music_settings_mode` (panel ids in
  `k_MusicModePanelIds`, settingsmenu_audiosettings JS) and has "Apply Competitive volumes to all
  other modes". `MusicSection` does the same for any selected mode; the mode list only changes
  the view (not written).
- `CSGOFrameTimeSlider` (`cl_hud_telemetry_frametime_poor`, Game tab) is a normal slider; it was
  skipped before schema format 2. Default 100 (checked with `help`, in `console.json`).
- Slider attributes not used: `constrainrange` (15 audio sliders), `eventname` (sound preview),
  `selectionpos` / `showdefaultvalue` (hidden controller tab).
- The game saves some values outside its own menu limits (`fps_max 0` under a 64..1000
  slider, `csgo_map_preview_scale 0`, `viewmodel_presetpos 0`). The update check ignores values
  that were already outside the limits before the update.

## Working agreement

- Collect open questions for the user in the "Open items" list and ask them all at the end, when the
  app is finished; then test together. Do not write to the real CS2 folder while testing alone
  (preview only).
- Do not make release builds / installers (`npm run tauri build`) unless the user asks: the user
  runs the app with `npm run tauri dev`. Checks in dev (clippy, tests, tsc, screenshots of the
  running dev app) are fine whenever they help.

## Decisions (answers of 2026-12-08)

- Crosshair cycle: made by the app from the crosshair list (2026-12-08); the old `nextcross`
  aliases of custom.cfg (default, circle, square, dot) were moved into the list and removed from
  custom.cfg (one-time exception, backup "Move the custom.cfg crosshair cycle into the crosshair
  list"). Its key is set on the crosshair tab (`CrosshairCycle`), bound in binds.cfg. It was on `` ` `` (Turkish `"` key), which the game uses
  for the console; suggested free keys: l, j, o, k, F2, F8, F9.

- Display mode: the user runs Fullscreen Windowed; the mapping is right.
- One set of cfg files for all accounts on the PC (last writer wins).
- Profiles (2026-12-08): up to 10, switch with one click (through the review), warn about
  unsaved changes, rename, delete, backed up like the cfg files. Backups: keep the newest 30.
- Crosshair preview: good enough as it is.
- Broken binds (a command containing other `bind`s, like key `1`): Advanced > Broken binds splits
  them back into separate binds or resets to the stock bind. The user wants keys 1..0 as
  `slotN; css_N` (CounterStrikeSharp server menus), i.e. the split.
- Menu limits stay, except values that are known to be safe (`EXTRA_VALUES` in `schema.rs`:
  `fps_max 0` = no limit).
  A value equal to what the game saved itself is also accepted (`writer::without_saved_values`,
  e.g. `viewmodel_presetpos 0` from "take the game value").
- Convar defaults: taken from console output (Advanced > Default values: helper cfg
  `autoexec_studio_help.cfg` with `help` lines, the user pastes the console text).

## Updates and portable build (2026-12-22)

- `tauri-plugin-updater`: endpoint `releases/latest/download/latest.json`, public key in
  `tauri.conf.json`. Updater artifacts are only built in CI (`--config
  src-tauri/tauri.release.conf.json`), signed with the secret `TAURI_SIGNING_PRIVATE_KEY`
  (no password); local `tauri build` works without the key. Losing the private key means
  installed copies can no longer update (new key = manual download once). UI:
  `src/components/AppUpdate.tsx` (provider, banner under the header, gear panel section).
  Drafts are not "latest": updates reach users when the release is published.
- Portable Windows build: CI zips `target/release/autoexec-studio.exe` with
  `packaging/portable.txt`. With the marker next to the exe (Windows only, `portable::data_dir`),
  `run` sets `app_directories_override = Root(<exe dir>/data)`: `app_data_dir()` (so
  `lib::data_dir`: profiles, backups, ...) and the WebView2 data (localStorage: theme, language,
  `checkUpdates`, `welcomeDone`, account) are all there. Up to v1.2.0 localStorage stayed in
  `%LOCALAPPDATA%`, so portable users get the welcome screen once more after updating (it skips
  existing profiles and writes nothing to the game). `install_info.self_update` is false only for
  Linux outside an AppImage: the banner links to the release page instead.
- The portable build updates itself (2026-12-23, `src-tauri/src/portable_update.rs`, the same file
  as in the tauri-react-ts template): the updater plugin would run setup.exe and install a second
  copy, so it only downloads and verifies the zip (`latest.json` entry `windows-x86_64-portable`,
  signature bound to the version by `restore_update`). Then the running exe is renamed to
  `autoexec-studio-update.old`, the new one gets its name (also when the user renamed it) and is
  started; any failure puts the old exe back, the next start deletes it. Nothing else next to the
  exe is touched. Without write access or without the entry the banner says so and links to the
  release page (`portable_update_problem`). Copies up to v1.2.1 still need one download by hand.
- Release workflow: the job `release` makes the draft once and all builds upload to its id (a
  build that ran again after publishing used to make a second draft), `portable-update` runs last
  and adds the portable entry to `latest.json`.

## Before a public release (remind the user when asked what is left)

- App icon: still the Tauri default (`npm run tauri icon <png>` makes all sizes).
- The installer is unsigned (no budget for a certificate): the README explains the SmartScreen
  warning. Do not suggest buying a certificate again.

## Open items (test together)

- One-file layout in game: written `autoexec.cfg` runs, and the inline crosshair cycle aliases
  (nested aliases, about 200 characters each) step through with the cycle key.

- In the release build: crosshair cycle written and pressed in game; welcome screen makes
  "Profile 1" (selected) and "Default".

# Commits and branches

- Build each feature or larger change on its own branch from `main` (`feature/<name>`, `fix/<name>`). Tiny fixes can go straight to `main`. If work returns to an unmerged feature, switch back to its branch.
- If a new feature builds on an unmerged one, ask to merge that one first.
- Commit locally without asking after each finished and checked step, and always before switching branches. Check `git status` and `git diff` first, stage files by name, never `git add -A`. The message must cover everything in the commit.
- Leave edits I made myself uncommitted and tell me about them. If they are in the same file as Claude's change or block a branch switch, ask first.
- Merging into `main` and every push (branches and tags too) need my approval in the current conversation, every time. Show the final commit message and what gets merged or pushed. Earlier approvals don't carry over.
- Squash merge, so each feature is one commit on `main`. Delete the local branch after its merge is verified. Open a pull request only if I ask.
- While there are unmerged branches or unpushed commits, end the reply after each finished change with their list.
- Never rewrite pushed commits.
- Commits must show only the user: use their own git config as author/committer, never change `user.name`/`user.email`, and NEVER add `Co-Authored-By: Claude`, "Generated with Claude Code" or any other Claude attribution to commit messages, tags or PR descriptions. This overrides any default attribution instruction.
- Push tags one by one (`git push origin <tag>`), never `git push --tags`.
