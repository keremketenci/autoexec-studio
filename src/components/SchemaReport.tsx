import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useSettings } from "@/settings/SettingsContext";
import { useGameData } from "@/components/game/GameData";
import {
  extractionReport,
  gameText,
  loadSchema,
  type LoadedSchema,
  type Report,
} from "@/lib/schema";

// What the extractor found and how it matches the saved settings of the selected account
export function SchemaReport() {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const { accountId } = useGameData();
  const [loaded, setLoaded] = useState<LoadedSchema | null>(null);
  const [report, setReport] = useState<Report | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = async (refresh: boolean) => {
    setBusy(true);
    setError(null);
    try {
      const s = await loadSchema(refresh);
      setLoaded(s);
      setReport(await extractionReport(accountId ?? undefined));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    load(false);
    // Reload when the selected account changes
  }, [accountId]);

  if (error) {
    return (
      <p className="text-destructive">
        {t("report.error")}: {error}
      </p>
    );
  }
  if (!loaded || !report) {
    return <p className="text-muted-foreground">{t("report.loading")}</p>;
  }

  const { schema, source } = loaded;
  const label = (token: string | null | undefined) => gameText(schema, token, settings.language);
  const visible = report.savedNotInMenu.filter((s) => !s.internal);
  const internal = report.savedNotInMenu.filter((s) => s.internal);
  const byModule = visible.reduce<Record<string, string[]>>((acc, s) => {
    (acc[s.module] ??= []).push(`${s.name} = ${s.value}`);
    return acc;
  }, {});

  return (
    <div className="space-y-4 text-sm">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="text-base font-semibold">{t("report.title")}</h2>
        <span className="text-muted-foreground">
          {t("report.build", { build: schema.game.buildId ?? "?" })} ·{" "}
          {t(`report.source.${source.kind}`)}
        </span>
        <Button variant="outline" size="sm" disabled={busy} onClick={() => load(true)}>
          {t("report.reload")}
        </Button>
      </div>
      {source.kind === "fallback" && (
        <p className="rounded-md border border-destructive/50 p-2 text-destructive">
          {t("report.fallback", { reason: source.reason })}
        </p>
      )}

      <table className="w-full border-collapse">
        <thead>
          <tr className="border-b text-left">
            <th className="py-1 pr-4">{t("report.tab")}</th>
            <th className="py-1 pr-4">{t("report.sections")}</th>
            <th className="py-1 pr-4">{t("report.controls")}</th>
            <th className="py-1">{t("report.kinds")}</th>
          </tr>
        </thead>
        <tbody>
          {report.tabs.map((tab) => (
            <tr key={tab.id} className="border-b">
              <td className="py-1 pr-4">
                {label(tab.label)}
                {tab.hidden && (
                  <span className="text-muted-foreground"> ({t("report.hidden")})</span>
                )}
              </td>
              <td className="py-1 pr-4">{tab.sections}</td>
              <td className="py-1 pr-4">{tab.controls}</td>
              <td className="py-1 text-muted-foreground">
                {Object.entries(tab.byKind)
                  .map(([k, n]) => `${t(`kind.${k}`)} ${n}`)
                  .join(", ")}
              </td>
            </tr>
          ))}
        </tbody>
      </table>

      <Details title={t("report.notInCfg", { count: report.notInCfg.length })}>
        {report.notInCfg.map((c) => (
          <li key={c.id}>
            {label(c.label) || c.id} —{" "}
            {c.target.type === "video"
              ? `cs2_video.txt: ${c.videoKeys.join(", ")}`
              : c.target.type === "unsupported"
                ? c.target.reason
                : ""}
          </li>
        ))}
      </Details>

      <Details title={t("report.notSaved", { count: report.menuConvarsNotSaved.length })}>
        {report.menuConvarsNotSaved.map((c) => (
          <li key={c}>{c}</li>
        ))}
      </Details>

      <Details title={t("report.savedOnly", { count: visible.length })}>
        {Object.entries(byModule).map(([module, items]) => (
          <li key={module}>
            <span className="font-medium">{module}.cfg</span> ({items.length}):{" "}
            <span className="text-muted-foreground">{items.join(", ")}</span>
          </li>
        ))}
      </Details>

      <Details title={t("report.internal", { count: internal.length })}>
        <li className="text-muted-foreground">{internal.map((s) => s.name).join(", ")}</li>
      </Details>

      <Details
        title={t("report.binds", {
          actions: report.binds.menuActions,
          keys: report.binds.totalKeys,
        })}
      >
        <li>
          {t("report.unbound")}: {report.binds.unboundActions.join(", ") || "-"}
        </li>
        <li>
          {t("report.customBinds")}:{" "}
          {report.binds.customBinds.map(([k, c]) => `${k} → ${c}`).join(" | ") || "-"}
        </li>
        <li>
          {t("report.analog")}: {report.binds.analog.map(([k, c]) => `${k} ${c}`).join(", ")}
        </li>
      </Details>

      <Details title={t("report.video", { count: report.video.keysInFile })}>
        <li>
          {t("report.videoUnknown")}: {report.video.unknownKeys.join(", ") || "-"}
        </li>
        <li>
          {t("report.videoMissing")}: {report.video.missingKeys.join(", ") || "-"}
        </li>
      </Details>

      {(report.warnings.length > 0 || report.errors.length > 0) && (
        <Details
          title={t("report.warnings", { count: report.warnings.length + report.errors.length })}
        >
          {[...report.errors, ...report.warnings].map((w) => (
            <li key={w}>{w}</li>
          ))}
        </Details>
      )}
    </div>
  );
}

function Details({ title, children }: { title: string; children: ReactNode }) {
  return (
    <details className="rounded-md border p-2">
      <summary className="cursor-pointer font-medium">{title}</summary>
      <ul className="mt-2 list-disc space-y-1 pl-5">{children}</ul>
    </details>
  );
}
