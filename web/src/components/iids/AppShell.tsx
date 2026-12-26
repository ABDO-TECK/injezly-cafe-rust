import { useEffect, useState, type ReactNode } from 'react';
import { Button } from './Button';
import { BrandMark, Icon, type IconName } from './Icon';

export interface NavItem {
  id: string;
  label: string;
  icon: IconName;
  badge?: number;
}

export interface ShellBranchOption {
  id: number;
  name: string;
}

export interface AppShellProps {
  navItems: NavItem[];
  activeNav: string;
  onSelectNav: (id: string) => void;
  navAriaLabel: string;
  wordmarkSub: string;
  userName: string;
  userRoleLabel: string;
  branches: ShellBranchOption[];
  selectedBranchId: number | null;
  canSwitchBranch: boolean;
  onSelectBranch?: (branchId: number | null) => void;
  allBranchesLabel?: string;
  connectionStatus: 'online' | 'degraded' | 'offline';
  connectionLabel: string;
  onReconnect?: () => void;
  reconnectTitle?: string;
  lang: 'ar' | 'en';
  onToggleLang: () => void;
  theme?: 'dark' | 'light';
  onToggleTheme?: () => void;
  viewportFit?: boolean;
  onLogout: () => void;
  logoutLabel: string;
  logoutLoading?: boolean;
  children: ReactNode;
}

export function AppShell({
  navItems,
  activeNav,
  onSelectNav,
  navAriaLabel,
  wordmarkSub,
  userName,
  userRoleLabel,
  branches,
  selectedBranchId,
  canSwitchBranch,
  onSelectBranch,
  allBranchesLabel = 'All branches',
  connectionStatus,
  connectionLabel,
  onReconnect,
  reconnectTitle,
  lang,
  onToggleLang,
  theme = 'dark',
  onToggleTheme,
  viewportFit = false,
  onLogout,
  logoutLabel,
  logoutLoading = false,
  children,
}: AppShellProps) {
  const [now, setNow] = useState(() => new Date());
  const [mobileNavOpen, setMobileNavOpen] = useState(false);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!mobileNavOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMobileNavOpen(false);
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [mobileNavOpen]);

  const handleSelectNavItem = (id: string) => {
    onSelectNav(id);
    setMobileNavOpen(false);
  };

  const bottomNavPrimary = navItems.length > 4 ? navItems.slice(0, 4) : navItems;
  const hasMoreDrawer = navItems.length > 4;
  const moreLabel = lang === 'ar' ? 'المزيد' : 'More';
  const menuLabel = lang === 'ar' ? 'القائمة' : 'Menu';
  const closeLabel = lang === 'ar' ? 'إغلاق' : 'Close';

  const initials = userName
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase() ?? '')
    .join('') || 'IC';

  const timeText = now.toLocaleTimeString(lang === 'ar' ? 'en-US' : 'en-US', {
    hour: '2-digit',
    minute: '2-digit',
  });

  const dateText = now.toLocaleDateString(lang === 'ar' ? 'ar-EG' : 'en-GB', {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
  });

  const statusClass =
    connectionStatus === 'online'
      ? 'is-online'
      : connectionStatus === 'degraded'
        ? 'is-warn'
        : 'is-offline';

  return (
    <div className={`ids-shell${viewportFit ? ' is-viewport-fit' : ''}`}>
      <aside className="ids-rail" aria-label={navAriaLabel}>
        <div className="ids-brandmark">
          <BrandMark size={38} />
        </div>

        <nav className="ids-rail-nav" aria-label={navAriaLabel}>
          {navItems.map((item) => {
            const current = item.id === activeNav;
            return (
              <button
                key={item.id}
                type="button"
                className="ids-rail-btn"
                aria-current={current ? 'page' : undefined}
                onClick={() => handleSelectNavItem(item.id)}
              >
                <Icon name={item.icon} size={19} />
                <span>{item.label}</span>
                {typeof item.badge === 'number' && item.badge > 0 && (
                  <span className="ids-rail-badge ids-num">
                    {item.badge > 99 ? '99+' : item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <div className="ids-rail-bottom">
          <div className="ids-avatar" title={`${userName} · ${userRoleLabel}`}>
            {initials}
          </div>
          <button
            type="button"
            className="ids-rail-btn"
            onClick={onLogout}
            disabled={logoutLoading}
            title={logoutLabel}
          >
            <Icon name="logout" size={18} />
            <span>{logoutLabel}</span>
          </button>
        </div>
      </aside>

      <div className="ids-main">
        <header className="ids-topbar">
          <div className="ids-brand">
            <button
              type="button"
              className="ids-mobile-menu-btn"
              aria-label={menuLabel}
              aria-expanded={mobileNavOpen}
              onClick={() => setMobileNavOpen(true)}
            >
              <Icon name="menu" size={20} />
            </button>
            <div className="ids-brand-text">
              <div className="ids-wordmark">
                {lang === 'ar' ? (
                  <>إنجزلي<b>.</b> كافيه</>
                ) : (
                  <>injezly<b>.</b> cafe</>
                )}
              </div>
              <div className="ids-eyebrow ids-wordmark-sub">{wordmarkSub}</div>
            </div>
          </div>

          <div className="ids-topbar-right">
            <div className="ids-branch-chip">
              <Icon name="store" size={16} />
              {canSwitchBranch && onSelectBranch && branches.length > 0 ? (
                <select
                  aria-label={allBranchesLabel}
                  className="ids-branch-select"
                  value={selectedBranchId === null ? '' : String(selectedBranchId)}
                  onChange={(e) => {
                    const val = e.target.value;
                    onSelectBranch(val === '' ? null : Number(val));
                  }}
                >
                  <option value="">{allBranchesLabel}</option>
                  {branches.map((branch) => (
                    <option key={branch.id} value={String(branch.id)}>
                      {branch.name}
                    </option>
                  ))}
                </select>
              ) : (
                <span>
                  {branches.find((b) => b.id === selectedBranchId)?.name ??
                    branches[0]?.name ??
                    allBranchesLabel}
                </span>
              )}
            </div>

            {onReconnect ? (
              <button
                type="button"
                className={`ids-status-indicator ${statusClass}`}
                onClick={onReconnect}
                title={reconnectTitle}
                aria-label={reconnectTitle ?? connectionLabel}
                style={{ cursor: 'pointer', border: 'none' }}
              >
                <span className="ids-dot" aria-hidden="true" />
                <span>{connectionLabel}</span>
              </button>
            ) : (
              <div className={`ids-status-indicator ${statusClass}`}>
                <span className="ids-dot" aria-hidden="true" />
                <span>{connectionLabel}</span>
              </div>
            )}

            <div className="ids-clock">
              <strong className="ids-num">{timeText}</strong>
              <span>{dateText}</span>
            </div>

            {onToggleTheme && (
              <Button
                variant="secondary"
                size="compact"
                icon={theme === 'light' ? 'moon' : 'sun'}
                className="ids-topbar-desktop-only"
                onClick={onToggleTheme}
                title={
                  theme === 'light'
                    ? lang === 'ar'
                      ? 'الوضع الداكن'
                      : 'Dark Mode'
                    : lang === 'ar'
                      ? 'الوضع الفاتح'
                      : 'Light Mode'
                }
                aria-label={
                  theme === 'light'
                    ? lang === 'ar'
                      ? 'الوضع الداكن'
                      : 'Dark Mode'
                    : lang === 'ar'
                      ? 'الوضع الفاتح'
                      : 'Light Mode'
                }
              >
                {theme === 'light' ? (lang === 'ar' ? 'داكن' : 'Dark') : lang === 'ar' ? 'فاتح' : 'Light'}
              </Button>
            )}

            <Button
              variant="secondary"
              size="compact"
              icon="globe"
              className="ids-topbar-desktop-only"
              onClick={onToggleLang}
            >
              {lang === 'ar' ? 'EN' : 'AR'}
            </Button>

            <Button
              variant="ghost"
              size="compact"
              icon="logout"
              className="ids-topbar-desktop-only"
              loading={logoutLoading}
              onClick={onLogout}
            >
              {logoutLabel}
            </Button>
          </div>
        </header>

        <main className="ids-content">{children}</main>
      </div>

      {/* Mobile bottom navigation bar */}
      <nav className="ids-mobile-bottom-nav" aria-label={navAriaLabel}>
        {bottomNavPrimary.map((item) => {
          const current = item.id === activeNav;
          return (
            <button
              key={item.id}
              type="button"
              className="ids-mobile-tab-btn"
              aria-current={current ? 'page' : undefined}
              onClick={() => handleSelectNavItem(item.id)}
            >
              <Icon name={item.icon} size={19} />
              <span>{item.label}</span>
            </button>
          );
        })}
        {hasMoreDrawer && (
          <button
            type="button"
            className="ids-mobile-tab-btn"
            aria-expanded={mobileNavOpen}
            onClick={() => setMobileNavOpen(true)}
          >
            <Icon name="menu" size={19} />
            <span>{moreLabel}</span>
          </button>
        )}
      </nav>

      {/* Mobile slide-over drawer */}
      {mobileNavOpen && (
        <div
          className="ids-mobile-drawer-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label={navAriaLabel}
          onClick={() => setMobileNavOpen(false)}
        >
          <aside className="ids-mobile-drawer" onClick={(e) => e.stopPropagation()}>
            <div className="ids-mobile-drawer-head">
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                <div className="ids-avatar">{initials}</div>
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontWeight: 700, fontSize: 14, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {userName}
                  </div>
                  <div className="ids-muted" style={{ fontSize: 12 }}>
                    {userRoleLabel}
                  </div>
                </div>
              </div>
              <button
                type="button"
                className="ids-mobile-close-btn"
                aria-label={closeLabel}
                onClick={() => setMobileNavOpen(false)}
              >
                <Icon name="close" size={18} />
              </button>
            </div>

            <div className="ids-mobile-drawer-nav">
              {navItems.map((item) => {
                const current = item.id === activeNav;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className="ids-mobile-drawer-item"
                    aria-current={current ? 'page' : undefined}
                    onClick={() => handleSelectNavItem(item.id)}
                  >
                    <Icon name={item.icon} size={18} />
                    <span>{item.label}</span>
                  </button>
                );
              })}
            </div>

            <div className="ids-mobile-drawer-foot">
              {onToggleTheme && (
                <Button
                  variant="secondary"
                  fullWidth
                  icon={theme === 'light' ? 'moon' : 'sun'}
                  onClick={() => { onToggleTheme(); setMobileNavOpen(false); }}
                >
                  {theme === 'light'
                    ? lang === 'ar' ? 'الوضع الداكن' : 'Dark Mode'
                    : lang === 'ar' ? 'الوضع الفاتح' : 'Light Mode'}
                </Button>
              )}
              <Button variant="secondary" fullWidth icon="globe" onClick={() => { onToggleLang(); setMobileNavOpen(false); }}>
                {lang === 'ar' ? 'English' : 'العربية'}
              </Button>
              <Button variant="danger" fullWidth icon="logout" loading={logoutLoading} onClick={onLogout}>
                {logoutLabel}
              </Button>
            </div>
          </aside>
        </div>
      )}
    </div>
  );
}
