import { useCallback, useEffect, useRef, useState } from "react";
import {
  ArrowRight,
  Check,
  CircleAlert,
  FileText,
  Files,
  FolderSearch,
  Loader2,
  RefreshCw,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { PathSettings } from "@/components/PathSettings";
import { useGameData } from "@/components/game/GameData";
import { useSettings } from "@/settings/SettingsContext";
import { LANGUAGES, LANGUAGE_NAMES } from "@/lib/settings";
import { bindResets, convarResets } from "@/lib/reset";
import { buildValues } from "@/lib/values";
import { createProfile, listProfiles, NO_EDITS, type Edits, type Layout } from "@/lib/state";

type Step = "find" | "layout" | "setup" | "done";
/**
 * Names of the profiles made (null when one existed already or there was no room), and whether
 * the chosen layout still has to be written.
 */
type Outcome = { mine: string | null; defaults: string | null; layoutPending: boolean };

/**
 * First start: find the game (or let the user pick the folders), pick the account, choose the
 * file layout, then the profiles are made: the game's settings as "Profile 1" (selected) and the
 * game defaults as "Default", both with the chosen layout. Nothing is written to the game here.
 */
export function Welcome() {
  const { t } = useTranslation();
  const { updateSettings } = useSettings();
  const [step, setStep] = useState<Step>("find");
  const [layout, setLayout] = useState<Layout | null>(null);
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const finish = () => updateSettings({ welcomeDone: true });
  const setupDone = useCallback((o: Outcome) => {
    setOutcome(o);
    setStep("done");
  }, []);

  return (
    <div className="w-full max-w-2xl space-y-6 py-6">
      <div className="flex items-start justify-between gap-4">
        <div className="space-y-1">
          <h2 className="text-2xl font-semibold">{t("welcome.title")}</h2>
          <p className="text-muted-foreground">{t("welcome.subtitle")}</p>
        </div>
        <LanguageSwitch />
      </div>
      <Steps step={step} />
      {step === "find" && <FindStep onNext={() => setStep("layout")} />}
      {step === "layout" && (
        <LayoutStep
          onNext={(l) => {
            setLayout(l);
            setStep("setup");
          }}
        />
      )}
      {step === "setup" && layout && <SetupStep layout={layout} onDone={setupDone} />}
      {step === "done" && outcome && <DoneStep outcome={outcome} onStart={finish} />}
      {step !== "done" && (
        <div className="text-right">
          <button
            type="button"
            className="text-xs text-muted-foreground underline-offset-2 hover:underline"
            onClick={finish}
          >
            {t("welcome.skip")}
          </button>
        </div>
      )}
    </div>
  );
}

function LanguageSwitch() {
  const { settings, updateSettings } = useSettings();
  return (
    <div className="flex gap-1">
      {LANGUAGES.map((language) => (
        <Button
          key={language}
          size="sm"
          variant={settings.language === language ? "default" : "ghost"}
          onClick={() => updateSettings({ language })}
        >
          {LANGUAGE_NAMES[language]}
        </Button>
      ))}
    </div>
  );
}

function Steps({ step }: { step: Step }) {
  const { t } = useTranslation();
  const steps: Step[] = ["find", "layout", "setup", "done"];
  const at = steps.indexOf(step);
  return (
    <ol className="flex flex-wrap gap-2 text-xs">
      {steps.map((s, i) => (
        <li
          key={s}
          className={
            "flex items-center gap-1.5 rounded-full border px-3 py-1 " +
            (i === at ? "border-primary text-foreground" : "text-muted-foreground")
          }
        >
          {i < at ? <Check className="size-3" /> : <span>{i + 1}</span>}
          {t(`welcome.steps.${s}`)}
        </li>
      ))}
    </ol>
  );
}

function Row({ ok, label, value }: { ok: boolean; label: string; value: string }) {
  return (
    <div className="flex items-start gap-2">
      {ok ? (
        <Check className="mt-0.5 size-4 shrink-0 text-green-600" />
      ) : (
        <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" />
      )}
      <div className="min-w-0">
        <div className="font-medium">{label}</div>
        <div className="break-all text-xs text-muted-foreground">{value}</div>
      </div>
    </div>
  );
}

/** Step 1: automatic detection; the folder pickers when it fails (or on request). */
function FindStep({ onNext }: { onNext: () => void }) {
  const { t } = useTranslation();
  const { env, error, busy, reload, accountId, status } = useGameData();
  // An autoexec.cfg the app did not make: the user's own, kept at the first write
  const ownAutoexec = !!status && status.autoexec !== "missing" && !status.generatedBy;
  const { updateSettings } = useSettings();
  const [manual, setManual] = useState(false);

  const searching = busy || (!env && !error);
  const found = !!env && !error;
  const accounts = env?.accounts ?? [];
  const ready = found && accounts.length > 0;
  const version = env?.version;

  return (
    <section className="space-y-4 rounded-lg border p-5">
      <h3 className="flex items-center gap-2 text-lg font-medium">
        <FolderSearch className="size-5" />
        {t("welcome.find.title")}
      </h3>

      {searching && (
        <p className="flex items-center gap-2 text-sm text-muted-foreground">
          <Loader2 className="size-4 animate-spin" />
          {t("environment.detecting")}
        </p>
      )}

      {!searching && found && env && (
        <div className="space-y-3 text-sm">
          <p>{t("welcome.find.found")}</p>
          <Row ok label={t("environment.steamRoot")} value={env.steamRoot} />
          <Row
            ok
            label={t("environment.gameDir")}
            value={
              env.gameDir +
              (version?.patchVersion || version?.buildId
                ? `  (${[version.patchVersion, version.buildId && `build ${version.buildId}`]
                    .filter(Boolean)
                    .join(", ")})`
                : "")
            }
          />
          {accounts.length === 0 ? (
            <Row
              ok={false}
              label={t("environment.accounts")}
              value={t("welcome.find.noAccounts")}
            />
          ) : accounts.length === 1 ? (
            <Row
              ok
              label={t("welcome.find.account")}
              value={`${accounts[0].personaName ?? t("environment.unknownName")} (${accounts[0].accountId})`}
            />
          ) : (
            <div className="space-y-1">
              <div className="font-medium">{t("welcome.find.chooseAccount")}</div>
              <div className="flex flex-wrap gap-2">
                {accounts.map((a) => (
                  <Button
                    key={a.accountId}
                    size="sm"
                    variant={a.accountId === accountId ? "default" : "outline"}
                    onClick={() => updateSettings({ accountId: a.accountId })}
                  >
                    {a.personaName ?? t("environment.unknownName")} ({a.accountId})
                  </Button>
                ))}
              </div>
              <p className="text-xs text-muted-foreground">{t("welcome.find.accountHint")}</p>
            </div>
          )}
        </div>
      )}

      {!searching && found && ownAutoexec && (
        <div className="flex gap-2 rounded-md border border-amber-500/50 bg-amber-500/10 p-3 text-sm">
          <CircleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" />
          <div className="space-y-1">
            <div className="font-medium">{t("welcome.find.ownAutoexec")}</div>
            <p className="text-muted-foreground">{t("welcome.find.ownAutoexecText")}</p>
          </div>
        </div>
      )}

      {!searching && !found && (
        <div className="space-y-1 text-sm">
          <p className="font-medium text-destructive">{t("welcome.find.notFound")}</p>
          <p className="text-muted-foreground">{t("welcome.find.notFoundHint")}</p>
          {error && <p className="text-xs text-muted-foreground">{error}</p>}
        </div>
      )}

      {!searching && (!found || manual) && (
        <div className="rounded-md border p-4">
          <PathSettings />
        </div>
      )}

      {!searching && (
        <div className="flex flex-wrap items-center gap-3">
          {ready && (
            <Button size="lg" autoFocus onClick={onNext}>
              {t("welcome.continue")}
              <ArrowRight className="size-4" />
            </Button>
          )}
          {!ready && (
            <Button size="lg" variant={found ? "default" : "outline"} onClick={() => reload(true)}>
              <RefreshCw className="size-4" />
              {t("welcome.find.retry")}
            </Button>
          )}
          {found && !manual && (
            <Button variant="ghost" size="sm" onClick={() => setManual(true)}>
              {t("welcome.find.wrong")}
            </Button>
          )}
        </div>
      )}
    </section>
  );
}

/** Step 2: separate files or one autoexec.cfg. The written layout is preselected. */
function LayoutStep({ onNext }: { onNext: (layout: Layout) => void }) {
  const { t } = useTranslation();
  const { values } = useGameData();
  const written = values?.account.desired.layout ?? "modules";
  // Follows the written layout until the user picks one (the values may still be loading)
  const [picked, setPicked] = useState<Layout | null>(null);
  const choice = picked ?? written;
  const setChoice = setPicked;
  const options: { value: Layout; icon: typeof Files }[] = [
    { value: "modules", icon: Files },
    { value: "single", icon: FileText },
  ];

  return (
    <section className="space-y-4 rounded-lg border p-5">
      <h3 className="text-lg font-medium">{t("welcome.layout.title")}</h3>
      <p className="text-sm text-muted-foreground">{t("welcome.layout.intro")}</p>
      <div className="grid gap-3 sm:grid-cols-2">
        {options.map(({ value, icon: Icon }) => (
          <button
            key={value}
            type="button"
            aria-pressed={choice === value}
            onClick={() => setChoice(value)}
            className={
              "flex flex-col justify-start gap-2 rounded-lg border p-4 text-left text-sm transition-colors " +
              (choice === value
                ? "border-primary bg-primary/5 ring-2 ring-primary/30"
                : "hover:bg-muted/50")
            }
          >
            <div className="flex items-center gap-2 font-medium">
              <Icon className="size-4" />
              {t(`welcome.layout.${value}.title`)}
              {choice === value && <Check className="ml-auto size-4 text-primary" />}
            </div>
            <p className="text-muted-foreground">{t(`welcome.layout.${value}.text`)}</p>
            <pre className="rounded bg-muted px-2 py-1.5 font-mono text-xs leading-relaxed">
              {t(`welcome.layout.${value}.files`)}
            </pre>
          </button>
        ))}
      </div>
      <p className="text-xs text-muted-foreground">{t("welcome.layout.later")}</p>
      <Button size="lg" autoFocus onClick={() => onNext(choice)}>
        {t("welcome.continue")}
        <ArrowRight className="size-4" />
      </Button>
    </section>
  );
}

/**
 * Step 3, automatic: the game's settings as they are become "Profile 1" (selected), and a
 * "Default" profile holds the game defaults, both with the chosen layout. Nothing is written to
 * the game; a layout that differs from the written one is left as a pending change. Profiles
 * that exist already (welcome shown again) are left alone.
 */
function SetupStep({ layout, onDone }: { layout: Layout; onDone: (o: Outcome) => void }) {
  const { t } = useTranslation();
  const { loaded, values, accountId, discardEdits, setLayout } = useGameData();
  const [error, setError] = useState<string | null>(null);
  const started = useRef(false);

  const ready = !!loaded && !!values;
  useEffect(() => {
    if (!ready || started.current || !loaded || !values) return;
    started.current = true;
    // Start clean: edits left from before (a profile switch) must not end up in the profiles
    discardEdits();
    const sameName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
    (async () => {
      const view = await listProfiles(accountId, NO_EDITS);
      let room = view.max - view.profiles.length;
      const exists = (name: string) => view.profiles.some((p) => sameName(p.name, name));
      const written = values.account.desired.layout ?? "modules";
      const layoutEdit: Pick<Edits, "layout"> = layout === written ? {} : { layout };
      const out: Outcome = { mine: null, defaults: null, layoutPending: layout !== written };

      // Default first: a profile made with pending edits does not become the selected one
      const defaultName = t("welcome.setup.defaultName");
      if (!exists(defaultName) && room > 0) {
        const tabs = loaded.schema.tabs.filter((x) => !x.hidden);
        // Against the written state: the edits discarded above are still in `values`
        const written = buildValues(values.account, NO_EDITS);
        const binds = bindResets(written.bindings, values.account.stockBindings);
        const edits: Edits = {
          convars: Object.fromEntries(
            convarResets(tabs, written).changes.map(([n, v]) => [n.toLowerCase(), v]),
          ),
          analog: Object.fromEntries(binds.analog.map(([a, c]) => [a.toLowerCase(), c])),
          binds: Object.fromEntries(binds.keys),
          video: {},
          ...layoutEdit,
        };
        await createProfile(accountId, edits, defaultName);
        out.defaults = defaultName;
        room--;
      }
      // The game's settings unchanged (plus the layout), selected: the layout stays pending and
      // the first write saves into this profile
      const mineName = t("welcome.setup.mineName");
      if (!exists(mineName) && room > 0) {
        await createProfile(accountId, { ...NO_EDITS, ...layoutEdit }, mineName, true);
        out.mine = mineName;
      }
      if (out.layoutPending) setLayout(layout);
      onDone(out);
    })().catch((e) => {
      setError(String(e));
      started.current = false;
    });
  }, [ready, loaded, values, accountId, t, onDone, discardEdits, setLayout, layout]);

  return (
    <section className="space-y-3 rounded-lg border p-5">
      <h3 className="text-lg font-medium">{t("welcome.setup.title")}</h3>
      {error ? (
        <p className="text-sm text-destructive">{error}</p>
      ) : (
        <p className="flex items-center gap-2 text-sm text-muted-foreground">
          <Loader2 className="size-4 animate-spin" />
          {ready ? t("welcome.setup.working") : t("welcome.setup.reading")}
        </p>
      )}
    </section>
  );
}

function DoneStep({ outcome, onStart }: { outcome: Outcome; onStart: () => void }) {
  const { t } = useTranslation();
  return (
    <section className="space-y-4 rounded-lg border p-5 text-sm">
      <h3 className="flex items-center gap-2 text-lg font-medium">
        <Check className="size-5 text-green-600" />
        {t("welcome.done.title")}
      </h3>
      <p>{t("welcome.done.imported")}</p>
      {(outcome.mine || outcome.defaults) && (
        <ul className="list-disc space-y-1 pl-5">
          {outcome.mine && <li>{t("welcome.done.mine", { name: outcome.mine })}</li>}
          {outcome.defaults && <li>{t("welcome.done.defaults", { name: outcome.defaults })}</li>}
        </ul>
      )}
      <p className="text-muted-foreground">{t("welcome.done.nothingWritten")}</p>
      {outcome.layoutPending && <p>{t("welcome.done.layoutPending")}</p>}
      <ul className="list-disc space-y-1 pl-5 text-muted-foreground">
        <li>{t("welcome.done.tipTabs")}</li>
        <li>{t("welcome.done.tipWrite")}</li>
        <li>{t("welcome.done.tipBackup")}</li>
      </ul>
      <Button size="lg" autoFocus onClick={onStart}>
        {t("welcome.start")}
        <ArrowRight className="size-4" />
      </Button>
    </section>
  );
}
