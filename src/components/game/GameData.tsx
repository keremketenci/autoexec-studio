import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { useSettings } from "@/settings/SettingsContext";
import { detectEnvironment, type Environment } from "@/lib/environment";
import { gameText, loadSchema, type LoadedSchema } from "@/lib/schema";
import {
  accountSettings,
  appStatus,
  NO_EDITS,
  type AccountSettings,
  type Edits,
  type Layout,
  type Status,
} from "@/lib/state";
import { buildValues, sameValue, type Values } from "@/lib/values";

interface GameData {
  env: Environment | null;
  loaded: LoadedSchema | null;
  values: Values | null;
  status: Status | null;
  /** Account actually shown (the saved choice, or the newest one). */
  accountId: number | null;
  error: string | null;
  busy: boolean;
  reload: (refreshSchema?: boolean) => Promise<void>;
  /** Re-reads the saved settings and the cfg files of the account. */
  reloadAccount: () => Promise<void>;
  refreshStatus: () => Promise<void>;
  edits: Edits;
  /** Sets a pending convar value; `null` or the current value removes the edit. */
  setConvar: (name: string, value: string | null) => void;
  setAnalog: (axis: string, command: string | null) => void;
  /** Binds a key ("" unbinds it); `null` drops the pending change. */
  setBind: (key: string, command: string | null) => void;
  setVideo: (key: string, value: string | null) => void;
  /**
   * Sets the pending crosshair cycle; `null` or the written one drops the edit, unless `force`
   * (the list changed, so the cycle files need writing again).
   */
  setCrosshairCycle: (ids: string[] | null, force?: boolean) => void;
  /** Sets the pending file layout; `null` or the written one drops the edit. */
  setLayout: (layout: Layout | null) => void;
  /** One file: also delete the separate files at the next write. */
  setRemoveLeftover: (on: boolean) => void;
  discardEdits: () => void;
  /** Replaces all pending edits (profile switch); `profile` becomes active once written. */
  replaceEdits: (edits: Edits, profile: string | null) => void;
  /** Profile the pending edits switch to, if any. */
  pendingProfile: string | null;
  reviewOpen: boolean;
  setReviewOpen: (open: boolean) => void;
  /** Resolves a game token in the app language. */
  text: (token: string | null | undefined) => string;
}

const GameDataContext = createContext<GameData | null>(null);

const STATUS_POLL_MS = 5000;

export function GameDataProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  const [env, setEnv] = useState<Environment | null>(null);
  const [loaded, setLoaded] = useState<LoadedSchema | null>(null);
  const [account, setAccount] = useState<AccountSettings | null>(null);
  const [edits, setEdits] = useState<Edits>(NO_EDITS);
  const [pendingProfile, setPendingProfile] = useState<string | null>(null);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [status, setStatus] = useState<Status | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const accountId = useMemo(() => {
    if (!env) return null;
    const saved = env.accounts.find((a) => a.accountId === settings.accountId);
    return (saved ?? env.accounts[0])?.accountId ?? null;
  }, [env, settings.accountId]);

  const reload = useCallback(async (refreshSchema = false) => {
    setBusy(true);
    setError(null);
    try {
      const e = await detectEnvironment();
      setEnv(e);
      setLoaded(await loadSchema(refreshSchema));
      setStatus(await appStatus());
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    reload();
  }, [reload]);

  const reloadAccount = useCallback(async () => {
    if (accountId === null) return;
    try {
      setAccount(await accountSettings(accountId));
    } catch (err) {
      setError(String(err));
    }
  }, [accountId]);

  // Account values follow the selected account
  useEffect(() => {
    reloadAccount();
  }, [reloadAccount, env]);

  // Edits belong to one account
  useEffect(() => {
    setEdits(NO_EDITS);
    setPendingProfile(null);
  }, [accountId]);

  const values = useMemo<Values | null>(
    () => (account && account.accountId === accountId ? buildValues(account, edits) : null),
    [account, accountId, edits],
  );

  const setConvar = useCallback(
    (name: string, value: string | null) => {
      const key = name.toLowerCase();
      setEdits((prev) => {
        const convars = { ...prev.convars };
        const base = account?.desired.convars.find((c) => c.name.toLowerCase() === key)?.value;
        if (value === null || (base !== undefined && sameValue(base, value))) delete convars[key];
        else convars[key] = value;
        return { ...prev, convars };
      });
    },
    [account],
  );

  const setAnalog = useCallback(
    (axis: string, command: string | null) => {
      const key = axis.toLowerCase();
      setEdits((prev) => {
        const analog = { ...prev.analog };
        const base = account?.desired.bindings.analog.find(([a]) => a.toLowerCase() === key)?.[1];
        if (command === null || base === command) delete analog[key];
        else analog[key] = command;
        return { ...prev, analog };
      });
    },
    [account],
  );

  const setBind = useCallback(
    (key: string, command: string | null) => {
      setEdits((prev) => {
        const binds = { ...prev.binds };
        const existing = Object.keys(binds).find((k) => k.toLowerCase() === key.toLowerCase());
        if (existing !== undefined) delete binds[existing];
        const base = account?.desired.bindings.keys.find(
          ([k]) => k.toLowerCase() === key.toLowerCase(),
        )?.[1];
        const unchanged =
          command === null || (command === "" ? base === undefined : base === command);
        if (!unchanged) binds[key] = command;
        return { ...prev, binds };
      });
    },
    [account],
  );

  const setVideo = useCallback(
    (key: string, value: string | null) => {
      setEdits((prev) => {
        const video = { ...prev.video };
        const base = account?.video.find(([k]) => k === key)?.[1];
        if (value === null || (base !== undefined && sameValue(base, value))) delete video[key];
        else video[key] = value;
        return { ...prev, video };
      });
    },
    [account],
  );

  const setCrosshairCycle = useCallback(
    (ids: string[] | null, force = false) => {
      setEdits((prev) => {
        const written = account?.desired.crosshairCycle ?? [];
        const same = ids !== null && ids.join(" ") === written.join(" ");
        if (ids === null || (same && !force)) {
          const { crosshairCycle: _, ...rest } = prev;
          return rest;
        }
        return { ...prev, crosshairCycle: ids };
      });
    },
    [account],
  );

  const setLayout = useCallback(
    (layout: Layout | null) => {
      setEdits((prev) => {
        const { layout: _, removeLeftover: __, ...rest } = prev;
        const written = account?.desired.layout ?? "modules";
        const next: Edits = layout === null || layout === written ? rest : { ...rest, layout };
        // Deleting the separate files only makes sense with one file
        if (prev.removeLeftover && (layout ?? written) === "single") next.removeLeftover = true;
        return next;
      });
    },
    [account],
  );

  const setRemoveLeftover = useCallback((on: boolean) => {
    setEdits((prev) => {
      const { removeLeftover: _, ...rest } = prev;
      return on ? { ...rest, removeLeftover: true } : rest;
    });
  }, []);

  const discardEdits = useCallback(() => {
    setEdits(NO_EDITS);
    setPendingProfile(null);
  }, []);

  const replaceEdits = useCallback((next: Edits, profile: string | null) => {
    setEdits(next);
    setPendingProfile(profile);
  }, []);

  const refreshStatus = useCallback(async () => {
    try {
      setStatus(await appStatus());
    } catch {
      // The next poll tries again
    }
  }, []);

  // The game can start or stop at any time
  useEffect(() => {
    const id = window.setInterval(() => {
      appStatus().then(setStatus, () => {});
    }, STATUS_POLL_MS);
    return () => window.clearInterval(id);
  }, []);

  const text = useCallback(
    (token: string | null | undefined) =>
      loaded ? gameText(loaded.schema, token, settings.language) : (token ?? ""),
    [loaded, settings.language],
  );

  return (
    <GameDataContext.Provider
      value={{
        env,
        loaded,
        values,
        status,
        accountId,
        error,
        busy,
        reload,
        reloadAccount,
        refreshStatus,
        edits,
        setConvar,
        setAnalog,
        setBind,
        setVideo,
        setCrosshairCycle,
        setLayout,
        setRemoveLeftover,
        discardEdits,
        replaceEdits,
        pendingProfile,
        reviewOpen,
        setReviewOpen,
        text,
      }}
    >
      {children}
    </GameDataContext.Provider>
  );
}

export function useGameData() {
  const ctx = useContext(GameDataContext);
  if (!ctx) throw new Error("useGameData must be used inside GameDataProvider");
  return ctx;
}
