// "Reset to defaults": works out the pending edits that bring settings back to the game
// defaults. Nothing is written here; the edits go through the normal review and write.

import type { Control, Schema, Tab } from "@/lib/schema";
import type { Bindings } from "@/lib/state";
import { sameKey } from "@/lib/keys";
import { normalize, sameValue, validateValue, type Values } from "@/lib/values";

export interface ConvarReset {
  /** Convar -> default value, only for values that differ now. */
  changes: [string, string][];
  /** Settings left alone: no known default (labels / convar names). */
  unknown: Control[];
  /** Convars also set in custom.cfg: custom.cfg runs last, so a reset would not apply. */
  custom: string[];
}

function controlsOf(tabs: Tab[]): Control[] {
  return tabs.flatMap((t) => t.sections.flatMap((s) => s.controls));
}

/** Convar settings of `tabs` (binds, analog binds and video are separate resets). */
export function convarResets(tabs: Tab[], values: Values): ConvarReset {
  const out: ConvarReset = { changes: [], unknown: [], custom: [] };
  // Lower-case convar -> controls and the default, so a convar shown twice is reset once
  const byConvar = new Map<string, { name: string; controls: Control[]; def?: string }>();
  const add = (c: Control, name: string, def: string | undefined) => {
    const key = name.toLowerCase();
    const entry = byConvar.get(key) ?? { name, controls: [] };
    entry.controls.push(c);
    entry.def ??= def;
    byConvar.set(key, entry);
  };
  for (const c of controlsOf(tabs)) {
    if (c.target.type !== "cfg" || c.disabled) continue;
    if (c.kind === "keyBinder" || c.kind === "analogBindDropdown") continue;
    if (c.convar) add(c, c.convar, c.default);
    for (const name of c.convars ?? []) add(c, name, c.defaults?.[name.toLowerCase()]);
  }
  for (const [key, { name, controls, def }] of byConvar) {
    // The game shows one of two sliders for some convars: the default is valid if either takes it
    if (
      def === undefined ||
      !controls.some((c) => validateValue(c, key, normalize(def)) === null)
    ) {
      if (!out.unknown.includes(controls[0])) out.unknown.push(controls[0]);
      continue;
    }
    const current = values.convars.get(key);
    if (current !== undefined && sameValue(current, def)) continue;
    if (values.custom.has(key)) {
      out.custom.push(name);
      continue;
    }
    out.changes.push([name, normalize(def)]);
  }
  return out;
}

export interface BindReset {
  /** Key -> command ("" unbinds). */
  keys: [string, string][];
  /** Analog axis -> command. */
  analog: [string, string][];
}

/** Every key back to the game's stock bindings: other binds are removed. */
export function bindResets(current: Bindings, stock: Bindings): BindReset {
  const keys: [string, string][] = [];
  for (const [key, command] of current.keys) {
    const s = stock.keys.find(([k]) => sameKey(k, key));
    if (!s) keys.push([key, ""]);
    else if (s[1] !== command) keys.push([key, s[1]]);
  }
  for (const [key, command] of stock.keys) {
    if (!current.keys.some(([k]) => sameKey(k, key))) keys.push([key, command]);
  }
  const analog: [string, string][] = [];
  for (const [axis, command] of stock.analog) {
    const now = current.analog.find(([a]) => a.toLowerCase() === axis.toLowerCase())?.[1];
    if (now !== undefined && now !== command) analog.push([axis, command]);
  }
  return { keys, analog };
}

/** Video quality keys of a game preset (0 low .. 3 very high) that differ now. */
export function videoResets(schema: Schema, level: number, values: Values): [string, string][] {
  const preset = schema.videoPresets.find((p) => p.level === level);
  if (!preset) return [];
  return preset.values.filter(([k, v]) => {
    const now = values.video.get(k);
    return now !== undefined && !sameValue(now, v);
  });
}

export function hasBinds(tab: Tab): boolean {
  return tab.sections.some((s) => s.controls.some((c) => c.kind === "keyBinder"));
}

export function hasVideo(tab: Tab): boolean {
  return tab.sections.some((s) => s.controls.some((c) => c.target.type === "video"));
}
