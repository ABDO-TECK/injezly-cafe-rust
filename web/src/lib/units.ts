export type UnitFamily = 'count' | 'cup' | 'pack' | 'box' | 'weight' | 'volume' | 'length';

export interface MeasurementUnitDef {
  code: string;
  label_ar: string;
  label_en: string;
  symbol_ar: string;
  symbol_en: string;
  family: UnitFamily;
  allowDecimal: boolean;
}

export const MEASUREMENT_UNITS: MeasurementUnitDef[] = [
  { code: 'piece', label_ar: 'قطعة / وحدة', label_en: 'Piece / Unit', symbol_ar: 'قطعة', symbol_en: 'pc', family: 'count', allowDecimal: false },
  { code: 'dozen', label_ar: 'دستة (12)', label_en: 'Dozen (12)', symbol_ar: 'دستة', symbol_en: 'dz', family: 'count', allowDecimal: true },
  { code: 'scoop', label_ar: 'سكوب / مغرفة', label_en: 'Scoop', symbol_ar: 'سكوب', symbol_en: 'scoop', family: 'count', allowDecimal: true },
  { code: 'portion', label_ar: 'حصة / وجبة', label_en: 'Portion', symbol_ar: 'حصة', symbol_en: 'portion', family: 'count', allowDecimal: true },
  { code: 'cup', label_ar: 'كوب', label_en: 'Cup', symbol_ar: 'كوب', symbol_en: 'cup', family: 'cup', allowDecimal: true },
  { code: 'bottle', label_ar: 'زجاجة', label_en: 'Bottle', symbol_ar: 'زجاجة', symbol_en: 'btl', family: 'pack', allowDecimal: false },
  { code: 'can', label_ar: 'كان / علبة صفيح', label_en: 'Can', symbol_ar: 'كان', symbol_en: 'can', family: 'pack', allowDecimal: false },
  { code: 'pack', label_ar: 'باكو / عبوة', label_en: 'Pack', symbol_ar: 'باكو', symbol_en: 'pack', family: 'pack', allowDecimal: true },
  { code: 'bag', label_ar: 'كيس / شيكارة', label_en: 'Bag', symbol_ar: 'كيس', symbol_en: 'bag', family: 'pack', allowDecimal: true },
  { code: 'box', label_ar: 'كرتونة / صندوق', label_en: 'Box / Carton', symbol_ar: 'كرتونة', symbol_en: 'box', family: 'box', allowDecimal: true },
  { code: 'kg', label_ar: 'كيلوجرام (كجم)', label_en: 'Kilogram (kg)', symbol_ar: 'كجم', symbol_en: 'kg', family: 'weight', allowDecimal: true },
  { code: 'g', label_ar: 'جرام (جم)', label_en: 'Gram (g)', symbol_ar: 'جم', symbol_en: 'g', family: 'weight', allowDecimal: true },
  { code: 'mg', label_ar: 'ملليجرام (مجم)', label_en: 'Milligram (mg)', symbol_ar: 'مجم', symbol_en: 'mg', family: 'weight', allowDecimal: true },
  { code: 'l', label_ar: 'لتر (ل)', label_en: 'Liter (L)', symbol_ar: 'لتر', symbol_en: 'L', family: 'volume', allowDecimal: true },
  { code: 'ml', label_ar: 'ملليلتر (مل)', label_en: 'Milliliter (ml)', symbol_ar: 'مل', symbol_en: 'ml', family: 'volume', allowDecimal: true },
  { code: 'm', label_ar: 'متر (م)', label_en: 'Meter (m)', symbol_ar: 'م', symbol_en: 'm', family: 'length', allowDecimal: true },
  { code: 'cm', label_ar: 'سنتيمتر (سم)', label_en: 'Centimeter (cm)', symbol_ar: 'سم', symbol_en: 'cm', family: 'length', allowDecimal: true },
];

export function getUnitDef(code?: string | null): MeasurementUnitDef {
  const clean = (code ?? '').trim().toLowerCase();
  return MEASUREMENT_UNITS.find((u) => u.code === clean) ?? MEASUREMENT_UNITS[0];
}

export function unitLabel(code: string | null | undefined, isAr: boolean): string {
  const def = getUnitDef(code);
  return isAr ? def.label_ar : def.label_en;
}

export function unitShortLabel(code: string | null | undefined, isAr: boolean): string {
  const def = getUnitDef(code);
  return isAr ? def.symbol_ar : def.symbol_en;
}

export function compatibleUnits(baseUnitCode?: string | null): MeasurementUnitDef[] {
  const base = getUnitDef(baseUnitCode);
  if (base.family === 'weight' || base.family === 'volume' || base.family === 'length') {
    return MEASUREMENT_UNITS.filter((u) => u.family === base.family);
  }
  return [base];
}

export function isFractionalUnit(code?: string | null, sellByWeight = false): boolean {
  if (sellByWeight) return true;
  const def = getUnitDef(code);
  return def.family === 'weight' || def.family === 'volume' || def.family === 'length';
}

export function formatQty(val: number | string | null | undefined): string {
  const num = typeof val === 'number' ? val : Number(val ?? 0);
  if (!Number.isFinite(num)) return '0';
  const rounded = Math.round(num * 1000) / 1000;
  return Object.is(rounded, -0) ? '0' : String(rounded);
}

export function convertUnitQty(
  qty: number,
  fromCode: string | null | undefined,
  toCode: string | null | undefined,
): number | null {
  if (!Number.isFinite(qty)) return null;
  const from = getUnitDef(fromCode).code;
  const to = getUnitDef(toCode).code;
  if (from === to) return qty;
  const weight: Record<string, number> = { kg: 1000, g: 1, mg: 0.001 };
  const volume: Record<string, number> = { l: 1000, ml: 1 };
  const length: Record<string, number> = { m: 100, cm: 1 };
  if (from in weight && to in weight) return (qty * weight[from]) / weight[to];
  if (from in volume && to in volume) return (qty * volume[from]) / volume[to];
  if (from in length && to in length) return (qty * length[from]) / length[to];
  if (from === 'dozen' && to === 'piece') return qty * 12;
  if (from === 'piece' && to === 'dozen') return qty / 12;
  return null;
}
