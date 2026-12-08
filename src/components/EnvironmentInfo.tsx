import { useTranslation } from "react-i18next";
import { useGameData } from "@/components/game/GameData";

// Detected Steam / CS2 paths and accounts, shown in the app settings panel
export function EnvironmentInfo() {
  const { t } = useTranslation();
  const { env, error } = useGameData();

  if (error) {
    return (
      <p className="text-destructive">
        {t("environment.error")}: {error}
      </p>
    );
  }
  if (!env) return <p className="text-muted-foreground">{t("environment.detecting")}</p>;

  const rows: [string, string][] = [
    [t("environment.cfgDir"), env.cfgDir],
    [
      t("environment.version"),
      `${env.version.patchVersion ?? "?"} (client ${env.version.clientVersion ?? "?"}, build ${env.version.buildId ?? "?"})`,
    ],
  ];

  return (
    <div className="space-y-6">
      <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-2 text-sm">
        {rows.map(([label, value]) => (
          <div key={label} className="contents">
            <dt className="font-medium">{label}</dt>
            <dd className="break-all text-muted-foreground">{value}</dd>
          </div>
        ))}
      </dl>
      <section className="space-y-2">
        <h3 className="text-sm font-medium">{t("environment.accounts")}</h3>
        <ul className="space-y-1 text-sm">
          {env.accounts.map((a, i) => (
            <li key={a.accountId} className="text-muted-foreground">
              {a.personaName ?? t("environment.unknownName")} ({a.accountId})
              {a.lastSavedMs ? ` · ${new Date(a.lastSavedMs).toLocaleString()}` : ""}
              {i === 0 ? ` · ${t("environment.default")}` : ""}
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
