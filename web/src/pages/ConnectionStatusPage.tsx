import { useEffect, useMemo, useState, type CSSProperties, type FormEvent } from 'react';
import { Alert, Badge, BrandMark, Button, Input } from '../components/iids';
import {
  getApiBaseUrl,
  getDesktopDiagnostics,
  hasCustomApiBaseUrl,
  isIpcTransportActive,
  setApiBaseUrl,
} from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';
import { useTheme } from '../lib/theme';

const MONO_PANEL_STYLE: CSSProperties = {
  marginTop: 8,
  padding: '10px 12px',
  borderRadius: 8,
  border: '1px solid rgba(255,255,255,0.08)',
  background: 'rgba(0,0,0,0.32)',
  fontFamily: 'var(--font-mono, monospace)',
  fontSize: '0.78rem',
  lineHeight: 1.5,
  whiteSpace: 'pre-wrap',
  wordBreak: 'break-word',
  maxHeight: 180,
  overflowY: 'auto',
};

function copyTextWithFallback(text: string): Promise<boolean> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    return navigator.clipboard
      .writeText(text)
      .then(() => true)
      .catch(() => fallbackCopy(text));
  }
  return Promise.resolve(fallbackCopy(text));
}

function fallbackCopy(text: string): boolean {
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

export function ConnectionStatusPage() {
  const { phase, health, diagnostics, lastError, refreshBootstrap } = useAuth();
  const { lang, toggleLang, t } = useI18n();
  const { theme, toggleTheme } = useTheme();
  const [retrying, setRetrying] = useState(false);
  const [serverUrl, setServerUrl] = useState(() => getApiBaseUrl() || 'http://127.0.0.1:8080');
  const [showTechDetails, setShowTechDetails] = useState(false);
  const [showLogs, setShowLogs] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!hasCustomApiBaseUrl() && diagnostics?.actual_port && diagnostics.actual_port > 0) {
      setServerUrl(`http://127.0.0.1:${diagnostics.actual_port}`);
    }
  }, [diagnostics?.actual_port]);

  async function handleRetry() {
    setRetrying(true);
    try {
      await refreshBootstrap();
    } finally {
      setRetrying(false);
    }
  }

  async function handleSaveServer(e: FormEvent) {
    e.preventDefault();
    setApiBaseUrl(serverUrl);
    await handleRetry();
  }

  const isBooting = phase === 'booting';
  const isDbDown = phase === 'db_unconfigured';

  const errorCode = useMemo(() => {
    if (diagnostics?.error_code) return diagnostics.error_code;
    if (health?.database_error_code) return health.database_error_code;
    if (isDbDown) return 'DATA_SERVICE_UNAVAILABLE';
    return 'SERVICE_UNREACHABLE';
  }, [diagnostics, health, isDbDown]);

  const rawError = useMemo(() => {
    return (
      diagnostics?.bind_error ??
      diagnostics?.database_error ??
      health?.database_error ??
      lastError ??
      null
    );
  }, [diagnostics, health, lastError]);

  const detectedSummary = useMemo(() => {
    if (isDbDown) {
      return t(
        'تعذر الوصول إلى ملفات وبيانات النظام اللازمة للتشغيل.',
        'Unable to reach the system data required to operate.',
      );
    }
    return t(
      'تعذر الاتصال بخدمة النظام على هذا الجهاز. قد تكون قيد التشغيل الآن أو متوقفة.',
      'Could not connect to the system service on this terminal. It may still be starting or stopped.',
    );
  }, [isDbDown, t]);

  const suggestedFix = useMemo(() => {
    if (isDbDown) {
      return t(
        'أعد المحاولة بعد ثوانٍ أو تواصل مع الدعم الفني إذا استمرت المشكلة.',
        'Wait a few seconds and retry, or contact technical support if the issue persists.',
      );
    }
    return t(
      'اضغط على إعادة المحاولة، وإذا كان هذا جهازاً فرعياً فأدخل عنوان الكاشير الرئيسي أدناه.',
      'Press Retry, or enter the master terminal network address below if this is a secondary device.',
    );
  }, [isDbDown, t]);

  async function handleCopyReport() {
    const freshDiag = (await getDesktopDiagnostics()) ?? diagnostics;
    const report = {
      captured_at: new Date().toISOString(),
      phase,
      error_code: errorCode,
      requested_url: getApiBaseUrl() || window.location.origin,
      last_error: lastError,
      health,
      diagnostics: freshDiag,
    };
    const ok = await copyTextWithFallback(JSON.stringify(report, null, 2));
    if (ok) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2500);
    }
  }

  const bootLogsText =
    diagnostics?.boot_log_tail && diagnostics.boot_log_tail.length > 0
      ? diagnostics.boot_log_tail.join('\n')
      : t('لا توجد سجلات متاحة بعد.', 'No startup logs recorded yet.');

  const pgLogsText =
    diagnostics?.pg_log_tail && diagnostics.pg_log_tail.length > 0
      ? diagnostics.pg_log_tail.join('\n')
      : t('لا توجد سجلات خدمة البيانات بعد.', 'No data service logs recorded yet.');

  if (isBooting) {
    return (
      <div className="ids-auth-stage">
        <main
          className="ids-auth-center"
          style={{
            minHeight: '100vh',
            display: 'grid',
            placeItems: 'center',
            padding: 24,
          }}
        >
          <div
            style={{
              display: 'grid',
              justifyItems: 'center',
              textAlign: 'center',
              gap: 18,
              maxWidth: 420,
              padding: '40px 32px',
              borderRadius: 20,
              border: '1px solid var(--ids-border)',
              background: 'var(--ids-surface)',
              boxShadow: '0 24px 60px rgba(0,0,0,0.35)',
            }}
          >
            <BrandMark size={64} />
            <div style={{ display: 'grid', gap: 6 }}>
              <div className="ids-wordmark" style={{ fontSize: 28 }}>
                injezly<b>.</b> cafe
              </div>
              <div className="ids-muted" style={{ fontSize: 14 }}>
                {t('نظام إدارة الكافيهات والمطاعم ونقاط البيع', 'Hospitality & Point of Sale System')}
              </div>
            </div>

            <div
              style={{
                width: '100%',
                height: 4,
                borderRadius: 999,
                background: 'var(--ids-border)',
                overflow: 'hidden',
                marginTop: 6,
              }}
            >
              <div
                style={{
                  width: '48%',
                  height: '100%',
                  borderRadius: 999,
                  background: 'var(--ids-accent)',
                  animation: 'ids-splash-bar 1.35s ease-in-out infinite alternate',
                }}
              />
            </div>

            <div className="ids-muted" style={{ fontSize: 13 }}>
              {t('جاري تجهيز بيئة العمل وفتح النظام...', 'Preparing your workspace...')}
            </div>

            <style>{`
              @keyframes ids-splash-bar {
                from { transform: translateX(-20%); width: 32%; }
                to { transform: translateX(130%); width: 52%; }
              }
            `}</style>
          </div>
        </main>
      </div>
    );
  }

  return (
    <div className="ids-auth-stage">
      <header className="ids-auth-topbar">
        <div className="ids-brand">
          <BrandMark size={34} />
          <div>
            <div className="ids-wordmark">
              injezly<b>.</b> cafe
            </div>
            <div className="ids-eyebrow">
              {t('نقطة البيع والإدارة', 'POS & MANAGEMENT')}
            </div>
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <Button
            variant="secondary"
            size="compact"
            icon={theme === 'light' ? 'moon' : 'sun'}
            onClick={toggleTheme}
          >
            {theme === 'light' ? t('داكن', 'Dark') : t('فاتح', 'Light')}
          </Button>
          <Button variant="secondary" size="compact" icon="globe" onClick={toggleLang}>
            {lang === 'ar' ? 'English' : 'العربية'}
          </Button>
        </div>
      </header>

      <main className="ids-auth-center">
        <section className="ids-auth-card ids-auth-card-wide">
          <header className="ids-auth-header">
            <div>
              <div className="ids-eyebrow">
                {t('حالة التشغيل', 'SYSTEM STATUS')}
              </div>
              <h1>
                {isDbDown
                  ? t('تعذر تجهيز بيانات النظام', 'System Data Unavailable')
                  : t('النظام غير متصل بالخدمة المحلية', 'Unable to Reach System Service')}
              </h1>
            </div>
            <Badge tone="bad" mono>
              {errorCode}
            </Badge>
          </header>

          <div className="ids-auth-body">
            <Alert tone={isDbDown ? 'warn' : 'bad'} title={detectedSummary}>
              <div>{suggestedFix}</div>
            </Alert>

            <form onSubmit={(e) => void handleSaveServer(e)} style={{ display: 'grid', gap: 12 }}>
              <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
                <Button
                  type="submit"
                  variant="primary"
                  icon="refresh"
                  loading={retrying}
                >
                  {t('إعادة المحاولة الآن', 'Retry Connection')}
                </Button>
                <Button
                  type="button"
                  variant="secondary"
                  icon={showTechDetails ? 'eyeOff' : 'eye'}
                  onClick={() => setShowTechDetails((prev) => !prev)}
                >
                  {showTechDetails
                    ? t('إخفاء التفاصيل التقنية', 'Hide Technical Details')
                    : t('تفاصيل تقنية للدعم الفني', 'Technical Details for Support')}
                </Button>
              </div>

              {showTechDetails && (
                <div
                  style={{
                    borderRadius: 10,
                    border: '1px solid rgba(255,255,255,0.09)',
                    background: 'rgba(255,255,255,0.025)',
                    padding: '12px 14px',
                    display: 'grid',
                    gap: 12,
                  }}
                >
                  <Input
                    label={t('عنوان الجهاز الرئيسي على الشبكة المحلية (اختياري)', 'Master Terminal Network URL (Optional)')}
                    value={serverUrl}
                    onChange={(e) => setServerUrl(e.target.value)}
                    dir="ltr"
                    mono
                    placeholder="http://127.0.0.1:8080"
                    hint={t(
                      'اتركه على http://127.0.0.1:8080 للجهاز الرئيسي أو ضع عنوان الكاشير الرئيسي للأجهزة الفرعية.',
                      'Leave as http://127.0.0.1:8080 on the main cashier or enter the master LAN address.',
                    )}
                  />

                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      gap: 10,
                      flexWrap: 'wrap',
                    }}
                  >
                    <strong style={{ fontSize: '0.88rem' }}>
                      {t('تقرير الدعم الفني', 'Support Diagnostics')}
                    </strong>
                    <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                      <Button
                        type="button"
                        variant="secondary"
                        size="compact"
                        icon={showLogs ? 'eyeOff' : 'eye'}
                        onClick={() => setShowLogs((prev) => !prev)}
                      >
                        {showLogs ? t('إخفاء السجلات', 'Hide Logs') : t('عرض السجلات', 'View Logs')}
                      </Button>
                      <Button
                        type="button"
                        variant="secondary"
                        size="compact"
                        icon={copied ? 'check' : 'copy'}
                        onClick={() => void handleCopyReport()}
                      >
                        {copied ? t('تم النسخ ✓', 'Copied ✓') : t('نسخ التقرير', 'Copy Report')}
                      </Button>
                      <Button
                        type="button"
                        variant="ghost"
                        size="compact"
                        onClick={() => {
                          setApiBaseUrl('');
                          setServerUrl('http://127.0.0.1:8080');
                          void handleRetry();
                        }}
                      >
                        {t('استعادة الافتراضي', 'Reset Default')}
                      </Button>
                    </div>
                  </div>

                  {rawError && (
                    <div dir="ltr" style={MONO_PANEL_STYLE}>
                      {rawError}
                    </div>
                  )}

                  <div
                    dir="ltr"
                    style={{
                      display: 'grid',
                      gridTemplateColumns: 'repeat(auto-fit, minmax(210px, 1fr))',
                      gap: '6px 14px',
                      fontSize: '0.78rem',
                      fontFamily: 'var(--font-mono, monospace)',
                      opacity: 0.9,
                    }}
                  >
                    <div><strong>{t('المرحلة:', 'Stage:')}</strong> {diagnostics?.stage ?? phase}</div>
                    <div>
                      <strong>{t('الخادم:', 'Listener:')}</strong>{' '}
                      {diagnostics
                        ? diagnostics.server_listening
                          ? `${t('يعمل', 'UP')} (${diagnostics.bind_address}${diagnostics.actual_port ? `:${diagnostics.actual_port}` : ''})`
                          : `${t('متوقف', 'DOWN')} (${diagnostics.bind_address})`
                        : health
                          ? t('يعمل', 'UP')
                          : t('غير متاح', 'UNREACHABLE')}
                    </div>
                    <div>
                      <strong>{t('الجسر الداخلي:', 'Bridge:')}</strong>{' '}
                      {diagnostics
                        ? diagnostics.ipc_bridge_ready
                          ? isIpcTransportActive()
                            ? t('نشط', 'IPC Active')
                            : t('جاهز', 'Ready')
                          : t('غير جاهز', 'Not Ready')
                        : '—'}
                    </div>
                    <div>
                      <strong>{t('البيانات:', 'Data:')}</strong>{' '}
                      {diagnostics
                        ? `${diagnostics.database_mode} (${diagnostics.database_source})`
                        : health?.database_source ?? t('غير معروف', 'unknown')}
                    </div>
                    {diagnostics?.data_dir && (
                      <div style={{ gridColumn: '1 / -1', wordBreak: 'break-all' }}>
                        <strong>{t('مجلد البيانات:', 'Data Dir:')}</strong> {diagnostics.data_dir}
                      </div>
                    )}
                  </div>

                  {showLogs && (
                    <div style={{ display: 'grid', gap: 10 }}>
                      <div>
                        <div style={{ fontSize: '0.78rem', opacity: 0.8 }} dir="ltr">boot.log</div>
                        <pre dir="ltr" style={MONO_PANEL_STYLE}>{bootLogsText}</pre>
                      </div>
                      <div>
                        <div style={{ fontSize: '0.78rem', opacity: 0.8 }} dir="ltr">pg.log</div>
                        <pre dir="ltr" style={MONO_PANEL_STYLE}>{pgLogsText}</pre>
                      </div>
                    </div>
                  )}
                </div>
              )}
            </form>
          </div>

          <footer className="ids-auth-footer">
            <span>{t('إنجزلي كافيه', 'Injezly Cafe POS')}</span>
            <span className="ids-num">v0.2.0-beta.34</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
