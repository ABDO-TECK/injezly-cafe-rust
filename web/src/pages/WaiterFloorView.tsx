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
import { useRealtimeReload } from '../lib/realtime';
import { ApprovalRequestControl } from '../components/ApprovalRequestControl';
import { WaiterOrderEditorView } from './WaiterOrderEditorView';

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
  readOnly?: boolean;
  embedded?: boolean;
}

type OrderFilterKey = 'all' | 'active' | 'ready' | 'delivered' | 'completed' | 'cancelled';

export function WaiterFloorView({ tab, branchId, userRole, readOnly, embedded }: WaiterFloorViewProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();
  const isReadOnly = Boolean(readOnly) || userRole !== 'waiter';

  const [tables, setTables] = useState<FloorTableSummary[]>([]);
  const [reservations, setReservations] = useState<TableReservation[]>([]);
  const [requests, setRequests] = useState<TableRequest[]>([]);
  const [branchOrders, setBranchOrders] = useState<OrderDetail[]>([]);
  const [cashiers, setCashiers] = useState<BranchCashierSummary[]>([]);
  const [currencySymbol, setCurrencySymbol] = useState('ج.م');

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [areaFilter, setAreaFilter] = useState<string>('all');
  const [tablePage, setTablePage] = useState(1);
  const [tablePageSize, setTablePageSize] = useState(16);
  const [busy, setBusy] = useState(false);

  // Orders tab filters & detail modal
  const [orderFilter, setOrderFilter] = useState<OrderFilterKey>('active');
  const [inspectedOrder, setInspectedOrder] = useState<OrderDetail | null>(null);

  // Full-Page Order Editor (create OR edit full order)
  const [catalog, setCatalog] = useState<PosCatalogPayload | null>(null);
  const [editorState, setEditorState] = useState<{
    mode: 'create' | 'edit';
    tableId: number | null;
    order?: OrderDetail | null;
  } | null>(null);

  // Send Bill to Cashier & Release Table Dialog
  const [deliverTarget, setDeliverTarget] = useState<OrderDetail | null>(null);
  const [selectedCashierId, setSelectedCashierId] = useState<string>('');
  const [releaseTableOnDeliver, setReleaseTableOnDeliver] = useState(true);

  // Cancel Order Dialog
  const [cancelTarget, setCancelTarget] = useState<OrderDetail | null>(null);
  const [cancelReason, setCancelReason] = useState('');

  // Reservation Dialog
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
        apiClient.listReservations(branchId, true),
        apiClient.listTableRequests(branchId),
        apiClient.listPosOrders(branchId, 'all'),
        apiClient.listBranchCashiers(branchId),
        apiClient.getPosCatalog(branchId),
      ]);
      setTables(tbls);
      setReservations(resList);
      setRequests(reqList);
      setBranchOrders(ordList.filter((o) => o.order_type === 'dine_in'));
      setCashiers(cashierList);
      setCatalog(cat);
      setCurrencySymbol(cat.config.currency_symbol);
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

  const wsState = useRealtimeReload(
    (ev) =>
      (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) &&
      (ev.event === 'table_updated' ||
        ev.event === 'order_created' ||
        ev.event === 'order_status_changed' ||
        ev.event === 'order_paid' ||
        ev.event === 'order_cancelled' ||
        ev.event === 'invoice_cancelled' ||
        ev.event === 'reservation_updated' ||
        ev.event === 'table_request_updated' ||
        ev.event === 'catalog_updated' ||
        ev.event === 'availability_updated' ||
        ev.event === 'inventory_updated' ||
        ev.event === 'settings_updated' ||
        ev.event === 'currency_updated'),
    () => {
      void loadData();
    },
    150,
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

  const isTicketOnly = catalog?.config.barista_workflow_mode === 'ticket_only';
  const canApproveRequests = userRole === 'owner' || userRole === 'branch_manager';
  const canCreateTableRequest =
    !isReadOnly && (userRole !== 'waiter' || catalog?.config.allow_waiter_table_requests !== false);
  const canCreateReservation =
    !isReadOnly && (userRole !== 'waiter' || catalog?.config.allow_waiter_reservations !== false);

  async function ensureCatalogLoaded(): Promise<PosCatalogPayload | null> {
    if (catalog) return catalog;
    if (!branchId) return null;
    try {
      const cat = await apiClient.getPosCatalog(branchId);
      setCatalog(cat);
      setCurrencySymbol(cat.config.currency_symbol);
      return cat;
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل القائمة', 'Catalog load failed'), 'bad');
      return null;
    }
  }

  async function openOrderEditor(
    mode: 'create' | 'edit',
    tableId: number | null,
    targetOrder?: OrderDetail | null,
    orderIdFallback?: number,
  ) {
    if (!branchId) return;
    setBusy(true);
    try {
      const cat = await ensureCatalogLoaded();
      if (!cat) return;

      let resolvedOrder: OrderDetail | null = targetOrder ?? null;
      if (mode === 'edit' && !resolvedOrder && orderIdFallback) {
        resolvedOrder = await apiClient.getPosOrder(orderIdFallback, branchId);
      }
      if (mode === 'edit' && !resolvedOrder) return;

      setInspectedOrder(null);
      setEditorState({
        mode,
        tableId,
        order: resolvedOrder,
      });
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر فتح محرر الطلب', 'Failed to open order editor'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function viewOrderDetails(orderId: number, cached?: OrderDetail | null) {
    if (cached) {
      setInspectedOrder(cached);
      return;
    }
    if (!branchId) return;
    setBusy(true);
    try {
      const detail = await apiClient.getPosOrder(orderId, branchId);
      setInspectedOrder(detail);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل تفاصيل الطلب', 'Failed to load order details'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function openDeliverById(orderId: number, cached?: OrderDetail | null) {
    if (cached) {
      openDeliverDialog(cached);
      return;
    }
    if (!branchId) return;
    setBusy(true);
    try {
      const detail = await apiClient.getPosOrder(orderId, branchId);
      openDeliverDialog(detail);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل الطلب للتسليم', 'Failed to load order'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleMarkReady(orderId: number) {
    if (!branchId) return;
    setBusy(true);
    try {
      const updated = await apiClient.transitionOrderStatus(orderId, 'ready', branchId);
      setInspectedOrder((prev) => (prev?.id === updated.id ? updated : prev));
      pushToast(
        t(
          `تم استلام الطلب #${updated.daily_order_number ?? updated.id} من الباريستا`,
          `Order #${updated.daily_order_number ?? updated.id} received from Barista`,
        ),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحديث حالة الطلب', 'Status update failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handlePrintKitchenTicket(orderId: number) {
    if (!branchId) return;
    setBusy(true);
    try {
      const res = await apiClient.printKitchenTicket(orderId, { branch_id: branchId });
      pushToast(
        res.dispatched_hardware
          ? t(`تمت طباعة بون المطبخ (${res.printer_name})`, `Kitchen ticket printed (${res.printer_name})`)
          : t(`تم تجهيز معاينة بون المطبخ (${res.printer_name})`, `Prepared kitchen preview (${res.printer_name})`),
        'good',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر طباعة بون المطبخ', 'Kitchen print failed'),
        'bad',
      );
    } finally {
      setBusy(false);
    }
  }

  async function handleRemoveOrderItem(orderId: number, itemId: number) {
    if (!branchId) return;
    setBusy(true);
    try {
      const updated = await apiClient.removePosOrderItem(orderId, itemId, branchId);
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

  async function executeCancelOrder(approvalRequestId?: number) {
    if (!branchId || !cancelTarget) return;
    setBusy(true);
    try {
      await apiClient.cancelPosOrder(
        cancelTarget.id,
        branchId,
        cancelReason.trim() || t('إلغاء من النادل', 'Cancelled by waiter'),
        approvalRequestId ? { approval_request_id: approvalRequestId } : undefined,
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
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إلغاء الطلب', 'Cancel failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleConfirmCancelOrder(e: FormEvent) {
    e.preventDefault();
    await executeCancelOrder();
  }

  async function handleTableStatusChange(tableId: number, status: TableStatus) {
    if (!branchId) return;
    setBusy(true);
    try {
      await apiClient.updateTableStatus(tableId, status, branchId);
      pushToast(t('تم تحرير الطاولة وأصبحت متاحة الآن', 'Table released and marked available'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحديث الطاولة', 'Update failed'), 'bad');
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateReservation(e: FormEvent) {
    e.preventDefault();
    if (!branchId || !resTargetTableId) return;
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
      pushToast(t('تم تأكيد الحجز', 'Reservation confirmed'), 'good');
      setResDialogOpen(false);
      setResTargetTableId(null);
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
      render: (r) =>
        r.items
          .map((it) => {
            const mods =
              it.modifiers && it.modifiers.length > 0
                ? ` (${it.modifiers.map((m) => `+${m.modifier_name}`).join(', ')})`
                : '';
            return `${it.quantity}× ${it.product_name}${mods}`;
          })
          .join(' · '),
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
          {!isReadOnly && r.status !== 'cancelled' && (
            <Button
              variant="secondary"
              size="compact"
              icon="printer"
              disabled={busy}
              onClick={() => void handlePrintKitchenTicket(r.id)}
            >
              {t('بون المطبخ', 'Kitchen Slip')}
            </Button>
          )}
          {!isReadOnly && r.status !== 'completed' && r.status !== 'cancelled' && (
            <Button
              variant="secondary"
              size="compact"
              icon="orders"
              disabled={busy}
              onClick={() => void openOrderEditor('edit', r.table_id, r)}
            >
              {t('تعديل الطلب', 'Edit')}
            </Button>
          )}
          {!isReadOnly &&
            (isTicketOnly
              ? (r.status === 'pending' || r.status === 'preparing' || r.status === 'ready') && (
                  <Button
                    variant="primary"
                    size="compact"
                    icon="send"
                    disabled={busy}
                    onClick={() => openDeliverDialog(r)}
                  >
                    {t('تم التسليم · للكاشير', 'Delivered · To Cashier')}
                  </Button>
                )
              : (
                <>
                  {(r.status === 'pending' || r.status === 'preparing') && (
                    <Button
                      variant="primary"
                      size="compact"
                      icon="check"
                      disabled={busy}
                      onClick={() => void handleMarkReady(r.id)}
                    >
                      {t('استلام من الباريستا', 'Pickup')}
                    </Button>
                  )}
                  {r.status === 'ready' && (
                    <Button
                      variant="primary"
                      size="compact"
                      icon="send"
                      disabled={busy}
                      onClick={() => openDeliverDialog(r)}
                    >
                      {t('تم التسليم للعميل · للكاشير', 'Delivered · To Cashier')}
                    </Button>
                  )}
                </>
              ))}
          {!isReadOnly && r.status === 'cancelled' && (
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
        <Badge tone={r.status === 'confirmed' ? 'info' : r.status === 'completed' ? 'good' : r.status === 'pending' ? 'warn' : 'bad'}>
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
        !isReadOnly && (r.status === 'confirmed' || r.status === 'pending') ? (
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
          {r.status === 'approved'
            ? t('تمت الموافقة', 'Approved')
            : r.status === 'rejected'
              ? t('مرفوض', 'Rejected')
              : t('قيد المراجعة', 'Pending')}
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
    const canModifyItems = !isReadOnly && order.status !== 'completed' && order.status !== 'cancelled';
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
              {it.modifiers && it.modifiers.length > 0 && (
                <div style={{ fontSize: 11.5, color: 'var(--ids-accent)', marginTop: 2 }}>
                  {it.modifiers.map((m) => `+ ${m.modifier_name}`).join(' · ')}
                </div>
              )}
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

  if (editorState && catalog) {
    return (
      <WaiterOrderEditorView
        mode={editorState.mode}
        branchId={branchId}
        catalog={catalog}
        tables={tables}
        initialTableId={editorState.tableId}
        editingOrder={editorState.order}
        onCancel={() => setEditorState(null)}
        onSaved={(saved) => {
          setEditorState(null);
          setInspectedOrder((prev) => (prev?.id === saved.id ? saved : prev));
          void loadData();
        }}
      />
    );
  }

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      {embedded ? (
        <div
          style={{
            display: 'flex',
            justifyContent: 'flex-end',
            gap: 8,
            alignItems: 'center',
            flexWrap: 'wrap',
          }}
        >
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'bad'}>
            {wsState === 'live' ? t('مباشر', 'Live') : wsState === 'reconnecting' ? t('إعادة اتصال', 'Syncing') : t('منقطع', 'Offline')}
          </Badge>
          {isReadOnly && (
            <Badge tone="info">
              {t('مشاهدة فقط · التنفيذ للنادل', 'Read-Only · Waiter Operates')}
            </Badge>
          )}
          {!isReadOnly && (
            <>
              {canCreateReservation && (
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
              )}
              {canCreateTableRequest && (
                <Button variant="secondary" size="compact" icon="plus" onClick={() => setReqDialogOpen(true)}>
                  {t('طلب طاولة إضافية', 'Request Table')}
                </Button>
              )}
            </>
          )}
          <Button variant="secondary" size="compact" icon="refresh" loading={loading} onClick={() => void loadData()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      ) : (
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
            {isReadOnly && (
              <Badge tone="info">
                {t('مشاهدة فقط · التنفيذ للنادل', 'Read-Only · Waiter Operates')}
              </Badge>
            )}
            {!isReadOnly && (
              <>
                {canCreateReservation && (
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
                )}
                {canCreateTableRequest && (
                  <Button variant="secondary" size="compact" icon="plus" onClick={() => setReqDialogOpen(true)}>
                    {t('طلب طاولة إضافية', 'Request Table')}
                  </Button>
                )}
              </>
            )}
            <Button variant="secondary" size="compact" icon="refresh" loading={loading} onClick={() => void loadData()}>
              {t('تحديث', 'Refresh')}
            </Button>
          </div>
        </div>
      )}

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

          <div className="ops-floor-grid-full">
            {paginatedTables.map((tb) => {
              const orderMeta = tb.active_order_status ? orderStatusMeta(tb.active_order_status, t) : null;
              const activeOrder = tb.active_order_id
                ? branchOrders.find((o) => o.id === tb.active_order_id) ?? null
                : null;
              const activeReservation =
                reservations.find(
                  (r) =>
                    r.table_id === tb.id &&
                    (r.status === 'confirmed' || r.status === 'pending'),
                ) ?? null;

              return (
                <div key={tb.id} className="ops-table-card">
                  <div style={{ display: 'grid', gap: 8 }}>
                    <div className="ops-table-top">
                      <strong className="ids-num">
                        {t(`طاولة ${String(tb.number).padStart(2, '0')}`, `T${String(tb.number).padStart(2, '0')}`)}
                      </strong>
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

                    <div className="ids-muted" style={{ fontSize: 12.5 }}>
                      <span className="ids-num">{tb.capacity}</span> {t('مقاعد', 'seats')} ·{' '}
                      {tb.location ?? t('الصالة', 'Floor')}
                      {tb.next_reservation_customer && (
                        <div style={{ marginTop: 3, color: 'var(--ids-accent)', fontWeight: 600 }}>
                          {t('محجوزة لـ:', 'Booked for:')} {tb.next_reservation_customer}
                        </div>
                      )}
                      {tb.active_order_amount ? (
                        <span
                          className="ids-num"
                          style={{ display: 'block', marginTop: 4, color: 'var(--ids-text)', fontWeight: 700 }}
                        >
                          {tb.active_items_count} {t('أصناف', 'items')} · {moneyFmt(tb.active_order_amount)}{' '}
                          {currencySymbol}
                        </span>
                      ) : null}
                    </div>
                  </div>

                  <div className="ops-table-actions">
                    {!isReadOnly && tb.status === 'reserved' ? (
                      <>
                        {activeReservation ? (
                          <>
                            <Button
                              variant="primary"
                              size="compact"
                              icon="check"
                              disabled={busy}
                              onClick={() => void handleReservationAction(activeReservation.id, 'completed')}
                            >
                              {t('وصول العميل (تجهيز الطاولة)', 'Seat Guest Now')}
                            </Button>
                            <Button
                              variant="danger"
                              size="compact"
                              disabled={busy}
                              onClick={() => void handleReservationAction(activeReservation.id, 'cancelled')}
                            >
                              {t('إلغاء الحجز', 'Cancel Booking')}
                            </Button>
                          </>
                        ) : (
                          <Button
                            variant="secondary"
                            size="compact"
                            disabled={busy}
                            onClick={() => void handleTableStatusChange(tb.id, 'available')}
                          >
                            {t('فك الحجز', 'Unreserve')}
                          </Button>
                        )}
                      </>
                    ) : tb.active_order_id ? (
                      <>
                        {!isReadOnly && tb.active_order_status !== 'completed' && tb.active_order_status !== 'cancelled' && (
                          <Button
                            variant="secondary"
                            size="compact"
                            icon="orders"
                            disabled={busy}
                            onClick={() =>
                              void openOrderEditor('edit', tb.id, activeOrder, tb.active_order_id ?? undefined)
                            }
                          >
                            {t('تعديل الطلب', 'Edit Order')}
                          </Button>
                        )}

                        {!isReadOnly &&
                          (isTicketOnly
                            ? (tb.active_order_status === 'pending' ||
                                tb.active_order_status === 'preparing' ||
                                tb.active_order_status === 'ready') && (
                                <Button
                                  variant="primary"
                                  size="compact"
                                  icon="send"
                                  disabled={busy}
                                  onClick={() => void openDeliverById(tb.active_order_id!, activeOrder)}
                                >
                                  {t('تم التسليم · للكاشير', 'Delivered · To Cashier')}
                                </Button>
                              )
                            : (
                              <>
                                {(tb.active_order_status === 'pending' || tb.active_order_status === 'preparing') && (
                                  <Button
                                    variant="primary"
                                    size="compact"
                                    icon="check"
                                    disabled={busy}
                                    onClick={() => void handleMarkReady(tb.active_order_id!)}
                                  >
                                    {t('استلام من الباريستا', 'Pickup')}
                                  </Button>
                                )}

                                {tb.active_order_status === 'ready' && (
                                  <Button
                                    variant="primary"
                                    size="compact"
                                    icon="send"
                                    disabled={busy}
                                    onClick={() => void openDeliverById(tb.active_order_id!, activeOrder)}
                                  >
                                    {t('تم التسليم · للكاشير', 'Deliver · Cashier')}
                                  </Button>
                                )}
                              </>
                            ))}

                        {!isReadOnly && tb.active_order_status === 'delivered' && (
                          <Button
                            variant="primary"
                            size="compact"
                            icon="check"
                            disabled={busy}
                            onClick={() => void handleTableStatusChange(tb.id, 'available')}
                          >
                            {t('تحرير الطاولة', 'Free Table')}
                          </Button>
                        )}

                        <Button
                          variant="secondary"
                          size="compact"
                          icon="orders"
                          disabled={busy}
                          onClick={() => void viewOrderDetails(tb.active_order_id!, activeOrder)}
                        >
                          {t('التفاصيل', 'Details')}
                        </Button>
                        {!isReadOnly && (
                          <Button
                            variant="secondary"
                            size="compact"
                            icon="printer"
                            disabled={busy}
                            onClick={() => void handlePrintKitchenTicket(tb.active_order_id!)}
                          >
                            {t('بون المطبخ', 'Kitchen Slip')}
                          </Button>
                        )}
                      </>
                    ) : !isReadOnly ? (
                      <>
                        <Button
                          variant="primary"
                          size="compact"
                          icon="plus"
                          disabled={busy}
                          onClick={() => void openOrderEditor('create', tb.id)}
                        >
                          {t('طلب جديد', 'New Order')}
                        </Button>

                        {tb.status === 'available' ? (
                          canCreateReservation ? (
                            <Button
                              variant="secondary"
                              size="compact"
                              icon="shift"
                              disabled={busy}
                              onClick={() => {
                                setResTargetTableId(tb.id);
                                setResDialogOpen(true);
                              }}
                            >
                              {t('حجز', 'Reserve')}
                            </Button>
                          ) : null
                        ) : (
                          <Button
                            variant="secondary"
                            size="compact"
                            icon="check"
                            disabled={busy}
                            onClick={() => void handleTableStatusChange(tb.id, 'available')}
                          >
                            {t('تحرير الطاولة', 'Free Table')}
                          </Button>
                        )}
                      </>
                    ) : null}
                  </div>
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
                ['active', t('نشطة لدى الباريستا', 'Active')],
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
              canCreateReservation ? (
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
              ) : undefined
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
        size="lg"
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
              {!isReadOnly && inspectedOrder.status !== 'cancelled' && (
                <Button
                  variant="secondary"
                  icon="printer"
                  disabled={busy}
                  onClick={() => void handlePrintKitchenTicket(inspectedOrder.id)}
                >
                  {t('طباعة بون المطبخ', 'Print Kitchen Slip')}
                </Button>
              )}
              {!isReadOnly && inspectedOrder.status !== 'completed' && inspectedOrder.status !== 'cancelled' && (
                <Button
                  variant="secondary"
                  icon="orders"
                  disabled={busy}
                  onClick={() => void openOrderEditor('edit', inspectedOrder.table_id, inspectedOrder)}
                >
                  {t('تعديل الطلب', 'Edit Order')}
                </Button>
              )}
              {!isReadOnly &&
                (isTicketOnly
                  ? (inspectedOrder.status === 'pending' ||
                      inspectedOrder.status === 'preparing' ||
                      inspectedOrder.status === 'ready') && (
                      <Button
                        variant="primary"
                        icon="send"
                        disabled={busy}
                        onClick={() => openDeliverDialog(inspectedOrder)}
                      >
                        {t('تم التسليم · للكاشير', 'Delivered · To Cashier')}
                      </Button>
                    )
                  : (
                    <>
                      {(inspectedOrder.status === 'pending' || inspectedOrder.status === 'preparing') && (
                        <Button
                          variant="primary"
                          icon="check"
                          disabled={busy}
                          onClick={() => void handleMarkReady(inspectedOrder.id)}
                        >
                          {t('استلام من الباريستا', 'Pickup from Barista')}
                        </Button>
                      )}
                      {inspectedOrder.status === 'ready' && (
                        <Button
                          variant="primary"
                          icon="send"
                          disabled={busy}
                          onClick={() => openDeliverDialog(inspectedOrder)}
                        >
                          {t('تم التسليم للعميل · للكاشير', 'Delivered · Send to Cashier')}
                        </Button>
                      )}
                    </>
                  ))}
              {!isReadOnly &&
                (inspectedOrder.status === 'pending' ||
                  inspectedOrder.status === 'preparing' ||
                  inspectedOrder.status === 'ready' ||
                  inspectedOrder.status === 'delivered') && (
                <Button
                  variant="danger"
                  icon="trash"
                  disabled={busy}
                  onClick={() => {
                    setCancelReason('');
                    setCancelTarget(inspectedOrder);
                  }}
                >
                  {t('إلغاء الطلب', 'Cancel Order')}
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
        size="sm"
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
          {cancelTarget && (
            <ApprovalRequestControl
              branchId={branchId}
              actionType="waiter_cancel_order"
              targetOrderId={cancelTarget.id}
              summary={t(
                `إلغاء طلب النادل #${cancelTarget.daily_order_number ?? cancelTarget.id}`,
                `Cancel waiter order #${cancelTarget.daily_order_number ?? cancelTarget.id}`,
              )}
              reason={cancelReason}
              onApproved={(req) => void executeCancelOrder(req.id)}
            />
          )}
        </form>
      </Dialog>

      {/* Reservation Dialog */}
      <Dialog
        open={resDialogOpen}
        onClose={() => !busy && setResDialogOpen(false)}
        size="lg"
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
        <form onSubmit={(e) => void handleCreateReservation(e)} className="ids-form-2">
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
        size="lg"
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
        <form onSubmit={(e) => void handleCreateMergedReservation(e)} style={{ display: 'grid', gap: 12 }}>
          {tables.filter((tb) => tb.status === 'available').length < 2 ? (
            <Alert tone="warn">
              {t('يلزم وجود طاولتين متاحتين على الأقل لإجراء حجز مدمج.', 'At least 2 available tables are required.')}
            </Alert>
          ) : (
            <MultiSelect
              label={t('الطاولات المطلوب دمجها (طاولتان على الأقل)', 'Tables to merge (min 2)')}
              placeholder={t('ابحث واختر الطاولات المتاحة...', 'Search & select available tables...')}
              options={tables
                .filter((tb) => tb.status === 'available')
                .map((tb) => ({
                  value: tb.id,
                  label: t(`طاولة ${tb.number}`, `Table ${tb.number}`),
                  subtitle: `${tb.capacity} ${t('مقاعد', 'seats')}${tb.location ? ` · ${tb.location}` : ''}`,
                  group: tb.location || t('الصالة الرئيسية', 'Main Hall'),
                }))}
              selected={mergeTableIds}
              onChange={setMergeTableIds}
              defaultOpen
              maxListHeight={200}
            />
          )}
          <div className="ids-form-2">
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
          </div>
          <Input label={t('ملاحظات', 'Notes')} value={mergeNotes} onChange={(e) => setMergeNotes(e.target.value)} />
        </form>
      </Dialog>
    </div>
  );
}
