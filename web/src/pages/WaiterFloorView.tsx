import { useCallback, useEffect, useMemo, useState, type FormEvent } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
  Icon,
  Input,
  Select,
  StatCard,
  Surface,
  useToast,
  type TableColumn,
} from '../components/iids';
import {
  apiClient,
  ApiError,
  type FloorTableSummary,
  type PosCatalogPayload,
  type ReservationStatus,
  type TableRequest,
  type TableReservation,
  type TableStatus,
  type UserRole,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useBranchRealtime } from '../lib/realtime';

function tableTone(status: TableStatus): 'good' | 'warn' | 'info' {
  switch (status) {
    case 'available':
      return 'good';
    case 'occupied':
      return 'warn';
    case 'reserved':
      return 'info';
  }
}

export interface WaiterFloorViewProps {
  tab: 'floor' | 'requests';
  branchId: number | null;
  userRole: UserRole;
}

export function WaiterFloorView({ tab, branchId, userRole }: WaiterFloorViewProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [tables, setTables] = useState<FloorTableSummary[]>([]);
  const [reservations, setReservations] = useState<TableReservation[]>([]);
  const [requests, setRequests] = useState<TableRequest[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [areaFilter, setAreaFilter] = useState<string>('all');
  const [selectedTableId, setSelectedTableId] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  // Quick Dine-In Order Dialog
  const [quickOrderOpen, setQuickOrderOpen] = useState(false);
  const [catalog, setCatalog] = useState<PosCatalogPayload | null>(null);
  const [quickCart, setQuickCart] = useState<Record<string, { productId: number; variantId: number | null; name: string; qty: number }>>({});
  const [quickNotes, setQuickNotes] = useState('');

  // Reservation Dialog
  const [resDialogOpen, setResDialogOpen] = useState(false);
  const [resCustomer, setResCustomer] = useState('');
  const [resPhone, setResPhone] = useState('');
  const [resPersons, setResPersons] = useState('2');
  const [resDateTime, setResDateTime] = useState(() => {
    const dt = new Date(Date.now() + 3600_000);
    return dt.toISOString().slice(0, 16);
  });

  // New Table Request Dialog
  const [reqDialogOpen, setReqDialogOpen] = useState(false);
  const [reqCapacity, setReqCapacity] = useState('4');
  const [reqLocation, setReqLocation] = useState('الصالة الرئيسية');
  const [reqNotes, setReqNotes] = useState('');

  const loadData = useCallback(async () => {
    if (!branchId) return;
    setLoading(true);
    setError(null);
    try {
      const [tbls, resList, reqList] = await Promise.all([
        apiClient.getFloorTables(branchId),
        apiClient.listReservations(branchId),
        apiClient.listTableRequests(branchId),
      ]);
      setTables(tbls);
      setReservations(resList);
      setRequests(reqList);
      setSelectedTableId((prev) => {
        if (prev && tbls.some((tb) => tb.id === prev)) return prev;
        return tbls[0]?.id ?? null;
      });
    } catch (err) {
      setError(err instanceof ApiError ? err.message : t('تعذر تحميل بيانات الصالة', 'Failed to load floor state'));
    } finally {
      setLoading(false);
    }
  }, [branchId, t]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const wsState = useBranchRealtime(branchId, (ev) => {
    if (
      ev.event === 'table_updated' ||
      ev.event === 'order_created' ||
      ev.event === 'order_status_changed' ||
      ev.event === 'order_paid' ||
      ev.event === 'order_cancelled' ||
      ev.event === 'reservation_updated' ||
      ev.event === 'table_request_updated'
    ) {
      void loadData();
    }
  });

  const areas = useMemo(() => {
    const set = new Set<string>();
    tables.forEach((tb) => {
      if (tb.location) set.add(tb.location);
    });
    return Array.from(set);
  }, [tables]);

  const filteredTables = useMemo(() => {
    if (areaFilter === 'all') return tables;
    return tables.filter((tb) => tb.location === areaFilter);
  }, [tables, areaFilter]);

  const selectedTable = tables.find((tb) => tb.id === selectedTableId) ?? null;

  const canApproveRequests = userRole === 'owner' || userRole === 'branch_manager';

  async function openQuickOrderModal() {
    if (!branchId || !selectedTable) return;
    setQuickCart({});
    setQuickNotes('');
    setQuickOrderOpen(true);
    try {
      const cat = await apiClient.getPosCatalog(branchId);
      setCatalog(cat);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل القائمة', 'Catalog load failed'), 'bad');
    }
  }

  async function submitQuickOrder() {
    if (!branchId || !selectedTable) return;
    const items = Object.values(quickCart).map((entry) => ({
      product_id: entry.productId,
      variant_id: entry.variantId,
      quantity: entry.qty,
    }));
    if (items.length === 0) return;

    setBusy(true);
    try {
      const created = await apiClient.createPosOrder({
        branch_id: branchId,
        order_type: 'dine_in',
        table_id: selectedTable.id,
        notes: quickNotes.trim() || undefined,
        items,
      });
      pushToast(
        t(`تم إرسال طلب الطاولة ${selectedTable.number} (#${created.daily_order_number ?? created.id})`, `Order #${created.daily_order_number ?? created.id} sent to kitchen`),
        'good',
      );
      setQuickOrderOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إنشاء الطلب', 'Order failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleTableStatusChange(status: TableStatus) {
    if (!branchId || !selectedTable) return;
    setBusy(true);
    try {
      await apiClient.updateTableStatus(selectedTable.id, status, branchId);
      pushToast(t('تم تحديث حالة الطاولة', 'Table status updated'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحديث الطاولة', 'Update failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleMarkDelivered(orderId: number) {
    if (!branchId) return;
    setBusy(true);
    try {
      await apiClient.transitionOrderStatus(orderId, 'delivered', branchId);
      pushToast(t('تم تأكيد تسليم الطلب للطاولة', 'Order marked delivered'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تأكيد التسليم', 'Handoff failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateReservation(e: FormEvent) {
    e.preventDefault();
    if (!branchId || !selectedTable) return;
    setBusy(true);
    try {
      await apiClient.createReservation({
        branch_id: branchId,
        table_id: selectedTable.id,
        customer_name: resCustomer.trim(),
        customer_phone: resPhone.trim() || undefined,
        reservation_datetime: new Date(resDateTime).toISOString(),
        persons: Math.max(1, Number(resPersons) || 2),
      });
      pushToast(t('تم تأكيد الحجز', 'Reservation confirmed'), 'good');
      setResDialogOpen(false);
      setResCustomer('');
      setResPhone('');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الحجز', 'Reservation failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleReservationAction(id: number, status: ReservationStatus) {
    if (!branchId) return;
    setBusy(true);
    try {
      await apiClient.updateReservationStatus(id, status, branchId);
      pushToast(t('تم تحديث الحجز', 'Reservation updated'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل تحديث الحجز', 'Reservation update failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateTableRequest(e: FormEvent) {
    e.preventDefault();
    if (!branchId) return;
    setBusy(true);
    try {
      await apiClient.createTableRequest({
        branch_id: branchId,
        capacity: Math.max(1, Number(reqCapacity) || 4),
        location: reqLocation.trim() || undefined,
        notes: reqNotes.trim() || undefined,
      });
      pushToast(t('تم إرسال طلب الطاولة لمدير الفرع', 'Table request submitted'), 'good');
      setReqDialogOpen(false);
      setReqNotes('');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل إرسال الطلب', 'Request failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleRespondRequest(id: number, approve: boolean) {
    if (!branchId) return;
    setBusy(true);
    try {
      await apiClient.respondTableRequest(id, approve, branchId);
      pushToast(
        approve
          ? t('تمت الموافقة وإضافة الطاولة الجديدة للصالة', 'Approved — new table added to branch')
          : t('تم رفض طلب الطاولة', 'Table request rejected'),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر معالجة الطلب', 'Action failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  if (!branchId) {
    return (
      <Alert tone="warn" title={t('تحديد الفرع مطلوب', 'Branch Selection Required')}>
        {t('اختر فرعاً من الشريط العلوي لعرض صالة الطاولات والحجوزات.', 'Select a branch from the top bar to view floor tables and reservations.')}
      </Alert>
    );
  }

  const counts = {
    available: tables.filter((tb) => tb.status === 'available').length,
    occupied: tables.filter((tb) => tb.status === 'occupied').length,
    reserved: tables.filter((tb) => tb.status === 'reserved').length,
    withOrder: tables.filter((tb) => tb.active_order_id !== null).length,
  };

  const reservationColumns: TableColumn<TableReservation>[] = [
    { key: 'table', header: t('الطاولة', 'Table'), numeric: true, render: (r) => `#${r.table_number}` },
    { key: 'customer', header: t('العميل', 'Guest'), render: (r) => r.customer_name },
    { key: 'persons', header: t('الأفراد', 'Guests'), numeric: true, render: (r) => r.persons },
    {
      key: 'time',
      header: t('الموعد', 'Time'),
      numeric: true,
      render: (r) => new Date(r.reservation_datetime).toLocaleString(),
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (r) => (
        <Badge tone={r.status === 'confirmed' ? 'info' : r.status === 'completed' ? 'good' : 'bad'}>
          {r.status}
        </Badge>
      ),
    },
    {
      key: 'actions',
      header: t('إجراء', 'Actions'),
      render: (r) =>
        r.status === 'confirmed' || r.status === 'pending' ? (
          <div style={{ display: 'flex', gap: 6 }}>
            <Button variant="primary" size="compact" disabled={busy} onClick={() => void handleReservationAction(r.id, 'completed')}>
              {t('تسجيل الحضور', 'Seat')}
            </Button>
            <Button variant="danger" size="compact" disabled={busy} onClick={() => void handleReservationAction(r.id, 'cancelled')}>
              {t('إلغاء', 'Cancel')}
            </Button>
          </div>
        ) : (
          '—'
        ),
    },
  ];

  const requestColumns: TableColumn<TableRequest>[] = [
    { key: 'waiter', header: t('مقدم الطلب', 'Requester'), render: (r) => r.waiter_name },
    { key: 'capacity', header: t('المقاعد', 'Seats'), numeric: true, render: (r) => r.capacity },
    { key: 'location', header: t('الموقع', 'Area'), render: (r) => r.location ?? '—' },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (r) => (
        <Badge tone={r.status === 'approved' ? 'good' : r.status === 'rejected' ? 'bad' : 'warn'}>
          {r.status}
        </Badge>
      ),
    },
    {
      key: 'actions',
      header: t('القرار', 'Decision'),
      render: (r) =>
        r.status === 'pending' && canApproveRequests ? (
          <div style={{ display: 'flex', gap: 6 }}>
            <Button variant="primary" size="compact" disabled={busy} onClick={() => void handleRespondRequest(r.id, true)}>
              {t('اعتماد وإنشاء', 'Approve')}
            </Button>
            <Button variant="danger" size="compact" disabled={busy} onClick={() => void handleRespondRequest(r.id, false)}>
              {t('رفض', 'Reject')}
            </Button>
          </div>
        ) : (
          r.response_notes ?? '—'
        ),
    },
  ];

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <div className="ids-page-head">
        <div>
          <div className="ids-eyebrow">{t('إدارة الصالة والطاولات', 'FLOOR & TABLE OPERATIONS')}</div>
          <h1>
            {tab === 'floor' ? t('خريطة الطاولات', 'Floor & tables') : t('الحجوزات وطلبات الطاولات', 'Reservations & requests')}
            <span style={{ color: 'var(--ids-accent)' }}>.</span>
          </h1>
          <p>{t('متابعة لحظية للطاولات والطلبات المفتوحة والحجوزات.', 'Real-time tracking of tables, open tickets, and bookings.')}</p>
        </div>

        <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'bad'}>
            {wsState === 'live' ? t('مباشر', 'Live') : wsState === 'reconnecting' ? t('إعادة اتصال', 'Syncing') : t('منقطع', 'Offline')}
          </Badge>
          <Button variant="secondary" size="compact" icon="plus" onClick={() => setReqDialogOpen(true)}>
            {t('طلب طاولة إضافية', 'Request Table')}
          </Button>
          <Button variant="secondary" size="compact" icon="refresh" loading={loading} onClick={() => void loadData()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      {error && <Alert tone="bad">{error}</Alert>}

      {tab === 'floor' ? (
        <>
          <div className="ids-stat-grid">
            <StatCard label={t('متاحة', 'Available')} value={<span className="ids-num">{counts.available}</span>} icon="dine" tone="good" />
            <StatCard label={t('مشغولة', 'Occupied')} value={<span className="ids-num">{counts.occupied}</span>} icon="pos" tone="warn" />
            <StatCard label={t('محجوزة', 'Reserved')} value={<span className="ids-num">{counts.reserved}</span>} icon="shift" tone="info" />
            <StatCard label={t('طلبات مفتوحة', 'Active Tickets')} value={<span className="ids-num">{counts.withOrder}</span>} icon="orders" tone="accent" />
          </div>

          <div className="ids-tabs">
            <Button variant={areaFilter === 'all' ? 'primary' : 'secondary'} size="compact" onClick={() => setAreaFilter('all')}>
              {t('جميع المناطق', 'All Areas')}
            </Button>
            {areas.map((area) => (
              <Button key={area} variant={areaFilter === area ? 'primary' : 'secondary'} size="compact" onClick={() => setAreaFilter(area)}>
                {area}
              </Button>
            ))}
          </div>

          <div className="ops-floor-layout">
            <div className="ops-floor-grid">
              {filteredTables.map((tb) => {
                const selected = tb.id === selectedTableId;
                return (
                  <button
                    key={tb.id}
                    type="button"
                    className={`ops-table-card ${selected ? 'is-selected' : ''}`}
                    onClick={() => setSelectedTableId(tb.id)}
                  >
                    <div className="ops-table-top">
                      <strong className="ids-num">T{String(tb.number).padStart(2, '0')}</strong>
                      <Icon name="table" size={18} />
                    </div>

                    <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                      <Badge tone={tableTone(tb.status)}>
                        {tb.status === 'available'
                          ? t('متاحة', 'Available')
                          : tb.status === 'occupied'
                            ? t('مشغولة', 'Occupied')
                            : t('محجوزة', 'Reserved')}
                      </Badge>
                      {tb.active_order_status && (
                        <Badge tone={tb.active_order_status === 'ready' ? 'good' : 'accent'}>
                          #{tb.active_order_number ?? tb.active_order_id} · {tb.active_order_status}
                        </Badge>
                      )}
                    </div>

                    <div className="ids-muted" style={{ fontSize: 12 }}>
                      <span className="ids-num">{tb.capacity}</span> {t('مقاعد', 'seats')} · {tb.location ?? t('الصالة', 'Floor')}
                    </div>
                  </button>
                );
              })}
            </div>

            <aside className="ops-detail-panel">
              {selectedTable ? (
                <Surface
                  title={t(`طاولة ${String(selectedTable.number).padStart(2, '0')}`, `Table ${String(selectedTable.number).padStart(2, '0')}`)}
                  subtitle={selectedTable.location ?? t('الصالة الرئيسية', 'Main Floor')}
                  action={<Badge tone={tableTone(selectedTable.status)}>{selectedTable.status}</Badge>}
                >
                  <div className="ids-kv-list" style={{ marginBottom: 14 }}>
                    <div className="ids-kv-row">
                      <span className="ids-muted">{t('السعة', 'Capacity')}</span>
                      <strong className="ids-num">{selectedTable.capacity}</strong>
                    </div>
                    <div className="ids-kv-row">
                      <span className="ids-muted">{t('الطلب المفتوح', 'Active Ticket')}</span>
                      <span>
                        {selectedTable.active_order_id ? (
                          <Badge tone="accent" mono>
                            #{selectedTable.active_order_number ?? selectedTable.active_order_id} ({selectedTable.active_order_status})
                          </Badge>
                        ) : (
                          t('لا يوجد', 'None')
                        )}
                      </span>
                    </div>
                    {selectedTable.active_order_amount && (
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('إجمالي الطلب', 'Ticket Total')}</span>
                        <strong className="ids-num">{selectedTable.active_order_amount}</strong>
                      </div>
                    )}
                    {selectedTable.next_reservation_customer && (
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('حجز قادم', 'Next Booking')}</span>
                        <span>{selectedTable.next_reservation_customer}</span>
                      </div>
                    )}
                  </div>

                  <div style={{ display: 'grid', gap: 8 }}>
                    <Button variant="primary" size="touch" icon="plus" fullWidth onClick={() => void openQuickOrderModal()}>
                      {t('إضافة طلب جديد للطاولة', 'New Dine-in Order')}
                    </Button>

                    {selectedTable.active_order_id && selectedTable.active_order_status === 'ready' && (
                      <Button
                        variant="secondary"
                        size="touch"
                        icon="check"
                        fullWidth
                        loading={busy}
                        onClick={() => void handleMarkDelivered(selectedTable.active_order_id!)}
                      >
                        {t('تأكيد تسليم الطلب الجاهز', 'Mark Order Delivered')}
                      </Button>
                    )}

                    <Button variant="secondary" icon="shift" fullWidth onClick={() => setResDialogOpen(true)}>
                      {t('تسجيل حجز على الطاولة', 'Book Reservation')}
                    </Button>

                    {selectedTable.status !== 'available' && !selectedTable.active_order_id && (
                      <Button
                        variant="secondary"
                        fullWidth
                        loading={busy}
                        onClick={() => void handleTableStatusChange('available')}
                      >
                        {t('تحرير الطاولة (متاحة)', 'Mark Available')}
                      </Button>
                    )}
                  </div>
                </Surface>
              ) : (
                <Surface>
                  <p className="ids-muted">{t('اختر طاولة لعرض تفاصيلها.', 'Select a table to inspect.')}</p>
                </Surface>
              )}
            </aside>
          </div>
        </>
      ) : (
        <div style={{ display: 'grid', gap: 18 }}>
          <Surface title={t('الحجوزات', 'Table Reservations')} noPadding>
            <DataTable
              columns={reservationColumns}
              rows={reservations}
              rowKey={(r) => String(r.id)}
              loading={loading}
              emptyTitle={t('لا توجد حجوزات مسجلة.', 'No reservations yet.')}
            />
          </Surface>

          <Surface title={t('طلبات إضافة طاولات', 'Additional Table Requests')} noPadding>
            <DataTable
              columns={requestColumns}
              rows={requests}
              rowKey={(r) => String(r.id)}
              loading={loading}
              emptyTitle={t('لا توجد طلبات طاولات.', 'No table requests yet.')}
            />
          </Surface>
        </div>
      )}

      {/* Quick Dine-in Order Dialog */}
      <Dialog
        open={quickOrderOpen}
        onClose={() => !busy && setQuickOrderOpen(false)}
        title={
          selectedTable
            ? t(`طلب طاولة ${selectedTable.number}`, `Quick Order · Table ${selectedTable.number}`)
            : ''
        }
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setQuickOrderOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              icon="send"
              loading={busy}
              disabled={Object.keys(quickCart).length === 0}
              onClick={() => void submitQuickOrder()}
            >
              {t('إرسال للمطبخ', 'Send to Kitchen')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 10, maxHeight: '55vh', overflowY: 'auto' }}>
          {catalog?.products.map((prod) =>
            prod.variants.map((v) => {
              const key = `${prod.id}:${v.id}`;
              const count = quickCart[key]?.qty ?? 0;
              return (
                <div key={key} className="ids-kv-row">
                  <div>
                    <strong>{prod.name}</strong>{' '}
                    {v.size !== 'قياسي' && <span className="ids-muted">({v.size})</span>}
                    <div className="ids-muted ids-num" style={{ fontSize: 11.5 }}>
                      {v.price} {catalog.config.currency_symbol}
                    </div>
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <Button
                      variant="secondary"
                      size="compact"
                      disabled={count === 0}
                      onClick={() =>
                        setQuickCart((prev) => {
                          const next = { ...prev };
                          if (count <= 1) delete next[key];
                          else next[key] = { ...next[key], qty: count - 1 };
                          return next;
                        })
                      }
                    >
                      -
                    </Button>
                    <span className="ids-num" style={{ minWidth: 20, textAlign: 'center' }}>{count}</span>
                    <Button
                      variant="primary"
                      size="compact"
                      disabled={!v.is_available || (v.stock_qty !== null && count >= v.stock_qty)}
                      onClick={() =>
                        setQuickCart((prev) => ({
                          ...prev,
                          [key]: { productId: prod.id, variantId: v.id, name: prod.name, qty: count + 1 },
                        }))
                      }
                    >
                      +
                    </Button>
                  </div>
                </div>
              );
            }),
          )}
          <Input
            label={t('ملاحظات للمطبخ', 'Kitchen Notes')}
            value={quickNotes}
            onChange={(e) => setQuickNotes(e.target.value)}
            placeholder={t('ملاحظات خاصة...', 'Special prep instructions...')}
          />
        </div>
      </Dialog>

      {/* Reservation Dialog */}
      <Dialog
        open={resDialogOpen}
        onClose={() => !busy && setResDialogOpen(false)}
        title={t('حجز طاولة', 'Book Table Reservation')}
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setResDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={busy} onClick={(e) => void handleCreateReservation(e as unknown as FormEvent)}>
              {t('تأكيد الحجز', 'Confirm Booking')}
            </Button>
          </>
        }
      >
        <form onSubmit={(e) => void handleCreateReservation(e)} style={{ display: 'grid', gap: 10 }}>
          <Input label={t('اسم العميل', 'Guest Name')} value={resCustomer} onChange={(e) => setResCustomer(e.target.value)} required />
          <Input label={t('رقم الهاتف', 'Phone')} value={resPhone} onChange={(e) => setResPhone(e.target.value)} dir="ltr" />
          <Input label={t('عدد الأشخاص', 'Party Size')} type="number" min="1" value={resPersons} onChange={(e) => setResPersons(e.target.value)} dir="ltr" />
          <Input label={t('تاريخ ووقت الحجز', 'Date & Time')} type="datetime-local" value={resDateTime} onChange={(e) => setResDateTime(e.target.value)} dir="ltr" />
        </form>
      </Dialog>

      {/* Table Request Dialog */}
      <Dialog
        open={reqDialogOpen}
        onClose={() => !busy && setReqDialogOpen(false)}
        title={t('طلب إضافة طاولة جديدة', 'Request New Table')}
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setReqDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={busy} onClick={(e) => void handleCreateTableRequest(e as unknown as FormEvent)}>
              {t('إرسال الطلب', 'Submit Request')}
            </Button>
          </>
        }
      >
        <form onSubmit={(e) => void handleCreateTableRequest(e)} style={{ display: 'grid', gap: 10 }}>
          <Select
            label={t('عدد المقاعد المطلوب', 'Requested Seats')}
            value={reqCapacity}
            onChange={(e) => setReqCapacity(e.target.value)}
            options={[
              { value: '2', label: '2' },
              { value: '4', label: '4' },
              { value: '6', label: '6' },
              { value: '8', label: '8' },
            ]}
          />
          <Input label={t('الموقع المقترح', 'Suggested Area')} value={reqLocation} onChange={(e) => setReqLocation(e.target.value)} />
          <Input label={t('ملاحظات', 'Notes')} value={reqNotes} onChange={(e) => setReqNotes(e.target.value)} />
        </form>
      </Dialog>
    </div>
  );
}
