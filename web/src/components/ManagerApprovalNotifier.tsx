import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, useToast } from './iids';
import { apiClient, ApiError, type ApprovalRequestRecord } from '../lib/api';
import { playBaristaNotificationSound } from '../lib/baristaSound';
import { useI18n } from '../lib/i18n';
import { appRealtime } from '../lib/realtime';

export interface ManagerApprovalNotifierProps {
  branchId: number | null;
  onPendingCountChange: (count: number) => void;
  onOpenApprovals: () => void;
}

export function ManagerApprovalNotifier({
  branchId,
  onPendingCountChange,
  onOpenApprovals,
}: ManagerApprovalNotifierProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();
  const [latestPending, setLatestPending] = useState<ApprovalRequestRecord | null>(null);
  const [busy, setBusy] = useState(false);

  const refreshPending = useCallback(async () => {
    try {
      const res = await apiClient.listApprovalRequests({
        branchId,
        status: 'pending',
        limit: 5,
      });
      onPendingCountChange(res.pending_count);
      setLatestPending(res.items[0] ?? null);
    } catch {
      // ignore transient errors
    }
  }, [branchId, onPendingCountChange]);

  useEffect(() => {
    void refreshPending();
  }, [refreshPending]);

  useEffect(() => {
    const unsub = appRealtime.subscribeEvents((ev) => {
      if (ev.event === 'approval_request_created') {
        void playBaristaNotificationSound({ preset: 'bell' });
        pushToast(
          t('طلب موافقة جديد من الكاشير/النادل بانتظار المراجعة', 'New live approval request waiting'),
          'warn',
        );
        void refreshPending();
      } else if (ev.event === 'approval_request_updated') {
        void refreshPending();
      }
    });
    return unsub;
  }, [refreshPending, pushToast, t]);

  async function quickDecide(action: 'approve' | 'reject') {
    if (!latestPending) return;
    setBusy(true);
    try {
      if (action === 'approve') {
        await apiClient.approveApprovalRequest(latestPending.id);
        pushToast(t('تمت الموافقة بنجاح', 'Approved'), 'good');
      } else {
        await apiClient.rejectApprovalRequest(latestPending.id);
        pushToast(t('تم رفض الطلب وإشعار الموظف', 'Rejected'), 'warn');
      }
      await refreshPending();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تنفيذ القرار', 'Action failed'),
        'bad',
      );
      await refreshPending();
    } finally {
      setBusy(false);
    }
  }

  if (!latestPending) return null;

  return (
    <div style={{ marginBottom: 10 }}>
      <Alert
        tone="warn"
        title={t(
          `طلب موافقة فوري #${latestPending.id} من ${latestPending.requester_name}`,
          `Live Approval Request #${latestPending.id} from ${latestPending.requester_name}`,
        )}
      >
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            gap: 10,
            flexWrap: 'wrap',
          }}
        >
          <span>{latestPending.summary}</span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <Button
              size="compact"
              variant="primary"
              icon="check"
              loading={busy}
              onClick={() => void quickDecide('approve')}
            >
              {t('موافقة', 'Approve')}
            </Button>
            <Button
              size="compact"
              variant="danger"
              icon="close"
              loading={busy}
              onClick={() => void quickDecide('reject')}
            >
              {t('رفض', 'Reject')}
            </Button>
            <Button size="compact" variant="secondary" onClick={onOpenApprovals}>
              {t('عرض الكل', 'View All')}
            </Button>
          </div>
        </div>
      </Alert>
    </div>
  );
}
