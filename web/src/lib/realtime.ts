import { useEffect, useRef, useState } from 'react';
import { getApiBaseUrl, getStoredToken, hasCustomApiBaseUrl, isIpcTransportActive } from './api';

export interface RealtimeBranchEvent {
  event: string;
  branch_id: number;
  entity_id: number;
  status: string | null;
  timestamp: string;
}

export type RealtimeConnectionState = 'live' | 'reconnecting' | 'offline';

export type WsTransportErrorStage = 'not_open' | 'disconnected_inflight' | 'timeout';

export class WsTransportError extends Error {
  stage: WsTransportErrorStage;

  constructor(stage: WsTransportErrorStage, message: string) {
    super(message);
    this.stage = stage;
  }
}

interface PendingRpc {
  resolve: (res: { status: number; body: unknown }) => void;
  reject: (err: unknown) => void;
  timer: number;
}

type WsIncomingFrame =
  | {
      type: 'connected';
      user_id: number;
      role: string;
      branch_id: number | null;
      timestamp: string;
    }
  | {
      type: 'subscribed';
      branch_id: number | null;
    }
  | {
      type: 'pong';
      timestamp: string;
    }
  | {
      type: 'event';
      event: string;
      branch_id: number;
      entity_id: number;
      status: string | null;
      timestamp: string;
    }
  | {
      type: 'rpc_res';
      id: string;
      status: number;
      body: unknown;
    };

function buildAppWsUrl(token: string | null, branchId: number | null): string | null {
  const base = getApiBaseUrl();
  let httpOrigin: string;
  if (base) {
    httpOrigin = base;
  } else if (typeof window !== 'undefined') {
    httpOrigin = window.location.origin;
  } else {
    return null;
  }

  const wsOrigin = httpOrigin.replace(/^http:/i, 'ws:').replace(/^https:/i, 'wss:');
  const params = new URLSearchParams();
  if (token && token.trim().length > 0) {
    params.set('token', token.trim());
  }
  if (branchId !== null && Number.isFinite(branchId)) {
    params.set('branch_id', String(branchId));
  }
  const qs = params.toString();
  return qs ? `${wsOrigin}/ws/app?${qs}` : `${wsOrigin}/ws/app`;
}

const CONNECT_TIMEOUT_MS = 10_000;
const HEARTBEAT_INTERVAL_MS = 25_000;
const PONG_TIMEOUT_MS = 12_000;
const MAX_RETRY_DELAY_MS = 12_000;
const RESUME_RESYNC_MIN_HIDDEN_MS = 4_000;
const BLUR_RESYNC_MIN_MS = 30_000;
const SLEEP_WATCHDOG_INTERVAL_MS = 5_000;
const SLEEP_GAP_THRESHOLD_MS = 20_000;
const RESYNC_THROTTLE_MS = 2_000;

class AppRealtimeClient {
  private socket: WebSocket | null = null;
  private token: string | null = null;
  private authenticated = false;
  private branchId: number | null = null;
  private state: RealtimeConnectionState = 'offline';
  private disposed = true;
  private retryTimer: number | null = null;
  private connectTimer: number | null = null;
  private heartbeatTimer: number | null = null;
  private pongTimer: number | null = null;
  private watchdogTimer: number | null = null;
  private retryDelayMs = 1200;
  private nextRpcSeq = 1;
  private hasConnectedBefore = false;
  private hadDisconnectSinceOpen = false;
  private hiddenSince: number | null = null;
  private blurSince: number | null = null;
  private lastResyncAt = 0;
  private lastWatchdogTick = Date.now();

  private pendingRpc = new Map<string, PendingRpc>();
  private eventListeners = new Set<(ev: RealtimeBranchEvent) => void>();
  private stateListeners = new Set<(st: RealtimeConnectionState) => void>();
  private readyResolvers = new Set<() => void>();
  private ipcEventBound = false;
  private lifecycleBound = false;

  private ensureIpcEventListener() {
    if (this.ipcEventBound || typeof window === 'undefined') return;
    this.ipcEventBound = true;
    window.addEventListener('injezly:realtime', (rawEvent: Event) => {
      if (this.disposed || !this.authenticated) return;
      const custom = rawEvent as CustomEvent<RealtimeBranchEvent>;
      const ev = custom.detail;
      if (!ev || typeof ev.event !== 'string') return;
      if (
        this.branchId !== null &&
        ev.branch_id !== 0 &&
        ev.branch_id !== this.branchId
      ) {
        return;
      }
      if (isIpcTransportActive() && !this.isLive()) {
        this.setState('live');
      }
      this.eventListeners.forEach((listener) => listener(ev));
    });
  }

  private emitResync(reason: string) {
    if (this.disposed || !this.authenticated) return;
    const now = Date.now();
    if (now - this.lastResyncAt < RESYNC_THROTTLE_MS) return;
    this.lastResyncAt = now;
    const synthetic: RealtimeBranchEvent = {
      event: 'ws_reconnected',
      branch_id: this.branchId ?? 0,
      entity_id: 0,
      status: reason,
      timestamp: new Date().toISOString(),
    };
    this.eventListeners.forEach((listener) => listener(synthetic));
  }

  private ensureLifecycleListeners() {
    if (this.lifecycleBound || typeof window === 'undefined') return;
    this.lifecycleBound = true;

    const handleWakeOrOnline = () => {
      if (this.disposed || !this.authenticated) return;
      this.clearPongTimer();
      if (this.socket && this.socket.readyState === WebSocket.OPEN) {
        // Probe socket when returning to foreground/online; reset backoff on live channel.
        this.retryDelayMs = 800;
        this.sendHeartbeatPing(this.socket);
        return;
      }
      if (!this.socket || this.socket.readyState >= WebSocket.CLOSING) {
        this.retryDelayMs = 800;
        if (this.retryTimer !== null) {
          window.clearTimeout(this.retryTimer);
          this.retryTimer = null;
        }
        this.setState(isIpcTransportActive() && !hasCustomApiBaseUrl() ? 'live' : 'reconnecting');
        this.openSocket();
      }
    };

    window.addEventListener('online', () => {
      handleWakeOrOnline();
      this.emitResync('online');
    });
    window.addEventListener('blur', () => {
      if (this.blurSince === null) {
        this.blurSince = Date.now();
      }
    });
    window.addEventListener('focus', () => {
      const blurredMs = this.blurSince !== null ? Date.now() - this.blurSince : 0;
      this.blurSince = null;
      handleWakeOrOnline();
      if (blurredMs >= BLUR_RESYNC_MIN_MS) {
        this.emitResync('focus');
      }
    });
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'hidden') {
          if (this.hiddenSince === null) {
            this.hiddenSince = Date.now();
          }
        } else if (document.visibilityState === 'visible') {
          const hiddenMs = this.hiddenSince !== null ? Date.now() - this.hiddenSince : 0;
          this.hiddenSince = null;
          this.lastWatchdogTick = Date.now();
          handleWakeOrOnline();
          if (hiddenMs >= RESUME_RESYNC_MIN_HIDDEN_MS) {
            this.emitResync('resume');
          }
        }
      });
    }
    if (this.watchdogTimer === null) {
      this.lastWatchdogTick = Date.now();
      this.watchdogTimer = window.setInterval(() => {
        const now = Date.now();
        const gap = now - this.lastWatchdogTick;
        this.lastWatchdogTick = now;
        const isVisible =
          typeof document === 'undefined' || document.visibilityState === 'visible';
        if (gap > SLEEP_GAP_THRESHOLD_MS && isVisible) {
          handleWakeOrOnline();
          this.emitResync('sleep');
        }
      }, SLEEP_WATCHDOG_INTERVAL_MS);
    }
  }

  isAuthenticated(): boolean {
    return this.authenticated;
  }

  forceReconnect() {
    if (!this.authenticated) return;
    this.disposed = false;
    this.retryDelayMs = 800;
    this.teardownSocket(false);
    this.ensureIpcEventListener();
    this.ensureLifecycleListeners();
    this.setState(isIpcTransportActive() && !hasCustomApiBaseUrl() ? 'live' : 'reconnecting');
    this.openSocket();
  }

  getState(): RealtimeConnectionState {
    if (!this.disposed && this.authenticated && isIpcTransportActive() && !hasCustomApiBaseUrl()) {
      return 'live';
    }
    return this.state;
  }

  isLive(): boolean {
    return this.socket !== null && this.socket.readyState === WebSocket.OPEN && this.state === 'live';
  }

  private setState(next: RealtimeConnectionState) {
    if (this.state === next) return;
    this.state = next;
    this.stateListeners.forEach((fn) => fn(next));
  }

  private flushReady() {
    this.readyResolvers.forEach((resolve) => resolve());
    this.readyResolvers.clear();
  }

  waitUntilReady(timeoutMs = 800): Promise<boolean> {
    if (this.isLive()) return Promise.resolve(true);
    return new Promise((resolve) => {
      let settled = false;
      const onReady = () => {
        if (settled) return;
        settled = true;
        window.clearTimeout(timer);
        resolve(true);
      };
      const timer = window.setTimeout(() => {
        if (settled) return;
        settled = true;
        this.readyResolvers.delete(onReady);
        resolve(this.isLive());
      }, timeoutMs);
      this.readyResolvers.add(onReady);
    });
  }

  connect(token: string | null, branchId: number | null) {
    const normalizedToken = token?.trim() || null;

    const tokenChanged = this.token !== normalizedToken;
    this.token = normalizedToken;
    this.authenticated = true;
    const branchChanged = this.branchId !== branchId;
    this.branchId = branchId;

    if (
      !this.disposed &&
      !tokenChanged &&
      this.socket &&
      (this.socket.readyState === WebSocket.OPEN || this.socket.readyState === WebSocket.CONNECTING)
    ) {
      if (branchChanged && this.socket.readyState === WebSocket.OPEN) {
        this.socket.send(JSON.stringify({ type: 'subscribe', branch_id: branchId }));
      }
      return;
    }

    this.teardownSocket(false);
    this.disposed = false;
    this.retryDelayMs = 800;
    this.ensureIpcEventListener();
    this.ensureLifecycleListeners();
    if (isIpcTransportActive() && !hasCustomApiBaseUrl()) {
      this.setState('live');
    } else {
      this.setState('reconnecting');
    }
    this.openSocket();
  }

  setBranch(branchId: number | null) {
    if (this.branchId === branchId) return;
    this.branchId = branchId;
    if (this.socket && this.socket.readyState === WebSocket.OPEN) {
      this.socket.send(JSON.stringify({ type: 'subscribe', branch_id: branchId }));
    }
  }

  disconnect() {
    this.authenticated = false;
    this.token = null;
    this.branchId = null;
    this.hasConnectedBefore = false;
    this.hadDisconnectSinceOpen = false;
    this.teardownSocket(true);
    this.setState('offline');
  }

  private clearTimers() {
    if (this.retryTimer !== null) {
      window.clearTimeout(this.retryTimer);
      this.retryTimer = null;
    }
    if (this.connectTimer !== null) {
      window.clearTimeout(this.connectTimer);
      this.connectTimer = null;
    }
    if (this.heartbeatTimer !== null) {
      window.clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
    }
    if (this.pongTimer !== null) {
      window.clearTimeout(this.pongTimer);
      this.pongTimer = null;
    }
  }

  private clearPongTimer() {
    if (this.pongTimer !== null) {
      window.clearTimeout(this.pongTimer);
      this.pongTimer = null;
    }
  }

  private sendHeartbeatPing(ws: WebSocket) {
    if (this.disposed || this.socket !== ws || ws.readyState !== WebSocket.OPEN) {
      return;
    }
    try {
      ws.send(JSON.stringify({ type: 'ping' }));
      const isHiddenTab =
        typeof document !== 'undefined' && document.visibilityState === 'hidden';
      if (!isHiddenTab && this.pongTimer === null) {
        this.pongTimer = window.setTimeout(() => {
          this.pongTimer = null;
          if (this.socket === ws && !this.disposed) {
            this.hadDisconnectSinceOpen = true;
            try {
              ws.close();
            } catch {
              // ignore close error
            }
          }
        }, PONG_TIMEOUT_MS);
      }
    } catch {
      this.hadDisconnectSinceOpen = true;
      try {
        ws.close();
      } catch {
        // ignore close error
      }
    }
  }

  private rejectAllPending(err: WsTransportError) {
    for (const [id, entry] of this.pendingRpc.entries()) {
      window.clearTimeout(entry.timer);
      entry.reject(err);
      this.pendingRpc.delete(id);
    }
  }

  private teardownSocket(markDisposed: boolean) {
    this.disposed = markDisposed;
    this.clearTimers();
    this.rejectAllPending(
      new WsTransportError('disconnected_inflight', 'تم إغلاق اتصال WebSocket أثناء تنفيذ الطلب'),
    );
    const old = this.socket;
    this.socket = null;
    if (old && (old.readyState === WebSocket.OPEN || old.readyState === WebSocket.CONNECTING)) {
      old.onopen = null;
      old.onmessage = null;
      old.onclose = null;
      old.onerror = null;
      old.close();
    }
  }

  private scheduleReconnect() {
    if (this.disposed || !this.authenticated) return;
    if (this.retryTimer !== null) window.clearTimeout(this.retryTimer);
    const delay = isIpcTransportActive() && !hasCustomApiBaseUrl()
      ? Math.max(4000, this.retryDelayMs)
      : this.retryDelayMs;
    this.retryTimer = window.setTimeout(() => {
      this.retryTimer = null;
      this.retryDelayMs = Math.min(MAX_RETRY_DELAY_MS, Math.round(this.retryDelayMs * 1.5));
      this.openSocket();
    }, delay);
  }

  private openSocket() {
    if (this.disposed || !this.authenticated) return;
    if (
      this.socket &&
      (this.socket.readyState === WebSocket.OPEN || this.socket.readyState === WebSocket.CONNECTING)
    ) {
      return;
    }
    const url = buildAppWsUrl(this.token, this.branchId);
    if (!url) {
      this.setState('offline');
      return;
    }

    let ws: WebSocket;
    try {
      ws = new WebSocket(url);
    } catch {
      if (isIpcTransportActive() && !hasCustomApiBaseUrl()) {
        this.setState('live');
      } else {
        this.setState('reconnecting');
      }
      this.scheduleReconnect();
      return;
    }

    this.socket = ws;

    if (this.connectTimer !== null) window.clearTimeout(this.connectTimer);
    this.connectTimer = window.setTimeout(() => {
      this.connectTimer = null;
      if (this.socket === ws && ws.readyState === WebSocket.CONNECTING && !this.disposed) {
        this.hadDisconnectSinceOpen = true;
        try {
          ws.close();
        } catch {
          // ignore close error
        }
      }
    }, CONNECT_TIMEOUT_MS);

    ws.onopen = () => {
      if (this.disposed || this.socket !== ws) return;
      if (this.connectTimer !== null) {
        window.clearTimeout(this.connectTimer);
        this.connectTimer = null;
      }
      const isReconnect = this.hasConnectedBefore && this.hadDisconnectSinceOpen;
      this.hasConnectedBefore = true;
      this.hadDisconnectSinceOpen = false;
      this.retryDelayMs = 1200;
      this.setState('live');
      this.flushReady();

      if (isReconnect) {
        this.lastResyncAt = Date.now();
        const synthetic: RealtimeBranchEvent = {
          event: 'ws_reconnected',
          branch_id: this.branchId ?? 0,
          entity_id: 0,
          status: 'live',
          timestamp: new Date().toISOString(),
        };
        this.eventListeners.forEach((listener) => listener(synthetic));
      }

      if (this.heartbeatTimer !== null) window.clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = window.setInterval(() => {
        this.sendHeartbeatPing(ws);
      }, HEARTBEAT_INTERVAL_MS);
    };

    ws.onmessage = (msg) => {
      if (this.disposed || this.socket !== ws) return;
      this.clearPongTimer();
      try {
        const frame = JSON.parse(String(msg.data)) as WsIncomingFrame;
        if (frame.type === 'pong') {
          return;
        }
        if (frame.type === 'rpc_res') {
          const pending = this.pendingRpc.get(frame.id);
          if (pending) {
            this.pendingRpc.delete(frame.id);
            window.clearTimeout(pending.timer);
            pending.resolve({ status: frame.status, body: frame.body });
          }
          return;
        }
        if (frame.type === 'event') {
          const ev: RealtimeBranchEvent = {
            event: frame.event,
            branch_id: frame.branch_id,
            entity_id: frame.entity_id,
            status: frame.status,
            timestamp: frame.timestamp,
          };
          this.eventListeners.forEach((listener) => listener(ev));
          return;
        }
        if (frame.type === 'connected') {
          this.setState('live');
          this.flushReady();
        }
      } catch {
        // ignore malformed frame
      }
    };

    ws.onclose = () => {
      if (this.socket !== ws) return;
      this.socket = null;
      this.clearTimers();
      if (this.hasConnectedBefore) {
        this.hadDisconnectSinceOpen = true;
      }
      this.rejectAllPending(
        new WsTransportError('disconnected_inflight', 'انقطع اتصال WebSocket أثناء معالجة الطلب'),
      );
      if (this.disposed) {
        this.setState('offline');
      } else if (isIpcTransportActive() && !hasCustomApiBaseUrl()) {
        this.setState('live');
        this.scheduleReconnect();
      } else {
        this.setState('reconnecting');
        this.scheduleReconnect();
      }
    };

    ws.onerror = () => {
      if (this.socket === ws) {
        if (this.hasConnectedBefore) {
          this.hadDisconnectSinceOpen = true;
        }
        try {
          ws.close();
        } catch {
          // ignore close error
        }
      }
    };
  }

  rpc<T>(
    method: string,
    path: string,
    body?: unknown,
    timeoutMs = 30_000,
  ): Promise<{ status: number; body: T }> {
    const ws = this.socket;
    if (!ws || ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(
        new WsTransportError('not_open', 'اتصال WebSocket غير جاهز حالياً'),
      );
    }

    const id = `ws-${Date.now()}-${this.nextRpcSeq++}`;
    return new Promise<{ status: number; body: T }>((resolve, reject) => {
      const timer = window.setTimeout(() => {
        this.pendingRpc.delete(id);
        reject(new WsTransportError('timeout', 'انتهت مهلة انتظار استجابة WebSocket'));
      }, timeoutMs);

      this.pendingRpc.set(id, {
        resolve: resolve as (res: { status: number; body: unknown }) => void,
        reject,
        timer,
      });

      try {
        ws.send(
          JSON.stringify({
            type: 'rpc_req',
            id,
            method,
            path,
            body: body === undefined ? null : body,
          }),
        );
      } catch {
        this.pendingRpc.delete(id);
        window.clearTimeout(timer);
        reject(new WsTransportError('not_open', 'تعذر إرسال الطلب عبر WebSocket'));
      }
    });
  }

  subscribeEvents(listener: (ev: RealtimeBranchEvent) => void): () => void {
    this.eventListeners.add(listener);
    return () => {
      this.eventListeners.delete(listener);
    };
  }

  subscribeState(listener: (st: RealtimeConnectionState) => void): () => void {
    this.stateListeners.add(listener);
    listener(this.getState());
    return () => {
      this.stateListeners.delete(listener);
    };
  }
}

export const appRealtime = new AppRealtimeClient();

export function useRealtimeState(): RealtimeConnectionState {
  const [status, setStatus] = useState<RealtimeConnectionState>(() => appRealtime.getState());
  useEffect(() => appRealtime.subscribeState(setStatus), []);
  return status;
}

export function useRealtimeEvents(
  onEvent: (event: RealtimeBranchEvent) => void,
  debounceMs = 0,
): RealtimeConnectionState {
  const status = useRealtimeState();
  const handlerRef = useRef(onEvent);
  handlerRef.current = onEvent;

  useEffect(() => {
    if (debounceMs <= 0) {
      return appRealtime.subscribeEvents((ev) => handlerRef.current(ev));
    }

    let timer: number | null = null;
    let lastEvent: RealtimeBranchEvent | null = null;

    const unsub = appRealtime.subscribeEvents((ev) => {
      lastEvent = ev;
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        timer = null;
        if (lastEvent) {
          handlerRef.current(lastEvent);
          lastEvent = null;
        }
      }, debounceMs);
    });

    return () => {
      unsub();
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [debounceMs]);

  return status;
}

export function useRealtimeReload(
  shouldReload: (event: RealtimeBranchEvent) => boolean,
  reload: () => void,
  debounceMs = 150,
): RealtimeConnectionState {
  const status = useRealtimeState();
  const shouldRef = useRef(shouldReload);
  const reloadRef = useRef(reload);
  shouldRef.current = shouldReload;
  reloadRef.current = reload;

  useEffect(() => {
    let timer: number | null = null;

    const unsub = appRealtime.subscribeEvents((ev) => {
      if (ev.event !== 'ws_reconnected' && !shouldRef.current(ev)) return;
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        timer = null;
        reloadRef.current();
      }, debounceMs);
    });

    return () => {
      unsub();
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [debounceMs]);

  return status;
}

export function useBranchRealtime(
  branchId: number | null,
  onEvent: (event: RealtimeBranchEvent) => void,
  debounceMs = 150,
): RealtimeConnectionState {
  const status = useRealtimeState();
  const handlerRef = useRef(onEvent);
  handlerRef.current = onEvent;

  useEffect(() => {
    const token = getStoredToken();
    if ((token || appRealtime.isAuthenticated()) && appRealtime.getState() === 'offline') {
      appRealtime.connect(token, branchId);
    }
  }, [branchId]);

  useEffect(() => {
    if (debounceMs <= 0) {
      return appRealtime.subscribeEvents((ev) => {
        if (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) {
          handlerRef.current(ev);
        }
      });
    }

    let timer: number | null = null;
    const queued = new Map<string, RealtimeBranchEvent>();

    const unsub = appRealtime.subscribeEvents((ev) => {
      if (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) {
        queued.set(ev.event, ev);
        if (timer !== null) window.clearTimeout(timer);
        timer = window.setTimeout(() => {
          timer = null;
          const batch = Array.from(queued.values());
          queued.clear();
          batch.forEach((item) => handlerRef.current(item));
        }, debounceMs);
      }
    });

    return () => {
      unsub();
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [branchId, debounceMs]);

  return status;
}
