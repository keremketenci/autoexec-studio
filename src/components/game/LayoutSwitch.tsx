import { Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/shadcn/ui/tooltip";
import { useGameData } from "@/components/game/GameData";
import { fileLayout, type Layout } from "@/lib/state";

const LAYOUTS: Layout[] = ["modules", "single"];

/**
 * Status bar: separate module files or everything in one autoexec.cfg. A click only makes it a
 * pending change; the files change with the next write (review and backup first). With one
 * file, the files of the other layout can be deleted the same way.
 */
export function LayoutSwitch() {
  const { t } = useTranslation();
  const { values, edits, setLayout, setRemoveLeftover } = useGameData();
  if (!values) return null;
  const layout = fileLayout(values.account, edits);
  const leftover = values.account.desired.cfg.leftover ?? [];

  return (
    <span className="flex items-center gap-1.5">
      <Tooltip>
        <TooltipTrigger render={<span className="text-muted-foreground" />}>
          {t("status.layout.label")}:
        </TooltipTrigger>
        <TooltipContent className="max-w-80">{t("status.layout.hint")}</TooltipContent>
      </Tooltip>
      <span className="inline-flex rounded-md border p-0.5">
        {LAYOUTS.map((l) => (
          <Button
            key={l}
            size="sm"
            variant={layout === l ? "default" : "ghost"}
            className="h-6 px-2 text-xs"
            aria-pressed={layout === l}
            onClick={() => setLayout(l)}
          >
            {t(`status.layout.${l}`)}
          </Button>
        ))}
      </span>
      {layout === "single" && leftover.length > 0 && (
        <Tooltip>
          <TooltipTrigger
            render={
              <Button
                size="sm"
                variant={edits.removeLeftover ? "destructive" : "ghost"}
                className="h-6 px-2 text-xs"
                aria-pressed={!!edits.removeLeftover}
                onClick={() => setRemoveLeftover(!edits.removeLeftover)}
              />
            }
          >
            <Trash2 className="size-3.5" />
            {edits.removeLeftover
              ? t("status.layout.leftoverOn", { count: leftover.length })
              : t("status.layout.leftover", { count: leftover.length })}
          </TooltipTrigger>
          <TooltipContent className="max-w-96">
            {t("status.layout.leftoverHint")}
            <ul className="mt-1 list-disc pl-4">
              {leftover.map((f) => (
                <li key={f}>{f}</li>
              ))}
            </ul>
          </TooltipContent>
        </Tooltip>
      )}
    </span>
  );
}
