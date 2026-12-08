import type { AccountSettings, Bindings, DesiredConvar, Edits } from "@/lib/state";
import type { Control, EnumOption, Section } from "@/lib/schema";

/** Lookup tables for one account: what the next game start applies, with pending edits. */
export interface Values {
  /** Lower-case name -> value to write (edits applied). */
  convars: Map<string, string>;
  /** Lower-case name -> desired state before edits. */
  desired: Map<string, DesiredConvar>;
  /** Lower-case names set in custom.cfg. */
  custom: Set<string>;
  video: Map<string, string>;
  bindings: Bindings;
  edits: Edits;
  account: AccountSettings;
}

export function buildValues(account: AccountSettings, edits: Edits): Values {
  const desired = new Map(account.desired.convars.map((c) => [c.name.toLowerCase(), c]));
  const convars = new Map([...desired].map(([k, c]) => [k, c.value]));
  for (const [k, v] of Object.entries(edits.convars)) convars.set(k, v);
  const analog = account.desired.bindings.analog.map(([axis, cmd]): [string, string] => [
    axis,
    edits.analog[axis.toLowerCase()] ?? cmd,
  ]);
  const keys = applyBindEdits(account.desired.bindings.keys, edits.binds);
  const video = new Map(account.video.map(([k, v]) => [k, v]));
  for (const [k, v] of Object.entries(edits.video)) video.set(k, v);
  return {
    convars,
    desired,
    custom: new Set(account.desired.cfg.customConvars.map((c) => c.toLowerCase())),
    video,
    bindings: { keys, analog },
    edits,
    account,
  };
}

/** Same rules as `apply_edits` in generate.rs: "" removes the key, others replace or add. */
export function applyBindEdits(
  keys: [string, string][],
  binds: Record<string, string>,
): [string, string][] {
  const out = keys.map(([k, c]): [string, string] => [k, c]);
  for (const [key, command] of Object.entries(binds)) {
    const i = out.findIndex(([k]) => k.toLowerCase() === key.toLowerCase());
    if (i >= 0 && command === "") out.splice(i, 1);
    else if (i >= 0) out[i] = [out[i][0], command];
    else if (command !== "") out.push([key, command]);
  }
  return out;
}

export function convarValue(values: Values, name: string | undefined): string | undefined {
  return name ? values.convars.get(name.toLowerCase()) : undefined;
}

/** True when the control has a pending edit. */
export function isEdited(control: Control, values: Values): boolean {
  if (control.kind === "keyBinder") {
    const cmd = control.bind?.toLowerCase();
    return Object.entries(values.edits.binds).some(([key, command]) => {
      if (command.toLowerCase() === cmd) return true;
      // An unbound or rebound key that had this command before
      const before = values.account.desired.bindings.keys.find(
        ([k]) => k.toLowerCase() === key.toLowerCase(),
      );
      return before?.[1].toLowerCase() === cmd;
    });
  }
  if (control.videoKeys?.length) {
    return control.videoKeys.some((k) => k in values.edits.video);
  }
  if (control.kind === "analogBindDropdown") {
    return control.axis !== undefined && control.axis.toLowerCase() in values.edits.analog;
  }
  return controlConvars(control).some((c) => c.toLowerCase() in values.edits.convars);
}

export function controlConvars(control: Control): string[] {
  return [control.convar, ...(control.convars ?? []), control.toggleConvar].filter(
    (c): c is string => !!c,
  );
}

/** Bools are saved as true / false; the menu uses 1 / 0. */
export function normalize(value: string): string {
  const v = value.trim();
  if (v.toLowerCase() === "true") return "1";
  if (v.toLowerCase() === "false") return "0";
  return v;
}

export function sameValue(a: string, b: string): boolean {
  const x = normalize(a);
  const y = normalize(b);
  const nx = Number(x);
  const ny = Number(y);
  if (x !== "" && y !== "" && !Number.isNaN(nx) && !Number.isNaN(ny)) {
    return Math.abs(nx - ny) < 1e-6;
  }
  return x.toLowerCase() === y.toLowerCase();
}

/** The option matching the current value, for convar, analog and video dropdowns. */
export function currentOption(control: Control, values: Values): EnumOption | undefined {
  const options = control.options ?? [];
  if (control.kind === "analogBindDropdown") {
    const v = analogValue(control, values);
    return v === undefined ? undefined : options.find((o) => sameValue(o.value, v));
  }
  if (control.target.type === "video") {
    return options.find(
      (o) =>
        (o.videoValues?.length ?? 0) > 0 &&
        o.videoValues!.every(([k, v]) => {
          const cur = values.video.get(k);
          return cur !== undefined && sameValue(cur, v);
        }),
    );
  }
  const v = convarValue(values, control.convar);
  return v === undefined ? undefined : options.find((o) => sameValue(o.value, v));
}

/** Raw current value as text (shown when no option matches). */
export function rawValue(control: Control, values: Values): string | undefined {
  if (control.kind === "analogBindDropdown") return analogValue(control, values);
  if (control.videoKeys?.length) {
    const parts = control.videoKeys.map((k) => values.video.get(k));
    if (parts.every((p) => p === undefined)) return undefined;
    return control.videoKeys
      .map((k, i) => `${k.replace("setting.", "")} = ${parts[i] ?? "?"}`)
      .join(", ");
  }
  return convarValue(values, control.convar);
}

function analogValue(control: Control, values: Values): string | undefined {
  const axis = control.axis?.toLowerCase();
  return values.bindings.analog.find(([k]) => k.toLowerCase() === axis)?.[1];
}

/** Keys bound to a command: exact binds, and keys where it is one of several commands. */
export function keysFor(command: string, values: Values): { exact: string[]; partial: string[] } {
  const cmd = command.toLowerCase();
  const exact: string[] = [];
  const partial: string[] = [];
  for (const [key, bound] of values.bindings.keys) {
    const parts = bound.split(";").map((p) => p.trim().toLowerCase());
    if (bound.trim().toLowerCase() === cmd) exact.push(key);
    else if (parts.includes(cmd)) partial.push(key);
  }
  return { exact, partial };
}

/** Decimals the game slider shows. */
export function precisionOf(control: Control): number {
  if (control.displayPrecision !== undefined) return control.displayPrecision;
  const { min = 0, max = 1 } = control;
  return Number.isInteger(min) && Number.isInteger(max) && max - min >= 10 ? 0 : 2;
}

/**
 * Text the game shows for a slider value. Percentages as in the game menu (build 27215354):
 * audio gain sliders show the square root of the stored gain (saved 0.16 = 40 %), brightness
 * (inverted, `value100percent` 2.0) shows (min + max - value) / (min + max - 2.0) (2.2 = 93 %).
 */
export function formatSlider(control: Control, value: number): string {
  const percent = gamePercent(control, value);
  return percent === undefined ? value.toFixed(precisionOf(control)) : `${Math.round(percent)}%`;
}

function gamePercent(control: Control, value: number): number | undefined {
  if (!control.percentage) return undefined;
  const { min = 0, max = 1 } = control;
  if (control.audioGain) return Math.sqrt(Math.max(0, value)) * 100;
  const shown = control.invert ? min + max - value : value;
  if (control.value100Percent !== undefined) {
    const full = control.invert ? min + max - control.value100Percent : control.value100Percent;
    return full === 0 ? undefined : (shown / full) * 100;
  }
  return max <= 1 && !control.invert ? value * 100 : undefined;
}

/**
 * Knob position for a stored value: inverted sliders (brightness) run from max on the left, audio
 * gain sliders move in the square root of the gain, like the game.
 */
export function sliderPosition(control: Control, value: number): number {
  const { min = 0, max = 1 } = control;
  if (Number.isNaN(value)) return min;
  const clamped = Math.min(max, Math.max(min, value));
  if (control.audioGain) return Math.sqrt(Math.max(0, clamped));
  return control.invert ? min + max - clamped : clamped;
}

/** Stored value for a knob position (inverse of `sliderPosition`), as written to the cfg. */
export function valueAtPosition(control: Control, position: number): string {
  const { min = 0, max = 1 } = control;
  if (control.audioGain) {
    // The game stores the square of a 0.01-step position (40 % -> 0.16)
    const pos = Number(roundToStep(control, position));
    return String(Number((pos * pos).toFixed(4)));
  }
  return roundToStep(control, control.invert ? min + max - position : position);
}

export function inRange(control: Control, value: number): boolean {
  const eps = 1e-6;
  return (
    (control.min === undefined || value >= control.min - eps) &&
    (control.max === undefined || value <= control.max + eps)
  );
}

/** Group headings for sub-panels (music volumes per mode), from the switch dropdown's options. */
export function groupLabels(section: Section): Map<string, string | undefined> {
  const groups: string[] = [];
  for (const c of section.controls) {
    if (c.group && !groups.includes(c.group)) groups.push(c.group);
  }
  const labels = new Map<string, string | undefined>();
  if (groups.length === 0) return labels;
  const switcher = section.controls.find(
    (c) => c.kind === "dropdown" && !c.group && (c.options?.length ?? 0) === groups.length,
  );
  groups.forEach((g, i) => labels.set(g, switcher?.options?.[i]?.label));
  return labels;
}

/** Game texts may contain simple HTML; show them as plain text. */
export function plainText(text: string): string {
  return text
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<[^>]+>/g, "")
    .replace(/&nbsp;/g, " ");
}

/** Step the slider moves in: the given step, 1 for whole-number sliders, else 0.01. */
export function stepOf(control: Control): number {
  if (control.step) return control.step;
  return precisionOf(control) === 0 ? 1 : 10 ** -Math.max(precisionOf(control), 2);
}

/** Rounds to the slider step and drops float noise ("0.30000000000000004" -> "0.3"). */
export function roundToStep(control: Control, value: number): string {
  const step = stepOf(control);
  const decimals = Math.max(0, Math.ceil(-Math.log10(step) - 1e-9));
  return String(Number((Math.round(value / step) * step).toFixed(decimals)));
}

/**
 * Why a value is not valid for a control (mirrors `check_control` in generate.rs), or null.
 * `convar` is the convar being set (a slider can also have a toggle convar).
 */
export function validateValue(control: Control, convar: string, value: string): string | null {
  if (/["\n\r;]/.test(value)) return "invalidChars";
  const v = normalize(value);
  if (control.toggleConvar?.toLowerCase() === convar.toLowerCase()) {
    return v === "0" || v === "1" ? null : "notBool";
  }
  const n = Number(v);
  switch (control.kind) {
    case "slider":
      if (control.extraValues?.some((x) => sameValue(x, v))) return null;
      if (v === "" || !Number.isFinite(n)) return "notNumber";
      return inRange(control, n) ? null : "outOfRange";
    case "dropdown":
      if (!control.options?.length || control.dynamicOptions) return null;
      return control.options.some((o) => sameValue(o.value, v)) ? null : "notOption";
    case "color":
      return v !== "" && Number.isInteger(n) && n >= 0 && n <= 255 ? null : "notChannel";
    case "chatWheel":
      return v === "" ? "empty" : null;
    default:
      return null;
  }
}
