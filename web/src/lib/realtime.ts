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

function buildAppWsUrl(token: string, branchId: number | null): string | null {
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
  const params = new URLSearchParams({ token });
  if (branchId !== null && Number.isFinite(branchId)) {
    params.set('branch_id', String(branchId));
  }
  return `${wsOrigin}/ws/app?${params.toString()}`;
}

class AppRealtimeClient {
  private socket: WebSocket | null = null;
  private token: string | null = null;
  private branchId: number | null = null;
  private state: RealtimeConnectionState = 'offline';
  private disposed = true;
  private retryTimer: number | null = null;
  private heartbeatTimer: number | null = null;
  private retryDelayMs = 1200;
  private nextRpcSeq = 1;

  private pendingRpc = new Map<string, PendingRpc>();
  private eventListeners = new Set<(ev: RealtimeBranchEvent) => void>();
  private stateListeners = new Set<(st: RealtimeConnectionState) => void>();
  private readyResolvers = new Set<() => void>();
  private ipcEventBound = false;

  private ensureIpcEventListener() {
    if (this.ipcEventBound || typeof window === 'undefined') return;
    this.ipcEventBound = true;
    window.addEventListener('injezly:realtime', (rawEvent: Event) => {
      if (this.disposed || !this.token) return;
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

  getState(): RealtimeConnectionState {
    if (!this.disposed && this.token && isIpcTransportActive() && !hasCustomApiBaseUrl()) {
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

  connect(token: string, branchId: number | null) {
    const normalizedToken = token.trim();
    if (!normalizedToken) return;

    const tokenChanged = this.token !== normalizedToken;
    this.token = normalizedToken;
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
    this.retryDelayMs = 1200;
    this.ensureIpcEventListener();
    if (isIpcTransportActive() && !hasCustomApiBaseUrl()) {
      this.setState('live');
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
    this.token = null;
    this.branchId = null;
    this.teardownSocket(true);
    this.setState('offline');
  }

  private clearTimers() {
    if (this.retryTimer !== null) {
      window.clearTimeout(this.retryTimer);
      this.retryTimer = null;
    }
    if (this.heartbeatTimer !== null) {
      window.clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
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
    if (this.disposed || !this.token) return;
    if (this.retryTimer !== null) window.clearTimeout(this.retryTimer);
    this.retryTimer = window.setTimeout(() => {
      this.retryDelayMs = Math.min(8000, Math.round(this.retryDelayMs * 1.5));
      this.openSocket();
    }, this.retryDelayMs);
  }

  private openSocket() {
    if (this.disposed || !this.token) return;
    const url = buildAppWsUrl(this.token, this.branchId);
    if (!url) {
      this.setState('offline');
      return;
    }

    let ws: WebSocket;
    try {
      ws = new WebSocket(url);
    } catch {
      this.setState('reconnecting');
      this.scheduleReconnect();
      return;
    }

    this.socket = ws;

    ws.onopen = () => {
      if (this.disposed || this.socket !== ws) return;
      this.retryDelayMs = 1200;
      this.setState('live');
      this.flushReady();

      if (this.heartbeatTimer !== null) window.clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = window.setInterval(() => {
        if (this.socket === ws && ws.readyState === WebSocket.OPEN) {
          ws.send(JSON.stringify({ type: 'ping' }));
        }
      }, 25_000);
    };

    ws.onmessage = (msg) => {
      if (this.disposed || this.socket !== ws) return;
      try {
        const frame = JSON.parse(String(msg.data)) as WsIncomingFrame;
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
      this.rejectAllPending(
        new WsTransportError('disconnected_inflight', 'انقطع اتصال WebSocket أثناء معالجة الطلب'),
      );
      if (this.disposed) {
        this.setState('offline');
      } else if (isIpcTransportActive() && !hasCustomApiBaseUrl()) {
        this.setState('live');
      } else {
        this.setState('reconnecting');
        this.scheduleReconnect();
      }
    };

    ws.onerror = () => {
      if (this.socket === ws) {
        ws.close();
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
    listener(this.state);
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
      if (!shouldRef.current(ev)) return;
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
    if (token && appRealtime.getState() === 'offline') {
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
