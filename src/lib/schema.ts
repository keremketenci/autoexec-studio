import { invoke } from "@tauri-apps/api/core";
import type { Language } from "@/lib/settings";

// Mirrors src-tauri/src/schema.rs (keep in sync, camelCase)

export type ControlKind =
  "slider" | "dropdown" | "keyBinder" | "analogBindDropdown" | "color" | "chatWheel";

export type Module =
  | "binds"
  | "input"
  | "crosshair"
  | "viewmodel"
  | "hud"
  | "game"
  | "chatwheel"
  | "audio"
  | "graphics"
  | "misc";

export type Target =
  { type: "cfg"; module: Module } | { type: "video" } | { type: "unsupported"; reason: string };

export interface EnumOption {
  value: string;
  label?: string;
  videoValues?: [string, string][];
}

export interface Control {
  id: string;
  kind: ControlKind;
  elementId?: string;
  group?: string;
  label?: string;
  tooltip?: string;
  convar?: string;
  convars?: string[];
  bind?: string;
  axis?: string;
  videoKeys?: string[];
  toggleConvar?: string;
  min?: number;
  max?: number;
  step?: number;
  displayPrecision?: number;
  percentage?: boolean;
  audioGain?: boolean;
  invert?: boolean;
  /** Value the game shows as 100 % (brightness: 2.0). */
  value100Percent?: number;
  options?: EnumOption[];
  dynamicOptions?: boolean;
  disabled?: boolean;
  target: Target;
  default?: string;
  /** Defaults of `convars` (colour channels, chat wheel slots), lower-case name -> value. */
  defaults?: Record<string, string>;
  /** Allowed outside the slider range (fps_max 0 = no limit). */
  extraValues?: string[];
}

export interface Section {
  id: string;
  label: string | null;
  controls: Control[];
}

export interface Tab {
  id: string;
  label: string;
  source: string;
  hidden?: boolean;
  sections: Section[];
}

export interface GameBuild {
  buildId: string | null;
  clientVersion: string | null;
  patchVersion: string | null;
}

export interface ChatWheel {
  wheels: number;
  slots: number;
  /** With {wheel} (0-based) and {slot} (1-based). */
  convarPattern: string;
  groups: { label: string; phrases: { token: string; radio: string; icon: string }[] }[];
}

export interface Schema {
  format: number;
  game: GameBuild;
  extractedAt: string;
  tabs: Tab[];
  chatWheel: ChatWheel | null;
  videoPresets: { level: number; values: [string, string][] }[];
  strings: Record<string, { en?: string; tr?: string }>;
  warnings: string[];
}

export type SchemaSource =
  | { kind: "cached" }
  | { kind: "extracted" }
  | { kind: "fallback"; reason: string; from: "cache" | "bundled" };

export interface LoadedSchema {
  schema: Schema;
  source: SchemaSource;
}

// Mirrors src-tauri/src/report.rs
export interface Report {
  game: GameBuild;
  tabs: {
    id: string;
    label: string;
    hidden: boolean;
    sections: number;
    controls: number;
    byKind: Partial<Record<ControlKind, number>>;
  }[];
  notInCfg: {
    tab: string;
    id: string;
    label: string | null;
    kind: ControlKind;
    target: Target;
    videoKeys: string[];
  }[];
  menuConvarsNotSaved: string[];
  savedNotInMenu: {
    name: string;
    source: "user" | "machine";
    value: string;
    module: Module;
    internal: boolean;
  }[];
  binds: {
    menuActions: number;
    unboundActions: string[];
    customBinds: [string, string][];
    analog: [string, string][];
    totalKeys: number;
  };
  video: { keysInFile: number; unknownKeys: string[]; missingKeys: string[] };
  warnings: string[];
  errors: string[];
}

export function loadSchema(refresh = false): Promise<LoadedSchema> {
  return invoke<LoadedSchema>("load_schema", { refresh });
}

export function extractionReport(accountId?: number): Promise<Report> {
  return invoke<Report>("extraction_report", { accountId });
}

/** Resolves a game token (`#SFUI_...`) in the app language, falling back to English. */
export function gameText(
  schema: Schema,
  token: string | null | undefined,
  language: Language,
): string {
  if (!token) return "";
  if (!token.startsWith("#")) return token;
  const entry = schema.strings[token.slice(1).toLowerCase()];
  return entry?.[language] ?? entry?.en ?? token;
}
