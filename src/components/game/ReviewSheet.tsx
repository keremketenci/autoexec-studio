import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/shadcn/ui/badge";
import { Button } from "@/shadcn/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/shadcn/ui/sheet";
import { useGameData } from "@/components/game/GameData";
import { diffLines, diffStats } from "@/lib/diff";
import {
  applyWrite,
  previewWrite,
  type ApplyResult,
  type FileAction,
  type Plan,
  type PlannedFile,
} from "@/lib/state";

const ACTION_VARIANT: Record<FileAction, "default" | "secondary" | "outline" | "destructive"> = {
  create: "default",
  update: "secondary",
  unchanged: "outline",
  remove: "destructive",
};

// Shows what writing would change (per file diff), then backs up and writes.
export function ReviewSheet({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
}) {
  const { t } = useTranslation();
  const { accountId, edits, discardEdits, reloadAccount, refreshStatus, pendingProfile } =
    useGameData();
  const [plan, setPlan] = useState<Plan | null>(null);
  const [result, setResult] = useState<ApplyResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setPlan(null);
    setResult(null);
    setError(null);
    previewWrite(accountId, edits).then(setPlan, (e) => setError(String(e)));
    // Preview once per opening: writing clears the edits, which must not reset the result
  }, [open]);

  const changed = plan?.files.filter((f) => f.action !== "unchanged") ?? [];
  const unchanged = plan?.files.filter((f) => f.action === "unchanged") ?? [];

  const write = async () => {
    if (!plan) return;
    setBusy(true);
    setError(null);
    try {
      const r = await applyWrite(accountId, edits, plan.fingerprint, pendingProfile);
      setResult(r);
      discardEdits();
      await Promise.all([reloadAccount(), refreshStatus()]);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent side="right" className="w-full gap-0 sm:max-w-3xl">
        <SheetHeader>
          <SheetTitle>{t("write.title")}</SheetTitle>
          <SheetDescription>{t("write.description")}</SheetDescription>
        </SheetHeader>
        <div className="flex-1 space-y-4 overflow-y-auto p-4 text-sm">
          {error && (
            <p className="rounded-md border border-destructive/50 p-2 whitespace-pre-line text-destructive">
              {error}
            </p>
          )}
          {!plan && !error && <p className="text-muted-foreground">{t("write.preparing")}</p>}

          {result ? (
            <div className="space-y-2">
              <p className="font-medium">
                {result.written.length + result.removed.length === 0
                  ? t("write.nothing")
                  : t("write.done", { count: result.written.length })}
              </p>
              {result.written.length > 0 && (
                <p className="text-muted-foreground">{result.written.join(", ")}</p>
              )}
              {result.backup && (
                <p className="text-muted-foreground">
                  {t("write.backup")}: <code className="break-all">{result.backup.dir}</code>
                </p>
              )}
              <p>{t("write.applyHint")}</p>
            </div>
          ) : (
            plan && (
              <>
                {plan.errors.length > 0 && (
                  <div className="rounded-md border border-destructive/50 p-2 text-destructive">
                    <p className="font-medium">{t("write.errors")}</p>
                    <ul className="list-disc pl-5">
                      {plan.errors.map((e) => (
                        <li key={e}>{e}</li>
                      ))}
                    </ul>
                  </div>
                )}
                {plan.warnings.length > 0 && (
                  <ul className="list-disc space-y-1 rounded-md border p-2 pl-6">
                    {plan.warnings.map((w) => (
                      <li key={w}>{w}</li>
                    ))}
                  </ul>
                )}
                {changed.length === 0 ? (
                  <p className="text-muted-foreground">{t("write.upToDate")}</p>
                ) : (
                  changed.map((f) => <FileDiff key={f.name} file={f} />)
                )}
                {unchanged.length > 0 && (
                  <p className="text-muted-foreground">
                    {t("write.unchanged")}: {unchanged.map((f) => f.name).join(", ")}
                  </p>
                )}
              </>
            )
          )}
        </div>
        <div className="flex justify-end gap-2 border-t p-4">
          <Button variant="outline" onClick={() => onOpenChange(false)}>
            {result ? t("write.close") : t("write.cancel")}
          </Button>
          {!result && (
            <Button
              disabled={busy || !plan || plan.errors.length > 0 || changed.length === 0}
              onClick={write}
            >
              {t("write.confirm", { count: changed.length })}
            </Button>
          )}
        </div>
      </SheetContent>
    </Sheet>
  );
}

function FileDiff({ file }: { file: PlannedFile }) {
  const { t } = useTranslation();
  const lines = useMemo(() => diffLines(file.old ?? "", file.new ?? "", 2), [file.old, file.new]);
  const stats = diffStats(lines);
  return (
    <details
      className="rounded-md border"
      open={file.action !== "create" && stats.added + stats.removed < 40}
    >
      <summary className="flex cursor-pointer flex-wrap items-center gap-2 p-2">
        <span className="font-mono font-medium">{file.name}</span>
        <Badge variant={ACTION_VARIANT[file.action]}>{t(`write.action.${file.action}`)}</Badge>
        <span className="text-xs text-muted-foreground">
          +{stats.added} −{stats.removed}
        </span>
        {file.note && <span className="text-xs text-muted-foreground">· {file.note}</span>}
      </summary>
      <pre className="max-h-96 overflow-auto border-t p-2 font-mono text-xs leading-5">
        {lines.map((l, i) =>
          l.kind === "skip" ? (
            <div key={i} className="text-muted-foreground">
              ⋯ {t("write.skipped", { count: l.count })}
            </div>
          ) : (
            <div
              key={i}
              className={
                l.kind === "add"
                  ? "bg-green-500/15 text-green-700 dark:text-green-400"
                  : l.kind === "remove"
                    ? "bg-red-500/15 text-red-700 dark:text-red-400"
                    : "text-muted-foreground"
              }
            >
              {l.kind === "add" ? "+ " : l.kind === "remove" ? "- " : "  "}
              {l.text || " "}
            </div>
          ),
        )}
      </pre>
    </details>
  );
}
