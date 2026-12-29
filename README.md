# Autoexec Studio

A Windows desktop app that manages Counter-Strike 2 settings as cfg files.

It reads the current CS2 settings of a Steam account, shows them like the in-game Settings menu
(same tabs, sections, controls and limits) and writes them as modular cfg files that
`autoexec.cfg` executes on game start.

Built with Tauri 2 (Rust), React, TypeScript, Vite, Tailwind CSS 4 and shadcn/ui,
based on the `tauri-react-ts` template.

## Features

- **The game menu, in an app:** the same tabs, sections, controls and limits as the in-game
  Settings menu, with your current values. The menu is read from the installed game, so it
  follows game updates.
- **Safe writing:** every change is shown as a diff first, and every write makes a backup
  (the newest 30 are kept; Advanced > Backups restores or deletes them).
- **Key bindings:** bind by pressing the key, mouse button or wheel, with conflict detection.
  Works with any keyboard layout (keys are matched by position, like the game does).
- **Crosshair:** preview, share code import / export, and a crosshair list. Tick crosshairs
  for the cycle and one key steps through them in game.
- **Profiles:** up to 10 named sets of settings, switched with one click (through the review).
- **Video settings:** resolution, refresh rate, display mode and monitor lists like the game
  builds them; written to `cs2_video.txt` only while the game is closed.
- **Reset to defaults:** per tab or everything, key bindings and video presets separately.
- **Changed in game:** Advanced lists settings changed in the game menu that the cfg files would
  overwrite, so you can take the game values over.
- **Game updates:** after an update the app shows what changed in the menu and flags cfg values
  that are no longer valid.
- English and Turkish.

## Install

Download the installer (`.exe` or `.msi`) from the [Releases](../../releases) page and run it.

**Portable:** `..._x64-portable.zip` needs no installation. Unzip it anywhere (a USB stick works
too) and start `Autoexec Studio.exe`; everything the app keeps (profiles, backups, the crosshair
list and its own settings such as theme and language) is stored in a `data` folder next to it, as
long as `portable.txt` stays there. On Linux the `.AppImage` is the portable one.

**Updates:** at start the app looks at the version file of the GitHub releases (nothing is
sent; turn it off in the settings). When a new version is out it asks first; installed copies,
the portable build and the AppImage then update themselves, `.deb` / `.rpm` get a download link.
The portable build only replaces its exe, in a folder it can write to; `data` and other files
stay as they are. Updates are signed, and the app only installs ones signed with the project's key.

Linux packages (`.AppImage`, `.deb`, `.rpm`) are on the same page. They are built
automatically but not tested on a real Linux machine yet: Steam is looked for in the usual
places (`~/.local/share/Steam`, `~/.steam/steam`, Flatpak, Snap), and the folders can be
chosen by hand in the settings when that fails. Resolution and monitor lists are Windows only;
on Linux the resolution is entered as numbers.

The installer is not code-signed (a signing certificate is expensive for a free hobby project),
so Windows SmartScreen may show "Windows protected your PC". Click **More info**, then
**Run anyway**. The source code is here if you want to check what it does or build it yourself.

## First start

1. The app looks for Steam and Counter-Strike 2. If it cannot find them, choose the folders by
   hand (the CS2 folder is usually `Steam\steamapps\common\Counter-Strike Global Offensive`).
2. Your current game settings come over as they are and are saved as the profile "Profile 1"
   (selected). A second profile, "Default", holds the game's default settings and key bindings,
   so you can start over at any time. Nothing is written to the game at this point.
3. Change what you like, then press **Review and write** at the bottom.

## Is it safe?

The app only reads and writes files: cfg files in the game's cfg folder and the video settings
file of your Steam account. It never touches the game process, its memory or the network, so
it works like editing cfg files by hand. Files under `Steam\userdata` are never written while
CS2 runs.

Autoexec can be turned off with one switch in the status bar (it renames `autoexec.cfg`), and
every write can be undone from the backups.

## Files the app writes

Into `<CS2>\game\csgo\cfg`: only `autoexec.cfg`, which the game runs at start. Everything
else goes into the subfolder `autoexec_studio\`:

- the modules `binds.cfg`, `input.cfg`, `crosshair.cfg`, `viewmodel.cfg`, `hud.cfg`,
  `game.cfg`, `chatwheel.cfg`, `audio.cfg`, `graphics.cfg`, `misc.cfg`
- `xhair_cycle.cfg` and `xhair_1.cfg`, `xhair_2.cfg`, ... for the crosshair cycle (only when
  crosshairs are ticked for it)
- `custom.cfg` for your own aliases and commands: created once, never overwritten, runs last
- `help.cfg` (prints convar defaults, made on request)

Files from older versions at the top of the cfg folder are moved there on the next write.

**Your own autoexec.cfg is never deleted.** If you had one before, the first write renames it to
`autoexec_original.cfg` (same folder, run it with `exec autoexec_original`), keeps a copy in the
app data folder (`originals`, never deleted automatically; Advanced > Backups shows it) and
carries its commands over to `custom.cfg`, so they keep running.

**One file instead:** the welcome screen asks, and the "Files" switch at the bottom changes it
later: with "One file" everything (crosshair cycle included) is in `autoexec.cfg` and nothing
else is written. `autoexec_studio\custom.cfg` still runs last when you have one. Switching is a
pending change like any other (review, backup, write). The `autoexec_studio` folder is kept
until you delete it with the button next to the switch: that deletes the whole folder,
`custom.cfg` included (backed up first).

Video settings are written to `cs2_video.txt` in the account's userdata folder, only while the
game is closed and always with a backup. Backups, profiles and the crosshair list stay in the
app data folder (`%APPDATA%\com.keremketenci.autoexecstudio`, in the portable build the `data`
folder next to the exe).

## Project layout

- `src/shadcn/`: generated by the shadcn CLI (see `components.json`)
- `src/components/`, `src/lib/`, `src/settings/`, `src/i18n/`: own frontend code
- `src/i18n/locales/`: translation files (keep keys identical in en and tr)
- `src-tauri/src/lib.rs`: Tauri commands
- `src-tauri/src/platform/`: OS-specific lookups (Steam root, game process): Windows and Linux; folders can also be chosen by hand in the settings
- `src-tauri/src/steam.rs`: Steam libraries, CS2 install, accounts, game version
- `src-tauri/src/keyvalues.rs`: parser for Valve's text KeyValues (VDF) format
- `src-tauri/src/extract/`: schema extractor (VPK, Source 2 resource blocks, KV3, Panorama layouts)
- `src-tauri/src/schema.rs`: settings schema types and the hand-written mapping tables
- `src-tauri/src/vcfg.rs`, `report.rs`, `store.rs`: saved settings, extraction report, schema cache
- `src-tauri/src/state.rs`: current values of an account, game running / autoexec status
- `src-tauri/src/cfgfile.rs`, `generate.rs`, `writer.rs`, `backup.rs`, `profile.rs`: cfg reader, cfg generation and validation, preview / write / restore, backups, profiles
- `src-tauri/src/update.rs`: menu diff between two game builds and re-validation of the cfg values
- `src-tauri/src/portable.rs`: the `data` folder of the portable Windows build
- `src-tauri/src/portable_update.rs`: replaces the exe of the portable build with a new version
- `src-tauri/src/defaults.rs`: convar defaults read from pasted console `help` output
- `src-tauri/src/crosshairs.rs`: the crosshair list and its cycle selection
- `src-tauri/src/crosshair.rs`: crosshair share code encode / decode (layout from akiver/csgo-sharecode, MIT)
- `src/components/game/`: the settings menu UI (tabs, rows, search, status bar)
- `src/components/Welcome.tsx`: first-start screen
- `src/components/AppUpdate.tsx`: in-app updates (check, install, banner)
- `src-tauri/fixtures/schema/snapshot.json`: schema of one game build, test fixture and offline fallback
- `packaging/portable.txt`: goes into the portable zip and makes the build portable
- `.github/workflows/release.yml`: builds the installers, the portable zip and `latest.json`

## One-time machine setup

- Tauri's Windows dependencies: Microsoft C++ Build Tools and WebView2
  (https://v2.tauri.app/start/prerequisites/)
- Rust via `rustup`, Node.js with npm

## Development

```bash
npm install
npm run tauri dev            # run the app
npm run build                # type-check and build the frontend

cd src-tauri
cargo test                   # Rust unit tests
cargo clippy --all-targets
```

## Releasing

1. Set the same version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`
   (run a build afterwards so `package-lock.json` and `Cargo.lock` follow).
2. Commit, then push a tag such as `v0.2.0`. The release workflow builds the installers
   for Windows and Linux and the portable zip and attaches them to a draft release. If a job
   fails, use "Re-run failed jobs": all files go into the same release.
3. When every job is done, check the draft on GitHub and publish it. Installed and portable copies
   only see the update once it is published.

## Known notes

- `npm audit` reports high severity warnings coming from the shadcn CLI dependency chain.
  They affect development tooling only and are not bundled into the app.
- shadcn/ui is based on Base UI here, so component APIs differ from the Radix versions
  (for example `render={...}` instead of `asChild`, menu labels must sit inside a group).
  Check the generated files in `src/shadcn/ui/` before using a new component.
- `src/shadcn/ui/sheet.tsx` is edited by hand: the close button position includes
  `env(safe-area-inset-*)` so it stays below the status bar on phones.
  Re-adding the component with `--overwrite` removes this change.

## License

MIT, see [LICENSE](LICENSE). Counter-Strike 2 is a trademark of Valve Corporation; this project
is not affiliated with or endorsed by Valve.
