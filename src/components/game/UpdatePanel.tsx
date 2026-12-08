import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useGameData } from "@/components/game/GameData";
import type { GameBuild } from "@/lib/schema";
import {
  acknowledgeUpdate,
  diffCount,
  gameUpdate,
  type ControlRef,
  type UpdateReport,
} from "@/lib/state";

/** Report of the installed build; reloads after writes and account changes. */
export function useGameUpdate() {
  const { accountId, status, loaded } = useGameData();
  const [report, setReport] = useState<UpdateReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    if (!loaded) return;
    gameUpdate(accountId).then(
      (r) => {
        setReport(r);
        setError(null);
      },
      (e) => setError(String(e)),
    );
  }, [accountId, loaded]);

  useEffect(load, [load, status?.lastGenerated]);

  const acknowledge = async () => {
    if (!report?.build.buildId) return;
    await acknowledgeUpdate(report.build.buildId);
    setReport({ ...report, acknowledged: true });
  };

  return { report, error, acknowledge };
}

export type GameUpdate = ReturnType<typeof useGameUpdate>;

function buildName(b: GameBuild): string {
  return [b.patchVersion, b.buildId && `build ${b.buildId}`].filter(Boolean).join(" · ") || "?";
}

/** Notice above the menu until the user has seen the report of the installed build. */
export function UpdateBanner({ update, onShow }: { update: GameUpdate; onShow: () => void }) {
  const { t } = useTranslation();
  const r = update.report;
  if (!r || r.acknowledged || (!r.diff && r.problems.length === 0)) return null;
  return (
    <div className="flex flex-wrap items-center gap-2 rounded-md border border-primary/50 p-2 text-sm">
      <span className="flex-1">
        {r.diff && diffCount(r.diff) === 0
          ? t("update.bannerSame", {
              from: buildName(r.diff.from),
              to: buildName(r.diff.to),
            })
          : r.diff
            ? t("update.banner", {
                from: buildName(r.diff.from),
                to: buildName(r.diff.to),
                count: diffCount(r.diff),
              })
            : t("update.bannerNoDiff", { to: buildName(r.build) })}
        {r.problems.length > 0 && ` ${t("update.bannerProblems", { count: r.problems.length })}`}
      </span>
      <Button size="sm" variant="outline" className="h-7" onClick={onShow}>
        {t("update.details")}
      </Button>
      <Button size="sm" variant="ghost" className="h-7" onClick={update.acknowledge}>
        {t("update.dismiss")}
      </Button>
    </div>
  );
}

function RefList({ title, items }: { title: string; items: ControlRef[] }) {
  if (items.length === 0) return null;
  return (
    <div className="space-y-1">
      <div className="font-medium">{title}</div>
      <ul className="space-y-0.5 pl-4 text-xs">
        {items.map((c) => (
          <li key={c.id}>
            {c.label} <span className="text-muted-foreground">({c.heading})</span>{" "}
            <span className="font-mono text-muted-foreground">{c.writes.join(", ")}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

// What the last game update changed in the settings menu, and cfg values that no longer fit it.
export function UpdatePanel({ update }: { update: GameUpdate }) {
  const { t } = useTranslation();
  const { report: r, error } = update;

  return (
    <section className="space-y-3 text-sm">
      <h2 className="text-base font-semibold">{t("update.title")}</h2>
      {error && <p className="text-destructive">{error}</p>}
      {r && (
        <>
          <p className="text-muted-foreground">
            {r.diff
              ? t("update.compared", {
                  to: buildName(r.diff.to),
                  from: buildName(r.diff.from),
                })
              : t("update.noPrevious", { to: buildName(r.build) })}
          </p>
          {r.diff && diffCount(r.diff) === 0 && (
            <p className="text-muted-foreground">{t("update.noChanges")}</p>
          )}
          {r.diff && (
            <>
              {r.diff.tabsAdded.length > 0 && (
                <p>{t("update.tabsAdded", { tabs: r.diff.tabsAdded.join(", ") })}</p>
              )}
              {r.diff.tabsRemoved.length > 0 && (
                <p>
                  {t("update.tabsRemoved", {
                    tabs: r.diff.tabsRemoved.join(", "),
                  })}
                </p>
              )}
              <RefList
                title={t("update.added", { count: r.diff.added.length })}
                items={r.diff.added}
              />
              <RefList
                title={t("update.removed", { count: r.diff.removed.length })}
                items={r.diff.removed}
              />
              {r.diff.changed.length > 0 && (
                <div className="space-y-1">
                  <div className="font-medium">
                    {t("update.changed", { count: r.diff.changed.length })}
                  </div>
                  <ul className="space-y-1 pl-4 text-xs">
                    {r.diff.changed.map(({ control, changes }) => (
                      <li key={control.id}>
                        {control.label}{" "}
                        <span className="text-muted-foreground">({control.heading})</span>
                        <ul className="pl-4 font-mono text-muted-foreground">
                          {changes.map((f) => (
                            <li key={f.field}>
                              {f.field}: {f.old || "—"} → {f.new || "—"}
                            </li>
                          ))}
                        </ul>
                      </li>
                    ))}
                  </ul>
                </div>
              )}
              {r.diff.chatWheelChanged && <p>{t("update.chatWheel")}</p>}
              {r.diff.videoPresetsChanged && <p>{t("update.videoPresets")}</p>}
            </>
          )}

          <div className="space-y-1">
            <div className="font-medium">{t("update.problemsTitle")}</div>
            {r.problems.length === 0 ? (
              <p className="text-muted-foreground">{t("update.noProblems")}</p>
            ) : (
              <>
                <p className="text-muted-foreground">{t("update.problemsHint")}</p>
                <table className="w-full border-collapse text-xs">
                  <tbody>
                    {r.problems.map((p, i) => (
                      <tr key={i} className="border-b">
                        <td className="py-1 pr-3 font-mono">{p.name}</td>
                        <td className="py-1 pr-3 font-mono">{p.value}</td>
                        <td className="py-1 text-destructive">{p.message}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </>
            )}
          </div>
          {!r.acknowledged && r.build.buildId && (
            <Button size="sm" variant="outline" onClick={update.acknowledge}>
              {t("update.dismiss")}
            </Button>
          )}
        </>
      )}
    </section>
  );
}
