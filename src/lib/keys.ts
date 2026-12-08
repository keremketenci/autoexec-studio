// Key names for binds. CS2 binds a key by its physical position (USB HID usage id, which the
// console calls `scancodeN`) and names positions after the US English layout: `bind , radio`
// is the key right of M on every keyboard, whatever is printed on it. The browser reports the
// same physical position in `KeyboardEvent.code`, so the mapping is
// `code` -> HID usage id (W3C UI Events code spec) -> CS2 name (checked in the game console,
// build 27215354), and `scancodeN` for positions without a checked name.
// The key printed on the user's keyboard is only used for display (`useKeyLabels`).

import { useEffect, useState } from "react";

/** `KeyboardEvent.code` -> USB HID usage id (keyboard page). */
const HID: Record<string, number> = {
  ...Object.fromEntries(
    Array.from({ length: 26 }, (_, i) => [`Key${String.fromCharCode(65 + i)}`, 4 + i]),
  ),
  ...Object.fromEntries(Array.from({ length: 9 }, (_, i) => [`Digit${i + 1}`, 30 + i])),
  Digit0: 39,
  Enter: 40,
  Escape: 41,
  Backspace: 42,
  Tab: 43,
  Space: 44,
  Minus: 45,
  Equal: 46,
  BracketLeft: 47,
  BracketRight: 48,
  Backslash: 49,
  Semicolon: 51,
  Quote: 52,
  Backquote: 53,
  Comma: 54,
  Period: 55,
  Slash: 56,
  CapsLock: 57,
  ...Object.fromEntries(Array.from({ length: 12 }, (_, i) => [`F${i + 1}`, 58 + i])),
  PrintScreen: 70,
  ScrollLock: 71,
  Pause: 72,
  Insert: 73,
  Home: 74,
  PageUp: 75,
  Delete: 76,
  End: 77,
  PageDown: 78,
  ArrowRight: 79,
  ArrowLeft: 80,
  ArrowDown: 81,
  ArrowUp: 82,
  NumLock: 83,
  NumpadDivide: 84,
  NumpadMultiply: 85,
  NumpadSubtract: 86,
  NumpadAdd: 87,
  NumpadEnter: 88,
  ...Object.fromEntries(Array.from({ length: 9 }, (_, i) => [`Numpad${i + 1}`, 89 + i])),
  Numpad0: 98,
  NumpadDecimal: 99,
  IntlBackslash: 100,
  ContextMenu: 101,
  NumpadEqual: 103,
  ...Object.fromEntries(Array.from({ length: 12 }, (_, i) => [`F${i + 13}`, 104 + i])),
  NumpadComma: 133,
  IntlRo: 135,
  KanaMode: 136,
  IntlYen: 137,
  Convert: 138,
  NonConvert: 139,
  Lang1: 144,
  Lang2: 145,
  ControlLeft: 224,
  ShiftLeft: 225,
  AltLeft: 226,
  MetaLeft: 227,
  ControlRight: 228,
  ShiftRight: 229,
  AltRight: 230,
  MetaRight: 231,
};

/** HID usage id -> CS2 key name, only names checked in the game (CLAUDE.md "Game console"). */
const NAMES: Record<number, string> = {
  ...Object.fromEntries(Array.from({ length: 26 }, (_, i) => [4 + i, String.fromCharCode(97 + i)])),
  ...Object.fromEntries(Array.from({ length: 9 }, (_, i) => [30 + i, String(i + 1)])),
  39: "0",
  40: "ENTER",
  41: "ESCAPE",
  42: "BACKSPACE",
  43: "TAB",
  44: "SPACE",
  45: "-",
  46: "=",
  47: "[",
  48: "]",
  49: "\\",
  51: "SEMICOLON",
  52: "'",
  53: "`",
  54: ",",
  55: ".",
  56: "/",
  57: "CAPSLOCK",
  ...Object.fromEntries(Array.from({ length: 12 }, (_, i) => [58 + i, `F${i + 1}`])),
  71: "SCROLLLOCK",
  72: "PAUSE",
  73: "INS",
  74: "HOME",
  75: "PGUP",
  76: "DEL",
  77: "END",
  78: "PGDN",
  79: "RIGHTARROW",
  80: "LEFTARROW",
  81: "DOWNARROW",
  82: "UPARROW",
  83: "NUMLOCK",
  88: "KP_ENTER",
  93: "KP_5",
  100: "NONUSBACKSLASH",
  104: "F13",
  224: "CTRL",
  225: "SHIFT",
  226: "ALT",
  227: "LWIN",
  228: "RCTRL",
  229: "RSHIFT",
  230: "RALT",
  231: "RWIN",
};

/** CS2 name (lower case) -> HID usage id, also for `scancodeN`. */
const USAGE_BY_NAME = new Map(Object.entries(NAMES).map(([u, n]) => [n.toLowerCase(), Number(u)]));

export function usageOf(name: string): number | undefined {
  const m = /^scancode(\d+)$/i.exec(name);
  return m ? Number(m[1]) : USAGE_BY_NAME.get(name.toLowerCase());
}

/** CS2 name of a position: the checked name, else `scancodeN`. */
export function nameOfUsage(usage: number): string {
  return NAMES[usage] ?? `scancode${usage}`;
}

/** Key name for a keyboard event (by physical key, so it does not depend on the layout). */
export function keyFromEvent(e: KeyboardEvent): string | null {
  const usage = HID[e.code];
  if (usage !== undefined) return nameOfUsage(usage);
  // Synthetic events (remote tools, some drivers) can come without a physical code
  if (!e.code)
    return KEY_NAMES[e.key] ?? (/^[a-zA-Z0-9]$/.test(e.key) ? e.key.toLowerCase() : null);
  return null;
}

/** Fallback by `KeyboardEvent.key` for events without `code`. */
const KEY_NAMES: Record<string, string> = {
  " ": "SPACE",
  Tab: "TAB",
  Enter: "ENTER",
  Backspace: "BACKSPACE",
  Shift: "SHIFT",
  Control: "CTRL",
  Alt: "ALT",
  Delete: "DEL",
  Insert: "INS",
  Home: "HOME",
  End: "END",
  PageUp: "PGUP",
  PageDown: "PGDN",
  ArrowUp: "UPARROW",
  ArrowDown: "DOWNARROW",
  ArrowLeft: "LEFTARROW",
  ArrowRight: "RIGHTARROW",
  ...Object.fromEntries(Array.from({ length: 12 }, (_, i) => [`F${i + 1}`, `F${i + 1}`])),
};

/** Key name for a mouse button (DOM button numbers: 0 left, 1 middle, 2 right, 3/4 side). */
export function keyFromMouse(button: number): string | null {
  return ["MOUSE1", "MOUSE3", "MOUSE2", "MOUSE4", "MOUSE5"][button] ?? null;
}

export function keyFromWheel(deltaY: number): string | null {
  if (deltaY < 0) return "MWHEELUP";
  if (deltaY > 0) return "MWHEELDOWN";
  return null;
}

/** Same physical key: `NONUSBACKSLASH` and `scancode100` are one key. */
export function sameKey(a: string, b: string): boolean {
  const x = usageOf(a);
  const y = usageOf(b);
  if (x !== undefined && y !== undefined) return x === y;
  return a.toLowerCase() === b.toLowerCase();
}

const CODE_BY_USAGE = new Map(Object.entries(HID).map(([code, u]) => [u, code]));

interface LayoutMap {
  get(code: string): string | undefined;
}

let layoutPromise: Promise<LayoutMap | null> | null = null;

/** The user's keyboard layout (Chromium / WebView2 only; null elsewhere). */
function loadLayout(): Promise<LayoutMap | null> {
  const keyboard = (navigator as { keyboard?: { getLayoutMap?: () => Promise<LayoutMap> } })
    .keyboard;
  layoutPromise ??= keyboard?.getLayoutMap
    ? keyboard.getLayoutMap().catch(() => null)
    : Promise.resolve(null);
  return layoutPromise;
}

/**
 * Label printed on the user's keyboard for a CS2 key name, when it differs from the name
 * (`,` is `ö` on a Turkish Q keyboard). Undefined when the layout is unknown or the same.
 */
export function useKeyLabels(): (name: string) => string | undefined {
  const [layout, setLayout] = useState<LayoutMap | null>(null);
  useEffect(() => {
    loadLayout().then(setLayout);
  }, []);
  return (name: string) => {
    const usage = usageOf(name);
    const code = usage === undefined ? undefined : CODE_BY_USAGE.get(usage);
    const label = code ? layout?.get(code) : undefined;
    if (!label || label.toLowerCase() === name.toLowerCase()) return undefined;
    return label.toLocaleUpperCase();
  };
}
