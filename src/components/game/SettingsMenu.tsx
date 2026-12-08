import { useMemo, useState } from "react";
import { Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { SchemaReport } from "@/components/SchemaReport";
import { BackupsPanel } from "@/components/game/BackupsPanel";
import { BrokenBinds } from "@/components/game/BrokenBinds";
import { DefaultsPanel } from "@/components/game/DefaultsPanel";
import { DriftPanel } from "@/components/game/DriftPanel";
import { ProfileBar } from "@/components/game/ProfileBar";
import { ResetDefaults } from "@/components/game/ResetDefaults";
import { UpdateBanner, UpdatePanel, useGameUpdate } from "@/components/game/UpdatePanel";
import { ControlRow } from "@/components/game/ControlRow";
import { useGameData } from "@/components/game/GameData";
import { TabView } from "@/components/game/TabView";
import type { Control, Schema } from "@/lib/schema";
import { gameText } from "@/lib/schema";

const ADVANCED = "__advanced";

interface Hit {
  control: Control;
  breadcrumb: string;
}

// Game settings, laid out like the in-game Settings menu: tabs, sections, rows.
export function SettingsMenu() {
  const { t } = useTranslation();
  const { loaded, text, error, status } = useGameData();
  const [tabId, setTabId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const update = useGameUpdate();

  const schema = loaded?.schema;
  const hits = useMemo(() => (schema ? search(schema, query, text) : []), [schema, query, text]);

  if (!schema) {
    return error ? (
      <div className="space-y-1">
        <p className="text-destructive">{error}</p>
        <p className="text-sm text-muted-foreground">{t("paths.errorHint")}</p>
      </div>
    ) : (
      <p className="text-muted-foreground">{t("report.loading")}</p>
    );
  }

  const tab = schema.tabs.find((x) => x.id === tabId) ?? schema.tabs[0];
  const showAdvanced = tabId === ADVANCED;
  const searching = query.trim().length > 0;

  return (
    <div className="space-y-4">
      <ProfileBar />
      <div className="flex flex-wrap items-center gap-2">
        {schema.tabs.map((x) => (
          <Button
            key={x.id}
            variant={!searching && !showAdvanced && x.id === tab?.id ? "default" : "ghost"}
            onClick={() => {
              setTabId(x.id);
              setQuery("");
            }}
            title={x.hidden ? t("report.hidden") : undefined}
            className={x.hidden ? "italic" : undefined}
          >
            {text(x.label)}
            {x.hidden && <span className="text-xs opacity-70">*</span>}
          </Button>
        ))}
        <Button
          variant={!searching && showAdvanced ? "default" : "ghost"}
          onClick={() => {
            setTabId(ADVANCED);
            setQuery("");
          }}
        >
          {t("menu.advanced")}
        </Button>
        <div className="relative ml-auto w-full sm:w-64">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input
            className="pl-8"
            placeholder={t("menu.search")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
      </div>

      <UpdateBanner
        update={update}
        onShow={() => {
          setTabId(ADVANCED);
          setQuery("");
        }}
      />

      {status?.autoexec === "enabled" && status.missingFiles.length > 0 && (
        <p className="rounded-md border border-destructive/50 p-2 text-sm text-destructive">
          {t("status.missingFiles", { files: status.missingFiles.join(", ") })}
        </p>
      )}

      {tab?.hidden && !searching && !showAdvanced && (
        <p className="text-sm text-muted-foreground">{t("menu.hiddenTab")}</p>
      )}

      {searching ? (
        hits.length === 0 ? (
          <p className="text-muted-foreground">{t("menu.noResults")}</p>
        ) : (
          <div>
            <p className="mb-2 text-sm text-muted-foreground">
              {t("menu.results", { count: hits.length })}
            </p>
            {hits.map((h) => (
              <ControlRow key={h.control.id} control={h.control} breadcrumb={h.breadcrumb} />
            ))}
          </div>
        )
      ) : showAdvanced ? (
        <div className="space-y-8">
          <UpdatePanel update={update} />
          <section className="space-y-2">
            <h2 className="text-base font-semibold">{t("reset.title")}</h2>
            <ResetDefaults />
          </section>
          <BrokenBinds />
          <DriftPanel />
          <DefaultsPanel />
          <BackupsPanel />
          <SchemaReport />
        </div>
      ) : (
        tab && <TabView key={tab.id} tab={tab} />
      )}
    </div>
  );
}

/** Matches label (app language and English), convar, bind and video keys. */
function search(
  schema: Schema,
  query: string,
  text: (token: string | null | undefined) => string,
): Hit[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const hits: Hit[] = [];
  for (const tab of schema.tabs) {
    for (const section of tab.sections) {
      for (const c of section.controls) {
        const haystack = [
          text(c.label),
          gameText(schema, c.label, "en"),
          c.convar,
          c.toggleConvar,
          c.bind,
          c.axis,
          ...(c.convars ?? []),
          ...(c.videoKeys ?? []),
        ]
          .filter(Boolean)
          .join("\n")
          .toLowerCase();
        if (haystack.includes(q)) {
          hits.push({
            control: c,
            breadcrumb: [text(tab.label), text(section.label)].filter(Boolean).join(" › "),
          });
        }
      }
    }
  }
  return hits;
}
