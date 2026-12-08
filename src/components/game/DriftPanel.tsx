import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useGameData } from "@/components/game/GameData";
import { normalize, sameValue } from "@/lib/values";

interface Drift {
  kind: "convar" | "bind";
  name: string;
  /** What the cfg files apply at the next start. */
  cfg: string;
  /** What the game saved (changed in game while autoexec was on). */
  game: string;
}

// Settings changed in game that the cfg files will overwrite at the next start.
export function DriftPanel() {
  const { t } = useTranslation();
  const { values, status, setConvar, setBind } = useGameData();
  if (!values) return null;
  const account = values.account;
  const active = account.desired.cfg.active;

  const drifts: Drift[] = [];
  for (const c of account.desired.convars) {
    if (c.fromCfg && c.saved !== null) {
      drifts.push({ kind: "convar", name: c.name, cfg: c.value, game: normalize(c.saved) });
    }
  }
  const cfgKeys = account.desired.bindings.keys;
  const gameKeys = account.bindings.keys;
  const find = (list: [string, string][], key: string) =>
    list.find(([k]) => k.toLowerCase() === key.toLowerCase())?.[1];
  // One entry per key, whatever its case in either list
  const allKeys = [
    ...new Map([...cfgKeys, ...gameKeys].map(([k]) => [k.toLowerCase(), k])).values(),
  ];
  for (const key of allKeys) {
    const cfg = find(cfgKeys, key);
    const game = find(gameKeys, key);
    if ((cfg ?? "") !== (game ?? "")) {
      drifts.push({ kind: "bind", name: key, cfg: cfg ?? "", game: game ?? "" });
    }
  }
  for (const [axis, command] of account.desired.bindings.analog) {
    const game = find(account.bindings.analog, axis);
    if (game !== undefined && game !== command) {
      drifts.push({ kind: "bind", name: axis, cfg: command, game });
    }
  }

  const take = (d: Drift) => {
    if (d.kind === "convar") setConvar(d.name, d.game);
    else setBind(d.name, d.game);
  };
  // Already taken over in the pending edits
  const taken = (d: Drift) =>
    d.kind === "convar"
      ? sameValue(values.convars.get(d.name.toLowerCase()) ?? "", d.game)
      : (find(values.bindings.keys, d.name) ?? "") === d.game;

  return (
    <section className="space-y-2 text-sm">
      <h2 className="text-base font-semibold">{t("drift.title")}</h2>
      <p className="text-muted-foreground">
        {active ? t("drift.description") : t("drift.inactive")}
      </p>
      {active && drifts.length === 0 && <p className="text-muted-foreground">{t("drift.none")}</p>}
      {drifts.length > 0 && (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="outline"
              onClick={() => drifts.forEach((d) => !taken(d) && take(d))}
            >
              {t("drift.takeAll", { count: drifts.length })}
            </Button>
            {status?.gameRunning && (
              <span className="text-xs text-destructive">{t("drift.gameRunning")}</span>
            )}
          </div>
          <table className="w-full border-collapse text-xs">
            <thead>
              <tr className="border-b text-left">
                <th className="py-1 pr-3">{t("drift.setting")}</th>
                <th className="py-1 pr-3">{t("drift.cfg")}</th>
                <th className="py-1 pr-3">{t("drift.game")}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {drifts.map((d) => (
                <tr key={`${d.kind}:${d.name}`} className="border-b">
                  <td className="py-1 pr-3 font-mono">
                    {d.kind === "bind" ? `bind ${d.name}` : d.name}
                  </td>
                  <td className="py-1 pr-3 font-mono">{d.cfg || t("drift.unbound")}</td>
                  <td className="py-1 pr-3 font-mono">{d.game || t("drift.unbound")}</td>
                  <td className="py-1 text-right">
                    {taken(d) ? (
                      <span className="text-muted-foreground">{t("drift.taken")}</span>
                    ) : (
                      <Button size="sm" variant="ghost" className="h-6" onClick={() => take(d)}>
                        {t("drift.take")}
                      </Button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}
