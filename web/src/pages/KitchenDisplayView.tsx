import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import {
  Alert,
  Badge,
  Button,
  StatCard,
  Surface,
  useToast,
} from '../components/iids';
import { apiClient, ApiError, type KdsTicket, type OrderStatus, type UserRole } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useBranchRealtime } from '../lib/realtime';

function playKdsChime() {
  try {
    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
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

export interface KitchenDisplayViewProps {
  branchId: number | null;
  userRole: UserRole;
}

export function KitchenDisplayView({ branchId, userRole }: KitchenDisplayViewProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [tickets, setTickets] = useState<KdsTicket[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<'all' | 'pending' | 'preparing' | 'ready'>('all');
  const [busyId, setBusyId] = useState<number | null>(null);
  const [busyItemId, setBusyItemId] = useState<number | null>(null);
  const [printingId, setPrintingId] = useState<number | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [soundEnabled, setSoundEnabled] = useState(true);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const seenTicketIdsRef = useRef<Set<number> | null>(null);

  const loadQueue = useCallback(async () => {
    if (!branchId) return;
    setLoading(true);
    setError(null);
    try {
      const data = await apiClient.getKdsQueue(branchId);
      setTickets(data);
      const pendingIds = data.filter((tk) => tk.status === 'pending').map((tk) => tk.id);
      if (seenTicketIdsRef.current === null) {
        seenTicketIdsRef.current = new Set(data.map((tk) => tk.id));
      } else {
        const hasNew = pendingIds.some((id) => !seenTicketIdsRef.current?.has(id));
        data.forEach((tk) => seenTicketIdsRef.current?.add(tk.id));
        if (hasNew && soundEnabled) {
          playKdsChime();
        }
      }
    } catch (err) {
      setError(err instanceof ApiError ? err.message : t('تعذر تحميل قائمة المطبخ', 'Failed to load kitchen queue'));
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

  async function handleToggleItemReady(orderId: number, itemId: number, currentStatus: string) {
    if (!branchId || !canKitchenAction) return;
    setBusyItemId(itemId);
    const nextStatus = currentStatus === 'ready' ? 'preparing' : 'ready';
    try {
      const updatedTicket = await apiClient.updateOrderItemStatus(
        orderId,
        itemId,
        nextStatus,
        branchId,
      );
      setTickets((prev) => prev.map((tk) => (tk.id === orderId ? updatedTicket : tk)));
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحديث الصنف', 'Item update failed'), 'bad');
    } finally {
      setBusyItemId(null);
    }
  }

  useEffect(() => {
    void loadQueue();
  }, [loadQueue]);

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const wsState = useBranchRealtime(branchId, (ev) => {
    if (
      ev.event === 'order_created' ||
      ev.event === 'order_status_changed' ||
      ev.event === 'order_paid' ||
      ev.event === 'order_cancelled'
    ) {
      void loadQueue();
    }
  });

  const canKitchenAction =
    userRole === 'employee' || userRole === 'branch_manager' || userRole === 'owner';
  const canHandoffAction =
    userRole === 'waiter' ||
    userRole === 'cashier' ||
    userRole === 'branch_manager' ||
    userRole === 'owner';

  async function handleTransition(ticket: KdsTicket, next: OrderStatus) {
    if (!branchId) return;
    setBusyId(ticket.id);
    try {
      await apiClient.transitionOrderStatus(ticket.id, next, branchId);
      pushToast(
        t(`تم تحديث الطلب #${ticket.daily_order_number ?? ticket.id}`, `Updated Order #${ticket.daily_order_number ?? ticket.id}`),
        'good',
      );
      await loadQueue();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحديث الحالة', 'Update failed'), 'bad');
    } finally {
      setBusyId(null);
    }
  }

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

  const filtered = useMemo(() => {
    if (filter === 'all') return tickets;
    return tickets.filter((item) => item.status === filter);
  }, [tickets, filter]);

  const counts = useMemo(
    () => ({
      total: tickets.length,
      pending: tickets.filter((x) => x.status === 'pending').length,
      preparing: tickets.filter((x) => x.status === 'preparing').length,
      ready: tickets.filter((x) => x.status === 'ready').length,
    }),
    [tickets],
  );

  if (!branchId) {
    return (
      <Alert tone="warn" title={t('تحديد الفرع مطلوب', 'Branch Required')}>
        {t(
          'اختر فرعاً من الشريط العلوي لعرض شاشة المطبخ اللحظية.',
          'Select a branch from the top bar to monitor its live KDS queue.',
        )}
      </Alert>
    );
  }

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <div className="ids-page-head">
        <div>
          <div className="ids-eyebrow">{t('شاشة المطبخ اللحظية', 'LIVE KITCHEN DISPLAY · KDS')}</div>
          <h1>
            {t('قائمة التحضير', 'Kitchen queue')}
            <span style={{ color: 'var(--ids-accent)' }}>.</span>
          </h1>
          <p>
            {t(
              'مرتبة من الأقدم إلى الأحدث مع تجميع الأصناف حسب الفئة وتحديث لحظي عبر WebSockets.',
              'Oldest-first queue grouped by category with real-time WebSocket updates.',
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
              ? t('بث مباشر WebSocket', 'WebSocket Live')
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

      <div className="ids-stat-grid">
        <StatCard label={t('إجمالي النشطة', 'Active Tickets')} value={<span className="ids-num">{counts.total}</span>} icon="kitchen" />
        <StatCard label={t('طلبات جديدة', 'New / Pending')} value={<span className="ids-num">{counts.pending}</span>} icon="orders" tone="info" />
        <StatCard label={t('قيد التحضير', 'Preparing')} value={<span className="ids-num">{counts.preparing}</span>} icon="shift" tone="warn" />
        <StatCard label={t('جاهز للتسليم', 'Ready Handoff')} value={<span className="ids-num">{counts.ready}</span>} icon="check" tone="good" />
      </div>

      {error && (
        <Alert tone="bad" action={<Button variant="secondary" size="compact" onClick={() => void loadQueue()}>{t('إعادة المحاولة', 'Retry')}</Button>}>
          {error}
        </Alert>
      )}

      <div className="ids-tabs">
        {(
          [
            ['all', t(`الكل (${counts.total})`, `All (${counts.total})`)],
            ['pending', t(`جديد (${counts.pending})`, `New (${counts.pending})`)],
            ['preparing', t(`قيد التحضير (${counts.preparing})`, `Preparing (${counts.preparing})`)],
            ['ready', t(`جاهز (${counts.ready})`, `Ready (${counts.ready})`)],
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

      {filtered.length === 0 ? (
        <Surface>
          <div className="ids-table-state">
            <div style={{ fontSize: 15 }}>{t('لا توجد تذاكر مطبخ في هذه الحالة حالياً.', 'No kitchen tickets in this state right now.')}</div>
          </div>
        </Surface>
      ) : (
        <div className="ops-kds-grid">
          {filtered.map((ticket) => {
            const elapsed = formatElapsed(ticket.created_at, nowMs);
            const isLate = ticket.status !== 'ready' && elapsed.minutes >= 15;
            const ticketColor =
              ticket.status === 'ready'
                ? 'var(--ids-success)'
                : isLate
                  ? 'var(--ids-danger)'
                  : ticket.status === 'preparing'
                    ? 'var(--ids-warning)'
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
                : ticket.order_type === 'delivery'
                  ? t(`توصيل${ticket.customer_name ? ` · ${ticket.customer_name}` : ''}`, `Delivery`)
                  : t('تيك أواي', 'Takeaway');

            const statusText =
              ticket.status === 'pending'
                ? t('جديد', 'New')
                : ticket.status === 'preparing'
                  ? t('قيد التحضير', 'Preparing')
                  : t('جاهز', 'Ready');

            return (
              <article
                key={ticket.id}
                className="ops-ticket"
                style={{ '--ticket-color': ticketColor } as CSSProperties}
              >
                <header className="ops-ticket-top">
                  <div>
                    <strong className="ids-num">#{ticket.daily_order_number ?? ticket.id}</strong>
                    <div className="ids-muted" style={{ fontSize: 12 }}>
                      {typeLabel}
                    </div>
                  </div>
                  <div style={{ textAlign: 'end', display: 'grid', gap: 4, justifyItems: 'end' }}>
                    <div className="ops-ticket-time ids-num">{elapsed.label}</div>
                    <div style={{ fontSize: 11.5, color: ticketColor, fontWeight: 600 }}>
                      {statusText}
                      {isLate ? t(' · متأخر', ' · Late') : ''}
                    </div>
                    <Button
                      variant="ghost"
                      size="compact"
                      icon="printer"
                      loading={printingId === ticket.id}
                      onClick={() => void handlePrintTicket(ticket)}
                    >
                      {t('طباعة', 'Print')}
                    </Button>
                  </div>
                </header>

                <div className="ops-ticket-body">
                  {Object.entries(grouped).map(([category, items]) => (
                    <div key={category}>
                      <div className="ops-ticket-cat">{category}</div>
                      {items.map((item) => (
                        <div key={item.id} className="ops-ticket-item" style={{ justifyContent: 'space-between', alignItems: 'center' }}>
                          <div style={{ display: 'flex', gap: 8, minWidth: 0 }}>
                            <b className="ids-num">{item.quantity}×</b>
                            <div style={{ minWidth: 0 }}>
                              <div
                                style={{
                                  textDecoration: item.status === 'ready' ? 'line-through' : 'none',
                                  opacity: item.status === 'ready' ? 0.65 : 1,
                                }}
                              >
                                {item.product_name}
                                {item.variant_size && item.variant_size !== 'قياسي' ? ` (${item.variant_size})` : ''}
                              </div>
                              {item.notes && <div className="ops-ticket-note">↳ {item.notes}</div>}
                            </div>
                          </div>
                          {canKitchenAction && (
                            <Button
                              variant={item.status === 'ready' ? 'primary' : 'secondary'}
                              size="compact"
                              loading={busyItemId === item.id}
                              onClick={() => void handleToggleItemReady(ticket.id, item.id, item.status)}
                            >
                              {item.status === 'ready' ? t('✓ جاهز', '✓ Ready') : t('تجهيز', 'Ready?')}
                            </Button>
                          )}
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
                  {ticket.status === 'pending' && canKitchenAction && (
                    <Button
                      variant="primary"
                      size="touch"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleTransition(ticket, 'preparing')}
                    >
                      {t('بدء التحضير', 'Start Preparing')}
                    </Button>
                  )}

                  {ticket.status === 'preparing' && canKitchenAction && (
                    <Button
                      variant="primary"
                      size="touch"
                      icon="check"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleTransition(ticket, 'ready')}
                    >
                      {t('تم التحضير (جاهز)', 'Mark Ready')}
                    </Button>
                  )}

                  {ticket.status === 'ready' && canHandoffAction && (
                    <Button
                      variant="secondary"
                      size="touch"
                      icon="arrow"
                      fullWidth
                      loading={busyId === ticket.id}
                      onClick={() => void handleTransition(ticket, 'delivered')}
                    >
                      {t('تأكيد التسليم', 'Complete Handoff')}
                    </Button>
                  )}

                  {ticket.status === 'ready' && !canHandoffAction && (
                    <Badge tone="good">{t('بانتظار استلام النادل / الكاشير', 'Awaiting Waiter / Cashier Pickup')}</Badge>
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
