import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import {
  apiClient,
  ApiError,
  getDesktopDiagnostics,
  getStoredToken,
  isTauriRuntime,
  setDetectedLocalPort,
  setStoredToken,
  type ActivationStatusPayload,
  type AuthUser,
  type BranchSummary,
  type DesktopDiagnosticsPayload,
  type HealthPayload,
} from './api';
import { appRealtime } from './realtime';

export type BootstrapPhase =
  | 'booting'
  | 'offline'
  | 'db_unconfigured'
  | 'needs_activation'
  | 'clock_tampered'
  | 'unauthenticated'
  | 'authenticated';

interface AuthContextValue {
  phase: BootstrapPhase;
  health: HealthPayload | null;
  diagnostics: DesktopDiagnosticsPayload | null;
  activation: ActivationStatusPayload | null;
  user: AuthUser | null;
  redirectPath: string | null;
  branches: BranchSummary[];
  selectedBranchId: number | null;
  accessMode: 'local' | 'remote';
  remoteReadOnly: boolean;
  lastError: string | null;
  setSelectedBranchId: (id: number | null) => void;
  refreshBootstrap: () => Promise<void>;
  activate: (serialKey: string) => Promise<void>;
  login: (username: string, password: string) => Promise<void>;
  logout: () => Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);
const SELECTED_BRANCH_KEY = 'injezly_selected_branch';

function syncHistoryPath(targetPath: string) {
  if (typeof window === 'undefined') return;
  if (window.location.pathname !== targetPath) {
    window.history.pushState(null, '', targetPath);
  }
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const [phase, setPhase] = useState<BootstrapPhase>('booting');
  const [health, setHealth] = useState<HealthPayload | null>(null);
  const [diagnostics, setDiagnostics] = useState<DesktopDiagnosticsPayload | null>(null);
  const [activation, setActivation] = useState<ActivationStatusPayload | null>(null);
  const [user, setUser] = useState<AuthUser | null>(null);
  const [redirectPath, setRedirectPath] = useState<string | null>(null);
  const [branches, setBranches] = useState<BranchSummary[]>([]);
  const [selectedBranchId, setSelectedBranchIdState] = useState<number | null>(null);
  const [accessMode, setAccessMode] = useState<'local' | 'remote'>('local');
  const [remoteReadOnly, setRemoteReadOnly] = useState<boolean>(false);
  const [lastError, setLastError] = useState<string | null>(null);
  const isInitialBootRef = useRef(true);

  const setSelectedBranchId = useCallback((id: number | null) => {
    setSelectedBranchIdState(id);
    if (id === null) {
      window.localStorage.removeItem(SELECTED_BRANCH_KEY);
    } else {
      window.localStorage.setItem(SELECTED_BRANCH_KEY, String(id));
    }
  }, []);

  const loadBranchesForUser = useCallback(async (authUser: AuthUser) => {
    try {
      const data = await apiClient.getBranches();
      setBranches(data.branches);
      if (authUser.role === 'owner') {
        const saved = window.localStorage.getItem(SELECTED_BRANCH_KEY);
        const parsed = saved ? Number(saved) : null;
        if (parsed && data.branches.some((b) => b.id === parsed)) {
          setSelectedBranchIdState(parsed);
        } else {
          setSelectedBranchIdState(null);
        }
      } else {
        setSelectedBranchIdState(data.assigned_branch_id ?? authUser.branch_id);
      }
    } catch {
      setBranches([]);
      setSelectedBranchIdState(authUser.branch_id);
    }
  }, []);

  const refreshBootstrap = useCallback(async () => {
    setLastError(null);
    const shouldRetryColdBoot = isInitialBootRef.current;
    isInitialBootRef.current = false;

    const inTauri = isTauriRuntime();
    const activeBootStages = new Set([
      'initializing',
      'starting_postgres',
      'connecting_db',
      'running_migrations',
      'binding_server',
    ]);

    let maxAttempts = shouldRetryColdBoot ? (inTauri ? 75 : 45) : 1;
    let nextHealth: HealthPayload | null = null;
    let lastHealthErr: unknown = null;

    if (inTauri) {
      const initialDiag = await getDesktopDiagnostics();
      if (initialDiag) {
        if (initialDiag.actual_port > 0) {
          setDetectedLocalPort(initialDiag.actual_port);
        }
        setDiagnostics(initialDiag);
      }
    }

    for (let attempt = 0; attempt < maxAttempts; attempt += 1) {
      if (inTauri && attempt > 0 && attempt % 2 === 0) {
        const diag = await getDesktopDiagnostics();
        if (diag) {
          if (diag.actual_port > 0) {
            setDetectedLocalPort(diag.actual_port);
          }
          setDiagnostics(diag);
          if (diag.stage === 'error' && !diag.server_listening && !diag.ipc_bridge_ready) {
            break;
          }
          if (shouldRetryColdBoot && !activeBootStages.has(diag.stage) && maxAttempts > 12) {
            maxAttempts = Math.min(maxAttempts, attempt + 6);
          }
        }
      }

      try {
        const candidate = await apiClient.getHealth();
        if (
          shouldRetryColdBoot &&
          inTauri &&
          candidate.database !== 'connected' &&
          !candidate.database_error &&
          attempt < maxAttempts - 1
        ) {
          nextHealth = candidate;
          await new Promise((resolve) => window.setTimeout(resolve, 600));
          continue;
        }
        nextHealth = candidate;
        break;
      } catch (err) {
        lastHealthErr = err;
        if (inTauri && attempt % 2 === 1) {
          const diag = await getDesktopDiagnostics();
          if (diag) {
            if (diag.actual_port > 0) {
              setDetectedLocalPort(diag.actual_port);
            }
            setDiagnostics(diag);
            if (diag.stage === 'error' && !diag.server_listening && !diag.ipc_bridge_ready) {
              break;
            }
          }
        }
        if (attempt < maxAttempts - 1) {
          await new Promise((resolve) => window.setTimeout(resolve, 600));
        }
      }
    }

    if (!nextHealth) {
      if (inTauri) {
        setDiagnostics(await getDesktopDiagnostics());
      }
      setHealth(null);
      setUser(null);
      setPhase('offline');
      setLastError(lastHealthErr instanceof ApiError ? lastHealthErr.message : 'Server unreachable');
      return;
    }

    setHealth(nextHealth);

    if (nextHealth.database !== 'connected') {
      if (inTauri) {
        setDiagnostics(await getDesktopDiagnostics());
      }
      setUser(null);
      setPhase('db_unconfigured');
      return;
    }

    try {
      const act = await apiClient.getActivationStatus();
      setActivation(act);
      if (act.clock_status && act.clock_status !== 'valid') {
        setUser(null);
        setLastError(act.clock_message ?? null);
        setPhase('clock_tampered');
        syncHistoryPath('/clock-lock');
        return;
      }
      if (!act.activated) {
        setUser(null);
        setLastError(act.lock_reason ?? null);
        setPhase('needs_activation');
        syncHistoryPath('/activate');
        return;
      }
    } catch (err) {
      setPhase('offline');
      setLastError(err instanceof ApiError ? err.message : 'Activation check failed');
      return;
    }

    try {
      const me = await apiClient.getMe();
      setUser(me.user);
      setRedirectPath(me.redirect_path);
      setAccessMode(me.access_mode === 'remote' ? 'remote' : 'local');
      setRemoteReadOnly(Boolean(me.remote_read_only));
      await loadBranchesForUser(me.user);
      setPhase('authenticated');
      syncHistoryPath(me.redirect_path);
    } catch (err) {
      setUser(null);
      setBranches([]);
      setRedirectPath(null);
      setAccessMode('local');
      setRemoteReadOnly(false);
      if (err instanceof ApiError) {
        if (err.code === 'clock_tampered') {
          setLastError(err.message);
          setPhase('clock_tampered');
          syncHistoryPath('/clock-lock');
          return;
        }
        if (err.code === 'system_not_activated') {
          setPhase('needs_activation');
          syncHistoryPath('/activate');
          return;
        }
        if (err.status === 401) {
          setStoredToken(null);
          setPhase('unauthenticated');
          syncHistoryPath('/login');
          return;
        }
        setLastError(err.message);
      }
      setPhase('unauthenticated');
      syncHistoryPath('/login');
    }
  }, [loadBranchesForUser]);

  useEffect(() => {
    void refreshBootstrap();
  }, [refreshBootstrap]);

  useEffect(() => {
    if (phase !== 'authenticated' || !user) {
      appRealtime.disconnect();
      return;
    }
    appRealtime.connect(getStoredToken(), selectedBranchId);
  }, [phase, user?.id]);

  useEffect(() => {
    if (phase === 'authenticated' && user) {
      appRealtime.setBranch(selectedBranchId);
    }
  }, [phase, user?.id, selectedBranchId]);

  useEffect(() => {
    if (phase !== 'authenticated' || !user) return;
    let timer: number | null = null;
    const unsub = appRealtime.subscribeEvents((ev) => {
      if (ev.event === 'security_locked') {
        if (timer !== null) window.clearTimeout(timer);
        timer = window.setTimeout(() => {
          void refreshBootstrap();
        }, 80);
      } else if (ev.event === 'license_updated') {
        if (timer !== null) window.clearTimeout(timer);
        timer = window.setTimeout(() => {
          void apiClient
            .getActivationStatus()
            .then((act) => setActivation(act))
            .catch(() => undefined);
        }, 120);
      } else if (ev.event === 'branch_updated') {
        if (timer !== null) window.clearTimeout(timer);
        timer = window.setTimeout(() => {
          void loadBranchesForUser(user);
        }, 120);
      } else if (
        (ev.event === 'profile_updated' || ev.event === 'user_updated') &&
        ev.entity_id === user.id
      ) {
        if (timer !== null) window.clearTimeout(timer);
        timer = window.setTimeout(async () => {
          try {
            const me = await apiClient.getMe();
            setUser(me.user);
            setRedirectPath(me.redirect_path);
            setAccessMode(me.access_mode === 'remote' ? 'remote' : 'local');
            setRemoteReadOnly(Boolean(me.remote_read_only));
          } catch (err) {
            if (err instanceof ApiError && err.status === 401) {
              setStoredToken(null);
              appRealtime.disconnect();
              setUser(null);
              setBranches([]);
              setRedirectPath(null);
              setPhase('unauthenticated');
              syncHistoryPath('/login');
            }
          }
        }, 120);
      }
    });
    return () => {
      unsub();
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [phase, user, loadBranchesForUser, refreshBootstrap]);

  const activate = useCallback(
    async (serialKey: string) => {
      const res = await apiClient.postActivate(serialKey.trim());
      setActivation(res);
      await refreshBootstrap();
    },
    [refreshBootstrap],
  );

  const login = useCallback(
    async (username: string, password: string) => {
      const res = await apiClient.postLogin(username, password);
      setStoredToken(res.token);
      appRealtime.connect(res.token, res.user.branch_id);
      const [_, __, meInfo] = await Promise.all([
        appRealtime.waitUntilReady(600),
        loadBranchesForUser(res.user),
        apiClient.getMe().catch(() => null),
      ]);
      setUser(res.user);
      setRedirectPath(res.redirect_path);
      setAccessMode(meInfo?.access_mode === 'remote' ? 'remote' : 'local');
      setRemoteReadOnly(Boolean(meInfo?.remote_read_only));
      setPhase('authenticated');
      syncHistoryPath(res.redirect_path);
    },
    [loadBranchesForUser],
  );

  const logout = useCallback(async () => {
    try {
      await apiClient.postLogout();
    } catch {
      // Ignore network errors on logout and still clear client session
    } finally {
      appRealtime.disconnect();
      setStoredToken(null);
      setUser(null);
      setBranches([]);
      setRedirectPath(null);
      setAccessMode('local');
      setRemoteReadOnly(false);
      setPhase('unauthenticated');
      syncHistoryPath('/login');
    }
  }, []);

  return (
    <AuthContext.Provider
      value={{
        phase,
        health,
        diagnostics,
        activation,
        user,
        redirectPath,
        branches,
        selectedBranchId,
        accessMode,
        remoteReadOnly,
        lastError,
        setSelectedBranchId,
        refreshBootstrap,
        activate,
        login,
        logout,
      }}
    >
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) {
    throw new Error('useAuth must be used within AuthProvider');
  }
  return ctx;
}
