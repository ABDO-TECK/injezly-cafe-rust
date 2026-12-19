import { useState, type FormEvent } from 'react';
import { Alert, Badge, BrandMark, Button, Input, useToast } from '../components/iids';
import { ApiError } from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';

export function ActivationPage() {
  const { activation, activate, refreshBootstrap } = useAuth();
  const { lang, toggleLang, t } = useI18n();
  const { pushToast } = useToast();

  const [serialKey, setSerialKey] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function copyValue(label: string, value: string) {
    try {
      await navigator.clipboard.writeText(value);
      pushToast(t(`تم نسخ ${label}`, `Copied ${label}`), 'good');
    } catch {
      pushToast(t('تعذر النسخ التلقائي، انسخ القيمة يدوياً', 'Clipboard unavailable'), 'warn');
    }
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    if (!serialKey.trim()) {
      setError(t('يرجى إدخال مفتاح التفعيل أولاً.', 'Please enter the activation serial key.'));
      return;
    }

    setSubmitting(true);
    try {
      await activate(serialKey);
      pushToast(t('تم تفعيل النسخة بنجاح', 'System activated successfully'), 'good');
    } catch (err) {
      if (err instanceof ApiError) {
        setError(err.message);
      } else {
        setError(t('حدث خطأ غير متوقع أثناء التفعيل.', 'Unexpected activation error.'));
      }
    } finally {
      setSubmitting(false);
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
            <div className="ids-eyebrow">
              {t('ترخيص العتاد والحماية', 'HARDWARE LICENSE ACTIVATION')}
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
              <div className="ids-eyebrow">{t('بوابة التفعيل', 'LICENSE GATE')}</div>
              <h1>{t('تفعيل الجهاز الرئيسي', 'Activate Master Terminal')}</h1>
            </div>
            <Badge tone="warn">{t('غير مفعّل', 'Not Activated')}</Badge>
          </header>

          <form className="ids-auth-body" onSubmit={(e) => void handleSubmit(e)}>
            <Alert tone="info">
              {t(
                'ارسل بصمة الجهاز التالية للدعم الفني للحصول على مفتاح التفعيل المخصص لهذا الجهاز.',
                'Provide the hardware fingerprint below to receive the activation key for this machine.',
              )}
            </Alert>

            <div className="ids-hw-grid">
              <div className="ids-hw-box">
                <span className="ids-eyebrow">{t('معرف المعالج', 'Processor ID')}</span>
                <div className="ids-hw-val">
                  <span className="ids-mono">{activation?.processor_id ?? '—'}</span>
                  {activation?.processor_id && (
                    <Button
                      variant="ghost"
                      size="compact"
                      icon="copy"
                      onClick={() => void copyValue('Processor ID', activation.processor_id)}
                    >
                      {t('نسخ', 'Copy')}
                    </Button>
                  )}
                </div>
              </div>

              <div className="ids-hw-box">
                <span className="ids-eyebrow">{t('معرف القرص الصلب', 'HDD ID')}</span>
                <div className="ids-hw-val">
                  <span className="ids-mono">{activation?.hdd_id ?? '—'}</span>
                  {activation?.hdd_id && (
                    <Button
                      variant="ghost"
                      size="compact"
                      icon="copy"
                      onClick={() => void copyValue('HDD ID', activation.hdd_id)}
                    >
                      {t('نسخ', 'Copy')}
                    </Button>
                  )}
                </div>
              </div>
            </div>

            {error && (
              <Alert tone="bad" title={t('فشل التفعيل', 'Activation Failed')}>
                {error}
              </Alert>
            )}

            <Input
              label={t('مفتاح التفعيل', 'Activation Serial Key')}
              value={serialKey}
              onChange={(e) => setSerialKey(e.target.value.toUpperCase())}
              leadingIcon="key"
              dir="ltr"
              mono
              autoComplete="off"
              placeholder="INJ-XXXX-XXXX-XXXX"
              error={error}
            />

            <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
              <Button
                type="submit"
                variant="primary"
                size="touch"
                icon="shield"
                loading={submitting}
                fullWidth
              >
                {t('تفعيل النظام الآن', 'Activate System')}
              </Button>
              <Button
                variant="secondary"
                icon="refresh"
                onClick={() => void refreshBootstrap()}
              >
                {t('تحديث الحالة', 'Refresh Status')}
              </Button>
            </div>
          </form>

          <footer className="ids-auth-footer">
            <span>{t('حماية وترخيص جهاز العمل', 'Hardware License Verification')}</span>
            <span className="ids-num">v0.2.0-beta.27</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
