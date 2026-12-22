import { invoke } from "@tauri-apps/api/core";
import type { GameBuild } from "@/lib/schema";

// Mirrors src-tauri/src/state.rs (keep in sync, camelCase)

export interface CurrentConvar {
  name: string;
  key: string;
  value: string;
  source: "user" | "machine";
}

export interface Bindings {
  keys: [string, string][];
  analog: [string, string][];
}

// Mirrors src-tauri/src/generate.rs
export interface CfgState {
  /** autoexec.cfg is on, so the generated files run at game start. */
  active: boolean;
  files: string[];
  convars: [string, string][];
  bindings: Bindings;
  /** Convars set at top level in custom.cfg (they run last and win). */
  customConvars: string[];
  /** Aliases defined in custom.cfg. */
  customAliases: string[];
  /** Crosshair list ids of the written cycle. */
  crosshairCycle: string[];
  /** Layout of the written files. */
  layout: Layout;
  /** Generated files of the separate-files layout (unused with one file). */
  leftover: string[];
}

/** Separate module files run by autoexec.cfg, or everything in autoexec.cfg. */
export type Layout = "modules" | "single";

export interface DesiredConvar {
  name: string;
  value: string;
  saved: string | null;
  /** The generated cfg files set a value that differs from the saved one. */
  fromCfg: boolean;
}

export interface Desired {
  convars: DesiredConvar[];
  bindings: Bindings;
  /** Crosshair list ids the cycle key steps through, in order. */
  crosshairCycle: string[];
  layout: Layout;
  cfg: CfgState;
}

export interface AccountSettings {
  accountId: number;
  convars: CurrentConvar[];
  bindings: Bindings;
  userBindings: Bindings;
  /** The game's default bindings (user_keys_default.vcfg). */
  stockBindings: Bindings;
  video: [string, string][];
  desired: Desired;
  files: { name: string; modifiedMs: number | null }[];
  errors: string[];
}

export interface Status {
  gameRunning: boolean | null;
  autoexec: "enabled" | "disabled" | "missing";
  generatedBy: string | null;
  lastGenerated: string | null;
  /** Files autoexec.cfg execs that are missing from the cfg folder. */
  missingFiles: string[];
}

export function accountSettings(accountId?: number): Promise<AccountSettings> {
  return invoke<AccountSettings>("account_settings", { accountId });
}

export function appStatus(): Promise<Status> {
  return invoke<Status>("app_status");
}

/** Pending changes, keyed by lower-case convar name / analog axis. */
export interface Edits {
  convars: Record<string, string>;
  analog: Record<string, string>;
  /** Key (as typed in the binder) -> command; "" unbinds the key. */
  binds: Record<string, string>;
  /** cs2_video.txt key -> value. */
  video: Record<string, string>;
  /** New crosshair cycle (list ids in order); absent keeps the written one. */
  crosshairCycle?: string[] | null;
  /** New file layout; absent keeps the written one. */
  layout?: Layout | null;
  /** One file: also delete the files of the separate-files layout. */
  removeLeftover?: boolean;
}

export const NO_EDITS: Edits = { convars: {}, analog: {}, binds: {}, video: {} };

export function editCount(edits: Edits): number {
  return (
    Object.keys(edits.convars).length +
    Object.keys(edits.analog).length +
    Object.keys(edits.binds).length +
    Object.keys(edits.video).length +
    (edits.crosshairCycle ? 1 : 0) +
    (edits.layout ? 1 : 0) +
    (edits.removeLeftover ? 1 : 0)
  );
}

/** File layout with the pending edits applied. */
export function fileLayout(account: AccountSettings, edits: Edits): Layout {
  return edits.layout ?? account.desired.layout ?? "modules";
}

/** Crosshair cycle with the pending edits applied. */
export function crosshairCycle(account: AccountSettings, edits: Edits): string[] {
  return edits.crosshairCycle ?? account.desired.crosshairCycle ?? [];
}

// Mirrors src-tauri/src/crosshairs.rs
export interface Crosshair {
  id: string;
  name: string;
  values: [string, string][];
}

export interface CrosshairList {
  items: Crosshair[];
  max: number;
  /** The written cycle files are older than the list: writing updates them. */
  outdated: boolean;
}

export function listCrosshairs(): Promise<CrosshairList> {
  return invoke<CrosshairList>("list_crosshairs");
}

export function addCrosshair(name: string, values: [string, string][]): Promise<Crosshair> {
  return invoke<Crosshair>("add_crosshair", { name, values });
}

export function updateCrosshair(id: string, values: [string, string][]): Promise<Crosshair> {
  return invoke<Crosshair>("update_crosshair", { id, values });
}

export function renameCrosshair(id: string, name: string): Promise<Crosshair> {
  return invoke<Crosshair>("rename_crosshair", { id, name });
}

export function deleteCrosshair(id: string): Promise<void> {
  return invoke<void>("delete_crosshair", { id });
}

export function reorderCrosshairs(ids: string[]): Promise<Crosshair[]> {
  return invoke<Crosshair[]>("reorder_crosshairs", { ids });
}

// Mirrors src-tauri/src/writer.rs and backup.rs
export type FileAction = "create" | "update" | "unchanged" | "remove";

export interface PlannedFile {
  name: string;
  path: string;
  action: FileAction;
  old: string | null;
  new: string | null;
  note: string | null;
}

export interface Plan {
  files: PlannedFile[];
  errors: string[];
  warnings: string[];
  fingerprint: string;
}

export interface BackupInfo {
  id: string;
  created: string;
  reason: string;
  files: { original: string; stored: string }[];
  createdFiles: string[];
  dir: string;
  /** Bytes on disk. */
  size: number;
}

export interface ApplyResult {
  backup: BackupInfo | null;
  written: string[];
  removed: string[];
}

export function previewWrite(accountId: number | null, edits: Edits): Promise<Plan> {
  return invoke<Plan>("preview_write", { accountId, edits });
}

export function applyWrite(
  accountId: number | null,
  edits: Edits,
  fingerprint: string,
  /** Set when the edits switch to this profile: it becomes the active one. */
  profile: string | null = null,
): Promise<ApplyResult> {
  return invoke<ApplyResult>("apply_write", { accountId, edits, fingerprint, profile });
}

export function setAutoexec(enabled: boolean): Promise<Status> {
  return invoke<Status>("set_autoexec", { enabled });
}

export function listBackups(): Promise<BackupInfo[]> {
  return invoke<BackupInfo[]>("list_backups");
}

/** Full paths of the user's own files the app replaced (never deleted automatically). */
export function listOriginals(): Promise<string[]> {
  return invoke<string[]>("list_originals");
}

export function deleteBackups(ids: string[]): Promise<number> {
  return invoke<number>("delete_backups", { ids });
}

export function restoreBackup(id: string): Promise<BackupInfo> {
  return invoke<BackupInfo>("restore_backup", { id });
}

/** Convars of a crosshair share code (CS2 "CS..." or older "CSGO-..."). */
export function crosshairDecode(code: string): Promise<[string, string][]> {
  return invoke<[string, string][]>("crosshair_decode", { code });
}

/** CS2 share code for the given crosshair convar values. */
export function crosshairEncode(values: Record<string, string>): Promise<string> {
  return invoke<string>("crosshair_encode", { values });
}

// Game update report (mirrors src-tauri/src/update.rs)

export interface ControlRef {
  id: string;
  /** English "Tab > Section". */
  heading: string;
  label: string;
  writes: string[];
}

export interface FieldChange {
  field: string;
  old: string;
  new: string;
}

export interface SchemaDiff {
  from: GameBuild;
  to: GameBuild;
  added: ControlRef[];
  removed: ControlRef[];
  changed: { control: ControlRef; changes: FieldChange[] }[];
  tabsAdded: string[];
  tabsRemoved: string[];
  chatWheelChanged: boolean;
  videoPresetsChanged: boolean;
}

export interface UpdateProblem {
  name: string;
  value: string;
  message: string;
}

export interface UpdateReport {
  build: GameBuild;
  diff: SchemaDiff | null;
  problems: UpdateProblem[];
  acknowledged: boolean;
}

export function diffCount(d: SchemaDiff): number {
  return (
    d.added.length +
    d.removed.length +
    d.changed.length +
    d.tabsAdded.length +
    d.tabsRemoved.length +
    (d.chatWheelChanged ? 1 : 0) +
    (d.videoPresetsChanged ? 1 : 0)
  );
}

export function gameUpdate(accountId: number | null): Promise<UpdateReport> {
  return invoke<UpdateReport>("game_update", { accountId });
}

export interface DefaultsImport {
  found: number;
  /** Names the console did not know. */
  missing: number;
}

/** Writes autoexec_studio/help.cfg into the game cfg folder; returns its path. */
export function writeHelpCfg(): Promise<string> {
  return invoke<string>("write_help_cfg");
}

export function importDefaults(text: string): Promise<DefaultsImport> {
  return invoke<DefaultsImport>("import_defaults", { text });
}

export function acknowledgeUpdate(buildId: string): Promise<void> {
  return invoke<void>("acknowledge_update", { buildId });
}

// Mirrors src-tauri/src/profile.rs and the profile commands in lib.rs
export interface ProfileSummary {
  id: string;
  name: string;
  created: string;
  updated: string;
}

export interface ProfilesView {
  profiles: ProfileSummary[];
  active: string | null;
  /** Settings that differ between the active profile and what is set now. */
  activeChanges: number;
  max: number;
}

export function listProfiles(accountId: number | null, edits: Edits): Promise<ProfilesView> {
  return invoke<ProfilesView>("list_profiles", { accountId, edits });
}

export function createProfile(
  accountId: number | null,
  edits: Edits,
  name: string,
  /** Select it even though `edits` stay pending (the next write saves into it). */
  activate?: boolean,
): Promise<ProfileSummary> {
  return invoke<ProfileSummary>("create_profile", { accountId, edits, name, activate });
}

export function saveProfile(
  accountId: number | null,
  edits: Edits,
  id: string,
): Promise<ProfileSummary> {
  return invoke<ProfileSummary>("save_profile", { accountId, edits, id });
}

export function renameProfile(id: string, name: string): Promise<ProfileSummary> {
  return invoke<ProfileSummary>("rename_profile", { id, name });
}

export function deleteProfile(id: string): Promise<void> {
  return invoke<void>("delete_profile", { id });
}

/** Edits from the written settings to a profile (empty: it is already set, now active). */
export function duplicateProfile(id: string, name: string): Promise<ProfileSummary> {
  return invoke<ProfileSummary>("duplicate_profile", { id, name });
}

export function profileEdits(accountId: number | null, id: string): Promise<Edits> {
  return invoke<Edits>("profile_edits", { accountId, id });
}
