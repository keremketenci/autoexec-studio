import { useTranslation } from "react-i18next";
import { useGameData } from "@/components/game/GameData";
import { DefaultKeys, KeyBinder } from "@/components/game/KeyBinder";
import type { Control, Tab } from "@/lib/schema";

/**
 * Useful commands the game binds but does not show in its settings menu (only "Call Vote" is in
 * the menu; voting yes / no is F1 / F2 by default). Label keys are under `otherBinds.actions`.
 */
const KNOWN: [command: string, label: string][] = [
  ["vote option1", "voteYes"],
  ["vote option2", "voteNo"],
  ["+cl_show_team_equipment", "teamEquipment"],
  ["toggleradarscale", "radarZoom"],
  ["jpeg", "screenshot"],
  ["buyammo1", "buyAmmo1"],
  ["buyammo2", "buyAmmo2"],
  ["sellbackall", "sellBack"],
  ["cancelselect", "cancelSelect"],
  ["cs_quit_prompt", "quitPrompt"],
];

/** Commands with their own place elsewhere in the app. */
const ELSEWHERE = ["nextcross"];

/** The tab with the game's key binders. */
export function hasKeyBinders(tab: Tab): boolean {
  return tab.sections.some((s) => s.controls.some((c) => c.kind === "keyBinder"));
}

const norm = (command: string) => command.trim().toLowerCase();

/**
 * Key bindings outside the game menu: the known useful ones (always listed, so they can be set
 * even when unbound) and every other single command that is bound now or by default.
 */
export function OtherBinds() {
  const { t } = useTranslation();
  const { loaded, values } = useGameData();
  if (!loaded || !values) return null;

  const inMenu = new Set<string>();
  for (const tab of loaded.schema.tabs)
    for (const section of tab.sections)
      for (const c of section.controls)
        if (c.kind === "keyBinder" && c.bind) inMenu.add(norm(c.bind));

  const known = KNOWN.filter(([command]) => !inMenu.has(norm(command)));
  const listed = new Set([...known.map(([c]) => norm(c)), ...inMenu, ...ELSEWHERE]);
  const extra = new Map<string, string>();
  for (const [, command] of [...values.bindings.keys, ...values.account.stockBindings.keys]) {
    const key = norm(command);
    // Multi-command binds belong to Advanced > Broken binds
    if (!key || key.includes(";") || listed.has(key) || extra.has(key)) continue;
    extra.set(key, command.trim());
  }

  const rows: { command: string; label: string | null }[] = [
    ...known.map(([command, label]) => ({
      command,
      label: t(`otherBinds.actions.${label}`),
    })),
    ...[...extra.values()].sort().map((command) => ({ command, label: null })),
  ];
  if (rows.length === 0) return null;

  return (
    <section id="section-other-binds" className="scroll-mt-4">
      <h3 className="mb-1 border-b pb-1 text-sm font-semibold uppercase tracking-wide">
        {t("otherBinds.title")}
      </h3>
      <p className="mb-2 text-xs text-muted-foreground">{t("otherBinds.hint")}</p>
      <div>
        {rows.map(({ command, label }) => {
          const control: Control = {
            id: `other/${command}`,
            kind: "keyBinder",
            bind: command,
            target: { type: "cfg", module: "binds" },
          };
          return (
            <div
              key={command}
              className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] items-center gap-4 border-b py-2 last:border-b-0"
            >
              <div className="min-w-0">
                <div>{label ?? command}</div>
                <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
                  <code>{command}</code>
                  <DefaultKeys control={control} values={values} />
                </div>
              </div>
              <div className="min-w-0">
                <KeyBinder control={control} values={values} />
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
