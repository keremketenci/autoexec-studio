import { useState } from "react";
import { RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shadcn/ui/select";
import { Switch } from "@/shadcn/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/shadcn/ui/tooltip";
import { useGameData } from "@/components/game/GameData";
import { LayoutSwitch } from "@/components/game/LayoutSwitch";
import { ReviewSheet } from "@/components/game/ReviewSheet";
import { editCount, setAutoexec } from "@/lib/state";
import { useSettings } from "@/settings/SettingsContext";

// Bottom bar: account, game state, autoexec state, game version, reload.
export function StatusBar() {
  const { t } = useTranslation();
  const { updateSettings } = useSettings();
  const {
    env,
    status,
    accountId,
    loaded,
    busy,
    reload,
    edits,
    discardEdits,
    refreshStatus,
    reloadAccount,
    reviewOpen,
    setReviewOpen,
  } = useGameData();
  const [toggleError, setToggleError] = useState<string | null>(null);
  const changes = editCount(edits);

  const toggleAutoexec = async (on: boolean) => {
    setToggleError(null);
    try {
      await setAutoexec(on);
      await Promise.all([refreshStatus(), reloadAccount()]);
    } catch (e) {
      setToggleError(String(e));
    }
  };

  const accountName = (id: number) => {
    const a = env?.accounts.find((x) => x.accountId === id);
    return `${a?.personaName ?? t("environment.unknownName")} (${id})`;
  };

  const running =
    status?.gameRunning === true
      ? { text: t("status.running"), tone: "text-destructive" }
      : status?.gameRunning === false
        ? { text: t("status.notRunning"), tone: "text-muted-foreground" }
        : { text: t("status.runningUnknown"), tone: "text-muted-foreground" };

  const version = env?.version;
  const schemaSource = loaded?.source.kind;

  return (
    <footer className="sticky bottom-0 flex flex-wrap items-center gap-x-5 gap-y-1 border-t bg-background px-4 py-1.5 text-xs">
      {env && env.accounts.length > 0 && (
        <Select value={accountId} onValueChange={(v) => updateSettings({ accountId: v as number })}>
          <SelectTrigger size="sm" className="h-7 text-xs">
            <SelectValue>{accountId !== null ? accountName(accountId) : ""}</SelectValue>
          </SelectTrigger>
          <SelectContent>
            {env.accounts.map((a) => (
              <SelectItem key={a.accountId} value={a.accountId}>
                {accountName(a.accountId)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      )}
      <span className={running.tone}>{running.text}</span>
      {status && (
        <span className="flex items-center gap-1.5">
          <Tooltip>
            <TooltipTrigger render={<span className="inline-flex" />}>
              <Switch
                checked={status.autoexec === "enabled"}
                disabled={status.autoexec === "missing"}
                onCheckedChange={toggleAutoexec}
                aria-label="autoexec.cfg"
              />
            </TooltipTrigger>
            <TooltipContent className="max-w-80">
              {toggleError ?? t("status.autoexecHint")}
            </TooltipContent>
          </Tooltip>
          autoexec.cfg: {t(`status.autoexec.${status.autoexec}`)}
          {status.generatedBy && (
            <span className="text-muted-foreground">
              {" "}
              · {t("status.generatedBy", { tool: status.generatedBy })}
              {status.lastGenerated ? ` · ${status.lastGenerated}` : ""}
            </span>
          )}
        </span>
      )}
      <LayoutSwitch />
      {version && (
        <span className="text-muted-foreground">
          CS2 {version.patchVersion ?? "?"} · build {version.buildId ?? "?"}
          {schemaSource === "fallback" ? ` · ${t("status.schemaFallback")}` : ""}
        </span>
      )}
      {toggleError && <span className="text-destructive">{toggleError}</span>}
      <div className="ml-auto flex items-center gap-2">
        {changes > 0 && (
          <>
            <span className="font-medium">{t("edit.pending", { count: changes })}</span>
            <Button variant="ghost" size="sm" className="h-7" onClick={discardEdits}>
              {t("edit.discard")}
            </Button>
          </>
        )}
        <Button
          size="sm"
          className="h-7"
          variant={changes > 0 ? "default" : "outline"}
          disabled={!env}
          onClick={() => setReviewOpen(true)}
        >
          {changes > 0 ? t("edit.review") : t("edit.write")}
        </Button>
      </div>
      <ReviewSheet open={reviewOpen} onOpenChange={setReviewOpen} />
      <Button variant="ghost" size="sm" className="h-7" disabled={busy} onClick={() => reload()}>
        <RefreshCw className={busy ? "size-3.5 animate-spin" : "size-3.5"} />
        {t("status.reload")}
      </Button>
    </footer>
  );
}
