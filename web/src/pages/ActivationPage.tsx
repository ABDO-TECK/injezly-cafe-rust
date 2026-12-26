import { useRef, useState, type ChangeEvent, type FormEvent } from 'react';
import { Alert, Badge, BrandMark, Button, Input, useToast } from '../components/iids';
import { ApiError } from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';
import { useTheme } from '../lib/theme';

export function ActivationPage() {
  const { activation, activate, refreshBootstrap } = useAuth();
  const { lang, toggleLang, t } = useI18n();
  const { theme, toggleTheme } = useTheme();
  const { pushToast } = useToast();
  const fileRef = useRef<HTMLInputElement | null>(null);

  const [serialKey, setSerialKey] = useState('');
  const [showRawHw, setShowRawHw] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const machineCode = activation?.machine_code || activation?.processor_id || '—';

  function statusBadge(): { label: string; tone: 'bad' | 'warn' } {
    switch (activation?.license_mode) {
      case 'expired':
        return { label: t('منتهي الصلاحية', 'Expired'), tone: 'bad' };
      case 'hardware_mismatch':
        return { label: t('تغيّر العتاد أو البارتشن', 'Hardware Changed'), tone: 'bad' };
      default:
        return { label: t('غير مفعّل', 'Not Activated'), tone: 'warn' };
    }
  }

  async function copyValue(label: string, value: string) {
    try {
      await navigator.clipboard.writeText(value);
      pushToast(t(`تم نسخ ${label}`, `Copied ${label}`), 'good');
    } catch {
      pushToast(t('تعذر النسخ التلقائي، انسخ القيمة يدوياً', 'Clipboard unavailable'), 'warn');
    }
  }

  async function handleFileImport(e: ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    try {
      const content = await file.text();
      setSerialKey(content.trim());
      setError(null);
      pushToast(
        t('تم استيراد ملف الترخيص — اضغط «تفعيل النظام الآن»', 'License file loaded — click Activate'),
        'info',
      );
    } catch {
      setError(t('تعذر قراءة ملف الترخيص المحدد.', 'Failed reading license file.'));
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

  const badge = statusBadge();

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
              {t('ترخيص العتاد والاشتراك الزمني', 'HARDWARE & TIME LICENSE GATE')}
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
              <div className="ids-eyebrow">{t('بوابة التفعيل', 'LICENSE GATE')}</div>
              <h1>{t('تفعيل الجهاز الرئيسي', 'Activate Master Terminal')}</h1>
            </div>
            <Badge tone={badge.tone}>{badge.label}</Badge>
          </header>

          <form className="ids-auth-body" onSubmit={(e) => void handleSubmit(e)}>
            <Alert tone={activation?.lock_reason ? 'bad' : 'info'}>
              {activation?.lock_reason ??
                t(
                  'أرسل كود الجهاز التالي للدعم الفني للحصول على مفتاح تفعيل أو ملف ترخيص (.injzlic) مخصص لهذا الجهاز والبارتشن.',
                  'Send the Machine Code below to support to receive a signed key or .injzlic file bound to this machine and partitions.',
                )}
            </Alert>

            <div className="ids-hw-box">
              <span className="ids-eyebrow">{t('كود الجهاز الفريد (Machine Code)', 'Machine Code')}</span>
              <div className="ids-hw-val" style={{ marginTop: 4 }}>
                <span className="ids-mono" data-latin-digits="true" style={{ fontSize: 16, fontWeight: 700 }}>
                  {machineCode}
                </span>
                {machineCode !== '—' && (
                  <Button
                    type="button"
                    variant="secondary"
                    size="compact"
                    icon="copy"
                    onClick={() => void copyValue(t('كود الجهاز', 'Machine Code'), machineCode)}
                  >
                    {t('نسخ كود الجهاز', 'Copy Code')}
                  </Button>
                )}
              </div>
            </div>

            <div>
              <Button
                type="button"
                variant="ghost"
                size="compact"
                onClick={() => setShowRawHw((v) => !v)}
              >
                {showRawHw
                  ? t('إخفاء تفاصيل المعالج والبارتشن', 'Hide Hardware Details')
                  : t('عرض تفاصيل المعالج والبارتشن', 'Show CPU & Partition Details')}
              </Button>
            </div>

            {showRawHw && (
              <div className="ids-hw-grid">
                <div className="ids-hw-box">
                  <span className="ids-eyebrow">{t('معرف المعالج (CPUID)', 'Processor ID')}</span>
                  <div className="ids-hw-val">
                    <span className="ids-mono">{activation?.processor_id ?? '—'}</span>
                  </div>
                </div>
                <div className="ids-hw-box">
                  <span className="ids-eyebrow">{t('بارتشن التثبيت', 'Install Partition')}</span>
                  <div className="ids-hw-val">
                    <span className="ids-mono">{activation?.install_volume_id ?? '—'}</span>
                  </div>
                </div>
                <div className="ids-hw-box">
                  <span className="ids-eyebrow">{t('بارتشن قاعدة البيانات', 'Data Partition')}</span>
                  <div className="ids-hw-val">
                    <span className="ids-mono">{activation?.data_volume_id ?? '—'}</span>
                  </div>
                </div>
              </div>
            )}

            {error && (
              <Alert tone="bad" title={t('فشل التفعيل', 'Activation Failed')}>
                {error}
              </Alert>
            )}

            <div style={{ display: 'grid', gap: 8 }}>
              <Input
                label={t('مفتاح التفعيل أو محتوى ملف الترخيص (INJ2-...)', 'Activation Serial Key (INJ2-...)')}
                value={serialKey}
                onChange={(e) => setSerialKey(e.target.value)}
                leadingIcon="key"
                dir="ltr"
                mono
                autoComplete="off"
                placeholder="INJ2-XXXX-XXXX-XXXX-..."
                error={error}
              />
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <input
                  ref={fileRef}
                  type="file"
                  accept=".injzlic,.json,.txt"
                  style={{ display: 'none' }}
                  onChange={(e) => void handleFileImport(e)}
                />
                <Button
                  type="button"
                  variant="secondary"
                  size="compact"
                  icon="upload"
                  onClick={() => fileRef.current?.click()}
                >
                  {t('استيراد ملف ترخيص (.injzlic)', 'Import .injzlic File')}
                </Button>
              </div>
            </div>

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
                type="button"
                variant="secondary"
                icon="refresh"
                onClick={() => void refreshBootstrap()}
              >
                {t('تحديث الحالة', 'Refresh Status')}
              </Button>
            </div>
          </form>

          <footer className="ids-auth-footer">
            <span>{t('حماية وترخيص جهاز العمل (Ed25519)', 'Hardware License Verification (Ed25519)')}</span>
            <span className="ids-num">v0.2.0-beta.34</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
