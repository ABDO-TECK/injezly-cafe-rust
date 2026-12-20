import { useState } from 'react';
import { Alert, Badge, BrandMark, Button } from '../components/iids';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';

export function ClockTamperedPage() {
  const { lastError, refreshBootstrap, logout } = useAuth();
  const { lang, toggleLang, t } = useI18n();
  const [checking, setChecking] = useState(false);

  async function handleRecheck() {
    setChecking(true);
    try {
      await refreshBootstrap();
    } finally {
      setChecking(false);
    }
  }

  return (
    <div className="ids-auth-stage">
      <header className="ids-auth-topbar">
        <div className="ids-brand">
          <BrandMark size={34} />
          <div>
            <div className="ids-wordmark">
              {lang === 'ar' ? (
                <>إنجزلي<b>.</b> كافيه</>
              ) : (
                <>injezly<b>.</b> cafe</>
              )}
            </div>
            <div className="ids-eyebrow">{t('قفل الساعة الرتيبة', 'MONOTONIC CLOCK GUARD')}</div>
          </div>
        </div>

        <Button variant="secondary" size="compact" icon="globe" onClick={toggleLang}>
          {lang === 'ar' ? 'English' : 'العربية'}
        </Button>
      </header>

      <main className="ids-auth-center">
        <section className="ids-auth-card">
          <header className="ids-auth-header">
            <div>
              <div className="ids-eyebrow">{t('تنبيه أمني', 'SECURITY LOCK')}</div>
              <h1>{t('تم رصد تلاعب في وقت النظام', 'System Clock Rollback Detected')}</h1>
            </div>
            <Badge tone="bad" mono>
              400 CLOCK
            </Badge>
          </header>

          <div className="ids-auth-body">
            <Alert tone="bad" title={t('توقفت الجلسات مؤقتاً', 'Sessions Suspended')}>
              {lastError ??
                t(
                  'تاريخ أو وقت جهاز التشغيل أقدم من آخر توقيت موثق بالنظام. يرجى ضبط ساعة الجهاز الصحيحة ثم إعادة المحاولة.',
                  'The device clock is earlier than the last verified system timestamp. Correct the device clock and retry.',
                )}
            </Alert>

            <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
              <Button
                variant="primary"
                icon="refresh"
                loading={checking}
                onClick={() => void handleRecheck()}
              >
                {t('إعادة فحص الوقت', 'Re-verify Clock')}
              </Button>
              <Button variant="secondary" icon="logout" onClick={() => void logout()}>
                {t('تسجيل الخروج', 'Sign Out')}
              </Button>
            </div>
          </div>

          <footer className="ids-auth-footer">
            <span>{t('حماية السجلات المالية والفواتير', 'Invoice & Ledger Clock Integrity')}</span>
            <span className="ids-num">v0.2.0-beta.28</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
