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
import { CatalogManagerPanel } from '../components/CatalogManagerPanel';
import { InventoryWorkspacePanel } from '../components/InventoryWorkspacePanel';
import { AutoBackupScheduleCard } from '../components/AutoBackupScheduleCard';
import { ErrorReportsSettingsSection } from '../components/ErrorReportsSettingsSection';
import { OperationalSettingsSections } from '../components/OperationalSettingsSections';
import { RemoteAccessSettingsSection } from '../components/RemoteAccessSettingsSection';
import { FinancialReportView } from '../components/FinancialReportView';
import { AiMenuSettingsCard } from '../components/AiMenuSettingsCard';
import { UpdatesWorkspaceView } from './UpdatesWorkspaceView';
import {
  apiClient,
  ApiError,
  type ActivationStatusPayload,
  type ActiveShiftOverviewRow,
  type ActivityLogRecord,
  type BackupRecord,
  type BranchSettingsPayload,
  type CurrencyRecord,
  type FinancialReport,
  type MaterialStockItem,
  type OverviewStockAlertRow,
  type OwnerBranch,
  type OwnerBranchDetails,
  type OwnerCatalog,
  type OwnerOverview,
  type OwnerRecentOrder,
  type OwnerUser,
  type SystemSettingsPayload,
  type UserRole,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { resolvePaymentMethodLabel } from '../lib/paymentMethods';
import { exportFinancialReportPdf } from '../lib/reportExport';
import { useRealtimeReload } from '../lib/realtime';
import { ApprovalsWorkspacePanel } from '../components/ApprovalsWorkspacePanel';

export type OwnerTab =
  | 'overview'
  | 'branches'
  | 'catalog'
  | 'inventory'
  | 'approvals'
  | 'reports'
  | 'users'
  | 'settings';

export interface OwnerWorkspaceViewProps {
  tab: OwnerTab;
  selectedBranchId: number | null;
  currentUserId: number;
  onBranchesUpdated?: () => void;
  onNavigateTab?: (tab: OwnerTab | 'orders') => void;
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
  onNavigateTab,
}: OwnerWorkspaceViewProps) {
  const { lang, numeralSystem, setNumeralSystem, t, roleLabel } = useI18n();
  const { pushToast } = useToast();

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

  function orderChannelLabel(channel: string): string {
    switch (channel) {
      case 'dine_in':
        return t('صالة', 'Dine-in');
      case 'takeaway':
        return t('تيك أواي', 'Takeaway');
      case 'delivery':
        return t('توصيل', 'Delivery');
      default:
        return channel;
    }
  }

  function paymentMethodLabel(method: string): string {
    const activeCfg = selectedBranchId !== null ? branchSettings?.payment_methods : settings?.payment_methods;
    return resolvePaymentMethodLabel(method, activeCfg ?? settings?.payment_methods, lang === 'ar');
  }

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [overview, setOverview] = useState<OwnerOverview | null>(null);
  const [branches, setBranches] = useState<OwnerBranch[]>([]);
  const [catalog, setCatalog] = useState<OwnerCatalog | null>(null);
  const [materials, setMaterials] = useState<MaterialStockItem[]>([]);
  const [users, setUsers] = useState<OwnerUser[]>([]);
  const [report, setReport] = useState<FinancialReport | null>(null);
  const [settings, setSettings] = useState<SystemSettingsPayload | null>(null);
  const [branchSettings, setBranchSettings] = useState<BranchSettingsPayload | null>(null);
  const [currencies, setCurrencies] = useState<CurrencyRecord[]>([]);
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [activityLogs, setActivityLogs] = useState<ActivityLogRecord[]>([]);
  const [restoreTarget, setRestoreTarget] = useState<BackupRecord | null>(null);
  const [restoreUploadFile, setRestoreUploadFile] = useState<File | null>(null);
  const [restoring, setRestoring] = useState(false);
  const restoreFileInputRef = useRef<HTMLInputElement | null>(null);

  // Filters
  const [startDate, setStartDate] = useState(() => isoDateOffset(-29));
  const [endDate, setEndDate] = useState(() => isoDateOffset(0));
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
  const [settingsSubTab, setSettingsSubTab] = useState<
    'general' | 'operations' | 'ai' | 'license' | 'remote' | 'backups' | 'updates' | 'diagnostics'
  >('general');
  const [licenseInfo, setLicenseInfo] = useState<ActivationStatusPayload | null>(null);
  const [renewSerial, setRenewSerial] = useState('');
  const [renewBusy, setRenewBusy] = useState(false);
  const [renewErr, setRenewErr] = useState<string | null>(null);
  const renewFileRef = useRef<HTMLInputElement | null>(null);
  const [resetDbOpen, setResetDbOpen] = useState(false);
  const [resetDbPassword, setResetDbPassword] = useState('');
  const [resetDbConfirmText, setResetDbConfirmText] = useState('');
  const [resetDbSeedSample, setResetDbSeedSample] = useState(false);
  const [resetDbBusy, setResetDbBusy] = useState(false);

  async function handleResetDatabase(e: React.FormEvent) {
    e.preventDefault();
    setResetDbBusy(true);
    try {
      const summary = await apiClient.resetOwnerDatabase({
        password: resetDbPassword,
        confirmation_text: resetDbConfirmText.trim(),
        seed_sample_menu: resetDbSeedSample,
      });
      pushToast(
        t(
          `تمت إعادة تهيئة قاعدة البيانات (${summary.tables_cleared} جدول). نسخة الأمان: ${summary.safety_backup_filename}`,
          `Database reset complete (${summary.tables_cleared} tables cleared). Safety backup: ${summary.safety_backup_filename}`,
        ),
        'good',
      );
      setResetDbOpen(false);
      setResetDbPassword('');
      setResetDbConfirmText('');
      setResetDbSeedSample(false);
      await loadData();
      onBranchesUpdated?.();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر إعادة تهيئة قاعدة البيانات', 'Database reset failed'),
        'bad',
      );
    } finally {
      setResetDbBusy(false);
    }
  }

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
        const [cat, br, mats] = await Promise.all([
          apiClient.getOwnerCatalog(),
          apiClient.getOwnerBranches(),
          apiClient.getOwnerMaterials(selectedBranchId),
        ]);
        setCatalog(cat);
        setBranches(br);
        setMaterials(mats);
      } else if (tab === 'inventory') {
        const [br, cfg, ov] = await Promise.all([
          apiClient.getOwnerBranches(),
          apiClient.getOwnerSettings(),
          apiClient.getOwnerOverview(selectedBranchId),
        ]);
        setBranches(br);
        setSettings(cfg);
        setOverview(ov);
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
        const [brList, cur, bks, logs, lic] = await Promise.all([
          apiClient.getOwnerBranches(),
          apiClient.getOwnerCurrencies(),
          apiClient.getOwnerBackups(),
          apiClient.getOwnerActivityLog(40),
          apiClient.getOwnerLicense().catch(() => null),
        ]);
        setBranches(brList);
        setCurrencies(cur);
        setBackups(bks);
        setActivityLogs(logs);
        if (lic) setLicenseInfo(lic);
        if (selectedBranchId !== null) {
          const bCfg = await apiClient.getBranchSettings(selectedBranchId);
          setBranchSettings(bCfg);
          setSettings(null);
        } else {
          const cfg = await apiClient.getOwnerSettings();
          setSettings(cfg);
          setBranchSettings(null);
        }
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
      const [cfg, bCfg, cur, bks, logs] = await Promise.all([
        includeSettingsForm && selectedBranchId === null
          ? apiClient.getOwnerSettings()
          : Promise.resolve(null),
        includeSettingsForm && selectedBranchId !== null
          ? apiClient.getBranchSettings(selectedBranchId)
          : Promise.resolve(null),
        apiClient.getOwnerCurrencies(),
        apiClient.getOwnerBackups(),
        apiClient.getOwnerActivityLog(40),
      ]);
      if (cfg) setSettings(cfg);
      if (bCfg) setBranchSettings(bCfg);
      setCurrencies(cur);
      setBackups(bks);
      setActivityLogs(logs);
    } catch {
      // ignore transient live sync errors
    }
  }, [selectedBranchId]);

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
          ev.event === 'remote_access_updated' ||
          ev.event === 'currency_updated' ||
          ev.event === 'shift_updated' ||
          ev.event === 'drivers_updated' ||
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
          ev.event === 'inventory_updated' ||
          ev.event === 'branch_updated' ||
          ev.event === 'currency_updated'
        );
      }
      if (tab === 'inventory') {
        return ev.event === 'settings_updated' || ev.event === 'branch_updated';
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
          ev.event === 'remote_access_updated' ||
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

  function closeBranchDialog() {
    setBranchDialogOpen(false);
    setEditingBranch(null);
  }

  async function handleSaveBranch(e: React.FormEvent) {
    e.preventDefault();
    if (submitting) return;
    setSubmitting(true);
    const targetBranchId = editingBranch?.id ?? null;
    try {
      const payload = {
        name: brName.trim(),
        address: brAddress.trim(),
        phone: brPhone.trim() || undefined,
        manager_id: brManagerId ? Number(brManagerId) : null,
      };
      if (targetBranchId !== null) {
        await apiClient.updateOwnerBranch(targetBranchId, payload);
        pushToast(t('تم تحديث بيانات الفرع', 'Branch updated'), 'good');
      } else {
        await apiClient.createOwnerBranch(payload);
        pushToast(t('تم إنشاء الفرع بنجاح', 'Branch created'), 'good');
      }
      closeBranchDialog();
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
    setSubmitting(true);
    try {
      if (selectedBranchId !== null) {
        if (!branchSettings) return;
        const updated = await apiClient.updateBranchSettings(
          { ...branchSettings, branch_id: selectedBranchId },
          selectedBranchId,
        );
        setBranchSettings(updated);
        setNumeralSystem(updated.numeral_system);
        pushToast(t('تم تطبيق إعدادات الفرع بنجاح', 'Branch settings applied successfully'), 'good');
      } else {
        if (!settings) return;
        const updated = await apiClient.updateOwnerSettings(settings);
        setSettings(updated);
        setNumeralSystem(updated.numeral_system);
        pushToast(
          t('تم حفظ وتعميم الإعدادات على جميع الفروع بنجاح', 'Global settings saved and applied to all branches'),
          'good',
        );
      }
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحفظ', 'Save failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleResetSelectedBranchOverrides() {
    if (selectedBranchId === null) return;
    setSubmitting(true);
    try {
      const reset = await apiClient.resetBranchSettings(selectedBranchId);
      setBranchSettings(reset);
      setNumeralSystem(reset.numeral_system);
      pushToast(t('تمت استعادة الإعدادات العامة للفرع', 'Branch reset to global owner settings'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الاستعادة', 'Reset failed'), 'bad');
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
        t('تم إنشاء نسخة احتياطية شاملة بنجاح', 'Full backup created successfully'),
        'good',
      );
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إنشاء النسخة', 'Backup failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleConfirmRestore() {
    if (!restoreTarget && !restoreUploadFile) return;
    setRestoring(true);
    try {
      const summary = restoreTarget
        ? await apiClient.restoreOwnerBackup(restoreTarget.id)
        : await apiClient.restoreOwnerBackupUpload(restoreUploadFile as File);
      setRestoreTarget(null);
      setRestoreUploadFile(null);
      pushToast(
        t(
          `تمت الاستعادة بنجاح (${summary.tables_restored} جدول / ${summary.rows_restored} سجل) وحُفظت نسخة أمان تلقائية قبل الاستعادة`,
          `Restored ${summary.tables_restored} tables / ${summary.rows_restored} rows (safety backup saved)`,
        ),
        'good',
      );
      await loadData();
      onBranchesUpdated?.();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر استعادة النسخة الاحتياطية', 'Restore failed'),
        'bad',
      );
    } finally {
      setRestoring(false);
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
      pushToast(t('تم تصدير التقرير المالي بصيغة CSV بنجاح', 'Financial CSV exported'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر التصدير', 'Export failed'), 'bad');
    }
  }

  async function handleExportExcel() {
    try {
      await apiClient.downloadOwnerReportExcel({
        startDate,
        endDate,
        branchId: selectedBranchId,
      });
      pushToast(t('تم تصدير التقرير المالي بصيغة Excel بنجاح', 'Financial Excel report exported'), 'good');
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تصدير ملف Excel', 'Excel export failed'), 'bad');
    }
  }

  // Columns definitions
  const sym = overview?.currency_symbol ?? report?.currency_symbol ?? 'ج.م';

  const recentOrderCols: TableColumn<OwnerRecentOrder>[] = [
    { key: 'id', header: '#', numeric: true, render: (r) => `#${r.daily_order_number ?? r.id}` },
    { key: 'br', header: t('الفرع', 'Branch'), render: (r) => r.branch_name },
    { key: 'ch', header: t('القناة', 'Channel'), render: (r) => orderChannelLabel(r.order_type) },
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
          {orderStatusLabel(r.status)}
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

  const criticalWatchCols: TableColumn<OverviewStockAlertRow>[] = [
    {
      key: 'kind',
      header: t('النوع', 'Type'),
      render: (r) => (
        <Badge tone={r.kind === 'material' ? 'accent' : r.kind === 'recipe' ? 'info' : 'neutral'}>
          {r.kind === 'material'
            ? t('مادة خام', 'Material')
            : r.kind === 'recipe'
              ? t('وصفة', 'Recipe')
              : t('رصيد مباشر', 'Direct')}
        </Badge>
      ),
    },
    {
      key: 'name',
      header: t('الصنف / المادة', 'Item / Material'),
      render: (r) => (
        <div>
          <strong>{r.name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {r.subtitle ? `${r.subtitle} · ` : ''}
            {r.branch_name}
            {r.limiting_material_name ? ` · ${t('المحدِّد:', 'Limit:')} ${r.limiting_material_name}` : ''}
          </div>
        </div>
      ),
    },
    {
      key: 'qty',
      header: t('الحالة والرصيد', 'Status & Stock'),
      numeric: true,
      render: (r) => (
        <Badge tone={r.status === 'out' ? 'bad' : 'warn'}>
          {r.status === 'out' ? t('نافذ', 'Out') : t('منخفض', 'Low')} · {r.quantity_display}
        </Badge>
      ),
    },
  ];

  const activeShiftCols: TableColumn<ActiveShiftOverviewRow>[] = [
    { key: 'cashier', header: t('الكاشير', 'Cashier'), render: (s) => <strong>{s.cashier_name}</strong> },
    { key: 'branch', header: t('الفرع', 'Branch'), render: (s) => s.branch_name },
    { key: 'inv', header: t('الفواتير', 'Invoices'), numeric: true, render: (s) => s.invoices_count },
    { key: 'sales', header: t('المبيعات', 'Sales'), numeric: true, render: (s) => moneyFmt(s.sales_total, sym) },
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
      header: t('الإجراءات', 'Actions'),
      render: (b) => (
        <div className="own-row-actions">
          <Button
            size="compact"
            variant="primary"
            icon="refresh"
            loading={restoring && restoreTarget?.id === b.id}
            onClick={() => {
              setRestoreUploadFile(null);
              setRestoreTarget(b);
            }}
          >
            {t('استعادة', 'Restore')}
          </Button>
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
            icon="download"
            loading={backupBusyId === b.id}
            onClick={() => void handleDownloadBackup(b)}
          >
            {t('تنزيل', 'Download')}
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

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div className="own-head-bar">
        <div>
          <div className="ids-eyebrow">{t('لوحة المالك', 'OWNER OPERATIONS')}</div>
          <h1 style={{ margin: '4px 0', fontSize: 26 }}>
            {tab === 'branches'
              ? t('إدارة الفروع', 'Multi-Branch Network')
              : tab === 'catalog'
                ? t('القائمة والفئات والوحدات', 'Menu Catalog & Units')
                : tab === 'inventory'
                  ? t('إدارة المخزون والمواد الخام', 'Inventory & Raw Materials')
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
          {tab === 'reports' && (
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <Button variant="secondary" icon="download" onClick={() => void handleExportCsv()}>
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
                    title: t('التقرير المالي الشامل', 'Financial Report'),
                    startDate,
                    endDate,
                    numeralSystem,
                    lang,
                  });
                }}
              >
                {t('PDF', 'PDF')}
              </Button>
            </div>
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

      {tab === 'approvals' && <ApprovalsWorkspacePanel branchId={selectedBranchId} />}

      {tab === 'overview' && overview && (
        <>
          <div className="ids-stat-grid">
            <StatCard
              label={t('صافي مبيعات اليوم', 'Net Sales Today')}
              value={moneyFmt(overview.net_sales_today, overview.currency_symbol)}
              hint={t(
                `30 يوم: ${moneyFmt(overview.net_sales_30d, overview.currency_symbol)} · خصم اليوم: ${moneyFmt(overview.discounts_today, overview.currency_symbol)}`,
                `30d: ${moneyFmt(overview.net_sales_30d, overview.currency_symbol)} · Disc: ${moneyFmt(overview.discounts_today, overview.currency_symbol)}`,
              )}
              icon="orders"
              tone="good"
            />
            <StatCard
              label={t('الطلبات والفواتير', 'Orders & Operations')}
              value={<span className="ids-num">{overview.paid_orders_today}</span>}
              hint={t(
                `${overview.open_tickets} مفتوح · ${overview.awaiting_kitchen} باريستا · ${overview.cancelled_orders_today} ملغى اليوم`,
                `${overview.open_tickets} open · ${overview.awaiting_kitchen} barista · ${overview.cancelled_orders_today} cancelled`,
              )}
              icon="pos"
              tone="info"
            />
            <StatCard
              label={t('الورديات والتوصيل الآجل', 'Shifts & Unpaid COD')}
              value={<span className="ids-num">{overview.active_shifts_count}</span>}
              hint={t(
                `${overview.unpaid_cod_orders_count} توصيل آجل (${moneyFmt(overview.unpaid_cod_total, overview.currency_symbol)}) · متوسط ${moneyFmt(overview.average_ticket, overview.currency_symbol)}`,
                `${overview.unpaid_cod_orders_count} COD (${moneyFmt(overview.unpaid_cod_total, overview.currency_symbol)}) · Avg ${moneyFmt(overview.average_ticket, overview.currency_symbol)}`,
              )}
              icon="cash"
              tone={overview.unpaid_cod_orders_count > 0 ? 'warn' : 'accent'}
            />
            <StatCard
              label={t('تنبيهات المخزون والمواد الخام', 'Stock & Materials Alerts')}
              value={
                !overview.inventory_enabled ? (
                  <span>{t('معطّل', 'Disabled')}</span>
                ) : (
                  <span className="ids-num">
                    {overview.low_stock_count + overview.out_of_stock_count}
                  </span>
                )
              }
              hint={
                !overview.inventory_enabled
                  ? t('نظام المخزون متوقف حالياً', 'Inventory tracking disabled')
                  : t(
                      `${overview.out_of_stock_count} نافذ · ${overview.materials_out_of_stock_count} خامة نافذة · ${overview.materials_count} مادة خام`,
                      `${overview.out_of_stock_count} out · ${overview.materials_out_of_stock_count} mats out · ${overview.materials_count} materials`,
                    )
              }
              icon="layers"
              tone={
                !overview.inventory_enabled
                  ? 'default'
                  : overview.out_of_stock_count > 0
                    ? 'bad'
                    : overview.low_stock_count > 0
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
                <Badge tone="accent">
                  {t('الفروع:', 'Branches:')} {overview.active_branches}
                </Badge>
                <Badge tone="neutral">
                  {t('المستخدمون:', 'Users:')} {overview.total_users}
                </Badge>
                <Badge tone="neutral">
                  {t('الأصناف / الفئات:', 'Items / Cats:')} {overview.total_products} / {overview.total_categories}
                </Badge>
                <Badge tone="info">
                  {t('الإضافات:', 'Modifiers:')} {overview.modifier_groups_count}
                </Badge>
                <Badge tone="info">
                  {t('الطاولات المشغولة:', 'Tables:')} {overview.tables_occupied} / {overview.tables_total}
                </Badge>
                <Badge tone="info">
                  {t('الطيارون النشطون:', 'Drivers:')} {overview.active_drivers_count}
                </Badge>
                <Badge tone={overview.inventory_enabled ? 'good' : 'neutral'}>
                  {overview.inventory_enabled ? t('المخزون: مفعّل', 'Inv: On') : t('المخزون: معطّل', 'Inv: Off')}
                </Badge>
                <Badge tone={overview.allow_negative_stock ? 'warn' : 'info'}>
                  {overview.allow_negative_stock ? t('السالب: مسموح', 'Neg: On') : t('السالب: ممنوع', 'Neg: Off')}
                </Badge>
                <Badge tone={overview.require_open_shift_for_sales ? 'accent' : 'neutral'}>
                  {overview.require_open_shift_for_sales ? t('الوردية: إجبارية', 'Shift: Req') : t('الوردية: اختيارية', 'Shift: Opt')}
                </Badge>
                <Badge tone={overview.remote_access_enabled ? 'good' : 'neutral'}>
                  {overview.remote_access_enabled ? t('الوصول عن بُعد: مفعّل', 'Remote Access: On') : t('الوصول عن بُعد: مغلق', 'Remote Access: Off')}
                </Badge>
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                {onNavigateTab && (
                  <>
                    <Button size="compact" variant="secondary" onClick={() => onNavigateTab('inventory')}>
                      {t('إدارة المخزون', 'Inventory')}
                    </Button>
                    <Button size="compact" variant="secondary" onClick={() => onNavigateTab('settings')}>
                      {t('الإعدادات', 'Settings')}
                    </Button>
                  </>
                )}
              </div>
            </div>
          </Surface>

          <div className="own-split">
            <Surface
              title={t('مراقبة المخزون والمواد الخام الحرجة', 'Critical Stock & Materials Watch')}
              subtitle={t(
                'أهم المواد الخام والوصفات والأصناف التي قاربت على النفاد أو نفدت',
                'Most urgent out-of-stock or low raw materials, recipes, and items',
              )}
              action={
                onNavigateTab && (
                  <Button size="compact" variant="secondary" onClick={() => onNavigateTab('inventory')}>
                    {t('فتح المخزون الكامل', 'Open Full Inventory')}
                  </Button>
                )
              }
              noPadding
            >
              <DataTable
                columns={criticalWatchCols}
                rows={overview.critical_stock_watch}
                rowKey={(r) => `${r.kind}-${r.branch_id}-${r.item_id}`}
                loading={loading}
                emptyTitle={
                  overview.inventory_enabled
                    ? t('جميع الأرصدة والمواد الخام بمستوى آمن', 'All inventory and raw materials healthy')
                    : t('نظام المخزون معطّل حالياً', 'Inventory tracking is disabled')
                }
              />
            </Surface>

            <Surface
              title={t('الورديات المفتوحة وتوزيع مدفوعات اليوم', "Live Open Shifts & Today's Payments")}
              subtitle={t(
                `${overview.active_shifts_count} وردية مفتوحة حالياً · ${overview.paid_orders_today} فاتورة اليوم`,
                `${overview.active_shifts_count} open shift(s) · ${overview.paid_orders_today} paid today`,
              )}
            >
              <div style={{ display: 'grid', gap: 12 }}>
                <DataTable
                  columns={activeShiftCols}
                  rows={overview.active_shifts}
                  rowKey={(s) => String(s.shift_id)}
                  emptyTitle={t('لا توجد ورديات مفتوحة الآن', 'No open shifts right now')}
                />
                {overview.payment_breakdown_today.length > 0 && (
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    {overview.payment_breakdown_today.map((pm) => (
                      <Badge key={pm.payment_method} tone="info">
                        {paymentMethodLabel(pm.payment_method)} ({pm.invoices_count}):{' '}
                        <span className="ids-num">{moneyFmt(pm.total_amount, overview.currency_symbol)}</span>
                      </Badge>
                    ))}
                  </div>
                )}
              </div>
            </Surface>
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
        <CatalogManagerPanel
          mode="owner"
          branchId={selectedBranchId}
          catalog={catalog}
          branches={branches}
          materials={materials}
          onReload={loadData}
        />
      )}

      {tab === 'inventory' && (
        <InventoryWorkspacePanel
          mode="owner"
          branchId={selectedBranchId}
          branches={branches}
          inventoryEnabled={settings?.inventory_enabled ?? true}
          allowNegativeStock={settings?.allow_negative_stock ?? false}
          currencySymbol={overview?.currency_symbol ?? 'ج.م'}
        />
      )}

      {tab === 'reports' && (
        <FinancialReportView
          report={report}
          loading={loading}
          startDate={startDate}
          endDate={endDate}
          onChangeStartDate={setStartDate}
          onChangeEndDate={setEndDate}
          onReload={() => void loadData()}
          onExportCsv={() => void handleExportCsv()}
          onExportExcel={() => void handleExportExcel()}
          onExportPdf={() => {
            if (!report) return;
            exportFinancialReportPdf(report, {
              title: t('التقرير المالي الشامل', 'Financial Report'),
              startDate,
              endDate,
              numeralSystem,
              lang,
            });
          }}
          showBranchComparison
        />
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
        <div style={{ display: 'grid', gap: 16 }}>
          <div className="ids-tabs" role="tablist" aria-label={t('أقسام إعدادات النظام', 'System settings tabs')}>
            {(
              [
                ['general', 'settings', t('عام وضرائب وعملات', 'General & Currency')],
                ['operations', 'kitchen', t('التشغيل والباريستا', 'Operations & Barista')],
                ['ai', 'sparkles', t('الذكاء الاصطناعي والمنيو', 'AI & Menu Import')],
                ['license', 'key', t('الترخيص والاشتراك', 'License & Plan')],
                ['remote', 'globe', t('الوصول عن بُعد', 'Remote Access')],
                ['backups', 'shield', t('النسخ وإعادة التهيئة', 'Backups & Reset')],
                ['updates', 'download', t('التحديثات', 'Updates')],
                ['diagnostics', 'alert', t('التشخيص والسجل', 'Diagnostics & Log')],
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
            <>
              <Alert tone="info">
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                  <span>
                    {selectedBranchId !== null
                      ? t(
                          `أنت تعدّل إعدادات فرع «${branches.find((b) => b.id === selectedBranchId)?.name ?? `#${selectedBranchId}`}» فقط — تُطبَّق التعديلات فوراً على هذا الفرع.`,
                          `Editing settings for branch "${branches.find((b) => b.id === selectedBranchId)?.name ?? `#${selectedBranchId}`}" only.`,
                        )
                      : t(
                          'أنت تعدّل الإعدادات العامة لجميع الفروع — عند الحفظ سيتم تطبيق التعديلات وتعميمها فوراً على كافة الفروع (وتجاوز أي تخصيصات سابقة).',
                          'Editing global settings for ALL branches — saving overrides all existing branch customizations immediately.',
                        )}
                  </span>
                  {selectedBranchId !== null && branchSettings?.has_overrides && (
                    <Button
                      type="button"
                      size="compact"
                      variant="secondary"
                      loading={submitting}
                      onClick={() => void handleResetSelectedBranchOverrides()}
                    >
                      {t('استعادة الإعدادات العامة', 'Reset to Global Defaults')}
                    </Button>
                  )}
                </div>
              </Alert>

              {selectedBranchId !== null && branchSettings && (
                <Surface
                  title={t('إعدادات الفرع المحدد والضرائب والأرقام', 'Selected Branch Settings & Taxes')}
                  subtitle={t('تُطبَّق مباشرةً على هذا الفرع فقط', 'Applied directly to this branch')}
                  action={
                    <Button type="submit" form="owner-settings-form" variant="primary" loading={submitting}>
                      {t('حفظ إعدادات الفرع', 'Save Branch Settings')}
                    </Button>
                  }
                >
                  <form id="owner-settings-form" className="own-form-grid" onSubmit={(e) => void handleSaveSettings(e)}>
                    <div className="own-form-2">
                      <Input
                        label={t('اسم الكافيه / المتجر على الفواتير', 'Cafe / Store Name')}
                        required
                        value={branchSettings.cafe_name}
                        onChange={(e) => setBranchSettings({ ...branchSettings, cafe_name: e.target.value })}
                      />
                      <Select
                        label={t('تنسيق الوقت', 'Time Format')}
                        options={[
                          { value: '12', label: t('نظام 12 ساعة', '12-hour') },
                          { value: '24', label: t('نظام 24 ساعة', '24-hour') },
                        ]}
                        value={branchSettings.time_format}
                        onChange={(e) => setBranchSettings({ ...branchSettings, time_format: e.target.value })}
                      />
                    </div>
                    <div className="own-form-2">
                      <Input
                        label={t('عنوان الفرع', 'Branch Address')}
                        value={branchSettings.branch_address ?? ''}
                        onChange={(e) => setBranchSettings({ ...branchSettings, branch_address: e.target.value })}
                      />
                      <Input
                        label={t('هاتف الفرع', 'Branch Phone')}
                        mono
                        dir="ltr"
                        value={branchSettings.branch_phone ?? ''}
                        onChange={(e) => setBranchSettings({ ...branchSettings, branch_phone: e.target.value })}
                      />
                    </div>
                    <div className="own-form-2">
                      <Input
                        label={t('نسبة الضريبة (%)', 'Tax Rate (%)')}
                        mono
                        required
                        value={branchSettings.tax_rate}
                        onChange={(e) => setBranchSettings({ ...branchSettings, tax_rate: e.target.value })}
                      />
                      <Input
                        label={t('نسبة رسوم الخدمة (%)', 'Service Charge (%)')}
                        mono
                        required
                        value={branchSettings.service_fee_rate}
                        onChange={(e) => setBranchSettings({ ...branchSettings, service_fee_rate: e.target.value })}
                      />
                    </div>
                    <div className="own-form-2">
                      <Select
                        label={t('نظام الأرقام في الفرع والفواتير', 'Numeral System')}
                        options={[
                          { value: 'western', label: t('أرقام إنجليزية / عربية أصلية (0123456789)', 'Western / Latin Digits (0123456789)') },
                          { value: 'arabic_indic', label: t('أرقام عربية-هندية (٠١٢٣٤٥٦٧٨٩)', 'Arabic-Indic Digits (٠١٢٣٤٥٦٧٨٩)') },
                        ]}
                        value={branchSettings.numeral_system ?? 'western'}
                        onChange={(e) =>
                          setBranchSettings({
                            ...branchSettings,
                            numeral_system: e.target.value as 'western' | 'arabic_indic',
                          })
                        }
                      />
                      <div style={{ display: 'grid', gap: 10, alignContent: 'center' }}>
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

              {selectedBranchId === null && settings && (
                <Surface
                  title={t('الإعدادات العامة والضرائب', 'General Settings & Taxes')}
                  subtitle={t('تؤثر مباشرة على حسابات نقطة البيع والإيصالات في جميع الفروع', 'Applied directly to POS calculations and receipts across all branches')}
                  action={
                    <Button type="submit" form="owner-settings-form" variant="primary" loading={submitting}>
                      {t('حفظ وتعميم الإعدادات', 'Save & Apply to All')}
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
                        label={t('المنطقة الزمنية', 'Timezone')}
                        mono
                        value={settings.timezone}
                        onChange={(e) => setSettings({ ...settings, timezone: e.target.value })}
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
                      <Select
                        label={t('تنسيق الوقت', 'Time Format')}
                        options={[
                          { value: '12', label: t('نظام 12 ساعة', '12-hour') },
                          { value: '24', label: t('نظام 24 ساعة', '24-hour') },
                        ]}
                        value={settings.time_format}
                        onChange={(e) => setSettings({ ...settings, time_format: e.target.value })}
                      />
                      <Select
                        label={t('نظام الأرقام في النظام والفواتير', 'Numeral System')}
                        options={[
                          { value: 'western', label: t('أرقام إنجليزية / عربية أصلية (0123456789)', 'Western / Latin Digits (0123456789)') },
                          { value: 'arabic_indic', label: t('أرقام عربية-هندية (٠١٢٣٤٥٦٧٨٩)', 'Arabic-Indic Digits (٠١٢٣٤٥٦٧٨٩)') },
                        ]}
                        value={settings.numeral_system ?? 'western'}
                        onChange={(e) =>
                          setSettings({
                            ...settings,
                            numeral_system: e.target.value as 'western' | 'arabic_indic',
                          })
                        }
                      />
                    </div>
                    <div style={{ display: 'grid', gap: 10, alignContent: 'center' }}>
                      <Switch
                        checked={settings.show_financial_details}
                        label={t('إظهار التفاصيل المالية في التقارير', 'Show Detailed Financials')}
                        onChange={(v) => setSettings({ ...settings, show_financial_details: v })}
                      />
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
            </>
          )}

          {settingsSubTab === 'operations' && (selectedBranchId !== null ? branchSettings : settings) && (
            <Surface
              title={
                selectedBranchId !== null
                  ? t(
                      `إعدادات التشغيل والباريستا والنادل — ${branches.find((b) => b.id === selectedBranchId)?.name ?? `#${selectedBranchId}`}`,
                      `Operations & Barista — ${branches.find((b) => b.id === selectedBranchId)?.name ?? `#${selectedBranchId}`}`,
                    )
                  : t('إعدادات التشغيل والباريستا والنادل (جميع الفروع)', 'Operations, Barista & Waiter (All Branches)')
              }
              subtitle={
                selectedBranchId !== null
                  ? t('تُطبَّق هذه الإعدادات فوراً على الفرع المحدد فقط', 'Applied immediately to the selected branch')
                  : t(
                      'عند الحفظ تُعمَّم الإعدادات فوراً على جميع الفروع وتُستبدل أي تخصيصات قديمة',
                      'Saving applies immediately across all branches and clears stale overrides',
                    )
              }
              action={
                <Button type="submit" form="owner-ops-settings-form" variant="primary" loading={submitting}>
                  {selectedBranchId !== null
                    ? t('حفظ إعدادات الفرع', 'Save Branch Settings')
                    : t('حفظ وتعميم على كل الفروع', 'Save & Apply to All')}
                </Button>
              }
            >
              <form id="owner-ops-settings-form" className="own-form-grid" onSubmit={(e) => void handleSaveSettings(e)}>
                {selectedBranchId !== null && branchSettings ? (
                  <OperationalSettingsSections
                    values={branchSettings}
                    onChange={(patch) => setBranchSettings({ ...branchSettings, ...patch })}
                  />
                ) : settings ? (
                  <OperationalSettingsSections
                    values={settings}
                    onChange={(patch) => setSettings({ ...settings, ...patch })}
                  />
                ) : null}
              </form>
            </Surface>
          )}

          {settingsSubTab === 'license' && (
            <div style={{ display: 'grid', gap: 16 }}>
              <Surface
                title={t('حالة الترخيص والاشتراك', 'License & Subscription Status')}
                subtitle={t(
                  'مربوط بالمعالج وبارتشن التثبيت وبارتشن البيانات بتوقيع Ed25519 غير متماثل',
                  'Bound to CPU, install partition, and data partition via asymmetric Ed25519 signature',
                )}
                action={
                  <Button
                    type="button"
                    size="compact"
                    variant="secondary"
                    icon="refresh"
                    onClick={() => {
                      void apiClient
                        .getOwnerLicense()
                        .then((info) => setLicenseInfo(info))
                        .catch((err) =>
                          pushToast(
                            err instanceof ApiError
                              ? err.message
                              : t('تعذر تحديث حالة الترخيص', 'Failed to refresh license status'),
                            'bad',
                          ),
                        );
                    }}
                  >
                    {t('تحديث الحالة', 'Refresh')}
                  </Button>
                }
              >
                {!licenseInfo ? (
                  <Alert tone="info">
                    {t('جاري تحميل بيانات الترخيص...', 'Loading license details...')}
                  </Alert>
                ) : (
                  <div style={{ display: 'grid', gap: 14 }}>
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 12,
                        flexWrap: 'wrap',
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                        <Badge
                          tone={
                            !licenseInfo.activated || licenseInfo.license_mode === 'expired'
                              ? 'bad'
                              : licenseInfo.license_mode === 'trial'
                                ? 'warn'
                                : 'good'
                          }
                        >
                          {licenseInfo.plan_label_ar && t(licenseInfo.plan_label_ar, licenseInfo.plan_label_en)}
                        </Badge>
                        {licenseInfo.days_remaining !== null && (
                          <Badge
                            tone={
                              licenseInfo.days_remaining <= 3
                                ? 'bad'
                                : licenseInfo.days_remaining <= 7
                                  ? 'warn'
                                  : 'info'
                            }
                            mono
                          >
                            {t(
                              `متبقي ${licenseInfo.days_remaining} يوم`,
                              `${licenseInfo.days_remaining} days left`,
                            )}
                          </Badge>
                        )}
                      </div>
                      <span className="ids-muted" style={{ fontSize: 12 }}>
                        {licenseInfo.expires_at
                          ? t(
                              `تاريخ الانتهاء: ${new Date(licenseInfo.expires_at).toLocaleDateString('ar-EG')}`,
                              `Expires: ${new Date(licenseInfo.expires_at).toLocaleDateString('en-US')}`,
                            )
                          : t('صلاحية دائمة (مدى الحياة)', 'Lifetime validity (no expiry)')}
                      </span>
                    </div>

                    <div className="ids-kv-list">
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('كود الجهاز (Machine Code)', 'Machine Code')}</span>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                          <span className="ids-mono" data-latin-digits="true" dir="ltr" style={{ fontWeight: 700 }}>
                            {licenseInfo.machine_code || '—'}
                          </span>
                          {licenseInfo.machine_code && (
                            <Button
                              type="button"
                              size="compact"
                              variant="secondary"
                              icon="copy"
                              onClick={() => {
                                void navigator.clipboard
                                  .writeText(licenseInfo.machine_code)
                                  .then(() => pushToast(t('تم نسخ كود الجهاز', 'Machine Code copied'), 'good'))
                                  .catch(() => pushToast(t('تعذر النسخ التلقائي', 'Clipboard unavailable'), 'warn'));
                              }}
                            >
                              {t('نسخ', 'Copy')}
                            </Button>
                          )}
                        </div>
                      </div>
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('معرّف المعالج (CPU ID)', 'Processor ID')}</span>
                        <span className="ids-mono" data-latin-digits="true" dir="ltr">{licenseInfo.processor_id || '—'}</span>
                      </div>
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('بارتشن التثبيت (Install Vol)', 'Install Volume')}</span>
                        <span className="ids-mono" data-latin-digits="true" dir="ltr">{licenseInfo.install_volume_id || '—'}</span>
                      </div>
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('بارتشن البيانات (Data Vol)', 'Data Volume')}</span>
                        <span className="ids-mono" data-latin-digits="true" dir="ltr">{licenseInfo.data_volume_id || '—'}</span>
                      </div>
                      <div className="ids-kv-row">
                        <span className="ids-muted">{t('حالة الساعة', 'Clock Integrity')}</span>
                        <Badge tone={licenseInfo.clock_status === 'valid' ? 'good' : 'bad'}>
                          {licenseInfo.clock_status === 'valid'
                            ? t('سليمة ومتحقق منها', 'Verified')
                            : licenseInfo.clock_message || licenseInfo.clock_status}
                        </Badge>
                      </div>
                    </div>
                  </div>
                )}
              </Surface>

              <Surface
                title={t('تجديد أو ترقية الاشتراك', 'Renew or Upgrade License')}
                subtitle={t(
                  'عند التجديد قبل انتهاء الفترة الحالية تُضاف الأيام الجديدة تلقائياً فوق المدة المتبقية.',
                  'Renewing early automatically stacks the new period onto your remaining days.',
                )}
              >
                <form
                  className="own-form-grid"
                  onSubmit={(e) => {
                    e.preventDefault();
                    setRenewErr(null);
                    if (!renewSerial.trim()) {
                      setRenewErr(
                        t('يرجى إدخال سريال التفعيل أو استيراد ملف .injzlic', 'Enter a serial key or import a .injzlic file'),
                      );
                      return;
                    }
                    setRenewBusy(true);
                    void apiClient
                      .renewOwnerLicense(renewSerial.trim())
                      .then((updated) => {
                        setLicenseInfo(updated);
                        setRenewSerial('');
                        pushToast(t('تم تجديد / ترقية الترخيص بنجاح', 'License renewed successfully'), 'good');
                        onBranchesUpdated?.();
                      })
                      .catch((err) => {
                        setRenewErr(
                          err instanceof ApiError
                            ? err.message
                            : t('تعذر تطبيق مفتاح الترخيص', 'Failed to apply license key'),
                        );
                      })
                      .finally(() => setRenewBusy(false));
                  }}
                >
                  {renewErr && <Alert tone="bad">{renewErr}</Alert>}
                  <input
                    ref={renewFileRef}
                    type="file"
                    accept=".injzlic,.json,.txt"
                    style={{ display: 'none' }}
                    onChange={(e) => {
                      const file = e.target.files?.[0];
                      e.target.value = '';
                      if (!file) return;
                      void file
                        .text()
                        .then((content) => {
                          setRenewSerial(content.trim());
                          setRenewErr(null);
                          pushToast(
                            t('تم استيراد ملف الترخيص — اضغط «تطبيق المفتاح»', 'License file loaded — click Apply'),
                            'info',
                          );
                        })
                        .catch(() =>
                          setRenewErr(t('تعذر قراءة ملف الترخيص', 'Failed to read license file')),
                        );
                    }}
                  />
                  <Input
                    label={t('مفتاح التفعيل الجديد (INJ2-...)', 'New License Serial (INJ2-...)')}
                    mono
                    dir="ltr"
                    placeholder="INJ2-XXXX-XXXX-..."
                    value={renewSerial}
                    onChange={(e) => setRenewSerial(e.target.value)}
                  />
                  <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
                    <Button type="submit" variant="primary" icon="key" loading={renewBusy}>
                      {t('تطبيق المفتاح', 'Apply License Key')}
                    </Button>
                    <Button
                      type="button"
                      variant="secondary"
                      icon="upload"
                      disabled={renewBusy}
                      onClick={() => renewFileRef.current?.click()}
                    >
                      {t('استيراد ملف .injzlic', 'Import .injzlic File')}
                    </Button>
                  </div>
                </form>
              </Surface>
            </div>
          )}

          {settingsSubTab === 'remote' && <RemoteAccessSettingsSection />}

          {settingsSubTab === 'backups' && (
            <>
              <AutoBackupScheduleCard onBackupCreated={() => void loadData()} />
              <Surface
                title={t('مركز النسخ الاحتياطي والاستعادة الشاملة', 'Full Encrypted Backup & Restore Center')}
                subtitle={t(
                  'يحفظ نسخة مشفرة من كافة البيانات والإعدادات والمستخدمين والفواتير والمخزون، مع أخذ نسخة أمان تلقائية قبل أي استعادة',
                  'Saves encrypted snapshots of all data, settings, users, invoices & inventory with automatic pre-restore safety backup',
                )}
                action={
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    <input
                      ref={restoreFileInputRef}
                      type="file"
                      accept=".injzbk"
                      style={{ display: 'none' }}
                      onChange={(e) => {
                        const file = e.target.files?.[0] ?? null;
                        e.target.value = '';
                        if (file) {
                          setRestoreTarget(null);
                          setRestoreUploadFile(file);
                        }
                      }}
                    />
                    <Button
                      size="compact"
                      variant="secondary"
                      icon="upload"
                      loading={restoring}
                      onClick={() => restoreFileInputRef.current?.click()}
                    >
                      {t('استعادة من ملف', 'Restore from File')}
                    </Button>
                    <Button
                      size="compact"
                      variant="primary"
                      icon="shield"
                      loading={submitting}
                      onClick={() => void handleCreateBackup()}
                    >
                      {t('إنشاء نسخة الآن', 'Create Backup Now')}
                    </Button>
                  </div>
                }
                noPadding
              >
                <DataTable
                  columns={backupCols}
                  rows={backups}
                  rowKey={(b) => String(b.id)}
                  loading={loading}
                  emptyTitle={t('لا توجد نسخ احتياطية منشأة بعد — اضغط «إنشاء نسخة الآن» لأخذ أول نسخة.', 'No backups yet — click "Create Backup Now" to create your first snapshot.')}
                />
              </Surface>

              <Surface
                title={t('منطقة الخطر: إعادة تهيئة قاعدة البيانات بالكامل', 'Danger Zone: Full Database Reset')}
                subtitle={t(
                  'يحذف كافة الفروع الإضافية، الموظفين، الأصناف، الطلبات، الفواتير، الورديات، المخزون، وسجلات الأنشطة. يحتفظ بتفعيل الترخيص، النسخ الاحتياطية، تقارير الأخطاء، وحساب المالك الحالي.',
                  'Deletes all extra branches, staff, products, orders, invoices, shifts, inventory, and logs. Preserves license activation, backups, error reports, and the active Owner account.',
                )}
              >
                <div style={{ display: 'grid', gap: 12 }}>
                  <Alert tone="bad" title={t('إجراء حساس لا يمكن التراجع عنه تلقائياً', 'Irreversible Operation')}>
                    {t(
                      'سيقوم النظام بأخذ نسخة احتياطية مشفرة تلقائياً قبل التنفيذ لحماية بياناتك. يرجى التأكد قبل المتابعة.',
                      'An encrypted safety backup will be taken automatically before wiping data.',
                    )}
                  </Alert>
                  <div style={{ display: 'flex', justifyContent: 'flex-start' }}>
                    <Button
                      type="button"
                      variant="danger"
                      icon="trash"
                      onClick={() => {
                        setResetDbPassword('');
                        setResetDbConfirmText('');
                        setResetDbSeedSample(false);
                        setResetDbOpen(true);
                      }}
                    >
                      {t('إعادة تهيئة قاعدة البيانات بالكامل', 'Reset Full Database')}
                    </Button>
                  </div>
                </div>
              </Surface>
            </>
          )}

          {settingsSubTab === 'updates' && <UpdatesWorkspaceView />}

          {settingsSubTab === 'ai' && <AiMenuSettingsCard />}

          {settingsSubTab === 'diagnostics' && (
            <>
              <ErrorReportsSettingsSection mode="owner" />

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
        </div>
      )}

      {/* Full Database Reset Dialog (Owner Only) */}
      <Dialog
        open={resetDbOpen}
        onClose={() => !resetDbBusy && setResetDbOpen(false)}
        title={t('تأكيد إعادة تهيئة قاعدة البيانات بالكامل', 'Confirm Full Database Reset')}
        footer={
          <>
            <Button variant="secondary" disabled={resetDbBusy} onClick={() => setResetDbOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              type="submit"
              form="owner-reset-db-form"
              variant="danger"
              icon="trash"
              loading={resetDbBusy}
              disabled={
                resetDbBusy ||
                !resetDbPassword ||
                (resetDbConfirmText.trim().toUpperCase() !== 'RESET' &&
                  resetDbConfirmText.trim() !== 'إعادة تهيئة')
              }
            >
              {t('تنفيذ إعادة التهيئة النهائية', 'Execute Full Reset')}
            </Button>
          </>
        }
      >
        <form id="owner-reset-db-form" className="own-form-grid" onSubmit={(e) => void handleResetDatabase(e)}>
          <Alert tone="bad">
            {t(
              'سيتم مسح جميع الطلبات والفواتير والأصناف والمخزون والموظفين وإعادة النظام لحالة نظيفة مع الاحتفاظ بجلستك الحالية وتفعيل النظام والنسخ الاحتياطية وتقارير الأخطاء.',
              'All orders, invoices, catalog items, inventory, and other users will be wiped. Your active Owner session, license activation, backups, and error reports will be preserved.',
            )}
          </Alert>
          <Input
            label={t('كلمة مرور حساب المالك الحالي', 'Current Owner Password')}
            type="password"
            required
            value={resetDbPassword}
            onChange={(e) => setResetDbPassword(e.target.value)}
          />
          <Input
            label={t('اكتب RESET أو إعادة تهيئة للتأكيد', 'Type RESET or إعادة تهيئة to confirm')}
            required
            value={resetDbConfirmText}
            onChange={(e) => setResetDbConfirmText(e.target.value)}
            placeholder="RESET"
          />
          <Switch
            checked={resetDbSeedSample}
            label={t('إضافة قائمة أصناف وطاولات تجريبية افتراضية', 'Seed default sample menu & tables')}
            onChange={setResetDbSeedSample}
          />
        </form>
      </Dialog>

      {/* Branch Dialog */}
      <Dialog
        open={branchDialogOpen}
        onClose={closeBranchDialog}
        title={editingBranch ? t('تعديل بيانات الفرع', 'Edit Branch') : t('إضافة فرع جديد', 'Add Branch')}
        footer={
          <>
            <Button variant="secondary" onClick={closeBranchDialog}>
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
        size="sm"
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

      {/* Owner User Dialog */}
      <Dialog
        open={userDialogOpen}
        onClose={() => setUserDialogOpen(false)}
        size="lg"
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
          {!editingUser ? (
            <div className="own-form-2">
              <Input label={t('الاسم الكامل', 'Full Name')} required value={usrName} onChange={(e) => setUsrName(e.target.value)} />
              <Input label={t('اسم المستخدم', 'Username')} required mono value={usrUsername} onChange={(e) => setUsrUsername(e.target.value)} />
            </div>
          ) : (
            <Input label={t('الاسم الكامل', 'Full Name')} required value={usrName} onChange={(e) => setUsrName(e.target.value)} />
          )}
          {!editingUser && (
            <Input
              label={t('كلمة المرور (4 أحرف أو أرقام فأكثر)', 'Password (min 4 chars)')}
              type="password"
              minLength={4}
              required
              value={usrPassword}
              onChange={(e) => setUsrPassword(e.target.value)}
            />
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
            label={t('كلمة المرور الجديدة (4 أحرف أو أرقام فأكثر)', 'New Password (min 4 chars)')}
            type="password"
            minLength={4}
            required
            value={resetUserPassword}
            onChange={(e) => setResetUserPassword(e.target.value)}
          />
        </form>
      </Dialog>

      <Dialog
        open={Boolean(deleteUserTarget)}
        onClose={() => setDeleteUserTarget(null)}
        size="sm"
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
            <Input label={t('الرمز الدولي للعملة', 'ISO Code')} required mono value={curCode} onChange={(e) => setCurCode(e.target.value)} />
            <Input label={t('الرمز', 'Symbol')} required value={curSymbol} onChange={(e) => setCurSymbol(e.target.value)} />
          </div>
          <Input label={t('سعر الصرف مقابل العملة الافتراضية', 'Exchange Rate')} required mono value={curRate} onChange={(e) => setCurRate(e.target.value)} />
        </form>
      </Dialog>

      {/* Branch Details Dialog */}
      <Dialog
        open={branchDetailsOpen}
        onClose={() => setBranchDetailsOpen(false)}
        size="lg"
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
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <Badge tone="accent">
                {t('الورديات المفتوحة:', 'Open Shifts:')} {branchDetails.open_shifts_count}
              </Badge>
              <Badge tone="info">
                {t('الطلبات المفتوحة:', 'Open Tickets:')} {branchDetails.open_tickets}
              </Badge>
              <Badge tone={Number(branchDetails.unpaid_cod_total) > 0 ? 'warn' : 'neutral'}>
                {t('توصيل آجل:', 'Unpaid COD:')} {moneyFmt(branchDetails.unpaid_cod_total, branchDetails.currency_symbol)}
              </Badge>
              <Badge
                tone={
                  !branchDetails.inventory_enabled
                    ? 'neutral'
                    : branchDetails.out_of_stock_count > 0
                      ? 'bad'
                      : branchDetails.low_stock_count > 0
                        ? 'warn'
                        : 'good'
                }
              >
                {branchDetails.inventory_enabled
                  ? t(
                      `تنبيهات المخزون: ${branchDetails.out_of_stock_count} نافذ · ${branchDetails.low_stock_count} منخفض`,
                      `Stock: ${branchDetails.out_of_stock_count} out · ${branchDetails.low_stock_count} low`,
                    )
                  : t('المخزون: معطّل', 'Inventory: Off')}
              </Badge>
              <Badge tone={branchDetails.has_custom_settings ? 'accent' : 'neutral'}>
                {branchDetails.has_custom_settings
                  ? t('إعدادات مخصصة للفرع', 'Custom Branch Settings')
                  : t('إعدادات افتراضية', 'Default Settings')}
              </Badge>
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
                  { key: 'status', header: t('الحالة', 'Status'), render: (r) => <Badge tone={r.status === 'available' ? 'good' : 'warn'}>{r.status === 'available' ? t('متاحة', 'Available') : r.status === 'occupied' ? t('مشغولة', 'Occupied') : t('محجوزة', 'Reserved')}</Badge> },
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

      <Dialog
        open={Boolean(restoreTarget || restoreUploadFile)}
        onClose={() => {
          if (!restoring) {
            setRestoreTarget(null);
            setRestoreUploadFile(null);
          }
        }}
        size="sm"
        title={t('تأكيد استعادة النسخة الاحتياطية', 'Confirm Backup Restore')}
        footer={
          <>
            <Button
              variant="secondary"
              disabled={restoring}
              onClick={() => {
                setRestoreTarget(null);
                setRestoreUploadFile(null);
              }}
            >
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              loading={restoring}
              onClick={() => void handleConfirmRestore()}
            >
              {t('تأكيد الاستعادة الآن', 'Confirm Restore')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 10 }}>
          <Alert tone="warn">
            {t(
              'سيتم استبدال البيانات والإعدادات الحالية بمحتوى هذه النسخة، مع حفظ نسخة أمان تلقائية من الحالة الحالية قبل الاستعادة مباشرةً. لن يتم تسجيل خروجك.',
              'Current data and settings will be replaced by this backup. An automatic safety backup will be created first and your session will remain active.',
            )}
          </Alert>
          <div className="ids-mono ids-muted" style={{ fontSize: 12 }}>
            {restoreTarget?.filename ?? restoreUploadFile?.name ?? ''}
          </div>
        </div>
      </Dialog>
    </div>
  );
}
