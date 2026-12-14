import { useMemo, useState } from 'react';
import {
  Alert,
  AppShell,
  Badge,
  Button,
  DataTable,
  StatCard,
  Surface,
  useToast,
  type NavItem,
  type TableColumn,
} from '../components/iids';
import { apiClient, ApiError, type UserRole } from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';
import { useRealtimeState, appRealtime } from '../lib/realtime';
import { BranchManagerView } from './BranchManagerView';
import { CashierPosView } from './CashierPosView';
import { KitchenDisplayView } from './KitchenDisplayView';
import { OwnerWorkspaceView } from './OwnerWorkspaceView';
import { PrintersWorkspaceView } from './PrintersWorkspaceView';
import { ProfileWorkspaceView } from './ProfileWorkspaceView';
import { UpdatesWorkspaceView } from './UpdatesWorkspaceView';
import { WaiterFloorView } from './WaiterFloorView';

interface StageRow {
  id: string;
  version: string;
  nameAr: string;
  nameEn: string;
  state: 'done' | 'current' | 'planned';
}

const MIGRATION_STAGES: StageRow[] = [
  { id: '0', version: 'v0.1.0-alpha.0', nameAr: 'التأسيس، Rust Workspace، وCI/CD', nameEn: 'Foundation, Workspace & CI/CD', state: 'done' },
  { id: '1', version: 'v0.1.0-alpha.1', nameAr: 'قاعدة PostgreSQL (27 جدولاً) والمصادقة', nameEn: 'PostgreSQL Schema & Auth', state: 'done' },
  { id: '2', version: 'v0.1.0-alpha.2', nameAr: 'مكونات IIDS الموحدة وتسجيل الدخول', nameEn: 'IIDS Shared Kit & Login', state: 'done' },
  { id: '3', version: 'v0.1.0-alpha.3', nameAr: 'الشريحة الأولى: الكاشير والفواتير', nameEn: 'Cashier POS Vertical Slice', state: 'done' },
  { id: '4', version: 'v0.1.0-alpha.4', nameAr: 'النادل والمطبخ اللحظي WebSockets', nameEn: 'Waiter, Floor & Live KDS', state: 'done' },
  { id: '5', version: 'v0.1.0-alpha.5', nameAr: 'لوحة مدير الفرع والمخزون', nameEn: 'Branch Manager & Inventory', state: 'done' },
  { id: '6', version: 'v0.1.0-alpha.6', nameAr: 'لوحة المالك، التقارير، والنسخ المشفر', nameEn: 'Owner, Reports & Encrypted Backups', state: 'done' },
  { id: '7', version: 'v0.1.0-alpha.7', nameAr: 'الطباعة الحرارية ESC/POS وتغليف Tauri', nameEn: 'Native ESC/POS & Tauri Bundle', state: 'done' },
  { id: '8', version: 'v0.2.0-beta.4', nameAr: 'تثبيت Beta، PostgreSQL المدمج وInno Setup الشامل', nameEn: 'Beta Hardening, Embedded DB & All-in-One Setup', state: 'done' },
  { id: '9', version: 'v0.2.0-beta.7', nameAr: 'إدارة طلبات الطاولات والتحرير للكاشير وفصل صلاحيات الأدوار', nameEn: 'Table Order Flow, Cashier Release & Role Separation', state: 'done' },
  { id: '10', version: 'v0.2.0-beta.8', nameAr: 'استكمال التطابق، ترقيم الجداول، التقارير والملف الشخصي', nameEn: 'Parity Completion, Table Pagination, Branch Reports & Profile', state: 'done' },
  { id: '11', version: 'v0.2.0-beta.9', nameAr: 'تطوير واجهة النادل، محرر الطلبات، قراءة الباريستا، وضبط الحجوزات', nameEn: 'Waiter Touch UX, Full-Page Order Editor, Read-Only Barista & Reservation Guards', state: 'done' },
  { id: '12', version: 'v0.2.0-beta.10', nameAr: 'تحويل النظام بالكامل إلى WebSocket الثنائي والمزامنة اللحظية الشاملة', nameEn: 'Full-System Bidirectional WebSocket Transport & Live Real-Time Sync', state: 'done' },
  { id: '13', version: 'v0.2.0-beta.11', nameAr: 'إعادة هيكلة دورة البيع والتوصيل والباريستا ونقطة البيع ذات الشاشة الواحدة', nameEn: 'POS One-Screen Checkout, Delivery Drivers, Barista Keypad & Strict RBAC', state: 'done' },
  { id: '14', version: 'v0.2.0-beta.12', nameAr: 'محرك الطباعة الصامت المدمج (بديل QZ Tray) وقوالب الفاتورة والمطبخ المطابقة', nameEn: 'Embedded WebView2 Silent Print Engine & Legacy Receipt / Kitchen Ticket Parity', state: 'done' },
  { id: '15', version: 'v0.2.0-beta.13', nameAr: 'إصلاح تعذر تشغيل الخادم المحلي ونظام التشخيص التلقائي للأخطاء', nameEn: 'Embedded DB Startup Fix & Live Auto-Diagnostics System', state: 'done' },
  { id: '16', version: 'v0.2.0-beta.14', nameAr: 'الضبط الذكي لحجم الطباعة عبر التعريف والتحكم اليدوي وتبسيط الإعدادات', nameEn: 'Smart Driver Auto-Profiling, Manual Receipt Calibration & Simplified Printer UI', state: 'done' },
  { id: '17', version: 'v0.2.0-beta.15', nameAr: 'معاينة PDF مطابقة 100% لمحرك الطباعة وضبط تلقائي حي من تعريف الطابعة', nameEn: 'Driver-Exact WYSIWYG PDF Preview & Live GDI Driver Auto-Calibration', state: 'done' },
  { id: '18', version: 'v0.2.0-beta.16', nameAr: 'نظام الوردية وتقاريرها (حراري/A4)، إدخال الطيّار، وإنهاء التوصيل بالكيبورد للباريستا', nameEn: 'Cashier Shifts & Thermal/A4 Reports, Delivery Drivers Input & Barista KDS Delivery Bump', state: 'done' },
  { id: '19', version: 'v0.2.0-beta.17', nameAr: 'جسر الاتصال الداخلي (IPC) وتجاوز تعارض المنافذ وبروكسي WebView2 لمنع خطأ NETWORK_UNREACHABLE نهائياً', nameEn: 'In-Process IPC Bridge, Smart Port Probe & WebView2 Proxy Bypass (Permanent Offline Fix)', state: 'done' },
  { id: '20', version: 'v0.2.0-beta.18', nameAr: 'إشعارات علوية متحركة، ملاحظات الأصناف، حفظ السلة، قسم الطيارين، تعديل الطلب بالباريستا، ومحرر تصميم الفاتورة وتكبير QR للكاشير', nameEn: 'Top-Center Brand Toasts, Item Notes, Persistent Cart, Cashier Drivers Hub, Order Edit, Barista Dine-in Bump & Receipt Designer', state: 'done' },
  { id: '21', version: 'v0.2.0-beta.19', nameAr: 'المخزون الشامل للمالك والمواد الخام ووحدات القياس، بطاقات القائمة الموحدة وإعدادات الفرع، حظر البيع بدون وردية وتصفير العداد، إعادة اتصال WebSocket التلقائي، وخيارات المدفوع والباقي بالفاتورة', nameEn: 'Owner Inventory & Transfers, Raw Materials, Units & Recipes, Card Catalog UI, Branch Settings, Open-Shift Guard, Order Counter Reset, Auto WS Reconnect & Invoice Paid/Change Toggles', state: 'current' },
];

function buildNavForRole(role: UserRole, t: (ar: string, en: string) => string): NavItem[] {
  switch (role) {
    case 'owner':
      return [
        { id: 'overview', label: t('الإدارة', 'Overview'), icon: 'store' },
        { id: 'branches', label: t('الفروع', 'Branches'), icon: 'globe' },
        { id: 'users', label: t('المستخدمون', 'Users'), icon: 'users' },
        { id: 'catalog', label: t('القائمة والوحدات', 'Catalog & Units'), icon: 'coffee' },
        { id: 'inventory', label: t('المخزون والمواد', 'Inventory'), icon: 'layers' },
        { id: 'orders', label: t('الطلبات', 'Orders'), icon: 'orders' },
        { id: 'reports', label: t('التقارير', 'Reports'), icon: 'orders' },
        { id: 'settings', label: t('الإعدادات', 'Settings'), icon: 'settings' },
        { id: 'updates', label: t('التحديثات', 'Updates'), icon: 'download' },
        { id: 'profile', label: t('الملف الشخصي', 'Profile'), icon: 'users' },
      ];
    case 'branch_manager':
      return [
        { id: 'overview', label: t('الفرع', 'Branch'), icon: 'store' },
        { id: 'staff', label: t('الموظفون', 'Staff'), icon: 'users' },
        { id: 'availability', label: t('القائمة والتسعير والتوفر', 'Catalog & Availability'), icon: 'all' },
        { id: 'inventory', label: t('المخزون', 'Inventory'), icon: 'layers' },
        { id: 'tables', label: t('إدارة الطاولات', 'Manage Tables'), icon: 'table' },
        { id: 'floor', label: t('صالة الطاولات', 'Floor View'), icon: 'dine' },
        { id: 'requests', label: t('الحجوزات وطلبات الطاولات', 'Bookings & Requests'), icon: 'dine' },
        { id: 'orders', label: t('الطلبات والفواتير', 'Orders & Invoices'), icon: 'orders' },
        { id: 'reports', label: t('التقارير المالية', 'Financial Reports'), icon: 'orders' },
        { id: 'settings', label: t('إعدادات الفرع', 'Branch Settings'), icon: 'settings' },
        { id: 'profile', label: t('الملف الشخصي', 'Profile'), icon: 'users' },
      ];
    case 'cashier':
      return [
        { id: 'overview', label: t('نقطة البيع والتحصيل', 'POS Terminal'), icon: 'pos' },
        { id: 'orders', label: t('الطلبات والفواتير', 'Orders & Invoices'), icon: 'orders' },
        { id: 'drivers', label: t('الطيارين', 'Drivers'), icon: 'delivery' },
        { id: 'shift', label: t('الوردية', 'Shift'), icon: 'shift' },
        { id: 'printers', label: t('الطابعات', 'Printers'), icon: 'printer' },
        { id: 'profile', label: t('الملف الشخصي', 'Profile'), icon: 'users' },
      ];
    case 'waiter':
      return [
        { id: 'overview', label: t('الطاولات', 'Tables'), icon: 'table' },
        { id: 'orders', label: t('الطلبات', 'Orders'), icon: 'orders' },
        { id: 'requests', label: t('الحجوزات وطلبات الطاولات', 'Bookings & Requests'), icon: 'dine' },
        { id: 'profile', label: t('الملف الشخصي', 'Profile'), icon: 'users' },
      ];
    case 'employee':
      return [
        { id: 'overview', label: t('شاشة الباريستا', 'Barista Display'), icon: 'kitchen' },
        { id: 'profile', label: t('الملف الشخصي', 'Profile'), icon: 'users' },
      ];
  }
}

export function RoleWorkspacePage() {
  const {
    user,
    health,
    redirectPath,
    branches,
    selectedBranchId,
    setSelectedBranchId,
    refreshBootstrap,
    logout,
  } = useAuth();
  const { lang, isAr, toggleLang, t, roleLabel } = useI18n();
  const { pushToast } = useToast();

  const [activeNav, setActiveNav] = useState('overview');
  const [loggingOut, setLoggingOut] = useState(false);
  const [guardCheckResult, setGuardCheckResult] = useState<string | null>(null);
  const [guardChecking, setGuardChecking] = useState(false);
  const wsState = useRealtimeState();

  const navItems = useMemo(() => {
    if (!user) return [];
    return buildNavForRole(user.role, t);
  }, [user, lang]);

  if (!user) return null;

  const activeBranch = branches.find((b) => b.id === selectedBranchId);
  const posBranchId = selectedBranchId ?? user.branch_id ?? branches[0]?.id ?? null;
  const isOwnerWorkspaceView =
    user.role === 'owner' &&
    (activeNav === 'overview' ||
      activeNav === 'branches' ||
      activeNav === 'catalog' ||
      activeNav === 'inventory' ||
      activeNav === 'reports' ||
      activeNav === 'users' ||
      activeNav === 'settings');
  const isBranchManagerView =
    user.role === 'branch_manager' &&
    (activeNav === 'overview' ||
      activeNav === 'inventory' ||
      activeNav === 'availability' ||
      activeNav === 'staff' ||
      activeNav === 'tables' ||
      activeNav === 'reports' ||
      activeNav === 'settings');
  const isCashierPosView =
    (user.role === 'cashier' && activeNav !== 'profile' && activeNav !== 'printers') ||
    ((user.role === 'owner' || user.role === 'branch_manager') && activeNav === 'orders');
  const isWaiterFloorView =
    (user.role === 'waiter' && activeNav !== 'profile') ||
    (user.role === 'branch_manager' && (activeNav === 'floor' || activeNav === 'requests'));
  const isKitchenView = user.role === 'employee' && activeNav !== 'profile';
  const isPrintersView = user.role === 'cashier' && activeNav === 'printers';
  const isUpdatesView = user.role === 'owner' && activeNav === 'updates';
  const isProfileView = activeNav === 'profile';
  const hideOuterHead =
    isOwnerWorkspaceView ||
    isBranchManagerView ||
    (isCashierPosView && (activeNav === 'overview' || activeNav === 'pos' || activeNav === 'drivers')) ||
    isWaiterFloorView ||
    isKitchenView ||
    isPrintersView ||
    isUpdatesView ||
    isProfileView;

  async function handleLogout() {
    setLoggingOut(true);
    try {
      await logout();
    } finally {
      setLoggingOut(false);
    }
  }

  async function runGuardCheck() {
    if (!user) return;
    setGuardChecking(true);
    setGuardCheckResult(null);
    try {
      if (user.role === 'owner') {
        const res = await apiClient.getOwnerPing();
        setGuardCheckResult(
          t(`نجح التحقق: الدور ${res.role} مخوّل على مستوى النظام`, `Verified: role ${res.role} authorized`),
        );
      } else {
        const res = await apiClient.getBranchScopeCheck();
        setGuardCheckResult(
          t(
            `نجح التحقق: الحساب مقيد بالفرع رقم ${res.branch_id} (${res.role})`,
            `Verified: scoped to branch #${res.branch_id} (${res.role})`,
          ),
        );
      }
      pushToast(t('تم التحقق من صلاحيات الخادم بنجاح', 'Server RBAC check passed'), 'good');
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : t('فشل الفحص', 'Check failed');
      setGuardCheckResult(msg);
      pushToast(msg, 'bad');
    } finally {
      setGuardChecking(false);
    }
  }

  const stageColumns: TableColumn<StageRow>[] = [
    { key: 'id', header: '#', numeric: true, render: (row) => row.id },
    { key: 'version', header: t('الإصدار', 'Version'), numeric: true, render: (row) => row.version },
    {
      key: 'name',
      header: t('المرحلة', 'Stage'),
      render: (row) => (isAr ? row.nameAr : row.nameEn),
    },
    {
      key: 'state',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge tone={row.state === 'planned' ? 'warn' : 'good'}>
          {row.state === 'done'
            ? t('مكتمل', 'Complete')
            : row.state === 'current'
              ? t('المرحلة الحالية', 'Current Stage')
              : t('مجدول', 'Planned')}
        </Badge>
      ),
    },
  ];

  return (
    <AppShell
      navItems={navItems}
      activeNav={activeNav}
      onSelectNav={setActiveNav}
      navAriaLabel={t('القائمة الجانبية للدور', 'Role Navigation')}
      wordmarkSub={t('نظام الكافيه ونقاط البيع · Rust', 'INDUSTRIAL CAFE POS · RUST')}
      userName={user.name}
      userRoleLabel={roleLabel(user.role)}
      branches={branches}
      selectedBranchId={selectedBranchId}
      canSwitchBranch={user.role === 'owner'}
      onSelectBranch={setSelectedBranchId}
      allBranchesLabel={
        user.role === 'owner' ? t('جميع الفروع', 'All Branches') : t('فرع غير محدد', 'Unassigned')
      }
      connectionStatus={
        health?.database !== 'connected'
          ? 'degraded'
          : wsState === 'live'
            ? 'online'
            : 'degraded'
      }
      connectionLabel={
        health?.database !== 'connected'
          ? t('تحذير', 'Degraded')
          : wsState === 'live'
            ? t('مباشر · WS', 'Live · WS')
            : wsState === 'reconnecting'
              ? t('إعادة اتصال WS', 'Syncing WS')
              : t('غير متصل', 'Offline')
      }
      onReconnect={() => appRealtime.forceReconnect()}
      reconnectTitle={t('انقر لإعادة الاتصال الفوري بالخادم', 'Click to reconnect WebSocket')}
      lang={lang}
      onToggleLang={toggleLang}
      onLogout={() => void handleLogout()}
      logoutLabel={t('خروج', 'Logout')}
      logoutLoading={loggingOut}
    >
      {!hideOuterHead && (
        <div className="ids-page-head">
          <div>
            <div className="ids-eyebrow">{roleLabel(user.role)}</div>
            <h1>
              {activeNav === 'kit'
                ? t('حزمة مكونات IIDS v1.0 المشتركة', 'IIDS v1.0 Shared Component Kit')
                : t(`مرحباً، ${user.name}`, `Welcome, ${user.name}`)}
            </h1>
            <p>
              {activeBranch
                ? t(`نطاق العمل النشط: ${activeBranch.name}`, `Active Branch Scope: ${activeBranch.name}`)
                : user.role === 'owner'
                  ? t('نطاق العمل النشط: الإدارة العامة لكل الفروع', 'Active Scope: All Branches Overview')
                  : t('لم يتم تعيين فرع لهذا الحساب', 'No branch assigned')}
            </p>
          </div>

          <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
            <Badge tone="accent" mono>
              {redirectPath ?? '/'}
            </Badge>
            <Badge tone="info" mono>
              {health?.version ?? 'v0.2.0-beta.19'}
            </Badge>
          </div>
        </div>
      )}

      {isOwnerWorkspaceView ? (
        <OwnerWorkspaceView
          tab={
            activeNav === 'branches' ||
            activeNav === 'catalog' ||
            activeNav === 'inventory' ||
            activeNav === 'reports' ||
            activeNav === 'users' ||
            activeNav === 'settings'
              ? activeNav
              : 'overview'
          }
          selectedBranchId={selectedBranchId}
          currentUserId={user.id}
          onBranchesUpdated={() => void refreshBootstrap()}
        />
      ) : isBranchManagerView ? (
        <BranchManagerView
          tab={
            activeNav === 'inventory' ||
            activeNav === 'availability' ||
            activeNav === 'staff' ||
            activeNav === 'tables' ||
            activeNav === 'reports' ||
            activeNav === 'settings'
              ? activeNav
              : 'overview'
          }
          branchId={posBranchId}
          currentUserId={user.id}
          onNavigateTab={(next) => setActiveNav(next)}
        />
      ) : isProfileView ? (
        <ProfileWorkspaceView />
      ) : isUpdatesView ? (
        <UpdatesWorkspaceView />
      ) : isPrintersView ? (
        <PrintersWorkspaceView branchId={posBranchId} userRole={user.role} />
      ) : isKitchenView ? (
        <KitchenDisplayView branchId={posBranchId} userRole={user.role} />
      ) : isWaiterFloorView ? (
        <WaiterFloorView
          tab={
            activeNav === 'requests'
              ? 'requests'
              : activeNav === 'orders'
                ? 'orders'
                : 'floor'
          }
          branchId={posBranchId}
          userRole={user.role}
          readOnly={user.role !== 'waiter'}
        />
      ) : isCashierPosView ? (
        <CashierPosView
          tab={
            activeNav === 'orders'
              ? 'orders'
              : activeNav === 'shift'
                ? 'shift'
                : activeNav === 'drivers'
                  ? 'drivers'
                  : 'pos'
          }
          branchId={posBranchId}
          operatorName={user.name}
          readOnly={user.role !== 'cashier'}
          userRole={user.role}
          onNavigateTab={(next) => setActiveNav(next)}
        />
      ) : activeNav !== 'overview' ? (
        <Surface
          title={navItems.find((n) => n.id === activeNav)?.label}
          subtitle={t('قيد التنفيذ في المراحل القادمة', 'Scheduled in upcoming Alpha stage')}
        >
          <Alert tone="info">
            {t(
              'تم تنفيذ نقطة بيع الكاشير والصالة والمطبخ اللحظي في المرحلتين 3 و4. ستتوفر إدارة المخزون والموظفين وتقارير المالك والنسخ الاحتياطي تباعاً في المراحل 5 إلى 7.',
              'Stages 3–4 deliver live Cashier POS, Floor tables/reservations, and real-time WebSocket KDS. Inventory, staff management, owner analytics, and backups follow in Stages 5–7.',
            )}
          </Alert>
        </Surface>
      ) : (
        <>
          <div className="ids-stat-grid">
            <StatCard
              label={t('الدور المصرح به', 'Authorized Role')}
              value={roleLabel(user.role)}
              hint={user.username}
              icon="shield"
              tone="accent"
            />
            <StatCard
              label={t('نطاق الفرع', 'Branch Scope')}
              value={activeBranch?.name ?? (user.role === 'owner' ? t('كل الفروع', 'All') : '—')}
              hint={
                selectedBranchId
                  ? t(`معرّف الفرع #${selectedBranchId}`, `Branch #${selectedBranchId}`)
                  : t('صلاحية شاملة', 'Global Owner Scope')
              }
              icon="store"
              tone="info"
            />
            <StatCard
              label={t('قاعدة البيانات', 'Database Engine')}
              value={health?.engine.toUpperCase() ?? 'POSTGRESQL'}
              hint={health?.database ?? 'connected'}
              icon="check"
              tone="good"
            />
            <StatCard
              label={t('إصدار المرحلة', 'Stage Build')}
              value={<span className="ids-num">beta.1</span>}
              hint="Hardening, Embedded DB & All-in-One Setup"
              icon="key"
            />
          </div>

          <div className="ids-grid-2">
            <Surface
              title={t('تفاصيل الجلسة وعزل الصلاحيات', 'Session & RBAC Diagnostics')}
              subtitle={t('بيانات حقيقية من خادم Axum + PostgreSQL', 'Live data from Axum + PostgreSQL')}
              action={
                <Button
                  variant="primary"
                  size="compact"
                  icon="shield"
                  loading={guardChecking}
                  onClick={() => void runGuardCheck()}
                >
                  {t('فحص الصلاحية على الخادم', 'Verify Guard API')}
                </Button>
              }
            >
              <div className="ids-kv-list">
                <div className="ids-kv-row">
                  <span className="ids-muted">{t('المستخدم', 'Username')}</span>
                  <span className="ids-mono">{user.username}</span>
                </div>
                <div className="ids-kv-row">
                  <span className="ids-muted">{t('البريد الإلكتروني', 'Email')}</span>
                  <span className="ids-mono">{user.email}</span>
                </div>
                <div className="ids-kv-row">
                  <span className="ids-muted">{t('الفرع المعين', 'Assigned Branch')}</span>
                  <span>{user.branch_name ?? t('غير مقيد بفرع (مالك)', 'Unrestricted (Owner)')}</span>
                </div>
                <div className="ids-kv-row">
                  <span className="ids-muted">{t('المسار التلقائي', 'Role Route')}</span>
                  <span className="ids-mono">{redirectPath}</span>
                </div>
              </div>

              {guardCheckResult && (
                <div style={{ marginTop: 14 }}>
                  <Alert tone="good">{guardCheckResult}</Alert>
                </div>
              )}
            </Surface>

            <Surface
              title={t('الفروع المتاحة لهذا الحساب', 'Authorized Branches')}
              subtitle={t('من مسار GET /api/v1/branches', 'From GET /api/v1/branches')}
            >
              {branches.length === 0 ? (
                <Alert tone="warn">
                  {t('لا توجد فروع مسجلة أو مرتبطة بهذا الحساب.', 'No branches returned for this account.')}
                </Alert>
              ) : (
                <div className="ids-kv-list">
                  {branches.map((branch) => (
                    <div key={branch.id} className="ids-kv-row">
                      <div>
                        <strong>{branch.name}</strong>
                        <div className="ids-muted" style={{ fontSize: 12 }}>
                          {branch.address}
                        </div>
                      </div>
                      <Badge tone={branch.id === selectedBranchId ? 'accent' : 'neutral'} mono>
                        #{branch.id}
                      </Badge>
                    </div>
                  ))}
                </div>
              )}
            </Surface>
          </div>

          <Surface
            title={t('خارطة مراحل التحول إلى Rust', 'Rust Migration Roadmap (Alpha)')}
            noPadding
          >
            <DataTable
              columns={stageColumns}
              rows={MIGRATION_STAGES}
              rowKey={(row) => row.id}
            />
          </Surface>
        </>
      )}
    </AppShell>
  );
}
