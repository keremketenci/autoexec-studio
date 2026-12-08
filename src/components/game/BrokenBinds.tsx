import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useGameData } from "@/components/game/GameData";

/** A bind command that contains another `bind`: usually several binds typed on one line. */
function looksBroken(command: string): boolean {
  return /(^|[;\s])(bind|unbind)\s/i.test(command);
}

const clean = (s: string) => s.trim().replace(/^"|"$/g, "").replace(/;\s*$/, "").trim();

/**
 * Splits `slot1; css_1 bind 2 slot2; css_2 bind 3 ...` back into the binds that were meant:
 * `1 = slot1; css_1`, `2 = slot2; css_2`, ... Null when the command does not split cleanly.
 */
export function splitBinds(key: string, command: string): [string, string][] | null {
  if (/(^|[;\s])unbind\s/i.test(command)) return null;
  const parts = command.split(/;?\s*\bbind\s+/i);
  const out: [string, string][] = [[key, clean(parts[0])]];
  for (const part of parts.slice(1)) {
    const m = /^("[^"]+"|\S+)\s+(.+)$/.exec(part.trim());
    if (!m) return null;
    out.push([clean(m[1]), clean(m[2])]);
  }
  if (out.some(([k, c]) => !k || !c || /["\n\r]/.test(c))) return null;
  return out;
}

// Binds whose command swallowed other bind commands: split them back, or reset to the default.
export function BrokenBinds() {
  const { t } = useTranslation();
  const { values, setBind } = useGameData();
  if (!values) return null;
  const stock = values.account.stockBindings.keys;
  const broken = values.bindings.keys.filter(([, command]) => looksBroken(command));
  if (broken.length === 0) return null;

  return (
    <section className="space-y-2 text-sm">
      <h2 className="text-base font-semibold">{t("broken.title")}</h2>
      <p className="text-muted-foreground">{t("broken.description")}</p>
      <ul className="divide-y rounded-md border">
        {broken.map(([key, command]) => {
          const def = stock.find(([k]) => k.toLowerCase() === key.toLowerCase())?.[1] ?? "";
          const split = splitBinds(key, command);
          return (
            <li key={key} className="space-y-2 p-2 text-xs">
              <div className="font-mono break-all">
                <span className="font-semibold">bind {key}</span> {command}
              </div>
              {split && split.length > 1 && (
                <div className="space-y-1">
                  <div className="text-muted-foreground">{t("broken.splitInto")}</div>
                  <ul className="pl-4 font-mono">
                    {split.map(([k, c]) => (
                      <li key={k}>
                        bind {k} "{c}"
                      </li>
                    ))}
                  </ul>
                </div>
              )}
              <div className="flex flex-wrap gap-2">
                {split && split.length > 1 && (
                  <Button
                    size="sm"
                    variant="outline"
                    className="h-6"
                    onClick={() => split.forEach(([k, c]) => setBind(k, c))}
                  >
                    {t("broken.split", { count: split.length })}
                  </Button>
                )}
                <Button size="sm" variant="ghost" className="h-6" onClick={() => setBind(key, def)}>
                  {def ? t("broken.reset", { command: def }) : t("broken.unbind")}
                </Button>
              </div>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
