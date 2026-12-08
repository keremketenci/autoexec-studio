import { useEffect, useState } from "react";
import { Check, Copy } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { useGameData } from "@/components/game/GameData";
import { KeyBinder } from "@/components/game/KeyBinder";
import { sameKey } from "@/lib/keys";
import type { Control } from "@/lib/schema";
import { crosshairCycle, crosshairDecode, crosshairEncode } from "@/lib/state";
import { CrosshairList } from "@/components/game/CrosshairList";
import { BACKGROUNDS, crosshairValues, Preview } from "@/components/game/CrosshairPreview";
import { convarValue, keysFor, sameValue, type Values } from "@/lib/values";

// Crosshair preview, share code of the current values, and import of a share code.
export function CrosshairPanel() {
  const { t } = useTranslation();
  const { values, setConvar } = useGameData();
  const [code, setCode] = useState("");
  const [copied, setCopied] = useState(false);
  const [input, setInput] = useState("");
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [background, setBackground] = useState(BACKGROUNDS[0]);

  const crosshair = values ? JSON.stringify(crosshairValues(values)) : "";
  useEffect(() => {
    if (!crosshair) return;
    crosshairEncode(JSON.parse(crosshair)).then(setCode, () => setCode(""));
  }, [crosshair]);

  if (!values) return null;

  const copy = async () => {
    await navigator.clipboard.writeText(code);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  const apply = async () => {
    setMessage(null);
    try {
      const pairs = await crosshairDecode(input);
      const changed = pairs.filter(
        ([name, value]) => !sameValue(convarValue(values, name) ?? "", value),
      );
      for (const [name, value] of changed) setConvar(name, value);
      setMessage({
        text: changed.length
          ? t("crosshair.imported", { count: changed.length })
          : t("crosshair.importedSame"),
        error: false,
      });
      setInput("");
    } catch (e) {
      setMessage({ text: String(e), error: true });
    }
  };

  return (
    <>
      <section className="mb-4 flex flex-wrap gap-6 rounded-md border p-4">
        <div className="space-y-2">
          <Preview values={crosshairValues(values)} background={background} />
          <div className="flex gap-1">
            {BACKGROUNDS.map((b) => (
              <button
                key={b}
                type="button"
                className={
                  "size-5 rounded border " + (b === background ? "ring-2 ring-primary" : "")
                }
                style={{ background: b }}
                aria-label={b}
                onClick={() => setBackground(b)}
              />
            ))}
          </div>
        </div>
        <div className="min-w-64 flex-1 space-y-4 text-sm">
          <p className="text-xs text-muted-foreground">{t("crosshair.previewNote")}</p>
          <div className="space-y-1">
            <div className="font-medium">{t("crosshair.shareCode")}</div>
            <div className="flex items-center gap-2">
              <code className="rounded bg-muted px-2 py-1 font-mono text-xs break-all">
                {code || "…"}
              </code>
              <Button
                variant="ghost"
                size="icon"
                className="size-7"
                disabled={!code}
                aria-label={t("crosshair.copy")}
                title={t("crosshair.copy")}
                onClick={copy}
              >
                {copied ? <Check className="size-4" /> : <Copy className="size-4" />}
              </Button>
            </div>
          </div>
          <div className="space-y-1">
            <div className="font-medium">{t("crosshair.import")}</div>
            <div className="flex gap-2">
              <Input
                value={input}
                placeholder="CS… / CSGO-…"
                className="font-mono text-xs"
                onChange={(e) => setInput(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && input.trim() && apply()}
              />
              <Button variant="outline" disabled={!input.trim()} onClick={apply}>
                {t("crosshair.apply")}
              </Button>
            </div>
            {message && (
              <p
                className={
                  message.error ? "text-xs text-destructive" : "text-xs text-muted-foreground"
                }
              >
                {message.text}
              </p>
            )}
          </div>
          <CrosshairCycle values={values} />
        </div>
      </section>
      <CrosshairList background={background} />
    </>
  );
}

const CYCLE_ALIAS = "nextcross";
/** Keys offered for the cycle when it has none: unbound in the game's stock binds. */
const CYCLE_SUGGESTIONS = ["l", "j", "o", "k", "F2", "F8", "F9"];

const CYCLE_CONTROL: Control = {
  id: "custom/nextcross",
  kind: "keyBinder",
  bind: CYCLE_ALIAS,
  target: { type: "cfg", module: "binds" },
};

/**
 * Key for the crosshair cycle (`alias nextcross`, made from the ticked crosshairs of the list, or
 * a hand-made one in custom.cfg). Always shown, so the key can be set before ticking crosshairs;
 * the bind goes to binds.cfg.
 */
function CrosshairCycle({ values }: { values: Values }) {
  const { t } = useTranslation();
  const { setBind } = useGameData();
  const aliases = values.account.desired.cfg.customAliases ?? [];
  const inCustom = aliases.some((a) => a.toLowerCase() === CYCLE_ALIAS);
  const fromList = crosshairCycle(values.account, values.edits).length > 0;
  const { exact } = keysFor(CYCLE_ALIAS, values);
  const taken = [...values.bindings.keys, ...values.account.stockBindings.keys].map(([k]) => k);
  const free = CYCLE_SUGGESTIONS.find((k) => !taken.some((x) => sameKey(x, k)));
  return (
    <div className="space-y-1">
      <div className="font-medium">{t("crosshair.cycle")}</div>
      <p className="text-xs text-muted-foreground">
        {fromList
          ? t("crosshair.cycleHintList")
          : inCustom
            ? t("crosshair.cycleHint")
            : t("crosshair.cycleHintEmpty")}
      </p>
      {fromList && inCustom && (
        <p className="text-xs text-destructive">{t("crosshair.cycleCustomWins")}</p>
      )}
      <KeyBinder control={CYCLE_CONTROL} values={values} />
      {exact.length === 0 && free && (
        <Button
          size="sm"
          variant="outline"
          className="h-7"
          onClick={() => setBind(free, CYCLE_ALIAS)}
        >
          {t("crosshair.cycleSuggest", { key: free.toUpperCase() })}
        </Button>
      )}
    </div>
  );
}
