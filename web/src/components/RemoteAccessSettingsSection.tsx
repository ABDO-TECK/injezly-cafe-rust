import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Input,
  Surface,
  Switch,
  useToast,
  type TableColumn,
} from './iids';
import {
  apiClient,
  ApiError,
  type ActiveSessionRow,
  type RemoteAccessOverviewPayload,
  type RemoteAccessPolicy,
  type UserRole,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

function formatDateTime(raw: string): string {
  const dt = new Date(raw);
  if (Number.isNaN(dt.getTime())) return raw;
  return dt.toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

function summarizeUserAgent(ua: string | null): string {
  if (!ua) return '—';
  const trimmed = ua.trim();
  if (trimmed.length <= 42) return trimmed;
  return `${trimmed.slice(0, 40)}…`;
}

async function copyText(text: string): Promise<boolean> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Fallback below
    }
  }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  } catch {
    return false;
  }
}

export function RemoteAccessSettingsSection() {
  const { t, roleLabel } = useI18n();
  const { pushToast } = useToast();

  const [data, setData] = useState<RemoteAccessOverviewPayload | null>(null);
  const [policy, setPolicy] = useState<RemoteAccessPolicy>({
    remote_access_enabled: false,
    remote_allow_branch_manager: false,
    remote_read_only: false,
    remote_custom_cidrs: '',
  });
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [revokingId, setRevokingId] = useState<number | null>(null);
  const [revokingAllRemote, setRevokingAllRemote] = useState(false);
  const [showAdvancedCidrs, setShowAdvancedCidrs] = useState(false);

  const loadRemoteAccess = useCallback(async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await apiClient.getOwnerRemoteAccess();
      setData(res);
      setPolicy(res.policy);
      if (res.policy.remote_custom_cidrs.trim().length > 0) {
        setShowAdvancedCidrs(true);
      }
    } catch (err) {
      if (!silent) {
        pushToast(
          err instanceof ApiError
            ? err.message
            : t('تعذر تحميل إعدادات الوصول عن بُعد', 'Failed to load remote access'),
          'bad',
        );
      }
    } finally {
      if (!silent) setLoading(false);
    }
  }, [pushToast, t]);

  useEffect(() => {
    void loadRemoteAccess();
  }, [loadRemoteAccess]);

  useRealtimeReload(
    (ev) => ev.event === 'remote_access_updated' || ev.event === 'user_updated',
    () => {
      void loadRemoteAccess(true);
    },
  );

  async function handleSavePolicy() {
    setSaving(true);
    try {
      const res = await apiClient.updateOwnerRemoteAccess(policy);
      setData(res);
      setPolicy(res.policy);
      pushToast(t('تم حفظ إعدادات الوصول عن بُعد', 'Remote access settings saved'), 'good');
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر حفظ إعدادات الوصول عن بُعد', 'Failed to save remote access settings'),
        'bad',
      );
    } finally {
      setSaving(false);
    }
  }

  async function handleRevokeSession(sessionId: number) {
    setRevokingId(sessionId);
    try {
      await apiClient.revokeOwnerSession(sessionId);
      pushToast(t('تم إنهاء الجلسة بنجاح', 'Session revoked'), 'good');
      await loadRemoteAccess(true);
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر إنهاء الجلسة', 'Failed to revoke session'),
        'bad',
      );
    } finally {
      setRevokingId(null);
    }
  }

  async function handleRevokeAllRemote() {
    setRevokingAllRemote(true);
    try {
      const res = await apiClient.revokeAllRemoteSessions();
      pushToast(
        t(
          `تم إنهاء ${res.revoked_count} جلسة عن بُعد`,
          `Revoked ${res.revoked_count} remote session(s)`,
        ),
        'good',
      );
      await loadRemoteAccess(true);
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر إنهاء الجلسات البعيدة', 'Failed to revoke remote sessions'),
        'bad',
      );
    } finally {
      setRevokingAllRemote(false);
    }
  }

  async function handleCopyUrl(url: string) {
    const ok = await copyText(url);
    pushToast(
      ok
        ? t('تم نسخ الرابط بنجاح', 'URL copied to clipboard')
        : t('تعذر النسخ التلقائي', 'Could not copy automatically'),
      ok ? 'good' : 'warn',
    );
  }

  const otherRemoteSessionsCount = useMemo(() => {
    if (!data) return 0;
    return data.sessions.filter((s) => s.is_remote && !s.is_current).length;
  }, [data]);

  const sessionCols: TableColumn<ActiveSessionRow>[] = [
    {
      key: 'user',
      header: t('المستخدم والدور', 'User & Role'),
      render: (s) => (
        <div style={{ display: 'grid', gap: 2 }}>
          <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
            <strong>{s.user_name}</strong>
            <span className="ids-mono ids-muted" style={{ fontSize: 12 }}>
              @{s.username}
            </span>
          </div>
          <span className="ids-muted" style={{ fontSize: 12 }}>
            {roleLabel(s.role as UserRole)}
            {s.branch_name ? ` — ${s.branch_name}` : ''}
          </span>
        </div>
      ),
    },
    {
      key: 'type',
      header: t('نوع الاتصال', 'Connection'),
      render: (s) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          <Badge tone={s.is_remote ? 'warn' : 'good'}>
            {s.is_remote ? t('عن بُعد (VPN)', 'Remote (VPN)') : t('محلي (LAN)', 'Local (LAN)')}
          </Badge>
          {s.is_current && <Badge tone="accent">{t('الجلسة الحالية', 'Current')}</Badge>}
        </div>
      ),
    },
    {
      key: 'ip',
      header: t('عنوان IP والجهاز', 'IP & Client'),
      render: (s) => (
        <div style={{ display: 'grid', gap: 2 }}>
          <span className="ids-mono" dir="ltr">
            {s.ip_address ?? '—'}
          </span>
          <span className="ids-muted" style={{ fontSize: 11 }} dir="ltr">
            {summarizeUserAgent(s.user_agent)}
          </span>
        </div>
      ),
    },
    {
      key: 'last',
      header: t('آخر نشاط', 'Last Activity'),
      numeric: true,
      render: (s) => formatDateTime(s.last_activity),
    },
    {
      key: 'act',
      header: t('إجراء', 'Action'),
      render: (s) =>
        s.is_current ? (
          <Badge tone="neutral">{t('نشطة الآن', 'Active')}</Badge>
        ) : (
          <Button
            size="compact"
            variant="danger"
            loading={revokingId === s.id}
            onClick={() => void handleRevokeSession(s.id)}
          >
            {t('إنهاء الجلسة', 'Revoke')}
          </Button>
        ),
    },
  ];

  const ts = data?.tailscale;
  const qrSrc = ts?.qr_svg
    ? `data:image/svg+xml;utf8,${encodeURIComponent(ts.qr_svg)}`
    : null;

  return (
    <Surface
      title={t(
        'الوصول والمتابعة عن بُعد عبر شبكة VPN الخاصة (Tailscale)',
        'Private VPN Remote Access (Tailscale)',
      )}
      subtitle={t(
        'متابعة المبيعات والمخزون والتقارير من خارج شبكة المقهى للمالك ومدير الفرع فقط عبر اتصال مشفر ومباشر',
        'Encrypted remote monitoring for Owner & Branch Manager outside the cafe network without exposing public ports',
      )}
      action={
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          <Button
            size="compact"
            variant="secondary"
            loading={loading}
            onClick={() => void loadRemoteAccess()}
          >
            {t('إعادة فحص Tailscale', 'Refresh Status')}
          </Button>
          <Button
            size="compact"
            variant="primary"
            loading={saving}
            onClick={() => void handleSavePolicy()}
          >
            {t('حفظ إعدادات الوصول عن بُعد', 'Save Remote Policy')}
          </Button>
        </div>
      }
    >
      <div style={{ display: 'grid', gap: 16 }}>
        {/* Tailscale Connection Status & QR Card */}
        <div
          style={{
            display: 'grid',
            gap: 14,
            padding: 14,
            borderRadius: 12,
            border: '1px solid var(--ids-border)',
            background: 'var(--ids-raised)',
          }}
        >
          <div
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
              gap: 10,
              flexWrap: 'wrap',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
              <strong style={{ fontSize: 14 }}>
                {t('حالة اتصال Tailscale على هذا الجهاز', 'Host Tailscale Status')}
              </strong>
              {ts?.connected ? (
                <Badge tone="good">
                  {t('متصل بشبكة Tailscale الخاصة', 'Connected to Private Tailscale')}
                </Badge>
              ) : ts?.installed ? (
                <Badge tone="warn">
                  {t(`مثبت (${ts.backend_state})`, `Installed (${ts.backend_state})`)}
                </Badge>
              ) : (
                <Badge tone="neutral">
                  {t('غير مثبت على هذا الجهاز', 'Not Installed on Host')}
                </Badge>
              )}
              {ts?.host_name && (
                <Badge tone="info" mono>
                  {ts.host_name}
                </Badge>
              )}
            </div>
            {data && (
              <span className="ids-mono ids-muted" style={{ fontSize: 12 }} dir="ltr">
                Port: {data.active_port}
              </span>
            )}
          </div>

          {ts?.connected && ts.primary_url ? (
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: qrSrc ? 'minmax(0, 1fr) auto' : 'minmax(0, 1fr)',
                gap: 16,
                alignItems: 'center',
              }}
            >
              <div style={{ display: 'grid', gap: 10 }}>
                <div style={{ fontSize: 13 }} className="ids-muted">
                  {t(
                    'افتح هذا الرابط من متصفح الموبايل أو الكمبيوتر البعيد بعد تشغيل Tailscale عليه بنفس الحساب، أو امسح رمز QR:',
                    'Open this URL on your remote phone or computer while connected to the same Tailscale account, or scan the QR code:',
                  )}
                </div>
                {ts.remote_urls.map((url) => (
                  <div
                    key={url}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 10,
                      padding: '8px 12px',
                      borderRadius: 8,
                      border: '1px solid var(--ids-border)',
                      background: 'var(--ids-surface)',
                      flexWrap: 'wrap',
                    }}
                  >
                    <span className="ids-mono" dir="ltr" style={{ fontSize: 13, fontWeight: 600 }}>
                      {url}
                    </span>
                    <Button
                      size="compact"
                      variant="secondary"
                      onClick={() => void handleCopyUrl(url)}
                    >
                      {t('نسخ الرابط', 'Copy URL')}
                    </Button>
                  </div>
                ))}
              </div>

              {qrSrc && (
                <div
                  style={{
                    background: '#ffffff',
                    padding: 10,
                    borderRadius: 10,
                    border: '1px solid var(--ids-border)',
                    display: 'grid',
                    justifyItems: 'center',
                    gap: 6,
                  }}
                >
                  <img
                    src={qrSrc}
                    alt={t('رمز QR للوصول عن بُعد', 'Remote Access QR Code')}
                    style={{ width: 148, height: 148, display: 'block' }}
                  />
                  <span style={{ color: '#111111', fontSize: 11, fontWeight: 600 }}>
                    {t('امسح للفتح على الموبايل', 'Scan to open on mobile')}
                  </span>
                </div>
              )}
            </div>
          ) : (
            <Alert
              tone="info"
              title={t('خطوات تشغيل المتابعة عن بُعد في دقيقتين', 'Set up private remote access in 2 minutes')}
            >
              <div style={{ display: 'grid', gap: 6, fontSize: 13 }}>
                <div>
                  <strong>1.</strong>{' '}
                  {t(
                    'قم بتثبيت برنامج Tailscale المجاني على جهاز الكاشير الرئيسي (من tailscale.com/download) وسجّل الدخول بحساب المالك.',
                    'Install Tailscale on this main cash-register PC (tailscale.com/download) and sign in with your owner account.',
                  )}
                </div>
                <div>
                  <strong>2.</strong>{' '}
                  {t(
                    'ثبّت تطبيق Tailscale على موبايلك (Android / iPhone) وسجّل الدخول بنفس الحساب.',
                    'Install the Tailscale app on your mobile phone (Android / iOS) using the exact same account.',
                  )}
                </div>
                <div>
                  <strong>3.</strong>{' '}
                  {t(
                    'اضغط على «إعادة فحص Tailscale» بالأعلى ليظهر الرابط المباشر ورمز QR لمسحه وحفظه على شاشة الموبايل.',
                    'Click "Refresh Status" above to reveal your private URL and scannable mobile QR code.',
                  )}
                </div>
              </div>
            </Alert>
          )}
        </div>

        {/* Policy Switches */}
        <div
          style={{
            display: 'grid',
            gap: 10,
            padding: 14,
            borderRadius: 12,
            border: '1px solid var(--ids-border)',
            background: 'var(--ids-raised)',
          }}
        >
          <strong style={{ fontSize: 14 }}>
            {t('سياسة وصلاحيات الوصول عن بُعد', 'Remote Access Policy & Role Guard')}
          </strong>

          <Switch
            checked={policy.remote_access_enabled}
            label={t(
              'تفعيل الوصول والمتابعة عن بُعد (مغلق افتراضياً لأعلى أمان)',
              'Enable Remote Access over VPN (off by default)',
            )}
            onChange={(v) => setPolicy({ ...policy, remote_access_enabled: v })}
          />
          <Switch
            checked={policy.remote_allow_branch_manager}
            label={t(
              'السماح لمدير الفرع بالمتابعة عن بُعد أيضاً (إلى جانب المالك — تظل حسابات الكاشير والويتر والباريستا محصورة داخل المحل)',
              'Allow Branch Manager remote access too (Cashier, Waiter & Barista stay LAN-only)',
            )}
            onChange={(v) => setPolicy({ ...policy, remote_allow_branch_manager: v })}
          />
          <Switch
            checked={policy.remote_read_only}
            label={t(
              'وضع المراقبة فقط عن بُعد (قراءة فقط — منع التعديل أو الحذف أو إصدار عمليات من خارج شبكة المحل)',
              'Remote Read-Only Mode (block edits/deletes from remote connections)',
            )}
            onChange={(v) => setPolicy({ ...policy, remote_read_only: v })}
          />

          <div style={{ display: 'flex', justifyContent: 'flex-start', paddingTop: 4 }}>
            <Button
              size="compact"
              variant="secondary"
              onClick={() => setShowAdvancedCidrs((prev) => !prev)}
            >
              {showAdvancedCidrs
                ? t('إخفاء نطاقات VPN الإضافية', 'Hide Custom VPN CIDRs')
                : t('إعدادات متقدمة: نطاقات VPN إضافية (مثل ZeroTier)', 'Advanced: Custom VPN CIDRs (e.g. ZeroTier)')}
            </Button>
          </div>

          {showAdvancedCidrs && (
            <Input
              label={t(
                'نطاقات VPN مخصصة (صيغة CIDR مفصولة بفاصلة، مثال: 10.147.20.0/24)',
                'Custom VPN CIDR Ranges (comma-separated, e.g. 10.147.20.0/24)',
              )}
              mono
              placeholder="10.147.20.0/24, 192.168.192.0/24"
              value={policy.remote_custom_cidrs}
              onChange={(e) => setPolicy({ ...policy, remote_custom_cidrs: e.target.value })}
            />
          )}
        </div>

        {/* Active Sessions Table */}
        <Surface
          title={t('الجلسات والأجهزة المتصلة الآن', 'Active Sessions & Connected Devices')}
          subtitle={t(
            'مراقبة الجلسات المحلية والبعيدة وإنهاء أي جلسة فوراً',
            'Inspect local LAN and remote VPN sessions with instant revocation',
          )}
          action={
            <Button
              size="compact"
              variant="danger"
              loading={revokingAllRemote}
              disabled={otherRemoteSessionsCount === 0}
              onClick={() => void handleRevokeAllRemote()}
            >
              {t(
                `إنهاء كل الجلسات البعيدة (${otherRemoteSessionsCount})`,
                `Revoke All Remote (${otherRemoteSessionsCount})`,
              )}
            </Button>
          }
          noPadding
        >
          <DataTable
            columns={sessionCols}
            rows={data?.sessions ?? []}
            rowKey={(s) => String(s.id)}
            loading={loading}
            emptyTitle={t('لا توجد جلسات نشطة حالياً', 'No active sessions')}
          />
        </Surface>
      </div>
    </Surface>
  );
}
