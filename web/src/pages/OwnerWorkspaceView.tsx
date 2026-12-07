import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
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
  type ActivityLogRecord,
  type BackupRecord,
  type BranchPerformanceRow,
  type CurrencyRecord,
  type FinancialDailyRow,
  type FinancialReport,
  type OwnerBranch,
  type OwnerBranchDetails,
  type OwnerCatalog,
  type OwnerCategory,
  type OwnerOverview,
  type OwnerProduct,
  type OwnerRecentOrder,
  type OwnerUser,
  type StaffReportRow,
  type SystemSettingsPayload,
  type TopProductReportRow,
  type UserRole,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

export type OwnerTab = 'overview' | 'branches' | 'catalog' | 'reports' | 'users' | 'settings';

export interface OwnerWorkspaceViewProps {
  tab: OwnerTab;
  selectedBranchId: number | null;
  currentUserId: number;
  onBranchesUpdated?: () => void;
}

interface VariantDraft {
  id: number | null;
  size: string;
  price: string;
  cost_price: string;
}

function moneyFmt(val: string, symbol: string): string {
  const num = Number(val);
  const formatted = Number.isFinite(num)
    ? num.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
    : val;
  return `${formatted} ${symbol}`;
}

function isoDateOffset(daysOffset: number): string {
  const d = new Date();
  d.setDate(d.getDate() + daysOffset);
  return d.toISOString().slice(0, 10);
}

function formatDayShort(isoDate: string): string {
  const d = new Date(`${isoDate}T00:00:00Z`);
  if (Number.isNaN(d.getTime())) return isoDate;
  return `${d.getUTCDate()}/${d.getUTCMonth() + 1}`;
}

function formatDateTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString([], {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function OwnerWorkspaceView({
  tab,
  selectedBranchId,
  currentUserId,
  onBranchesUpdated,
}: OwnerWorkspaceViewProps) {
  const { isAr, t, roleLabel } = useI18n();
  const { pushToast } = useToast();

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [overview, setOverview] = useState<OwnerOverview | null>(null);
  const [branches, setBranches] = useState<OwnerBranch[]>([]);
  const [catalog, setCatalog] = useState<OwnerCatalog | null>(null);
  const [users, setUsers] = useState<OwnerUser[]>([]);
  const [report, setReport] = useState<FinancialReport | null>(null);
  const [settings, setSettings] = useState<SystemSettingsPayload | null>(null);
  const [currencies, setCurrencies] = useState<CurrencyRecord[]>([]);
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [activityLogs, setActivityLogs] = useState<ActivityLogRecord[]>([]);

  // Filters
  const [startDate, setStartDate] = useState(() => isoDateOffset(-29));
  const [endDate, setEndDate] = useState(() => isoDateOffset(0));
  const [catalogSearch, setCatalogSearch] = useState('');
  const [usersSearch, setUsersSearch] = useState('');

  // Branch modal
  const [branchDialogOpen, setBranchDialogOpen] = useState(false);
  const [editingBranch, setEditingBranch] = useState<OwnerBranch | null>(null);
  const [brName, setBrName] = useState('');
  const [brAddress, setBrAddress] = useState('');
  const [brPhone, setBrPhone] = useState('');
  const [brManagerId, setBrManagerId] = useState<string>('');
  const [deleteBranchTarget, setDeleteBranchTarget] = useState<OwnerBranch | null>(null);
  const [branchDetails, setBranchDetails] = useState<OwnerBranchDetails | null>(null);
  const [branchDetailsOpen, setBranchDetailsOpen] = useState(false);
  const [branchDetailsLoading, setBranchDetailsLoading] = useState(false);

  // Category modal
  const [catDialogOpen, setCatDialogOpen] = useState(false);
  const [editingCategory, setEditingCategory] = useState<OwnerCategory | null>(null);
  const [catName, setCatName] = useState('');
  const [catNameAr, setCatNameAr] = useState('');
  const [catNameEn, setCatNameEn] = useState('');
  const [catDesc, setCatDesc] = useState('');
  const [catAvail, setCatAvail] = useState(true);
  const [catBranchIds, setCatBranchIds] = useState<number[]>([]);
  const [deleteCategoryTarget, setDeleteCategoryTarget] = useState<OwnerCategory | null>(null);

  // Product modal
  const [prodDialogOpen, setProdDialogOpen] = useState(false);
  const [editingProduct, setEditingProduct] = useState<OwnerProduct | null>(null);
  const [prodName, setProdName] = useState('');
  const [prodDesc, setProdDesc] = useState('');
  const [prodCatId, setProdCatId] = useState('');
  const [prodPrice, setProdPrice] = useState('0');
  const [prodCost, setProdCost] = useState('');
  const [prodAvail, setProdAvail] = useState(true);
  const [prodRequiresBarista, setProdRequiresBarista] = useState(true);
  const [prodBranchIds, setProdBranchIds] = useState<number[]>([]);
  const [prodVariants, setProdVariants] = useState<VariantDraft[]>([
    { id: null, size: 'قياسي', price: '50', cost_price: '' },
  ]);
  const [deleteProductTarget, setDeleteProductTarget] = useState<OwnerProduct | null>(null);

  // User modals
  const [userDialogOpen, setUserDialogOpen] = useState(false);
  const [editingUser, setEditingUser] = useState<OwnerUser | null>(null);
  const [usrUsername, setUsrUsername] = useState('');
  const [usrPassword, setUsrPassword] = useState('');
  const [usrName, setUsrName] = useState('');
  const [usrEmail, setUsrEmail] = useState('');
  const [usrPhone, setUsrPhone] = useState('');
  const [usrRole, setUsrRole] = useState<UserRole>('branch_manager');
  const [usrBranchId, setUsrBranchId] = useState<string>('');
  const [resetUserTarget, setResetUserTarget] = useState<OwnerUser | null>(null);
  const [resetUserPassword, setResetUserPassword] = useState('');
  const [deleteUserTarget, setDeleteUserTarget] = useState<OwnerUser | null>(null);

  // Currency modal
  const [curDialogOpen, setCurDialogOpen] = useState(false);
  const [editingCurrency, setEditingCurrency] = useState<CurrencyRecord | null>(null);
  const [curName, setCurName] = useState('');
  const [curCode, setCurCode] = useState('');
  const [curSymbol, setCurSymbol] = useState('');
  const [curRate, setCurRate] = useState('1.0000');

  const [submitting, setSubmitting] = useState(false);
  const [backupBusyId, setBackupBusyId] = useState<number | null>(null);

  const loadData = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      if (tab === 'overview') {
        const [ov, br] = await Promise.all([
          apiClient.getOwnerOverview(selectedBranchId),
          apiClient.getOwnerBranches(),
        ]);
        setOverview(ov);
        setBranches(br);
      } else if (tab === 'branches') {
        const [br, us] = await Promise.all([
          apiClient.getOwnerBranches(),
          apiClient.getOwnerUsers(null),
        ]);
        setBranches(br);
        setUsers(us);
      } else if (tab === 'catalog') {
        const [cat, br] = await Promise.all([
          apiClient.getOwnerCatalog(),
          apiClient.getOwnerBranches(),
        ]);
        setCatalog(cat);
        setBranches(br);
      } else if (tab === 'reports') {
        const [rep, br] = await Promise.all([
          apiClient.getOwnerFinancialReport({
            startDate,
            endDate,
            branchId: selectedBranchId,
          }),
          apiClient.getOwnerBranches(),
        ]);
        setReport(rep);
        setBranches(br);
      } else if (tab === 'users') {
        const [us, br] = await Promise.all([
          apiClient.getOwnerUsers(selectedBranchId),
          apiClient.getOwnerBranches(),
        ]);
        setUsers(us);
        setBranches(br);
      } else if (tab === 'settings') {
        const [cfg, cur, bks, logs] = await Promise.all([
          apiClient.getOwnerSettings(),
          apiClient.getOwnerCurrencies(),
          apiClient.getOwnerBackups(),
          apiClient.getOwnerActivityLog(40),
        ]);
        setSettings(cfg);
        setCurrencies(cur);
        setBackups(bks);
        setActivityLogs(logs);
      }
    } catch (err) {
      setError(
        err instanceof ApiError
          ? err.message
          : t('تعذر تحميل بيانات لوحة المالك', 'Failed to load owner workspace'),
      );
    } finally {
      setLoading(false);
    }
  }, [tab, selectedBranchId, startDate, endDate, t]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const includeSettingsFormRef = useRef(false);

  const refreshSettingsLive = useCallback(async (includeSettingsForm: boolean) => {
    try {
      const [cfg, cur, bks, logs] = await Promise.all([
        includeSettingsForm ? apiClient.getOwnerSettings() : Promise.resolve(null),
        apiClient.getOwnerCurrencies(),
        apiClient.getOwnerBackups(),
        apiClient.getOwnerActivityLog(40),
      ]);
      if (cfg) setSettings(cfg);
      setCurrencies(cur);
      setBackups(bks);
      setActivityLogs(logs);
    } catch {
      // ignore transient live sync errors
    }
  }, []);

  const wsState = useRealtimeReload(
    (ev) => {
      const matchesBranch =
        ev.branch_id === 0 || selectedBranchId === null || ev.branch_id === selectedBranchId;
      if (!matchesBranch) return false;

      if (ev.event === 'settings_updated') {
        includeSettingsFormRef.current = true;
      }

      if (tab === 'overview') {
        return (
          ev.event === 'order_created' ||
          ev.event === 'order_status_changed' ||
          ev.event === 'order_paid' ||
          ev.event === 'order_cancelled' ||
          ev.event === 'invoice_cancelled' ||
          ev.event === 'branch_updated' ||
          ev.event === 'catalog_updated' ||
          ev.event === 'user_updated' ||
          ev.event === 'staff_updated' ||
          ev.event === 'inventory_updated' ||
          ev.event === 'availability_updated' ||
          ev.event === 'settings_updated' ||
          ev.event === 'currency_updated' ||
          ev.event === 'table_updated'
        );
      }
      if (tab === 'branches') {
        return (
          ev.event === 'branch_updated' ||
          ev.event === 'user_updated' ||
          ev.event === 'staff_updated' ||
          ev.event === 'table_updated' ||
          ev.event === 'order_paid' ||
          ev.event === 'invoice_cancelled'
        );
      }
      if (tab === 'catalog') {
        return (
          ev.event === 'catalog_updated' ||
          ev.event === 'availability_updated' ||
          ev.event === 'branch_updated' ||
          ev.event === 'currency_updated'
        );
      }
      if (tab === 'reports') {
        return (
          ev.event === 'order_paid' ||
          ev.event === 'order_cancelled' ||
          ev.event === 'invoice_cancelled' ||
          ev.event === 'branch_updated' ||
          ev.event === 'currency_updated'
        );
      }
      if (tab === 'users') {
        return (
          ev.event === 'user_updated' ||
          ev.event === 'staff_updated' ||
          ev.event === 'profile_updated' ||
          ev.event === 'branch_updated'
        );
      }
      if (tab === 'settings') {
        return (
          ev.event === 'settings_updated' ||
          ev.event === 'currency_updated' ||
          ev.event === 'backup_updated' ||
          ev.event === 'branch_updated' ||
          ev.event === 'user_updated' ||
          ev.event === 'catalog_updated' ||
          ev.event === 'order_created' ||
          ev.event === 'order_paid' ||
          ev.event === 'order_cancelled' ||
          ev.event === 'invoice_cancelled' ||
          ev.event === 'updater_updated' ||
          ev.event === 'profile_updated'
        );
      }
      return false;
    },
    () => {
      if (tab === 'settings') {
        const withForm = includeSettingsFormRef.current;
        includeSettingsFormRef.current = false;
        void refreshSettingsLive(withForm);
        return;
      }
      void loadData();
      if (tab === 'branches' && branchDetailsOpen && branchDetails) {
        void apiClient.getOwnerBranchDetails(branchDetails.branch.id).then(setBranchDetails).catch(() => {});
      }
    },
    150,
  );

  const maxDailySales = useMemo(() => {
    const pts = overview?.sales_last_7_days ?? [];
    let max = 1;
    for (const p of pts) {
      max = Math.max(max, Number(p.current_sales) || 0, Number(p.previous_sales) || 0);
    }
    return max;
  }, [overview]);

  const filteredProducts = useMemo(() => {
    const prods = catalog?.products ?? [];
    const q = catalogSearch.trim().toLowerCase();
    if (!q) return prods;
    return prods.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        (p.category_name ?? '').toLowerCase().includes(q) ||
        p.variants.some((v) => v.size.toLowerCase().includes(q)),
    );
  }, [catalog, catalogSearch]);

  const filteredUsers = useMemo(() => {
    const q = usersSearch.trim().toLowerCase();
    if (!q) return users;
    return users.filter(
      (u) =>
        u.name.toLowerCase().includes(q) ||
        u.username.toLowerCase().includes(q) ||
        u.email.toLowerCase().includes(q) ||
        (u.branch_name ?? '').toLowerCase().includes(q),
    );
  }, [users, usersSearch]);

  // ---------- Branch handlers ----------
  function openCreateBranch() {
    setEditingBranch(null);
    setBrName('');
    setBrAddress('');
    setBrPhone('');
    setBrManagerId('');
    setBranchDialogOpen(true);
  }

  function openEditBranch(b: OwnerBranch) {
    setEditingBranch(b);
    setBrName(b.name);
    setBrAddress(b.address);
    setBrPhone(b.phone ?? '');
    setBrManagerId(b.manager_id ? String(b.manager_id) : '');
    setBranchDialogOpen(true);
  }

  async function handleSaveBranch(e: React.FormEvent) {
    e.preventDefault();
    setSubmitting(true);
    try {
      const payload = {
        name: brName.trim(),
        address: brAddress.trim(),
        phone: brPhone.trim() || undefined,
        manager_id: brManagerId ? Number(brManagerId) : null,
      };
      if (editingBranch) {
        await apiClient.updateOwnerBranch(editingBranch.id, payload);
        pushToast(t('تم تحديث بيانات الفرع', 'Branch updated'), 'good');
      } else {
        await apiClient.createOwnerBranch(payload);
        pushToast(t('تم إنشاء الفرع بنجاح', 'Branch created'), 'good');
      }
      setBranchDialogOpen(false);
      onBranchesUpdated?.();
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحفظ', 'Save failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleDeleteBranch() {
    if (!deleteBranchTarget) return;
    setSubmitting(true);
    try {
      await apiClient.deleteOwnerBranch(deleteBranchTarget.id);
      pushToast(t('تم حذف الفرع', 'Branch removed'), 'good');
      setDeleteBranchTarget(null);
      onBranchesUpdated?.();
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحذف', 'Delete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  // ---------- Category handlers ----------
  function openCreateCategory() {
    setEditingCategory(null);
    setCatName('');
    setCatNameAr('');
    setCatNameEn('');
    setCatDesc('');
    setCatAvail(true);
    setCatBranchIds([]);
    setCatDialogOpen(true);
  }

  function openEditCategory(c: OwnerCategory) {
    setEditingCategory(c);
    setCatName(c.name);
    setCatNameAr(c.name_ar ?? '');
    setCatNameEn(c.name_en ?? '');
    setCatDesc(c.description ?? '');
    setCatAvail(c.availability);
    setCatBranchIds(c.branch_ids);
    setCatDialogOpen(true);
  }

  async function handleSaveCategory(e: React.FormEvent) {
    e.preventDefault();
    setSubmitting(true);
    try {
      const payload = {
        name: catName.trim(),
        name_ar: catNameAr.trim() || undefined,
        name_en: catNameEn.trim() || undefined,
        description: catDesc.trim() || undefined,
        availability: catAvail,
        branch_ids: catBranchIds,
      };
      if (editingCategory) {
        await apiClient.updateOwnerCategory(editingCategory.id, payload);
        pushToast(t('تم تحديث الفئة', 'Category updated'), 'good');
      } else {
        await apiClient.createOwnerCategory(payload);
        pushToast(t('تمت إضافة الفئة', 'Category created'), 'good');
      }
      setCatDialogOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحفظ', 'Save failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleDeleteCategory() {
    if (!deleteCategoryTarget) return;
    setSubmitting(true);
    try {
      await apiClient.deleteOwnerCategory(deleteCategoryTarget.id);
      pushToast(t('تم حذف الفئة', 'Category deleted'), 'good');
      setDeleteCategoryTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحذف', 'Delete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  // ---------- Product handlers ----------
  function openCreateProduct() {
    setEditingProduct(null);
    setProdName('');
    setProdDesc('');
    setProdCatId(catalog?.categories[0] ? String(catalog.categories[0].id) : '');
    setProdPrice('50');
    setProdCost('');
    setProdAvail(true);
    setProdRequiresBarista(true);
    setProdBranchIds([]);
    setProdVariants([{ id: null, size: 'قياسي', price: '50', cost_price: '' }]);
    setProdDialogOpen(true);
  }

  function openEditProduct(p: OwnerProduct) {
    setEditingProduct(p);
    setProdName(p.name);
    setProdDesc(p.description ?? '');
    setProdCatId(p.category_id ? String(p.category_id) : '');
    setProdPrice(p.price);
    setProdCost(p.cost_price ?? '');
    setProdAvail(p.availability);
    setProdRequiresBarista(p.requires_barista ?? true);
    setProdBranchIds(p.branch_ids);
    setProdVariants(
      p.variants.length > 0
        ? p.variants.map((v) => ({
            id: v.id,
            size: v.size,
            price: v.price,
            cost_price: v.cost_price ?? '',
          }))
        : [{ id: null, size: 'قياسي', price: p.price, cost_price: p.cost_price ?? '' }],
    );
    setProdDialogOpen(true);
  }

  async function handleSaveProduct(e: React.FormEvent) {
    e.preventDefault();
    setSubmitting(true);
    try {
      const variantsPayload = prodVariants.map((v) => ({
        id: v.id,
        size: v.size.trim(),
        price: v.price.trim() || '0',
        cost_price: v.cost_price.trim() ? v.cost_price.trim() : null,
      }));
      const payload = {
        name: prodName.trim(),
        description: prodDesc.trim() || undefined,
        category_id: prodCatId ? Number(prodCatId) : null,
        price: variantsPayload[0]?.price ?? (prodPrice.trim() || '0'),
        cost_price: variantsPayload[0]?.cost_price ?? (prodCost.trim() || null),
        use_variants: variantsPayload.length > 1,
        availability: prodAvail,
        requires_barista: prodRequiresBarista,
        branch_ids: prodBranchIds,
        variants: variantsPayload,
      };
      if (editingProduct) {
        await apiClient.updateOwnerProduct(editingProduct.id, payload);
        pushToast(t('تم تحديث الصنف المركزي', 'Product updated'), 'good');
      } else {
        await apiClient.createOwnerProduct(payload);
        pushToast(t('تمت إضافة الصنف المركزي', 'Product created'), 'good');
      }
      setProdDialogOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحفظ', 'Save failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleDeleteProduct() {
    if (!deleteProductTarget) return;
    setSubmitting(true);
    try {
      await apiClient.deleteOwnerProduct(deleteProductTarget.id);
      pushToast(t('تم حذف الصنف', 'Product deleted'), 'good');
      setDeleteProductTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحذف', 'Delete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  // ---------- User handlers ----------
  function openCreateUser() {
    setEditingUser(null);
    setUsrUsername('');
    setUsrPassword('');
    setUsrName('');
    setUsrEmail('');
    setUsrPhone('');
    setUsrRole('branch_manager');
    setUsrBranchId(branches[0] ? String(branches[0].id) : '');
    setUserDialogOpen(true);
  }

  function openEditUser(u: OwnerUser) {
    setEditingUser(u);
    setUsrName(u.name);
    setUsrEmail(u.email);
    setUsrPhone(u.phone ?? '');
    setUsrRole(u.role);
    setUsrBranchId(u.branch_id ? String(u.branch_id) : '');
    setUserDialogOpen(true);
  }

  async function handleSaveUser(e: React.FormEvent) {
    e.preventDefault();
    setSubmitting(true);
    try {
      const branchVal = usrBranchId ? Number(usrBranchId) : null;
      if (editingUser) {
        await apiClient.updateOwnerUser(editingUser.id, {
          name: usrName.trim(),
          email: usrEmail.trim() || undefined,
          phone: usrPhone.trim() || undefined,
          role: usrRole,
          branch_id: branchVal,
        });
        pushToast(t('تم تحديث بيانات المستخدم', 'User updated'), 'good');
      } else {
        await apiClient.createOwnerUser({
          username: usrUsername.trim(),
          password: usrPassword,
          name: usrName.trim(),
          email: usrEmail.trim() || undefined,
          phone: usrPhone.trim() || undefined,
          role: usrRole,
          branch_id: branchVal,
        });
        pushToast(t('تم إنشاء حساب المستخدم', 'User created'), 'good');
      }
      setUserDialogOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحفظ', 'Save failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleResetPassword(e: React.FormEvent) {
    e.preventDefault();
    if (!resetUserTarget) return;
    setSubmitting(true);
    try {
      await apiClient.resetOwnerUserPassword(resetUserTarget.id, resetUserPassword);
      pushToast(t('تم تغيير كلمة المرور وسحب الجلسات', 'Password reset & sessions revoked'), 'good');
      setResetUserTarget(null);
      setResetUserPassword('');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التحديث', 'Reset failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleDeleteUser() {
    if (!deleteUserTarget) return;
    setSubmitting(true);
    try {
      await apiClient.deleteOwnerUser(deleteUserTarget.id);
      pushToast(t('تم حذف المستخدم', 'User removed'), 'good');
      setDeleteUserTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحذف', 'Delete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  // ---------- Settings, Currency & Backup handlers ----------
  async function handleSaveSettings(e: React.FormEvent) {
    e.preventDefault();
    if (!settings) return;
    setSubmitting(true);
    try {
      const updated = await apiClient.updateOwnerSettings(settings);
      setSettings(updated);
      pushToast(t('تم حفظ الإعدادات العامة للنظام', 'System settings saved'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحفظ', 'Save failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function openBranchDetailsModal(branchIdToView: number) {
    setBranchDetailsOpen(true);
    setBranchDetailsLoading(true);
    setBranchDetails(null);
    try {
      const data = await apiClient.getOwnerBranchDetails(branchIdToView);
      setBranchDetails(data);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل تفاصيل الفرع', 'Failed to load branch details'), 'bad');
      setBranchDetailsOpen(false);
    } finally {
      setBranchDetailsLoading(false);
    }
  }

  function handleLogoFileChange(file: File | undefined) {
    if (!file || !settings) return;
    if (file.size > 300 * 1024) {
      pushToast(t('الحد الأقصى لحجم الشعار 300 كيلوبايت', 'Logo file size limit is 300 KB'), 'warn');
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        setSettings((prev) => (prev ? { ...prev, cafe_logo: reader.result as string } : prev));
      }
    };
    reader.readAsDataURL(file);
  }

  function openCurrencyModal(c: CurrencyRecord | null) {
    setEditingCurrency(c);
    setCurName(c?.name ?? '');
    setCurCode(c?.code ?? '');
    setCurSymbol(c?.symbol ?? '');
    setCurRate(c?.exchange_rate ?? '1.0000');
    setCurDialogOpen(true);
  }

  async function handleSaveCurrency(e: React.FormEvent) {
    e.preventDefault();
    setSubmitting(true);
    try {
      await apiClient.upsertOwnerCurrency({
        id: editingCurrency?.id ?? null,
        name: curName.trim(),
        code: curCode.trim().toUpperCase(),
        symbol: curSymbol.trim(),
        exchange_rate: curRate.trim(),
      });
      pushToast(t('تم حفظ العملة بنجاح', 'Currency saved'), 'good');
      setCurDialogOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ العملة', 'Save failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleSetDefaultCurrency(id: number) {
    setSubmitting(true);
    try {
      await apiClient.setDefaultOwnerCurrency(id);
      pushToast(t('تم تحديث العملة الافتراضية', 'Default currency updated'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التحديث', 'Failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleDeleteCurrency(id: number) {
    setSubmitting(true);
    try {
      await apiClient.deleteOwnerCurrency(id);
      pushToast(t('تم حذف العملة', 'Currency deleted'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحذف', 'Delete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleCreateBackup() {
    setSubmitting(true);
    try {
      await apiClient.createOwnerBackup();
      pushToast(
        t('تم إنشاء نسخة احتياطية مشفرة AES-256-GCM بنجاح', 'Encrypted backup created'),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إنشاء النسخة', 'Backup failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleVerifyBackup(id: number) {
    setBackupBusyId(id);
    try {
      const res = await apiClient.verifyOwnerBackup(id);
      pushToast(res.message, res.valid ? 'good' : 'bad');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل الفحص', 'Verify failed'), 'bad');
    } finally {
      setBackupBusyId(null);
    }
  }

  async function handleDownloadBackup(b: BackupRecord) {
    setBackupBusyId(b.id);
    try {
      await apiClient.downloadOwnerBackup(b.id, b.filename);
      pushToast(t('بدأ تنزيل النسخة المشفرة', 'Download started'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التنزيل', 'Download failed'), 'bad');
    } finally {
      setBackupBusyId(null);
    }
  }

  async function handleDeleteBackup(id: number) {
    setBackupBusyId(id);
    try {
      await apiClient.deleteOwnerBackup(id);
      pushToast(t('تم حذف النسخة الاحتياطية', 'Backup deleted'), 'good');
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحذف', 'Delete failed'), 'bad');
    } finally {
      setBackupBusyId(null);
    }
  }

  async function handleExportCsv() {
    try {
      await apiClient.downloadOwnerReportCsv({
        startDate,
        endDate,
        branchId: selectedBranchId,
      });
      pushToast(t('تم تصدير التقرير المالي CSV بنجاح', 'Financial CSV exported'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التصدير', 'Export failed'), 'bad');
    }
  }

  // Columns definitions
  const sym = overview?.currency_symbol ?? report?.currency_symbol ?? 'ج.م';

  const recentOrderCols: TableColumn<OwnerRecentOrder>[] = [
    { key: 'id', header: '#', numeric: true, render: (r) => `#${r.daily_order_number ?? r.id}` },
    { key: 'br', header: t('الفرع', 'Branch'), render: (r) => r.branch_name },
    { key: 'ch', header: t('القناة', 'Channel'), render: (r) => r.order_type },
    {
      key: 'amt',
      header: t('الإجمالي', 'Total'),
      numeric: true,
      render: (r) => moneyFmt(r.amount, sym),
    },
    {
      key: 'st',
      header: t('الحالة', 'Status'),
      render: (r) => (
        <Badge tone={r.status === 'completed' ? 'good' : r.status === 'cancelled' ? 'bad' : 'warn'}>
          {r.status}
        </Badge>
      ),
    },
    {
      key: 'ts',
      header: t('التوقيت', 'Time'),
      numeric: true,
      render: (r) => formatDateTime(r.created_at),
    },
  ];

  const branchCols: TableColumn<OwnerBranch>[] = [
    {
      key: 'name',
      header: t('الفرع', 'Branch'),
      render: (b) => (
        <div>
          <strong>{b.name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {b.address}
          </div>
        </div>
      ),
    },
    { key: 'mgr', header: t('المدير', 'Manager'), render: (b) => b.manager_name ?? '—' },
    { key: 'users', header: t('الموظفون', 'Staff'), numeric: true, render: (b) => b.users_count },
    { key: 'tables', header: t('الطاولات', 'Tables'), numeric: true, render: (b) => b.tables_count },
    {
      key: 'sales',
      header: t('مبيعات اليوم', 'Today Sales'),
      numeric: true,
      render: (b) => moneyFmt(b.sales_today, sym),
    },
    {
      key: 'act',
      header: t('الإجراءات', 'Actions'),
      render: (b) => (
        <div className="own-row-actions">
          <Button size="compact" variant="secondary" onClick={() => void openBranchDetailsModal(b.id)}>
            {t('التفاصيل', 'Details')}
          </Button>
          <Button size="compact" variant="secondary" onClick={() => openEditBranch(b)}>
            {t('تعديل', 'Edit')}
          </Button>
          <Button size="compact" variant="danger" icon="trash" onClick={() => setDeleteBranchTarget(b)}>
            {t('حذف', 'Delete')}
          </Button>
        </div>
      ),
    },
  ];

  const categoryCols: TableColumn<OwnerCategory>[] = [
    {
      key: 'name',
      header: t('الفئة', 'Category'),
      render: (c) => (
        <div>
          <strong>{isAr ? c.name_ar || c.name : c.name_en || c.name}</strong>
          <div className="ids-mono ids-muted" style={{ fontSize: 11 }}>
            {c.name}
          </div>
        </div>
      ),
    },
    {
      key: 'cnt',
      header: t('الأصناف', 'Products'),
      numeric: true,
      render: (c) => (
        <Badge tone={c.product_count > 0 ? 'neutral' : 'warn'} mono>
          {c.product_count}
        </Badge>
      ),
    },
    {
      key: 'br',
      header: t('نطاق الفروع', 'Branch Scope'),
      render: (c) =>
        c.branch_ids.length === 0 ? (
          <Badge tone="info">{t('كل الفروع', 'All Branches')}</Badge>
        ) : (
          <Badge tone="neutral">{`${c.branch_ids.length} ${t('فروع', 'branches')}`}</Badge>
        ),
    },
    {
      key: 'av',
      header: t('الحالة', 'Status'),
      render: (c) => (
        <Badge tone={c.availability ? 'good' : 'bad'}>
          {c.availability ? t('نشط', 'Active') : t('معطل', 'Disabled')}
        </Badge>
      ),
    },
    {
      key: 'act',
      header: t('إجراء', 'Actions'),
      render: (c) => (
        <div className="own-row-actions">
          <Button size="compact" variant="secondary" onClick={() => openEditCategory(c)}>
            {t('تعديل', 'Edit')}
          </Button>
          <Button
            size="compact"
            variant="danger"
            icon="trash"
            onClick={() => setDeleteCategoryTarget(c)}
          >
            {t('حذف', 'Delete')}
          </Button>
        </div>
      ),
    },
  ];

  const productCols: TableColumn<OwnerProduct>[] = [
    {
      key: 'name',
      header: t('الصنف', 'Product'),
      render: (p) => (
        <div>
          <strong>{p.name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {p.category_name ?? '—'}
          </div>
        </div>
      ),
    },
    {
      key: 'price',
      header: t('السعر / الأحجام', 'Price & Variants'),
      render: (p) => (
        <div className="ids-num" style={{ fontSize: 12 }}>
          {p.variants.map((v) => `${v.size}: ${v.price}`).join(' · ') || p.price}
        </div>
      ),
    },
    {
      key: 'br',
      header: t('الفروع', 'Scope'),
      render: (p) =>
        p.branch_ids.length === 0 ? t('الكل', 'All') : `${p.branch_ids.length} ${t('فرع', 'br')}`,
    },
    {
      key: 'av',
      header: t('التوفر', 'Status'),
      render: (p) => (
        <Badge tone={p.availability ? 'good' : 'bad'}>
          {p.availability ? t('مفعل', 'Active') : t('موقوف', 'Disabled')}
        </Badge>
      ),
    },
    {
      key: 'act',
      header: t('إجراء', 'Actions'),
      render: (p) => (
        <div className="own-row-actions">
          <Button size="compact" variant="secondary" onClick={() => openEditProduct(p)}>
            {t('تعديل', 'Edit')}
          </Button>
          <Button
            size="compact"
            variant="danger"
            icon="trash"
            onClick={() => setDeleteProductTarget(p)}
          >
            {t('حذف', 'Delete')}
          </Button>
        </div>
      ),
    },
  ];

  const userCols: TableColumn<OwnerUser>[] = [
    {
      key: 'name',
      header: t('المستخدم', 'User'),
      render: (u) => (
        <div>
          <strong>{u.name}</strong>
          <div className="ids-mono ids-muted" style={{ fontSize: 12 }}>
            @{u.username}
          </div>
        </div>
      ),
    },
    { key: 'role', header: t('الدور', 'Role'), render: (u) => <Badge tone="accent">{roleLabel(u.role)}</Badge> },
    {
      key: 'br',
      header: t('الفرع', 'Branch'),
      render: (u) => u.branch_name ?? t('إدارة عامة', 'All Branches'),
    },
    {
      key: 'sess',
      header: t('الجلسات', 'Sessions'),
      render: (u) => (
        <Badge tone={u.active_sessions > 0 ? 'good' : 'neutral'}>
          {u.active_sessions > 0 ? t(`متصل (${u.active_sessions})`, `Online (${u.active_sessions})`) : t('غير متصل', 'Offline')}
        </Badge>
      ),
    },
    {
      key: 'act',
      header: t('الإجراءات', 'Actions'),
      render: (u) => (
        <div className="own-row-actions">
          <Button size="compact" variant="secondary" onClick={() => openEditUser(u)}>
            {t('تعديل', 'Edit')}
          </Button>
          <Button
            size="compact"
            variant="secondary"
            icon="key"
            onClick={() => {
              setResetUserTarget(u);
              setResetUserPassword('');
            }}
          >
            {t('كلمة المرور', 'Password')}
          </Button>
          {u.id !== currentUserId && (
            <Button size="compact" variant="danger" icon="trash" onClick={() => setDeleteUserTarget(u)}>
              {t('حذف', 'Delete')}
            </Button>
          )}
        </div>
      ),
    },
  ];

  const dailyCols: TableColumn<FinancialDailyRow>[] = [
    { key: 'date', header: t('التاريخ', 'Date'), numeric: true, render: (r) => r.date },
    { key: 'cnt', header: t('الفواتير', 'Invoices'), numeric: true, render: (r) => r.invoices_count },
    { key: 'disc', header: t('الخصم', 'Discounts'), numeric: true, render: (r) => moneyFmt(r.discounts, sym) },
    { key: 'tax', header: t('الضريبة', 'Tax'), numeric: true, render: (r) => moneyFmt(r.tax_amount, sym) },
    { key: 'net', header: t('الصافي', 'Net Sales'), numeric: true, render: (r) => moneyFmt(r.net_sales, sym) },
  ];

  const topProdCols: TableColumn<TopProductReportRow>[] = [
    { key: 'name', header: t('الصنف', 'Product'), render: (r) => r.product_name },
    { key: 'qty', header: t('الكمية', 'Units'), numeric: true, render: (r) => r.units_sold },
    { key: 'rev', header: t('الإيراد', 'Revenue'), numeric: true, render: (r) => moneyFmt(r.revenue, sym) },
  ];

  const staffPerfCols: TableColumn<StaffReportRow>[] = [
    { key: 'name', header: t('الموظف', 'Staff'), render: (r) => r.user_name },
    { key: 'cnt', header: t('الفواتير', 'Invoices'), numeric: true, render: (r) => r.invoices_count },
    { key: 'tot', header: t('المبيعات', 'Sales'), numeric: true, render: (r) => moneyFmt(r.total_sales, sym) },
  ];

  const branchReportCols: TableColumn<BranchPerformanceRow>[] = [
    { key: 'br', header: t('الفرع', 'Branch'), render: (r) => r.branch_name },
    { key: 'cnt', header: t('الفواتير', 'Invoices'), numeric: true, render: (r) => r.orders_count },
    { key: 'tot', header: t('المبيعات', 'Sales'), numeric: true, render: (r) => moneyFmt(r.sales_30d, sym) },
    { key: 'sh', header: t('النسبة %', 'Share'), numeric: true, render: (r) => `${r.share_percent}%` },
  ];

  const currencyCols: TableColumn<CurrencyRecord>[] = [
    { key: 'name', header: t('العملة', 'Currency'), render: (c) => `${c.name} (${c.code})` },
    { key: 'sym', header: t('الرمز', 'Symbol'), render: (c) => c.symbol },
    { key: 'rate', header: t('سعر الصرف', 'Rate'), numeric: true, render: (c) => c.exchange_rate },
    {
      key: 'def',
      header: t('الحالة', 'Default'),
      render: (c) => (c.is_default ? <Badge tone="good">{t('افتراضية', 'Default')}</Badge> : '—'),
    },
    {
      key: 'act',
      header: t('إجراء', 'Actions'),
      render: (c) => (
        <div className="own-row-actions">
          <Button size="compact" variant="secondary" onClick={() => openCurrencyModal(c)}>
            {t('تعديل', 'Edit')}
          </Button>
          {!c.is_default && (
            <>
              <Button
                size="compact"
                variant="secondary"
                onClick={() => void handleSetDefaultCurrency(c.id)}
              >
                {t('تعيين كافتراضية', 'Set Default')}
              </Button>
              <Button
                size="compact"
                variant="danger"
                icon="trash"
                onClick={() => void handleDeleteCurrency(c.id)}
              >
                {t('حذف', 'Delete')}
              </Button>
            </>
          )}
        </div>
      ),
    },
  ];

  const backupCols: TableColumn<BackupRecord>[] = [
    {
      key: 'file',
      header: t('ملف النسخة الاحتياطية', 'Backup File'),
      render: (b) => (
        <div>
          <span className="ids-mono">{b.filename}</span>
          <div className="ids-mono ids-muted" style={{ fontSize: 11 }}>
            SHA-256: {b.checksum_sha256.slice(0, 16)}...
          </div>
        </div>
      ),
    },
    { key: 'sz', header: t('الحجم', 'Size'), numeric: true, render: (b) => formatBytes(b.size_bytes) },
    { key: 'by', header: t('بواسطة', 'Created By'), render: (b) => b.created_by_name ?? '—' },
    {
      key: 'dt',
      header: t('التاريخ', 'Created At'),
      numeric: true,
      render: (b) => formatDateTime(b.created_at),
    },
    {
      key: 'act',
      header: t('التحقق والتنزيل', 'Actions'),
      render: (b) => (
        <div className="own-row-actions">
          <Button
            size="compact"
            variant="secondary"
            icon="shield"
            loading={backupBusyId === b.id}
            onClick={() => void handleVerifyBackup(b.id)}
          >
            {t('فحص السلامة', 'Verify')}
          </Button>
          <Button
            size="compact"
            variant="secondary"
            loading={backupBusyId === b.id}
            onClick={() => void handleDownloadBackup(b)}
          >
            {t('تنزيل .injzbk', 'Download')}
          </Button>
          <Button
            size="compact"
            variant="danger"
            icon="trash"
            loading={backupBusyId === b.id}
            onClick={() => void handleDeleteBackup(b.id)}
          >
            {t('حذف', 'Delete')}
          </Button>
        </div>
      ),
    },
  ];

  const logCols: TableColumn<ActivityLogRecord>[] = [
    { key: 'dt', header: t('الوقت', 'Time'), numeric: true, render: (l) => formatDateTime(l.created_at) },
    { key: 'u', header: t('المستخدم', 'User'), render: (l) => l.user_name },
    { key: 'a', header: t('العملية', 'Action'), render: (l) => l.action },
    { key: 'd', header: t('التفاصيل', 'Details'), render: (l) => l.details ?? '—' },
  ];

  const roleOptions: Array<{ value: UserRole; label: string }> = [
    { value: 'branch_manager', label: roleLabel('branch_manager') },
    { value: 'cashier', label: roleLabel('cashier') },
    { value: 'waiter', label: roleLabel('waiter') },
    { value: 'employee', label: roleLabel('employee') },
    { value: 'owner', label: roleLabel('owner') },
  ];

  const managerSelectOptions = [
    { value: '', label: t('بدون مدير محدد', 'Unassigned') },
    ...users.map((u) => ({ value: String(u.id), label: `${u.name} (@${u.username})` })),
  ];

  function toggleBranchSelection(list: number[], id: number, setter: (v: number[]) => void) {
    if (list.includes(id)) {
      setter(list.filter((x) => x !== id));
    } else {
      setter([...list, id]);
    }
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div className="own-head-bar">
        <div>
          <div className="ids-eyebrow">INDUSTRIAL PRO · {t('لوحة المالك', 'OWNER OPERATIONS')}</div>
          <h1 style={{ margin: '4px 0', fontSize: 26 }}>
            {tab === 'branches'
              ? t('إدارة الفروع', 'Multi-Branch Network')
              : tab === 'catalog'
                ? t('القائمة والفئات المركزية', 'Central Menu Catalog')
                : tab === 'reports'
                  ? t('التقارير والتحليلات المالية', 'Financial Reports & Export')
                  : tab === 'users'
                    ? t('المستخدمون عبر جميع الفروع', 'All-Branches Users')
                    : tab === 'settings'
                      ? t('الإعدادات، العملات، والنسخ المشفر', 'Settings, Currencies & Encrypted Backups')
                      : t('النظرة العامة للمشروع', 'Business Overview')}
          </h1>
          <p className="ids-muted" style={{ margin: 0 }}>
            {selectedBranchId
              ? t(`التصفية على الفرع رقم #${selectedBranchId}`, `Filtered to Branch #${selectedBranchId}`)
              : t('عرض موحد عبر جميع الفروع النشطة', 'Consolidated view across all branches')}
          </p>
        </div>

        <div className="own-head-actions">
          {tab === 'overview' && (
            <Badge tone={wsState === 'live' ? 'good' : 'warn'}>
              {wsState === 'live' ? t('بث لحظي', 'LIVE') : t('مزامنة', 'SYNC')}
            </Badge>
          )}
          {tab === 'branches' && (
            <Button variant="primary" icon="plus" onClick={openCreateBranch}>
              {t('فرع جديد', 'New Branch')}
            </Button>
          )}
          {tab === 'catalog' && (
            <>
              <Button variant="secondary" icon="plus" onClick={openCreateCategory}>
                {t('فئة جديدة', 'New Category')}
              </Button>
              <Button variant="primary" icon="plus" onClick={openCreateProduct}>
                {t('صنف جديد', 'New Product')}
              </Button>
            </>
          )}
          {tab === 'reports' && (
            <Button variant="primary" icon="orders" onClick={() => void handleExportCsv()}>
              {t('تصدير CSV', 'Export CSV')}
            </Button>
          )}
          {tab === 'users' && (
            <Button variant="primary" icon="plus" onClick={openCreateUser}>
              {t('إضافة مستخدم', 'New User')}
            </Button>
          )}
          {tab === 'settings' && (
            <Button variant="primary" icon="shield" loading={submitting} onClick={() => void handleCreateBackup()}>
              {t('إنشاء نسخة مشفرة الآن', 'Create Encrypted Backup')}
            </Button>
          )}
          <Button variant="secondary" icon="refresh" loading={loading} onClick={() => void loadData()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      {error && <Alert tone="bad">{error}</Alert>}

      {tab === 'overview' && overview && (
        <>
          <div className="ids-stat-grid">
            <StatCard
              label={t('صافي مبيعات اليوم', 'Net Sales Today')}
              value={moneyFmt(overview.net_sales_today, overview.currency_symbol)}
              hint={t(
                `30 يوم: ${moneyFmt(overview.net_sales_30d, overview.currency_symbol)}`,
                `30d: ${moneyFmt(overview.net_sales_30d, overview.currency_symbol)}`,
              )}
              icon="orders"
              tone="good"
            />
            <StatCard
              label={t('الفواتير المدفوعة', 'Paid Orders')}
              value={<span className="ids-num">{overview.paid_orders_today}</span>}
              hint={t(`${overview.paid_orders_30d} خلال 30 يوماً`, `${overview.paid_orders_30d} in 30 days`)}
              icon="pos"
              tone="info"
            />
            <StatCard
              label={t('متوسط الفاتورة', 'Average Ticket')}
              value={moneyFmt(overview.average_ticket, overview.currency_symbol)}
              hint={t('متوسط 30 يوماً', '30-day average')}
              icon="all"
              tone="accent"
            />
            <StatCard
              label={t('الشبكة التشغيلية', 'Network Scope')}
              value={<span className="ids-num">{overview.active_branches}</span>}
              hint={t(
                `${overview.total_users} مستخدم · ${overview.total_products} صنف`,
                `${overview.total_users} users · ${overview.total_products} items`,
              )}
              icon="store"
            />
          </div>

          <div className="own-split">
            <Surface
              title={t('أداء المبيعات (آخر 7 أيام)', 'Sales Performance (7 Days)')}
              subtitle={t('مقارنة الأسبوع الحالي بالأسبوع السابق', 'Current 7 days vs prior 7 days')}
            >
              <div className="own-chart">
                <div className="own-bars">
                  {overview.sales_last_7_days.map((pt) => {
                    const curH = Math.max(4, Math.round(((Number(pt.current_sales) || 0) / maxDailySales) * 100));
                    const prevH = Math.max(4, Math.round(((Number(pt.previous_sales) || 0) / maxDailySales) * 100));
                    return (
                      <div key={pt.date} className="own-bar-col" title={`${pt.date}: ${pt.current_sales}`}>
                        <div className="own-bar-pair">
                          <div className="own-bar is-prev" style={{ height: `${prevH}%` }} />
                          <div className="own-bar" style={{ height: `${curH}%` }} />
                        </div>
                        <span className="own-bar-label ids-num">{formatDayShort(pt.date)}</span>
                      </div>
                    );
                  })}
                </div>
                <div className="own-legend">
                  <span>
                    <i style={{ background: 'var(--ids-accent)' }} />
                    {t('الفترة الحالية', 'Current period')}
                  </span>
                  <span>
                    <i style={{ background: '#42464f' }} />
                    {t('الأسبوع السابق', 'Previous period')}
                  </span>
                </div>
              </div>
            </Surface>

            <Surface
              title={t('ترتيب أداء الفروع', 'Branch Performance')}
              subtitle={t('إجمالي 30 يوماً وحصة كل فرع', '30-day revenue share')}
            >
              {overview.branch_performance.map((b) => (
                <div key={b.branch_id} className="own-branch-row">
                  <div style={{ flex: 1 }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8 }}>
                      <strong>{b.branch_name}</strong>
                      <span className="ids-muted ids-num">{b.share_percent}%</span>
                    </div>
                    <div className="own-progress">
                      <i style={{ width: `${Math.min(100, Number(b.share_percent) || 0)}%` }} />
                    </div>
                  </div>
                  <strong className="ids-num">{moneyFmt(b.sales_30d, overview.currency_symbol)}</strong>
                </div>
              ))}
            </Surface>
          </div>

          <Surface
            title={t('أحدث الطلبات عبر الشبكة', 'Recent Network Orders')}
            subtitle={t('آخر 10 طلبات في الفروع المحددة', 'Latest 10 non-deleted orders')}
            noPadding
          >
            <DataTable
              columns={recentOrderCols}
              rows={overview.recent_orders}
              rowKey={(r) => String(r.id)}
              loading={loading}
              emptyTitle={t('لا توجد طلبات مسجلة بعد', 'No orders yet')}
            />
          </Surface>
        </>
      )}

      {tab === 'branches' && (
        <Surface
          title={t('شبكة الفروع المسجلة', 'Registered Branches')}
          subtitle={t('إنشاء الفروع وتعيين المديرين ومتابعة المبيعات اليومية', 'Create branches, assign managers & monitor today sales')}
          noPadding
        >
          <DataTable
            columns={branchCols}
            rows={branches}
            rowKey={(b) => String(b.id)}
            loading={loading}
            emptyTitle={t('لا توجد فروع', 'No branches')}
          />
        </Surface>
      )}

      {tab === 'catalog' && catalog && (
        <>
          <Surface
            title={t('الفئات المركزية', 'Central Categories')}
            subtitle={t('تحديد الفروع التي تظهر بها كل فئة', 'Global categories and branch scoping')}
            noPadding
          >
            <DataTable
              columns={categoryCols}
              rows={catalog.categories}
              rowKey={(c) => String(c.id)}
              loading={loading}
              emptyTitle={t('لا توجد فئات', 'No categories')}
            />
          </Surface>

          <Surface
            title={t('الأصناف والأحجام المركزية', 'Central Products & Variants')}
            subtitle={t('إدارة الأسعار والتكلفة والأحجام عبر الفروع', 'Manage pricing, cost prices & sizes across branches')}
            noPadding
          >
            <div style={{ padding: '14px 16px', borderBottom: '1px solid var(--ids-border)' }}>
              <div style={{ maxWidth: 420 }}>
                <Input
                  label={t('بحث في القائمة المركزية', 'Search Central Catalog')}
                  placeholder={t('اسم الصنف أو الفئة أو الحجم...', 'Product, category, size...')}
                  leadingIcon="search"
                  value={catalogSearch}
                  onChange={(e) => setCatalogSearch(e.target.value)}
                />
              </div>
            </div>
            <DataTable
              columns={productCols}
              rows={filteredProducts}
              rowKey={(p) => String(p.id)}
              loading={loading}
              emptyTitle={t('لا توجد أصناف مطابقة', 'No matching products')}
            />
          </Surface>
        </>
      )}

      {tab === 'reports' && (
        <>
          <div className="own-filter-bar">
            <Input
              label={t('من تاريخ', 'Start Date')}
              type="date"
              value={startDate}
              onChange={(e) => setStartDate(e.target.value)}
            />
            <Input
              label={t('إلى تاريخ', 'End Date')}
              type="date"
              value={endDate}
              onChange={(e) => setEndDate(e.target.value)}
            />
            <Button variant="primary" icon="refresh" loading={loading} onClick={() => void loadData()}>
              {t('تطبيق الفلتر', 'Apply Filter')}
            </Button>
          </div>

          {report && (
            <>
              <div className="ids-stat-grid">
                <StatCard
                  label={t('صافي المبيعات', 'Net Sales')}
                  value={moneyFmt(report.net_sales, report.currency_symbol)}
                  hint={t(
                    `إجمالي قبل الخصم: ${moneyFmt(report.gross_sales, report.currency_symbol)}`,
                    `Gross: ${moneyFmt(report.gross_sales, report.currency_symbol)}`,
                  )}
                  icon="orders"
                  tone="good"
                />
                <StatCard
                  label={t('الربح التقديري والهامش', 'Est. Profit & Margin')}
                  value={moneyFmt(report.estimated_profit, report.currency_symbol)}
                  hint={t(`الهامش: ${report.profit_margin_pct}%`, `Margin: ${report.profit_margin_pct}%`)}
                  icon="all"
                  tone="accent"
                />
                <StatCard
                  label={t('الخصومات والضرائب', 'Discounts & Tax')}
                  value={moneyFmt(report.total_tax, report.currency_symbol)}
                  hint={t(
                    `خصم: ${moneyFmt(report.total_discounts, report.currency_symbol)}`,
                    `Discounts: ${moneyFmt(report.total_discounts, report.currency_symbol)}`,
                  )}
                  icon="cash"
                  tone="info"
                />
                <StatCard
                  label={t('عدد الفواتير', 'Completed Invoices')}
                  value={<span className="ids-num">{report.invoices_count}</span>}
                  hint={t(
                    `متوسط: ${moneyFmt(report.average_invoice, report.currency_symbol)} · ملغى: ${report.cancelled_orders_count}`,
                    `Avg: ${moneyFmt(report.average_invoice, report.currency_symbol)} · Cancelled: ${report.cancelled_orders_count}`,
                  )}
                  icon="pos"
                />
              </div>

              <div className="own-grid-2">
                <Surface title={t('توزيع وسائل الدفع', 'Payment Methods')} noPadding>
                  <DataTable
                    columns={[
                      { key: 'm', header: t('الوسيلة', 'Method'), render: (r) => r.payment_method },
                      { key: 'c', header: t('الفواتير', 'Count'), numeric: true, render: (r) => r.invoices_count },
                      { key: 'a', header: t('الإجمالي', 'Total'), numeric: true, render: (r) => moneyFmt(r.total_amount, sym) },
                    ]}
                    rows={report.payment_breakdown}
                    rowKey={(r) => r.payment_method}
                    emptyTitle={t('لا توجد مدفوعات بالفترة', 'No payments in period')}
                  />
                </Surface>

                <Surface title={t('مبيعات الفروع بالفترة', 'Branch Breakdown')} noPadding>
                  <DataTable
                    columns={branchReportCols}
                    rows={report.branch_breakdown}
                    rowKey={(r) => String(r.branch_id)}
                    emptyTitle={t('لا توجد بيانات فروع', 'No branch data')}
                  />
                </Surface>
              </div>

              <div className="own-grid-2">
                <Surface title={t('الأصناف الأكثر مبيعاً', 'Top Products')} noPadding>
                  <DataTable
                    columns={topProdCols}
                    rows={report.top_products}
                    rowKey={(r) => r.product_name}
                    emptyTitle={t('لا توجد مبيعات أصناف', 'No product sales')}
                  />
                </Surface>

                <Surface title={t('أداء الكاشير والموظفين', 'Staff Sales Performance')} noPadding>
                  <DataTable
                    columns={staffPerfCols}
                    rows={report.staff_performance}
                    rowKey={(r) => String(r.user_id)}
                    emptyTitle={t('لا توجد فواتير موظفين', 'No staff invoices')}
                  />
                </Surface>
              </div>

              <Surface title={t('التفصيل اليومي للفترة', 'Daily Revenue Breakdown')} noPadding>
                <DataTable
                  columns={dailyCols}
                  rows={report.daily_series}
                  rowKey={(r) => r.date}
                  emptyTitle={t('لا توجد مبيعات يومية', 'No daily rows')}
                />
              </Surface>
            </>
          )}
        </>
      )}

      {tab === 'users' && (
        <Surface
          title={t('دليل مستخدمي المنظومة', 'System Users Directory')}
          subtitle={t('إدارة مديري الفروع والموظفين وتعيين كلمات المرور', 'Manage branch managers & staff across all branches')}
          noPadding
        >
          <div style={{ padding: '14px 16px', borderBottom: '1px solid var(--ids-border)' }}>
            <div style={{ maxWidth: 420 }}>
              <Input
                label={t('بحث عن مستخدم', 'Search Users')}
                placeholder={t('الاسم أو اسم المستخدم أو الفرع...', 'Name, username, branch...')}
                leadingIcon="search"
                value={usersSearch}
                onChange={(e) => setUsersSearch(e.target.value)}
              />
            </div>
          </div>
          <DataTable
            columns={userCols}
            rows={filteredUsers}
            rowKey={(u) => String(u.id)}
            loading={loading}
            emptyTitle={t('لا يوجد مستخدمون مطابقون', 'No matching users')}
          />
        </Surface>
      )}

      {tab === 'settings' && (
        <>
          {settings && (
            <Surface
              title={t('الإعدادات العامة والضرائب', 'General Settings & Taxes')}
              subtitle={t('تؤثر مباشرة على حسابات نقطة البيع والإيصالات', 'Applied directly to POS calculations and receipts')}
              action={
                <Button type="submit" form="owner-settings-form" variant="primary" loading={submitting}>
                  {t('حفظ الإعدادات', 'Save Settings')}
                </Button>
              }
            >
              <form id="owner-settings-form" className="own-form-grid" onSubmit={(e) => void handleSaveSettings(e)}>
                <div className="own-form-2">
                  <Input
                    label={t('اسم المقهى التجاري', 'Cafe Name')}
                    required
                    value={settings.cafe_name}
                    onChange={(e) => setSettings({ ...settings, cafe_name: e.target.value })}
                  />
                  <Input
                    label={t('تذييل الإيصال', 'Receipt Footer')}
                    value={settings.receipt_footer}
                    onChange={(e) => setSettings({ ...settings, receipt_footer: e.target.value })}
                  />
                </div>
                <div className="own-form-2">
                  <Input
                    label={t('نسبة الضريبة (%)', 'Tax Rate (%)')}
                    mono
                    required
                    value={settings.tax_rate}
                    onChange={(e) => setSettings({ ...settings, tax_rate: e.target.value })}
                  />
                  <Input
                    label={t('نسبة رسوم الخدمة (%)', 'Service Charge (%)')}
                    mono
                    required
                    value={settings.service_fee_rate}
                    onChange={(e) => setSettings({ ...settings, service_fee_rate: e.target.value })}
                  />
                </div>
                <div className="own-form-2">
                  <Input
                    label={t('المنطقة الزمنية', 'Timezone')}
                    mono
                    value={settings.timezone}
                    onChange={(e) => setSettings({ ...settings, timezone: e.target.value })}
                  />
                  <Select
                    label={t('تنسيق الوقت', 'Time Format')}
                    options={[
                      { value: '12', label: t('نظام 12 ساعة', '12-hour') },
                      { value: '24', label: t('نظام 24 ساعة', '24-hour') },
                    ]}
                    value={settings.time_format}
                    onChange={(e) => setSettings({ ...settings, time_format: e.target.value })}
                  />
                </div>
                <div className="own-form-2">
                  <Select
                    label={t('حجم الشعار في الإيصال', 'Receipt Logo Size')}
                    options={[
                      { value: 'small', label: t('صغير', 'Small') },
                      { value: 'medium', label: t('متوسط', 'Medium') },
                      { value: 'large', label: t('كبير', 'Large') },
                    ]}
                    value={settings.logo_size || 'medium'}
                    onChange={(e) => setSettings({ ...settings, logo_size: e.target.value })}
                  />
                  <Input
                    label={t('رابط رمز الاستجابة السريعة QR', 'Receipt QR Code URL')}
                    dir="ltr"
                    mono
                    placeholder="https://..."
                    value={settings.qr_code_url}
                    onChange={(e) => setSettings({ ...settings, qr_code_url: e.target.value })}
                  />
                </div>
                <div style={{ display: 'grid', gap: 8, padding: 12, borderRadius: 8, border: '1px solid var(--ids-border)' }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                    <div>
                      <strong style={{ fontSize: 13 }}>{t('شعار المقهى على الإيصالات', 'Cafe Receipt Logo')}</strong>
                      <div className="ids-muted" style={{ fontSize: 12 }}>
                        {t('صيغة PNG أو JPG بحد أقصى 300 كيلوبايت', 'PNG/JPG image up to 300 KB')}
                      </div>
                    </div>
                    <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                      <label className="ids-btn ids-btn-secondary ids-btn-compact" style={{ cursor: 'pointer' }}>
                        {t('رفع شعار', 'Upload Logo')}
                        <input
                          type="file"
                          accept="image/png,image/jpeg,image/webp,image/svg+xml"
                          style={{ display: 'none' }}
                          onChange={(e) => handleLogoFileChange(e.target.files?.[0])}
                        />
                      </label>
                      {settings.cafe_logo && (
                        <Button
                          size="compact"
                          variant="danger"
                          onClick={() => setSettings({ ...settings, cafe_logo: '' })}
                        >
                          {t('إزالة الشعار', 'Remove Logo')}
                        </Button>
                      )}
                    </div>
                  </div>
                  {settings.cafe_logo && (
                    <img
                      src={settings.cafe_logo}
                      alt={settings.cafe_name}
                      style={{ maxHeight: 72, maxWidth: 200, objectFit: 'contain', borderRadius: 6 }}
                    />
                  )}
                </div>
                <div className="own-form-2">
                  <Switch
                    checked={settings.show_kitchen_buttons}
                    label={t('إظهار أزرار المطبخ السريعة', 'Show Kitchen Quick Buttons')}
                    onChange={(v) => setSettings({ ...settings, show_kitchen_buttons: v })}
                  />
                  <Switch
                    checked={settings.show_financial_details}
                    label={t('إظهار التفاصيل المالية في التقارير', 'Show Detailed Financials')}
                    onChange={(v) => setSettings({ ...settings, show_financial_details: v })}
                  />
                </div>
                <div
                  style={{
                    borderTop: '1px solid var(--border-subtle)',
                    paddingTop: 14,
                    marginTop: 6,
                    display: 'grid',
                    gap: 12,
                  }}
                >
                  <div className="ids-label">
                    {t('سير عمل الباريستا والطباعة التلقائية', 'Barista Workflow & Auto-Printing')}
                  </div>
                  <div className="own-form-2">
                    <Select
                      label={t('وضع تشغيل الباريستا', 'Barista Workflow Mode')}
                      value={settings.barista_workflow_mode ?? 'ticket_only'}
                      onChange={(e) =>
                        setSettings({
                          ...settings,
                          barista_workflow_mode: e.target.value as SystemSettingsPayload['barista_workflow_mode'],
                        })
                      }
                      options={[
                        {
                          value: 'ticket_only',
                          label: t('طباعة بون مطبخ تلقائياً (الافتراضي)', 'Ticket Only (Default)'),
                        },
                        {
                          value: 'screen_only',
                          label: t('شاشة الباريستا فقط بدون بون', 'Barista Screen Only'),
                        },
                        {
                          value: 'screen_and_ticket',
                          label: t('شاشة الباريستا + طباعة بون معاً', 'Screen + Kitchen Ticket'),
                        },
                      ]}
                    />
                    <Input
                      label={t('مسح تلقائي للتيك أواي المدفوع (دقائق، 0 = معطل)', 'Auto-Clear Paid Takeaway (min, 0 = off)')}
                      type="number"
                      min="0"
                      max="720"
                      mono
                      value={String(settings.barista_auto_clear_minutes ?? 30)}
                      onChange={(e) =>
                        setSettings({
                          ...settings,
                          barista_auto_clear_minutes: Math.max(0, Math.min(720, Number(e.target.value) || 0)),
                        })
                      }
                    />
                  </div>
                  <div className="own-form-2">
                    <Switch
                      checked={settings.auto_print_customer_receipt ?? true}
                      label={t('طباعة فاتورة العميل تلقائياً عند الدفع', 'Auto-Print Customer Receipt on Payment')}
                      onChange={(v) => setSettings({ ...settings, auto_print_customer_receipt: v })}
                    />
                    <Switch
                      checked={settings.auto_print_kitchen_ticket ?? true}
                      label={t('طباعة بون المطبخ/الباريستا تلقائياً للطلبات', 'Auto-Print Kitchen/Barista Ticket')}
                      onChange={(v) => setSettings({ ...settings, auto_print_kitchen_ticket: v })}
                    />
                  </div>
                  <div className="own-form-2">
                    <Switch
                      checked={settings.barista_enable_keyboard_bump ?? true}
                      label={t('تفعيل لوحة الأرقام والمسطرة لإنهاء التيك أواي', 'Enable Multi-Digit Keypad & Space Bump')}
                      onChange={(v) => setSettings({ ...settings, barista_enable_keyboard_bump: v })}
                    />
                    <Switch
                      checked={settings.barista_enable_double_tap_bump ?? true}
                      label={t('تفعيل النقر المزدوج باللمس على كارت التيك أواي', 'Enable Double-Tap Touch Bump')}
                      onChange={(v) => setSettings({ ...settings, barista_enable_double_tap_bump: v })}
                    />
                  </div>
                </div>
              </form>
            </Surface>
          )}

          <Surface
            title={t('العملات وأسعار الصرف', 'Currencies & Exchange Rates')}
            action={
              <Button size="compact" variant="secondary" icon="plus" onClick={() => openCurrencyModal(null)}>
                {t('عملة جديدة', 'Add Currency')}
              </Button>
            }
            noPadding
          >
            <DataTable
              columns={currencyCols}
              rows={currencies}
              rowKey={(c) => String(c.id)}
              loading={loading}
              emptyTitle={t('لا توجد عملات', 'No currencies')}
            />
          </Surface>

          <Surface
            title={t('مركز النسخ الاحتياطي المشفر (AES-256-GCM + SHA-256)', 'Encrypted Backup Vault (AES-256-GCM + SHA-256)')}
            subtitle={t('نسخ لقطات البيانات مشفرة محلياً مع التحقق من سلامة البصمة قبل الاستعادة', 'Local encrypted snapshots with constant-time SHA-256 integrity checks')}
            noPadding
          >
            <DataTable
              columns={backupCols}
              rows={backups}
              rowKey={(b) => String(b.id)}
              loading={loading}
              emptyTitle={t('لا توجد نسخ احتياطية منشأة بعد', 'No backups created yet')}
            />
          </Surface>

          <Surface
            title={t('سجل الرقابة والنشاط', 'System Audit Activity Log')}
            subtitle={t('آخر 40 إجراء مسجل في النظام', 'Latest 40 recorded operations')}
            noPadding
          >
            <DataTable
              columns={logCols}
              rows={activityLogs}
              rowKey={(l) => String(l.id)}
              loading={loading}
              emptyTitle={t('لا توجد سجلات نشاط', 'No activity logs')}
            />
          </Surface>
        </>
      )}

      {/* Branch Dialog */}
      <Dialog
        open={branchDialogOpen}
        onClose={() => setBranchDialogOpen(false)}
        title={editingBranch ? t('تعديل بيانات الفرع', 'Edit Branch') : t('إضافة فرع جديد', 'Add Branch')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setBranchDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="owner-branch-form" variant="primary" loading={submitting}>
              {t('حفظ', 'Save')}
            </Button>
          </>
        }
      >
        <form id="owner-branch-form" className="own-form-grid" onSubmit={(e) => void handleSaveBranch(e)}>
          <Input label={t('اسم الفرع', 'Branch Name')} required value={brName} onChange={(e) => setBrName(e.target.value)} />
          <Input label={t('العنوان', 'Address')} required value={brAddress} onChange={(e) => setBrAddress(e.target.value)} />
          <Input label={t('رقم الهاتف', 'Phone')} mono value={brPhone} onChange={(e) => setBrPhone(e.target.value)} />
          <Select
            label={t('مدير الفرع', 'Branch Manager')}
            options={managerSelectOptions}
            value={brManagerId}
            onChange={(e) => setBrManagerId(e.target.value)}
          />
        </form>
      </Dialog>

      <Dialog
        open={Boolean(deleteBranchTarget)}
        onClose={() => setDeleteBranchTarget(null)}
        title={t('تأكيد حذف الفرع', 'Confirm Branch Deletion')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteBranchTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={submitting} onClick={() => void handleDeleteBranch()}>
              {t('تأكيد الحذف', 'Delete Branch')}
            </Button>
          </>
        }
      >
        {deleteBranchTarget && (
          <Alert tone="bad">
            {t(`سيتم حذف الفرع "${deleteBranchTarget.name}" نهائياً إذا لم يكن مرتبطاً بطلبات أو طاولات.`, `Delete "${deleteBranchTarget.name}" permanently if unused?`)}
          </Alert>
        )}
      </Dialog>

      {/* Category Dialog */}
      <Dialog
        open={catDialogOpen}
        onClose={() => setCatDialogOpen(false)}
        title={editingCategory ? t('تعديل الفئة', 'Edit Category') : t('إضافة فئة جديدة', 'Add Category')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setCatDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="owner-cat-form" variant="primary" loading={submitting}>
              {t('حفظ', 'Save')}
            </Button>
          </>
        }
      >
        <form id="owner-cat-form" className="own-form-grid" onSubmit={(e) => void handleSaveCategory(e)}>
          <Input label={t('الاسم المعرف (Key)', 'Unique Key Name')} required value={catName} onChange={(e) => setCatName(e.target.value)} />
          <div className="own-form-2">
            <Input label={t('الاسم بالعربية', 'Arabic Name')} value={catNameAr} onChange={(e) => setCatNameAr(e.target.value)} />
            <Input label={t('الاسم بالإنجليزية', 'English Name')} value={catNameEn} onChange={(e) => setCatNameEn(e.target.value)} />
          </div>
          <Input label={t('الوصف', 'Description')} value={catDesc} onChange={(e) => setCatDesc(e.target.value)} />
          <Switch checked={catAvail} label={t('مفعلة في النظام', 'Globally Active')} onChange={setCatAvail} />
          <div>
            <div className="ids-label" style={{ marginBottom: 6 }}>
              {t('نطاق الفروع (اتركه فارغاً للتفعيل في كل الفروع)', 'Branch Scope (empty = all branches)')}
            </div>
            <div className="own-branch-checks">
              {branches.map((b) => (
                <label key={b.id} className="own-branch-chip">
                  <input
                    type="checkbox"
                    checked={catBranchIds.includes(b.id)}
                    onChange={() => toggleBranchSelection(catBranchIds, b.id, setCatBranchIds)}
                  />
                  <span>{b.name}</span>
                </label>
              ))}
            </div>
          </div>
        </form>
      </Dialog>

      <Dialog
        open={Boolean(deleteCategoryTarget)}
        onClose={() => setDeleteCategoryTarget(null)}
        title={t('حذف الفئة', 'Delete Category')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteCategoryTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={submitting} onClick={() => void handleDeleteCategory()}>
              {t('حذف', 'Delete')}
            </Button>
          </>
        }
      >
        {deleteCategoryTarget && (
          <Alert tone="bad">{t(`حذف الفئة "${deleteCategoryTarget.name}"؟`, `Delete category "${deleteCategoryTarget.name}"?`)}</Alert>
        )}
      </Dialog>

      {/* Product Dialog */}
      <Dialog
        open={prodDialogOpen}
        onClose={() => setProdDialogOpen(false)}
        title={editingProduct ? t('تعديل الصنف المركزي', 'Edit Central Product') : t('إضافة صنف مركزي', 'Add Central Product')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setProdDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="owner-prod-form" variant="primary" loading={submitting}>
              {t('حفظ الصنف', 'Save Product')}
            </Button>
          </>
        }
      >
        <form id="owner-prod-form" className="own-form-grid" onSubmit={(e) => void handleSaveProduct(e)}>
          <Input label={t('اسم الصنف', 'Product Name')} required value={prodName} onChange={(e) => setProdName(e.target.value)} />
          <Select
            label={t('الفئة', 'Category')}
            options={[
              { value: '', label: t('غير مصنف', 'Uncategorized') },
              ...(catalog?.categories ?? []).map((c) => ({
                value: String(c.id),
                label: isAr ? c.name_ar || c.name : c.name_en || c.name,
              })),
            ]}
            value={prodCatId}
            onChange={(e) => setProdCatId(e.target.value)}
          />
          <Input label={t('الوصف', 'Description')} value={prodDesc} onChange={(e) => setProdDesc(e.target.value)} />
          <div className="own-form-2">
            <Switch checked={prodAvail} label={t('مفعل في النظام', 'Globally Active')} onChange={setProdAvail} />
            <Switch
              checked={prodRequiresBarista}
              label={t('يحتاج تحضير في شاشة/بون الباريستا', 'Requires Barista Prep')}
              onChange={setProdRequiresBarista}
            />
          </div>

          <div>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
              <span className="ids-label">{t('الأحجام والأسعار', 'Sizes & Pricing')}</span>
              <Button
                type="button"
                size="compact"
                variant="secondary"
                icon="plus"
                onClick={() =>
                  setProdVariants([...prodVariants, { id: null, size: '', price: '0', cost_price: '' }])
                }
              >
                {t('حجم إضافي', 'Add Size')}
              </Button>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              {prodVariants.map((v, idx) => (
                <div key={idx} className="own-variant-editor">
                  <Input
                    label={t('الحجم', 'Size')}
                    required
                    value={v.size}
                    onChange={(e) => {
                      const next = [...prodVariants];
                      next[idx] = { ...v, size: e.target.value };
                      setProdVariants(next);
                    }}
                  />
                  <Input
                    label={t('السعر', 'Price')}
                    mono
                    required
                    value={v.price}
                    onChange={(e) => {
                      const next = [...prodVariants];
                      next[idx] = { ...v, price: e.target.value };
                      setProdVariants(next);
                    }}
                  />
                  <Input
                    label={t('التكلفة', 'Cost')}
                    mono
                    value={v.cost_price}
                    onChange={(e) => {
                      const next = [...prodVariants];
                      next[idx] = { ...v, cost_price: e.target.value };
                      setProdVariants(next);
                    }}
                  />
                  {prodVariants.length > 1 && (
                    <Button
                      type="button"
                      size="compact"
                      variant="danger"
                      icon="trash"
                      onClick={() => setProdVariants(prodVariants.filter((_, i) => i !== idx))}
                    >
                      ✕
                    </Button>
                  )}
                </div>
              ))}
            </div>
          </div>

          <div>
            <div className="ids-label" style={{ marginBottom: 6 }}>
              {t('الفروع (اتركه فارغاً للتفعيل في كل الفروع)', 'Branch Scope (empty = all)')}
            </div>
            <div className="own-branch-checks">
              {branches.map((b) => (
                <label key={b.id} className="own-branch-chip">
                  <input
                    type="checkbox"
                    checked={prodBranchIds.includes(b.id)}
                    onChange={() => toggleBranchSelection(prodBranchIds, b.id, setProdBranchIds)}
                  />
                  <span>{b.name}</span>
                </label>
              ))}
            </div>
          </div>
        </form>
      </Dialog>

      <Dialog
        open={Boolean(deleteProductTarget)}
        onClose={() => setDeleteProductTarget(null)}
        title={t('حذف الصنف', 'Delete Product')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteProductTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={submitting} onClick={() => void handleDeleteProduct()}>
              {t('حذف', 'Delete')}
            </Button>
          </>
        }
      >
        {deleteProductTarget && (
          <Alert tone="bad">{t(`حذف الصنف "${deleteProductTarget.name}"؟`, `Delete "${deleteProductTarget.name}"?`)}</Alert>
        )}
      </Dialog>

      {/* Owner User Dialog */}
      <Dialog
        open={userDialogOpen}
        onClose={() => setUserDialogOpen(false)}
        title={editingUser ? t('تعديل حساب المستخدم', 'Edit User') : t('إضافة مستخدم جديد', 'Create User')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setUserDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="owner-user-form" variant="primary" loading={submitting}>
              {t('حفظ', 'Save')}
            </Button>
          </>
        }
      >
        <form id="owner-user-form" className="own-form-grid" onSubmit={(e) => void handleSaveUser(e)}>
          <Input label={t('الاسم الكامل', 'Full Name')} required value={usrName} onChange={(e) => setUsrName(e.target.value)} />
          {!editingUser && (
            <>
              <Input label={t('اسم المستخدم', 'Username')} required mono value={usrUsername} onChange={(e) => setUsrUsername(e.target.value)} />
              <Input
                label={t('كلمة المرور (8 أحرف فأكثر)', 'Password (min 8 chars)')}
                type="password"
                minLength={8}
                required
                value={usrPassword}
                onChange={(e) => setUsrPassword(e.target.value)}
              />
            </>
          )}
          <div className="own-form-2">
            <Select
              label={t('الدور', 'Role')}
              options={roleOptions}
              value={usrRole}
              onChange={(e) => setUsrRole(e.target.value as UserRole)}
            />
            <Select
              label={t('الفرع', 'Branch')}
              options={[
                { value: '', label: t('إدارة عامة / بدون فرع', 'Global / None') },
                ...branches.map((b) => ({ value: String(b.id), label: b.name })),
              ]}
              value={usrBranchId}
              onChange={(e) => setUsrBranchId(e.target.value)}
            />
          </div>
          <div className="own-form-2">
            <Input label={t('الهاتف', 'Phone')} mono value={usrPhone} onChange={(e) => setUsrPhone(e.target.value)} />
            <Input label={t('البريد الإلكتروني', 'Email')} type="email" value={usrEmail} onChange={(e) => setUsrEmail(e.target.value)} />
          </div>
        </form>
      </Dialog>

      <Dialog
        open={Boolean(resetUserTarget)}
        onClose={() => setResetUserTarget(null)}
        title={resetUserTarget ? `${t('إعادة تعيين كلمة المرور:', 'Reset Password:')} ${resetUserTarget.name}` : ''}
        footer={
          <>
            <Button variant="secondary" onClick={() => setResetUserTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="owner-reset-pass-form" variant="primary" loading={submitting}>
              {t('تأكيد', 'Reset')}
            </Button>
          </>
        }
      >
        <form id="owner-reset-pass-form" className="own-form-grid" onSubmit={(e) => void handleResetPassword(e)}>
          <Input
            label={t('كلمة المرور الجديدة (8 أحرف فأكثر)', 'New Password (min 8 chars)')}
            type="password"
            minLength={8}
            required
            value={resetUserPassword}
            onChange={(e) => setResetUserPassword(e.target.value)}
          />
        </form>
      </Dialog>

      <Dialog
        open={Boolean(deleteUserTarget)}
        onClose={() => setDeleteUserTarget(null)}
        title={t('تأكيد حذف المستخدم', 'Confirm User Removal')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteUserTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={submitting} onClick={() => void handleDeleteUser()}>
              {t('حذف', 'Remove')}
            </Button>
          </>
        }
      >
        {deleteUserTarget && (
          <Alert tone="bad">
            {t(`سيتم حذف المستخدم "${deleteUserTarget.name}" وإنهاء جميع جلساته فوراً.`, `Remove "${deleteUserTarget.name}" and revoke all sessions?`)}
          </Alert>
        )}
      </Dialog>

      {/* Currency Dialog */}
      <Dialog
        open={curDialogOpen}
        onClose={() => setCurDialogOpen(false)}
        title={editingCurrency ? t('تعديل العملة', 'Edit Currency') : t('إضافة عملة جديدة', 'Add Currency')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setCurDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="owner-cur-form" variant="primary" loading={submitting}>
              {t('حفظ العملة', 'Save Currency')}
            </Button>
          </>
        }
      >
        <form id="owner-cur-form" className="own-form-grid" onSubmit={(e) => void handleSaveCurrency(e)}>
          <Input label={t('اسم العملة', 'Name')} required value={curName} onChange={(e) => setCurName(e.target.value)} />
          <div className="own-form-2">
            <Input label={t('الكود (مثل EGP, SAR)', 'ISO Code')} required mono value={curCode} onChange={(e) => setCurCode(e.target.value)} />
            <Input label={t('الرمز', 'Symbol')} required value={curSymbol} onChange={(e) => setCurSymbol(e.target.value)} />
          </div>
          <Input label={t('سعر الصرف مقابل العملة الافتراضية', 'Exchange Rate')} required mono value={curRate} onChange={(e) => setCurRate(e.target.value)} />
        </form>
      </Dialog>

      {/* Branch Details Dialog */}
      <Dialog
        open={branchDetailsOpen}
        onClose={() => setBranchDetailsOpen(false)}
        title={
          branchDetails
            ? t(`تفاصيل الفرع: ${branchDetails.branch.name}`, `Branch Details: ${branchDetails.branch.name}`)
            : t('تفاصيل الفرع', 'Branch Details')
        }
        footer={
          <Button variant="secondary" onClick={() => setBranchDetailsOpen(false)}>
            {t('إغلاق', 'Close')}
          </Button>
        }
      >
        {branchDetailsLoading ? (
          <div className="ids-muted">{t('جاري تحميل تفاصيل الفرع...', 'Loading branch details...')}</div>
        ) : branchDetails ? (
          <div style={{ display: 'grid', gap: 12 }}>
            <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', fontSize: 13 }}>
              <span>{t('العنوان:', 'Address:')} <strong>{branchDetails.branch.address}</strong></span>
              <span>{t('الهاتف:', 'Phone:')} <strong className="ids-num">{branchDetails.branch.phone ?? '—'}</strong></span>
              <span>
                {t('مبيعات 30 يوم:', '30d Sales:')}{' '}
                <strong className="ids-num">{moneyFmt(branchDetails.sales_30d, branchDetails.currency_symbol)}</strong>
              </span>
              <span>
                {t('فواتير مدفوعة:', 'Paid Orders:')}{' '}
                <strong className="ids-num">{branchDetails.paid_orders_30d}</strong>
              </span>
            </div>
            <div>
              <strong style={{ fontSize: 13 }}>{t(`طاقم الفرع (${branchDetails.staff.length})`, `Staff (${branchDetails.staff.length})`)}</strong>
              <DataTable
                columns={[
                  { key: 'name', header: t('الاسم', 'Name'), render: (r) => r.name },
                  { key: 'role', header: t('الدور', 'Role'), render: (r) => <Badge tone="info">{roleLabel(r.role)}</Badge> },
                  { key: 'phone', header: t('الهاتف', 'Phone'), numeric: true, render: (r) => r.phone ?? '—' },
                ]}
                rows={branchDetails.staff}
                rowKey={(r) => String(r.id)}
                emptyTitle={t('لا يوجد موظفون', 'No staff')}
              />
            </div>
            <div>
              <strong style={{ fontSize: 13 }}>{t(`الطاولات (${branchDetails.tables.length})`, `Tables (${branchDetails.tables.length})`)}</strong>
              <DataTable
                columns={[
                  { key: 'num', header: t('رقم', '#'), numeric: true, render: (r) => r.number },
                  { key: 'cap', header: t('السعة', 'Capacity'), numeric: true, render: (r) => r.capacity },
                  { key: 'status', header: t('الحالة', 'Status'), render: (r) => <Badge tone={r.status === 'available' ? 'good' : 'warn'}>{r.status}</Badge> },
                  { key: 'loc', header: t('الموقع', 'Location'), render: (r) => r.location ?? '—' },
                ]}
                rows={branchDetails.tables}
                rowKey={(r) => String(r.id)}
                emptyTitle={t('لا توجد طاولات', 'No tables')}
              />
            </div>
          </div>
        ) : null}
      </Dialog>
    </div>
  );
}
