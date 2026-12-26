import type { IconName } from '../components/iids';
import type { PaymentMethodOption } from './api';

export const DEFAULT_PAYMENT_METHODS: PaymentMethodOption[] = [
  {
    code: 'cash',
    label_ar: 'نقدي',
    label_en: 'Cash',
    icon: 'cash',
    is_active: true,
    is_system: true,
  },
];

export const PAYMENT_METHOD_PRESETS: Array<Omit<PaymentMethodOption, 'is_system'>> = [
  { code: 'credit_card', label_ar: 'بطاقة بنكية', label_en: 'Credit Card', icon: 'card', is_active: true },
  { code: 'instapay', label_ar: 'إنستاباي', label_en: 'InstaPay', icon: 'phone', is_active: true },
  { code: 'vodafone_cash', label_ar: 'فودافون كاش', label_en: 'Vodafone Cash', icon: 'phone', is_active: true },
  { code: 'bank_transfer', label_ar: 'تحويل بنكي', label_en: 'Bank Transfer', icon: 'arrow', is_active: true },
  { code: 'wallet', label_ar: 'محفظة إلكترونية', label_en: 'Digital Wallet', icon: 'layers', is_active: true },
];

export const PAYMENT_ICON_OPTIONS: Array<{ value: string; labelAr: string; labelEn: string }> = [
  { value: 'card', labelAr: 'بطاقة', labelEn: 'Card' },
  { value: 'phone', labelAr: 'محفظة / هاتف', labelEn: 'Phone / Wallet' },
  { value: 'arrow', labelAr: 'تحويل', labelEn: 'Transfer' },
  { value: 'store', labelAr: 'بنك', labelEn: 'Bank' },
  { value: 'layers', labelAr: 'أخرى', labelEn: 'Layers' },
  { value: 'globe', labelAr: 'إلكتروني', labelEn: 'Online' },
  { value: 'cash', labelAr: 'نقدي', labelEn: 'Cash' },
];

const VALID_ICONS = new Set<IconName>([
  'cash',
  'card',
  'arrow',
  'layers',
  'phone',
  'globe',
  'store',
  'orders',
]);

export function resolvePaymentMethodIcon(icon?: string): IconName {
  const norm = (icon ?? '').trim().toLowerCase() as IconName;
  return VALID_ICONS.has(norm) ? norm : 'card';
}

export function normalizePaymentMethods(methods?: PaymentMethodOption[]): PaymentMethodOption[] {
  const list = Array.isArray(methods) ? methods : [];
  const seen = new Set<string>();
  const others: PaymentMethodOption[] = [];
  let cashItem: PaymentMethodOption | null = null;

  for (const item of list) {
    const code = (item.code ?? '').trim().toLowerCase();
    if (!code) continue;
    if (code === 'cash') {
      if (!cashItem) {
        cashItem = {
          code: 'cash',
          label_ar: item.label_ar?.trim() || 'نقدي',
          label_en: item.label_en?.trim() || 'Cash',
          icon: 'cash',
          is_active: true,
          is_system: true,
        };
      }
      continue;
    }
    if (seen.has(code)) continue;
    seen.add(code);
    others.push({
      code,
      label_ar: item.label_ar?.trim() || item.label_en?.trim() || code,
      label_en: item.label_en?.trim() || item.label_ar?.trim() || code,
      icon: resolvePaymentMethodIcon(item.icon),
      is_active: item.is_active !== false,
      is_system: false,
    });
  }

  return [cashItem ?? DEFAULT_PAYMENT_METHODS[0], ...others];
}

export function getActivePaymentMethods(methods?: PaymentMethodOption[]): PaymentMethodOption[] {
  const normalized = normalizePaymentMethods(methods);
  const active = normalized.filter((m) => m.is_active || m.code === 'cash');
  return active.length > 0 ? active : DEFAULT_PAYMENT_METHODS;
}

export function resolvePaymentMethodLabel(
  code: string,
  methods: PaymentMethodOption[] | undefined,
  isAr: boolean,
): string {
  const norm = (code ?? '').trim().toLowerCase();
  const matched = normalizePaymentMethods(methods).find((m) => m.code === norm);
  if (matched) {
    return isAr ? matched.label_ar || matched.label_en : matched.label_en || matched.label_ar;
  }
  switch (norm) {
    case 'cash':
      return isAr ? 'نقدي' : 'Cash';
    case 'credit_card':
      return isAr ? 'بطاقة بنكية' : 'Credit Card';
    case 'bank_transfer':
      return isAr ? 'تحويل بنكي' : 'Bank Transfer';
    case 'wallet':
      return isAr ? 'محفظة إلكترونية' : 'Digital Wallet';
    case 'instapay':
      return isAr ? 'إنستاباي' : 'InstaPay';
    case 'vodafone_cash':
      return isAr ? 'فودافون كاش' : 'Vodafone Cash';
    case 'other':
      return isAr ? 'أخرى' : 'Other';
    default:
      return code;
  }
}

export function generatePaymentMethodCode(
  labelAr: string,
  labelEn: string,
  existingCodes: Set<string>,
): string {
  const seed = (labelEn || labelAr)
    .trim()
    .toLowerCase()
    .replace(/\s+/g, '_')
    .replace(/[^\p{L}\p{N}_-]+/gu, '')
    .slice(0, 48);
  const base = seed && seed !== 'cash' ? seed : 'custom_method';
  if (!existingCodes.has(base)) return base;
  let n = 2;
  while (existingCodes.has(`${base}_${n}`)) n += 1;
  return `${base}_${n}`;
}
