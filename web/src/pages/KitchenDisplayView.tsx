import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import {
  Alert,
  Badge,
  Button,
  Icon,
  Surface,
  useToast,
} from '../components/iids';
import {
  apiClient,
  ApiError,
  type KdsTicket,
  type UserRole,
  type WorkflowSettingsPayload,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { playBaristaNotificationSound } from '../lib/baristaSound';
import { useRealtimeReload } from '../lib/realtime';

function formatElapsed(createdIso: string, nowMs: number): { label: string; minutes: number } {
  const createdMs = Date.parse(createdIso);
  if (!Number.isFinite(createdMs)) return { label: '00:00', minutes: 0 };
  const diffSec = Math.max(0, Math.floor((nowMs - createdMs) / 1000));
  const mins = Math.floor(diffSec / 60);
  const secs = diffSec % 60;
  return {
    label: `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`,
    minutes: mins,
  };
}

function isEditableTarget(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  const tag = el.tagName.toLowerCase();
  return tag === 'input' || tag === 'textarea' || tag === 'select' || el.isContentEditable;
}

function normalizeDigitKey(e: KeyboardEvent): string | null {
  if (/^[0-9]$/.test(e.key)) return e.key;
  if (/^Numpad[0-9]$/.test(e.code)) return e.code.slice(6);
  if (/^Digit[0-9]$/.test(e.code)) return e.code.slice(5);
  const arabicIdx = '٠١٢٣٤٥٦٧٨٩'.indexOf(e.key);
  if (arabicIdx >= 0) return String(arabicIdx);
  return null;
}

export interface KitchenDisplayViewProps {
  branchId: number | null;
  userRole: UserRole;
}

type KdsTabFilter = 'all' | 'takeaway' | 'delivery' | 'dine_in' | 'recent';

export function KitchenDisplayView({ branchId, userRole }: KitchenDisplayViewProps) {
  const { lang, t } = useI18n();
  const { pushToast } = useToast();

  const [tickets, setTickets] = useState<KdsTicket[]>([]);
  const [recentTickets, setRecentTickets] = useState<KdsTicket[]>([]);
  const [workflow, setWorkflow] = useState<WorkflowSettingsPayload>({
    barista_workflow_mode: 'ticket_only',
    auto_print_customer_receipt: true,
    auto_print_kitchen_ticket: true,
    barista_enable_keyboard_bump: true,
    barista_enable_double_tap_bump: true,
    barista_auto_clear_minutes: 30,
    barista_sound_preset: 'chime',
    barista_custom_sound: '',
    barista_custom_sound_name: '',
    barista_grid_columns: 0,
    barista_card_density: 'compact',
    barista_max_rows: 0,
  });

  const [viewportSize, setViewportSize] = useState(() => ({
    width: typeof window !== 'undefined' ? window.innerWidth : 1366,
    height: typeof window !== 'undefined' ? window.innerHeight : 768,
  }));

  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [printingId, setPrintingId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<KdsTabFilter>('all');
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [soundEnabled, setSoundEnabled] = useState(true);
  const [isFullscreen, setIsFullscreen] = useState(false);

  // Multi-digit daily order number keypad / barcode buffer
  const [numberBuffer, setNumberBuffer] = useState('');
  const [focusedTakeawayIdx, setFocusedTakeawayIdx] = useState<number>(0);
  const [lastBumped, setLastBumped] = useState<{
    orderId: number;
    dailyNumber: number | null;
    expiresAt: number;
  } | null>(null);

  const seenTicketFingerprintsRef = useRef<Map<number, string> | null>(null);
  const bufferTimeoutRef = useRef<number | null>(null);

  const loadQueue = useCallback(async () => {
    if (!branchId) return;
    setLoading(true);
    setError(null);
    try {
      const [queueData, recentData, wfData] = await Promise.all([
        apiClient.getKdsQueue(branchId),
        apiClient.getKdsRecent(branchId),
        apiClient.getWorkflowSettings(branchId),
      ]);
      setTickets(queueData);
      setRecentTickets(recentData);
      setWorkflow(wfData);

      const fingerprintOf = (tk: KdsTicket) => {
        const pendingQty = tk.items
          .filter((it) => it.status === 'pending' || it.status === 'preparing')
          .reduce((sum, it) => sum + Number(it.quantity || 0), 0);
        return `${tk.needs_kitchen_attention ? 1 : 0}:${pendingQty}:${tk.items.length}`;
      };

      if (seenTicketFingerprintsRef.current === null) {
        const initialMap = new Map<number, string>();
        queueData.forEach((tk) => initialMap.set(tk.id, fingerprintOf(tk)));
        seenTicketFingerprintsRef.current = initialMap;
      } else {
        const prevMap = seenTicketFingerprintsRef.current;
        const hasNewOrModified = queueData.some((tk) => {
          const prevFp = prevMap.get(tk.id);
          const nextFp = fingerprintOf(tk);
          return (
            (tk.status === 'pending' && prevFp === undefined) ||
            (prevFp !== undefined && prevFp !== nextFp && Boolean(tk.needs_kitchen_attention))
          );
        });
        const nextMap = new Map<number, string>();
        queueData.forEach((tk) => nextMap.set(tk.id, fingerprintOf(tk)));
        seenTicketFingerprintsRef.current = nextMap;
        if (hasNewOrModified && soundEnabled && wfData.barista_workflow_mode !== 'ticket_only') {
          void playBaristaNotificationSound({
            preset: wfData.barista_sound_preset,
            customSound: wfData.barista_custom_sound,
          });
        }
      }
    } catch (err) {
      setError(
        err instanceof ApiError
          ? err.message
          : t('تعذر تحميل قائمة الباريستا', 'Failed to load barista queue'),
      );
    } finally {
      setLoading(false);
    }
  }, [branchId, soundEnabled, t]);

  useEffect(() => {
    const onFsChange = () => setIsFullscreen(Boolean(document.fullscreenElement));
    const onResize = () =>
      setViewportSize({ width: window.innerWidth, height: window.innerHeight });
    document.addEventListener('fullscreenchange', onFsChange);
    window.addEventListener('resize', onResize);
    return () => {
      document.removeEventListener('fullscreenchange', onFsChange);
      window.removeEventListener('resize', onResize);
    };
  }, []);

  async function toggleFullscreen() {
    try {
      if (!document.fullscreenElement) {
        await document.documentElement.requestFullscreen();
      } else {
        await document.exitFullscreen();
      }
    } catch {
      // ignore unsupported fullscreen requests
    }
  }

  useEffect(() => {
    void loadQueue();
  }, [loadQueue]);

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const wsState = useRealtimeReload(
    (ev) =>
      (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) &&
      (ev.event === 'order_created' ||
        ev.event === 'order_status_changed' ||
        ev.event === 'order_paid' ||
        ev.event === 'order_cancelled' ||
        ev.event === 'settings_updated' ||
        ev.event === 'catalog_updated' ||
        ev.event === 'table_updated'),
    () => {
      void loadQueue();
    },
    150,
  );

  const paidTakeawayTickets = useMemo(
    () => tickets.filter((tk) => tk.order_type === 'takeaway' && tk.payment_status === 'paid'),
    [tickets],
  );

  const deliveryTickets = useMemo(
    () => tickets.filter((tk) => tk.order_type === 'delivery'),
    [tickets],
  );

  const bumpableTickets = useMemo(() => tickets, [tickets]);

  const dineInTickets = useMemo(
    () => tickets.filter((tk) => tk.order_type === 'dine_in'),
    [tickets],
  );

  const displayedTickets = useMemo(() => {
    if (filter === 'recent') return recentTickets;
    if (filter === 'takeaway') return paidTakeawayTickets;
    if (filter === 'delivery') return deliveryTickets;
    if (filter === 'dine_in') return dineInTickets;
    return tickets;
  }, [filter, tickets, paidTakeawayTickets, deliveryTickets, dineInTickets, recentTickets]);

  useEffect(() => {
    setFocusedTakeawayIdx((prev) => {
      if (bumpableTickets.length === 0) return 0;
      return Math.min(prev, bumpableTickets.length - 1);
    });
  }, [bumpableTickets.length]);

  const clearBufferSoon = useCallback(() => {
    if (bufferTimeoutRef.current) {
      window.clearTimeout(bufferTimeoutRef.current);
    }
    bufferTimeoutRef.current = window.setTimeout(() => {
      setNumberBuffer('');
    }, 4500);
  }, []);

  const handleDismissTakeaway = useCallback(
    async (ticket: KdsTicket) => {
      if (!branchId) return;
      setBusyId(ticket.id);
      try {
        const res = await apiClient.dismissBaristaTakeaway(ticket.id, branchId);
        const dailyNumber = res.daily_order_number ?? ticket.daily_order_number;
        setLastBumped({
          orderId: res.id,
          dailyNumber,
          expiresAt: Date.now() + 60_000,
        });
        pushToast(
          ticket.order_type === 'delivery'
            ? t(
                `تم إنهاء تحضير طلب التوصيل #${dailyNumber ?? res.id} وإخفاؤه من الباريستا (لا يزال مفتوحاً لدى الكاشير)`,
                `Bumped Delivery #${dailyNumber ?? res.id} from Barista (remains open at Cashier)`,
              )
            : ticket.order_type === 'dine_in'
              ? t(
                  `تم إنهاء تحضير طلب الصالة #${dailyNumber ?? res.id} وإخفاؤه من الباريستا (يبقى مفتوحاً لدى الكاشير والصالة)`,
                  `Bumped Dine-in #${dailyNumber ?? res.id} from Barista (remains open at Cashier)`,
                )
              : t(
                  `تم تسليم وإخفاء طلب التيك أواي #${dailyNumber ?? res.id}`,
                  `Completed Takeaway #${dailyNumber ?? res.id}`,
                ),
          'good',
        );
        await loadQueue();
      } catch (err) {
        pushToast(
          err instanceof ApiError ? err.message : t('تعذر تسليم الطلب', 'Bump failed'),
          'bad',
        );
      } finally {
        setBusyId(null);
      }
    },
    [branchId, loadQueue, pushToast, t],
  );

  const handleBumpByNumber = useCallback(
    async (rawNumber: string) => {
      if (!branchId) return;
      const parsed = Number.parseInt(rawNumber.trim(), 10);
      setNumberBuffer('');
      if (!Number.isFinite(parsed) || parsed <= 0) {
        pushToast(t('أدخل رقم طلب صحيح أكبر من صفر', 'Enter a valid positive order number'), 'warn');
        return;
      }
      setBusyId(-parsed);
      try {
        const res = await apiClient.bumpBaristaTakeawayByNumber(parsed, branchId);
        setLastBumped({
          orderId: res.id,
          dailyNumber: res.daily_order_number ?? parsed,
          expiresAt: Date.now() + 60_000,
        });
        pushToast(
          res.order_type === 'delivery'
            ? t(
                `تم إخفاء طلب التوصيل #${res.daily_order_number ?? parsed} من الباريستا (يبقى لدى الكاشير)`,
                `Bumped Delivery #${res.daily_order_number ?? parsed} (stays open at Cashier)`,
              )
            : res.order_type === 'dine_in'
              ? t(
                  `تم إخفاء طلب الصالة #${res.daily_order_number ?? parsed} من الباريستا (يبقى لدى الكاشير)`,
                  `Bumped Dine-in #${res.daily_order_number ?? parsed} (stays open at Cashier)`,
                )
              : t(
                  `تم تسليم الطلب #${res.daily_order_number ?? parsed} عبر لوحة الأرقام`,
                  `Bumped #${res.daily_order_number ?? parsed}`,
                ),
          'good',
        );
        await loadQueue();
      } catch (err) {
        pushToast(
          err instanceof ApiError
            ? err.message
            : t(`لا يوجد طلب نشط للباريستا برقم #${parsed}`, `No active barista order #${parsed}`),
          'bad',
        );
      } finally {
        setBusyId(null);
      }
    },
    [branchId, loadQueue, pushToast, t],
  );

  const handleUndoTakeaway = useCallback(
    async (orderId: number, dailyNumber?: number | null) => {
      if (!branchId) return;
      setBusyId(orderId);
      try {
        await apiClient.undoBaristaTakeaway(orderId, branchId);
        setLastBumped(null);
        pushToast(
          t(
            `تمت إعادة الطلب #${dailyNumber ?? orderId} إلى شاشة الباريستا`,
            `Restored #${dailyNumber ?? orderId} to Barista display`,
          ),
          'info',
        );
        await loadQueue();
      } catch (err) {
        pushToast(
          err instanceof ApiError ? err.message : t('تعذر التراجع عن الإخفاء', 'Undo failed'),
          'bad',
        );
      } finally {
        setBusyId(null);
      }
    },
    [branchId, loadQueue, pushToast, t],
  );

  // Multi-digit daily order number keypad / barcode scanner + Space + Arrow navigation + Undo
  useEffect(() => {
    if (!branchId || !workflow.barista_enable_keyboard_bump || filter === 'recent') return;

    function onKeyDown(e: KeyboardEvent) {
      if (isEditableTarget(e.target)) return;

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
        if (lastBumped && lastBumped.expiresAt > Date.now()) {
          e.preventDefault();
          void handleUndoTakeaway(lastBumped.orderId, lastBumped.dailyNumber);
        }
        return;
      }

      if (e.key === 'Escape') {
        if (numberBuffer) {
          e.preventDefault();
          setNumberBuffer('');
        }
        return;
      }

      if (e.key === 'Backspace') {
        if (numberBuffer.length > 0) {
          e.preventDefault();
          setNumberBuffer((prev) => prev.slice(0, -1));
          clearBufferSoon();
        } else if (lastBumped && lastBumped.expiresAt > Date.now()) {
          e.preventDefault();
          void handleUndoTakeaway(lastBumped.orderId, lastBumped.dailyNumber);
        }
        return;
      }

      const typedDigit = normalizeDigitKey(e);
      if (typedDigit !== null && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        setNumberBuffer((prev) => (prev.length >= 6 ? prev : `${prev}${typedDigit}`));
        clearBufferSoon();
        return;
      }

      if (e.key === 'Enter' || e.code === 'NumpadEnter') {
        if (numberBuffer.length > 0) {
          e.preventDefault();
          void handleBumpByNumber(numberBuffer);
          return;
        }
        const target = bumpableTickets[focusedTakeawayIdx];
        if (target) {
          e.preventDefault();
          void handleDismissTakeaway(target);
        }
        return;
      }

      if (e.key === ' ' || e.code === 'Space') {
        if (numberBuffer.length > 0) {
          e.preventDefault();
          void handleBumpByNumber(numberBuffer);
          return;
        }
        if (bumpableTickets.length > 0) {
          e.preventDefault();
          void handleDismissTakeaway(bumpableTickets[0]);
        }
        return;
      }

      if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
        if (bumpableTickets.length > 0) {
          e.preventDefault();
          setFocusedTakeawayIdx((prev) => (prev + 1) % bumpableTickets.length);
        }
        return;
      }

      if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
        if (bumpableTickets.length > 0) {
          e.preventDefault();
          setFocusedTakeawayIdx((prev) =>
            (prev - 1 + bumpableTickets.length) % bumpableTickets.length,
          );
        }
      }
    }

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    branchId,
    workflow.barista_enable_keyboard_bump,
    filter,
    numberBuffer,
    lastBumped,
    bumpableTickets,
    focusedTakeawayIdx,
    clearBufferSoon,
    handleBumpByNumber,
    handleDismissTakeaway,
    handleUndoTakeaway,
  ]);

  async function handlePrintTicket(ticket: KdsTicket) {
    if (!branchId) return;
    setPrintingId(ticket.id);
    try {
      const res = await apiClient.printKitchenTicket(ticket.id, { branch_id: branchId });
      pushToast(
        res.dispatched_hardware
          ? t(`طُبعت تذكرة المطبخ (${res.printer_name})`, `Kitchen ticket printed (${res.printer_name})`)
          : t(`تمت معاينة تذكرة المطبخ (${res.printer_name})`, `Kitchen ticket previewed (${res.printer_name})`),
        'good',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر طباعة تذكرة المطبخ', 'Kitchen print failed'),
        'bad',
      );
    } finally {
      setPrintingId(null);
    }
  }

  if (!branchId) {
    return (
      <Alert tone="warn" title={t('تحديد الفرع مطلوب', 'Branch Required')}>
        {t(
          'اختر فرعاً من الشريط العلوي لعرض شاشة الباريستا اللحظية.',
          'Select a branch from the top bar to monitor its live Barista display.',
        )}
      </Alert>
    );
  }

  const showUndoToast = lastBumped && lastBumped.expiresAt > nowMs;
  const noteArrow = lang === 'ar' ? '↲' : '↳';

  const density = workflow.barista_card_density ?? 'compact';
  const configuredCols = workflow.barista_grid_columns ?? 0;
  const maxRows = workflow.barista_max_rows ?? 0;

  const computedCols = useMemo(() => {
    const w = viewportSize.width;
    if (configuredCols >= 2) {
      if (w < 768) return 1;
      if (w < 1024) return Math.min(configuredCols, 2);
      return Math.min(configuredCols, 6);
    }
    if (density === 'comfortable') {
      if (w >= 1440) return 3;
      if (w >= 900) return 2;
      return 1;
    }
    if (density === 'balanced') {
      if (w >= 1680) return 4;
      if (w >= 1180) return 3;
      if (w >= 760) return 2;
      return 1;
    }
    // compact (default): maximize orders visible on screen
    if (w >= 1600) return 5;
    if (w >= 1280) return 4;
    if (w >= 960) return 3;
    if (w >= 680) return 2;
    return 1;
  }, [configuredCols, density, viewportSize.width]);

  const rowHeightPx =
    maxRows > 0 && viewportSize.width >= 768
      ? Math.max(210, Math.floor((viewportSize.height - 155 - (maxRows - 1) * 10) / maxRows))
      : null;

  const kdsGridStyle = {
    '--kds-cols': String(computedCols),
    ...(rowHeightPx ? { '--kds-row-height': `${rowHeightPx}px` } : {}),
  } as CSSProperties;

  return (
    <div style={{ display: 'grid', gap: 10 }}>
      <div className="ops-kds-toolbar">
        <div className="ops-kds-toolbar-tabs">
          {(
            [
              ['all', t(`الكل (${tickets.length})`, `All (${tickets.length})`)],
              ['takeaway', t(`تيك أواي (${paidTakeawayTickets.length})`, `Takeaway (${paidTakeawayTickets.length})`)],
              ['delivery', t(`توصيل (${deliveryTickets.length})`, `Delivery (${deliveryTickets.length})`)],
              ['dine_in', t(`صالة (${dineInTickets.length})`, `Dine-in (${dineInTickets.length})`)],
              ['recent', t(`المنتهية (${recentTickets.length})`, `Done 1h (${recentTickets.length})`)],
            ] as const
          ).map(([key, label]) => (
            <Button
              key={key}
              variant={filter === key ? 'primary' : 'secondary'}
              size="compact"
              onClick={() => setFilter(key)}
            >
              {label}
            </Button>
          ))}
        </div>

        <div className="ops-kds-toolbar-actions">
          <Badge tone="neutral" mono>
            {new Date(nowMs).toLocaleTimeString([], {
              hour: '2-digit',
              minute: '2-digit',
              second: '2-digit',
            })}
          </Badge>
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'bad'}>
            {wsState === 'live'
              ? t('مباشر', 'Live')
              : wsState === 'reconnecting'
                ? t('إعادة اتصال...', 'Syncing...')
                : t('غير متصل', 'Offline')}
          </Badge>
          <Button
            variant={soundEnabled ? 'secondary' : 'ghost'}
            size="compact"
            onClick={() => setSoundEnabled((v) => !v)}
          >
            {soundEnabled ? t('🔔 صوت', '🔔 On') : t('🔕 صامت', '🔕 Off')}
          </Button>
          <Button
            variant="secondary"
            size="compact"
            onClick={() =>
              void playBaristaNotificationSound({
                preset: workflow.barista_sound_preset,
                customSound: workflow.barista_custom_sound,
              })
            }
          >
            {t('تجربة', 'Test')}
          </Button>
          <Button variant="secondary" size="compact" onClick={() => void toggleFullscreen()}>
            {isFullscreen ? t('تصغير', 'Exit') : t('ملء الشاشة', 'Fullscreen')}
          </Button>
          <Button
            variant="secondary"
            size="compact"
            icon="refresh"
            loading={loading}
            onClick={() => void loadQueue()}
          >
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      {workflow.barista_enable_keyboard_bump && numberBuffer && (
        <Alert
          tone="info"
          title={t(`رقم الطلب المدخل: #${numberBuffer}`, `Order Number: #${numberBuffer}`)}
          action={
            <div style={{ display: 'flex', gap: 6 }}>
              <Button size="compact" variant="primary" onClick={() => void handleBumpByNumber(numberBuffer)}>
                {t('إنهاء الآن', 'Bump Now')}
              </Button>
              <Button size="compact" variant="secondary" onClick={() => setNumberBuffer('')}>
                {t('مسح', 'Clear')}
              </Button>
            </div>
          }
        >
          {t('اضغط إدخال لتأكيد إنهاء هذا الطلب.', 'Press Enter to confirm bump.')}
        </Alert>
      )}

      {showUndoToast && (
        <Alert
          tone="warn"
          title={t(
            `تم إنهاء الطلب #${lastBumped.dailyNumber ?? lastBumped.orderId}`,
            `Completed Order #${lastBumped.dailyNumber ?? lastBumped.orderId}`,
          )}
          action={
            <Button
              size="compact"
              variant="secondary"
              loading={busyId === lastBumped.orderId}
              onClick={() => void handleUndoTakeaway(lastBumped.orderId, lastBumped.dailyNumber)}
            >
              {t('تراجع', 'Undo')}
            </Button>
          }
        >
          {t('يمكنك التراجع خلال 60 ثانية أو من تبويب المنتهية.', 'Undo within 60s or from Done tab.')}
        </Alert>
      )}

      {error && (
        <Alert
          tone="bad"
          action={
            <Button variant="secondary" size="compact" onClick={() => void loadQueue()}>
              {t('إعادة المحاولة', 'Retry')}
            </Button>
          }
        >
          {error}
        </Alert>
      )}

      {workflow.barista_workflow_mode === 'ticket_only' ? (
        <Surface>
          <div className="ids-table-state" style={{ paddingBlock: 42, display: 'grid', gap: 10, justifyItems: 'center' }}>
            <Icon name="printer" size={34} />
            <strong style={{ fontSize: 16 }}>
              {t('شاشة الباريستا متوقفة — وضع ورقة المطبخ فقط', 'Barista Display Disabled — Ticket Only Mode')}
            </strong>
            <div className="ids-muted" style={{ fontSize: 13, maxWidth: 520, textAlign: 'center', lineHeight: 1.6 }}>
              {t(
                'تم ضبط هذا الفرع على العمل بطباعة بون المطبخ فقط بدون شاشة باريستا. تُطبع التذاكر تلقائياً عند إرسال أو تعديل الطلبات، ويمكن تفعيل الشاشة من إعدادات المالك أو مدير الفرع.',
                'This branch is configured to operate with printed kitchen tickets only. Tickets auto-print on order submit/edit. Enable the screen in Owner or Branch Manager settings.',
              )}
            </div>
            <Button variant="secondary" size="compact" icon="refresh" loading={loading} onClick={() => void loadQueue()}>
              {t('فحص الإعدادات مجدداً', 'Recheck Mode')}
            </Button>
          </div>
        </Surface>
      ) : displayedTickets.length === 0 ? (
        <Surface>
          <div className="ids-table-state">
            <div style={{ fontSize: 15 }}>
              {filter === 'recent'
                ? t('لا توجد طلبات منتهية خلال آخر ساعة.', 'No completed orders in the last hour.')
                : t('لا توجد طلبات واردة حالياً.', 'No incoming orders right now.')}
            </div>
          </div>
        </Surface>
      ) : (
        <div
          className={`ops-kds-grid is-density-${density}${rowHeightPx ? ' has-max-rows' : ''}`}
          style={kdsGridStyle}
        >
          {displayedTickets.map((ticket) => {
            const elapsed = formatElapsed(ticket.created_at, nowMs);
            const isPaidTakeaway =
              ticket.order_type === 'takeaway' && ticket.payment_status === 'paid';
            const isDelivery = ticket.order_type === 'delivery';
            const isDineIn = ticket.order_type === 'dine_in';
            const isBumpable = isPaidTakeaway || isDelivery || isDineIn;
            const isRecentTab = filter === 'recent';
            const isLate = !isRecentTab && ticket.status !== 'ready' && elapsed.minutes >= 15;

            const takeawayFocusPos = isBumpable && !isRecentTab
              ? bumpableTickets.findIndex((x) => x.id === ticket.id)
              : -1;
            const isFocusedCard = takeawayFocusPos >= 0 && takeawayFocusPos === focusedTakeawayIdx;

            const hasOldDone = ticket.items.some(
              (i) => i.status === 'ready' || i.status === 'delivered' || i.status === 'completed',
            );
            const hasNewPending = ticket.items.some(
              (i) => i.status === 'pending' || i.status === 'preparing',
            );
            const isModifiedTicket =
              !isRecentTab && (Boolean(ticket.needs_kitchen_attention) || (hasOldDone && hasNewPending));

            const ticketColor = isRecentTab
              ? 'var(--ids-muted)'
              : isModifiedTicket
                ? 'var(--ids-warn, #f59e0b)'
                : isLate
                  ? 'var(--ids-danger)'
                  : isPaidTakeaway
                    ? 'var(--ids-success)'
                    : 'var(--ids-info)';

            const grouped = ticket.items.reduce<Record<string, typeof ticket.items>>((acc, item) => {
              const cat = item.category_name || t('عام', 'General');
              if (!acc[cat]) acc[cat] = [];
              acc[cat].push(item);
              return acc;
            }, {});
            if (isModifiedTicket) {
              Object.values(grouped).forEach((arr) => {
                arr.sort((a, b) => {
                  const aDone =
                    a.status === 'ready' || a.status === 'delivered' || a.status === 'completed'
                      ? 1
                      : 0;
                  const bDone =
                    b.status === 'ready' || b.status === 'delivered' || b.status === 'completed'
                      ? 1
                      : 0;
                  return aDone - bDone;
                });
              });
            }

            const typeLabel =
              ticket.order_type === 'dine_in'
                ? t(`صالة · طاولة ${ticket.table_number ?? '—'}`, `Dine-in · T${ticket.table_number ?? '—'}`)
                : isDelivery
                  ? t(
                      `توصيل${ticket.customer_name ? ` · ${ticket.customer_name}` : ''}${ticket.driver_name ? ` (${ticket.driver_name})` : ''}`,
                      `Delivery${ticket.customer_name ? ` · ${ticket.customer_name}` : ''}${ticket.driver_name ? ` (${ticket.driver_name})` : ''}`,
                    )
                  : t('تيك أواي · مدفوع', 'Takeaway · Paid');

            return (
              <article
                key={ticket.id}
                className={isModifiedTicket ? 'ops-ticket is-modified' : 'ops-ticket'}
                onDoubleClick={() => {
                  if (!isRecentTab && isBumpable && workflow.barista_enable_double_tap_bump) {
                    void handleDismissTakeaway(ticket);
                  }
                }}
                style={
                  {
                    '--ticket-color': ticketColor,
                    outline: isFocusedCard ? '2px solid var(--ids-accent)' : undefined,
                    outlineOffset: isFocusedCard ? 2 : undefined,
                    cursor:
                      !isRecentTab && isBumpable && workflow.barista_enable_double_tap_bump
                        ? 'pointer'
                        : undefined,
                  } as CSSProperties
                }
                title={
                  !isRecentTab && isBumpable && workflow.barista_enable_double_tap_bump
                    ? t('انقر نقراً مزدوجاً أو اضغط زر الإنهاء', 'Double-tap or click Dismiss to bump')
                    : undefined
                }
              >
                <header className="ops-ticket-top">
                  <div>
                    <strong className="ids-num" style={{ fontSize: 28, lineHeight: 1.1 }}>
                      #{ticket.daily_order_number ?? ticket.id}
                    </strong>
                    <div className="ids-muted" style={{ fontSize: 12.5, marginTop: 4 }}>
                      {typeLabel}
                    </div>
                  </div>
                  <div style={{ textAlign: 'end', display: 'grid', gap: 4, justifyItems: 'end' }}>
                    <div className="ops-ticket-time ids-num">{elapsed.label}</div>
                    {isModifiedTicket && (
                      <Badge tone="warn">
                        {t('إضافة جديدة · طلب معدّل', 'Modified · New Items')}
                      </Badge>
                    )}
                    <Badge tone={isPaidTakeaway ? 'good' : 'info'}>
                      {isRecentTab
                        ? t('منتهٍ', 'Completed')
                        : isPaidTakeaway
                          ? t('تيك أواي مدفوع', 'Paid Takeaway')
                          : ticket.order_type === 'delivery'
                            ? t('توصيل (الكاشير/الطيّار)', 'Delivery (Driver/Cashier)')
                            : t(`صالة · طاولة ${ticket.table_number ?? '—'}`, `Dine-in · T${ticket.table_number ?? '—'}`)}
                    </Badge>
                    {isLate && (
                      <span style={{ fontSize: 11.5, color: 'var(--ids-danger)', fontWeight: 700 }}>
                        {t('متأخر', 'Late')}
                      </span>
                    )}
                    {userRole !== 'employee' && (
                      <Button
                        variant="ghost"
                        size="compact"
                        icon="printer"
                        loading={printingId === ticket.id}
                        onClick={() => void handlePrintTicket(ticket)}
                      >
                        {t('طباعة', 'Print')}
                      </Button>
                    )}
                  </div>
                </header>

                <div className="ops-ticket-body">
                  {Object.entries(grouped).map(([category, items]) => (
                    <div key={category}>
                      <div className="ops-ticket-cat">{category}</div>
                      {items.map((item) => {
                        const isItemDone =
                          isModifiedTicket &&
                          (item.status === 'ready' ||
                            item.status === 'delivered' ||
                            item.status === 'completed');
                        const isItemNew =
                          isModifiedTicket &&
                          (item.status === 'pending' || item.status === 'preparing');
                        const itemCls = isItemNew
                          ? 'ops-ticket-item is-new-addition'
                          : isItemDone
                            ? 'ops-ticket-item is-already-done'
                            : 'ops-ticket-item';
                        return (
                          <div key={item.id} className={itemCls}>
                            <b className="ids-num">{item.quantity}×</b>
                            <div style={{ minWidth: 0, flex: 1 }}>
                              <div
                                style={{
                                  display: 'flex',
                                  alignItems: 'center',
                                  gap: 6,
                                  flexWrap: 'wrap',
                                }}
                              >
                                <span>
                                  {item.product_name}
                                  {item.variant_size && item.variant_size !== 'قياسي'
                                    ? ` (${item.variant_size})`
                                    : ''}
                                </span>
                                {isItemNew && (
                                  <Badge tone="accent">{t('+ جديد', '+ NEW')}</Badge>
                                )}
                                {isItemDone && (
                                  <span className="ops-done-tag">
                                    <Icon name="check" size={12} />
                                    {t('تم تحضيره', 'Done')}
                                  </span>
                                )}
                              </div>
                              {item.modifiers && item.modifiers.length > 0 && (
                                <div className="ops-ticket-note" style={{ color: 'var(--ids-accent)', fontWeight: 600 }}>
                                  {item.modifiers.map((m) => `+ ${m.modifier_name}`).join(' · ')}
                                </div>
                              )}
                              {item.notes && (
                                <div className="ops-ticket-note">
                                  <span>{noteArrow}</span>
                                  <span>{item.notes}</span>
                                </div>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  ))}
                  {ticket.notes && (
                    <div className="ops-ticket-note" style={{ marginTop: 6 }}>
                      <span>{noteArrow}</span>
                      <span>{ticket.notes}</span>
                    </div>
                  )}
                </div>

                <footer className="ops-ticket-footer">
                  {isRecentTab ? (
                    <Button
                      variant="secondary"
                      size="compact"
                      icon="refresh"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleUndoTakeaway(ticket.id, ticket.daily_order_number)}
                    >
                      {t('إعادة للشاشة (تراجع)', 'Restore to Screen')}
                    </Button>
                  ) : isPaidTakeaway ? (
                    <Button
                      variant="primary"
                      size="compact"
                      icon="check"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleDismissTakeaway(ticket)}
                    >
                      {t('تم التسليم · إخفاء', 'Delivered · Dismiss')}
                    </Button>
                  ) : isDelivery ? (
                    <Button
                      variant="primary"
                      size="compact"
                      icon="check"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleDismissTakeaway(ticket)}
                    >
                      {t('تم التحضير · إخفاء', 'Prepared · Bump')}
                    </Button>
                  ) : (
                    <Button
                      variant="primary"
                      size="compact"
                      icon="check"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleDismissTakeaway(ticket)}
                    >
                      {t('تم التحضير · إخفاء', 'Prepared · Bump')}
                    </Button>
                  )}
                </footer>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
