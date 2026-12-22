import { useCallback, useEffect, useState } from "react";
import { FolderOpen, Trash2 } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useGameData } from "@/components/game/GameData";
import {
  deleteBackups,
  listBackups,
  listOriginals,
  restoreBackup,
  type BackupInfo,
} from "@/lib/state";

const SHOWN = 8;
/** "Keep the newest N" button. */
const KEEP = 10;

/** Two-step actions: which one waits for the second click. */
type Confirm = { action: "restore" | "delete"; id: string } | { action: "prune" };

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

// Backups made before every write, newest first, with two-step restore and delete.
export function BackupsPanel() {
  const { t } = useTranslation();
  const { reloadAccount, refreshStatus, status } = useGameData();
  const [backups, setBackups] = useState<BackupInfo[] | null>(null);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [all, setAll] = useState(false);
  const [originals, setOriginals] = useState<string[]>([]);

  const load = useCallback(() => {
    listBackups().then(setBackups, (e) => setMessage({ text: String(e), error: true }));
    listOriginals().then(setOriginals, () => setOriginals([]));
  }, []);

  // Status changes after a write (new header date), so reload the list then
  useEffect(load, [load, status?.lastGenerated]);

  const restore = async (id: string) => {
    setConfirm(null);
    setMessage(null);
    try {
      const safety = await restoreBackup(id);
      setMessage({ text: t("backups.restored", { id, safety: safety.id }), error: false });
      await Promise.all([reloadAccount(), refreshStatus()]);
      load();
    } catch (e) {
      setMessage({ text: String(e), error: true });
    }
  };

  const remove = async (ids: string[]) => {
    setConfirm(null);
    setMessage(null);
    try {
      const count = await deleteBackups(ids);
      setMessage({ text: t("backups.deleted", { count }), error: false });
    } catch (e) {
      setMessage({ text: String(e), error: true });
    }
    load();
  };

  const shown = all ? backups : backups?.slice(0, SHOWN);
  const older = backups?.slice(KEEP) ?? [];
  const total = backups?.reduce((sum, b) => sum + b.size, 0) ?? 0;
  const waiting = (action: "restore" | "delete", id: string) =>
    confirm?.action === action && confirm.id === id;

  return (
    <section className="space-y-2 text-sm">
      <h2 className="text-base font-semibold">{t("backups.title")}</h2>
      <p className="text-muted-foreground">
        {t("backups.description")} {t("backups.never")}
      </p>
      {originals.length > 0 && (
        <div className="space-y-1 rounded-md border p-3">
          <div className="font-medium">{t("backups.originals")}</div>
          <p className="text-xs text-muted-foreground">{t("backups.originalsHint")}</p>
          <ul className="space-y-0.5 font-mono text-xs">
            {originals.map((path) => (
              <li key={path} className="break-all">
                {path.split(/[\\/]/).pop()}
              </li>
            ))}
          </ul>
          <Button
            variant="outline"
            size="sm"
            onClick={() =>
              revealItemInDir(originals[0]).catch((e) =>
                setMessage({ text: String(e), error: true }),
              )
            }
          >
            <FolderOpen className="size-4" />
            {t("backups.openOriginals")}
          </Button>
        </div>
      )}
      {backups && backups.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-muted-foreground">
            {t("backups.summary", { count: backups.length, size: formatSize(total) })}
          </span>
          {older.length > 0 &&
            (confirm?.action === "prune" ? (
              <>
                <Button
                  size="sm"
                  variant="destructive"
                  className="h-7"
                  onClick={() => remove(older.map((b) => b.id))}
                >
                  {t("backups.confirmKeep", { count: older.length })}
                </Button>
                <Button size="sm" variant="ghost" className="h-7" onClick={() => setConfirm(null)}>
                  {t("write.cancel")}
                </Button>
              </>
            ) : (
              <Button
                size="sm"
                variant="outline"
                className="h-7"
                onClick={() => setConfirm({ action: "prune" })}
              >
                <Trash2 className="size-3.5" />
                {t("backups.keepNewest", { keep: KEEP, count: older.length })}
              </Button>
            ))}
        </div>
      )}
      {message && (
        <p className={message.error ? "text-destructive" : "text-muted-foreground"}>
          {message.text}
        </p>
      )}
      {backups && backups.length === 0 && (
        <p className="text-muted-foreground">{t("backups.none")}</p>
      )}
      <ul className="divide-y rounded-md border">
        {shown?.map((b) => (
          <li key={b.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 p-2">
            <span className="font-mono">{b.created}</span>
            <span>{b.reason}</span>
            <span className="text-muted-foreground">
              {t("backups.files", { count: b.files.length })}
              {b.createdFiles.length > 0 &&
                ` · ${t("backups.created", { count: b.createdFiles.length })}`}
              {` · ${formatSize(b.size)}`}
            </span>
            <span className="ml-auto flex gap-2">
              {waiting("restore", b.id) || waiting("delete", b.id) ? (
                <>
                  <Button
                    size="sm"
                    variant="destructive"
                    className="h-7"
                    onClick={() => (waiting("restore", b.id) ? restore(b.id) : remove([b.id]))}
                  >
                    {waiting("restore", b.id) ? t("backups.confirm") : t("backups.confirmDelete")}
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    className="h-7"
                    onClick={() => setConfirm(null)}
                  >
                    {t("write.cancel")}
                  </Button>
                </>
              ) : (
                <>
                  <Button
                    size="sm"
                    variant="outline"
                    className="h-7"
                    onClick={() => setConfirm({ action: "restore", id: b.id })}
                  >
                    {t("backups.restore")}
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    className="h-7"
                    title={t("backups.delete")}
                    aria-label={t("backups.delete")}
                    onClick={() => setConfirm({ action: "delete", id: b.id })}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                </>
              )}
            </span>
          </li>
        ))}
      </ul>
      {backups && backups.length > SHOWN && (
        <Button variant="ghost" size="sm" onClick={() => setAll(!all)}>
          {all ? t("backups.showLess") : t("backups.showAll", { count: backups.length })}
        </Button>
      )}
    </section>
  );
}
