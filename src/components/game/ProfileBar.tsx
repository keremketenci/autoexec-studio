import { useCallback, useEffect, useState } from "react";
import { Check, Copy, Pencil, Plus, Save, Trash2, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { useGameData } from "@/components/game/GameData";
import {
  createProfile,
  deleteProfile,
  duplicateProfile,
  editCount,
  listProfiles,
  profileEdits,
  renameProfile,
  saveProfile,
  type ProfilesView,
} from "@/lib/state";

type Mode =
  | { kind: "new" }
  | { kind: "rename"; id: string }
  | { kind: "duplicate"; id: string }
  | { kind: "delete"; id: string }
  | { kind: "switch"; id: string };

// Profiles: named snapshots of the settings. Switching loads a profile as pending edits and opens
// the review, so writing still shows the changes and backs up first.
export function ProfileBar() {
  const { t } = useTranslation();
  const { accountId, edits, status, values, discardEdits, replaceEdits, setReviewOpen } =
    useGameData();
  const [view, setView] = useState<ProfilesView | null>(null);
  const [mode, setMode] = useState<Mode | null>(null);
  const [name, setName] = useState("");
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  /** Set when the "already active" note is shown; it goes away after a few seconds. */
  const [hint, setHint] = useState<number | null>(null);

  useEffect(() => {
    if (hint === null) return;
    const id = window.setTimeout(() => {
      setMessage(null);
      setHint(null);
    }, 3000);
    return () => window.clearTimeout(id);
  }, [hint]);

  const refresh = useCallback(() => {
    listProfiles(accountId, edits).then(setView, (e) =>
      setMessage({ text: String(e), error: true }),
    );
  }, [accountId, edits]);

  // Edits change on every slider step: wait a moment before asking for the difference
  useEffect(() => {
    const id = window.setTimeout(refresh, 300);
    return () => window.clearTimeout(id);
  }, [refresh, status?.lastGenerated, values]);

  if (!view) return null;

  const pending = editCount(edits);
  const active = view.profiles.find((p) => p.id === view.active);
  const dirty = pending > 0 || view.activeChanges > 0;
  const nameOf = (id: string) => view.profiles.find((p) => p.id === id)?.name ?? id;

  const run = async (action: () => Promise<string | null>) => {
    setBusy(true);
    setMessage(null);
    setHint(null);
    try {
      const text = await action();
      if (text) setMessage({ text, error: false });
      setMode(null);
      setName("");
    } catch (e) {
      setMessage({ text: String(e), error: true });
    } finally {
      setBusy(false);
      refresh();
    }
  };

  const switchTo = (id: string) =>
    run(async () => {
      const next = await profileEdits(accountId, id);
      if (editCount(next) === 0) {
        // Matches the written files: it simply becomes the active profile
        discardEdits();
        return null;
      }
      replaceEdits(next, id);
      setReviewOpen(true);
      return t("profiles.loaded", { name: nameOf(id), count: editCount(next) });
    });

  const saveActiveAndSwitch = (id: string) =>
    run(async () => {
      if (active) await saveProfile(accountId, edits, active.id);
      return null;
    }).then(() => switchTo(id));

  const clickProfile = (id: string) => {
    // Same answer on every click of the active profile when nothing differs from it
    if (id === view.active && !dirty) {
      setMode(null);
      setMessage({ text: t("profiles.alreadyActive", { name: nameOf(id) }), error: false });
      setHint(Date.now());
      return;
    }
    setMessage(null);
    if (dirty) setMode({ kind: "switch", id });
    else switchTo(id);
  };

  const confirmNew = () =>
    run(async () => {
      const p = await createProfile(accountId, edits, name);
      return t(pending > 0 ? "profiles.createdPending" : "profiles.created", { name: p.name });
    });

  const confirmRename = (id: string) =>
    run(async () => {
      const p = await renameProfile(id, name);
      return t("profiles.renamed", { name: p.name });
    });

  const confirmDuplicate = (id: string) =>
    run(async () => {
      const p = await duplicateProfile(id, name);
      return t("profiles.duplicated", { name: p.name, source: nameOf(id) });
    });

  const confirmDelete = (id: string) =>
    run(async () => {
      const old = nameOf(id);
      await deleteProfile(id);
      return t("profiles.deleted", { name: old });
    });

  const saveActive = () =>
    run(async () => {
      if (!active) return null;
      await saveProfile(accountId, edits, active.id);
      return t(pending > 0 ? "profiles.savedPending" : "profiles.saved", { name: active.name });
    });

  const nameInput = (onConfirm: () => void) => (
    <span className="flex items-center gap-1">
      <Input
        autoFocus
        className="h-7 w-44"
        maxLength={40}
        value={name}
        placeholder={t("profiles.namePlaceholder")}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && name.trim()) onConfirm();
          if (e.key === "Escape") setMode(null);
        }}
      />
      <Button
        size="sm"
        className="h-7"
        disabled={!name.trim() || busy}
        onClick={onConfirm}
        aria-label={t("profiles.ok")}
      >
        <Check className="size-3.5" />
      </Button>
      <Button
        size="sm"
        variant="ghost"
        className="h-7"
        onClick={() => setMode(null)}
        aria-label={t("write.cancel")}
      >
        <X className="size-3.5" />
      </Button>
    </span>
  );

  return (
    <div className="space-y-2 rounded-md border p-2 text-sm">
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="mr-1 font-medium">{t("profiles.title")}</span>
        {view.profiles.length === 0 && (
          <span className="text-muted-foreground">{t("profiles.none")}</span>
        )}
        {view.profiles.map((p) => {
          const isActive = p.id === view.active;
          if (mode?.kind === "rename" && mode.id === p.id) {
            return <span key={p.id}>{nameInput(() => confirmRename(p.id))}</span>;
          }
          return (
            <span key={p.id} className="group flex items-center">
              <Button
                size="sm"
                className="h-7"
                variant={isActive ? "default" : "outline"}
                disabled={busy}
                title={
                  isActive && dirty
                    ? t("profiles.activeDirty", { count: pending + view.activeChanges })
                    : isActive
                      ? t("profiles.active")
                      : t("profiles.switchHint", { updated: p.updated })
                }
                onClick={() => clickProfile(p.id)}
              >
                {p.name}
                {isActive && dirty && <span aria-hidden>•</span>}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                className="h-7 px-1.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                title={t("profiles.rename")}
                aria-label={t("profiles.rename")}
                onClick={() => {
                  setMode({ kind: "rename", id: p.id });
                  setName(p.name);
                }}
              >
                <Pencil className="size-3" />
              </Button>
              <Button
                size="sm"
                variant="ghost"
                className="h-7 px-1.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                disabled={view.profiles.length >= view.max}
                title={
                  view.profiles.length >= view.max
                    ? t("profiles.full", { max: view.max })
                    : t("profiles.duplicate")
                }
                aria-label={t("profiles.duplicate")}
                onClick={() => {
                  setMode({ kind: "duplicate", id: p.id });
                  setName(t("profiles.copyName", { name: p.name }).slice(0, 40));
                }}
              >
                <Copy className="size-3" />
              </Button>
              <Button
                size="sm"
                variant="ghost"
                className="h-7 px-1.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                title={t("profiles.delete")}
                aria-label={t("profiles.delete")}
                onClick={() => setMode({ kind: "delete", id: p.id })}
              >
                <Trash2 className="size-3" />
              </Button>
              {mode?.kind === "duplicate" && mode.id === p.id && (
                <span className="ml-1">{nameInput(() => confirmDuplicate(p.id))}</span>
              )}
            </span>
          );
        })}
        <span className="ml-auto flex items-center gap-1.5">
          {active && dirty && (
            <Button
              size="sm"
              variant="outline"
              className="h-7"
              disabled={busy}
              onClick={saveActive}
            >
              <Save className="size-3.5" />
              {t("profiles.save", { name: active.name })}
            </Button>
          )}
          {mode?.kind === "new" ? (
            nameInput(confirmNew)
          ) : (
            <Button
              size="sm"
              variant="ghost"
              className="h-7"
              disabled={busy || view.profiles.length >= view.max}
              title={
                view.profiles.length >= view.max ? t("profiles.full", { max: view.max }) : undefined
              }
              onClick={() => {
                setMode({ kind: "new" });
                setName("");
              }}
            >
              <Plus className="size-3.5" />
              {t("profiles.new")}
            </Button>
          )}
        </span>
      </div>

      {mode?.kind === "switch" && (
        <div className="flex flex-wrap items-center gap-2 rounded-md border border-amber-500/50 p-2">
          <span>
            {active
              ? t("profiles.unsaved", {
                  name: active.name,
                  count: pending + view.activeChanges,
                  target: nameOf(mode.id),
                })
              : t("profiles.unsavedNoProfile", { count: pending, target: nameOf(mode.id) })}
          </span>
          {active && mode.id !== active.id && (
            <Button
              size="sm"
              className="h-7"
              disabled={busy}
              onClick={() => saveActiveAndSwitch(mode.id)}
            >
              {t("profiles.saveAndSwitch", { name: active.name })}
            </Button>
          )}
          <Button
            size="sm"
            variant="outline"
            className="h-7"
            disabled={busy}
            onClick={() => switchTo(mode.id)}
          >
            {mode.id === view.active ? t("profiles.revert") : t("profiles.switchAnyway")}
          </Button>
          <Button size="sm" variant="ghost" className="h-7" onClick={() => setMode(null)}>
            {t("write.cancel")}
          </Button>
        </div>
      )}

      {mode?.kind === "delete" && (
        <div className="flex flex-wrap items-center gap-2 rounded-md border border-destructive/50 p-2">
          <span>{t("profiles.confirmDelete", { name: nameOf(mode.id) })}</span>
          <Button
            size="sm"
            variant="destructive"
            className="h-7"
            disabled={busy}
            onClick={() => confirmDelete(mode.id)}
          >
            {t("profiles.delete")}
          </Button>
          <Button size="sm" variant="ghost" className="h-7" onClick={() => setMode(null)}>
            {t("write.cancel")}
          </Button>
        </div>
      )}

      {message && (
        <p className={message.error ? "text-destructive" : "text-xs text-muted-foreground"}>
          {message.text}
        </p>
      )}
    </div>
  );
}
