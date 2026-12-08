import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

// Mirrors `Display` / `DisplayMode` in src-tauri/src/platform/mod.rs
export interface DisplayMode {
  width: number;
  height: number;
  hz: number;
}

export interface Display {
  name: string;
  primary: boolean;
  current: DisplayMode | null;
  modes: DisplayMode[];
}

let cache: Promise<Display[]> | null = null;

/** Monitors and their modes (asked once; empty where the system cannot tell). */
export function useDisplays(): Display[] | null {
  const [displays, setDisplays] = useState<Display[] | null>(null);
  useEffect(() => {
    cache ??= invoke<Display[]>("display_modes").catch(() => []);
    cache.then(setDisplays);
  }, []);
  return displays;
}

/** `setting.aspectratiomode` values: 0 normal 4:3 (5:4 too), 1 16:9, 2 16:10. */
const RATIOS: [number, number][] = [
  [0, 4 / 3],
  [1, 16 / 9],
  [2, 16 / 10],
];

/** Aspect ratio mode whose ratio is closest to the mode's (like the game's lists). */
export function aspectOf(width: number, height: number): number {
  const r = width / height;
  return RATIOS.reduce((best, cur) =>
    Math.abs(cur[1] - r) < Math.abs(best[1] - r) ? cur : best,
  )[0];
}

/**
 * Resolutions the game would list for a monitor (`setting.monitor_index`, falling back to the
 * primary monitor) and aspect ratio mode, largest first, without repeats.
 */
export function resolutionsFor(
  displays: Display[],
  monitor: number,
  aspect: number,
): [number, number][] {
  const display = displayAt(displays, monitor);
  if (!display) return [];
  const out: [number, number][] = [];
  for (const m of display.modes) {
    if (aspectOf(m.width, m.height) !== aspect) continue;
    if (!out.some(([w, h]) => w === m.width && h === m.height)) out.push([m.width, m.height]);
  }
  return out;
}

/** Monitor of `setting.monitor_index` (the app lists the primary monitor first, like the game). */
export function displayAt(displays: Display[], monitor: number): Display | undefined {
  return displays[monitor] ?? displays.find((d) => d.primary) ?? displays[0];
}

/** Refresh rates the game lists for a monitor at a resolution (all rates if the size is not a mode). */
export function refreshRatesFor(
  displays: Display[],
  monitor: number,
  width: number,
  height: number,
): number[] {
  const modes = displayAt(displays, monitor)?.modes ?? [];
  const exact = modes.filter((m) => m.width === width && m.height === height);
  const all = [...new Set((exact.length ? exact : modes).map((m) => m.hz))];
  // Like the game: no NTSC duplicates (Windows reports 59.94 as 59 next to 60) and nothing
  // below 60 Hz, unless that would leave the list empty
  const shown = all.filter((hz) => hz >= 60 && !all.includes(hz + 1));
  return (shown.length ? shown : all.filter((hz) => hz > 1)).sort((a, b) => b - a);
}
