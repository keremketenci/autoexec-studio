import { useCallback, useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Check, Pencil, RefreshCw, Trash2, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import { Switch } from "@/shadcn/ui/switch";
import { useGameData } from "@/components/game/GameData";
import { crosshairValues, Preview } from "@/components/game/CrosshairPreview";
import {
  addCrosshair,
  crosshairCycle,
  crosshairDecode,
  deleteCrosshair,
  listCrosshairs,
  renameCrosshair,
  reorderCrosshairs,
  updateCrosshair,
  type Crosshair,
  type CrosshairList as List,
} from "@/lib/state";
import { sameValue } from "@/lib/values";

type Message = { text: string; error: boolean };

function matches(item: Crosshair, current: Record<string, string>): boolean {
  return item.values.every(([name, value]) => {
    const now = current[name.toLowerCase()];
    return now !== undefined && sameValue(now, value);
  });
}

/**
 * The app's crosshair list (shared by all profiles): load a crosshair into the pending edits,
 * save the current one, and tick the ones the cycle key steps through (in list order). The
 * selection is a pending edit like any other setting and is written with the cfg files.
 */
export function CrosshairList({ background }: { background: string }) {
  const { t } = useTranslation();
  const { values, setConvar, setCrosshairCycle } = useGameData();
  const [list, setList] = useState<List | null>(null);
  const [name, setName] = useState("");
  const [code, setCode] = useState("");
  const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [message, setMessage] = useState<Message | null>(null);

  const refresh = useCallback(async () => {
    try {
      setList(await listCrosshairs());
    } catch (e) {
      setMessage({ text: String(e), error: true });
    }
  }, []);
  useEffect(() => {
    void refresh();
  }, [refresh]);

  if (!values || !list) return null;
  const items = list.items;
  const current = crosshairValues(values);
  const cycle = crosshairCycle(values.account, values.edits).filter((id) =>
    items.some((c) => c.id === id),
  );
  const written = values.account.desired.crosshairCycle ?? [];
  const inCycle = (id: string) => cycle.includes(id);
  /** Cycle in list order, from a set of ids. */
  const ordered = (list: Crosshair[], ids: string[]) =>
    list.filter((c) => ids.includes(c.id)).map((c) => c.id);

  const run = async (action: () => Promise<Message | null>) => {
    setMessage(null);
    try {
      setMessage(await action());
    } catch (e) {
      setMessage({ text: String(e), error: true });
    }
    await refresh();
  };

  const add = () =>
    run(async () => {
      const base = Object.entries(current) as [string, string][];
      let fromCode: [string, string][] = [];
      if (code.trim()) fromCode = await crosshairDecode(code.trim());
      const merged = new Map(base);
      for (const [n, v] of fromCode) merged.set(n.toLowerCase(), v);
      const label = name.trim() || t("crosshairList.defaultName", { n: items.length + 1 });
      await addCrosshair(label, [...merged]);
      setName("");
      setCode("");
      return { text: t("crosshairList.added", { name: label }), error: false };
    });

  const load = (item: Crosshair) => {
    let changed = 0;
    for (const [n, v] of item.values) {
      const now = current[n.toLowerCase()];
      if (now !== undefined && sameValue(now, v)) continue;
      setConvar(n, v);
      changed++;
    }
    setMessage({
      text: changed
        ? t("crosshairList.loaded", { name: item.name, count: changed })
        : t("crosshairList.loadedSame", { name: item.name }),
      error: false,
    });
  };

  /** The written cycle files show this item: they need writing again. */
  const touchCycle = (id: string, next = cycle) => {
    if (written.includes(id) || cycle.includes(id)) setCrosshairCycle(next, true);
  };

  const update = (item: Crosshair) =>
    run(async () => {
      await updateCrosshair(item.id, Object.entries(current) as [string, string][]);
      touchCycle(item.id);
      return { text: t("crosshairList.updated", { name: item.name }), error: false };
    });

  const rename = () =>
    run(async () => {
      if (!renaming) return null;
      const r = await renameCrosshair(renaming.id, renaming.name);
      setRenaming(null);
      touchCycle(r.id);
      return null;
    });

  const remove = (item: Crosshair) =>
    run(async () => {
      await deleteCrosshair(item.id);
      setConfirmDelete(null);
      touchCycle(
        item.id,
        cycle.filter((id) => id !== item.id),
      );
      return { text: t("crosshairList.deleted", { name: item.name }), error: false };
    });

  const move = (index: number, by: -1 | 1) =>
    run(async () => {
      const ids = items.map((c) => c.id);
      [ids[index], ids[index + by]] = [ids[index + by], ids[index]];
      const next = await reorderCrosshairs(ids);
      const nextCycle = ordered(next, cycle);
      if (nextCycle.join(" ") !== cycle.join(" ")) setCrosshairCycle(nextCycle);
      return null;
    });

  const toggle = (id: string, on: boolean) =>
    setCrosshairCycle(ordered(items, on ? [...cycle, id] : cycle.filter((c) => c !== id)));

  return (
    <section className="mb-8 space-y-3 rounded-md border p-4 text-sm">
      <div>
        <div className="font-medium">{t("crosshairList.title")}</div>
        <p className="text-xs text-muted-foreground">{t("crosshairList.hint")}</p>
      </div>

      {list.outdated && !values.edits.crosshairCycle && (
        <div className="flex flex-wrap items-center gap-2 rounded-md border border-amber-500/50 px-3 py-2 text-xs">
          <span>{t("crosshairList.outdated")}</span>
          <Button
            size="sm"
            variant="outline"
            className="h-7"
            onClick={() => setCrosshairCycle(cycle, true)}
          >
            {t("crosshairList.outdatedFix")}
          </Button>
        </div>
      )}

      {items.length === 0 && (
        <p className="text-xs text-muted-foreground">{t("crosshairList.empty")}</p>
      )}
      <ul className="divide-y rounded-md border">
        {items.map((item, i) => {
          const isCurrent = matches(item, current);
          const step = cycle.indexOf(item.id);
          return (
            <li key={item.id} className="flex flex-wrap items-center gap-3 px-3 py-2">
              <Preview
                values={Object.fromEntries(item.values.map(([n, v]) => [n.toLowerCase(), v]))}
                background={background}
                small
              />
              <div className="min-w-40 flex-1">
                {renaming?.id === item.id ? (
                  <div className="flex items-center gap-1">
                    <Input
                      autoFocus
                      value={renaming.name}
                      maxLength={40}
                      className="h-7"
                      onChange={(e) => setRenaming({ id: item.id, name: e.target.value })}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void rename();
                        if (e.key === "Escape") setRenaming(null);
                      }}
                    />
                    <Button
                      size="icon"
                      variant="ghost"
                      className="size-7"
                      aria-label={t("crosshairList.rename")}
                      onClick={() => void rename()}
                    >
                      <Check className="size-3.5" />
                    </Button>
                    <Button
                      size="icon"
                      variant="ghost"
                      className="size-7"
                      aria-label={t("crosshairList.cancel")}
                      onClick={() => setRenaming(null)}
                    >
                      <X className="size-3.5" />
                    </Button>
                  </div>
                ) : (
                  <div className="font-medium">{item.name}</div>
                )}
                <div className="text-xs text-muted-foreground">
                  {isCurrent ? t("crosshairList.current") : null}
                  {isCurrent && step >= 0 ? " · " : null}
                  {step >= 0 ? t("crosshairList.step", { n: step + 1, of: cycle.length }) : null}
                </div>
              </div>
              <label className="flex items-center gap-2 text-xs">
                <Switch checked={inCycle(item.id)} onCheckedChange={(on) => toggle(item.id, on)} />
                {t("crosshairList.inCycle")}
              </label>
              <div className="flex items-center gap-1">
                <Button
                  size="sm"
                  variant="outline"
                  className="h-7"
                  disabled={isCurrent}
                  onClick={() => load(item)}
                >
                  {t("crosshairList.load")}
                </Button>
                <Button
                  size="icon"
                  variant="ghost"
                  className="size-7"
                  disabled={isCurrent}
                  title={t("crosshairList.update")}
                  aria-label={t("crosshairList.update")}
                  onClick={() => void update(item)}
                >
                  <RefreshCw className="size-3.5" />
                </Button>
                <Button
                  size="icon"
                  variant="ghost"
                  className="size-7"
                  title={t("crosshairList.rename")}
                  aria-label={t("crosshairList.rename")}
                  onClick={() => setRenaming({ id: item.id, name: item.name })}
                >
                  <Pencil className="size-3.5" />
                </Button>
                <Button
                  size="icon"
                  variant="ghost"
                  className="size-7"
                  disabled={i === 0}
                  title={t("crosshairList.up")}
                  aria-label={t("crosshairList.up")}
                  onClick={() => void move(i, -1)}
                >
                  <ArrowUp className="size-3.5" />
                </Button>
                <Button
                  size="icon"
                  variant="ghost"
                  className="size-7"
                  disabled={i === items.length - 1}
                  title={t("crosshairList.down")}
                  aria-label={t("crosshairList.down")}
                  onClick={() => void move(i, 1)}
                >
                  <ArrowDown className="size-3.5" />
                </Button>
                {confirmDelete === item.id ? (
                  <Button
                    size="sm"
                    variant="destructive"
                    className="h-7"
                    onClick={() => void remove(item)}
                  >
                    {t("crosshairList.confirmDelete")}
                  </Button>
                ) : (
                  <Button
                    size="icon"
                    variant="ghost"
                    className="size-7"
                    title={t("crosshairList.delete")}
                    aria-label={t("crosshairList.delete")}
                    onClick={() => setConfirmDelete(item.id)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                )}
              </div>
            </li>
          );
        })}
      </ul>

      <div className="flex flex-wrap items-center gap-2">
        <Input
          value={name}
          maxLength={40}
          placeholder={t("crosshairList.defaultName", { n: items.length + 1 })}
          className="h-8 w-48"
          onChange={(e) => setName(e.target.value)}
        />
        <Input
          value={code}
          placeholder={t("crosshairList.codePlaceholder")}
          className="h-8 min-w-48 flex-1 font-mono text-xs"
          onChange={(e) => setCode(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && void add()}
        />
        <Button
          size="sm"
          variant="outline"
          className="h-8"
          disabled={items.length >= list.max}
          onClick={() => void add()}
        >
          {code.trim() ? t("crosshairList.addCode") : t("crosshairList.addCurrent")}
        </Button>
      </div>
      {message && (
        <p className={message.error ? "text-xs text-destructive" : "text-xs text-muted-foreground"}>
          {message.text}
        </p>
      )}
    </section>
  );
}
