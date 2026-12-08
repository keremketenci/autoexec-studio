import { invoke } from "@tauri-apps/api/core";

// Mirrors `steam::Environment` in src-tauri/src/steam.rs
export interface Account {
  accountId: number;
  steamId64: string;
  personaName: string | null;
  cfgDir: string;
  lastSavedMs: number | null;
}

export interface GameVersion {
  buildId: string | null;
  stateFlags: number | null;
  clientVersion: string | null;
  patchVersion: string | null;
}

export interface Environment {
  steamRoot: string;
  library: string;
  gameDir: string;
  cfgDir: string;
  version: GameVersion;
  accounts: Account[];
  /** Folders set by hand in the settings. */
  overrides: PathOverrides;
}

/** Mirrors `steam::PathOverrides`: `null` means detected automatically. */
export interface PathOverrides {
  steamRoot: string | null;
  gameDir: string | null;
}

export function detectEnvironment(): Promise<Environment> {
  return invoke<Environment>("detect_environment");
}

export function getPaths(): Promise<PathOverrides> {
  return invoke<PathOverrides>("get_paths");
}

/** Saves the folders chosen by hand; refuses folders that are not Steam / CS2. */
export function setPaths(overrides: PathOverrides): Promise<void> {
  return invoke<void>("set_paths", { overrides });
}
