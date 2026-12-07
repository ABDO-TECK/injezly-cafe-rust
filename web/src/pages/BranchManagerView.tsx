import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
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
  type BranchAvailabilityCatalog,
  type BranchOverview,
  type FinancialDailyRow,
  type FinancialReport,
  type FloorTableSummary,
  type InventoryAdjustMode,
  type InventoryHistoryEntry,
  type InventoryItem,
  type ManagerRecentOrder,
  type OwnerCatalog,
  type OwnerProduct,
  type PaymentBreakdownRow,
  type StaffMember,
  type TableStatus,
  type TopProductReportRow,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

export type ManagerTab =
  | 'overview'
  | 'inventory'
  | 'availability'
  | 'staff'
  | 'tables'
  | 'reports';

export interface BranchManagerViewProps {
  tab: ManagerTab;
  branchId: number | null;
  currentUserId: number;
  onNavigateTab?: (tab: ManagerTab) => void;
}

type StaffEditableRole = 'cashier' | 'waiter' | 'employee';

function stockTone(qty: number): 'good' | 'warn' | 'bad' {
  if (qty <= 0) return 'bad';
  if (qty <= 10) return 'warn';
  return 'good';
}

function formatMoney(val: string, symbol: string): string {
  const num = Number(val);
  const formatted = Number.isFinite(num)
    ? num.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
    : val;
  return `${formatted} ${symbol}`;
}

function formatShortTime(iso: string): string {
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return iso;
  return dt.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function isoDateDaysAgo(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() - days);
  return d.toISOString().slice(0, 10);
}

export function BranchManagerView({
  tab,
  branchId,
  currentUserId,
  onNavigateTab,
}: BranchManagerViewProps) {
  const { isAr, t, roleLabel } = useI18n();
  const { pushToast } = useToast();

  const [overview, setOverview] = useState<BranchOverview | null>(null);
  const [inventory, setInventory] = useState<InventoryItem[]>([]);
  const [history, setHistory] = useState<InventoryHistoryEntry[]>([]);
  const [availability, setAvailability] = useState<BranchAvailabilityCatalog | null>(null);
  const [managerCatalog, setManagerCatalog] = useState<OwnerCatalog | null>(null);
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const [tables, setTables] = useState<FloorTableSummary[]>([]);
  const [report, setReport] = useState<FinancialReport | null>(null);
  const [reportStartDate, setReportStartDate] = useState(() => isoDateDaysAgo(29));
  const [reportEndDate, setReportEndDate] = useState(() => isoDateDaysAgo(0));
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [invSearch, setInvSearch] = useState('');
  const [invFilter, setInvFilter] = useState<'all' | 'low' | 'out'>('all');
  const [availSearch, setAvailSearch] = useState('');
  const [busySwitchKey, setBusySwitchKey] = useState<string | null>(null);

  // Inventory adjust modal state
  const [adjustTarget, setAdjustTarget] = useState<InventoryItem | null>(null);
  const [adjustMode, setAdjustMode] = useState<InventoryAdjustMode>('add');
  const [adjustAmount, setAdjustAmount] = useState('10');
  const [adjustNotes, setAdjustNotes] = useState('');
  const [adjustSubmitting, setAdjustSubmitting] = useState(false);

  // Staff dialogs state
  const [addStaffOpen, setAddStaffOpen] = useState(false);
  const [newUsername, setNewUsername] = useState('');
  const [newPassword, setNewPassword] = useState('');
  const [newName, setNewName] = useState('');
  const [newEmail, setNewEmail] = useState('');
  const [newPhone, setNewPhone] = useState('');
  const [newRole, setNewRole] = useState<StaffEditableRole>('cashier');
  const [staffSubmitting, setStaffSubmitting] = useState(false);

  const [editTarget, setEditTarget] = useState<StaffMember | null>(null);
  const [editName, setEditName] = useState('');
  const [editEmail, setEditEmail] = useState('');
  const [editPhone, setEditPhone] = useState('');
  const [editRole, setEditRole] = useState<StaffEditableRole>('cashier');

  const [resetTarget, setResetTarget] = useState<StaffMember | null>(null);
  const [resetPassword, setResetPassword] = useState('');

  const [deleteTarget, setDeleteTarget] = useState<StaffMember | null>(null);

  // Branch Product & Pricing Modal State
  const [prodDialogOpen, setProdDialogOpen] = useState(false);
  const [editingProduct, setEditingProduct] = useState<OwnerProduct | null>(null);
  const [prodName, setProdName] = useState('');
  const [prodDesc, setProdDesc] = useState('');
  const [prodCategoryId, setProdCategoryId] = useState('');
  const [prodPrice, setProdPrice] = useState('0');
  const [prodCostPrice, setProdCostPrice] = useState('');
  const [prodUseVariants, setProdUseVariants] = useState(false);
  const [prodAvail, setProdAvail] = useState(true);
  const [prodRequiresBarista, setProdRequiresBarista] = useState(true);
  const [prodVariants, setProdVariants] = useState<Array<{ size: string; price: string; cost_price: string }>>([
    { size: 'وسط', price: '0', cost_price: '' },
  ]);
  const [prodSubmitting, setProdSubmitting] = useState(false);

  // Tables CRUD Modal State
  const [tableDialogOpen, setTableDialogOpen] = useState(false);
  const [editingTable, setEditingTable] = useState<FloorTableSummary | null>(null);
  const [tblNumber, setTblNumber] = useState('');
  const [tblCapacity, setTblCapacity] = useState('4');
  const [tblLocation, setTblLocation] = useState('الصالة الرئيسية');
  const [tblStatus, setTblStatus] = useState<TableStatus>('available');
  const [deleteTableTarget, setDeleteTableTarget] = useState<FloorTableSummary | null>(null);
  const [tableSubmitting, setTableSubmitting] = useState(false);

  const loadData = useCallback(async () => {
    if (!branchId) return;
    setLoading(true);
    setError(null);
    try {
      if (tab === 'overview') {
        const [ov, inv, av, st] = await Promise.all([
          apiClient.getManagerOverview(branchId),
          apiClient.getManagerInventory(branchId),
          apiClient.getManagerAvailability(branchId),
          apiClient.getManagerStaff(branchId),
        ]);
        setOverview(ov);
        setInventory(inv);
        setAvailability(av);
        setStaff(st);
      } else if (tab === 'inventory') {
        const [inv, hist] = await Promise.all([
          apiClient.getManagerInventory(branchId),
          apiClient.getManagerInventoryHistory(branchId, 50),
        ]);
        setInventory(inv);
        setHistory(hist);
      } else if (tab === 'availability') {
        const [av, cat] = await Promise.all([
          apiClient.getManagerAvailability(branchId),
          apiClient.getManagerCatalog(branchId),
        ]);
        setAvailability(av);
        setManagerCatalog(cat);
      } else if (tab === 'staff') {
        const st = await apiClient.getManagerStaff(branchId);
        setStaff(st);
      } else if (tab === 'tables') {
        const tblList = await apiClient.getFloorTables(branchId);
        setTables(tblList);
      } else if (tab === 'reports') {
        const rep = await apiClient.getManagerFinancialReport({
          startDate: reportStartDate,
          endDate: reportEndDate,
          branchId,
        });
        setReport(rep);
      }
    } catch (err) {
      setError(
        err instanceof ApiError
          ? err.message
          : t('تعذر تحميل بيانات مدير الفرع', 'Failed to load branch manager data'),
      );
    } finally {
      setLoading(false);
    }
  }, [branchId, tab, reportStartDate, reportEndDate, t]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const wsState = useRealtimeReload(
    (ev) =>
      (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) &&
      (ev.event === 'order_created' ||
        ev.event === 'order_status_changed' ||
        ev.event === 'order_paid' ||
        ev.event === 'order_cancelled' ||
        ev.event === 'invoice_cancelled' ||
        ev.event === 'table_updated' ||
        ev.event === 'table_request_updated' ||
        ev.event === 'reservation_updated' ||
        ev.event === 'inventory_updated' ||
        ev.event === 'availability_updated' ||
        ev.event === 'staff_updated' ||
        ev.event === 'catalog_updated' ||
        ev.event === 'user_updated' ||
        ev.event === 'settings_updated' ||
        ev.event === 'currency_updated' ||
        ev.event === 'branch_updated' ||
        ev.event === 'profile_updated'),
    () => {
      void loadData();
    },
    150,
  );

  const filteredInventory = useMemo(() => {
    const q = invSearch.trim().toLowerCase();
    return inventory.filter((item) => {
      if (invFilter === 'low' && !(item.quantity > 0 && item.quantity <= 10)) return false;
      if (invFilter === 'out' && item.quantity > 0) return false;
      if (!q) return true;
      return (
        item.product_name.toLowerCase().includes(q) ||
        item.size.toLowerCase().includes(q) ||
        (item.category_name ?? '').toLowerCase().includes(q)
      );
    });
  }, [inventory, invFilter, invSearch]);

  const filteredProducts = useMemo(() => {
    const prods = availability?.products ?? [];
    const q = availSearch.trim().toLowerCase();
    if (!q) return prods;
    return prods.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        (p.category_name ?? '').toLowerCase().includes(q) ||
        p.variants.some((v) => v.size.toLowerCase().includes(q)),
    );
  }, [availability, availSearch]);

  function openAdjustDialog(item: InventoryItem, defaultMode: InventoryAdjustMode = 'add') {
    setAdjustTarget(item);
    setAdjustMode(defaultMode);
    setAdjustAmount(defaultMode === 'set' ? String(item.quantity) : '10');
    setAdjustNotes('');
  }

  async function handleAdjustSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!adjustTarget || !branchId) return;
    const parsed = Number.parseInt(adjustAmount, 10);
    if (!Number.isFinite(parsed)) {
      pushToast(t('أدخل كمية صحيحة', 'Enter a valid integer quantity'), 'warn');
      return;
    }

    setAdjustSubmitting(true);
    try {
      await apiClient.adjustManagerInventory({
        branch_id: branchId,
        variant_id: adjustTarget.variant_id,
        mode: adjustMode,
        amount: parsed,
        notes: adjustNotes.trim() || undefined,
      });
      pushToast(t('تم تحديث المخزون وتسجيل الحركة بنجاح', 'Inventory adjusted and logged'), 'good');
      setAdjustTarget(null);
      await loadData();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تعديل المخزون', 'Adjustment failed'),
        'bad',
      );
    } finally {
      setAdjustSubmitting(false);
    }
  }

  async function handleToggleCategory(categoryId: number, next: boolean) {
    if (!branchId) return;
    const key = `cat-${categoryId}`;
    setBusySwitchKey(key);
    try {
      await apiClient.toggleManagerCategoryAvailability(categoryId, next, branchId);
      pushToast(
        next ? t('تم تفعيل الفئة في الفرع', 'Category enabled in branch') : t('تم إيقاف الفئة في الفرع', 'Category disabled in branch'),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التحديث', 'Update failed'), 'bad');
    } finally {
      setBusySwitchKey(null);
    }
  }

  async function handleToggleProduct(productId: number, next: boolean) {
    if (!branchId) return;
    const key = `prod-${productId}`;
    setBusySwitchKey(key);
    try {
      await apiClient.toggleManagerProductAvailability(productId, next, branchId);
      pushToast(
        next ? t('تم تفعيل الصنف في الفرع', 'Product enabled in branch') : t('تم إيقاف الصنف في الفرع', 'Product disabled in branch'),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التحديث', 'Update failed'), 'bad');
    } finally {
      setBusySwitchKey(null);
    }
  }

  async function handleToggleVariant(variantId: number, next: boolean) {
    if (!branchId) return;
    const key = `var-${variantId}`;
    setBusySwitchKey(key);
    try {
      await apiClient.toggleManagerVariantAvailability(variantId, next, branchId);
      pushToast(
        next ? t('تم تفعيل الحجم في الفرع', 'Variant enabled in branch') : t('تم إيقاف الحجم في الفرع', 'Variant disabled in branch'),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التحديث', 'Update failed'), 'bad');
    } finally {
      setBusySwitchKey(null);
    }
  }

  async function handleCreateStaffSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!branchId) return;
    setStaffSubmitting(true);
    try {
      await apiClient.createManagerStaff({
        branch_id: branchId,
        username: newUsername.trim(),
        password: newPassword,
        name: newName.trim(),
        email: newEmail.trim() || undefined,
        phone: newPhone.trim() || undefined,
        role: newRole,
      });
      pushToast(t('تمت إضافة الموظف بنجاح', 'Staff member created'), 'good');
      setAddStaffOpen(false);
      setNewUsername('');
      setNewPassword('');
      setNewName('');
      setNewEmail('');
      setNewPhone('');
      setNewRole('cashier');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إضافة الموظف', 'Create failed'), 'bad');
    } finally {
      setStaffSubmitting(false);
    }
  }

  function openEditStaffDialog(member: StaffMember) {
    const editable: StaffEditableRole =
      member.role === 'cashier' || member.role === 'waiter' || member.role === 'employee'
        ? member.role
        : 'cashier';
    setEditTarget(member);
    setEditName(member.name);
    setEditEmail(member.email);
    setEditPhone(member.phone ?? '');
    setEditRole(editable);
  }

  async function handleEditStaffSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!branchId || !editTarget) return;
    setStaffSubmitting(true);
    try {
      await apiClient.updateManagerStaff(editTarget.id, {
        branch_id: branchId,
        name: editName.trim(),
        email: editEmail.trim() || undefined,
        phone: editPhone.trim() || undefined,
        role: editRole,
      });
      pushToast(t('تم تحديث بيانات الموظف', 'Staff details updated'), 'good');
      setEditTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التحديث', 'Update failed'), 'bad');
    } finally {
      setStaffSubmitting(false);
    }
  }

  async function handleResetPasswordSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!branchId || !resetTarget) return;
    setStaffSubmitting(true);
    try {
      await apiClient.resetManagerStaffPassword(resetTarget.id, resetPassword, branchId);
      pushToast(
        t('تم تغيير كلمة المرور وإنهاء جلسات الموظف النشطة', 'Password reset & active sessions revoked'),
        'good',
      );
      setResetTarget(null);
      setResetPassword('');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إعادة التعيين', 'Reset failed'), 'bad');
    } finally {
      setStaffSubmitting(false);
    }
  }

  async function handleConfirmDeleteStaff() {
    if (!branchId || !deleteTarget) return;
    setStaffSubmitting(true);
    try {
      await apiClient.deleteManagerStaff(deleteTarget.id, branchId);
      pushToast(t('تم حذف الموظف وإلغاء جلساته', 'Staff archived & sessions revoked'), 'good');
      setDeleteTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحذف', 'Delete failed'), 'bad');
    } finally {
      setStaffSubmitting(false);
    }
  }

  const inventoryColumns: TableColumn<InventoryItem>[] = [
    {
      key: 'product',
      header: t('الصنف', 'Item'),
      render: (row) => (
        <div>
          <strong>{row.product_name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {row.size}
          </div>
        </div>
      ),
    },
    {
      key: 'category',
      header: t('الفئة', 'Category'),
      render: (row) => row.category_name ?? '—',
    },
    {
      key: 'quantity',
      header: t('الرصيد الحالي', 'On Hand'),
      numeric: true,
      render: (row) => <span className="ids-num">{row.quantity}</span>,
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge tone={stockTone(row.quantity)}>
          {row.quantity <= 0
            ? t('نفذ المخزون', 'Out of stock')
            : row.quantity <= 10
              ? t('مخزون منخفض', 'Low stock')
              : t('متوفر', 'In stock')}
        </Badge>
      ),
    },
    {
      key: 'action',
      header: t('إجراء', 'Adjust'),
      render: (row) => (
        <div className="mgr-row-actions">
          <Button size="compact" variant="secondary" icon="plus" onClick={() => openAdjustDialog(row, 'add')}>
            {t('تعديل', 'Adjust')}
          </Button>
        </div>
      ),
    },
  ];

  const historyColumns: TableColumn<InventoryHistoryEntry>[] = [
    {
      key: 'time',
      header: t('الوقت', 'Time'),
      numeric: true,
      render: (row) => formatShortTime(row.created_at),
    },
    {
      key: 'item',
      header: t('الصنف', 'Item'),
      render: (row) => `${row.product_name} (${row.size})`,
    },
    {
      key: 'type',
      header: t('النوع', 'Type'),
      render: (row) => (
        <Badge tone={row.type === 'add' ? 'good' : row.type === 'order' ? 'info' : 'warn'}>
          {row.type === 'add'
            ? t('إضافة', 'Add')
            : row.type === 'order'
              ? t('طلب كاشير', 'Order')
              : t('خصم', 'Remove')}
        </Badge>
      ),
    },
    {
      key: 'delta',
      header: t('التغير', 'Delta'),
      numeric: true,
      render: (row) => (
        <span className="ids-num">
          {row.change_amount > 0 ? `+${row.change_amount}` : row.change_amount}
        </span>
      ),
    },
    {
      key: 'range',
      header: t('قبل -> بعد', 'Before -> After'),
      numeric: true,
      render: (row) => <span className="ids-num">{`${row.old_quantity} -> ${row.new_quantity}`}</span>,
    },
    {
      key: 'by',
      header: t('المسؤول', 'By'),
      render: (row) => row.user_name,
    },
    {
      key: 'notes',
      header: t('ملاحظات', 'Notes'),
      render: (row) => row.notes ?? '—',
    },
  ];

  const recentOrdersColumns: TableColumn<ManagerRecentOrder>[] = [
    {
      key: 'num',
      header: '#',
      numeric: true,
      render: (row) => `#${row.daily_order_number ?? row.id}`,
    },
    {
      key: 'type',
      header: t('النوع / الطاولة', 'Type / Table'),
      render: (row) =>
        row.table_number
          ? t(`طاولة ${row.table_number}`, `Table ${row.table_number}`)
          : row.order_type === 'delivery'
            ? t('توصيل', 'Delivery')
            : t('تيك أواي', 'Takeaway'),
    },
    {
      key: 'waiter',
      header: t('بواسطة', 'Operator'),
      render: (row) => row.waiter_name ?? '—',
    },
    {
      key: 'amount',
      header: t('الإجمالي', 'Amount'),
      numeric: true,
      render: (row) => formatMoney(row.amount, overview?.currency_symbol ?? 'ج.م'),
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge
          tone={
            row.status === 'completed'
              ? 'good'
              : row.status === 'cancelled'
                ? 'bad'
                : row.status === 'ready'
                  ? 'accent'
                  : 'info'
          }
        >
          {row.status}
        </Badge>
      ),
    },
    {
      key: 'time',
      header: t('الوقت', 'Time'),
      numeric: true,
      render: (row) => formatShortTime(row.created_at),
    },
  ];

  const staffColumns: TableColumn<StaffMember>[] = [
    {
      key: 'name',
      header: t('الموظف', 'Staff'),
      render: (row) => (
        <div>
          <strong>{row.name}</strong>
          <div className="ids-mono ids-muted" style={{ fontSize: 12 }}>
            @{row.username}
          </div>
        </div>
      ),
    },
    {
      key: 'role',
      header: t('الدور', 'Role'),
      render: (row) => <Badge tone="accent">{roleLabel(row.role)}</Badge>,
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge tone={row.active_sessions > 0 ? 'good' : 'neutral'}>
          {row.active_sessions > 0
            ? t(`نشط (${row.active_sessions})`, `On duty (${row.active_sessions})`)
            : t('غير متصل', 'Offline')}
        </Badge>
      ),
    },
    {
      key: 'contact',
      header: t('التواصل', 'Contact'),
      render: (row) => (
        <div style={{ fontSize: 12 }}>
          <div>{row.phone || '—'}</div>
          <div className="ids-muted">{row.email || '—'}</div>
        </div>
      ),
    },
    {
      key: 'actions',
      header: t('الإجراءات', 'Actions'),
      render: (row) => {
        const manageable =
          row.role === 'cashier' || row.role === 'waiter' || row.role === 'employee';
        if (!manageable) {
          return <span className="ids-muted">{t('حساب إداري', 'Manager')}</span>;
        }
        return (
          <div className="mgr-row-actions">
            <Button size="compact" variant="secondary" onClick={() => openEditStaffDialog(row)}>
              {t('تعديل', 'Edit')}
            </Button>
            <Button
              size="compact"
              variant="secondary"
              icon="key"
              onClick={() => {
                setResetTarget(row);
                setResetPassword('');
              }}
            >
              {t('كلمة المرور', 'Password')}
            </Button>
            {row.id !== currentUserId && (
              <Button size="compact" variant="danger" icon="trash" onClick={() => setDeleteTarget(row)}>
                {t('حذف', 'Delete')}
              </Button>
            )}
          </div>
        );
      },
    },
  ];

  const roleOptions = [
    { value: 'cashier', label: roleLabel('cashier') },
    { value: 'waiter', label: roleLabel('waiter') },
    { value: 'employee', label: roleLabel('employee') },
  ];

  function openCreateProductModal() {
    setEditingProduct(null);
    setProdName('');
    setProdDesc('');
    setProdCategoryId(managerCatalog?.categories[0] ? String(managerCatalog.categories[0].id) : '');
    setProdPrice('0');
    setProdCostPrice('');
    setProdUseVariants(false);
    setProdAvail(true);
    setProdRequiresBarista(true);
    setProdVariants([{ size: 'وسط', price: '0', cost_price: '' }]);
    setProdDialogOpen(true);
  }

  function openEditProductModal(productId: number) {
    const found = managerCatalog?.products.find((p) => p.id === productId);
    if (!found) {
      pushToast(t('تعذر العثور على بيانات التسعير', 'Product details unavailable'), 'warn');
      return;
    }
    setEditingProduct(found);
    setProdName(found.name);
    setProdDesc(found.description ?? '');
    setProdCategoryId(found.category_id ? String(found.category_id) : '');
    setProdPrice(found.price);
    setProdCostPrice(found.cost_price ?? '');
    setProdUseVariants(found.use_variants);
    setProdAvail(found.availability);
    setProdRequiresBarista(found.requires_barista ?? true);
    setProdVariants(
      found.variants.length > 0
        ? found.variants.map((v) => ({
            size: v.size,
            price: v.price,
            cost_price: v.cost_price ?? '',
          }))
        : [{ size: 'وسط', price: found.price, cost_price: found.cost_price ?? '' }],
    );
    setProdDialogOpen(true);
  }

  async function handleSaveBranchProduct(e: React.FormEvent) {
    e.preventDefault();
    if (!branchId) return;
    setProdSubmitting(true);
    try {
      const payload = {
        branch_id: branchId,
        name: prodName.trim(),
        description: prodDesc.trim() || undefined,
        category_id: prodCategoryId ? Number(prodCategoryId) : null,
        price: prodPrice.trim() || '0',
        cost_price: prodCostPrice.trim() || null,
        use_variants: prodUseVariants,
        availability: prodAvail,
        requires_barista: prodRequiresBarista,
        variants: prodUseVariants
          ? prodVariants.map((v) => ({
              size: v.size.trim(),
              price: v.price.trim() || '0',
              cost_price: v.cost_price.trim() || null,
            }))
          : [],
      };
      if (editingProduct) {
        await apiClient.updateManagerProduct(editingProduct.id, payload);
        pushToast(t('تم تحديث الصنف والأسعار بنجاح', 'Product & pricing updated'), 'good');
      } else {
        await apiClient.createManagerProduct(payload);
        pushToast(t('تم إنشاء الصنف في الفرع بنجاح', 'Branch product created'), 'good');
      }
      setProdDialogOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الصنف', 'Save product failed'), 'bad');
    } finally {
      setProdSubmitting(false);
    }
  }

  function openTableModal(tb: FloorTableSummary | null) {
    setEditingTable(tb);
    setTblNumber(tb ? String(tb.number) : '');
    setTblCapacity(tb ? String(tb.capacity) : '4');
    setTblLocation(tb?.location ?? 'الصالة الرئيسية');
    setTblStatus(tb?.status ?? 'available');
    setTableDialogOpen(true);
  }

  async function handleSaveTable(e: React.FormEvent) {
    e.preventDefault();
    if (!branchId) return;
    setTableSubmitting(true);
    try {
      const payload = {
        branch_id: branchId,
        number: Number(tblNumber) || 1,
        capacity: Number(tblCapacity) || 2,
        location: tblLocation.trim() || undefined,
        status: tblStatus,
      };
      if (editingTable) {
        await apiClient.updateManagerTable(editingTable.id, payload);
        pushToast(t('تم تحديث بيانات الطاولة', 'Table updated'), 'good');
      } else {
        await apiClient.createManagerTable(payload);
        pushToast(t('تم إضافة الطاولة للفرع', 'Table added'), 'good');
      }
      setTableDialogOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الطاولة', 'Save table failed'), 'bad');
    } finally {
      setTableSubmitting(false);
    }
  }

  async function handleDeleteTable() {
    if (!branchId || !deleteTableTarget) return;
    setTableSubmitting(true);
    try {
      await apiClient.deleteManagerTable(deleteTableTarget.id, branchId);
      pushToast(t('تم حذف الطاولة', 'Table deleted'), 'good');
      setDeleteTableTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حذف الطاولة', 'Delete table failed'), 'bad');
    } finally {
      setTableSubmitting(false);
    }
  }

  const tableColumns: TableColumn<FloorTableSummary>[] = [
    { key: 'num', header: t('رقم الطاولة', 'Table #'), numeric: true, render: (r) => `#${r.number}` },
    { key: 'cap', header: t('السعة', 'Capacity'), numeric: true, render: (r) => r.capacity },
    { key: 'loc', header: t('الموقع', 'Area'), render: (r) => r.location ?? '—' },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (r) => (
        <Badge tone={r.status === 'available' ? 'good' : r.status === 'occupied' ? 'warn' : 'info'}>
          {r.status}
        </Badge>
      ),
    },
    {
      key: 'act',
      header: t('الإجراءات', 'Actions'),
      render: (r) => (
        <div className="mgr-row-actions">
          <Button size="compact" variant="secondary" onClick={() => openTableModal(r)}>
            {t('تعديل', 'Edit')}
          </Button>
          <Button size="compact" variant="danger" icon="trash" onClick={() => setDeleteTableTarget(r)}>
            {t('حذف', 'Delete')}
          </Button>
        </div>
      ),
    },
  ];

  const reportPaymentCols: TableColumn<PaymentBreakdownRow>[] = [
    { key: 'method', header: t('طريقة الدفع', 'Method'), render: (r) => r.payment_method },
    { key: 'cnt', header: t('عدد الفواتير', 'Count'), numeric: true, render: (r) => r.invoices_count },
    {
      key: 'amt',
      header: t('الإجمالي', 'Total'),
      numeric: true,
      render: (r) => formatMoney(r.total_amount, report?.currency_symbol ?? 'ج.م'),
    },
  ];

  const reportTopProdCols: TableColumn<TopProductReportRow>[] = [
    { key: 'prod', header: t('الصنف', 'Product'), render: (r) => r.product_name },
    { key: 'units', header: t('الكمية المباعة', 'Units Sold'), numeric: true, render: (r) => r.units_sold },
    {
      key: 'rev',
      header: t('الإيراد', 'Revenue'),
      numeric: true,
      render: (r) => formatMoney(r.revenue, report?.currency_symbol ?? 'ج.م'),
    },
  ];

  const reportDailyCols: TableColumn<FinancialDailyRow>[] = [
    { key: 'dt', header: t('التاريخ', 'Date'), numeric: true, render: (r) => r.date },
    { key: 'cnt', header: t('الفواتير', 'Invoices'), numeric: true, render: (r) => r.invoices_count },
    {
      key: 'net',
      header: t('صافي المبيعات', 'Net Sales'),
      numeric: true,
      render: (r) => formatMoney(r.net_sales, report?.currency_symbol ?? 'ج.م'),
    },
    {
      key: 'disc',
      header: t('الخصومات', 'Discounts'),
      numeric: true,
      render: (r) => formatMoney(r.discounts, report?.currency_symbol ?? 'ج.م'),
    },
  ];

  if (!branchId) {
    return (
      <Alert tone="warn">
        {t(
          'يرجى تحديد فرع نشط من أعلى الشاشة لعرض لوحة عمليات الفرع.',
          'Please select an active branch to load branch operations.',
        )}
      </Alert>
    );
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div className="mgr-head-bar">
        <div>
          <div className="ids-eyebrow">INDUSTRIAL PRO · {t('عمليات الفرع', 'BRANCH OPERATIONS')}</div>
          <h1 style={{ margin: '4px 0', fontSize: 26 }}>
            {tab === 'inventory'
              ? t('المخزون وسجل الحركات', 'Inventory & Stock History')
              : tab === 'availability'
                ? t('القائمة والتسعير والتوفر', 'Branch Catalog, Pricing & Availability')
                : tab === 'staff'
                  ? t('إدارة طاقم الفرع', 'Branch Staff Management')
                  : tab === 'tables'
                    ? t('إدارة طاولات الفرع', 'Branch Tables CRUD')
                    : tab === 'reports'
                      ? t('التقارير المالية للفرع', 'Branch Financial Reports')
                      : t('لوحة مدير الفرع', 'Branch Operations Overview')}
          </h1>
          <p className="ids-muted" style={{ margin: 0 }}>
            {overview?.branch_name
              ? t(`الفرع النشط: ${overview.branch_name}`, `Active Branch: ${overview.branch_name}`)
              : t(`نطاق الفرع #${branchId}`, `Branch #${branchId}`)}
          </p>
        </div>

        <div className="mgr-head-actions">
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'neutral'}>
            {wsState === 'live'
              ? t('بث مباشر متصل', 'LIVE SYNC ON')
              : wsState === 'reconnecting'
                ? t('إعادة اتصال...', 'SYNCING')
                : t('غير متصل', 'OFFLINE')}
          </Badge>
          {tab === 'staff' && (
            <Button variant="primary" icon="plus" onClick={() => setAddStaffOpen(true)}>
              {t('إضافة موظف', 'Add Staff')}
            </Button>
          )}
          {tab === 'availability' && (
            <Button variant="primary" icon="plus" onClick={openCreateProductModal}>
              {t('إضافة صنف وتحديد سعره', 'New Branch Product')}
            </Button>
          )}
          {tab === 'tables' && (
            <Button variant="primary" icon="plus" onClick={() => openTableModal(null)}>
              {t('إضافة طاولة', 'Add Table')}
            </Button>
          )}
          {tab === 'reports' && (
            <Button
              variant="secondary"
              icon="download"
              onClick={() =>
                void apiClient.downloadManagerReportCsv({
                  startDate: reportStartDate,
                  endDate: reportEndDate,
                  branchId,
                })
              }
            >
              {t('تصدير CSV', 'Export CSV')}
            </Button>
          )}
          <Button variant="secondary" icon="refresh" loading={loading} onClick={() => void loadData()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      {error && <Alert tone="bad">{error}</Alert>}

      {tab === 'overview' && (
        <>
          <div className="ids-stat-grid">
            <StatCard
              label={t('مبيعات اليوم', 'Branch Sales Today')}
              value={formatMoney(overview?.sales_today ?? '0', overview?.currency_symbol ?? 'ج.م')}
              hint={t(`${overview?.orders_today ?? 0} فاتورة مكتملة اليوم`, `${overview?.orders_today ?? 0} completed today`)}
              icon="orders"
              tone="good"
            />
            <StatCard
              label={t('الطلبات المفتوحة', 'Open Tickets')}
              value={<span className="ids-num">{overview?.open_tickets ?? 0}</span>}
              hint={t(`${overview?.awaiting_kitchen ?? 0} قيد التحضير لدى الباريستا`, `${overview?.awaiting_kitchen ?? 0} at barista`)}
              icon="pos"
              tone="info"
            />
            <StatCard
              label={t('الطاولات المشغولة', 'Occupied Tables')}
              value={
                <span className="ids-num">
                  {overview?.tables_occupied ?? 0} / {overview?.tables_total ?? 0}
                </span>
              }
              hint={t(
                `${overview?.pending_table_requests ?? 0} طلب إضافة طاولة معلق`,
                `${overview?.pending_table_requests ?? 0} pending table requests`,
              )}
              icon="dine"
              tone="accent"
            />
            <StatCard
              label={t('تنبيهات المخزون', 'Stock Alerts')}
              value={
                <span className="ids-num">
                  {(overview?.low_stock_count ?? 0) + (overview?.out_of_stock_count ?? 0)}
                </span>
              }
              hint={t(
                `${overview?.out_of_stock_count ?? 0} نافذ · ${overview?.unavailable_items_count ?? 0} موقوف`,
                `${overview?.out_of_stock_count ?? 0} out · ${overview?.unavailable_items_count ?? 0} disabled`,
              )}
              icon="layers"
              tone={
                (overview?.out_of_stock_count ?? 0) > 0
                  ? 'bad'
                  : (overview?.low_stock_count ?? 0) > 0
                    ? 'warn'
                    : 'good'
              }
            />
          </div>

          <div className="mgr-split">
            <Surface
              title={t('مراقبة المخزون السريع', 'Inventory Watch')}
              subtitle={t('أقل الأصناف رصيداً في الفرع', 'Lowest on-hand variants first')}
              action={
                onNavigateTab && (
                  <Button size="compact" variant="secondary" onClick={() => onNavigateTab('inventory')}>
                    {t('كل المخزون والسجل', 'Full Inventory')}
                  </Button>
                )
              }
              noPadding
            >
              <DataTable
                columns={inventoryColumns}
                rows={inventory.slice(0, 6)}
                rowKey={(row) => String(row.variant_id)}
                loading={loading}
                emptyTitle={t('لا توجد أصناف مخزون بعد', 'No inventory items yet')}
              />
            </Surface>

            <Surface
              title={t('توفر المنتجات السريع', 'Product Availability')}
              subtitle={t('تشغيل أو إيقاف الأصناف على مستوى الفرع', 'Branch-level visibility controls')}
              action={
                onNavigateTab && (
                  <Button size="compact" variant="secondary" onClick={() => onNavigateTab('availability')}>
                    {t('كل الأصناف والفئات', 'All Controls')}
                  </Button>
                )
              }
            >
              {(availability?.products ?? []).length === 0 ? (
                <Alert tone="info">{t('لا توجد أصناف مرتبطة بهذا الفرع.', 'No products assigned to branch.')}</Alert>
              ) : (
                <div>
                  {(availability?.products ?? []).slice(0, 6).map((prod) => (
                    <div key={prod.id} className="mgr-list-row">
                      <div>
                        <strong>{prod.name}</strong>
                        <div className="ids-muted" style={{ fontSize: 12 }}>
                          {prod.category_name ?? '—'} · {prod.variants.length}{' '}
                          {t('أحجام', 'variants')}
                        </div>
                      </div>
                      <Switch
                        checked={prod.is_available}
                        disabled={busySwitchKey === `prod-${prod.id}`}
                        label={prod.is_available ? t('متاح', 'On') : t('متوقف', 'Off')}
                        onChange={(next) => void handleToggleProduct(prod.id, next)}
                      />
                    </div>
                  ))}
                </div>
              )}
            </Surface>
          </div>

          <div className="mgr-split">
            <Surface
              title={t('طاقم الفرع', 'Team On Duty')}
              subtitle={t(`${overview?.staff_count ?? staff.length} موظف مسجل بالفرع`, `${overview?.staff_count ?? staff.length} assigned staff`)}
              action={
                onNavigateTab && (
                  <Button size="compact" variant="secondary" onClick={() => onNavigateTab('staff')}>
                    {t('إدارة الموظفين', 'Manage Team')}
                  </Button>
                )
              }
              noPadding
            >
              <DataTable
                columns={staffColumns.slice(0, 4)}
                rows={staff}
                rowKey={(row) => String(row.id)}
                loading={loading}
                emptyTitle={t('لا يوجد موظفون بالفرع', 'No branch staff')}
              />
            </Surface>

            <Surface
              title={t('أحدث الطلبات', 'Recent Orders')}
              subtitle={t('آخر 8 طلبات في الفرع', 'Latest 8 branch orders')}
              noPadding
            >
              <DataTable
                columns={recentOrdersColumns}
                rows={overview?.recent_orders ?? []}
                rowKey={(row) => String(row.id)}
                loading={loading}
                emptyTitle={t('لا توجد طلبات مسجلة بعد', 'No orders recorded yet')}
              />
            </Surface>
          </div>
        </>
      )}

      {tab === 'inventory' && (
        <>
          <Surface
            title={t('جرد وتعديل المخزون', 'Branch Stock Controls')}
            subtitle={t('كل تعديل يُحفظ مباشرة في سجل الحركات inventory_history', 'Every adjustment writes to inventory_history')}
            noPadding
          >
            <div style={{ padding: '14px 16px', borderBottom: '1px solid var(--ids-border)' }}>
              <div className="mgr-filter-row" style={{ marginBottom: 0 }}>
                <div style={{ minWidth: 260, flex: '1 1 260px', maxWidth: 420 }}>
                  <Input
                    label={t('بحث في المخزون', 'Search Inventory')}
                    placeholder={t('اسم الصنف أو الحجم أو الفئة...', 'Product, size, category...')}
                    leadingIcon="search"
                    value={invSearch}
                    onChange={(e) => setInvSearch(e.target.value)}
                  />
                </div>
                <div className="mgr-filter-chips">
                  <Button
                    size="compact"
                    variant={invFilter === 'all' ? 'primary' : 'secondary'}
                    onClick={() => setInvFilter('all')}
                  >
                    {t(`الكل (${inventory.length})`, `All (${inventory.length})`)}
                  </Button>
                  <Button
                    size="compact"
                    variant={invFilter === 'low' ? 'primary' : 'secondary'}
                    onClick={() => setInvFilter('low')}
                  >
                    {t('مخزون منخفض ≤ 10', 'Low Stock ≤ 10')}
                  </Button>
                  <Button
                    size="compact"
                    variant={invFilter === 'out' ? 'primary' : 'secondary'}
                    onClick={() => setInvFilter('out')}
                  >
                    {t('نفذ المخزون', 'Out of Stock')}
                  </Button>
                </div>
              </div>
            </div>

            <DataTable
              columns={inventoryColumns}
              rows={filteredInventory}
              rowKey={(row) => String(row.variant_id)}
              loading={loading}
              emptyTitle={t('لا توجد نتائج مطابقة', 'No matching inventory rows')}
              emptyActionLabel={t('عرض الكل', 'Reset filters')}
              onEmptyReset={() => {
                setInvSearch('');
                setInvFilter('all');
              }}
            />
          </Surface>

          <Surface
            title={t('سجل حركات المخزون', 'Inventory Audit History')}
            subtitle={t('آخر 50 حركة إضافة وخصم وطلبات كاشير', 'Latest 50 add, remove & POS order entries')}
            noPadding
          >
            <DataTable
              columns={historyColumns}
              rows={history}
              rowKey={(row) => String(row.id)}
              loading={loading}
              emptyTitle={t('لا توجد حركات مسجلة بعد', 'No inventory history yet')}
            />
          </Surface>
        </>
      )}

      {tab === 'availability' && (
        <>
          <Surface
            title={t('توفر الفئات في الفرع', 'Branch Categories Availability')}
            subtitle={t('إيقاف الفئة يخفي جميع منتجاتها من نقطة بيع الكاشير بالفرع فوراً', 'Disabling a category hides all its products from this branch POS')}
          >
            <div className="mgr-cat-grid">
              {(availability?.categories ?? []).map((cat) => (
                <div key={cat.id} className="mgr-cat-card">
                  <div>
                    <strong>{isAr ? cat.name_ar || cat.name : cat.name_en || cat.name}</strong>
                    <div className="ids-muted" style={{ fontSize: 12 }}>
                      {cat.product_count} {t('أصناف', 'products')}
                    </div>
                  </div>
                  <Switch
                    checked={cat.is_available}
                    disabled={busySwitchKey === `cat-${cat.id}`}
                    label={cat.is_available ? t('متاح', 'On') : t('متوقف', 'Off')}
                    onChange={(next) => void handleToggleCategory(cat.id, next)}
                  />
                </div>
              ))}
            </div>
          </Surface>

          <Surface
            title={t('توفر المنتجات والأحجام', 'Products & Variants Branch Switches')}
            subtitle={t('تحكم مستقل بكل صنف وبكل حجم دون التأثير على الفروع الأخرى', 'Per-product and per-variant branch visibility')}
          >
            <div className="mgr-filter-row">
              <div style={{ minWidth: 260, flex: '1 1 280px', maxWidth: 440 }}>
                <Input
                  label={t('بحث عن صنف أو حجم', 'Filter Products / Sizes')}
                  placeholder={t('اكتب اسم الصنف...', 'Type product or size...')}
                  leadingIcon="search"
                  value={availSearch}
                  onChange={(e) => setAvailSearch(e.target.value)}
                />
              </div>
              <Badge tone="info" mono>
                {filteredProducts.length} / {availability?.products.length ?? 0}
              </Badge>
            </div>

            <div className="mgr-prod-grid">
              {filteredProducts.map((prod) => (
                <div
                  key={prod.id}
                  className={`mgr-prod-card ${!prod.is_available ? 'is-disabled' : ''}`}
                >
                  <div className="mgr-prod-head">
                    <div>
                      <strong>{prod.name}</strong>
                      <div className="ids-muted" style={{ fontSize: 12 }}>
                        {prod.category_name ?? '—'}
                      </div>
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <Button
                        size="compact"
                        variant="secondary"
                        onClick={() => openEditProductModal(prod.id)}
                      >
                        {t('تعديل السعر', 'Edit Pricing')}
                      </Button>
                      <Switch
                        checked={prod.is_available}
                        disabled={busySwitchKey === `prod-${prod.id}`}
                        label={prod.is_available ? t('متاح', 'On') : t('متوقف', 'Off')}
                        onChange={(next) => void handleToggleProduct(prod.id, next)}
                      />
                    </div>
                  </div>

                  <div className="mgr-variants-list">
                    {prod.variants.map((v) => (
                      <div key={v.id} className="mgr-variant-row">
                        <div>
                          <div style={{ fontWeight: 600 }}>{v.size}</div>
                          <div className="ids-muted ids-num" style={{ fontSize: 12 }}>
                            {v.price} · {t('الرصيد:', 'Stock:')} {v.stock_qty ?? 0}
                          </div>
                        </div>
                        <Switch
                          checked={v.is_available}
                          disabled={busySwitchKey === `var-${v.id}`}
                          label={v.is_available ? t('متاح', 'On') : t('موقوف', 'Off')}
                          onChange={(next) => void handleToggleVariant(v.id, next)}
                        />
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </Surface>
        </>
      )}

      {tab === 'staff' && (
        <Surface
          title={t('فريق عمل الفرع', 'Branch Team Directory')}
          subtitle={t('إضافة وتعديل الكاشير والنادل والباريستا وإعادة تعيين كلمات المرور مع سحب الجلسات فوراً', 'Create & manage cashiers, waiters and barista accounts with instant session revocation')}
          noPadding
        >
          <DataTable
            columns={staffColumns}
            rows={staff}
            rowKey={(row) => String(row.id)}
            loading={loading}
            emptyTitle={t('لا يوجد موظفون في هذا الفرع', 'No staff found in this branch')}
          />
        </Surface>
      )}

      {tab === 'tables' && (
        <Surface
          title={t('طاولات الفرع', 'Branch Tables Directory')}
          subtitle={t('إضافة وتعديل وحذف طاولات الصالة وسعة المقاعد', 'Create, update and remove floor tables and seating capacity')}
          noPadding
        >
          <DataTable
            columns={tableColumns}
            rows={tables}
            rowKey={(row) => String(row.id)}
            loading={loading}
            emptyTitle={t('لا توجد طاولات مسجلة في هذا الفرع', 'No tables configured for this branch')}
          />
        </Surface>
      )}

      {tab === 'reports' && (
        <div style={{ display: 'grid', gap: 16 }}>
          <Surface title={t('تحديد الفترة المالية', 'Report Period')}>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, alignItems: 'flex-end' }}>
              <Input
                label={t('من تاريخ', 'From')}
                type="date"
                value={reportStartDate}
                onChange={(e) => setReportStartDate(e.target.value)}
                dir="ltr"
              />
              <Input
                label={t('إلى تاريخ', 'To')}
                type="date"
                value={reportEndDate}
                onChange={(e) => setReportEndDate(e.target.value)}
                dir="ltr"
              />
              <Button variant="primary" loading={loading} onClick={() => void loadData()}>
                {t('عرض التقرير', 'Load Report')}
              </Button>
            </div>
          </Surface>

          <div className="ids-stat-grid">
            <StatCard
              label={t('صافي المبيعات', 'Net Sales')}
              value={formatMoney(report?.net_sales ?? '0', report?.currency_symbol ?? 'ج.م')}
              icon="cash"
              tone="good"
            />
            <StatCard
              label={t('الربح التقديري', 'Estimated Profit')}
              value={formatMoney(report?.estimated_profit ?? '0', report?.currency_symbol ?? 'ج.م')}
              hint={`${report?.profit_margin_pct ?? '0'}%`}
              icon="pos"
              tone="accent"
            />
            <StatCard
              label={t('عدد الفواتير', 'Invoices')}
              value={<span className="ids-num">{report?.invoices_count ?? 0}</span>}
              icon="orders"
              tone="info"
            />
            <StatCard
              label={t('متوسط الفاتورة', 'Average Invoice')}
              value={formatMoney(report?.average_invoice ?? '0', report?.currency_symbol ?? 'ج.م')}
              icon="shift"
              tone="warn"
            />
          </div>

          <Surface title={t('توزيع طرق الدفع', 'Payment Methods Breakdown')} noPadding>
            <DataTable
              columns={reportPaymentCols}
              rows={report?.payment_breakdown ?? []}
              rowKey={(r) => r.payment_method}
              loading={loading}
              emptyTitle={t('لا توجد مدفوعات في الفترة', 'No payments in period')}
            />
          </Surface>

          <Surface title={t('الأصناف الأكثر مبيعاً', 'Top Selling Products')} noPadding>
            <DataTable
              columns={reportTopProdCols}
              rows={report?.top_products ?? []}
              rowKey={(r) => r.product_name}
              loading={loading}
              emptyTitle={t('لا توجد مبيعات مسجلة', 'No product sales recorded')}
            />
          </Surface>

          <Surface title={t('التفصيل اليومي', 'Daily Breakdown')} noPadding>
            <DataTable
              columns={reportDailyCols}
              rows={report?.daily_series ?? []}
              rowKey={(r) => r.date}
              loading={loading}
              emptyTitle={t('لا توجد بيانات يومية', 'No daily rows')}
            />
          </Surface>
        </div>
      )}

      {/* Adjust Inventory Dialog */}
      <Dialog
        open={Boolean(adjustTarget)}
        onClose={() => setAdjustTarget(null)}
        title={
          adjustTarget
            ? `${t('تعديل مخزون:', 'Adjust Stock:')} ${adjustTarget.product_name} (${adjustTarget.size})`
            : ''
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setAdjustTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="adjust-inv-form" variant="primary" loading={adjustSubmitting}>
              {t('حفظ التعديل', 'Save Adjustment')}
            </Button>
          </>
        }
      >
        <form id="adjust-inv-form" className="mgr-form-grid" onSubmit={(e) => void handleAdjustSubmit(e)}>
          {adjustTarget && (
            <Alert tone="info">
              {t(`الرصيد الحالي: ${adjustTarget.quantity}`, `Current on hand: ${adjustTarget.quantity}`)}
            </Alert>
          )}
          <div>
            <div className="ids-label" style={{ marginBottom: 6 }}>
              {t('نوع العملية', 'Adjustment Mode')}
            </div>
            <div className="mgr-mode-tabs">
              <Button
                type="button"
                size="compact"
                variant={adjustMode === 'add' ? 'primary' : 'secondary'}
                onClick={() => {
                  setAdjustMode('add');
                  setAdjustAmount('10');
                }}
              >
                {t('+ إضافة كمية', '+ Add Stock')}
              </Button>
              <Button
                type="button"
                size="compact"
                variant={adjustMode === 'remove' ? 'primary' : 'secondary'}
                onClick={() => {
                  setAdjustMode('remove');
                  setAdjustAmount('1');
                }}
              >
                {t('- خصم كمية', '- Remove')}
              </Button>
              <Button
                type="button"
                size="compact"
                variant={adjustMode === 'set' ? 'primary' : 'secondary'}
                onClick={() => {
                  setAdjustMode('set');
                  setAdjustAmount(String(adjustTarget?.quantity ?? 0));
                }}
              >
                {t('= ضبط الرصيد', '= Set Exact')}
              </Button>
            </div>
          </div>

          <Input
            label={adjustMode === 'set' ? t('الرصيد الجديد', 'Exact Quantity') : t('الكمية', 'Amount')}
            type="number"
            min={adjustMode === 'set' ? 0 : 1}
            required
            mono
            value={adjustAmount}
            onChange={(e) => setAdjustAmount(e.target.value)}
          />

          <Input
            label={t('سبب / ملاحظات الحركة', 'Adjustment Notes')}
            placeholder={t('توريد جديد أو تسوية جرد...', 'Restock, waste, manual audit...')}
            value={adjustNotes}
            onChange={(e) => setAdjustNotes(e.target.value)}
          />
        </form>
      </Dialog>

      {/* Add Staff Dialog */}
      <Dialog
        open={addStaffOpen}
        onClose={() => setAddStaffOpen(false)}
        title={t('إضافة موظف جديد للفرع', 'Add New Branch Staff')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setAddStaffOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="add-staff-form" variant="primary" loading={staffSubmitting}>
              {t('إنشاء الحساب', 'Create Account')}
            </Button>
          </>
        }
      >
        <form id="add-staff-form" className="mgr-form-grid" onSubmit={(e) => void handleCreateStaffSubmit(e)}>
          <Input
            label={t('الاسم الكامل', 'Full Name')}
            required
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
          />
          <Input
            label={t('اسم المستخدم (للدخول)', 'Username')}
            required
            mono
            value={newUsername}
            onChange={(e) => setNewUsername(e.target.value)}
          />
          <Input
            label={t('كلمة المرور (8 أحرف فأكثر)', 'Password (min 8 chars)')}
            type="password"
            minLength={8}
            required
            value={newPassword}
            onChange={(e) => setNewPassword(e.target.value)}
          />
          <Select
            label={t('الدور الوظيفي', 'Role')}
            options={roleOptions}
            value={newRole}
            onChange={(e) => setNewRole(e.target.value as StaffEditableRole)}
          />
          <Input
            label={t('رقم الهاتف (اختياري)', 'Phone (optional)')}
            mono
            value={newPhone}
            onChange={(e) => setNewPhone(e.target.value)}
          />
          <Input
            label={t('البريد الإلكتروني (اختياري)', 'Email (optional)')}
            type="email"
            value={newEmail}
            onChange={(e) => setNewEmail(e.target.value)}
          />
        </form>
      </Dialog>

      {/* Edit Staff Dialog */}
      <Dialog
        open={Boolean(editTarget)}
        onClose={() => setEditTarget(null)}
        title={editTarget ? `${t('تعديل بيانات:', 'Edit Staff:')} @${editTarget.username}` : ''}
        footer={
          <>
            <Button variant="secondary" onClick={() => setEditTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="edit-staff-form" variant="primary" loading={staffSubmitting}>
              {t('حفظ التعديلات', 'Save Changes')}
            </Button>
          </>
        }
      >
        <form id="edit-staff-form" className="mgr-form-grid" onSubmit={(e) => void handleEditStaffSubmit(e)}>
          <Input
            label={t('الاسم الكامل', 'Full Name')}
            required
            value={editName}
            onChange={(e) => setEditName(e.target.value)}
          />
          <Select
            label={t('الدور الوظيفي', 'Role')}
            options={roleOptions}
            value={editRole}
            onChange={(e) => setEditRole(e.target.value as StaffEditableRole)}
          />
          <Input
            label={t('رقم الهاتف', 'Phone')}
            mono
            value={editPhone}
            onChange={(e) => setEditPhone(e.target.value)}
          />
          <Input
            label={t('البريد الإلكتروني', 'Email')}
            type="email"
            value={editEmail}
            onChange={(e) => setEditEmail(e.target.value)}
          />
        </form>
      </Dialog>

      {/* Reset Staff Password Dialog */}
      <Dialog
        open={Boolean(resetTarget)}
        onClose={() => setResetTarget(null)}
        title={resetTarget ? `${t('إعادة تعيين كلمة المرور:', 'Reset Password:')} ${resetTarget.name}` : ''}
        footer={
          <>
            <Button variant="secondary" onClick={() => setResetTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="reset-pass-form" variant="primary" loading={staffSubmitting}>
              {t('تعيين كلمة المرور', 'Reset Password')}
            </Button>
          </>
        }
      >
        <form id="reset-pass-form" className="mgr-form-grid" onSubmit={(e) => void handleResetPasswordSubmit(e)}>
          <Alert tone="warn">
            {t(
              'سيتم إنهاء جميع الجلسات النشطة لهذا الموظف فوراً بعد تغيير كلمة المرور.',
              'All active sessions for this staff member will be revoked immediately.',
            )}
          </Alert>
          <Input
            label={t('كلمة المرور الجديدة (8 أحرف فأكثر)', 'New Password (min 8 chars)')}
            type="password"
            minLength={8}
            required
            value={resetPassword}
            onChange={(e) => setResetPassword(e.target.value)}
          />
        </form>
      </Dialog>

      {/* Delete Staff Dialog */}
      <Dialog
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        title={t('تأكيد حذف الموظف', 'Confirm Staff Removal')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={staffSubmitting} onClick={() => void handleConfirmDeleteStaff()}>
              {t('تأكيد الحذف', 'Remove Staff')}
            </Button>
          </>
        }
      >
        {deleteTarget && (
          <Alert tone="bad">
            {t(
              `هل تريد حذف حساب "${deleteTarget.name}" (@${deleteTarget.username})؟ سيتم إيقاف دخوله وإنهاء جلساته فوراً.`,
              `Remove "${deleteTarget.name}" (@${deleteTarget.username})? Their login and active sessions will be revoked immediately.`,
            )}
          </Alert>
        )}
      </Dialog>

      {/* Branch Product & Pricing Dialog */}
      <Dialog
        open={prodDialogOpen}
        onClose={() => !prodSubmitting && setProdDialogOpen(false)}
        title={
          editingProduct
            ? t(`تعديل وتسعير الصنف: ${editingProduct.name}`, `Edit Pricing: ${editingProduct.name}`)
            : t('إنشاء صنف جديد بالفرع', 'Create Branch Product')
        }
        footer={
          <>
            <Button variant="secondary" disabled={prodSubmitting} onClick={() => setProdDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="mgr-product-form" variant="primary" loading={prodSubmitting}>
              {t('حفظ الصنف والأسعار', 'Save Product & Pricing')}
            </Button>
          </>
        }
      >
        <form id="mgr-product-form" className="mgr-form-grid" onSubmit={(e) => void handleSaveBranchProduct(e)}>
          <Input
            label={t('اسم الصنف', 'Product Name')}
            required
            value={prodName}
            onChange={(e) => setProdName(e.target.value)}
          />
          <Input
            label={t('الوصف', 'Description')}
            value={prodDesc}
            onChange={(e) => setProdDesc(e.target.value)}
          />
          <Select
            label={t('الفئة', 'Category')}
            value={prodCategoryId}
            onChange={(e) => setProdCategoryId(e.target.value)}
            options={[
              { value: '', label: t('بدون فئة', 'No category') },
              ...(managerCatalog?.categories.map((c) => ({
                value: String(c.id),
                label: isAr ? c.name_ar || c.name : c.name_en || c.name,
              })) ?? []),
            ]}
          />
          <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap' }}>
            <Switch
              checked={prodUseVariants}
              label={t('أحجام متعددة', 'Multiple Sizes')}
              onChange={(v) => setProdUseVariants(v)}
            />
            <Switch
              checked={prodAvail}
              label={t('متاح للطلب', 'Available')}
              onChange={(v) => setProdAvail(v)}
            />
            <Switch
              checked={prodRequiresBarista}
              label={t('يحتاج تحضير الباريستا', 'Requires Barista')}
              onChange={(v) => setProdRequiresBarista(v)}
            />
          </div>
          {!prodUseVariants ? (
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
              <Input
                label={t('سعر البيع', 'Selling Price')}
                type="number"
                step="0.5"
                min="0"
                required
                dir="ltr"
                mono
                value={prodPrice}
                onChange={(e) => setProdPrice(e.target.value)}
              />
              <Input
                label={t('سعر التكلفة (اختياري)', 'Cost Price (optional)')}
                type="number"
                step="0.5"
                min="0"
                dir="ltr"
                mono
                value={prodCostPrice}
                onChange={(e) => setProdCostPrice(e.target.value)}
              />
            </div>
          ) : (
            <div style={{ display: 'grid', gap: 8 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <strong style={{ fontSize: 12 }}>{t('الأحجام والأسعار', 'Variant Sizes & Pricing')}</strong>
                <Button
                  type="button"
                  size="compact"
                  variant="secondary"
                  onClick={() =>
                    setProdVariants((prev) => [...prev, { size: '', price: '0', cost_price: '' }])
                  }
                >
                  {t('+ حجم جديد', '+ Add Size')}
                </Button>
              </div>
              {prodVariants.map((v, idx) => (
                <div key={idx} style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr auto', gap: 6, alignItems: 'end' }}>
                  <Input
                    label={t('الحجم', 'Size')}
                    value={v.size}
                    required
                    onChange={(e) =>
                      setProdVariants((prev) =>
                        prev.map((row, i) => (i === idx ? { ...row, size: e.target.value } : row)),
                      )
                    }
                  />
                  <Input
                    label={t('السعر', 'Price')}
                    type="number"
                    step="0.5"
                    dir="ltr"
                    mono
                    required
                    value={v.price}
                    onChange={(e) =>
                      setProdVariants((prev) =>
                        prev.map((row, i) => (i === idx ? { ...row, price: e.target.value } : row)),
                      )
                    }
                  />
                  <Input
                    label={t('التكلفة', 'Cost')}
                    type="number"
                    step="0.5"
                    dir="ltr"
                    mono
                    value={v.cost_price}
                    onChange={(e) =>
                      setProdVariants((prev) =>
                        prev.map((row, i) => (i === idx ? { ...row, cost_price: e.target.value } : row)),
                      )
                    }
                  />
                  {prodVariants.length > 1 && (
                    <Button
                      type="button"
                      size="compact"
                      variant="danger"
                      icon="trash"
                      onClick={() => setProdVariants((prev) => prev.filter((_, i) => i !== idx))}
                    >
                      {''}
                    </Button>
                  )}
                </div>
              ))}
            </div>
          )}
        </form>
      </Dialog>

      {/* Branch Table Create / Edit Dialog */}
      <Dialog
        open={tableDialogOpen}
        onClose={() => !tableSubmitting && setTableDialogOpen(false)}
        title={editingTable ? t(`تعديل الطاولة #${editingTable.number}`, `Edit Table #${editingTable.number}`) : t('إضافة طاولة جديدة', 'Add Branch Table')}
        footer={
          <>
            <Button variant="secondary" disabled={tableSubmitting} onClick={() => setTableDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="mgr-table-form" variant="primary" loading={tableSubmitting}>
              {t('حفظ الطاولة', 'Save Table')}
            </Button>
          </>
        }
      >
        <form id="mgr-table-form" className="mgr-form-grid" onSubmit={(e) => void handleSaveTable(e)}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
            <Input
              label={t('رقم الطاولة', 'Table Number')}
              type="number"
              min="1"
              required
              dir="ltr"
              mono
              value={tblNumber}
              onChange={(e) => setTblNumber(e.target.value)}
            />
            <Input
              label={t('عدد المقاعد', 'Seating Capacity')}
              type="number"
              min="1"
              required
              dir="ltr"
              mono
              value={tblCapacity}
              onChange={(e) => setTblCapacity(e.target.value)}
            />
          </div>
          <Input
            label={t('الموقع / القسم', 'Area / Location')}
            value={tblLocation}
            onChange={(e) => setTblLocation(e.target.value)}
          />
          <Select
            label={t('الحالة', 'Status')}
            value={tblStatus}
            onChange={(e) => setTblStatus(e.target.value as TableStatus)}
            options={[
              { value: 'available', label: t('متاحة', 'Available') },
              { value: 'occupied', label: t('مشغولة', 'Occupied') },
              { value: 'reserved', label: t('محجوزة', 'Reserved') },
            ]}
          />
        </form>
      </Dialog>

      {/* Delete Table Confirm Dialog */}
      <Dialog
        open={Boolean(deleteTableTarget)}
        onClose={() => !tableSubmitting && setDeleteTableTarget(null)}
        title={t('تأكيد حذف الطاولة', 'Delete Table')}
        footer={
          <>
            <Button variant="secondary" disabled={tableSubmitting} onClick={() => setDeleteTableTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={tableSubmitting} onClick={() => void handleDeleteTable()}>
              {t('تأكيد الحذف', 'Delete Table')}
            </Button>
          </>
        }
      >
        {deleteTableTarget && (
          <Alert tone="bad">
            {t(`هل تريد حذف الطاولة رقم #${deleteTableTarget.number} من الفرع؟`, `Delete Table #${deleteTableTarget.number}?`)}
          </Alert>
        )}
      </Dialog>
    </div>
  );
}
