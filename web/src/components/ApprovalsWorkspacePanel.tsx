import { useCallback, useEffect, useState } from 'react';
import { Alert, Badge, Button, Input, Pagination, Surface, useToast } from './iids';
import { apiClient, ApiError, type ApprovalRequestRecord } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

export interface ApprovalsWorkspacePanelProps {
  branchId: number | null;
}

export function ApprovalsWorkspacePanel({ branchId }: ApprovalsWorkspacePanelProps) {
  const { t, lang } = useI18n();
  const isAr = lang === 'ar';
  const { pushToast } = useToast();

  const [subTab, setSubTab] = useState<'pending' | 'history'>('pending');
  const [items, setItems] = useState<ApprovalRequestRecord[]>([]);
  const [pendingCount, setPendingCount] = useState(0);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [notesById, setNotesById] = useState<Record<number, string>>({});
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  useEffect(() => {
    setPage(1);
  }, [subTab, branchId]);

  const paginatedItems = items.slice((page - 1) * pageSize, page * pageSize);

  const loadList = useCallback(async () => {
    setLoading(true);
    try {
      const res = await apiClient.listApprovalRequests({
        branchId,
        status: subTab,
        limit: 100,
      });
      setItems(res.items);
      setPendingCount(res.pending_count);
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر تحميل طلبات الموافقة', 'Failed to load approval requests'),
        'bad',
      );
    } finally {
      setLoading(false);
    }
  }, [branchId, subTab, pushToast, t]);

  useEffect(() => {
    void loadList();
  }, [loadList]);

  useRealtimeReload(
    (ev) => ev.event === 'approval_request_created' || ev.event === 'approval_request_updated',
    () => void loadList(),
  );

  function actionLabel(type: ApprovalRequestRecord['action_type']): string {
    switch (type) {
      case 'discount':
        return t('تطبيق خصم', 'Discount');
      case 'cancel_order':
        return t('إلغاء طلب', 'Cancel Order');
      case 'cancel_invoice':
        return t('إلغاء فاتورة', 'Cancel Invoice');
      case 'edit_completed_order':
        return t('تعديل طلب مكتمل', 'Edit Completed Order');
      case 'waiter_remove_item':
        return t('حذف صنف (نادل)', 'Remove Item (Waiter)');
      case 'waiter_cancel_order':
        return t('إلغاء طلب (نادل)', 'Cancel Order (Waiter)');
      default:
        return type;
    }
  }

  function statusBadge(status: ApprovalRequestRecord['status']) {
    switch (status) {
      case 'pending':
        return <Badge tone="warn">{t('قيد الانتظار', 'Pending')}</Badge>;
      case 'approved':
        return <Badge tone="good">{t('تمت الموافقة', 'Approved')}</Badge>;
      case 'consumed':
        return <Badge tone="info">{t('تم التنفيذ', 'Applied')}</Badge>;
      case 'rejected':
        return <Badge tone="bad">{t('مرفوض', 'Rejected')}</Badge>;
      case 'cancelled':
        return <Badge tone="neutral">{t('ملغى من المرسل', 'Cancelled by Sender')}</Badge>;
    }
  }

  async function handleApprove(id: number) {
    setBusyId(id);
    try {
      await apiClient.approveApprovalRequest(id, notesById[id]?.trim() || undefined);
      pushToast(t('تمت الموافقة وإشعار الموظف فوراً', 'Approved & staff notified'), 'good');
      await loadList();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر الموافقة على الطلب', 'Approve failed'),
        'bad',
      );
      await loadList();
    } finally {
      setBusyId(null);
    }
  }

  async function handleReject(id: number) {
    setBusyId(id);
    try {
      await apiClient.rejectApprovalRequest(id, notesById[id]?.trim() || undefined);
      pushToast(t('تم رفض الطلب وإشعار الموظف', 'Rejected & staff notified'), 'warn');
      await loadList();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر رفض الطلب', 'Reject failed'),
        'bad',
      );
      await loadList();
    } finally {
      setBusyId(null);
    }
  }

  return (
    <Surface
      title={t('طلبات الموافقة الفورية', 'Live Approval Requests')}
      subtitle={t(
        'مراجعة طلبات الخصم وإلغاء الطلبات والفواتير وحذف الأصناف الواردة من الكاشير والنادل',
        'Review real-time discount, cancellation, and item removal requests from Cashier & Waiter',
      )}
      action={
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          <Button
            size="compact"
            variant={subTab === 'pending' ? 'primary' : 'secondary'}
            onClick={() => setSubTab('pending')}
          >
            {t(`قيد الانتظار (${pendingCount})`, `Pending (${pendingCount})`)}
          </Button>
          <Button
            size="compact"
            variant={subTab === 'history' ? 'primary' : 'secondary'}
            onClick={() => setSubTab('history')}
          >
            {t('السجل السابق', 'History')}
          </Button>
          <Button
            size="compact"
            variant="ghost"
            icon="refresh"
            loading={loading}
            onClick={() => void loadList()}
          >
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      }
    >
      {items.length === 0 ? (
        <Alert tone="info">
          {subTab === 'pending'
            ? t('لا توجد طلبات موافقة قيد الانتظار حالياً.', 'No pending approval requests right now.')
            : t('لا يوجد سجل طلبات سابقة حتى الآن.', 'No previous approval requests yet.')}
        </Alert>
      ) : (
        <>
        <div style={{ display: 'grid', gap: 10 }}>
          {paginatedItems.map((req) => (
            <div
              key={req.id}
              style={{
                display: 'grid',
                gap: 8,
                padding: 12,
                borderRadius: 10,
                border:
                  req.status === 'pending'
                    ? '1px solid var(--ids-warning-border)'
                    : '1px solid var(--ids-border)',
                background:
                  req.status === 'pending' ? 'var(--ids-warning-bg)' : 'var(--ids-raised)',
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
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <strong className="ids-num">#{req.id}</strong>
                  <Badge tone="accent">{actionLabel(req.action_type)}</Badge>
                  {statusBadge(req.status)}
                  {req.branch_name && <Badge tone="neutral">{req.branch_name}</Badge>}
                </div>
                <span className="ids-muted ids-num" style={{ fontSize: 11.5 }}>
                  {new Date(req.created_at).toLocaleString(isAr ? 'ar-EG' : 'en-GB')}
                </span>
              </div>

              <div style={{ display: 'grid', gap: 3 }}>
                <strong style={{ fontSize: 13.5 }}>{req.summary}</strong>
                <div className="ids-muted" style={{ fontSize: 12 }}>
                  {t('المرسل:', 'From:')} <strong>{req.requester_name}</strong> ({req.requester_role})
                  {req.target_order_id ? ` · ${t('طلب', 'Order')} #${req.target_order_id}` : ''}
                  {req.target_invoice_id ? ` · ${t('فاتورة', 'Invoice')} #${req.target_invoice_id}` : ''}
                </div>
                {req.reason && (
                  <div style={{ fontSize: 12.5 }}>
                    <span className="ids-muted">{t('السبب:', 'Reason:')}</span> {req.reason}
                  </div>
                )}
                {req.reviewer_name && req.status !== 'pending' && (
                  <div className="ids-muted" style={{ fontSize: 12 }}>
                    {t('تم القرار بواسطة:', 'Reviewed by:')} <strong>{req.reviewer_name}</strong>
                    {req.reviewer_note ? ` — ${req.reviewer_note}` : ''}
                  </div>
                )}
              </div>

              {req.status === 'pending' && (
                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: 'minmax(160px, 1fr) auto auto',
                    gap: 8,
                    alignItems: 'end',
                  }}
                >
                  <Input
                    label={t('ملاحظة اختيارية (تظهر للموظف)', 'Optional note (shown to staff)')}
                    value={notesById[req.id] ?? ''}
                    onChange={(e) =>
                      setNotesById((prev) => ({ ...prev, [req.id]: e.target.value }))
                    }
                    placeholder={t('سبب الرفض أو تعليق...', 'Reason or comment...')}
                  />
                  <Button
                    variant="primary"
                    size="compact"
                    icon="check"
                    loading={busyId === req.id}
                    onClick={() => void handleApprove(req.id)}
                  >
                    {t('موافقة', 'Approve')}
                  </Button>
                  <Button
                    variant="danger"
                    size="compact"
                    icon="close"
                    loading={busyId === req.id}
                    onClick={() => void handleReject(req.id)}
                  >
                    {t('رفض', 'Reject')}
                  </Button>
                </div>
              )}
            </div>
          ))}
        </div>
        <Pagination
          totalItems={items.length}
          page={page}
          pageSize={pageSize}
          pageSizeOptions={[10, 20, 40]}
          onPageChange={setPage}
          onPageSizeChange={setPageSize}
        />
        </>
      )}
    </Surface>
  );
}
