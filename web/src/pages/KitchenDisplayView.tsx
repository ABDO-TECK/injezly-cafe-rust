import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import {
  Alert,
  Badge,
  Button,
  StatCard,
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
import { useRealtimeReload } from '../lib/realtime';

function playKdsChime() {
  try {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = 'sine';
    osc.frequency.setValueAtTime(880, ctx.currentTime);
    osc.frequency.exponentialRampToValueAtTime(1175, ctx.currentTime + 0.14);
    gain.gain.setValueAtTime(0.14, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.35);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start();
    osc.stop(ctx.currentTime + 0.36);
    setTimeout(() => {
      void ctx.close();
    }, 500);
  } catch {
    // ignore Web Audio blocks without user gesture
  }
}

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
  const { t } = useI18n();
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
  });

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

  const seenTicketIdsRef = useRef<Set<number> | null>(null);
  const bufferTimeoutRef = useRef<number | null>(null);

  const loadQueue = useCallback(async () => {
    if (!branchId) return;
    setLoading(true);
    setError(null);
    try {
      const [queueData, recentData, wfData] = await Promise.all([
        apiClient.getKdsQueue(branchId),
        apiClient.getKdsRecent(branchId),
        apiClient.getWorkflowSettings(),
      ]);
      setTickets(queueData);
      setRecentTickets(recentData);
      setWorkflow(wfData);

      const pendingIds = queueData.filter((tk) => tk.status === 'pending').map((tk) => tk.id);
      if (seenTicketIdsRef.current === null) {
        seenTicketIdsRef.current = new Set(queueData.map((tk) => tk.id));
      } else {
        const hasNew = pendingIds.some((id) => !seenTicketIdsRef.current?.has(id));
        queueData.forEach((tk) => seenTicketIdsRef.current?.add(tk.id));
        if (hasNew && soundEnabled) {
          playKdsChime();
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
    document.addEventListener('fullscreenchange', onFsChange);
    return () => document.removeEventListener('fullscreenchange', onFsChange);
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

  const workflowModeBanner =
    workflow.barista_workflow_mode === 'ticket_only'
      ? t(
          'الوضع الحالي: طباعة بون المطبخ تلقائياً (ticket_only) — الشاشة تبقى متاحة للمتابعة اللحظية وإخفاء التيك أواي المدفوع.',
          'Mode: Auto Kitchen Ticket (ticket_only) — Display stays live for monitoring and paid takeaway bump.',
        )
      : workflow.barista_workflow_mode === 'screen_only'
        ? t(
            'الوضع الحالي: شاشة الباريستا فقط بدون طابعة مطبخ (screen_only).',
            'Mode: Barista Screen Only (screen_only).',
          )
        : t(
            'الوضع الحالي: الشاشة + طابعة البون معاً (screen_and_ticket).',
            'Mode: Screen + Kitchen Ticket (screen_and_ticket).',
          );

  const showUndoToast = lastBumped && lastBumped.expiresAt > nowMs;

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <div className="ids-page-head">
        <div>
          <div className="ids-eyebrow">{t('شاشة الباريستا · إنهاء التحضير لجميع الطلبات', 'BARISTA DISPLAY · UNIFIED KDS BUMP')}</div>
          <h1>
            {t('طلبات الباريستا الواردة', 'Incoming Barista Orders')}
            <span style={{ color: 'var(--ids-accent)' }}>.</span>
          </h1>
          <p>
            {t(
              'جميع الطلبات (التيك أواي والتوصيل والصالة) تُخفى من شاشة الباريستا عبر الزر أو النقر المزدوج أو رقم الطلب + Enter / Space وتبقى طلبات الصالة والتوصيل مفتوحة لدى الكاشير.',
              'All orders (Takeaway, Delivery, and Dine-in) bump from Barista via button, double-tap, or daily # + Enter / Space while Dine-in and Delivery remain open at Cashier.',
            )}
          </p>
        </div>

        <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <Badge tone="neutral" mono>
            {new Date(nowMs).toLocaleTimeString([], {
              hour: '2-digit',
              minute: '2-digit',
              second: '2-digit',
            })}
          </Badge>
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'bad'}>
            {wsState === 'live'
              ? t('تحديث لحظي مباشر', 'Live Updates')
              : wsState === 'reconnecting'
                ? t('إعادة اتصال...', 'Reconnecting...')
                : t('غير متصل', 'Offline')}
          </Badge>
          <Button
            variant={soundEnabled ? 'secondary' : 'ghost'}
            size="compact"
            onClick={() => setSoundEnabled((v) => !v)}
          >
            {soundEnabled ? t('🔔 الصوت مفعل', '🔔 Sound On') : t('🔕 صامت', '🔕 Muted')}
          </Button>
          <Button variant="secondary" size="compact" onClick={() => void toggleFullscreen()}>
            {isFullscreen ? t('إنهاء ملء الشاشة', 'Exit Fullscreen') : t('ملء الشاشة', 'Fullscreen')}
          </Button>
          <Button variant="secondary" size="compact" icon="refresh" loading={loading} onClick={() => void loadQueue()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      <Alert tone="info">{workflowModeBanner}</Alert>

      {workflow.barista_enable_keyboard_bump && numberBuffer && (
        <Alert
          tone="info"
          title={t(`رقم الطلب المدخل عبر لوحة المفاتيح: #${numberBuffer}`, `Typed Order Number: #${numberBuffer}`)}
          action={
            <div style={{ display: 'flex', gap: 6 }}>
              <Button size="compact" variant="primary" onClick={() => void handleBumpByNumber(numberBuffer)}>
                {t('تسليم الآن (Enter / Space)', 'Bump Now (Enter / Space)')}
              </Button>
              <Button size="compact" variant="secondary" onClick={() => setNumberBuffer('')}>
                {t('مسح (Esc)', 'Clear')}
              </Button>
            </div>
          }
        >
          {t(
            'اضغط Enter أو Space لإنهاء وإخفاء طلب التيك أواي المدفوع أو التوصيل بهذا الرقم الدقيق (طلب التوصيل يبقى مفتوحاً لدى الكاشير).',
            'Press Enter or Space to bump the exact daily order number for Paid Takeaway or Delivery (Delivery remains open at Cashier).',
          )}
        </Alert>
      )}

      {showUndoToast && (
        <Alert
          tone="warn"
          title={t(
            `تم تسليم الطلب #${lastBumped.dailyNumber ?? lastBumped.orderId}`,
            `Completed Order #${lastBumped.dailyNumber ?? lastBumped.orderId}`,
          )}
          action={
            <Button
              size="compact"
              variant="secondary"
              loading={busyId === lastBumped.orderId}
              onClick={() => void handleUndoTakeaway(lastBumped.orderId, lastBumped.dailyNumber)}
            >
              {t('تراجع (Ctrl+Z / Backspace)', 'Undo')}
            </Button>
          }
        >
          {t('يمكنك التراجع فوراً وإعادة التذكرة للشاشة خلال 60 ثانية أو من تبويب «المنتهية خلال آخر ساعة».', 'Undo within 60s or restore from the Recent 1h tab.')}
        </Alert>
      )}

      <div className="ids-stat-grid">
        <StatCard label={t('إجمالي الواردة', 'Incoming Queue')} value={<span className="ids-num">{tickets.length}</span>} icon="kitchen" />
        <StatCard label={t('طلبات قابلة للإنهاء', 'Bumpable Orders')} value={<span className="ids-num">{bumpableTickets.length}</span>} icon="bag" tone="good" />
        <StatCard label={t('طلبات التوصيل النشطة', 'Active Delivery')} value={<span className="ids-num">{deliveryTickets.length}</span>} icon="delivery" tone="info" />
        <StatCard label={t('المنتهية آخر ساعة', 'Recent (1h)')} value={<span className="ids-num">{recentTickets.length}</span>} icon="orders" tone="warn" />
      </div>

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

      <div className="ids-tabs">
        {(
          [
            ['all', t(`الكل (${tickets.length})`, `All (${tickets.length})`)],
            ['takeaway', t(`تيك أواي مدفوع (${paidTakeawayTickets.length})`, `Paid Takeaway (${paidTakeawayTickets.length})`)],
            ['delivery', t(`توصيل (${deliveryTickets.length})`, `Delivery (${deliveryTickets.length})`)],
            ['dine_in', t(`الصالة (${dineInTickets.length})`, `Dine-in (${dineInTickets.length})`)],
            ['recent', t(`المنتهية خلال آخر ساعة (${recentTickets.length})`, `Recent 1h (${recentTickets.length})`)],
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

      {displayedTickets.length === 0 ? (
        <Surface>
          <div className="ids-table-state">
            <div style={{ fontSize: 15 }}>
              {filter === 'recent'
                ? t('لا توجد طلبات تيك أواي منتهية خلال آخر ساعة.', 'No dismissed takeaways in the last hour.')
                : t('لا توجد تذاكر في هذه القائمة حالياً.', 'No barista tickets in this view right now.')}
            </div>
          </div>
        </Surface>
      ) : (
        <div className="ops-kds-grid">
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

            const ticketColor = isRecentTab
              ? 'var(--ids-muted)'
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
                className="ops-ticket"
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
                      {items.map((item) => (
                        <div key={item.id} className="ops-ticket-item">
                          <b className="ids-num">{item.quantity}×</b>
                          <div style={{ minWidth: 0 }}>
                            <div>
                              {item.product_name}
                              {item.variant_size && item.variant_size !== 'قياسي'
                                ? ` (${item.variant_size})`
                                : ''}
                            </div>
                            {item.modifiers && item.modifiers.length > 0 && (
                              <div className="ops-ticket-note" style={{ color: 'var(--ids-accent)', fontWeight: 600 }}>
                                {item.modifiers.map((m) => `+ ${m.modifier_name}`).join(' · ')}
                              </div>
                            )}
                            {item.notes && <div className="ops-ticket-note">↳ {item.notes}</div>}
                          </div>
                        </div>
                      ))}
                    </div>
                  ))}
                  {ticket.notes && (
                    <div className="ops-ticket-note" style={{ marginTop: 10 }}>
                      ↳ {ticket.notes}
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
                      size="touch"
                      icon="check"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleDismissTakeaway(ticket)}
                    >
                      {t('تم التسليم للعميل · إخفاء', 'Delivered · Dismiss')}
                    </Button>
                  ) : isDelivery ? (
                    <Button
                      variant="primary"
                      size="touch"
                      icon="check"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleDismissTakeaway(ticket)}
                    >
                      {t('تم التحضير · إخفاء (يبقى لدى الكاشير)', 'Prepared · Bump (Stays at Cashier)')}
                    </Button>
                  ) : (
                    <Button
                      variant="primary"
                      size="touch"
                      icon="check"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleDismissTakeaway(ticket)}
                    >
                      {t('تم التحضير · إخفاء (تبقى الطاولة مفتوحة)', 'Prepared · Bump (Table Stays Open)')}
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
