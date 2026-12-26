import { useCallback, useEffect, useRef, useState } from 'react';
import { Badge, Button, Icon, useToast } from './iids';
import { apiClient, type WorkflowSettingsPayload } from '../lib/api';
import { playBaristaNotificationSound } from '../lib/baristaSound';
import { useI18n } from '../lib/i18n';
import { appRealtime } from '../lib/realtime';

interface ReadyAlertItem {
  key: string;
  orderId: number;
  dailyNumber: number | null;
  tableNumber: number | null;
  itemsCount: number;
  timestamp: string;
}

export interface WaiterReadyNotifierProps {
  branchId: number | null;
  onOpenOrders?: () => void;
}

export function WaiterReadyNotifier({ branchId, onOpenOrders }: WaiterReadyNotifierProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [alerts, setAlerts] = useState<ReadyAlertItem[]>([]);
  const [localMuted, setLocalMuted] = useState(false);
  const workflowRef = useRef<WorkflowSettingsPayload>({
    barista_workflow_mode: 'ticket_only',
    auto_print_customer_receipt: true,
    auto_print_kitchen_ticket: true,
    barista_enable_keyboard_bump: true,
    barista_enable_double_tap_bump: true,
    barista_auto_clear_minutes: 30,
    barista_sound_preset: 'chime',
    barista_custom_sound: '',
    barista_custom_sound_name: '',
    waiter_notifications_enabled: true,
    waiter_sound_enabled: true,
    waiter_sound_preset: 'chime',
    waiter_custom_sound: '',
    waiter_custom_sound_name: '',
  });
  const localMutedRef = useRef(localMuted);
  localMutedRef.current = localMuted;
  const recentEventTsRef = useRef<Map<number, number>>(new Map());

  const loadWorkflow = useCallback(async () => {
    if (!branchId) return;
    try {
      const wf = await apiClient.getWorkflowSettings(branchId);
      workflowRef.current = wf;
    } catch {
      // keep existing workflow preferences
    }
  }, [branchId]);

  useEffect(() => {
    void loadWorkflow();
  }, [loadWorkflow]);

  useEffect(() => {
    if (!branchId) return;
    const unsubscribe = appRealtime.subscribeEvents((ev) => {
      if (ev.event === 'settings_updated') {
        if (ev.branch_id === 0 || ev.branch_id === branchId) {
          void loadWorkflow();
        }
        return;
      }

      if (ev.event !== 'barista_order_ready') return;
      if (ev.branch_id !== 0 && ev.branch_id !== branchId) return;

      const wf = workflowRef.current;
      if (wf.waiter_notifications_enabled === false) return;

      const orderId = ev.entity_id;
      const now = Date.now();
      const prevTs = recentEventTsRef.current.get(orderId) ?? 0;
      if (now - prevTs < 3000) return;
      recentEventTsRef.current.set(orderId, now);

      void (async () => {
        let dailyNumber: number | null = null;
        let tableNumber: number | null = null;
        let itemsCount = 0;
        try {
          const detail = await apiClient.getPosOrder(orderId, branchId);
          dailyNumber = detail.daily_order_number;
          tableNumber = detail.table_number;
          itemsCount = detail.items.reduce((sum, it) => sum + Number(it.quantity || 0), 0);
        } catch {
          // fallback cleanly to raw order id
        }

        const displayNum = dailyNumber ?? orderId;
        const tablePart = tableNumber
          ? t(` (طاولة ${tableNumber})`, ` (Table ${tableNumber})`)
          : '';

        pushToast(
          t(
            `الطلب #${displayNum}${tablePart} جاهز للاستلام من الباريستا`,
            `Order #${displayNum}${tablePart} is ready from Barista`,
          ),
          'good',
        );

        setAlerts((prev) => [
          {
            key: `${orderId}-${now}`,
            orderId,
            dailyNumber,
            tableNumber,
            itemsCount,
            timestamp: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
          },
          ...prev.filter((a) => a.orderId !== orderId),
        ].slice(0, 8));

        if (wf.waiter_sound_enabled !== false && !localMutedRef.current) {
          void playBaristaNotificationSound({
            preset: wf.waiter_sound_preset || 'chime',
            customSound: wf.waiter_custom_sound || '',
          });
        }
      })();
    });

    return () => {
      unsubscribe();
    };
  }, [branchId, loadWorkflow, pushToast, t]);

  if (alerts.length === 0) return null;

  return (
    <div
      role="status"
      aria-live="polite"
      style={{
        marginBottom: 14,
        padding: '10px 14px',
        borderRadius: 12,
        border: '1px solid #345242',
        background: 'var(--ids-success-bg)',
        display: 'grid',
        gap: 8,
      }}
    >
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          gap: 8,
          flexWrap: 'wrap',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <Icon name="check" size={16} />
          <strong style={{ fontSize: 13.5, color: 'var(--ids-success)' }}>
            {t(
              `طلبات جاهزة من الباريستا (${alerts.length})`,
              `Ready Orders from Barista (${alerts.length})`,
            )}
          </strong>
        </div>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          <Button
            type="button"
            size="compact"
            variant="secondary"
            onClick={() => setLocalMuted((m) => !m)}
          >
            {localMuted ? t('تفعيل الصوت', 'Unmute') : t('كتم الصوت', 'Mute')}
          </Button>
          {onOpenOrders && (
            <Button
              type="button"
              size="compact"
              variant="primary"
              icon="orders"
              onClick={onOpenOrders}
            >
              {t('عرض الطلبات', 'View Orders')}
            </Button>
          )}
          <Button
            type="button"
            size="compact"
            variant="ghost"
            onClick={() => setAlerts([])}
          >
            {t('مسح الكل', 'Clear All')}
          </Button>
        </div>
      </div>

      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
        {alerts.map((item) => (
          <div
            key={item.key}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 8,
              padding: '6px 10px',
              borderRadius: 8,
              border: '1px solid #345242',
              background: 'var(--ids-panel)',
              fontSize: 12.5,
            }}
          >
            <Badge tone="good" mono>
              #{item.dailyNumber ?? item.orderId}
            </Badge>
            <span>
              {item.tableNumber
                ? t(`طاولة ${item.tableNumber}`, `Table ${item.tableNumber}`)
                : t('طلب صالة', 'Dine-in')}
              {item.itemsCount > 0 ? ` · ${item.itemsCount} ${t('صنف', 'item')}` : ''}
            </span>
            <span className="ids-muted ids-num" style={{ fontSize: 11 }}>
              {item.timestamp}
            </span>
            <button
              type="button"
              className="ids-input-action"
              title={t('تم الاستلام', 'Dismiss')}
              aria-label={t('تم الاستلام', 'Dismiss')}
              onClick={() => setAlerts((prev) => prev.filter((a) => a.key !== item.key))}
            >
              ✕
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
