import { useMemo, useState } from 'react';
import { Badge, Button, Icon, Input, Select, Switch } from './iids';
import type { PaymentMethodOption } from '../lib/api';
import { useI18n } from '../lib/i18n';
import {
  PAYMENT_ICON_OPTIONS,
  PAYMENT_METHOD_PRESETS,
  generatePaymentMethodCode,
  normalizePaymentMethods,
  resolvePaymentMethodIcon,
} from '../lib/paymentMethods';

export interface PaymentMethodsManagerProps {
  value?: PaymentMethodOption[];
  onChange: (next: PaymentMethodOption[]) => void;
}

export function PaymentMethodsManager({ value, onChange }: PaymentMethodsManagerProps) {
  const { t, lang } = useI18n();
  const isAr = lang === 'ar';

  const methods = useMemo(() => normalizePaymentMethods(value), [value]);
  const existingCodes = useMemo(() => new Set(methods.map((m) => m.code)), [methods]);
  const availablePresets = useMemo(
    () => PAYMENT_METHOD_PRESETS.filter((p) => !existingCodes.has(p.code)),
    [existingCodes],
  );

  const [newLabelAr, setNewLabelAr] = useState('');
  const [newLabelEn, setNewLabelEn] = useState('');
  const [newIcon, setNewIcon] = useState('card');

  function handleAddCustom() {
    const ar = newLabelAr.trim();
    const en = newLabelEn.trim() || ar;
    if (!ar && !en) return;
    const code = generatePaymentMethodCode(ar, en, existingCodes);
    const next: PaymentMethodOption[] = [
      ...methods,
      {
        code,
        label_ar: ar || en,
        label_en: en,
        icon: newIcon,
        is_active: true,
        is_system: false,
      },
    ];
    onChange(next);
    setNewLabelAr('');
    setNewLabelEn('');
    setNewIcon('card');
  }

  function handleToggle(code: string, isActive: boolean) {
    if (code === 'cash') return;
    onChange(methods.map((m) => (m.code === code ? { ...m, is_active: isActive } : m)));
  }

  function handleRemove(code: string) {
    if (code === 'cash') return;
    onChange(methods.filter((m) => m.code !== code));
  }

  return (
    <div
      style={{
        display: 'grid',
        gap: 10,
        padding: 12,
        borderRadius: 10,
        border: '1px solid var(--ids-border)',
        background: 'var(--ids-raised)',
      }}
    >
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ display: 'grid', gap: 2 }}>
          <strong style={{ fontSize: 13 }}>
            {t('طرق الدفع المتاحة عند الكاشير', 'Available Cashier Payment Methods')}
          </strong>
          <span className="ids-muted" style={{ fontSize: 11.5 }}>
            {t(
              'النقدي مفعّل كخيار افتراضي دائم. يمكنك إضافة أو تعطيل أو حذف أي طرق دفع أخرى حسب حاجة الكافيه.',
              'Cash is always enabled by default. Add, toggle, or remove any additional payment methods as needed.',
            )}
          </span>
        </div>
        <Badge tone="accent">
          {t(
            `${methods.filter((m) => m.is_active).length} مفعّلة`,
            `${methods.filter((m) => m.is_active).length} active`,
          )}
        </Badge>
      </div>

      {/* Configured methods list */}
      <div style={{ display: 'grid', gap: 8 }}>
        {methods.map((method) => {
          const isCash = method.code === 'cash';
          return (
            <div
              key={method.code}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 10,
                flexWrap: 'wrap',
                padding: '8px 10px',
                borderRadius: 8,
                border: '1px solid var(--ids-border-strong)',
                background: 'var(--ids-panel)',
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 9, minWidth: 0 }}>
                <span
                  style={{
                    width: 32,
                    height: 32,
                    borderRadius: 7,
                    display: 'grid',
                    placeItems: 'center',
                    background: method.is_active ? 'var(--ids-accent-subtle)' : 'var(--ids-raised)',
                    color: method.is_active ? 'var(--ids-accent)' : 'var(--ids-muted)',
                    border: '1px solid var(--ids-border-strong)',
                    flexShrink: 0,
                  }}
                >
                  <Icon name={resolvePaymentMethodIcon(method.icon)} size={16} />
                </span>
                <div style={{ display: 'grid', gap: 1, minWidth: 0 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    <strong style={{ fontSize: 13 }}>
                      {isAr ? method.label_ar : method.label_en}
                    </strong>
                    {method.label_ar !== method.label_en && (
                      <span className="ids-muted" style={{ fontSize: 11.5 }}>
                        ({isAr ? method.label_en : method.label_ar})
                      </span>
                    )}
                    {isCash && (
                      <Badge tone="good">{t('افتراضي دائم', 'Default')}</Badge>
                    )}
                  </div>
                  <span className="ids-mono ids-muted" style={{ fontSize: 10.5 }}>
                    {method.code}
                  </span>
                </div>
              </div>

              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <Switch
                  checked={isCash ? true : method.is_active}
                  disabled={isCash}
                  label={isCash || method.is_active ? t('مفعّلة', 'Active') : t('معطّلة', 'Disabled')}
                  onChange={(next) => handleToggle(method.code, next)}
                />
                {!isCash && (
                  <Button
                    type="button"
                    size="compact"
                    variant="danger"
                    icon="trash"
                    onClick={() => handleRemove(method.code)}
                  >
                    {t('حذف', 'Delete')}
                  </Button>
                )}
              </div>
            </div>
          );
        })}
      </div>

      {/* Quick-add presets */}
      {availablePresets.length > 0 && (
        <div style={{ display: 'grid', gap: 6 }}>
          <span className="ids-muted" style={{ fontSize: 11.5 }}>
            {t('إضافة سريعة:', 'Quick add:')}
          </span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {availablePresets.map((preset) => (
              <Button
                key={preset.code}
                type="button"
                size="compact"
                variant="secondary"
                icon="plus"
                onClick={() =>
                  onChange([...methods, { ...preset, is_active: true, is_system: false }])
                }
              >
                {isAr ? preset.label_ar : preset.label_en}
              </Button>
            ))}
          </div>
        </div>
      )}

      {/* Custom add row */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'minmax(130px, 1fr) minmax(130px, 1fr) 130px auto',
          gap: 8,
          alignItems: 'end',
          paddingTop: 6,
          borderTop: '1px dashed var(--ids-border)',
        }}
      >
        <Input
          label={t('اسم الطريقة (عربي)', 'Method Name (AR)')}
          value={newLabelAr}
          onChange={(e) => setNewLabelAr(e.target.value)}
          placeholder={t('مثال: فيزا / تابي', 'e.g. Visa / Tabby')}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              handleAddCustom();
            }
          }}
        />
        <Input
          label={t('الاسم بالإنجليزية (اختياري)', 'Name (EN, optional)')}
          value={newLabelEn}
          onChange={(e) => setNewLabelEn(e.target.value)}
          placeholder="Visa / Tabby"
          dir="ltr"
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              handleAddCustom();
            }
          }}
        />
        <Select
          label={t('الأيقونة', 'Icon')}
          value={newIcon}
          onChange={(e) => setNewIcon(e.target.value)}
          options={PAYMENT_ICON_OPTIONS.map((opt) => ({
            value: opt.value,
            label: isAr ? opt.labelAr : opt.labelEn,
          }))}
        />
        <Button
          type="button"
          variant="primary"
          size="compact"
          icon="plus"
          disabled={!newLabelAr.trim() && !newLabelEn.trim()}
          onClick={handleAddCustom}
        >
          {t('إضافة', 'Add')}
        </Button>
      </div>
    </div>
  );
}
