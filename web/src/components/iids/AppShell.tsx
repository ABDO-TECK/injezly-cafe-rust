import { useEffect, useState, type ReactNode } from 'react';
import { Button } from './Button';
import { BrandMark, Icon, type IconName } from './Icon';

export interface NavItem {
  id: string;
  label: string;
  icon: IconName;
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
  onLogout,
  logoutLabel,
  logoutLoading = false,
  children,
}: AppShellProps) {
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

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
    <div className="ids-shell">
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
                onClick={() => onSelectNav(item.id)}
              >
                <Icon name={item.icon} size={19} />
                <span>{item.label}</span>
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
            <div>
              <div className="ids-wordmark">
                injezly<b>.</b> cafe
              </div>
              <div className="ids-eyebrow">{wordmarkSub}</div>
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

            <Button variant="secondary" size="compact" icon="globe" onClick={onToggleLang}>
              {lang === 'ar' ? 'EN' : 'AR'}
            </Button>

            <Button
              variant="ghost"
              size="compact"
              icon="logout"
              loading={logoutLoading}
              onClick={onLogout}
            >
              {logoutLabel}
            </Button>
          </div>
        </header>

        <main className="ids-content">{children}</main>
      </div>
    </div>
  );
}
