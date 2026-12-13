import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { Icon, type IconName } from './Icon';

export type ToastTone = 'info' | 'good' | 'warn' | 'bad';

interface ToastItem {
  id: number;
  message: string;
  tone: ToastTone;
  leaving?: boolean;
}

interface ToastContextValue {
  pushToast: (message: string, tone?: ToastTone) => void;
}

const ToastContext = createContext<ToastContextValue | null>(null);

const TONE_ICON: Record<ToastTone, IconName> = {
  info: 'shield',
  good: 'check',
  warn: 'alert',
  bad: 'alert',
};

const TOAST_DURATION_MS = 3600;
const TOAST_EXIT_MS = 230;

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const timersRef = useRef<Map<number, number[]>>(new Map());

  const clearItemTimers = useCallback((id: number) => {
    const list = timersRef.current.get(id);
    if (list) {
      list.forEach((timerId) => window.clearTimeout(timerId));
      timersRef.current.delete(id);
    }
  }, []);

  const dismissToast = useCallback(
    (id: number) => {
      clearItemTimers(id);
      setToasts((prev) =>
        prev.map((item) => (item.id === id ? { ...item, leaving: true } : item)),
      );
      const removeTimer = window.setTimeout(() => {
        setToasts((prev) => prev.filter((item) => item.id !== id));
        timersRef.current.delete(id);
      }, TOAST_EXIT_MS);
      timersRef.current.set(id, [removeTimer]);
    },
    [clearItemTimers],
  );

  const pushToast = useCallback(
    (message: string, tone: ToastTone = 'good') => {
      const id = Date.now() + Math.floor(Math.random() * 10000);
      setToasts((prev) => [...prev.slice(-4), { id, message, tone }]);
      const leaveTimer = window.setTimeout(() => {
        dismissToast(id);
      }, TOAST_DURATION_MS);
      timersRef.current.set(id, [leaveTimer]);
    },
    [dismissToast],
  );

  useEffect(() => {
    const activeTimers = timersRef.current;
    return () => {
      activeTimers.forEach((list) => list.forEach((t) => window.clearTimeout(t)));
      activeTimers.clear();
    };
  }, []);

  return (
    <ToastContext.Provider value={{ pushToast }}>
      {children}
      <div className="ids-toast-stack" aria-live="polite" aria-atomic="true">
        {toasts.map((toast) => (
          <div
            key={toast.id}
            className={`ids-toast ids-toast-${toast.tone}${toast.leaving ? ' is-leaving' : ''}`}
            role="status"
          >
            <span className="ids-toast-icon" aria-hidden="true">
              <Icon name={TONE_ICON[toast.tone]} size={15} />
            </span>
            <span className="ids-toast-msg">{toast.message}</span>
            <button
              type="button"
              className="ids-toast-close"
              aria-label="Close notification"
              onClick={() => dismissToast(toast.id)}
            >
              <Icon name="close" size={14} />
            </button>
            <span className="ids-toast-progress" aria-hidden="true" />
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast() {
  const ctx = useContext(ToastContext);
  if (!ctx) {
    throw new Error('useToast must be used within ToastProvider');
  }
  return ctx;
}
