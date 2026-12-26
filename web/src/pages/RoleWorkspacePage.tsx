import { useEffect, useMemo, useState } from 'react';
import {
  Alert,
  AppShell,
  Badge,
  Button,
  StatCard,
  Surface,
  type NavItem,
} from '../components/iids';
import { apiClient, type NodeInfoPayload, type UserRole } from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';
import { useTheme } from '../lib/theme';
import { useRealtimeState, useRealtimeReload, appRealtime } from '../lib/realtime';
import { BranchManagerView } from './BranchManagerView';
import { CashierPosView } from './CashierPosView';
import { CashierReservationsPanel } from '../components/CashierReservationsPanel';
import { KitchenDisplayView } from './KitchenDisplayView';
import { OwnerWorkspaceView } from './OwnerWorkspaceView';
import { PrintersWorkspaceView } from './PrintersWorkspaceView';
import { ProfileWorkspaceView } from './ProfileWorkspaceView';
import { WaiterFloorView } from './WaiterFloorView';
import { WaiterReadyNotifier } from '../components/WaiterReadyNotifier';
import { ManagerApprovalNotifier } from '../components/ManagerApprovalNotifier';

function buildNavForRole(
  role: UserRole,
  t: (ar: string, en: string) => string,
  pendingApprovalsCount = 0,
): NavItem[] {
  switch (role) {
    case 'owner':
      return [
        { id: 'overview', label: t('الإدارة', 'Overview'), icon: 'store' },
        { id: 'branches', label: t('الفروع', 'Branches'), icon: 'globe' },
        { id: 'users', label: t('المستخدمون', 'Users'), icon: 'users' },
        { id: 'catalog', label: t('القائمة والوحدات', 'Catalog & Units'), icon: 'coffee' },
        { id: 'inventory', label: t('المخزون والمواد', 'Inventory'), icon: 'layers' },
        { id: 'orders', label: t('الطلبات', 'Orders'), icon: 'orders' },
        { id: 'approvals', label: t('طلبات الموافقة', 'Approvals'), icon: 'bell', badge: pendingApprovalsCount },
        { id: 'reports', label: t('التقارير', 'Reports'), icon: 'orders' },
        { id: 'settings', label: t('الإعدادات', 'Settings'), icon: 'settings' },
        { id: 'profile', label: t('الملف الشخصي', 'Profile'), icon: 'users' },
      ];
    case 'branch_manager':
      return [
        { id: 'overview', label: t('الفرع', 'Branch'), icon: 'store' },
        { id: 'staff', label: t('الموظفون', 'Staff'), icon: 'users' },
        { id: 'availability', label: t('القائمة والتسعير والتوفر', 'Catalog & Availability'), icon: 'all' },
        { id: 'inventory', label: t('المخزون', 'Inventory'), icon: 'layers' },
        { id: 'tables', label: t('الصالة والطاولات والحجوزات', 'Tables, Floor & Bookings'), icon: 'table' },
        { id: 'orders', label: t('الطلبات والفواتير', 'Orders & Invoices'), icon: 'orders' },
        { id: 'approvals', label: t('طلبات الموافقة', 'Approvals'), icon: 'bell', badge: pendingApprovalsCount },
        { id: 'reports', label: t('التقارير المالية', 'Financial Reports'), icon: 'orders' },
        { id: 'settings', label: t('إعدادات الفرع', 'Branch Settings'), icon: 'settings' },
        { id: 'profile', label: t('الملف الشخصي', 'Profile'), icon: 'users' },
      ];
    case 'cashier':
      return [
        { id: 'overview', label: t('نقطة البيع والتحصيل', 'POS Terminal'), icon: 'pos' },
        { id: 'orders', label: t('الطلبات والفواتير', 'Orders & Invoices'), icon: 'orders' },
        { id: 'reservations', label: t('حجوزات الطاولات', 'Reservations'), icon: 'table' },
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
    activation,
    branches,
    selectedBranchId,
    setSelectedBranchId,
    accessMode,
    remoteReadOnly,
    refreshBootstrap,
    logout,
  } = useAuth();
  const { lang, toggleLang, setNumeralSystem, t, roleLabel } = useI18n();
  const { theme, toggleTheme } = useTheme();

  const [activeNav, setActiveNav] = useState('overview');
  const [loggingOut, setLoggingOut] = useState(false);
  const [nodeInfo, setNodeInfo] = useState<NodeInfoPayload | null>(null);
  const [portBannerDismissed, setPortBannerDismissed] = useState(false);
  const [pendingApprovalsCount, setPendingApprovalsCount] = useState(0);
  const wsState = useRealtimeState();

  useEffect(() => {
    if (!user || (user.role !== 'owner' && user.role !== 'branch_manager' && user.role !== 'cashier')) {
      return;
    }
    let active = true;
    void apiClient
      .getNodeInfo()
      .then((info) => {
        if (active) setNodeInfo(info);
      })
      .catch(() => {
        // ignore non-critical node probe failures
      });
    return () => {
      active = false;
    };
  }, [user?.id, user?.role]);

  useEffect(() => {
    if (!user) return;
    let active = true;
    const bid = selectedBranchId ?? user.branch_id ?? null;
    void apiClient
      .getDisplayPreferences(bid)
      .then((prefs) => {
        if (active && prefs?.numeral_system) {
          setNumeralSystem(prefs.numeral_system);
        }
      })
      .catch(() => {
        // keep current numeral preference
      });
    return () => {
      active = false;
    };
  }, [user?.id, selectedBranchId, user?.branch_id]);

  useRealtimeReload(
    (ev) => ev.event === 'settings_updated',
    () => {
      if (!user) return;
      const bid = selectedBranchId ?? user.branch_id ?? null;
      void apiClient
        .getDisplayPreferences(bid)
        .then((prefs) => {
          if (prefs?.numeral_system) setNumeralSystem(prefs.numeral_system);
        })
        .catch(() => {});
    },
  );

  const navItems = useMemo(() => {
    if (!user) return [];
    return buildNavForRole(user.role, t, pendingApprovalsCount);
  }, [user, lang, pendingApprovalsCount]);

  if (!user) return null;

  const activeBranch = branches.find((b) => b.id === selectedBranchId);
  const posBranchId = selectedBranchId ?? user.branch_id ?? branches[0]?.id ?? null;
  const isOwnerWorkspaceView =
    user.role === 'owner' &&
    (activeNav === 'overview' ||
      activeNav === 'branches' ||
      activeNav === 'catalog' ||
      activeNav === 'inventory' ||
      activeNav === 'approvals' ||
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
      activeNav === 'approvals' ||
      activeNav === 'reports' ||
      activeNav === 'settings');
  const isCashierPosView =
    (user.role === 'cashier' &&
      activeNav !== 'profile' &&
      activeNav !== 'printers' &&
      activeNav !== 'reservations') ||
    ((user.role === 'owner' || user.role === 'branch_manager') && activeNav === 'orders');
  const isCashierReservationsView = user.role === 'cashier' && activeNav === 'reservations';
  const isWaiterFloorView = user.role === 'waiter' && activeNav !== 'profile';
  const isKitchenView = user.role === 'employee' && activeNav !== 'profile';
  const isPrintersView = user.role === 'cashier' && activeNav === 'printers';
  const isProfileView = activeNav === 'profile';
  const viewportFit = isCashierPosView && (activeNav === 'overview' || activeNav === 'pos');
  const showRemoteBanner = accessMode === 'remote';
  const showTrialBanner = Boolean(
    activation?.activated &&
      (activation.license_mode === 'trial' ||
        (activation.days_remaining !== null && activation.days_remaining <= 5)),
  );
  const showPortBanner = Boolean(
    nodeInfo &&
      nodeInfo.preferred_port &&
      nodeInfo.bind_port !== nodeInfo.preferred_port &&
      !portBannerDismissed,
  );
  const hasTopBanners = showRemoteBanner || showTrialBanner || showPortBanner;
  const hideOuterHead =
    isOwnerWorkspaceView ||
    isBranchManagerView ||
    (isCashierPosView && (activeNav === 'overview' || activeNav === 'pos' || activeNav === 'drivers')) ||
    isCashierReservationsView ||
    isWaiterFloorView ||
    isKitchenView ||
    isPrintersView ||
    isProfileView;

  async function handleLogout() {
    setLoggingOut(true);
    try {
      await logout();
    } finally {
      setLoggingOut(false);
    }
  }

  return (
    <AppShell
      navItems={navItems}
      activeNav={activeNav}
      onSelectNav={setActiveNav}
      navAriaLabel={t('القائمة الجانبية للدور', 'Role Navigation')}
      wordmarkSub={t('نظام إدارة الكافيهات ونقاط البيع', 'INJEZLY CAFE POS')}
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
            ? t('متصل مباشر', 'Connected')
            : wsState === 'reconnecting'
              ? t('جاري المزامنة...', 'Syncing...')
              : t('غير متصل', 'Offline')
      }
      onReconnect={() => appRealtime.forceReconnect()}
      reconnectTitle={t('انقر لتحديث الاتصال الفوري', 'Click to refresh connection')}
      lang={lang}
      onToggleLang={toggleLang}
      theme={theme}
      onToggleTheme={toggleTheme}
      viewportFit={viewportFit}
      onLogout={() => void handleLogout()}
      logoutLabel={t('خروج', 'Logout')}
      logoutLoading={loggingOut}
    >
      {hasTopBanners && (
        <div className="ids-shell-banners">
          {showRemoteBanner && (
            <Alert
              tone={remoteReadOnly ? 'warn' : 'info'}
              title={
                remoteReadOnly
                  ? t('وضع المتابعة عن بُعد — قراءة فقط', 'Remote Monitoring Mode — Read-Only (VPN)')
                  : t('متصل عن بُعد عبر الشبكة الخاصة المشفّرة', 'Connected Remotely via Private VPN')
              }
            >
              {remoteReadOnly
                ? t(
                    'أنت تتصفح النظام الآن من خارج الشبكة المحلية في وضع المراقبة فقط (التعديل والحذف معطلان من الإعدادات).',
                    'You are viewing from outside the local network in read-only monitoring mode (modifications are disabled by policy).',
                  )
                : t(
                    'أنت متصل الآن بأمان من خارج الشبكة المحلية للمكان.',
                    'You are securely connected from outside the local venue network.',
                  )}
            </Alert>
          )}

          {showTrialBanner && activation && (
            <Alert
              tone={
                activation.days_remaining !== null && activation.days_remaining <= 3
                  ? 'warn'
                  : 'info'
              }
              title={
                activation.license_mode === 'trial'
                  ? t(
                      `فترة تجربة مجانية — متبقي ${activation.days_remaining ?? 0} يوم`,
                      `Free Trial — ${activation.days_remaining ?? 0} days remaining`,
                    )
                  : t(
                      `تنبيه قرب انتهاء الاشتراك — متبقي ${activation.days_remaining ?? 0} يوم`,
                      `License Expiring Soon — ${activation.days_remaining ?? 0} days remaining`,
                    )
              }
            >
              <div
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  gap: 12,
                  flexWrap: 'wrap',
                }}
              >
                <span>
                  {user.role === 'owner'
                    ? t(
                        'يمكنك تجديد أو ترقية الاشتراك في أي وقت من الإعدادات ← الترخيص والاشتراك.',
                        'You can renew or upgrade anytime from Settings → License & Plan.',
                      )
                    : t(
                        'يرجى إبلاغ مالك النظام لتجديد الاشتراك قبل انتهاء المدة لتفادي توقف العمل.',
                        'Please notify the system owner to renew before expiry to avoid interruption.',
                      )}
                </span>
                {user.role === 'owner' && (
                  <Button size="compact" variant="secondary" icon="key" onClick={() => setActiveNav('settings')}>
                    {t('إدارة الترخيص', 'Manage License')}
                  </Button>
                )}
              </div>
            </Alert>
          )}

          {showPortBanner && nodeInfo && (
            <Alert
              tone="warn"
              title={t(
                `يعمل النظام الآن على المنفذ ${nodeInfo.bind_port} بدلاً من ${nodeInfo.preferred_port}`,
                `Server running on port ${nodeInfo.bind_port} instead of ${nodeInfo.preferred_port}`,
              )}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
                <span>
                  {t(
                    `البورت الافتراضي (${nodeInfo.preferred_port}) مستخدم من برنامج آخر. استخدم الرابط التالي على شاشة الباريستا والأجهزة الفرعية: `,
                    `Default port (${nodeInfo.preferred_port}) is occupied by another app. Use this URL on Kitchen/Waiter devices: `,
                  )}
                  <strong dir="ltr">{nodeInfo.lan_urls[0] ?? `http://127.0.0.1:${nodeInfo.bind_port}`}</strong>
                </span>
                <Button size="compact" variant="secondary" onClick={() => setPortBannerDismissed(true)}>
                  {t('إخفاء', 'Dismiss')}
                </Button>
              </div>
            </Alert>
          )}
        </div>
      )}

      {(user.role === 'owner' || user.role === 'branch_manager') && activeNav !== 'approvals' && (
        <ManagerApprovalNotifier
          branchId={user.role === 'owner' ? selectedBranchId : posBranchId}
          onPendingCountChange={setPendingApprovalsCount}
          onOpenApprovals={() => setActiveNav('approvals')}
        />
      )}

      {!hideOuterHead && (
        <div className="ids-page-head">
          <div>
            <div className="ids-eyebrow">{roleLabel(user.role)}</div>
            <h1>{t(`مرحباً، ${user.name}`, `Welcome, ${user.name}`)}</h1>
            <p>
              {activeBranch
                ? t(`نطاق العمل النشط: ${activeBranch.name}`, `Active Branch Scope: ${activeBranch.name}`)
                : user.role === 'owner'
                  ? t('نطاق العمل النشط: الإدارة العامة لكل الفروع', 'Active Scope: All Branches Overview')
                  : t('لم يتم تعيين فرع لهذا الحساب', 'No branch assigned')}
            </p>
          </div>

          <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
            <Badge tone="info" mono>
              {health?.version ?? 'v0.2.0-beta.34'}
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
            activeNav === 'approvals' ||
            activeNav === 'reports' ||
            activeNav === 'users' ||
            activeNav === 'settings'
              ? activeNav
              : 'overview'
          }
          selectedBranchId={selectedBranchId}
          currentUserId={user.id}
          onBranchesUpdated={() => void refreshBootstrap()}
          onNavigateTab={(next) => setActiveNav(next)}
        />
      ) : isBranchManagerView ? (
        <BranchManagerView
          tab={
            activeNav === 'inventory' ||
            activeNav === 'availability' ||
            activeNav === 'staff' ||
            activeNav === 'tables' ||
            activeNav === 'approvals' ||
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
      ) : isPrintersView ? (
        <PrintersWorkspaceView branchId={posBranchId} userRole={user.role} />
      ) : isKitchenView ? (
        <KitchenDisplayView branchId={posBranchId} userRole={user.role} />
      ) : isWaiterFloorView ? (
        <>
          <WaiterReadyNotifier
            branchId={posBranchId}
            onOpenOrders={() => setActiveNav('orders')}
          />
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
        </>
      ) : isCashierReservationsView ? (
        <CashierReservationsPanel branchId={posBranchId} readOnly={user.role !== 'cashier'} />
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
        <Surface title={navItems.find((n) => n.id === activeNav)?.label}>
          <Alert tone="info">
            {t('اختر قسماً آخر من القائمة الجانبية للمتابعة.', 'Select another section from the sidebar to continue.')}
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
                  ? t(`الفرع #${selectedBranchId}`, `Branch #${selectedBranchId}`)
                  : t('صلاحية شاملة', 'Global Owner Scope')
              }
              icon="store"
              tone="info"
            />
          </div>

          <div className="ids-grid-2">
            <Surface title={t('تفاصيل الحساب الحالي', 'Current Account')}>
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
                  <span>{user.branch_name ?? t('جميع الفروع', 'All Branches')}</span>
                </div>
              </div>
            </Surface>

            <Surface title={t('الفروع المتاحة لهذا الحساب', 'Authorized Branches')}>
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
        </>
      )}
    </AppShell>
  );
}
