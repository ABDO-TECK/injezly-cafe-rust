import { useState, type FormEvent } from 'react';
import { Alert, Badge, BrandMark, Button, Input } from '../components/iids';
import { getApiBaseUrl, setApiBaseUrl } from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';

export function ConnectionStatusPage() {
  const { phase, health, lastError, refreshBootstrap } = useAuth();
  const { lang, toggleLang, t } = useI18n();
  const [retrying, setRetrying] = useState(false);
  const [serverUrl, setServerUrl] = useState(() => getApiBaseUrl() || 'http://127.0.0.1:8080');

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
                    : t('اتصال الخادم المحلي', 'SERVER CONNECTION')}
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
              {isBooting ? 'CHECK' : isDbDown ? 'DB_OFF' : 'OFFLINE'}
            </Badge>
          </header>

          <div className="ids-auth-body">
              {isBooting ? (
              <Alert tone="info">
                {t(
                  'جاري تهيئة قاعدة البيانات وتشغيل خادم Rust المحلي والتحقق من التفعيل...',
                  'Initializing local PostgreSQL database, Rust server, and activation checks...',
                )}
              </Alert>
            ) : isDbDown ? (
              <Alert tone="warn" title={t('مطلوب تشغيل PostgreSQL', 'PostgreSQL Required')}>
                <div>
                  {t(
                    `خادم Rust يعمل (${health?.version ?? ''}) لكن قاعدة البيانات في وضع: ${health?.database ?? 'unconfigured'}. تأكد من تشغيل خدمة PostgreSQL وإعداد DATABASE_URL.`,
                    `Rust API is running (${health?.version ?? ''}), but database status is "${health?.database ?? 'unconfigured'}". Ensure PostgreSQL is running and DATABASE_URL is configured.`,
                  )}
                </div>
                {health?.database_error && (
                  <div
                    dir="ltr"
                    style={{
                      marginTop: 8,
                      padding: '8px 10px',
                      borderRadius: 6,
                      background: 'rgba(0,0,0,0.28)',
                      fontFamily: 'var(--font-mono, monospace)',
                      fontSize: '0.82rem',
                      whiteSpace: 'pre-wrap',
                      wordBreak: 'break-word',
                    }}
                  >
                    {health.database_error}
                  </div>
                )}
                <div style={{ marginTop: 6, fontSize: '0.8rem', opacity: 0.85 }} dir="ltr">
                  {t(
                    'سجل التشغيل التشخيصي: C:\\ProgramData\\InjezlyCafe\\boot.log',
                    'Diagnostic log: C:\\ProgramData\\InjezlyCafe\\boot.log',
                  )}
                </div>
              </Alert>
            ) : (
              <Alert tone="bad" title={t('تعذر الوصول إلى الخادم', 'Unable to Reach API Server')}>
                {lastError ??
                  t(
                    'تأكد من تشغيل cafe-desktop أو cafe-server على نفس الجهاز أو أدخل عنوان الخادم الرئيسي في الشبكة المحلية.',
                    'Ensure cafe-desktop or cafe-server is running, or configure the master LAN node URL below.',
                  )}
              </Alert>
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
            <span className="ids-num">v0.2.0-beta.12</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
