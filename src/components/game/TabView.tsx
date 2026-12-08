import { useTranslation } from "react-i18next";
import { ControlRow } from "@/components/game/ControlRow";
import { CrosshairPanel } from "@/components/game/CrosshairPanel";
import { isMusicSection, MusicSection } from "@/components/game/MusicSection";
import { hasKeyBinders, OtherBinds } from "@/components/game/OtherBinds";
import { ResetDefaults } from "@/components/game/ResetDefaults";
import { useGameData } from "@/components/game/GameData";
import type { Control, Section, Tab } from "@/lib/schema";
import { groupLabels } from "@/lib/values";

// One game tab: a jump list of its sections, then each section with its rows.
export function TabView({ tab }: { tab: Tab }) {
  const { t } = useTranslation();
  const { text } = useGameData();
  const anchor = (s: Section) => `section-${s.id.replace(/[^a-zA-Z0-9_-]/g, "_")}`;

  return (
    <div className="grid gap-6 lg:grid-cols-[12rem_minmax(0,1fr)]">
      <nav className="hidden lg:block">
        <ul className="sticky top-4 space-y-1 text-sm">
          {tab.sections.map((s) => (
            <li key={s.id}>
              <a
                href={`#${anchor(s)}`}
                className="block rounded px-2 py-1 text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                {text(s.label) || t("menu.general")}
              </a>
            </li>
          ))}
          {hasKeyBinders(tab) && (
            <li>
              <a
                href="#section-other-binds"
                className="block rounded px-2 py-1 text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                {t("otherBinds.title")}
              </a>
            </li>
          )}
        </ul>
      </nav>
      <div className="space-y-8">
        <ResetDefaults tab={tab} />
        {hasCrosshair(tab) && <CrosshairPanel />}
        {tab.sections.map((s) => (
          <SectionView key={s.id} section={s} id={anchor(s)} />
        ))}
        {hasKeyBinders(tab) && <OtherBinds />}
      </div>
    </div>
  );
}

function SectionView({ section, id }: { section: Section; id: string }) {
  const { t } = useTranslation();
  const { text } = useGameData();
  const groups = groupLabels(section);
  let lastGroup: string | undefined;

  return (
    <section id={id} className="scroll-mt-4">
      <h3 className="mb-2 border-b pb-1 text-sm font-semibold uppercase tracking-wide">
        {text(section.label) || t("menu.general")}
      </h3>
      {isMusicSection(section) ? (
        <MusicSection section={section} />
      ) : (
        <div>
          {mergeDuplicates(section.controls).map((c) => {
            const heading =
              c.group && c.group !== lastGroup ? (
                <div className="pt-3 text-xs font-medium text-muted-foreground">
                  {text(groups.get(c.group)) || c.group}
                </div>
              ) : null;
            lastGroup = c.group;
            return (
              <div key={c.id}>
                {heading}
                <ControlRow control={c} />
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}

/**
 * The game sometimes has two sliders for one convar and shows one of them depending on another
 * setting (crosshair gap: -10..128 for classic styles, 0..128 otherwise). Show one row with the
 * widest range.
 */
function mergeDuplicates(controls: Control[]): Control[] {
  const out: Control[] = [];
  const byConvar = new Map<string, number>();
  for (const c of controls) {
    const key = c.kind === "slider" ? c.convar : undefined;
    const i = key === undefined ? undefined : byConvar.get(key);
    if (i === undefined) {
      if (key !== undefined) byConvar.set(key, out.length);
      out.push(c);
      continue;
    }
    const first = out[i];
    out[i] = {
      ...first,
      min: Math.min(first.min ?? 0, c.min ?? 0),
      max: Math.max(first.max ?? 1, c.max ?? 1),
    };
  }
  return out;
}

/** The crosshair tab: the one with the crosshair style setting. */
function hasCrosshair(tab: Tab): boolean {
  return tab.sections.some((s) => s.controls.some((c) => c.convar === "cl_crosshairstyle"));
}
