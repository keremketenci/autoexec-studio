import { useEffect, useRef, useState } from "react";
import { Plus, RotateCcw, TriangleAlert, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/shadcn/ui/tooltip";
import { useGameData } from "@/components/game/GameData";
import type { Control } from "@/lib/schema";
import { keyFromEvent, keyFromMouse, keyFromWheel, sameKey, useKeyLabels } from "@/lib/keys";
import { keysFor, type Values } from "@/lib/values";

/**
 * A key cap: the user's layout label first when it differs from the game name. Clicking it
 * (when `onClick` is set) rebinds that slot, like the game's binder.
 */
function KeyChip({
  name,
  muted,
  onClick,
  title,
}: {
  name: string;
  muted?: boolean;
  onClick?: () => void;
  title?: string;
}) {
  const { t } = useTranslation();
  const labelOf = useKeyLabels();
  const label = labelOf(name);
  const hint = label ? t("keys.onKeyboard", { label, name }) : undefined;
  const className =
    "inline-flex h-8 min-w-10 items-center justify-center gap-1.5 rounded-md border border-b-[3px] px-2.5 font-mono text-sm font-medium " +
    (muted
      ? "border-dashed text-muted-foreground"
      : "bg-muted shadow-sm " + (onClick ? "cursor-pointer hover:border-primary" : ""));
  // Shown in capitals like on the key cap; the layout label follows the keyboard's language
  // (Turkish ı -> I, i -> İ), the game name is ASCII
  const cap = label?.toLocaleUpperCase(navigator.language);
  const game = name.toUpperCase();
  const content = cap ? (
    <>
      {cap} <span className="text-xs font-normal text-muted-foreground">{game}</span>
    </>
  ) : (
    game
  );
  if (!onClick) {
    return (
      <kbd title={hint} className={className}>
        {content}
      </kbd>
    );
  }
  return (
    <button
      type="button"
      title={[title, hint].filter(Boolean).join("\n")}
      className={className}
      onClick={onClick}
    >
      {content}
    </button>
  );
}

/**
 * Listens for the next key, mouse button or wheel step anywhere in the window, like the game's
 * binder. Escape cancels. The click that follows a captured mouse button is swallowed.
 */
function useKeyCapture(active: boolean, onKey: (key: string | null) => void) {
  const callback = useRef(onKey);
  callback.current = onKey;
  useEffect(() => {
    if (!active) return;
    const swallowClick = (e: MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      window.removeEventListener("click", swallowClick, true);
    };
    const keydown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      callback.current(e.code === "Escape" ? null : keyFromEvent(e));
    };
    const mousedown = (e: MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      window.addEventListener("click", swallowClick, true);
      callback.current(keyFromMouse(e.button));
    };
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      callback.current(keyFromWheel(e.deltaY));
    };
    const contextmenu = (e: MouseEvent) => e.preventDefault();
    // Start after the click that opened the capture has finished
    const id = window.setTimeout(() => {
      window.addEventListener("keydown", keydown, true);
      window.addEventListener("mousedown", mousedown, true);
      window.addEventListener("wheel", wheel, { capture: true, passive: false });
      window.addEventListener("contextmenu", contextmenu, true);
    }, 0);
    return () => {
      window.clearTimeout(id);
      window.removeEventListener("keydown", keydown, true);
      window.removeEventListener("mousedown", mousedown, true);
      window.removeEventListener("wheel", wheel, true);
      window.removeEventListener("contextmenu", contextmenu, true);
      window.setTimeout(() => window.removeEventListener("click", swallowClick, true), 300);
    };
  }, [active]);
}

/** What the next captured key does: a new key for the action, or replace one of its keys. */
type Capture = { mode: "add" } | { mode: "replace"; old: string };

/**
 * Keys of a menu action. Click a key to change it (press the new one), + adds another key,
 * x removes one. A key already used by another action asks first.
 */
export function KeyBinder({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { setBind } = useGameData();
  const action = control.bind ?? "";
  const { exact, partial } = keysFor(action, values);
  const [capture, setCapture] = useState<Capture | null>(null);
  const [conflict, setConflict] = useState<{
    key: string;
    command: string;
    old: string | null;
  } | null>(null);
  const unbound = exact.length === 0 && partial.length === 0;

  const describe = useDescribe();

  const bind = (key: string, old: string | null) => {
    if (old && !sameKey(old, key)) setBind(old, "");
    setBind(key, action);
  };

  useKeyCapture(capture !== null, (key) => {
    const mode = capture;
    setCapture(null);
    if (!key || !mode) return;
    const old = mode.mode === "replace" ? mode.old : null;
    if (old && sameKey(old, key)) return;
    const current = values.bindings.keys.find(([k]) => sameKey(k, key));
    if (current && current[1].toLowerCase() !== action.toLowerCase()) {
      setConflict({ key: current[0], command: current[1], old });
      return;
    }
    bind(current?.[0] ?? key, old);
  });

  const startCapture = (next: Capture) => {
    setConflict(null);
    setCapture(next);
  };

  const pressing = (
    <span className="inline-flex h-8 animate-pulse items-center rounded-md border-2 border-primary px-3 text-xs">
      {t("keys.press")}
    </span>
  );

  return (
    <div className="space-y-1.5">
      <div className="flex flex-wrap items-center gap-2">
        {unbound && capture === null && (
          <button
            type="button"
            className="inline-flex h-8 items-center gap-1.5 rounded-md border border-dashed border-amber-500 bg-amber-500/10 px-3 text-sm text-amber-700 hover:bg-amber-500/20 dark:text-amber-400"
            onClick={() => startCapture({ mode: "add" })}
          >
            <TriangleAlert className="size-4" />
            {t("keys.unboundSet")}
          </button>
        )}
        {exact.map((k) =>
          capture?.mode === "replace" && capture.old === k ? (
            <span key={k}>{pressing}</span>
          ) : (
            <span key={k} className="inline-flex items-center gap-0.5">
              <KeyChip
                name={k}
                title={t("keys.change")}
                onClick={() => startCapture({ mode: "replace", old: k })}
              />
              <button
                type="button"
                className="rounded p-0.5 text-muted-foreground hover:text-destructive"
                aria-label={t("keys.remove", { key: k })}
                title={t("keys.remove", { key: k })}
                onClick={() => setBind(k, "")}
              >
                <X className="size-4" />
              </button>
            </span>
          ),
        )}
        {partial.map((k) => (
          <Tooltip key={k}>
            <TooltipTrigger render={<span />}>
              <KeyChip name={k} muted />
            </TooltipTrigger>
            <TooltipContent>{t("menu.partialBind")}</TooltipContent>
          </Tooltip>
        ))}
        {capture?.mode === "add" && pressing}
        {capture === null && !unbound && (
          <Button
            variant="ghost"
            size="sm"
            className="h-8 px-2"
            title={t("keys.add")}
            aria-label={t("keys.add")}
            onClick={() => startCapture({ mode: "add" })}
          >
            <Plus className="size-4" />
          </Button>
        )}
      </div>
      {conflict && (
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <span className="text-destructive">
            {t("keys.conflict", {
              key: conflict.key.toUpperCase(),
              command: describe(conflict.command),
            })}
          </span>
          <Button
            size="sm"
            variant="destructive"
            className="h-7 px-2 text-xs"
            onClick={() => {
              bind(conflict.key, conflict.old);
              setConflict(null);
            }}
          >
            {t("keys.replace")}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            className="h-7 px-2 text-xs"
            onClick={() => setConflict(null)}
          >
            {t("write.cancel")}
          </Button>
        </div>
      )}
    </div>
  );
}

/** Menu label of the key binder for a command, or the raw command. */
function useDescribe() {
  const { text, loaded } = useGameData();
  return (command: string) => {
    for (const tab of loaded?.schema.tabs ?? []) {
      for (const section of tab.sections) {
        const c = section.controls.find(
          (x) => x.kind === "keyBinder" && x.bind?.toLowerCase() === command.toLowerCase(),
        );
        if (c) return `${text(c.label)} (${command})`;
      }
    }
    return command;
  };
}

/**
 * The game's default keys of an action (stock bindings). When the keys differ, clicking puts
 * the defaults back; a default key that another action uses now is only taken after a yes.
 */
export function DefaultKeys({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { setBind } = useGameData();
  const describe = useDescribe();
  const [confirm, setConfirm] = useState<[string, string][] | null>(null);
  const action = (control.bind ?? "").trim().toLowerCase();
  if (!action) return null;
  const stock = values.account.stockBindings.keys
    .filter(([, c]) => c.trim().toLowerCase() === action)
    .map(([k]) => k);
  const { exact } = keysFor(control.bind ?? "", values);
  const same =
    stock.length === exact.length && stock.every((k) => exact.some((e) => sameKey(e, k)));
  const shown = stock.length ? stock.map((k) => k.toUpperCase()).join(", ") : t("keys.defaultNone");

  /** Default keys that another action has now. */
  const taken = stock.flatMap((k) => {
    const now = values.bindings.keys.find(([b]) => sameKey(b, k));
    return now && now[1].trim().toLowerCase() !== action
      ? [[now[0], now[1]] as [string, string]]
      : [];
  });

  const reset = () => {
    for (const k of exact) if (!stock.some((s) => sameKey(s, k))) setBind(k, "");
    for (const k of stock) {
      const now = values.bindings.keys.find(([b]) => sameKey(b, k));
      setBind(now?.[0] ?? k, control.bind!);
    }
    setConfirm(null);
  };

  if (same) {
    return (
      <span>
        {t("menu.default")}: {shown}
      </span>
    );
  }
  return (
    <>
      <button
        type="button"
        className="inline-flex items-center gap-1 rounded px-1 hover:bg-muted hover:text-foreground"
        title={t("keys.setDefault")}
        onClick={() => (taken.length ? setConfirm(taken) : reset())}
      >
        <RotateCcw className="size-3" />
        {t("menu.default")}: {shown}
      </button>
      {confirm && (
        <span className="flex basis-full flex-wrap items-center gap-2">
          <span className="text-destructive">
            {confirm
              .map(([k, c]) => t("keys.conflict", { key: k.toUpperCase(), command: describe(c) }))
              .join(" ")}
          </span>
          <Button size="sm" variant="destructive" className="h-6 px-2 text-xs" onClick={reset}>
            {t("keys.overwrite")}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            className="h-6 px-2 text-xs"
            onClick={() => setConfirm(null)}
          >
            {t("write.cancel")}
          </Button>
        </span>
      )}
    </>
  );
}
