import { useState, type FormEvent } from 'react';
import { Alert, Badge, BrandMark, Button, Input, useToast } from '../components/iids';
import { apiClient, ApiError } from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';

export function ClockTamperedPage() {
  const { activation, lastError, refreshBootstrap, logout } = useAuth();
  const { lang, toggleLang, t } = useI18n();
  const { pushToast } = useToast();
  const [checking, setChecking] = useState(false);
  const [showUnlock, setShowUnlock] = useState(false);
  const [unlockCode, setUnlockCode] = useState('');
  const [unlockBusy, setUnlockBusy] = useState(false);
  const [unlockErr, setUnlockErr] = useState<string | null>(null);

  function clockBadgeLabel(): string {
    switch (activation?.clock_status) {
      case 'rolled_back':
        return t('تأخير وقت للخلف', 'Clock Rolled Back');
      case 'forward_jumped':
        return t('قفزة وقت للأمام', 'Forward Time Jump');
      case 'live_drift':
        return t('تعديل وقت أثناء التشغيل', 'Live Clock Change');
      case 'ntp_mismatch':
        return t('اختلاف عن التوقيت العالمي', 'NTP Time Mismatch');
      default:
        return t('خطأ ساعة النظام', '400 CLOCK');
    }
  }

  async function handleRecheck() {
    setChecking(true);
    setUnlockErr(null);
    try {
      await apiClient.recheckSystemClock();
      await refreshBootstrap();
    } catch (err) {
      if (err instanceof ApiError) {
        setUnlockErr(err.message);
      }
    } finally {
      setChecking(false);
    }
  }

  async function handleUnlock(e: FormEvent) {
    e.preventDefault();
    if (!unlockCode.trim()) return;
    setUnlockBusy(true);
    setUnlockErr(null);
    try {
      const res = await apiClient.recheckSystemClock(unlockCode.trim());
      if (res.clock_status === 'valid') {
        pushToast(t('تم فك قفل الوقت بنجاح', 'Clock lock cleared'), 'good');
      }
      await refreshBootstrap();
    } catch (err) {
      setUnlockErr(err instanceof ApiError ? err.message : t('كود فك القفل غير صالح', 'Invalid unlock code'));
    } finally {
      setUnlockBusy(false);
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
              <h1>{t('تم رصد تلاعب في وقت النظام', 'System Clock Tampering Detected')}</h1>
            </div>
            <Badge tone="bad">{clockBadgeLabel()}</Badge>
          </header>

          <div className="ids-auth-body">
            <Alert tone="bad" title={t('توقفت الجلسات لحماية الترخيص والفواتير', 'Sessions Suspended')}>
              {activation?.clock_message ??
                lastError ??
                t(
                  'تاريخ أو وقت جهاز التشغيل غير متطابق مع آخر توقيت موثق بالنظام. يرجى ضبط ساعة الجهاز الصحيحة ثم إعادة الفحص.',
                  'The device clock does not match verified system time. Correct the device clock and retry.',
                )}
            </Alert>

            {activation?.machine_code && (
              <div className="ids-hw-box">
                <span className="ids-eyebrow">{t('كود الجهاز (للدعم الفني)', 'Machine Code')}</span>
                <div className="ids-hw-val">
                  <span className="ids-mono" data-latin-digits="true">{activation.machine_code}</span>
                </div>
              </div>
            )}

            <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
              <Button
                variant="primary"
                icon="refresh"
                loading={checking}
                onClick={() => void handleRecheck()}
              >
                {t('إعادة فحص ومزامنة الوقت', 'Re-verify & Sync Clock')}
              </Button>
              <Button variant="secondary" icon="key" onClick={() => setShowUnlock((v) => !v)}>
                {t('كود فك القفل (دعم فني)', 'Support Unlock Code')}
              </Button>
              <Button variant="secondary" icon="logout" onClick={() => void logout()}>
                {t('تسجيل الخروج', 'Sign Out')}
              </Button>
            </div>

            {showUnlock && (
              <form
                style={{ display: 'grid', gap: 10, paddingTop: 10, borderTop: '1px solid var(--ids-border)' }}
                onSubmit={(e) => void handleUnlock(e)}
              >
                <Input
                  label={t('كود فك قفل الوقت لمرة واحدة (CLK2-...)', 'One-Time Clock Unlock Code (CLK2-...)')}
                  value={unlockCode}
                  onChange={(e) => setUnlockCode(e.target.value)}
                  dir="ltr"
                  mono
                  placeholder="CLK2-..."
                  error={unlockErr}
                />
                <Button type="submit" variant="primary" loading={unlockBusy}>
                  {t('تأكيد وفك القفل', 'Verify & Unlock')}
                </Button>
              </form>
            )}
          </div>

          <footer className="ids-auth-footer">
            <span>{t('حماية السجلات المالية والفواتير والاشتراك', 'Invoice & License Clock Integrity')}</span>
            <span className="ids-num">v0.2.0-beta.32</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
