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
import { CatalogManagerPanel } from '../components/CatalogManagerPanel';
import { InventoryWorkspacePanel } from '../components/InventoryWorkspacePanel';
import { AutoBackupScheduleCard } from '../components/AutoBackupScheduleCard';
import { ErrorReportsSettingsSection } from '../components/ErrorReportsSettingsSection';
import { OperationalSettingsSections } from '../components/OperationalSettingsSections';
import { FinancialReportView } from '../components/FinancialReportView';
import { PrintersWorkspaceView } from './PrintersWorkspaceView';
import { WaiterFloorView } from './WaiterFloorView';
import {
  apiClient,
  ApiError,
  type ActiveShiftOverviewRow,
  type BackupRecord,
  type BranchAvailabilityCatalog,
  type BranchOverview,
  type BranchSettingsPayload,
  type FinancialReport,
  type FloorTableSummary,
  type InventoryAdjustMode,
  type InventoryItem,
  type ManagerRecentOrder,
  type MaterialStockItem,
  type OwnerCatalog,
  type StaffMember,
  type TableStatus,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { resolvePaymentMethodLabel } from '../lib/paymentMethods';
import { exportFinancialReportPdf } from '../lib/reportExport';
import { useRealtimeReload } from '../lib/realtime';
import { formatQty, unitShortLabel } from '../lib/units';
import { ApprovalsWorkspacePanel } from '../components/ApprovalsWorkspacePanel';

export type ManagerTab =
  | 'overview'
  | 'inventory'
  | 'availability'
  | 'staff'
  | 'tables'
  | 'approvals'
  | 'reports'
  | 'settings';

export interface BranchManagerViewProps {
  tab: ManagerTab;
  branchId: number | null;
  currentUserId: number;
  onNavigateTab?: (tab: ManagerTab) => void;
}

type StaffEditableRole = 'cashier' | 'waiter' | 'employee';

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
  const { isAr, lang, numeralSystem, setNumeralSystem, t, roleLabel } = useI18n();
  const { pushToast } = useToast();
  const [watchMode, setWatchMode] = useState<'items' | 'materials'>('items');
  const [tablesSubTab, setTablesSubTab] = useState<'manage' | 'floor' | 'requests'>('manage');
  const [settingsSubTab, setSettingsSubTab] = useState<
    'general' | 'operations' | 'printers' | 'backups' | 'diagnostics'
  >('general');
  const [sharedBackups, setSharedBackups] = useState<BackupRecord[]>([]);

  function orderStatusLabel(status: string): string {
    switch (status) {
      case 'pending':
        return t('قيد الانتظار', 'Pending');
      case 'preparing':
        return t('قيد التحضير', 'Preparing');
      case 'ready':
        return t('جاهز', 'Ready');
      case 'delivered':
        return t('تم التقديم', 'Delivered');
      case 'completed':
        return t('مكتمل', 'Completed');
      case 'cancelled':
        return t('ملغى', 'Cancelled');
      default:
        return status;
    }
  }

  function paymentMethodLabel(method: string): string {
    return resolvePaymentMethodLabel(method, branchSettings?.payment_methods, lang === 'ar');
  }

  function inventoryItemStatus(row: InventoryItem): 'out' | 'low' | 'good' {
    if (row.has_recipe) {
      const cap = row.available_servings ?? 0;
      if (cap <= 0) return 'out';
      if (cap <= 5) return 'low';
      return 'good';
    }
    if (row.shared_product_stock) {
      const cap = row.available_servings ?? row.quantity;
      if (cap <= 0) return 'out';
      if (cap <= 5) return 'low';
      return 'good';
    }
    if (row.quantity <= 0) return 'out';
    if (row.quantity <= row.min_stock_level) return 'low';
    return 'good';
  }

  const [overview, setOverview] = useState<BranchOverview | null>(null);
  const [inventory, setInventory] = useState<InventoryItem[]>([]);
  const [availability, setAvailability] = useState<BranchAvailabilityCatalog | null>(null);
  const [managerCatalog, setManagerCatalog] = useState<OwnerCatalog | null>(null);
  const [managerMaterials, setManagerMaterials] = useState<MaterialStockItem[]>([]);
  const [branchSettings, setBranchSettings] = useState<BranchSettingsPayload | null>(null);
  const [settingsSaving, setSettingsSaving] = useState(false);
  const [staff, setStaff] = useState<StaffMember[]>([]);
  const [tables, setTables] = useState<FloorTableSummary[]>([]);
  const [report, setReport] = useState<FinancialReport | null>(null);
  const [reportStartDate, setReportStartDate] = useState(() => isoDateDaysAgo(29));
  const [reportEndDate, setReportEndDate] = useState(() => isoDateDaysAgo(0));
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [busySwitchKey, setBusySwitchKey] = useState<string | null>(null);

  // Inventory adjust modal state (quick watch on overview)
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

  // Tables CRUD Modal State
  const [tableDialogOpen, setTableDialogOpen] = useState(false);
  const [editingTable, setEditingTable] = useState<FloorTableSummary | null>(null);
  const [tblNumber, setTblNumber] = useState('');
  const [tblCapacity, setTblCapacity] = useState('4');
  const [tblLocation, setTblLocation] = useState('الصالة الرئيسية');
  const [tblStatus, setTblStatus] = useState<TableStatus>('available');
  const [deleteTableTarget, setDeleteTableTarget] = useState<FloorTableSummary | null>(null);
  const [tableSubmitting, setTableSubmitting] = useState(false);

  async function handleExportCsv() {
    try {
      await apiClient.downloadManagerReportCsv({
        startDate: reportStartDate,
        endDate: reportEndDate,
        branchId,
      });
      pushToast(t('تم تصدير التقرير بصيغة CSV بنجاح', 'Report CSV exported successfully'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تصدير ملف CSV', 'CSV export failed'), 'bad');
    }
  }

  async function handleExportExcel() {
    try {
      await apiClient.downloadManagerReportExcel({
        startDate: reportStartDate,
        endDate: reportEndDate,
        branchId,
      });
      pushToast(t('تم تصدير التقرير بصيغة Excel بنجاح', 'Excel report exported successfully'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تصدير ملف Excel', 'Excel export failed'), 'bad');
    }
  }

  const loadData = useCallback(async () => {
    if (!branchId) return;
    setLoading(true);
    setError(null);
    try {
      if (tab === 'overview') {
        const [ov, inv, mats, av, st, cfg] = await Promise.all([
          apiClient.getManagerOverview(branchId),
          apiClient.getManagerInventory(branchId),
          apiClient.getManagerMaterials(branchId),
          apiClient.getManagerAvailability(branchId),
          apiClient.getManagerStaff(branchId),
          apiClient.getBranchSettings(branchId),
        ]);
        setOverview(ov);
        setInventory(inv);
        setManagerMaterials(mats);
        setAvailability(av);
        setStaff(st);
        setBranchSettings(cfg);
      } else if (tab === 'inventory') {
        const [ov, cfg] = await Promise.all([
          apiClient.getManagerOverview(branchId),
          apiClient.getBranchSettings(branchId),
        ]);
        setOverview(ov);
        setBranchSettings(cfg);
      } else if (tab === 'availability') {
        const [av, cat, mats] = await Promise.all([
          apiClient.getManagerAvailability(branchId),
          apiClient.getManagerCatalog(branchId),
          apiClient.getManagerMaterials(branchId),
        ]);
        setAvailability(av);
        setManagerCatalog(cat);
        setManagerMaterials(mats);
      } else if (tab === 'settings') {
        const [cfg, bks] = await Promise.all([
          apiClient.getBranchSettings(branchId),
          apiClient.listBackupsShared().catch(() => [] as BackupRecord[]),
        ]);
        setBranchSettings(cfg);
        setSharedBackups(bks);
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
        ev.event === 'shift_updated' ||
        ev.event === 'drivers_updated' ||
        ev.event === 'branch_updated' ||
        ev.event === 'profile_updated'),
    () => {
      void loadData();
    },
    150,
  );

  function openAdjustDialog(item: InventoryItem, defaultMode: InventoryAdjustMode = 'add') {
    setAdjustTarget(item);
    setAdjustMode(defaultMode);
    setAdjustAmount(defaultMode === 'set' ? String(item.quantity) : '10');
    setAdjustNotes('');
  }

  async function handleAdjustSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!adjustTarget || !branchId) return;
    const parsed = Number(adjustAmount);
    if (!Number.isFinite(parsed) || parsed < 0) {
      pushToast(t('أدخل كمية صحيحة', 'Enter a valid quantity'), 'warn');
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

  const watchedInventoryRows = useMemo(() => {
    const rank = (row: InventoryItem) => {
      const st = inventoryItemStatus(row);
      const sev = st === 'out' ? 0 : st === 'low' ? 1 : 2;
      const metric = row.has_recipe
        ? (row.available_servings ?? 0)
        : row.shared_product_stock
          ? (row.available_servings ?? row.quantity)
          : row.min_stock_level > 0
            ? row.quantity / row.min_stock_level
            : row.quantity;
      return { sev, metric };
    };
    return inventory
      .filter((row) => row.track_inventory)
      .slice()
      .sort((a, b) => {
        const ra = rank(a);
        const rb = rank(b);
        if (ra.sev !== rb.sev) return ra.sev - rb.sev;
        return ra.metric - rb.metric;
      })
      .slice(0, 6);
  }, [inventory]);

  const watchedMaterialRows = useMemo(() => {
    const rank = (m: MaterialStockItem) => {
      const sev = m.quantity <= 0 ? 0 : m.quantity <= m.min_stock_level ? 1 : 2;
      const metric = m.min_stock_level > 0 ? m.quantity / m.min_stock_level : m.quantity;
      return { sev, metric };
    };
    return managerMaterials
      .filter((m) => m.is_active)
      .slice()
      .sort((a, b) => {
        const ra = rank(a);
        const rb = rank(b);
        if (ra.sev !== rb.sev) return ra.sev - rb.sev;
        return ra.metric - rb.metric;
      })
      .slice(0, 6);
  }, [managerMaterials]);

  const inventoryColumns: TableColumn<InventoryItem>[] = [
    {
      key: 'product',
      header: t('الصنف', 'Item'),
      render: (row) => (
        <div>
          <strong>{row.product_name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {row.size}
            {row.has_recipe && row.limiting_material_name
              ? ` · ${t('المحدِّد:', 'Limit:')} ${row.limiting_material_name}`
              : ''}
          </div>
        </div>
      ),
    },
    {
      key: 'quantity',
      header: t('الرصيد / القدرة', 'On Hand / Capacity'),
      numeric: true,
      render: (row) =>
        row.has_recipe ? (
          <Badge tone="info">
            <span className="ids-num">{formatQty(row.available_servings ?? 0)}</span>{' '}
            {t('بيعة', 'servings')}
          </Badge>
        ) : row.shared_product_stock ? (
          <Badge tone="accent">
            <span className="ids-num">{formatQty(row.available_servings ?? row.quantity)}</span>{' '}
            {t('بيعة', 'servings')} ({formatQty(row.quantity)} {unitShortLabel(row.unit, isAr)})
          </Badge>
        ) : (
          <span className="ids-num">
            {formatQty(row.quantity)} {unitShortLabel(row.unit, isAr)}
          </span>
        ),
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => {
        const st = inventoryItemStatus(row);
        return (
          <Badge tone={st === 'out' ? 'bad' : st === 'low' ? 'warn' : 'good'}>
            {st === 'out'
              ? t('نفذ المخزون', 'Out of stock')
              : st === 'low'
                ? t('مخزون منخفض', 'Low stock')
                : t('متوفر', 'In stock')}
          </Badge>
        );
      },
    },
    {
      key: 'action',
      header: t('إجراء', 'Adjust'),
      render: (row) => (
        <div className="mgr-row-actions">
          {row.has_recipe ? (
            <Button
              size="compact"
              variant="secondary"
              onClick={() => (onNavigateTab ? onNavigateTab('inventory') : setWatchMode('materials'))}
            >
              {t('المواد الخام', 'Materials')}
            </Button>
          ) : (
            <Button size="compact" variant="secondary" icon="plus" onClick={() => openAdjustDialog(row, 'add')}>
              {t('تعديل', 'Adjust')}
            </Button>
          )}
        </div>
      ),
    },
  ];

  const materialWatchColumns: TableColumn<MaterialStockItem>[] = [
    {
      key: 'name',
      header: t('المادة الخام', 'Raw Material'),
      render: (m) => (
        <div>
          <strong>{m.name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            <span className="ids-num">{m.linked_variants_count}</span> {t('وصفات مرتبطة', 'recipes')}
          </div>
        </div>
      ),
    },
    {
      key: 'qty',
      header: t('الرصيد', 'Stock'),
      numeric: true,
      render: (m) => (
        <span className="ids-num">
          {formatQty(m.quantity)} {unitShortLabel(m.unit, isAr)}
        </span>
      ),
    },
    {
      key: 'st',
      header: t('الحالة', 'Status'),
      render: (m) => {
        const tone = m.quantity <= 0 ? 'bad' : m.quantity <= m.min_stock_level ? 'warn' : 'good';
        return (
          <Badge tone={tone}>
            {m.quantity <= 0
              ? t('نافذ', 'Out')
              : m.quantity <= m.min_stock_level
                ? t('منخفض', 'Low')
                : t('متوفر', 'In stock')}
          </Badge>
        );
      },
    },
    {
      key: 'act',
      header: t('إجراء', 'Action'),
      render: () => (
        <Button
          size="compact"
          variant="secondary"
          onClick={() => onNavigateTab?.('inventory')}
        >
          {t('المخزون', 'Inventory')}
        </Button>
      ),
    },
  ];

  const activeShiftColumns: TableColumn<ActiveShiftOverviewRow>[] = [
    { key: 'cashier', header: t('الكاشير', 'Cashier'), render: (s) => <strong>{s.cashier_name}</strong> },
    { key: 'opened', header: t('وقت الفتح', 'Opened'), numeric: true, render: (s) => formatShortTime(s.opened_at) },
    { key: 'inv', header: t('الفواتير', 'Invoices'), numeric: true, render: (s) => s.invoices_count },
    {
      key: 'sales',
      header: t('المبيعات', 'Sales'),
      numeric: true,
      render: (s) => formatMoney(s.sales_total, overview?.currency_symbol ?? 'ج.م'),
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
          {orderStatusLabel(row.status)}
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

  async function handleSaveBranchSettings(e: React.FormEvent) {
    e.preventDefault();
    if (!branchId || !branchSettings) return;
    setSettingsSaving(true);
    try {
      const saved = await apiClient.updateBranchSettings(branchSettings, branchId);
      setBranchSettings(saved);
      setNumeralSystem(saved.numeral_system);
      pushToast(t('تم حفظ إعدادات الفرع بنجاح', 'Branch settings saved'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الإعدادات', 'Save settings failed'), 'bad');
    } finally {
      setSettingsSaving(false);
    }
  }

  async function handleResetBranchSettings() {
    if (!branchId) return;
    setSettingsSaving(true);
    try {
      const reset = await apiClient.resetBranchSettings(branchId);
      setBranchSettings(reset);
      setNumeralSystem(reset.numeral_system);
      pushToast(t('تمت استعادة الإعدادات الافتراضية للنظام', 'Branch reset to system defaults'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الاستعادة', 'Reset failed'), 'bad');
    } finally {
      setSettingsSaving(false);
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
          {r.status === 'available'
            ? t('متاحة', 'Available')
            : r.status === 'occupied'
              ? t('مشغولة', 'Occupied')
              : t('محجوزة', 'Reserved')}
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
          <div className="ids-eyebrow">{t('عمليات الفرع', 'BRANCH OPERATIONS')}</div>
          <h1 style={{ margin: '4px 0', fontSize: 26 }}>
            {tab === 'inventory'
              ? t('المخزون والمواد الخام وسجل الحركات', 'Inventory, Materials & Stock Log')
              : tab === 'availability'
                ? t('القائمة والفئات والتسعير والتوفر', 'Branch Catalog, Categories & Availability')
                : tab === 'staff'
                  ? t('إدارة طاقم الفرع', 'Branch Staff Management')
                  : tab === 'tables'
                    ? t('الصالة والطاولات والحجوزات', 'Tables, Floor & Bookings')
                    : tab === 'reports'
                      ? t('التقارير المالية للفرع', 'Branch Financial Reports')
                      : tab === 'settings'
                        ? t('إعدادات الفرع المخصصة', 'Branch Settings Overrides')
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
          {tab === 'tables' && tablesSubTab === 'manage' && (
            <Button variant="primary" icon="plus" onClick={() => openTableModal(null)}>
              {t('إضافة طاولة', 'Add Table')}
            </Button>
          )}
          {tab === 'reports' && (
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <Button
                variant="secondary"
                icon="download"
                onClick={() => void handleExportCsv()}
              >
                {t('CSV', 'CSV')}
              </Button>
              <Button
                variant="secondary"
                icon="download"
                onClick={() => void handleExportExcel()}
              >
                {t('Excel', 'Excel')}
              </Button>
              <Button
                variant="primary"
                icon="printer"
                disabled={!report}
                onClick={() => {
                  if (!report) return;
                  exportFinancialReportPdf(report, {
                    title: t('التقرير المالي للفرع', 'Branch Financial Report'),
                    startDate: reportStartDate,
                    endDate: reportEndDate,
                    numeralSystem,
                    lang,
                  });
                }}
              >
                {t('PDF', 'PDF')}
              </Button>
            </div>
          )}
          <Button variant="secondary" icon="refresh" loading={loading} onClick={() => void loadData()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      {error && <Alert tone="bad">{error}</Alert>}

      {tab === 'approvals' && <ApprovalsWorkspacePanel branchId={branchId} />}

      {tab === 'overview' && (
        <>
          <div className="ids-stat-grid">
            <StatCard
              label={t('مبيعات اليوم', 'Branch Sales Today')}
              value={formatMoney(overview?.sales_today ?? '0', overview?.currency_symbol ?? 'ج.م')}
              hint={t(
                `${overview?.orders_today ?? 0} فاتورة · خصم ${formatMoney(overview?.discounts_today ?? '0', overview?.currency_symbol ?? 'ج.م')} · ${overview?.cancelled_orders_today ?? 0} ملغى`,
                `${overview?.orders_today ?? 0} invoices · Disc ${formatMoney(overview?.discounts_today ?? '0', overview?.currency_symbol ?? 'ج.م')} · ${overview?.cancelled_orders_today ?? 0} cancelled`,
              )}
              icon="orders"
              tone="good"
            />
            <StatCard
              label={t('الطلبات المفتوحة والتوصيل', 'Open Tickets & COD')}
              value={<span className="ids-num">{overview?.open_tickets ?? 0}</span>}
              hint={t(
                `${overview?.awaiting_kitchen ?? 0} باريستا · ${overview?.unpaid_cod_orders_count ?? 0} توصيل آجل (${formatMoney(overview?.unpaid_cod_total ?? '0', overview?.currency_symbol ?? 'ج.م')})`,
                `${overview?.awaiting_kitchen ?? 0} barista · ${overview?.unpaid_cod_orders_count ?? 0} unpaid COD (${formatMoney(overview?.unpaid_cod_total ?? '0', overview?.currency_symbol ?? 'ج.م')})`,
              )}
              icon="pos"
              tone={(overview?.unpaid_cod_orders_count ?? 0) > 0 ? 'warn' : 'info'}
            />
            <StatCard
              label={t('الورديات والطاولات', 'Shifts & Tables')}
              value={
                <span className="ids-num">
                  {overview?.tables_occupied ?? 0} / {overview?.tables_total ?? 0}
                </span>
              }
              hint={t(
                `${overview?.active_shifts_count ?? 0} وردية مفتوحة · ${overview?.pending_table_requests ?? 0} طلب طاولة`,
                `${overview?.active_shifts_count ?? 0} open shifts · ${overview?.pending_table_requests ?? 0} table requests`,
              )}
              icon="dine"
              tone="accent"
            />
            <StatCard
              label={t('تنبيهات المخزون والمواد الخام', 'Stock & Materials Alerts')}
              value={
                overview && !overview.inventory_enabled ? (
                  <span>{t('معطّل', 'Disabled')}</span>
                ) : (
                  <span className="ids-num">
                    {(overview?.low_stock_count ?? 0) + (overview?.out_of_stock_count ?? 0)}
                  </span>
                )
              }
              hint={
                overview && !overview.inventory_enabled
                  ? t('نظام المخزون متوقف لهذا الفرع', 'Inventory disabled for branch')
                  : t(
                      `${overview?.out_of_stock_count ?? 0} نافذ · ${overview?.materials_out_of_stock_count ?? 0} خامة نافذة · ${overview?.unavailable_items_count ?? 0} موقوف`,
                      `${overview?.out_of_stock_count ?? 0} out · ${overview?.materials_out_of_stock_count ?? 0} mats out · ${overview?.unavailable_items_count ?? 0} disabled`,
                    )
              }
              icon="layers"
              tone={
                overview && !overview.inventory_enabled
                  ? 'default'
                  : (overview?.out_of_stock_count ?? 0) > 0
                    ? 'bad'
                    : (overview?.low_stock_count ?? 0) > 0
                      ? 'warn'
                      : 'good'
              }
            />
          </div>

          <Surface>
            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                gap: 10,
                flexWrap: 'wrap',
              }}
            >
              <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                <Badge tone={overview?.inventory_enabled ?? true ? 'good' : 'neutral'}>
                  {overview?.inventory_enabled ?? true
                    ? t('المخزون: مفعّل', 'Inventory: On')
                    : t('المخزون: معطّل', 'Inventory: Off')}
                </Badge>
                <Badge tone={overview?.allow_negative_stock ? 'warn' : 'info'}>
                  {overview?.allow_negative_stock
                    ? t('البيع بالسالب: مسموح', 'Negative Stock: Allowed')
                    : t('البيع بالسالب: ممنوع', 'Negative Stock: Blocked')}
                </Badge>
                <Badge tone={overview?.require_open_shift_for_sales ?? true ? 'accent' : 'neutral'}>
                  {overview?.require_open_shift_for_sales ?? true
                    ? t('الوردية: إجبارية للبيع', 'Shift: Required')
                    : t('الوردية: اختيارية', 'Shift: Optional')}
                </Badge>
                <Badge tone="neutral">
                  {overview?.reset_order_counter_on_shift ?? true
                    ? t('ترقيم الطلبات: #1 بكل وردية', 'Counter: Per-shift #1')
                    : t('ترقيم الطلبات: مستمر', 'Counter: Continuous')}
                </Badge>
                <Badge tone="info">
                  {t('مجموعات الإضافات:', 'Modifiers:')} {overview?.modifier_groups_count ?? 0}
                </Badge>
                <Badge tone="info">
                  {t('الطيارون النشطون:', 'Drivers:')} {overview?.active_drivers_count ?? 0}
                </Badge>
              </div>
              {onNavigateTab && (
                <Button size="compact" variant="secondary" onClick={() => onNavigateTab('settings')}>
                  {t('إعدادات الفرع', 'Branch Settings')}
                </Button>
              )}
            </div>
          </Surface>

          <div className="mgr-split">
            <Surface
              title={t('الورديات المفتوحة الآن', 'Active Cashier Shifts')}
              subtitle={t(
                `${overview?.active_shifts_count ?? 0} وردية نشطة حالياً في الفرع`,
                `${overview?.active_shifts_count ?? 0} open shift(s) now`,
              )}
              noPadding
            >
              {(overview?.require_open_shift_for_sales ?? true) &&
                (overview?.active_shifts?.length ?? 0) === 0 && (
                  <div style={{ padding: 12 }}>
                    <Alert tone="warn">
                      {t(
                        'لا توجد وردية مفتوحة حالياً (إجبارية الوردية مفعّلة — يجب فتح وردية قبل التحصيل).',
                        'No active shift open (sales require an open shift).',
                      )}
                    </Alert>
                  </div>
                )}
              <DataTable
                columns={activeShiftColumns}
                rows={overview?.active_shifts ?? []}
                rowKey={(s) => String(s.shift_id)}
                loading={loading}
                emptyTitle={t('لا توجد ورديات مفتوحة حالياً', 'No open shifts right now')}
              />
            </Surface>

            <Surface
              title={t('مدفوعات اليوم والتحصيل الآجل', "Today's Payments & Unpaid COD")}
              subtitle={t('توزيع مبيعات اليوم حسب وسيلة الدفع', 'Breakdown by payment method today')}
            >
              <div style={{ display: 'grid', gap: 10 }}>
                {(overview?.payment_breakdown_today ?? []).length === 0 ? (
                  <div className="ids-muted">{t('لا توجد فواتير مدفوعة اليوم بعد', 'No completed invoices today yet')}</div>
                ) : (
                  <div style={{ display: 'grid', gap: 8 }}>
                    {(overview?.payment_breakdown_today ?? []).map((pm) => (
                      <div key={pm.payment_method} className="mgr-list-row">
                        <span>
                          <strong>{paymentMethodLabel(pm.payment_method)}</strong>{' '}
                          <span className="ids-muted ids-num">({pm.invoices_count})</span>
                        </span>
                        <strong className="ids-num">
                          {formatMoney(pm.total_amount, overview?.currency_symbol ?? 'ج.م')}
                        </strong>
                      </div>
                    ))}
                  </div>
                )}
                {(overview?.unpaid_cod_orders_count ?? 0) > 0 && (
                  <Alert tone="warn">
                    {t(
                      `يوجد ${overview?.unpaid_cod_orders_count ?? 0} طلب توصيل آجل بانتظار التحصيل بإجمالي ${formatMoney(overview?.unpaid_cod_total ?? '0', overview?.currency_symbol ?? 'ج.م')}.`,
                      `${overview?.unpaid_cod_orders_count ?? 0} unpaid COD delivery order(s) totaling ${formatMoney(overview?.unpaid_cod_total ?? '0', overview?.currency_symbol ?? 'ج.م')}.`,
                    )}
                  </Alert>
                )}
              </div>
            </Surface>
          </div>

          <div className="mgr-split">
            <Surface
              title={t('مراقبة المخزون والمواد الخام السريع', 'Inventory & Materials Watch')}
              subtitle={
                watchMode === 'items'
                  ? t('أقل الأصناف رصيداً أو قدرة بيعية في الفرع', 'Lowest stock / servings variants first')
                  : t(
                      `${overview?.materials_count ?? managerMaterials.length} مادة خام مسجلة · ${overview?.materials_out_of_stock_count ?? 0} نافذة`,
                      `${overview?.materials_count ?? managerMaterials.length} raw materials · ${overview?.materials_out_of_stock_count ?? 0} out`,
                    )
              }
              action={
                <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                  <Button
                    size="compact"
                    variant={watchMode === 'items' ? 'primary' : 'secondary'}
                    onClick={() => setWatchMode('items')}
                  >
                    {t('الأصناف والوصفات', 'Items & Recipes')}
                  </Button>
                  <Button
                    size="compact"
                    variant={watchMode === 'materials' ? 'primary' : 'secondary'}
                    onClick={() => setWatchMode('materials')}
                  >
                    {t('المواد الخام', 'Materials')}
                  </Button>
                  {onNavigateTab && (
                    <Button size="compact" variant="secondary" onClick={() => onNavigateTab('inventory')}>
                      {t('كل المخزون والسجل', 'Full Inventory')}
                    </Button>
                  )}
                </div>
              }
              noPadding
            >
              {overview && !overview.inventory_enabled ? (
                <div style={{ padding: 14 }}>
                  <Alert tone="info">
                    {t(
                      'نظام المخزون معطّل حالياً في إعدادات هذا الفرع.',
                      'Inventory tracking is currently disabled in branch settings.',
                    )}
                  </Alert>
                </div>
              ) : watchMode === 'items' ? (
                <DataTable
                  columns={inventoryColumns}
                  rows={watchedInventoryRows}
                  rowKey={(row) => String(row.variant_id)}
                  loading={loading}
                  emptyTitle={t('لا توجد أصناف متتبعة بالمخزون', 'No tracked inventory items yet')}
                />
              ) : (
                <DataTable
                  columns={materialWatchColumns}
                  rows={watchedMaterialRows}
                  rowKey={(m) => String(m.material_id)}
                  loading={loading}
                  emptyTitle={t('لا توجد مواد خام مسجلة بعد', 'No raw materials yet')}
                />
              )}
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
        <InventoryWorkspacePanel
          mode="manager"
          branchId={branchId}
          inventoryEnabled={branchSettings?.inventory_enabled ?? true}
          allowNegativeStock={branchSettings?.allow_negative_stock ?? false}
          currencySymbol={overview?.currency_symbol ?? 'ج.م'}
        />
      )}

      {tab === 'availability' && (
        <CatalogManagerPanel
          mode="manager"
          branchId={branchId}
          catalog={managerCatalog ?? { categories: [], products: [] }}
          availability={availability}
          materials={managerMaterials}
          onReload={loadData}
          onToggleCategoryAvailability={handleToggleCategory}
          onToggleProductAvailability={handleToggleProduct}
          onToggleVariantAvailability={handleToggleVariant}
          busySwitchKey={busySwitchKey}
        />
      )}

      {tab === 'settings' && branchSettings && (
        <div style={{ display: 'grid', gap: 16 }}>
          <div className="ids-tabs" role="tablist" aria-label={t('أقسام إعدادات الفرع', 'Branch settings tabs')}>
            {(
              [
                ['general', 'settings', t('عام وضرائب وأرقام', 'General & Numerals')],
                ['operations', 'kitchen', t('التشغيل والباريستا', 'Operations & Barista')],
                ['printers', 'printer', t('الطابعات وتصميم الفاتورة', 'Printers & Receipt')],
                ['backups', 'shield', t('النسخ الاحتياطي التلقائي', 'Auto Backups')],
                ['diagnostics', 'alert', t('التشخيص وبلاغات الأعطال', 'Diagnostics')],
              ] as const
            ).map(([key, iconName, label]) => (
              <Button
                key={key}
                type="button"
                size="compact"
                variant={settingsSubTab === key ? 'primary' : 'secondary'}
                icon={iconName}
                onClick={() => setSettingsSubTab(key)}
              >
                {label}
              </Button>
            ))}
          </div>

          {settingsSubTab === 'general' && (
            <Surface
              title={t('إعدادات الفرع الأساسية والضرائب والأرقام', 'Branch General Settings, Taxes & Numerals')}
              subtitle={t(
                'تتحكم هذه الخيارات في هذا الفرع فقط (القيم الافتراضية تأتي من إعدادات المالك العامة)',
                'These overrides control this branch only (defaults inherit from Owner settings)',
              )}
              action={
                <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                  <Badge tone={branchSettings.has_overrides ? 'accent' : 'neutral'}>
                    {branchSettings.has_overrides
                      ? t('مخصصة للفرع', 'Branch Override Active')
                      : t('افتراضية من المالك', 'Inheriting System Defaults')}
                  </Badge>
                  {branchSettings.has_overrides && (
                    <Button
                      size="compact"
                      variant="secondary"
                      loading={settingsSaving}
                      onClick={() => void handleResetBranchSettings()}
                    >
                      {t('استعادة إعدادات النظام', 'Reset to Defaults')}
                    </Button>
                  )}
                  <Button type="submit" form="mgr-settings-form" variant="primary" loading={settingsSaving}>
                    {t('حفظ إعدادات الفرع', 'Save Branch Settings')}
                  </Button>
                </div>
              }
            >
              <form id="mgr-settings-form" className="mgr-form-grid" onSubmit={(e) => void handleSaveBranchSettings(e)}>
                <div className="mgr-form-2">
                  <Input
                    label={t('اسم الكافيه / المتجر على الفواتير', 'Cafe / Store Display Name')}
                    required
                    value={branchSettings.cafe_name}
                    onChange={(e) => setBranchSettings({ ...branchSettings, cafe_name: e.target.value })}
                  />
                  <Select
                    label={t('تنسيق الوقت', 'Time Format')}
                    value={branchSettings.time_format}
                    onChange={(e) => setBranchSettings({ ...branchSettings, time_format: e.target.value })}
                    options={[
                      { value: '12', label: t('نظام 12 ساعة', '12-hour') },
                      { value: '24', label: t('نظام 24 ساعة', '24-hour') },
                    ]}
                  />
                </div>

                <div className="mgr-form-2">
                  <Input
                    label={t('عنوان الفرع (يظهر في الفواتير)', 'Branch Address')}
                    value={branchSettings.branch_address ?? ''}
                    onChange={(e) => setBranchSettings({ ...branchSettings, branch_address: e.target.value })}
                  />
                  <Input
                    label={t('رقم هاتف الفرع', 'Branch Phone')}
                    mono
                    dir="ltr"
                    value={branchSettings.branch_phone ?? ''}
                    onChange={(e) => setBranchSettings({ ...branchSettings, branch_phone: e.target.value })}
                  />
                </div>

                <div className="mgr-form-2">
                  <Input
                    label={t('نسبة الضريبة (%)', 'Tax Rate (%)')}
                    mono
                    required
                    value={branchSettings.tax_rate}
                    onChange={(e) => setBranchSettings({ ...branchSettings, tax_rate: e.target.value })}
                  />
                  <Input
                    label={t('نسبة رسوم الخدمة (%)', 'Service Fee (%)')}
                    mono
                    required
                    value={branchSettings.service_fee_rate}
                    onChange={(e) => setBranchSettings({ ...branchSettings, service_fee_rate: e.target.value })}
                  />
                </div>

                <div className="mgr-form-2">
                  <Select
                    label={t('نظام الأرقام في الفرع والفواتير', 'Numeral System')}
                    value={branchSettings.numeral_system ?? 'western'}
                    onChange={(e) =>
                      setBranchSettings({
                        ...branchSettings,
                        numeral_system: e.target.value as 'western' | 'arabic_indic',
                      })
                    }
                    options={[
                      { value: 'western', label: t('أرقام إنجليزية / عربية أصلية (0123456789)', 'Western / Latin Digits (0123456789)') },
                      { value: 'arabic_indic', label: t('أرقام عربية-هندية (٠١٢٣٤٥٦٧٨٩)', 'Arabic-Indic Digits (٠١٢٣٤٥٦٧٨٩)') },
                    ]}
                  />
                  <div
                    style={{
                      display: 'grid',
                      gap: 10,
                      padding: 12,
                      borderRadius: 10,
                      border: '1px solid var(--ids-border)',
                      background: 'var(--ids-raised)',
                      alignContent: 'center',
                    }}
                  >
                    <Switch
                      checked={branchSettings.show_financial_details}
                      label={t('إظهار التفاصيل المالية في تقارير الفرع', 'Show Detailed Financials')}
                      onChange={(v) => setBranchSettings({ ...branchSettings, show_financial_details: v })}
                    />
                  </div>
                </div>
              </form>
            </Surface>
          )}

          {settingsSubTab === 'operations' && (
            <Surface
              title={t('إعدادات التشغيل والباريستا والطباعة والمخزون للفرع', 'Branch Operations, Barista & Inventory')}
              subtitle={t(
                'إدارة وضع تشغيل شاشة الباريستا، قواعد الورديات، المخزون، وصلاحيات النادل لهذا الفرع',
                'Configure barista mode, shift rules, inventory behavior, and waiter permissions for this branch',
              )}
              action={
                <Button type="submit" form="mgr-ops-settings-form" variant="primary" loading={settingsSaving}>
                  {t('حفظ إعدادات التشغيل', 'Save Operational Settings')}
                </Button>
              }
            >
              <form id="mgr-ops-settings-form" className="mgr-form-grid" onSubmit={(e) => void handleSaveBranchSettings(e)}>
                <OperationalSettingsSections
                  values={branchSettings}
                  onChange={(patch) => setBranchSettings({ ...branchSettings, ...patch })}
                />
              </form>
            </Surface>
          )}

          {settingsSubTab === 'printers' && (
            <PrintersWorkspaceView branchId={branchId} userRole="branch_manager" />
          )}

          {settingsSubTab === 'backups' && (
            <div style={{ display: 'grid', gap: 16 }}>
              <AutoBackupScheduleCard
                onBackupCreated={() => {
                  void apiClient.listBackupsShared().then(setSharedBackups).catch(() => {});
                }}
              />
              <Surface
                title={t('أحدث النسخ الاحتياطية المشفّرة', 'Recent Encrypted Backups')}
                subtitle={t(
                  'للاستعادة أو الحذف أو التنزيل يُرجى استخدام حساب المالك',
                  'Restore, download, and deletion require Owner privileges',
                )}
                noPadding
              >
                <DataTable
                  columns={[
                    { key: 'file', header: t('اسم الملف', 'Filename'), render: (b) => <span className="ids-mono">{b.filename}</span> },
                    { key: 'size', header: t('الحجم', 'Size'), numeric: true, render: (b) => `${(b.size_bytes / 1024).toFixed(1)} KB` },
                    { key: 'by', header: t('أنشئت بواسطة', 'Created By'), render: (b) => b.created_by_name ?? '—' },
                    { key: 'at', header: t('التاريخ', 'Created At'), render: (b) => new Date(b.created_at).toLocaleString() },
                  ]}
                  rows={sharedBackups}
                  rowKey={(b) => String(b.id)}
                  emptyTitle={t('لا توجد نسخ احتياطية بعد', 'No backups yet')}
                />
              </Surface>
            </div>
          )}

          {settingsSubTab === 'diagnostics' && (
            <ErrorReportsSettingsSection mode="manager" branchId={branchId} />
          )}
        </div>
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
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
            <Button
              size="compact"
              variant={tablesSubTab === 'manage' ? 'primary' : 'secondary'}
              icon="table"
              onClick={() => setTablesSubTab('manage')}
            >
              {t('إدارة الطاولات', 'Manage Tables')} ({tables.length})
            </Button>
            <Button
              size="compact"
              variant={tablesSubTab === 'floor' ? 'primary' : 'secondary'}
              icon="dine"
              onClick={() => setTablesSubTab('floor')}
            >
              {t('صالة الطاولات المباشرة', 'Live Floor Map')}
            </Button>
            <Button
              size="compact"
              variant={tablesSubTab === 'requests' ? 'primary' : 'secondary'}
              icon="orders"
              onClick={() => setTablesSubTab('requests')}
            >
              {t('الحجوزات وطلبات الطاولات', 'Bookings & Table Requests')}
            </Button>
          </div>

          {tablesSubTab === 'manage' && (
            <Surface
              title={t('طاولات الفرع', 'Branch Tables Directory')}
              subtitle={t(
                'إدارة طاولات الفرع، متابعة خريطة الصالة المباشرة، والرد على الحجوزات وطلبات الطاولات من مكان واحد',
                'Manage branch tables, monitor the live floor map, and handle reservations & table requests in one place',
              )}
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

          {tablesSubTab === 'floor' && (
            <WaiterFloorView tab="floor" branchId={branchId} userRole="branch_manager" readOnly embedded />
          )}

          {tablesSubTab === 'requests' && (
            <WaiterFloorView tab="requests" branchId={branchId} userRole="branch_manager" readOnly embedded />
          )}
        </div>
      )}

      {tab === 'reports' && (
        <FinancialReportView
          report={report}
          loading={loading}
          startDate={reportStartDate}
          endDate={reportEndDate}
          onChangeStartDate={setReportStartDate}
          onChangeEndDate={setReportEndDate}
          onReload={() => void loadData()}
          onExportCsv={() => void handleExportCsv()}
          onExportExcel={() => void handleExportExcel()}
          onExportPdf={() => {
            if (!report) return;
            exportFinancialReportPdf(report, {
              title: t('التقرير المالي للفرع', 'Branch Financial Report'),
              startDate: reportStartDate,
              endDate: reportEndDate,
              numeralSystem,
              lang,
            });
          }}
          showBranchComparison={false}
        />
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
              {t(
                `الرصيد الحالي: ${formatQty(adjustTarget.quantity)} ${unitShortLabel(adjustTarget.unit, isAr)}`,
                `Current on hand: ${formatQty(adjustTarget.quantity)} ${unitShortLabel(adjustTarget.unit, isAr)}`,
              )}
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
            step="any"
            min="0"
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
        size="lg"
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
          <div className="ids-form-2">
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
          </div>
          <div className="ids-form-2">
            <Input
              label={t('كلمة المرور (4 أحرف أو أرقام فأكثر)', 'Password (min 4 chars)')}
              type="password"
              minLength={4}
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
          </div>
          <div className="ids-form-2">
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
          </div>
        </form>
      </Dialog>

      {/* Edit Staff Dialog */}
      <Dialog
        open={Boolean(editTarget)}
        onClose={() => setEditTarget(null)}
        size="lg"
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
          <div className="ids-form-2">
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
          </div>
          <div className="ids-form-2">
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
          </div>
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
            label={t('كلمة المرور الجديدة (4 أحرف أو أرقام فأكثر)', 'New Password (min 4 chars)')}
            type="password"
            minLength={4}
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
        size="sm"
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
        size="sm"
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
