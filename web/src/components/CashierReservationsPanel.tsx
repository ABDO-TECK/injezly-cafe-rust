import { useCallback, useEffect, useMemo, useState, type FormEvent } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
  Icon,
  Input,
  MultiSelect,
  Pagination,
  StatCard,
  Surface,
  useToast,
  type TableColumn,
} from './iids';
import {
  apiClient,
  ApiError,
  type FloorTableSummary,
  type TableReservation,
  type TableStatus,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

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

function tableStatusLabel(status: TableStatus, t: (ar: string, en: string) => string): string {
  switch (status) {
    case 'available':
      return t('متاحة', 'Available');
    case 'occupied':
      return t('مشغولة', 'Occupied');
    case 'reserved':
      return t('محجوزة', 'Reserved');
  }
}

export interface CashierReservationsPanelProps {
  branchId: number | null;
  readOnly?: boolean;
}

export function CashierReservationsPanel({ branchId, readOnly }: CashierReservationsPanelProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [tables, setTables] = useState<FloorTableSummary[]>([]);
  const [reservations, setReservations] = useState<TableReservation[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [areaFilter, setAreaFilter] = useState<string>('all');
  const [tablePage, setTablePage] = useState(1);
  const [tablePageSize, setTablePageSize] = useState(16);

  // Single Reservation Dialog
  const [resDialogOpen, setResDialogOpen] = useState(false);
  const [resTargetTableId, setResTargetTableId] = useState<number | null>(null);
  const [resCustomer, setResCustomer] = useState('');
  const [resPhone, setResPhone] = useState('');
  const [resPersons, setResPersons] = useState('2');
  const [resDateTime, setResDateTime] = useState(() => {
    const dt = new Date(Date.now() + 3600_000);
    return dt.toISOString().slice(0, 16);
  });

  // Merged Reservation Dialog
  const [mergeResOpen, setMergeResOpen] = useState(false);
  const [mergeTableIds, setMergeTableIds] = useState<number[]>([]);
  const [mergeCustomer, setMergeCustomer] = useState('');
  const [mergePhone, setMergePhone] = useState('');
  const [mergePersons, setMergePersons] = useState('6');
  const [mergeDateTime, setMergeDateTime] = useState(() => {
    const dt = new Date(Date.now() + 3600_000);
    return dt.toISOString().slice(0, 16);
  });
  const [mergeNotes, setMergeNotes] = useState('');

  const loadData = useCallback(async () => {
    if (!branchId) return;
    setLoading(true);
    setError(null);
    try {
      const [tbls, resList] = await Promise.all([
        apiClient.getFloorTables(branchId),
        apiClient.listReservations(branchId, false),
      ]);
      setTables(tbls);
      setReservations(resList);
    } catch (err) {
      setError(
        err instanceof ApiError
          ? err.message
          : t('تعذر تحميل الطاولات والحجوزات', 'Failed to load tables & reservations'),
      );
    } finally {
      setLoading(false);
    }
  }, [branchId, t]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  useRealtimeReload(
    (ev) =>
      (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) &&
      (ev.event === 'table_updated' || ev.event === 'reservation_updated'),
    () => {
      void loadData();
    },
    180,
  );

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

  useEffect(() => {
    setTablePage(1);
  }, [areaFilter]);

  const paginatedTables = useMemo(() => {
    const start = (tablePage - 1) * tablePageSize;
    return filteredTables.slice(start, start + tablePageSize);
  }, [filteredTables, tablePage, tablePageSize]);

  const counts = useMemo(
    () => ({
      available: tables.filter((tb) => tb.status === 'available').length,
      occupied: tables.filter((tb) => tb.status === 'occupied').length,
      reserved: tables.filter((tb) => tb.status === 'reserved').length,
      activeRes: reservations.filter((r) => r.status === 'confirmed' || r.status === 'pending').length,
    }),
    [tables, reservations],
  );

  const upcomingReservations = useMemo(() => {
    const now = Date.now();
    const hourAhead = now + 60 * 60 * 1000;
    return reservations.filter((r) => {
      if (r.status !== 'confirmed' && r.status !== 'pending') return false;
      const ts = new Date(r.reservation_datetime).getTime();
      return ts >= now - 10 * 60 * 1000 && ts <= hourAhead;
    });
  }, [reservations]);

  async function handleCreateReservation(e: FormEvent) {
    e.preventDefault();
    if (!branchId || !resTargetTableId || !resCustomer.trim()) return;
    setBusy(true);
    try {
      await apiClient.createReservation({
        branch_id: branchId,
        table_id: resTargetTableId,
        customer_name: resCustomer.trim(),
        customer_phone: resPhone.trim() || undefined,
        reservation_datetime: new Date(resDateTime).toISOString(),
        persons: Math.max(1, Number(resPersons) || 2),
      });
      pushToast(t('تم تسجيل حجز الطاولة بنجاح', 'Table reservation created'), 'good');
      setResDialogOpen(false);
      setResCustomer('');
      setResPhone('');
      await loadData();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر إنشاء الحجز', 'Reservation failed'),
        'bad',
      );
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateMergedReservation(e: FormEvent) {
    e.preventDefault();
    if (!branchId || mergeTableIds.length === 0 || !mergeCustomer.trim()) return;
    setBusy(true);
    try {
      await apiClient.createMergedReservation({
        branch_id: branchId,
        table_ids: mergeTableIds,
        customer_name: mergeCustomer.trim(),
        customer_phone: mergePhone.trim() || undefined,
        reservation_datetime: new Date(mergeDateTime).toISOString(),
        persons: Math.max(1, Number(mergePersons) || 2),
        notes: mergeNotes.trim() || undefined,
      });
      pushToast(t('تم تسجيل الحجز المدمج بنجاح', 'Merged reservation created'), 'good');
      setMergeResOpen(false);
      setMergeCustomer('');
      setMergePhone('');
      setMergeNotes('');
      await loadData();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر إنشاء الحجز المدمج', 'Merged reservation failed'),
        'bad',
      );
    } finally {
      setBusy(false);
    }
  }

  async function handleReservationAction(id: number, status: 'completed' | 'cancelled') {
    if (!branchId) return;
    setBusy(true);
    try {
      await apiClient.updateReservationStatus(id, status, branchId);
      pushToast(
        status === 'completed'
          ? t('تم تسجيل حضور العميل وتجهيز الطاولة', 'Guest seated')
          : t('تم إلغاء الحجز وتحرير الطاولة', 'Reservation cancelled'),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تحديث الحجز', 'Failed to update reservation'),
        'bad',
      );
    } finally {
      setBusy(false);
    }
  }

  const reservationColumns: TableColumn<TableReservation>[] = [
    { key: 'table', header: t('الطاولة', 'Table'), numeric: true, render: (r) => `#${r.table_number}` },
    { key: 'customer', header: t('العميل', 'Guest'), render: (r) => r.customer_name },
    { key: 'phone', header: t('الهاتف', 'Phone'), render: (r) => r.customer_phone ?? '—' },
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
        <Badge
          tone={
            r.status === 'confirmed'
              ? 'info'
              : r.status === 'completed'
                ? 'good'
                : r.status === 'pending'
                  ? 'warn'
                  : 'bad'
          }
        >
          {r.status === 'confirmed'
            ? t('مؤكد', 'Confirmed')
            : r.status === 'completed'
              ? t('مكتمل', 'Completed')
              : r.status === 'pending'
                ? t('قيد الانتظار', 'Pending')
                : t('ملغي', 'Cancelled')}
        </Badge>
      ),
    },
    {
      key: 'actions',
      header: t('إجراء', 'Actions'),
      render: (r) =>
        !readOnly && (r.status === 'confirmed' || r.status === 'pending') ? (
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <Button
              variant="primary"
              size="compact"
              disabled={busy}
              onClick={() => void handleReservationAction(r.id, 'completed')}
            >
              {t('تسجيل الحضور', 'Seat')}
            </Button>
            <Button
              variant="danger"
              size="compact"
              disabled={busy}
              onClick={() => void handleReservationAction(r.id, 'cancelled')}
            >
              {t('إلغاء', 'Cancel')}
            </Button>
          </div>
        ) : (
          '—'
        ),
    },
  ];

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <div className="ids-page-head">
        <div>
          <div className="ids-eyebrow">{t('نقطة البيع / حجوزات الطاولات', 'POS / TABLE RESERVATIONS')}</div>
          <h1>
            {t('حجوزات الطاولات', 'Table Reservations')}
            <span style={{ color: 'var(--ids-accent)' }}>.</span>
          </h1>
          <p>
            {t(
              'احجز طاولة فردية أو مدمجة للعملاء وتابع الحجوزات القادمة مباشرة بالتزامن مع النادل.',
              'Book single or merged tables and manage upcoming guest reservations synced with waiters.',
            )}
          </p>
        </div>

        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          {!readOnly && (
            <Button
              variant="primary"
              size="compact"
              icon="layers"
              onClick={() => {
                setMergeTableIds(
                  tables
                    .filter((tb) => tb.status === 'available')
                    .slice(0, 2)
                    .map((tb) => tb.id),
                );
                setMergeResOpen(true);
              }}
            >
              {t('حجز مدمج لعدة طاولات', 'Merged Reservation')}
            </Button>
          )}
          <Button variant="secondary" size="compact" icon="refresh" loading={loading} onClick={() => void loadData()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      {upcomingReservations.length > 0 && (
        <Alert
          tone="warn"
          title={t(
            `تنبيه: ${upcomingReservations.length} حجز قادم خلال الساعة القادمة`,
            `Upcoming: ${upcomingReservations.length} reservation(s) within 1 hour`,
          )}
        >
          {upcomingReservations
            .map(
              (r) =>
                `${t('طاولة', 'Table')} #${r.table_number} — ${r.customer_name} (${new Date(r.reservation_datetime).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })})`,
            )
            .join(' · ')}
        </Alert>
      )}

      {error && <Alert tone="bad">{error}</Alert>}

      <div className="ids-stat-grid">
        <StatCard label={t('متاحة', 'Available')} value={<span className="ids-num">{counts.available}</span>} icon="dine" tone="good" />
        <StatCard label={t('محجوزة', 'Reserved')} value={<span className="ids-num">{counts.reserved}</span>} icon="shift" tone="info" />
        <StatCard label={t('مشغولة', 'Occupied')} value={<span className="ids-num">{counts.occupied}</span>} icon="pos" tone="warn" />
        <StatCard label={t('حجوزات نشطة', 'Active Bookings')} value={<span className="ids-num">{counts.activeRes}</span>} icon="orders" tone="accent" />
      </div>

      {areas.length > 0 && (
        <div className="ids-tabs">
          <Button
            variant={areaFilter === 'all' ? 'primary' : 'secondary'}
            size="compact"
            onClick={() => setAreaFilter('all')}
          >
            {t('جميع المناطق', 'All Areas')}
          </Button>
          {areas.map((area) => (
            <Button
              key={area}
              variant={areaFilter === area ? 'primary' : 'secondary'}
              size="compact"
              onClick={() => setAreaFilter(area)}
            >
              {area}
            </Button>
          ))}
        </div>
      )}

      <div className="ops-floor-grid-full">
        {paginatedTables.map((tb) => {
          const activeReservation =
            reservations.find(
              (r) => r.table_id === tb.id && (r.status === 'confirmed' || r.status === 'pending'),
            ) ?? null;
          return (
            <div key={tb.id} className="ops-table-card">
              <div style={{ display: 'grid', gap: 6 }}>
                <div className="ops-table-top">
                  <strong className="ids-num">
                    {t(`طاولة #${tb.number}`, `Table #${tb.number}`)}
                  </strong>
                  <Icon name="table" size={18} />
                </div>
                <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                  <Badge tone={tableTone(tb.status)}>{tableStatusLabel(tb.status, t)}</Badge>
                </div>
                <div className="ids-muted" style={{ fontSize: 12.5 }}>
                  <span className="ids-num">{tb.capacity}</span> {t('مقاعد', 'seats')} ·{' '}
                  {tb.location ?? t('الصالة', 'Floor')}
                  {tb.next_reservation_customer && (
                    <div style={{ marginTop: 4, color: 'var(--ids-accent)', fontWeight: 600 }}>
                      {t('محجوزة لـ:', 'Booked for:')} {tb.next_reservation_customer}
                    </div>
                  )}
                </div>
              </div>

              {!readOnly && (
                <div className="ops-table-actions">
                  {tb.status === 'reserved' && activeReservation ? (
                    <>
                      <Button
                        variant="primary"
                        size="compact"
                        icon="check"
                        disabled={busy}
                        onClick={() => void handleReservationAction(activeReservation.id, 'completed')}
                      >
                        {t('وصول العميل', 'Seat Guest')}
                      </Button>
                      <Button
                        variant="danger"
                        size="compact"
                        disabled={busy}
                        onClick={() => void handleReservationAction(activeReservation.id, 'cancelled')}
                      >
                        {t('إلغاء الحجز', 'Cancel')}
                      </Button>
                    </>
                  ) : tb.status === 'available' ? (
                    <Button
                      variant="primary"
                      size="compact"
                      icon="shift"
                      disabled={busy}
                      onClick={() => {
                        setResTargetTableId(tb.id);
                        setResDialogOpen(true);
                      }}
                    >
                      {t('حجز الطاولة', 'Reserve')}
                    </Button>
                  ) : null}
                </div>
              )}
            </div>
          );
        })}
      </div>

      <Pagination
        totalItems={filteredTables.length}
        page={tablePage}
        pageSize={tablePageSize}
        pageSizeOptions={[16, 24, 48]}
        onPageChange={setTablePage}
        onPageSizeChange={setTablePageSize}
      />

      <Surface title={t('سجل الحجوزات', 'Reservations Log')} noPadding>
        <DataTable
          columns={reservationColumns}
          rows={reservations}
          rowKey={(r) => String(r.id)}
          loading={loading}
          emptyTitle={t('لا توجد حجوزات مسجلة حالياً.', 'No reservations yet.')}
        />
      </Surface>

      {/* Single Table Reservation Dialog */}
      <Dialog
        open={resDialogOpen}
        onClose={() => !busy && setResDialogOpen(false)}
        title={t('حجز طاولة جديدة', 'New Table Reservation')}
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setResDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="cashier-res-form" variant="primary" loading={busy}>
              {t('تأكيد الحجز', 'Confirm Booking')}
            </Button>
          </>
        }
      >
        <form id="cashier-res-form" onSubmit={(e) => void handleCreateReservation(e)} style={{ display: 'grid', gap: 12 }}>
          <Input
            label={t('اسم العميل', 'Guest Name')}
            required
            value={resCustomer}
            onChange={(e) => setResCustomer(e.target.value)}
          />
          <Input
            label={t('رقم الهاتف (اختياري)', 'Phone (Optional)')}
            value={resPhone}
            onChange={(e) => setResPhone(e.target.value)}
          />
          <div className="mgr-form-2">
            <Input
              label={t('عدد الأفراد', 'Guests')}
              type="number"
              min="1"
              value={resPersons}
              onChange={(e) => setResPersons(e.target.value)}
            />
            <Input
              label={t('موعد الحجز', 'Date & Time')}
              type="datetime-local"
              required
              value={resDateTime}
              onChange={(e) => setResDateTime(e.target.value)}
            />
          </div>
        </form>
      </Dialog>

      {/* Merged Tables Reservation Dialog */}
      <Dialog
        open={mergeResOpen}
        onClose={() => !busy && setMergeResOpen(false)}
        title={t('حجز مدمج لعدة طاولات', 'Merged Table Reservation')}
        size="lg"
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setMergeResOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              type="submit"
              form="cashier-merge-res-form"
              variant="primary"
              loading={busy}
              disabled={mergeTableIds.length === 0}
            >
              {t('تأكيد الحجز المدمج', 'Confirm Merged Booking')}
            </Button>
          </>
        }
      >
        <form id="cashier-merge-res-form" onSubmit={(e) => void handleCreateMergedReservation(e)} style={{ display: 'grid', gap: 12 }}>
          <MultiSelect
            label={t('الطاولات المراد دمجها', 'Tables to Merge')}
            placeholder={t('ابحث واختر الطاولات المراد دمجها...', 'Search & select tables to merge...')}
            options={tables.map((tb) => ({
              value: tb.id,
              label: t(`طاولة ${tb.number}`, `Table ${tb.number}`),
              subtitle: `${tb.capacity} ${t('مقاعد', 'seats')}${tb.location ? ` · ${tb.location}` : ''}`,
              group: tb.location || t('الصالة الرئيسية', 'Main Hall'),
              badge:
                tb.status === 'available'
                  ? t('متاحة', 'Available')
                  : tb.status === 'occupied'
                    ? t('مشغولة', 'Occupied')
                    : t('محجوزة', 'Reserved'),
              badgeTone: tableTone(tb.status),
            }))}
            selected={mergeTableIds}
            onChange={setMergeTableIds}
            defaultOpen
            maxListHeight={200}
          />
          <div className="mgr-form-2">
            <Input
              label={t('اسم العميل', 'Guest Name')}
              required
              value={mergeCustomer}
              onChange={(e) => setMergeCustomer(e.target.value)}
            />
            <Input
              label={t('رقم الهاتف (اختياري)', 'Phone (Optional)')}
              value={mergePhone}
              onChange={(e) => setMergePhone(e.target.value)}
            />
          </div>
          <div className="mgr-form-2">
            <Input
              label={t('إجمالي الأفراد', 'Total Guests')}
              type="number"
              min="1"
              value={mergePersons}
              onChange={(e) => setMergePersons(e.target.value)}
            />
            <Input
              label={t('موعد الحجز', 'Date & Time')}
              type="datetime-local"
              required
              value={mergeDateTime}
              onChange={(e) => setMergeDateTime(e.target.value)}
            />
          </div>
          <Input
            label={t('ملاحظات (اختياري)', 'Notes (Optional)')}
            value={mergeNotes}
            onChange={(e) => setMergeNotes(e.target.value)}
          />
        </form>
      </Dialog>
    </div>
  );
}
