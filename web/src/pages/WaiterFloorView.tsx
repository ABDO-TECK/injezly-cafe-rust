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
  Switch,
  useToast,
  type TableColumn,
} from '../components/iids';
import {
  apiClient,
  ApiError,
  type BranchCashierSummary,
  type FloorTableSummary,
  type OrderDetail,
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

function orderStatusMeta(
  status: string,
  t: (ar: string, en: string) => string,
): { label: string; tone: 'good' | 'warn' | 'info' | 'bad' | 'accent' } {
  switch (status) {
    case 'pending':
      return { label: t('بانتظار التحضير', 'Pending'), tone: 'accent' };
    case 'preparing':
      return { label: t('قيد التحضير', 'Preparing'), tone: 'warn' };
    case 'ready':
      return { label: t('جاهز للتسليم', 'Ready'), tone: 'info' };
    case 'delivered':
      return { label: t('مسلّم للكاشير', 'Sent to Cashier'), tone: 'good' };
    case 'completed':
      return { label: t('مكتمل ومدفوع', 'Completed'), tone: 'good' };
    case 'cancelled':
      return { label: t('ملغي', 'Cancelled'), tone: 'bad' };
    default:
      return { label: status, tone: 'info' };
  }
}

function moneyFmt(val: string | number): string {
  const num = Number(val);
  if (!Number.isFinite(num)) return String(val);
  return num.toLocaleString('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
}

export interface WaiterFloorViewProps {
  tab: 'floor' | 'orders' | 'requests';
  branchId: number | null;
  userRole: UserRole;
}

type OrderFilterKey = 'all' | 'active' | 'ready' | 'delivered' | 'completed' | 'cancelled';

export function WaiterFloorView({ tab, branchId, userRole }: WaiterFloorViewProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [tables, setTables] = useState<FloorTableSummary[]>([]);
  const [reservations, setReservations] = useState<TableReservation[]>([]);
  const [requests, setRequests] = useState<TableRequest[]>([]);
  const [branchOrders, setBranchOrders] = useState<OrderDetail[]>([]);
  const [cashiers, setCashiers] = useState<BranchCashierSummary[]>([]);
  const [currencySymbol, setCurrencySymbol] = useState('ج.م');

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [areaFilter, setAreaFilter] = useState<string>('all');
  const [selectedTableId, setSelectedTableId] = useState<number | null>(null);
  const [selectedOrder, setSelectedOrder] = useState<OrderDetail | null>(null);
  const [orderDetailLoading, setOrderDetailLoading] = useState(false);
  const [busy, setBusy] = useState(false);

  // Orders tab filters & detail modal
  const [orderFilter, setOrderFilter] = useState<OrderFilterKey>('active');
  const [inspectedOrder, setInspectedOrder] = useState<OrderDetail | null>(null);

  // Quick Order Dialog (create new OR append items to existing order)
  const [quickOrderOpen, setQuickOrderOpen] = useState(false);
  const [quickOrderTargetId, setQuickOrderTargetId] = useState<number | null>(null);
  const [quickOrderTableLabel, setQuickOrderTableLabel] = useState('');
  const [catalog, setCatalog] = useState<PosCatalogPayload | null>(null);
  const [quickCart, setQuickCart] = useState<
    Record<string, { productId: number; variantId: number | null; name: string; qty: number }>
  >({});
  const [quickNotes, setQuickNotes] = useState('');

  // Send Bill to Cashier & Release Table Dialog
  const [deliverTarget, setDeliverTarget] = useState<OrderDetail | null>(null);
  const [selectedCashierId, setSelectedCashierId] = useState<string>('');
  const [releaseTableOnDeliver, setReleaseTableOnDeliver] = useState(true);

  // Cancel Order Dialog
  const [cancelTarget, setCancelTarget] = useState<OrderDetail | null>(null);
  const [cancelReason, setCancelReason] = useState('');

  // Reservation Dialog
  const [resDialogOpen, setResDialogOpen] = useState(false);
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
      const [tbls, resList, reqList, ordList, cashierList, cat] = await Promise.all([
        apiClient.getFloorTables(branchId),
        apiClient.listReservations(branchId),
        apiClient.listTableRequests(branchId),
        apiClient.listPosOrders(branchId, 'all'),
        apiClient.listBranchCashiers(branchId),
        apiClient.getPosCatalog(branchId),
      ]);
      setTables(tbls);
      setReservations(resList);
      setRequests(reqList);
      setBranchOrders(ordList);
      setCashiers(cashierList);
      setCatalog(cat);
      setCurrencySymbol(cat.config.currency_symbol);
      setSelectedTableId((prev) => {
        if (prev && tbls.some((tb) => tb.id === prev)) return prev;
        return tbls[0]?.id ?? null;
      });
    } catch (err) {
      setError(
        err instanceof ApiError ? err.message : t('تعذر تحميل بيانات الصالة', 'Failed to load floor state'),
      );
    } finally {
      setLoading(false);
    }
  }, [branchId, t]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  useEffect(() => {
    if (!inspectedOrder) return;
    const fresh = branchOrders.find((o) => o.id === inspectedOrder.id);
    if (fresh) {
      setInspectedOrder(fresh);
    }
  }, [branchOrders, inspectedOrder?.id]);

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

  const selectedTable = tables.find((tb) => tb.id === selectedTableId) ?? null;
  const activeOrderId = selectedTable?.active_order_id ?? null;

  const refreshSelectedOrder = useCallback(async () => {
    if (!branchId || !activeOrderId) {
      setSelectedOrder(null);
      return;
    }
    setOrderDetailLoading(true);
    try {
      const detail = await apiClient.getPosOrder(activeOrderId, branchId);
      setSelectedOrder(detail);
    } catch {
      setSelectedOrder(null);
    } finally {
      setOrderDetailLoading(false);
    }
  }, [branchId, activeOrderId]);

  useEffect(() => {
    void refreshSelectedOrder();
  }, [refreshSelectedOrder, branchOrders]);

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

  const canApproveRequests = userRole === 'owner' || userRole === 'branch_manager';

  async function openQuickOrderModal(mode: 'create' | 'append', targetOrder?: OrderDetail | null) {
    if (!branchId) return;
    if (mode === 'create' && !selectedTable) return;
    setQuickCart({});
    setQuickNotes('');
    if (mode === 'append' && targetOrder) {
      setQuickOrderTargetId(targetOrder.id);
      setQuickOrderTableLabel(
        targetOrder.table_number
          ? t(`إضافة أصناف · طاولة ${targetOrder.table_number}`, `Add Items · Table ${targetOrder.table_number}`)
          : t(`إضافة أصناف للطلب #${targetOrder.daily_order_number ?? targetOrder.id}`, `Add Items · Order #${targetOrder.daily_order_number ?? targetOrder.id}`),
      );
    } else if (selectedTable) {
      setQuickOrderTargetId(null);
      setQuickOrderTableLabel(
        t(`طلب جديد · طاولة ${selectedTable.number}`, `New Order · Table ${selectedTable.number}`),
      );
    }
    setQuickOrderOpen(true);
    try {
      const cat = await apiClient.getPosCatalog(branchId);
      setCatalog(cat);
      setCurrencySymbol(cat.config.currency_symbol);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل القائمة', 'Catalog load failed'), 'bad');
    }
  }

  async function submitQuickOrder() {
    if (!branchId) return;
    const items = Object.values(quickCart).map((entry) => ({
      product_id: entry.productId,
      variant_id: entry.variantId,
      quantity: entry.qty,
    }));
    if (items.length === 0) return;

    setBusy(true);
    try {
      if (quickOrderTargetId) {
        const updated = await apiClient.addPosOrderItems(quickOrderTargetId, {
          branch_id: branchId,
          notes: quickNotes.trim() || undefined,
          items,
        });
        setSelectedOrder((prev) => (prev?.id === updated.id ? updated : prev));
        setInspectedOrder((prev) => (prev?.id === updated.id ? updated : prev));
        pushToast(
          t(
            `تمت إضافة الأصناف للطلب #${updated.daily_order_number ?? updated.id}`,
            `Items added to Order #${updated.daily_order_number ?? updated.id}`,
          ),
          'good',
        );
      } else if (selectedTable) {
        const created = await apiClient.createPosOrder({
          branch_id: branchId,
          order_type: 'dine_in',
          table_id: selectedTable.id,
          notes: quickNotes.trim() || undefined,
          items,
        });
        setSelectedOrder(created);
        pushToast(
          t(
            `تم إرسال طلب الطاولة ${selectedTable.number} (#${created.daily_order_number ?? created.id})`,
            `Order #${created.daily_order_number ?? created.id} sent to kitchen`,
          ),
          'good',
        );
      }
      setQuickOrderOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الطلب', 'Order failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleRemoveOrderItem(orderId: number, itemId: number) {
    if (!branchId) return;
    setBusy(true);
    try {
      const updated = await apiClient.removePosOrderItem(orderId, itemId, branchId);
      setSelectedOrder((prev) => (prev?.id === updated.id ? updated : prev));
      setInspectedOrder((prev) => (prev?.id === updated.id ? updated : prev));
      pushToast(t('تم حذف الصنف وتحديث الإجمالي', 'Item removed & total updated'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حذف الصنف', 'Remove item failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleUpdateOrderItemQty(
    orderId: number,
    itemId: number,
    quantity: number,
    notes: string | null,
  ) {
    if (!branchId || quantity < 1) return;
    setBusy(true);
    try {
      const updated = await apiClient.updatePosOrderItem(orderId, itemId, {
        branch_id: branchId,
        quantity,
        notes: notes ?? undefined,
      });
      setSelectedOrder((prev) => (prev?.id === updated.id ? updated : prev));
      setInspectedOrder((prev) => (prev?.id === updated.id ? updated : prev));
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تعديل الكمية', 'Quantity update failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleRestoreCancelledOrder(orderId: number) {
    if (!branchId) return;
    setBusy(true);
    try {
      const restored = await apiClient.restorePosOrder(orderId, branchId);
      setInspectedOrder((prev) => (prev?.id === restored.id ? restored : prev));
      pushToast(t('تم استعادة الطلب بنجاح', 'Cancelled order restored'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر استعادة الطلب (قد يتجاوز 30 دقيقة)', 'Restore failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateMergedReservation(e: FormEvent) {
    e.preventDefault();
    if (!branchId) return;
    if (mergeTableIds.length < 2) {
      pushToast(t('اختر طاولتين على الأقل للحجز المدمج', 'Select at least 2 tables to merge'), 'warn');
      return;
    }
    setBusy(true);
    try {
      await apiClient.createMergedReservation({
        branch_id: branchId,
        table_ids: mergeTableIds,
        customer_name: mergeCustomer.trim(),
        customer_phone: mergePhone.trim() || undefined,
        reservation_datetime: new Date(mergeDateTime).toISOString(),
        persons: Math.max(1, Number(mergePersons) || 6),
        notes: mergeNotes.trim() || undefined,
      });
      pushToast(t('تم إنشاء الحجز المدمج بنجاح', 'Merged reservation confirmed'), 'good');
      setMergeResOpen(false);
      setMergeTableIds([]);
      setMergeCustomer('');
      setMergePhone('');
      setMergeNotes('');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الحجز المدمج', 'Merged reservation failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  function openDeliverDialog(order: OrderDetail) {
    setDeliverTarget(order);
    setSelectedCashierId(cashiers[0] ? String(cashiers[0].id) : '');
    setReleaseTableOnDeliver(Boolean(order.table_id));
  }

  async function handleConfirmDeliverAndRelease() {
    if (!branchId || !deliverTarget) return;
    setBusy(true);
    try {
      const cashierId = selectedCashierId ? Number(selectedCashierId) : null;
      await apiClient.transitionOrderStatus(deliverTarget.id, 'delivered', branchId, {
        cashier_id: cashierId,
        release_table: releaseTableOnDeliver,
      });
      pushToast(
        releaseTableOnDeliver
          ? t(
              'تم إرسال الفاتورة للكاشير وتحرير الطاولة بنجاح',
              'Bill sent to Cashier & table marked available',
            )
          : t('تم إرسال الفاتورة للكاشير بنجاح', 'Order sent to Cashier for payment'),
        'good',
      );
      setDeliverTarget(null);
      if (releaseTableOnDeliver) {
        setSelectedOrder(null);
      }
      await loadData();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تسليم الطلب للكاشير', 'Send to cashier failed'),
        'bad',
      );
    } finally {
      setBusy(false);
    }
  }

  async function handleConfirmCancelOrder(e: FormEvent) {
    e.preventDefault();
    if (!branchId || !cancelTarget) return;
    setBusy(true);
    try {
      await apiClient.cancelPosOrder(
        cancelTarget.id,
        branchId,
        cancelReason.trim() || t('إلغاء من النادل', 'Cancelled by waiter'),
      );
      pushToast(
        t('تم إلغاء الطلب واسترجاع المخزون وتحرير الطاولة', 'Order cancelled & table freed'),
        'good',
      );
      if (inspectedOrder?.id === cancelTarget.id) {
        setInspectedOrder(null);
      }
      setCancelTarget(null);
      setCancelReason('');
      setSelectedOrder(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إلغاء الطلب', 'Cancel failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleTableStatusChange(status: TableStatus) {
    if (!branchId || !selectedTable) return;
    setBusy(true);
    try {
      await apiClient.updateTableStatus(selectedTable.id, status, branchId);
      pushToast(t('تم تحرير الطاولة وأصبحت متاحة الآن', 'Table released and marked available'), 'good');
      setSelectedOrder(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحديث الطاولة', 'Update failed'), 'bad');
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
        {t(
          'اختر فرعاً من الشريط العلوي لعرض صالة الطاولات والحجوزات.',
          'Select a branch from the top bar to view floor tables and reservations.',
        )}
      </Alert>
    );
  }

  const counts = {
    available: tables.filter((tb) => tb.status === 'available').length,
    occupied: tables.filter((tb) => tb.status === 'occupied').length,
    reserved: tables.filter((tb) => tb.status === 'reserved').length,
    withOrder: tables.filter((tb) => tb.active_order_id !== null).length,
  };

  const upcomingReservations = useMemo(() => {
    const now = Date.now();
    return reservations.filter((r) => {
      if (r.status !== 'confirmed' && r.status !== 'pending') return false;
      const ms = Date.parse(r.reservation_datetime);
      return Number.isFinite(ms) && ms >= now - 5 * 60_000 && ms <= now + 60 * 60_000;
    });
  }, [reservations]);

  const readyDineInOrders = branchOrders.filter((o) => o.status === 'ready');
  const filteredOrders = useMemo(() => {
    switch (orderFilter) {
      case 'active':
        return branchOrders.filter((o) => o.status === 'pending' || o.status === 'preparing' || o.status === 'ready');
      case 'ready':
        return branchOrders.filter((o) => o.status === 'ready');
      case 'delivered':
        return branchOrders.filter((o) => o.status === 'delivered');
      case 'completed':
        return branchOrders.filter((o) => o.status === 'completed');
      case 'cancelled':
        return branchOrders.filter((o) => o.status === 'cancelled');
      default:
        return branchOrders;
    }
  }, [branchOrders, orderFilter]);

  const orderColumns: TableColumn<OrderDetail>[] = [
    {
      key: 'id',
      header: t('رقم الطلب', 'Order #'),
      numeric: true,
      render: (r) => `#${r.daily_order_number ?? r.id}`,
    },
    {
      key: 'table',
      header: t('الطاولة / النوع', 'Table / Type'),
      render: (r) =>
        r.order_type === 'dine_in'
          ? t(`طاولة ${r.table_number ?? '—'}`, `Table ${r.table_number ?? '—'}`)
          : r.order_type === 'delivery'
            ? t('توصيل', 'Delivery')
            : t('تيك أواي', 'Takeaway'),
    },
    {
      key: 'items',
      header: t('الأصناف', 'Items'),
      render: (r) => r.items.map((it) => `${it.quantity}× ${it.product_name}`).join(' · '),
    },
    {
      key: 'amount',
      header: t('الإجمالي', 'Total'),
      numeric: true,
      render: (r) => `${moneyFmt(r.amount)} ${currencySymbol}`,
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (r) => {
        const meta = orderStatusMeta(r.status, t);
        return <Badge tone={meta.tone}>{meta.label}</Badge>;
      },
    },
    {
      key: 'actions',
      header: t('إجراء', 'Actions'),
      render: (r) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          <Button variant="secondary" size="compact" onClick={() => setInspectedOrder(r)}>
            {t('تفاصيل', 'Details')}
          </Button>
          {(r.status === 'pending' || r.status === 'preparing' || r.status === 'ready') && (
            <Button variant="primary" size="compact" icon="send" onClick={() => openDeliverDialog(r)}>
              {t('إرسال للكاشير', 'To Cashier')}
            </Button>
          )}
          {r.status === 'cancelled' && (
            <Button
              variant="secondary"
              size="compact"
              icon="refresh"
              disabled={busy}
              onClick={() => void handleRestoreCancelledOrder(r.id)}
            >
              {t('استعادة (30د)', 'Restore')}
            </Button>
          )}
        </div>
      ),
    },
  ];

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

  function renderOrderItemsBox(order: OrderDetail) {
    const canModifyItems = order.status !== 'completed' && order.status !== 'cancelled';
    return (
      <div
        style={{
          display: 'grid',
          gap: 6,
          padding: 10,
          marginBottom: 12,
          borderRadius: 'var(--ids-radius-control)',
          background: 'var(--ids-raised)',
          border: '1px solid var(--ids-border)',
        }}
      >
        <div className="ids-eyebrow">{t('تفاصيل أصناف الطلب', 'ORDER ITEMS')}</div>
        {order.items.map((it) => (
          <div
            key={it.id}
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
              gap: 8,
              paddingBottom: 6,
              borderBottom: '1px solid var(--ids-border)',
            }}
          >
            <div style={{ minWidth: 0 }}>
              <div style={{ fontWeight: 600, fontSize: 13 }}>
                <span className="ids-num">{it.quantity}×</span> {it.product_name}
                {it.variant_size && it.variant_size !== 'قياسي' ? (
                  <span className="ids-muted"> ({it.variant_size})</span>
                ) : null}
              </div>
              {it.notes && (
                <div className="ids-muted" style={{ fontSize: 11.5 }}>
                  {it.notes}
                </div>
              )}
            </div>

            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
              {canModifyItems && (
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                  <Button
                    variant="secondary"
                    size="compact"
                    icon="minus"
                    disabled={busy || it.quantity <= 1}
                    aria-label={t('إنقاص الكمية', 'Decrease qty')}
                    onClick={() =>
                      void handleUpdateOrderItemQty(order.id, it.id, it.quantity - 1, it.notes)
                    }
                  >
                    {''}
                  </Button>
                  <Button
                    variant="secondary"
                    size="compact"
                    icon="plus"
                    disabled={busy}
                    aria-label={t('زيادة الكمية', 'Increase qty')}
                    onClick={() =>
                      void handleUpdateOrderItemQty(order.id, it.id, it.quantity + 1, it.notes)
                    }
                  >
                    {''}
                  </Button>
                </div>
              )}
              <span className="ids-num" style={{ fontWeight: 700, fontSize: 12.5 }}>
                {moneyFmt(Number(it.price) * it.quantity)} {currencySymbol}
              </span>
              {canModifyItems && order.items.length > 1 && (
                <Button
                  variant="ghost"
                  size="compact"
                  icon="trash"
                  disabled={busy}
                  aria-label={t('حذف الصنف', 'Remove item')}
                  onClick={() => void handleRemoveOrderItem(order.id, it.id)}
                >
                  {''}
                </Button>
              )}
            </div>
          </div>
        ))}

        {order.notes && (
          <div className="ids-muted" style={{ fontSize: 12 }}>
            <strong>{t('ملاحظات:', 'Notes:')}</strong> {order.notes}
          </div>
        )}
      </div>
    );
  }

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <div className="ids-page-head">
        <div>
          <div className="ids-eyebrow">{t('إدارة الصالة والطاولات', 'FLOOR & TABLE OPERATIONS')}</div>
          <h1>
            {tab === 'floor'
              ? t('خريطة الطاولات', 'Floor & tables')
              : tab === 'orders'
                ? t('طلبات الصالة والخدمة', 'Service Orders')
                : t('الحجوزات وطلبات الطاولات', 'Reservations & requests')}
            <span style={{ color: 'var(--ids-accent)' }}>.</span>
          </h1>
          <p>
            {t(
              'عرض تفاصيل طلبات الطاولات لحظياً، إضافة أصناف، وإرسال الفاتورة للكاشير مع تحرير الطاولة.',
              'Inspect table tickets in real time, append items, and send bills to the Cashier while freeing tables.',
            )}
          </p>
        </div>

        <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'bad'}>
            {wsState === 'live' ? t('مباشر', 'Live') : wsState === 'reconnecting' ? t('إعادة اتصال', 'Syncing') : t('منقطع', 'Offline')}
          </Badge>
          <Button
            variant="secondary"
            size="compact"
            icon="layers"
            onClick={() => {
              setMergeTableIds(tables.filter((tb) => tb.status === 'available').slice(0, 2).map((tb) => tb.id));
              setMergeResOpen(true);
            }}
          >
            {t('حجز مدمج لعدة طاولات', 'Merged Reservation')}
          </Button>
          <Button variant="secondary" size="compact" icon="plus" onClick={() => setReqDialogOpen(true)}>
            {t('طلب طاولة إضافية', 'Request Table')}
          </Button>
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
            `Upcoming Alert: ${upcomingReservations.length} reservation(s) within 1 hour`,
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
                const orderMeta = tb.active_order_status ? orderStatusMeta(tb.active_order_status, t) : null;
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
                      <Badge tone={tableTone(tb.status)}>{tableStatusLabel(tb.status, t)}</Badge>
                      {orderMeta && (
                        <Badge tone={orderMeta.tone}>
                          #{tb.active_order_number ?? tb.active_order_id} · {orderMeta.label}
                        </Badge>
                      )}
                    </div>

                    <div className="ids-muted" style={{ fontSize: 12 }}>
                      <span className="ids-num">{tb.capacity}</span> {t('مقاعد', 'seats')} · {tb.location ?? t('الصالة', 'Floor')}
                      {tb.active_order_amount ? (
                        <span className="ids-num" style={{ display: 'block', marginTop: 2, color: 'var(--ids-text)', fontWeight: 700 }}>
                          {tb.active_items_count} {t('أصناف', 'items')} · {moneyFmt(tb.active_order_amount)} {currencySymbol}
                        </span>
                      ) : null}
                    </div>
                  </button>
                );
              })}
            </div>

            <aside className="ops-detail-panel">
              {selectedTable ? (
                <Surface
                  title={t(
                    `طاولة ${String(selectedTable.number).padStart(2, '0')}`,
                    `Table ${String(selectedTable.number).padStart(2, '0')}`,
                  )}
                  subtitle={selectedTable.location ?? t('الصالة الرئيسية', 'Main Floor')}
                  action={
                    <Badge tone={tableTone(selectedTable.status)}>
                      {tableStatusLabel(selectedTable.status, t)}
                    </Badge>
                  }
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
                          <Badge tone={orderStatusMeta(selectedTable.active_order_status ?? 'pending', t).tone} mono>
                            #{selectedTable.active_order_number ?? selectedTable.active_order_id} ·{' '}
                            {orderStatusMeta(selectedTable.active_order_status ?? 'pending', t).label}
                          </Badge>
                        ) : (
                          t('لا يوجد', 'None')
                        )}
                      </span>
                    </div>
                    {selectedTable.active_order_amount && (
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('إجمالي الطلب', 'Ticket Total')}</span>
                        <strong className="ids-num">
                          {moneyFmt(selectedOrder?.amount ?? selectedTable.active_order_amount)} {currencySymbol}
                        </strong>
                      </div>
                    )}
                    {selectedTable.next_reservation_customer && (
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('حجز قادم', 'Next Booking')}</span>
                        <span>{selectedTable.next_reservation_customer}</span>
                      </div>
                    )}
                  </div>

                  {selectedTable.active_order_id ? (
                    orderDetailLoading && !selectedOrder ? (
                      <div style={{ display: 'grid', gap: 6, marginBottom: 12 }}>
                        <div className="ids-skeleton-row" />
                        <div className="ids-skeleton-row" style={{ width: '75%' }} />
                      </div>
                    ) : selectedOrder ? (
                      renderOrderItemsBox(selectedOrder)
                    ) : null
                  ) : null}

                  <div style={{ display: 'grid', gap: 8 }}>
                    {selectedTable.active_order_id && selectedOrder ? (
                      <>
                        {selectedOrder.status !== 'completed' && selectedOrder.status !== 'cancelled' && (
                          <Button
                            variant="secondary"
                            size="touch"
                            icon="plus"
                            fullWidth
                            disabled={busy}
                            onClick={() => void openQuickOrderModal('append', selectedOrder)}
                          >
                            {t('إضافة أصناف للطلب الحالي', 'Add Items to Order')}
                          </Button>
                        )}

                        {(selectedOrder.status === 'pending' ||
                          selectedOrder.status === 'preparing' ||
                          selectedOrder.status === 'ready') && (
                          <Button
                            variant="primary"
                            size="touch"
                            icon="send"
                            fullWidth
                            disabled={busy}
                            onClick={() => openDeliverDialog(selectedOrder)}
                          >
                            {t('إرسال الفاتورة للكاشير (تسليم)', 'Send Bill to Cashier')}
                          </Button>
                        )}

                        {selectedOrder.status === 'delivered' && (
                          <>
                            <Alert tone="good">
                              {t(
                                'تم إرسال الفاتورة إلى الكاشير وهي متاحة للتحصيل الآن.',
                                'Bill has been sent to the Cashier queue for payment.',
                              )}
                            </Alert>
                            {selectedTable.status !== 'available' && (
                              <Button
                                variant="primary"
                                size="touch"
                                icon="check"
                                fullWidth
                                loading={busy}
                                onClick={() => void handleTableStatusChange('available')}
                              >
                                {t('تحرير الطاولة الآن (متاحة لعميل جديد)', 'Release Table (Available)')}
                              </Button>
                            )}
                          </>
                        )}

                        {(selectedOrder.status === 'pending' ||
                          selectedOrder.status === 'preparing' ||
                          selectedOrder.status === 'ready' ||
                          selectedOrder.status === 'delivered') && (
                          <Button
                            variant="danger"
                            size="compact"
                            icon="trash"
                            fullWidth
                            disabled={busy}
                            onClick={() => {
                              setCancelReason('');
                              setCancelTarget(selectedOrder);
                            }}
                          >
                            {t('إلغاء الطلب وتحرير الطاولة', 'Cancel Order & Free Table')}
                          </Button>
                        )}
                      </>
                    ) : (
                      <>
                        <Button
                          variant="primary"
                          size="touch"
                          icon="plus"
                          fullWidth
                          onClick={() => void openQuickOrderModal('create')}
                        >
                          {t('إضافة طلب جديد للطاولة', 'New Dine-in Order')}
                        </Button>

                        <Button variant="secondary" icon="shift" fullWidth onClick={() => setResDialogOpen(true)}>
                          {t('تسجيل حجز على الطاولة', 'Book Reservation')}
                        </Button>

                        {selectedTable.status !== 'available' && (
                          <Button
                            variant="secondary"
                            fullWidth
                            loading={busy}
                            onClick={() => void handleTableStatusChange('available')}
                          >
                            {t('تحرير الطاولة (متاحة)', 'Mark Available')}
                          </Button>
                        )}
                      </>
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
      ) : tab === 'orders' ? (
        <div style={{ display: 'grid', gap: 16 }}>
          {readyDineInOrders.length > 0 && (
            <Alert tone="good" title={t(`يوجد ${readyDineInOrders.length} طلبات جاهزة للتسليم`, `${readyDineInOrders.length} ready orders waiting`)}>
              {t(
                'اضغط «إرسال للكاشير» لنقل الفاتورة إلى نقطة بيع الكاشير وتحرير الطاولة.',
                'Click "To Cashier" to hand off the bill to Cashier POS and free the table.',
              )}
            </Alert>
          )}

          <div className="ids-tabs">
            {(
              [
                ['active', t('نشطة بالمطبخ', 'Active')],
                ['ready', t('جاهزة للتسليم', 'Ready')],
                ['delivered', t('لدى الكاشير', 'At Cashier')],
                ['completed', t('مكتملة', 'Completed')],
                ['cancelled', t('ملغاة', 'Cancelled')],
                ['all', t('الكل', 'All')],
              ] as const
            ).map(([k, lbl]) => (
              <Button
                key={k}
                variant={orderFilter === k ? 'primary' : 'secondary'}
                size="compact"
                onClick={() => setOrderFilter(k)}
              >
                {lbl}
              </Button>
            ))}
          </div>

          <Surface title={t('سجل طلبات الصالة والفرع', 'Branch Service Orders')} noPadding>
            <DataTable
              columns={orderColumns}
              rows={filteredOrders}
              rowKey={(r) => String(r.id)}
              loading={loading}
              emptyTitle={t('لا توجد طلبات في هذا التصنيف.', 'No orders in this filter.')}
            />
          </Surface>
        </div>
      ) : (
        <div style={{ display: 'grid', gap: 18 }}>
          <Surface
            title={t('الحجوزات', 'Table Reservations')}
            action={
              <Button
                variant="secondary"
                size="compact"
                icon="layers"
                onClick={() => {
                  setMergeTableIds(tables.filter((tb) => tb.status === 'available').slice(0, 2).map((tb) => tb.id));
                  setMergeResOpen(true);
                }}
              >
                {t('حجز مدمج', 'Merge Tables Booking')}
              </Button>
            }
            noPadding
          >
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

      {/* Inspect Order Detail Dialog (Orders Tab) */}
      <Dialog
        open={inspectedOrder !== null}
        onClose={() => !busy && setInspectedOrder(null)}
        title={
          inspectedOrder
            ? t(
                `تفاصيل الطلب #${inspectedOrder.daily_order_number ?? inspectedOrder.id}`,
                `Order #${inspectedOrder.daily_order_number ?? inspectedOrder.id}`,
              )
            : ''
        }
        footer={
          inspectedOrder ? (
            <>
              <Button variant="secondary" disabled={busy} onClick={() => setInspectedOrder(null)}>
                {t('إغلاق', 'Close')}
              </Button>
              {inspectedOrder.status !== 'completed' && inspectedOrder.status !== 'cancelled' && (
                <Button
                  variant="secondary"
                  icon="plus"
                  disabled={busy}
                  onClick={() => void openQuickOrderModal('append', inspectedOrder)}
                >
                  {t('إضافة أصناف', 'Add Items')}
                </Button>
              )}
              {(inspectedOrder.status === 'pending' ||
                inspectedOrder.status === 'preparing' ||
                inspectedOrder.status === 'ready') && (
                <Button
                  variant="primary"
                  icon="send"
                  disabled={busy}
                  onClick={() => openDeliverDialog(inspectedOrder)}
                >
                  {t('إرسال للكاشير', 'Send to Cashier')}
                </Button>
              )}
            </>
          ) : null
        }
      >
        {inspectedOrder && (
          <div style={{ display: 'grid', gap: 10 }}>
            <div className="ids-kv-list">
              <div className="ids-kv-row">
                <span className="ids-muted">{t('الطاولة / النوع', 'Table / Type')}</span>
                <strong>
                  {inspectedOrder.table_number
                    ? t(`طاولة ${inspectedOrder.table_number}`, `Table ${inspectedOrder.table_number}`)
                    : inspectedOrder.order_type}
                </strong>
              </div>
              <div className="ids-kv-row">
                <span className="ids-muted">{t('الحالة', 'Status')}</span>
                <Badge tone={orderStatusMeta(inspectedOrder.status, t).tone}>
                  {orderStatusMeta(inspectedOrder.status, t).label}
                </Badge>
              </div>
              <div className="ids-kv-row">
                <span className="ids-muted">{t('الإجمالي', 'Total')}</span>
                <strong className="ids-num">
                  {moneyFmt(inspectedOrder.amount)} {currencySymbol}
                </strong>
              </div>
            </div>
            {renderOrderItemsBox(inspectedOrder)}
          </div>
        )}
      </Dialog>

      {/* Quick Dine-in Order / Append Items Dialog */}
      <Dialog
        open={quickOrderOpen}
        onClose={() => !busy && setQuickOrderOpen(false)}
        title={quickOrderTableLabel}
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
              {quickOrderTargetId ? t('إضافة للطلب الحالي', 'Append to Order') : t('إرسال للمطبخ', 'Send to Kitchen')}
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
                    <span className="ids-num" style={{ minWidth: 20, textAlign: 'center' }}>
                      {count}
                    </span>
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

      {/* Send Bill to Cashier & Release Table Dialog */}
      <Dialog
        open={deliverTarget !== null}
        onClose={() => !busy && setDeliverTarget(null)}
        title={
          deliverTarget
            ? t(
                `إرسال الطلب #${deliverTarget.daily_order_number ?? deliverTarget.id} للكاشير`,
                `Send Order #${deliverTarget.daily_order_number ?? deliverTarget.id} to Cashier`,
              )
            : ''
        }
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setDeliverTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              icon="send"
              loading={busy}
              onClick={() => void handleConfirmDeliverAndRelease()}
            >
              {t('تأكيد وإرسال للكاشير', 'Confirm Send to Cashier')}
            </Button>
          </>
        }
      >
        {deliverTarget && (
          <div style={{ display: 'grid', gap: 12 }}>
            <Alert tone="info">
              {t(
                `قيمة الفاتورة: ${moneyFmt(deliverTarget.amount)} ${currencySymbol} — ستظهر فوراً في شاشة الكاشير للتحصيل.`,
                `Bill total: ${moneyFmt(deliverTarget.amount)} ${currencySymbol} — it will appear immediately in Cashier POS.`,
              )}
            </Alert>

            {cashiers.length > 0 && (
              <Select
                label={t('اختيار الكاشير المستلم', 'Assign Cashier')}
                value={selectedCashierId}
                onChange={(e) => setSelectedCashierId(e.target.value)}
                options={cashiers.map((c) => ({
                  value: String(c.id),
                  label: `${c.name} (@${c.username})`,
                }))}
              />
            )}

            {deliverTarget.table_id && (
              <Switch
                checked={releaseTableOnDeliver}
                onChange={setReleaseTableOnDeliver}
                label={t(
                  'تحرير الطاولة فوراً لتصبح متاحة لعملاء جدد',
                  'Free the table immediately so new guests can sit',
                )}
              />
            )}
          </div>
        )}
      </Dialog>

      {/* Cancel Order Confirmation Dialog */}
      <Dialog
        open={cancelTarget !== null}
        onClose={() => !busy && setCancelTarget(null)}
        title={
          cancelTarget
            ? t(
                `إلغاء الطلب #${cancelTarget.daily_order_number ?? cancelTarget.id}`,
                `Cancel Order #${cancelTarget.daily_order_number ?? cancelTarget.id}`,
              )
            : ''
        }
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setCancelTarget(null)}>
              {t('تراجع', 'Keep Order')}
            </Button>
            <Button
              variant="danger"
              icon="trash"
              loading={busy}
              onClick={(e) => void handleConfirmCancelOrder(e as unknown as FormEvent)}
            >
              {t('تأكيد الإلغاء وتحرير الطاولة', 'Confirm Cancel')}
            </Button>
          </>
        }
      >
        <form onSubmit={(e) => void handleConfirmCancelOrder(e)} style={{ display: 'grid', gap: 10 }}>
          <Alert tone="warn">
            {t(
              'سيتم استرجاع المخزون المخصوم وتحرير الطاولة لتعود متاحة.',
              'Stock quantities will be restored and the table will become available.',
            )}
          </Alert>
          <Input
            label={t('سبب الإلغاء', 'Cancellation Reason')}
            value={cancelReason}
            onChange={(e) => setCancelReason(e.target.value)}
            placeholder={t('مثال: طلب العميل الإلغاء قبل التحضير', 'Optional reason...')}
          />
        </form>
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
            <Button
              variant="primary"
              loading={busy}
              onClick={(e) => void handleCreateReservation(e as unknown as FormEvent)}
            >
              {t('تأكيد الحجز', 'Confirm Booking')}
            </Button>
          </>
        }
      >
        <form onSubmit={(e) => void handleCreateReservation(e)} style={{ display: 'grid', gap: 10 }}>
          <Input
            label={t('اسم العميل', 'Guest Name')}
            value={resCustomer}
            onChange={(e) => setResCustomer(e.target.value)}
            required
          />
          <Input label={t('رقم الهاتف', 'Phone')} value={resPhone} onChange={(e) => setResPhone(e.target.value)} dir="ltr" />
          <Input
            label={t('عدد الأشخاص', 'Party Size')}
            type="number"
            min="1"
            value={resPersons}
            onChange={(e) => setResPersons(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('تاريخ ووقت الحجز', 'Date & Time')}
            type="datetime-local"
            value={resDateTime}
            onChange={(e) => setResDateTime(e.target.value)}
            dir="ltr"
          />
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
            <Button
              variant="primary"
              loading={busy}
              onClick={(e) => void handleCreateTableRequest(e as unknown as FormEvent)}
            >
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
          <Input
            label={t('الموقع المقترح', 'Suggested Area')}
            value={reqLocation}
            onChange={(e) => setReqLocation(e.target.value)}
          />
          <Input label={t('ملاحظات', 'Notes')} value={reqNotes} onChange={(e) => setReqNotes(e.target.value)} />
        </form>
      </Dialog>

      {/* Merged Multi-Table Reservation Dialog */}
      <Dialog
        open={mergeResOpen}
        onClose={() => !busy && setMergeResOpen(false)}
        title={t('حجز مدمج لعدة طاولات', 'Merged Multi-Table Reservation')}
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => setMergeResOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              loading={busy}
              onClick={(e) => void handleCreateMergedReservation(e as unknown as FormEvent)}
            >
              {t('تأكيد الحجز المدمج', 'Confirm Merged Booking')}
            </Button>
          </>
        }
      >
        <form onSubmit={(e) => void handleCreateMergedReservation(e)} style={{ display: 'grid', gap: 10 }}>
          <div>
            <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6 }}>
              {t('اختر الطاولات المطلوب دمجها (طاولتان على الأقل):', 'Select tables to merge (min 2):')}
            </div>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
              {tables.map((tb) => {
                const checked = mergeTableIds.includes(tb.id);
                return (
                  <Button
                    key={tb.id}
                    type="button"
                    size="compact"
                    variant={checked ? 'primary' : 'secondary'}
                    onClick={() =>
                      setMergeTableIds((prev) =>
                        prev.includes(tb.id) ? prev.filter((id) => id !== tb.id) : [...prev, tb.id],
                      )
                    }
                  >
                    {t(`طاولة ${tb.number}`, `T${tb.number}`)} ({tb.capacity})
                  </Button>
                );
              })}
            </div>
          </div>
          <Input
            label={t('اسم العميل', 'Guest Name')}
            value={mergeCustomer}
            onChange={(e) => setMergeCustomer(e.target.value)}
            required
          />
          <Input
            label={t('رقم الهاتف', 'Phone')}
            value={mergePhone}
            onChange={(e) => setMergePhone(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('عدد الأشخاص', 'Party Size')}
            type="number"
            min="1"
            value={mergePersons}
            onChange={(e) => setMergePersons(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('تاريخ ووقت الحجز', 'Date & Time')}
            type="datetime-local"
            value={mergeDateTime}
            onChange={(e) => setMergeDateTime(e.target.value)}
            dir="ltr"
          />
          <Input label={t('ملاحظات', 'Notes')} value={mergeNotes} onChange={(e) => setMergeNotes(e.target.value)} />
        </form>
      </Dialog>
    </div>
  );
}
