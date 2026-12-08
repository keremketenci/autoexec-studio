import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useGameData } from "@/components/game/GameData";
import { importDefaults, writeHelpCfg } from "@/lib/state";

// Convar defaults are only in the game DLLs: a helper cfg prints them with `help`, and the user
// pastes the console output here.
export function DefaultsPanel() {
  const { t } = useTranslation();
  const { loaded, reload } = useGameData();
  const [helpPath, setHelpPath] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);

  const controls = loaded?.schema.tabs.flatMap((tab) => tab.sections.flatMap((s) => s.controls));
  const withConvar = controls?.filter((c) => c.convar) ?? [];
  const known = withConvar.filter((c) => c.default !== undefined).length;

  const writeHelp = async () => {
    setMessage(null);
    try {
      setHelpPath(await writeHelpCfg());
    } catch (e) {
      setMessage({ text: String(e), error: true });
    }
  };

  const importText = async () => {
    setMessage(null);
    try {
      const r = await importDefaults(text);
      setMessage({ text: t("defaults.imported", { ...r }), error: false });
      setText("");
      await reload(true);
    } catch (e) {
      setMessage({ text: String(e), error: true });
    }
  };

  return (
    <section className="space-y-2 text-sm">
      <h2 className="text-base font-semibold">{t("defaults.title")}</h2>
      <p className="text-muted-foreground">
        {t("defaults.description", { known, total: withConvar.length })}
      </p>
      <ol className="list-decimal space-y-2 pl-5">
        <li>
          <Button size="sm" variant="outline" className="h-7" onClick={writeHelp}>
            {t("defaults.writeHelp")}
          </Button>
          {helpPath && (
            <p className="mt-1 text-xs text-muted-foreground">
              {t("defaults.written", { path: helpPath })}
            </p>
          )}
        </li>
        <li>
          {t("defaults.run")}{" "}
          <code className="rounded bg-muted px-1 font-mono text-xs">exec autoexec_studio/help</code>
        </li>
        <li className="space-y-1">
          <div>{t("defaults.paste")}</div>
          <textarea
            className="h-28 w-full rounded-md border bg-transparent p-2 font-mono text-xs"
            value={text}
            placeholder="[Console] fps_max = 0 (default 400) [archive] - …"
            onChange={(e) => setText(e.target.value)}
          />
          <Button size="sm" variant="outline" disabled={!text.trim()} onClick={importText}>
            {t("defaults.import")}
          </Button>
        </li>
      </ol>
      {message && (
        <p className={message.error ? "text-destructive" : "text-muted-foreground"}>
          {message.text}
        </p>
      )}
    </section>
  );
}
