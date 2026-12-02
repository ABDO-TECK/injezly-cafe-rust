import { useEffect, useRef, useState } from 'react';
import { getApiBaseUrl, getStoredToken } from './api';

export interface RealtimeBranchEvent {
  event: string;
  branch_id: number;
  entity_id: number;
  status: string | null;
  timestamp: string;
}

export type RealtimeConnectionState = 'live' | 'reconnecting' | 'offline';

function buildWsUrl(branchId: number): string | null {
  const token = getStoredToken();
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
  const params = new URLSearchParams({ branch_id: String(branchId) });
  if (token) {
    params.set('token', token);
  }
  return `${wsOrigin}/ws/branch?${params.toString()}`;
}

export function useBranchRealtime(
  branchId: number | null,
  onEvent: (event: RealtimeBranchEvent) => void,
): RealtimeConnectionState {
  const [status, setStatus] = useState<RealtimeConnectionState>('offline');
  const handlerRef = useRef(onEvent);
  handlerRef.current = onEvent;

  useEffect(() => {
    if (!branchId) {
      setStatus('offline');
      return;
    }

    let disposed = false;
    let socket: WebSocket | null = null;
    let retryTimer: number | null = null;
    let retryDelayMs = 1500;

    function connect() {
      if (disposed || !branchId) return;
      const url = buildWsUrl(branchId);
      if (!url) {
        setStatus('offline');
        return;
      }

      try {
        socket = new WebSocket(url);
      } catch {
        setStatus('reconnecting');
        scheduleReconnect();
        return;
      }

      socket.onopen = () => {
        if (disposed) return;
        retryDelayMs = 1500;
        setStatus('live');
      };

      socket.onmessage = (msg) => {
        if (disposed) return;
        try {
          const parsed = JSON.parse(String(msg.data)) as RealtimeBranchEvent;
          if (parsed.event !== 'connected') {
            handlerRef.current(parsed);
          }
        } catch {
          // ignore malformed frame
        }
      };

      socket.onclose = () => {
        if (disposed) return;
        setStatus('reconnecting');
        scheduleReconnect();
      };

      socket.onerror = () => {
        socket?.close();
      };
    }

    function scheduleReconnect() {
      if (disposed) return;
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      retryTimer = window.setTimeout(() => {
        retryDelayMs = Math.min(10000, Math.round(retryDelayMs * 1.5));
        connect();
      }, retryDelayMs);
    }

    connect();

    return () => {
      disposed = true;
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      if (socket && (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING)) {
        socket.close();
      }
    };
  }, [branchId]);

  return status;
}
