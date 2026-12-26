import { useEffect, useState } from 'react';
import { Alert, Badge, Button, useToast } from './iids';
import {
  apiClient,
  ApiError,
  type ApprovalActionType,
  type ApprovalRequestRecord,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { appRealtime } from '../lib/realtime';

export interface ApprovalRequestControlProps {
  branchId: number | null;
  actionType: ApprovalActionType;
  targetOrderId?: number | null;
  targetInvoiceId?: number | null;
  summary: string;
  reason?: string;
  payload?: Record<string, unknown>;
  compact?: boolean;
  onApproved: (req: ApprovalRequestRecord) => void;
  onRejected?: (req: ApprovalRequestRecord) => void;
}

export function ApprovalRequestControl({
  branchId,
  actionType,
  targetOrderId = null,
  targetInvoiceId = null,
  summary,
  reason,
  payload,
  compact = false,
  onApproved,
  onRejected,
}: ApprovalRequestControlProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [pending, setPending] = useState<ApprovalRequestRecord | null>(null);
  const [sending, setSending] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [lastRejectedNote, setLastRejectedNote] = useState<string | null>(null);

  useEffect(() => {
    if (!pending) return;
    let active = true;

    const handleUpdate = (req: ApprovalRequestRecord) => {
      if (!active || req.id !== pending.id) return;
      if (req.status === 'approved') {
        setPending(null);
        setLastRejectedNote(null);
        pushToast(
          t(
            `✓ تمت الموافقة على الطلب بواسطة ${req.reviewer_name ?? 'الإدارة'}`,
            `✓ Approved by ${req.reviewer_name ?? 'Management'}`,
          ),
          'good',
        );
        onApproved(req);
      } else if (req.status === 'rejected') {
        setPending(null);
        const noteText = req.reviewer_note?.trim()
          ? `${req.reviewer_name ?? ''}: ${req.reviewer_note}`
          : req.reviewer_name ?? t('الإدارة', 'Management');
        setLastRejectedNote(noteText);
        pushToast(
          t(
            `تم رفض الطلب من ${req.reviewer_name ?? 'الإدارة'}${req.reviewer_note ? ` — ${req.reviewer_note}` : ''}`,
            `Request rejected by ${req.reviewer_name ?? 'Management'}${req.reviewer_note ? ` — ${req.reviewer_note}` : ''}`,
          ),
          'bad',
        );
        onRejected?.(req);
      } else if (req.status === 'cancelled' || req.status === 'consumed') {
        setPending(null);
      }
    };

    const pollOnce = () => {
      void apiClient
        .getApprovalRequest(pending.id)
        .then(handleUpdate)
        .catch(() => {});
    };

    const unsub = appRealtime.subscribeEvents((ev) => {
      if (ev.event === 'approval_request_updated' && ev.entity_id === pending.id) {
        pollOnce();
      }
    });
    const timer = window.setInterval(pollOnce, 3000);

    return () => {
      active = false;
      unsub();
      window.clearInterval(timer);
    };
  }, [pending?.id, onApproved, onRejected, pushToast, t]);

  async function handleSend() {
    if (!branchId) {
      pushToast(t('الفرع غير محدد', 'Branch is missing'), 'bad');
      return;
    }
    setSending(true);
    setLastRejectedNote(null);
    try {
      const created = await apiClient.createApprovalRequest({
        branch_id: branchId,
        action_type: actionType,
        target_order_id: targetOrderId,
        target_invoice_id: targetInvoiceId,
        summary,
        reason: reason?.trim() || undefined,
        payload,
      });
      setPending(created);
      pushToast(
        t(
          'تم إرسال طلب الموافقة للمالك ومدير الفرع فوراً',
          'Approval request sent to Owner & Branch Manager',
        ),
        'info',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر إرسال طلب الموافقة', 'Failed to send approval request'),
        'bad',
      );
    } finally {
      setSending(false);
    }
  }

  async function handleCancel() {
    if (!pending) return;
    setCancelling(true);
    try {
      await apiClient.cancelApprovalRequest(pending.id);
      setPending(null);
      pushToast(
        t('تم إلغاء طلب الموافقة وإزالته من قائمة الانتظار', 'Approval request cancelled'),
        'info',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر إلغاء طلب الموافقة', 'Failed to cancel approval request'),
        'bad',
      );
    } finally {
      setCancelling(false);
    }
  }

  return (
    <div
      style={{
        display: 'grid',
        gap: 6,
        padding: compact ? '6px 8px' : '9px 10px',
        borderRadius: 8,
        border: '1px dashed var(--ids-border-strong)',
        background: 'var(--ids-raised)',
      }}
    >
      {pending ? (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
            <Badge tone="warn">
              {t('بانتظار موافقة الإدارة...', 'Waiting for approval...')}
            </Badge>
            <span className="ids-muted ids-num" style={{ fontSize: 11 }}>
              #{pending.id}
            </span>
          </div>
          <Button
            type="button"
            size="compact"
            variant="danger"
            loading={cancelling}
            onClick={() => void handleCancel()}
          >
            {t('إلغاء الطلب', 'Cancel Request')}
          </Button>
        </div>
      ) : (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
          }}
        >
          {!compact && (
            <span className="ids-muted" style={{ fontSize: 11.5 }}>
              {t(
                'أو أرسل إشعاراً مباشراً للمدير/المالك للموافقة دون كتابة كلمة المرور:',
                'Or send a live approval request without typing a password:',
              )}
            </span>
          )}
          <Button
            type="button"
            size="compact"
            variant="secondary"
            icon="bell"
            loading={sending}
            onClick={() => void handleSend()}
          >
            {t('إرسال طلب موافقة فوري', 'Send Live Approval Request')}
          </Button>
        </div>
      )}

      {lastRejectedNote && (
        <Alert tone="bad">
          {t(`تم رفض الطلب السابق (${lastRejectedNote})`, `Previous request rejected (${lastRejectedNote})`)}
        </Alert>
      )}
    </div>
  );
}
