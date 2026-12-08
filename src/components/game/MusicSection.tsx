import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shadcn/ui/select";
import { ControlRow } from "@/components/game/ControlRow";
import { useGameData } from "@/components/game/GameData";
import type { Control, Section } from "@/lib/schema";
import { convarValue, sameValue } from "@/lib/values";

export const MUSIC_MODE_CONVAR = "snd_music_settings_mode";

/**
 * Panel per `snd_music_settings_mode` value, as in the game's `k_MusicModePanelIds`
 * (settingsmenu_audiosettings.vts); the slider groups carry these ids.
 */
const MODE_GROUPS = [
  "SettingsMusicModeCompetitive",
  "SettingsMusicModeCasual",
  "SettingsMusicModeArmsRace",
  "SettingsMusicModeDeathmatch",
  "SettingsMusicModeRush",
];

export function isMusicSection(section: Section): boolean {
  return section.controls.some((c) => c.convar === MUSIC_MODE_CONVAR);
}

/**
 * Music volumes like the game menu: a game mode list shows that mode's sliders, and a button
 * copies them to all other modes (the game only offers this for Competitive). The list only
 * changes the view; it is not a setting the app writes.
 */
export function MusicSection({ section }: { section: Section }) {
  const { t } = useTranslation();
  const { text, values, setConvar } = useGameData();
  const saved = values ? convarValue(values, MUSIC_MODE_CONVAR) : undefined;
  const [mode, setMode] = useState(() => {
    const n = Number(saved ?? 0);
    return Number.isInteger(n) && n >= 0 && n < MODE_GROUPS.length ? n : 0;
  });
  const [message, setMessage] = useState<string | null>(null);

  const modeControl = section.controls.find((c) => c.convar === MUSIC_MODE_CONVAR)!;
  const groupOf = (i: number) => section.controls.filter((c) => c.group === MODE_GROUPS[i]);
  const active = groupOf(mode);
  const modeLabel = (i: number) => {
    const option = modeControl.options?.find((o) => o.value === String(i));
    return text(option?.label) || String(i);
  };

  const applyToAll = () => {
    if (!values) return;
    let changed = 0;
    active.forEach((source, index) => {
      const value = convarValue(values, source.convar);
      if (value === undefined) return;
      MODE_GROUPS.forEach((_, other) => {
        if (other === mode) return;
        // Same slider of the other mode: same position and label
        const target = groupOf(other)[index];
        if (!target?.convar || target.label !== source.label) return;
        const now = convarValue(values, target.convar);
        if (now !== undefined && sameValue(now, value)) return;
        setConvar(target.convar, value);
        changed++;
      });
    });
    setMessage(t("music.applied", { mode: modeLabel(mode), count: changed }));
  };

  const rows: Control[] = section.controls.filter(
    (c) => !c.group || !MODE_GROUPS.includes(c.group) || c.group === MODE_GROUPS[mode],
  );

  return (
    <div>
      {rows.map((c) => {
        if (c.convar !== MUSIC_MODE_CONVAR) return <ControlRow key={c.id} control={c} />;
        return (
          <div key={c.id} className="space-y-2 border-b py-3">
            <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] items-center gap-4">
              <div className="text-sm">{text(c.label)}</div>
              <Select
                value={String(mode)}
                onValueChange={(v) => {
                  setMode(Number(v));
                  setMessage(null);
                }}
              >
                <SelectTrigger className="w-full max-w-72">
                  <SelectValue>{modeLabel(mode)}</SelectValue>
                </SelectTrigger>
                <SelectContent>
                  {MODE_GROUPS.map((_, i) => (
                    <SelectItem key={i} value={String(i)}>
                      {modeLabel(i)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] items-center gap-4">
              <span className="text-xs text-muted-foreground">{message}</span>
              <Button
                size="sm"
                variant="outline"
                className="h-7 justify-self-start"
                onClick={applyToAll}
              >
                {t("music.applyToAll", { mode: modeLabel(mode) })}
              </Button>
            </div>
          </div>
        );
      })}
    </div>
  );
}
