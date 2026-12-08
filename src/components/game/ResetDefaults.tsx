import { useState } from "react";
import { RotateCcw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useGameData } from "@/components/game/GameData";
import type { Tab } from "@/lib/schema";
import { NO_EDITS } from "@/lib/state";
import { buildValues } from "@/lib/values";
import {
  bindResets,
  convarResets,
  hasBinds,
  hasVideo,
  videoResets,
  type ConvarReset,
} from "@/lib/reset";

const PRESETS = [0, 1, 2, 3] as const;

type Result =
  | { kind: "convars"; count: number; reset: ConvarReset }
  | { kind: "binds" | "video"; count: number };

/**
 * Reset buttons. With `tab`: that tab's settings (plus its binds / video preset when the tab has
 * them). Without: every visible tab. Only pending edits are made; review and write as usual.
 */
export function ResetDefaults({ tab }: { tab?: Tab }) {
  const { t } = useTranslation();
  const { loaded, values, setConvar, setBind, setAnalog, setVideo, text } = useGameData();
  const [result, setResult] = useState<Result | null>(null);
  const [showUnknown, setShowUnknown] = useState(false);
  if (!loaded || !values) return null;
  const schema = loaded.schema;
  const tabs = tab ? [tab] : schema.tabs.filter((x) => !x.hidden);
  const withBinds = tab ? hasBinds(tab) : true;
  const withVideo = (tab ? hasVideo(tab) : true) && schema.videoPresets.length > 0;

  // Counts are against the written state, not the pending one, so pressing again shows the
  // same number instead of 0
  const saved = buildValues(values.account, NO_EDITS);

  const resetConvars = () => {
    for (const [name, value] of convarResets(tabs, values).changes) setConvar(name, value);
    const reset = convarResets(tabs, saved);
    setResult({ kind: "convars", count: reset.changes.length, reset });
    setShowUnknown(false);
  };

  const resetBinds = () => {
    const stock = values.account.stockBindings;
    const r = bindResets(values.bindings, stock);
    for (const [key, command] of r.keys) setBind(key, command);
    for (const [axis, command] of r.analog) setAnalog(axis, command);
    const all = bindResets(saved.bindings, stock);
    setResult({ kind: "binds", count: all.keys.length + all.analog.length });
  };

  const resetVideo = (level: number) => {
    for (const [key, value] of videoResets(schema, level, values)) setVideo(key, value);
    setResult({ kind: "video", count: videoResets(schema, level, saved).length });
  };

  const unknown = result?.kind === "convars" ? result.reset.unknown : [];
  const custom = result?.kind === "convars" ? result.reset.custom : [];

  return (
    <div className="space-y-2 rounded-md border p-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="outline" onClick={resetConvars}>
          <RotateCcw className="size-3.5" />
          {tab ? t("reset.tab") : t("reset.all")}
        </Button>
        {withBinds && (
          <Button size="sm" variant="outline" onClick={resetBinds}>
            <RotateCcw className="size-3.5" />
            {t("reset.binds")}
          </Button>
        )}
        {withVideo && (
          <div className="flex flex-wrap items-center gap-1">
            <span className="text-muted-foreground">{t("reset.videoPreset")}</span>
            {PRESETS.map((level) => (
              <Button key={level} size="sm" variant="ghost" onClick={() => resetVideo(level)}>
                {t(`reset.preset${level}`)}
              </Button>
            ))}
          </div>
        )}
      </div>
      <p className="text-xs text-muted-foreground">
        {tab ? t("reset.hintTab") : t("reset.hintAll")}
      </p>
      {result && (
        <div className="space-y-1 text-xs">
          <p>{t(`reset.done.${result.kind}`, { count: result.count })}</p>
          {custom.length > 0 && (
            <p className="text-muted-foreground">
              {t("reset.custom", { names: custom.join(", ") })}
            </p>
          )}
          {unknown.length > 0 && (
            <div className="text-muted-foreground">
              <button
                type="button"
                className="underline underline-offset-2 hover:text-foreground"
                onClick={() => setShowUnknown((v) => !v)}
              >
                {t("reset.unknown", { count: unknown.length })}
              </button>
              {showUnknown && (
                <ul className="mt-1 list-disc pl-5">
                  {unknown.map((c) => (
                    <li key={c.id}>
                      {text(c.label) || c.id}
                      {(c.convar ?? c.convars?.[0]) && (
                        <span className="ml-1 font-mono">({c.convar ?? c.convars?.[0]})</span>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
