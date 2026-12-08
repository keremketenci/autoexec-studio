import { useEffect, useState, type ReactNode } from "react";
import { Info, RotateCcw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/shadcn/ui/badge";
import { Button } from "@/shadcn/ui/button";
import { Input } from "@/shadcn/ui/input";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from "@/shadcn/ui/select";
import { Slider } from "@/shadcn/ui/slider";
import { Switch } from "@/shadcn/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/shadcn/ui/tooltip";
import { useGameData } from "@/components/game/GameData";
import { DefaultKeys, KeyBinder } from "@/components/game/KeyBinder";
import type { Control } from "@/lib/schema";
import { refreshRatesFor, resolutionsFor, useDisplays } from "@/lib/displays";
import {
  controlConvars,
  convarValue,
  currentOption,
  formatSlider,
  isEdited,
  keysFor,
  normalize,
  plainText,
  rawValue,
  sliderPosition,
  sameValue,
  stepOf,
  validateValue,
  valueAtPosition,
  type Values,
} from "@/lib/values";

/** Controls whose value the app can write (cfg modules and cs2_video.txt). */
function isEditable(control: Control): boolean {
  return control.target.type !== "unsupported" && !control.disabled;
}

// One setting, shown like the game menu row: label on the left, control on the right.
export function ControlRow({ control, breadcrumb }: { control: Control; breadcrumb?: string }) {
  const { t } = useTranslation();
  const { text, values, setConvar, setAnalog, setBind, setVideo } = useGameData();
  const name =
    control.convar ??
    control.bind ??
    (control.axis ? `${control.axis} (analog)` : undefined) ??
    control.convars?.[0]?.replace(/_r$/, "_*") ??
    control.videoKeys?.join(", ");
  const edited = values ? isEdited(control, values) : false;
  // Menu actions without any key stand out, like a warning
  const unboundBind =
    control.kind === "keyBinder" &&
    !!values &&
    (() => {
      const { exact, partial } = keysFor(control.bind ?? "", values);
      return exact.length === 0 && partial.length === 0;
    })();

  const revert = () => {
    if (control.kind === "analogBindDropdown" && control.axis) setAnalog(control.axis, null);
    for (const c of controlConvars(control)) setConvar(c, null);
    for (const k of control.videoKeys ?? []) setVideo(k, null);
    if (control.kind === "keyBinder" && values) {
      const action = control.bind?.toLowerCase();
      for (const [key, command] of Object.entries(values.edits.binds)) {
        const before = values.account.desired.bindings.keys.find(
          ([k]) => k.toLowerCase() === key.toLowerCase(),
        )?.[1];
        if (command.toLowerCase() === action || before?.toLowerCase() === action) {
          setBind(key, null);
        }
      }
    }
  };

  return (
    <div
      className={
        "grid grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] items-center gap-4 border-b py-2 last:border-b-0 " +
        (edited
          ? "-ml-3 border-l-2 border-l-primary pl-[calc(0.75rem-2px)]"
          : unboundBind
            ? "-ml-3 border-l-2 border-l-amber-500 bg-amber-500/5 pl-[calc(0.75rem-2px)]"
            : "")
      }
    >
      <div className="min-w-0">
        {breadcrumb && <div className="text-xs text-muted-foreground">{breadcrumb}</div>}
        <div className="flex items-center gap-1.5">
          <span className="whitespace-pre-line">{text(control.label) || control.id}</span>
          {control.tooltip && (
            <Tooltip>
              <TooltipTrigger
                render={<span className="inline-flex text-muted-foreground" />}
                aria-label={t("menu.info")}
              >
                <Info className="size-3.5" />
              </TooltipTrigger>
              <TooltipContent className="whitespace-pre-line">
                {plainText(text(control.tooltip))}
              </TooltipContent>
            </Tooltip>
          )}
          {edited && (
            <Button
              variant="ghost"
              size="icon"
              className="size-6"
              aria-label={t("edit.revert")}
              title={t("edit.revert")}
              onClick={revert}
            >
              <RotateCcw className="size-3.5" />
            </Button>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
          {name && <code>{name}</code>}
          <TargetBadge control={control} />
          {values && <OriginBadges control={control} values={values} />}
          {control.default !== undefined && values && (
            <DefaultValue control={control} values={values} />
          )}
          {control.kind === "keyBinder" && values && (
            <DefaultKeys control={control} values={values} />
          )}
        </div>
      </div>
      <div className="min-w-0">
        {values ? <ControlValue control={control} values={values} /> : null}
      </div>
    </div>
  );
}

/** The game default; a button that sets it when the current value differs. */
function DefaultValue({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { text, setConvar } = useGameData();
  const def = control.default!;
  const convar = control.convar;
  const option = control.options?.find((o) => sameValue(o.value, def));
  const shown = option?.label
    ? text(option.label)
    : def.startsWith("#")
      ? text(def)
      : def === ""
        ? t("menu.empty")
        : sliderDefault(control, normalize(def));
  const current = convar ? convarValue(values, convar) : undefined;
  const differs =
    !!convar &&
    isEditable(control) &&
    current !== undefined &&
    !sameValue(current, def) &&
    validateValue(control, convar, normalize(def)) === null;
  if (!differs) {
    return (
      <span>
        {t("menu.default")}: {shown}
      </span>
    );
  }
  return (
    <button
      type="button"
      className="inline-flex items-center gap-1 rounded px-1 hover:bg-muted hover:text-foreground"
      title={t("menu.setDefault")}
      onClick={() => setConvar(convar!, normalize(def))}
    >
      <RotateCcw className="size-3" />
      {t("menu.default")}: {shown}
    </button>
  );
}

/** A slider default as the game shows it (40%), numbers without float noise (0.040000003 -> 0.04). */
function sliderDefault(control: Control, value: string): string {
  const n = Number(value);
  if (control.kind !== "slider" || value === "" || Number.isNaN(n)) return value;
  const shown = formatSlider(control, n);
  return shown.endsWith("%") ? shown : String(Number(n.toPrecision(6)));
}

function TargetBadge({ control }: { control: Control }) {
  const { t } = useTranslation();
  const target = control.target;
  if (target.type === "cfg") {
    return <Badge variant="outline">{target.module}.cfg</Badge>;
  }
  if (target.type === "video") {
    return <Badge variant="secondary">cs2_video.txt</Badge>;
  }
  return (
    <Tooltip>
      <TooltipTrigger render={<span />}>
        <Badge variant="destructive">{t("menu.notInCfg")}</Badge>
      </TooltipTrigger>
      <TooltipContent>{target.reason}</TooltipContent>
    </Tooltip>
  );
}

/** Values that come from the cfg files instead of the game's saved files, or are overridden by custom.cfg. */
function OriginBadges({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const convars = controlConvars(control).map((c) => c.toLowerCase());
  const fromCfg = convars.map((c) => values.desired.get(c)).filter((d) => d?.fromCfg);
  const custom = convars.filter((c) => values.custom.has(c));
  return (
    <>
      {fromCfg.length > 0 && (
        <Tooltip>
          <TooltipTrigger render={<span />}>
            <Badge variant="secondary">{t("edit.fromCfg")}</Badge>
          </TooltipTrigger>
          <TooltipContent>
            {fromCfg
              .map((d) =>
                t("edit.fromCfgHint", {
                  name: d!.name,
                  value: d!.value,
                  saved: d!.saved ?? "-",
                }),
              )
              .join("\n")}
          </TooltipContent>
        </Tooltip>
      )}
      {custom.length > 0 && (
        <Tooltip>
          <TooltipTrigger render={<span />}>
            <Badge variant="destructive">custom.cfg</Badge>
          </TooltipTrigger>
          <TooltipContent>{t("edit.customHint")}</TooltipContent>
        </Tooltip>
      )}
    </>
  );
}

function Missing() {
  const { t } = useTranslation();
  return <span className="text-muted-foreground">{t("menu.notSaved")}</span>;
}

function Warn({ children }: { children: ReactNode }) {
  return <div className="text-xs text-destructive">{children}</div>;
}

function ControlValue({ control, values }: { control: Control; values: Values }) {
  switch (control.kind) {
    case "slider":
      return <SliderValue control={control} values={values} />;
    case "dropdown":
    case "analogBindDropdown":
      return <DropdownValue control={control} values={values} />;
    case "keyBinder":
      return <KeyBinder control={control} values={values} />;
    case "color":
      return <ColorValue control={control} values={values} />;
    case "chatWheel":
      return <ChatWheelValue control={control} values={values} />;
  }
}

/**
 * Text field that keeps its own text while typing and commits on Enter or blur.
 * Invalid text is shown with an error and not committed.
 */
function ValueInput({
  value,
  onCommit,
  validate,
  className,
  disabled,
  label,
}: {
  value: string | undefined;
  onCommit: (value: string) => void;
  validate: (value: string) => string | null;
  className?: string;
  disabled?: boolean;
  label: string;
}) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState(value ?? "");
  useEffect(() => setDraft(value ?? ""), [value]);
  const error = draft === (value ?? "") ? null : validate(draft.trim());
  const commit = () => {
    const v = draft.trim();
    if (v === (value ?? "")) return;
    if (validate(v) === null) onCommit(v);
    else setDraft(value ?? "");
  };
  return (
    <div className={className}>
      <Input
        value={draft}
        disabled={disabled}
        aria-label={label}
        aria-invalid={error !== null}
        className="h-7 px-1.5 text-right font-mono text-xs tabular-nums"
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setDraft(value ?? "");
        }}
      />
      {error && <div className="text-xs text-destructive">{t(`edit.invalid.${error}`)}</div>}
    </div>
  );
}

function SliderValue({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { setConvar } = useGameData();
  const convar = control.convar!;
  const raw = convarValue(values, convar);
  const toggle = control.toggleConvar ? convarValue(values, control.toggleConvar) : undefined;
  const number = raw === undefined ? NaN : Number(raw);
  const min = control.min ?? 0;
  const max = control.max ?? 1;
  const editable = isEditable(control);
  const outOfRange = !Number.isNaN(number) && validateValue(control, convar, raw!) !== null;
  // The game shows some sliders as percentages; show that next to the raw value
  const showFormatted =
    !Number.isNaN(number) && formatSlider(control, number).endsWith("%") && !outOfRange;

  return (
    <div className="space-y-1">
      <div className="flex items-center gap-3">
        {control.toggleConvar && (
          <Switch
            checked={toggle !== undefined && toggle !== "0" && toggle.toLowerCase() !== "false"}
            disabled={!editable}
            onCheckedChange={(on) => setConvar(control.toggleConvar!, on ? "1" : "0")}
            aria-label={control.toggleConvar}
          />
        )}
        <Slider
          className="flex-1"
          min={min}
          max={max}
          step={stepOf(control)}
          value={[sliderPosition(control, number)]}
          disabled={!editable}
          onValueChange={(v) => {
            const pos = Array.isArray(v) ? v[0] : v;
            setConvar(convar, valueAtPosition(control, pos));
          }}
        />
        {showFormatted && (
          <span className="w-12 text-right text-xs text-muted-foreground tabular-nums">
            {formatSlider(control, number)}
          </span>
        )}
        {raw === undefined && !editable ? (
          <Missing />
        ) : (
          <ValueInput
            className="w-20"
            value={raw}
            disabled={!editable}
            label={convar}
            validate={(v) => validateValue(control, convar, v)}
            onCommit={(v) => setConvar(convar, v)}
          />
        )}
      </div>
      {outOfRange && (
        <Warn>{t("menu.outOfRange", { value: raw, min: control.min, max: control.max })}</Warn>
      )}
      {editable && control.extraValues && control.extraValues.length > 0 && (
        <p className="text-xs text-muted-foreground">
          {t("menu.extraValues", { values: control.extraValues.join(", ") })}
        </p>
      )}
    </div>
  );
}

function DropdownValue({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { text, setConvar, setAnalog, setVideo } = useGameData();
  const options = control.options ?? [];
  const current = currentOption(control, values);
  const raw = rawValue(control, values);
  const editable = isEditable(control);
  const video = control.target.type === "video";

  if (video && control.videoKeys?.includes("setting.monitor_index")) {
    return <MonitorValue control={control} values={values} />;
  }
  if (video && control.videoKeys?.includes("setting.refreshrate_numerator")) {
    return <RefreshValue control={control} values={values} />;
  }
  if (video && control.videoKeys?.includes("setting.defaultres")) {
    return <ResolutionValue control={control} values={values} />;
  }
  if (video && control.dynamicOptions && control.videoKeys?.length) {
    // Monitors, resolutions and refresh rates are listed by the game at runtime: edit the numbers
    return (
      <div className="flex flex-wrap items-center gap-2">
        {control.videoKeys.map((k) => (
          <label key={k} className="flex items-center gap-1 text-xs text-muted-foreground">
            {k.replace("setting.", "")}
            <ValueInput
              className="w-20"
              value={values.video.get(k)}
              disabled={!editable}
              label={k}
              validate={(v) => (/^-?[0-9]+$/.test(v) ? null : "notNumber")}
              onCommit={(v) => setVideo(k, v)}
            />
          </label>
        ))}
      </div>
    );
  }
  if (options.length === 0 || (control.dynamicOptions && !current)) {
    // Options are filled by the game at runtime (devices)
    return raw === undefined ? <Missing /> : <span className="tabular-nums">{raw}</span>;
  }
  const change = (value: string | null) => {
    if (value === null) return;
    if (video) {
      const option = options.find((o) => o.value === value);
      for (const [k, v] of option?.videoValues ?? []) setVideo(k, v);
      if (!option?.videoValues?.length && control.videoKeys?.[0]) {
        setVideo(control.videoKeys[0], value);
      }
    } else if (control.kind === "analogBindDropdown" && control.axis)
      setAnalog(control.axis, value);
    else if (control.convar) setConvar(control.convar, value);
  };
  return (
    <div className="space-y-1">
      <Select
        value={current?.value ?? null}
        readOnly={!editable}
        onValueChange={(v) => change(v as string | null)}
      >
        <SelectTrigger className="w-full max-w-72" disabled={!editable}>
          <SelectValue placeholder={raw ?? t("menu.notSaved")}>
            {current ? text(current.label) || current.value : (raw ?? t("menu.notSaved"))}
          </SelectValue>
        </SelectTrigger>
        <SelectContent>
          {options.map((o) => (
            <SelectItem key={o.value} value={o.value}>
              {text(o.label) || o.value}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      {!current && raw !== undefined && <Warn>{t("menu.notAnOption", { value: raw })}</Warn>}
    </div>
  );
}

/** Monitor list with the names from the monitors (EDID), like the game menu. */
function MonitorValue({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { setVideo } = useGameData();
  const displays = useDisplays();
  const raw = values.video.get("setting.monitor_index");
  const index = Number(raw ?? 0);
  if (displays && displays.length === 0) {
    return raw === undefined ? <Missing /> : <span className="tabular-nums">{raw}</span>;
  }
  const label = (i: number) => {
    const d = displays?.[i];
    if (!d) return t("video.monitorMissing", { n: i + 1 });
    return d.primary ? `${d.name} (${t("video.primary")})` : d.name;
  };
  return (
    <Select
      value={displays && index < displays.length ? String(index) : null}
      readOnly={!isEditable(control)}
      onValueChange={(v) => setVideo("setting.monitor_index", String(v))}
    >
      <SelectTrigger className="w-full max-w-72" disabled={!isEditable(control) || !displays}>
        <SelectValue placeholder={t("menu.notSaved")}>
          {raw === undefined ? t("menu.notSaved") : label(index)}
        </SelectValue>
      </SelectTrigger>
      <SelectContent>
        {displays?.map((_, i) => (
          <SelectItem key={i} value={String(i)}>
            {label(i)}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

/**
 * Refresh rate like the game: the rates of the monitor at the chosen resolution. The game saves
 * `<hz>/1` (checked on build 27215354); `0/0` (nothing chosen yet) is shown as automatic. A custom
 * rate can be typed in. Only used in exclusive fullscreen; disabled otherwise, like the game.
 */
function RefreshValue({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { setVideo } = useGameData();
  const displays = useDisplays();
  const [custom, setCustom] = useState(false);
  const num = Number(values.video.get("setting.refreshrate_numerator") ?? 0);
  const den = Number(values.video.get("setting.refreshrate_denominator") ?? 0);
  const monitor = Number(values.video.get("setting.monitor_index") ?? 0);
  const width = Number(values.video.get("setting.defaultres") ?? 0);
  const height = Number(values.video.get("setting.defaultresheight") ?? 0);
  const fullscreen = values.video.get("setting.fullscreen") === "1";
  const editable = isEditable(control) && fullscreen;
  const rates = displays ? refreshRatesFor(displays, monitor, width, height) : [];
  const hz = num > 0 && den > 0 ? num / den : 0;
  const selected = rates.find((r) => Math.abs(r - hz) < 0.5);
  const show = (r: number) => `${Number.isInteger(r) ? r : r.toFixed(2)} Hz`;
  const set = (rate: string) => {
    setVideo("setting.refreshrate_numerator", rate);
    setVideo("setting.refreshrate_denominator", "1");
  };
  const label =
    hz === 0
      ? t("video.auto")
      : selected === undefined
        ? `${show(hz)} (${t("video.custom")})`
        : show(hz);
  return (
    <div className="space-y-1">
      <div className="flex flex-wrap items-center gap-2">
        <Select
          value={selected === undefined ? null : String(selected)}
          readOnly={!editable}
          onValueChange={(v) => set(String(v))}
        >
          <SelectTrigger className="w-full max-w-56" disabled={!editable || !displays}>
            <SelectValue placeholder={label}>{label}</SelectValue>
          </SelectTrigger>
          <SelectContent>
            {rates.map((r) => (
              <SelectItem key={r} value={String(r)}>
                {show(r)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          variant="ghost"
          size="sm"
          className="h-7 text-xs"
          disabled={!editable}
          onClick={() => setCustom(!custom)}
        >
          {custom ? t("video.hideCustomHz") : t("video.enterCustomHz")}
        </Button>
      </div>
      {editable && (custom || (hz > 0 && selected === undefined && displays !== null)) && (
        <div className="space-y-1">
          <label className="flex items-center gap-1 text-xs text-muted-foreground">
            Hz
            <ValueInput
              className="w-20"
              value={hz > 0 ? String(Math.round(hz)) : undefined}
              disabled={!editable}
              label="Hz"
              validate={(v) =>
                /^[0-9]+$/.test(v) && Number(v) >= 1 && Number(v) <= 1000 ? null : "notNumber"
              }
              onCommit={set}
            />
          </label>
          <p className="text-xs text-muted-foreground">{t("video.customHzHint")}</p>
        </div>
      )}
      {!fullscreen && (
        <p className="text-xs text-muted-foreground">{t("video.refreshOnlyFullscreen")}</p>
      )}
    </div>
  );
}

/**
 * Resolution like the game: a list of the monitor's modes for the chosen aspect ratio. The game
 * menu only offers that list; `cs2_video.txt` takes any numbers, so a custom size can still be
 * typed in (the game may fall back to a supported mode).
 */
function ResolutionValue({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { setVideo } = useGameData();
  const displays = useDisplays();
  const [custom, setCustom] = useState(false);
  const editable = isEditable(control);
  const width = values.video.get("setting.defaultres");
  const height = values.video.get("setting.defaultresheight");
  const monitor = Number(values.video.get("setting.monitor_index") ?? 0);
  const aspect = Number(values.video.get("setting.aspectratiomode") ?? 0);
  const list = displays ? resolutionsFor(displays, monitor, aspect) : [];
  const current = width && height ? `${width}x${height}` : null;
  const inList = list.some(([w, h]) => `${w}x${h}` === current);

  const numbers = (
    <div className="flex flex-wrap items-center gap-2">
      {["setting.defaultres", "setting.defaultresheight"].map((k) => (
        <label key={k} className="flex items-center gap-1 text-xs text-muted-foreground">
          {k === "setting.defaultres" ? t("video.width") : t("video.height")}
          <ValueInput
            className="w-20"
            value={values.video.get(k)}
            disabled={!editable}
            label={k}
            validate={(v) => (/^[0-9]+$/.test(v) && Number(v) > 0 ? null : "notNumber")}
            onCommit={(v) => setVideo(k, v)}
          />
        </label>
      ))}
    </div>
  );
  if (displays && list.length === 0) return numbers;

  return (
    <div className="space-y-1">
      <div className="flex flex-wrap items-center gap-2">
        <Select
          value={inList ? current : null}
          readOnly={!editable}
          onValueChange={(v) => {
            const [w, h] = String(v).split("x");
            setVideo("setting.defaultres", w);
            setVideo("setting.defaultresheight", h);
          }}
        >
          <SelectTrigger className="w-full max-w-56" disabled={!editable || !displays}>
            <SelectValue placeholder={t("menu.notSaved")}>
              {current
                ? `${width} × ${height}${inList ? "" : ` (${t("video.custom")})`}`
                : t("menu.notSaved")}
            </SelectValue>
          </SelectTrigger>
          <SelectContent>
            {list.map(([w, h]) => (
              <SelectItem key={`${w}x${h}`} value={`${w}x${h}`}>
                {w} × {h}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          variant="ghost"
          size="sm"
          className="h-7 text-xs"
          disabled={!editable}
          onClick={() => setCustom(!custom)}
        >
          {custom ? t("video.hideCustom") : t("video.enterCustom")}
        </Button>
      </div>
      {(custom || (current !== null && !inList && displays !== null)) && (
        <>
          {numbers}
          <p className="text-xs text-muted-foreground">{t("video.customHint")}</p>
        </>
      )}
    </div>
  );
}

function ColorValue({ control, values }: { control: Control; values: Values }) {
  const { setConvar } = useGameData();
  const convars = control.convars ?? [];
  const channels = convars.map((c) => convarValue(values, c));
  if (channels.some((c) => c === undefined)) return <Missing />;
  const [r, g, b, a] = channels.map(Number);
  const editable = isEditable(control);
  const hex = [r, g, b]
    .map((n) => Math.max(0, Math.min(255, n)).toString(16).padStart(2, "0"))
    .join("");
  return (
    <div className="flex flex-wrap items-center gap-2">
      <label
        className="relative inline-block size-6 shrink-0 cursor-pointer overflow-hidden rounded border"
        style={{ backgroundColor: `rgba(${r}, ${g}, ${b}, ${(a ?? 255) / 255})` }}
        title={convars.slice(0, 3).join(", ")}
      >
        <input
          type="color"
          className="absolute inset-0 cursor-pointer opacity-0"
          value={`#${hex}`}
          disabled={!editable}
          onChange={(e) => {
            const v = e.target.value;
            [1, 3, 5].forEach((at, i) =>
              setConvar(convars[i], String(parseInt(v.slice(at, at + 2), 16))),
            );
          }}
        />
      </label>
      {convars.map((c, i) => (
        <label key={c} className="flex items-center gap-1 text-xs text-muted-foreground">
          {"RGBA"[i]}
          <ValueInput
            className="w-14"
            value={channels[i]}
            disabled={!editable}
            label={c}
            validate={(v) => validateValue(control, c, v)}
            onCommit={(v) => setConvar(c, v)}
          />
        </label>
      ))}
    </div>
  );
}

function ChatWheelValue({ control, values }: { control: Control; values: Values }) {
  const { t } = useTranslation();
  const { text, loaded, setConvar } = useGameData();
  const wheel = loaded?.schema.chatWheel;
  const convars = control.convars ?? [];
  const slots = wheel?.slots ?? 8;
  const wheels = Array.from({ length: Math.ceil(convars.length / slots) }, (_, w) =>
    convars.slice(w * slots, (w + 1) * slots),
  );
  const editable = isEditable(control) && !!wheel;
  return (
    <div className="grid gap-3 lg:grid-cols-3">
      {wheels.map((list, w) => (
        <div key={w} className="space-y-1">
          <div className="text-xs font-medium">{t("menu.wheel", { n: w + 1 })}</div>
          {list.map((c, slot) => {
            const v = convarValue(values, c);
            return (
              <div key={c} className="flex items-center gap-1.5 text-xs">
                <span className="w-4 text-right text-muted-foreground">{slot + 1}</span>
                <Select
                  value={v ?? null}
                  readOnly={!editable}
                  onValueChange={(nv) => nv && setConvar(c, nv as string)}
                >
                  <SelectTrigger size="sm" className="h-7 w-full text-xs" disabled={!editable}>
                    <SelectValue>{v ? text(v) : t("menu.notSaved")}</SelectValue>
                  </SelectTrigger>
                  <SelectContent>
                    {wheel?.groups.map((g) => (
                      <SelectGroup key={g.label}>
                        <SelectLabel>{text(g.label)}</SelectLabel>
                        {g.phrases.map((p) => (
                          <SelectItem key={p.token} value={p.token}>
                            {text(p.token)}
                          </SelectItem>
                        ))}
                      </SelectGroup>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}
