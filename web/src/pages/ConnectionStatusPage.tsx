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

const STAGE_LABELS: Record<string, { ar: string; en: string }> = {
  initializing: {
    ar: 'تهيئة مسارات التطبيق وقراءة ملفات الإعداد...',
    en: 'Initializing application directories and configuration...',
  },
  starting_postgres: {
    ar: 'تشغيل خادم PostgreSQL المدمج وتجهيز قاعدة البيانات...',
    en: 'Starting bundled PostgreSQL server and preparing cluster...',
  },
  connecting_db: {
    ar: 'الاتصال بقاعدة بيانات PostgreSQL والتحقق من الجاهزية...',
    en: 'Connecting to PostgreSQL database and verifying pool...',
  },
  running_migrations: {
    ar: 'تطبيق تحديثات قاعدة البيانات التلقائية (Migrations)...',
    en: 'Applying automatic database schema migrations...',
  },
  binding_server: {
    ar: 'فتح خادم Rust المحلي على الشبكة...',
    en: 'Binding local Rust HTTP/WebSocket server...',
  },
  ipc_ready: {
    ar: 'تم تفعيل الاتصال الداخلي (IPC)، جاري فتح خادم الشبكة...',
    en: 'In-process IPC bridge ready, binding LAN HTTP server...',
  },
  ready: {
    ar: 'الخادم جاهز ومتصل.',
    en: 'Server ready and connected.',
  },
  db_error: {
    ar: 'خادم Rust يعمل لكن اتصال قاعدة البيانات فشل.',
    en: 'Rust server is up, but database initialization failed.',
  },
  error: {
    ar: 'توقف بدء التشغيل بسبب خطأ حرج.',
    en: 'Startup stopped due to a critical error.',
  },
};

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
  const [retrying, setRetrying] = useState(false);
  const [serverUrl, setServerUrl] = useState(() => getApiBaseUrl() || 'http://127.0.0.1:8080');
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
    if (isDbDown) return 'DB_CONNECTION_FAILED';
    return 'NETWORK_UNREACHABLE';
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
    if (diagnostics) {
      const s = lang === 'ar' ? diagnostics.summary_ar : diagnostics.summary_en;
      if (s) return s;
    }
    if (isDbDown) {
      return t(
        `خادم Rust يعمل (${health?.version ?? ''}) لكن قاعدة البيانات في وضع: ${health?.database ?? 'unconfigured'}.`,
        `Rust API is running (${health?.version ?? ''}), but database status is "${health?.database ?? 'unconfigured'}".`,
      );
    }
    const target = getApiBaseUrl() || window.location.origin;
    return t(
      `لم يستجب خادم Rust المحلي على ${target}، قد يكون الخادم ما زال يبدأ التشغيل أو محجوباً على المنفذ أو متوقفاً.`,
      `Local Rust server did not respond at ${target}. It may still be starting, blocked on the port, or stopped.`,
    );
  }, [diagnostics, health, isDbDown, lang, t]);

  const suggestedFix = useMemo(() => {
    if (diagnostics) {
      const f = lang === 'ar' ? diagnostics.suggested_fix_ar : diagnostics.suggested_fix_en;
      if (f) return f;
    }
    if (health) {
      const hf = lang === 'ar' ? health.suggested_fix_ar : health.suggested_fix_en;
      if (hf) return hf;
    }
    if (isDbDown) {
      return t(
        'تأكد من تشغيل خدمة PostgreSQL وصحة DATABASE_URL ثم اضغط إعادة المحاولة.',
        'Ensure PostgreSQL is running and DATABASE_URL is valid, then retry.',
      );
    }
    return t(
      'تأكد من تشغيل InjezlyCafe.exe أو cafe-server.exe وعدم حجز المنفذ 8080، وإذا كان هذا جهازاً فرعياً أدخل IP الكاشير الرئيسي أدناه.',
      'Ensure InjezlyCafe.exe or cafe-server.exe is running on port 8080, or enter the master cashier LAN IP below for client tablets.',
    );
  }, [diagnostics, health, isDbDown, lang, t]);

  const stageDescription = useMemo(() => {
    const stageKey = diagnostics?.stage ?? 'initializing';
    const row = STAGE_LABELS[stageKey];
    if (row) {
      return lang === 'ar' ? row.ar : row.en;
    }
    return t(
      'جاري تهيئة قاعدة البيانات وتشغيل خادم Rust المحلي والتحقق من التفعيل...',
      'Initializing local PostgreSQL database, Rust server, and activation checks...',
    );
  }, [diagnostics?.stage, lang, t]);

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
      : t('لا توجد سطور في boot.log بعد.', 'No entries in boot.log yet.');

  const pgLogsText =
    diagnostics?.pg_log_tail && diagnostics.pg_log_tail.length > 0
      ? diagnostics.pg_log_tail.join('\n')
      : t('لا توجد سطور في pg.log بعد.', 'No entries in pg.log yet.');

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
              {t('نقطة تشغيل الشبكة المحلية', 'LOCAL NETWORK NODE')}
            </div>
          </div>
        </div>

        <Button variant="secondary" size="compact" icon="globe" onClick={toggleLang}>
          {lang === 'ar' ? 'English' : 'العربية'}
        </Button>
      </header>

      <main className="ids-auth-center">
        <section className="ids-auth-card ids-auth-card-wide">
          <header className="ids-auth-header">
            <div>
              <div className="ids-eyebrow">
                {isBooting
                  ? t('التحقق الأولي', 'SYSTEM BOOTSTRAP')
                  : isDbDown
                    ? t('اتصال قاعدة البيانات', 'DATABASE CONNECTION')
                    : t('التشخيص التلقائي للخادم المحلي', 'LOCAL SERVER DIAGNOSTICS')}
              </div>
              <h1>
                {isBooting
                  ? t('جاري فحص نواة الخادم...', 'Connecting to Rust Server...')
                  : isDbDown
                    ? t('قاعدة بيانات PostgreSQL غير متاحة', 'PostgreSQL Database Unavailable')
                    : t('خادم Rust المحلي غير متصل', 'Local Rust Server Unreachable')}
              </h1>
            </div>
            <Badge tone={isBooting ? 'info' : 'bad'} mono>
              {isBooting ? 'CHECK' : errorCode}
            </Badge>
          </header>

          <div className="ids-auth-body">
            {isBooting ? (
              <Alert tone="info" title={diagnostics?.stage ? `Stage: ${diagnostics.stage}` : undefined}>
                <div>{stageDescription}</div>
                {diagnostics?.database_mode && diagnostics.database_mode !== 'unknown' && (
                  <div style={{ marginTop: 6, fontSize: '0.82rem', opacity: 0.85 }} dir="ltr">
                    DB Mode: {diagnostics.database_mode} ({diagnostics.database_source})
                  </div>
                )}
              </Alert>
            ) : (
              <>
                <Alert
                  tone={isDbDown ? 'warn' : 'bad'}
                  title={t(`السبب المكتشف (${errorCode})`, `Detected Cause (${errorCode})`)}
                >
                  <div style={{ display: 'grid', gap: 8 }}>
                    <div>{detectedSummary}</div>
                    <div>
                      <strong>{t('الحل المقترح:', 'Suggested Fix:')}</strong> {suggestedFix}
                    </div>
                    {rawError && (
                      <div dir="ltr" style={MONO_PANEL_STYLE}>
                        {rawError}
                      </div>
                    )}
                  </div>
                </Alert>

                <div
                  style={{
                    borderRadius: 10,
                    border: '1px solid rgba(255,255,255,0.09)',
                    background: 'rgba(255,255,255,0.025)',
                    padding: '12px 14px',
                    display: 'grid',
                    gap: 10,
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
                    <strong style={{ fontSize: '0.92rem' }}>
                      {t('تقرير التشخيص التلقائي', 'Auto-Diagnostic Report')}
                    </strong>
                    <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                      <Button
                        type="button"
                        variant="secondary"
                        size="compact"
                        icon={showLogs ? 'eyeOff' : 'eye'}
                        onClick={() => setShowLogs((prev) => !prev)}
                      >
                        {showLogs
                          ? t('إخفاء السجلات', 'Hide Logs')
                          : t('عرض السجلات', 'View Live Logs')}
                      </Button>
                      <Button
                        type="button"
                        variant="secondary"
                        size="compact"
                        icon={copied ? 'check' : 'copy'}
                        onClick={() => void handleCopyReport()}
                      >
                        {copied
                          ? t('تم النسخ ✓', 'Copied ✓')
                          : t('نسخ تقرير التشخيص', 'Copy Diagnostic Report')}
                      </Button>
                    </div>
                  </div>

                  <div
                    dir="ltr"
                    style={{
                      display: 'grid',
                      gridTemplateColumns: 'repeat(auto-fit, minmax(210px, 1fr))',
                      gap: '6px 14px',
                      fontSize: '0.8rem',
                      fontFamily: 'var(--font-mono, monospace)',
                      opacity: 0.92,
                    }}
                  >
                    <div>
                      <strong>Stage:</strong> {diagnostics?.stage ?? phase}
                    </div>
                    <div>
                      <strong>HTTP Listener:</strong>{' '}
                      {diagnostics
                        ? diagnostics.server_listening
                          ? `UP (${diagnostics.bind_address}${diagnostics.actual_port ? `, port ${diagnostics.actual_port}` : ''})`
                          : `DOWN (${diagnostics.bind_address})`
                        : health
                          ? 'UP'
                          : 'UNREACHABLE'}
                    </div>
                    <div>
                      <strong>IPC Bridge:</strong>{' '}
                      {diagnostics
                        ? diagnostics.ipc_bridge_ready
                          ? isIpcTransportActive()
                            ? 'ACTIVE (Direct IPC)'
                            : 'READY (Fallback)'
                          : 'NOT READY'
                        : 'N/A'}
                    </div>
                    {diagnostics && (
                      <div>
                        <strong>Self-Probe:</strong>{' '}
                        {diagnostics.self_probe_ok === null
                          ? 'PENDING'
                          : diagnostics.self_probe_ok
                            ? 'OK'
                            : `FAILED (${diagnostics.self_probe_detail ?? 'Blocked'})`}
                      </div>
                    )}
                    {diagnostics && (
                      <div>
                        <strong>Windows Proxy:</strong>{' '}
                        {diagnostics.windows_proxy ?? 'Direct (None)'}
                      </div>
                    )}
                    <div>
                      <strong>Requested URL:</strong> {getApiBaseUrl() || window.location.origin}
                    </div>
                    <div>
                      <strong>DB Mode:</strong>{' '}
                      {diagnostics
                        ? `${diagnostics.database_mode} (${diagnostics.database_source})`
                        : health?.database_source ?? 'unknown'}
                    </div>
                    {diagnostics?.database_url_masked && (
                      <div style={{ gridColumn: '1 / -1', wordBreak: 'break-all' }}>
                        <strong>DB Target:</strong> {diagnostics.database_url_masked}
                      </div>
                    )}
                    {diagnostics?.data_dir && (
                      <div style={{ gridColumn: '1 / -1', wordBreak: 'break-all' }}>
                        <strong>Data Dir:</strong> {diagnostics.data_dir}
                      </div>
                    )}
                    <div style={{ gridColumn: '1 / -1', wordBreak: 'break-all' }}>
                      <strong>Boot Log:</strong>{' '}
                      {diagnostics?.boot_log_path ?? 'C:\\ProgramData\\InjezlyCafe\\boot.log'}
                    </div>
                  </div>

                  {diagnostics?.legacy_env_detected && (
                    <div style={{ fontSize: '0.8rem', opacity: 0.88 }}>
                      {t(
                        `ملاحظة: تم رصد وتجاهل ملف إعدادات قديم (${diagnostics.legacy_env_detected}) لحماية قاعدة البيانات المدمجة.`,
                        `Note: Ignored legacy config file (${diagnostics.legacy_env_detected}) to protect bundled PostgreSQL.`,
                      )}
                    </div>
                  )}

                  {showLogs && (
                    <div style={{ display: 'grid', gap: 10 }}>
                      <div>
                        <div style={{ fontSize: '0.78rem', opacity: 0.8 }} dir="ltr">
                          boot.log (last lines)
                        </div>
                        <pre dir="ltr" style={MONO_PANEL_STYLE}>
                          {bootLogsText}
                        </pre>
                      </div>
                      <div>
                        <div style={{ fontSize: '0.78rem', opacity: 0.8 }} dir="ltr">
                          pg.log (last lines)
                        </div>
                        <pre dir="ltr" style={MONO_PANEL_STYLE}>
                          {pgLogsText}
                        </pre>
                      </div>
                    </div>
                  )}
                </div>
              </>
            )}

            {!isBooting && (
              <form onSubmit={(e) => void handleSaveServer(e)} style={{ display: 'grid', gap: 12 }}>
                <Input
                  label={t('عنوان خادم الشبكة المحلية (اختياري)', 'LAN Server URL (Optional)')}
                  value={serverUrl}
                  onChange={(e) => setServerUrl(e.target.value)}
                  dir="ltr"
                  mono
                  placeholder="http://127.0.0.1:8080"
                  hint={t(
                    'اتركه على http://127.0.0.1:8080 للجهاز الرئيسي أو ضع IP الكاشير الرئيسي للأجهزة الفرعية.',
                    'Use http://127.0.0.1:8080 on the master node, or enter the master LAN IP on client tablets.',
                  )}
                />

                <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
                  <Button
                    type="submit"
                    variant="primary"
                    icon="refresh"
                    loading={retrying}
                  >
                    {t('حفظ وإعادة المحاولة', 'Save & Retry Connection')}
                  </Button>
                  <Button
                    variant="secondary"
                    onClick={() => {
                      setApiBaseUrl('');
                      setServerUrl('http://127.0.0.1:8080');
                      void handleRetry();
                    }}
                  >
                    {t('استعادة الافتراضي', 'Reset Default')}
                  </Button>
                </div>
              </form>
            )}
          </div>

          <footer className="ids-auth-footer">
            <span>Injezly Cafe · Industrial Pro v1.0</span>
            <span className="ids-num">v0.2.0-beta.18</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
