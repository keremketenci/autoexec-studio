import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type DownloadEvent, type Update } from "@tauri-apps/plugin-updater";
import { Download, Loader2, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/shadcn/ui/button";
import { useSettings } from "@/settings/SettingsContext";

const RELEASES = "https://github.com/keremketenci/autoexec-studio/releases";

// Mirrors InstallInfo in src-tauri/src/lib.rs
export interface InstallInfo {
  version: string;
  portable: boolean;
  /** This copy can update itself; otherwise new versions are a download link. */
  selfUpdate: boolean;
  dataDir: string;
}

/** Why the portable build cannot replace itself with an update; text keys below "appUpdate". */
type PortableProblem = "noPortableFile" | "folderNotWritable";

type UpdateStatus = "idle" | "checking" | "none" | "available" | "installing" | "error";

interface AppUpdate {
  info: InstallInfo | null;
  status: UpdateStatus;
  update: Update | null;
  /** Set when this portable copy can only offer the update as a download link. */
  problem: PortableProblem | null;
  error: string | null;
  /** Download progress 0..1 while installing (null when the size is unknown). */
  progress: number | null;
  check: () => Promise<void>;
  install: () => Promise<void>;
  dismissed: boolean;
  dismiss: () => void;
}

const AppUpdateContext = createContext<AppUpdate | null>(null);

/** Downloads an update and returns the step that installs it and starts the new version. */
async function download(
  update: Update,
  portable: boolean,
  onEvent: (event: DownloadEvent) => void,
): Promise<() => Promise<void>> {
  if (portable) {
    // The updater would run setup.exe, so src-tauri/src/portable_update.rs replaces the exe
    const rid = await invoke<number>("download_portable_update", {
      rid: update.rid,
      onEvent: new Channel(onEvent),
    });
    return () => invoke("install_portable_update", { rid });
  }
  await update.download(onEvent);
  return async () => {
    await update.install();
    // Windows closes the app for the installer; elsewhere start the new version
    await relaunch();
  };
}

/**
 * App updates from the GitHub releases (signed `latest.json`). Checked once at start unless
 * turned off in the settings; installing always needs a click. Copies that cannot update
 * themselves (.deb / .rpm) get a link to the release page instead.
 */
export function AppUpdateProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  const [info, setInfo] = useState<InstallInfo | null>(null);
  const [status, setStatus] = useState<UpdateStatus>("idle");
  const [update, setUpdate] = useState<Update | null>(null);
  const [problem, setProblem] = useState<PortableProblem | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const started = useRef(false);

  useEffect(() => {
    invoke<InstallInfo>("install_info").then(setInfo, () => {});
  }, []);

  const runCheck = useCallback(async () => {
    setStatus("checking");
    setError(null);
    try {
      const found = await check();
      setProblem(
        found && info?.portable
          ? await invoke<PortableProblem | null>("portable_update_problem", { rid: found.rid })
          : null,
      );
      setUpdate(found);
      setStatus(found ? "available" : "none");
      setDismissed(false);
    } catch (e) {
      // An error without an update means that the check failed, not the installation
      setUpdate(null);
      setError(String(e));
      setStatus("error");
    }
  }, [info]);

  // Once per start; not in dev, where the version is not a release
  useEffect(() => {
    if (!info || started.current || !settings.checkUpdates || import.meta.env.DEV) return;
    started.current = true;
    void runCheck();
  }, [info, settings.checkUpdates, runCheck]);

  const install = useCallback(async () => {
    if (!update) return;
    if (!info?.selfUpdate || problem) {
      await openUrl(`${RELEASES}/tag/v${update.version}`);
      return;
    }
    setStatus("installing");
    setProgress(null);
    try {
      let total = 0;
      let done = 0;
      const installUpdate = await download(update, info.portable, (event) => {
        if (event.event === "Started") total = event.data.contentLength ?? 0;
        if (event.event === "Progress") {
          done += event.data.chunkLength;
          setProgress(total > 0 ? Math.min(1, done / total) : null);
        }
      });
      await installUpdate();
    } catch (e) {
      setError(String(e));
      setStatus("error");
    }
  }, [update, info, problem]);

  return (
    <AppUpdateContext.Provider
      value={{
        info,
        status,
        update,
        problem,
        error,
        progress,
        check: runCheck,
        install,
        dismissed,
        dismiss: () => setDismissed(true),
      }}
    >
      {children}
    </AppUpdateContext.Provider>
  );
}

export function useAppUpdate(): AppUpdate {
  const ctx = useContext(AppUpdateContext);
  if (!ctx) throw new Error("useAppUpdate outside AppUpdateProvider");
  return ctx;
}

/** Banner under the header when a new version is available. */
export function AppUpdateBanner() {
  const { t } = useTranslation();
  const { info, status, update, problem, progress, install, dismissed, dismiss, error } =
    useAppUpdate();
  const installing = status === "installing";
  const failed = status === "error" && !!update;
  if (!update || dismissed || !(status === "available" || installing || failed)) return null;

  return (
    <div className="mx-4 flex flex-wrap items-center gap-3 rounded-md border border-primary/40 bg-primary/5 px-4 py-2 text-sm">
      <Download className="size-4 shrink-0 text-primary" />
      <span className="font-medium">
        {t("appUpdate.available", {
          version: update.version,
          current: info?.version ?? "?",
        })}
      </span>
      {problem && <span className="text-muted-foreground">{t(`appUpdate.${problem}`)}</span>}
      {failed && (
        <span className="text-destructive" title={error ?? undefined}>
          {t("appUpdate.installFailed")}
        </span>
      )}
      <div className="ml-auto flex items-center gap-2">
        <Button
          variant="ghost"
          size="sm"
          onClick={() => void openUrl(`${RELEASES}/tag/v${update.version}`)}
        >
          {t("appUpdate.notes")}
        </Button>
        <Button size="sm" disabled={installing} onClick={() => void install()}>
          {installing && <Loader2 className="size-4 animate-spin" />}
          {installing
            ? progress !== null
              ? t("appUpdate.downloading", {
                  percent: Math.round(progress * 100),
                })
              : t("appUpdate.installing")
            : info?.selfUpdate && !problem
              ? t("appUpdate.install")
              : t("appUpdate.download")}
        </Button>
        {!installing && (
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t("appUpdate.later")}
            onClick={dismiss}
          >
            <X className="size-4" />
          </Button>
        )}
      </div>
    </div>
  );
}
