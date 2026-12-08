import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import { Badge } from "@/shadcn/ui/badge";
import { Button } from "@/shadcn/ui/button";
import { useGameData } from "@/components/game/GameData";
import { getPaths, setPaths, type PathOverrides } from "@/lib/environment";

type Key = keyof PathOverrides;

// Steam and CS2 folders: detected automatically, or chosen by hand when detection fails.
export function PathSettings() {
  const { t } = useTranslation();
  const { env, reload } = useGameData();
  const [paths, setLocal] = useState<PathOverrides | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getPaths().then(setLocal, (e) => setError(String(e)));
  }, []);

  const save = async (next: PathOverrides) => {
    setError(null);
    try {
      await setPaths(next);
      setLocal(next);
      await reload(true);
    } catch (e) {
      setError(String(e));
    }
  };

  const choose = async (key: Key) => {
    const current = paths?.[key] ?? (key === "steamRoot" ? env?.steamRoot : env?.gameDir);
    const picked = await open({ directory: true, defaultPath: current ?? undefined });
    if (typeof picked === "string" && paths) save({ ...paths, [key]: picked });
  };

  const rows: { key: Key; label: string; hint: string; detected?: string }[] = [
    {
      key: "steamRoot",
      label: t("environment.steamRoot"),
      hint: t("paths.steamHint"),
      detected: env?.steamRoot,
    },
    {
      key: "gameDir",
      label: t("environment.gameDir"),
      hint: t("paths.gameHint"),
      detected: env?.gameDir,
    },
  ];

  return (
    <div className="space-y-3 text-sm">
      {rows.map(({ key, label, hint, detected }) => {
        const manual = paths?.[key] ?? null;
        return (
          <div key={key} className="space-y-1">
            <div className="flex items-center gap-2">
              <span className="font-medium">{label}</span>
              <Badge variant={manual ? "default" : "outline"}>
                {manual ? t("paths.manual") : t("paths.auto")}
              </Badge>
            </div>
            <div className="break-all text-muted-foreground">
              {manual ?? detected ?? t("paths.notFound")}
            </div>
            <div className="text-xs text-muted-foreground">{hint}</div>
            <div className="flex gap-2">
              <Button size="sm" variant="outline" disabled={!paths} onClick={() => choose(key)}>
                {t("paths.choose")}
              </Button>
              {manual && paths && (
                <Button size="sm" variant="ghost" onClick={() => save({ ...paths, [key]: null })}>
                  {t("paths.useAuto")}
                </Button>
              )}
            </div>
          </div>
        );
      })}
      {error && <p className="text-destructive">{error}</p>}
    </div>
  );
}
