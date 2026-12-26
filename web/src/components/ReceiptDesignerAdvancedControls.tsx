import { useState } from 'react';
import { Button, Input, Select, Surface, useToast } from './iids';
import type {
  PrintTemplateSettings,
  ReceiptCustomFont,
  ReceiptDetailSlot,
  ReceiptTableBorderStyle,
  ReceiptTablesConfig,
  ReceiptTextStyle,
  ReceiptTypographyConfig,
  TableSectionStyle,
} from '../lib/api';
import { useI18n } from '../lib/i18n';

export const DEFAULT_TEXT_STYLE: ReceiptTextStyle = {
  font_family: 'inherit',
  size_pct: 100,
  font_weight: 0,
};

export const DEFAULT_TYPOGRAPHY_CONFIG: ReceiptTypographyConfig = {
  global_font: 'calibri',
  header_title: { ...DEFAULT_TEXT_STYLE },
  invoice_title: { ...DEFAULT_TEXT_STYLE },
  header_sub: { ...DEFAULT_TEXT_STYLE },
  details: { ...DEFAULT_TEXT_STYLE },
  table_header: { ...DEFAULT_TEXT_STYLE },
  table_body: { ...DEFAULT_TEXT_STYLE },
  totals: { ...DEFAULT_TEXT_STYLE },
  footer: { ...DEFAULT_TEXT_STYLE },
};

export const DEFAULT_TABLE_SECTION_STYLE: TableSectionStyle = {
  width_pct: 100,
  cell_pad_y_tenths_mm: 5,
  cell_pad_x_tenths_mm: 6,
  margin_y_tenths_mm: 10,
  border_style: 'full',
};

export const DEFAULT_TABLES_CONFIG: ReceiptTablesConfig = {
  density_preset: 'compact',
  global_section_gap_tenths_mm: 12,
  details_row_gap_tenths_mm: 4,
  details_col_gap_tenths_mm: 10,
  details_border_style: 'none',
  items_table: { ...DEFAULT_TABLE_SECTION_STYLE },
  totals_table: {
    width_pct: 100,
    cell_pad_y_tenths_mm: 5,
    cell_pad_x_tenths_mm: 7,
    margin_y_tenths_mm: 8,
    border_style: 'full',
  },
  totals_label_pct: 64,
  column_widths: {
    index_pct: 8,
    product_pct: 44,
    quantity_pct: 12,
    unit_price_pct: 17,
    line_total_pct: 19,
  },
  kitchen_table: { ...DEFAULT_TABLE_SECTION_STYLE },
};

function migrateDetailBlocks(rawBlocks: ReceiptDetailSlot[] | undefined, fallback: ReceiptDetailSlot[]): ReceiptDetailSlot[] {
  const source = Array.isArray(rawBlocks) ? rawBlocks : fallback;
  const out: ReceiptDetailSlot[] = [];
  const seen = new Set<string>();
  for (const slot of source) {
    if (slot.key === 'table_or_waiter') {
      if (!seen.has('table_number')) {
        seen.add('table_number');
        out.push({ key: 'table_number', visible: slot.visible, align: slot.align, zone: slot.zone });
      }
      if (!seen.has('waiter_name')) {
        seen.add('waiter_name');
        out.push({ key: 'waiter_name', visible: slot.visible, align: 'right', zone: 'right' });
      }
      continue;
    }
    if (!seen.has(slot.key)) {
      seen.add(slot.key);
      out.push(slot);
    }
  }
  for (const def of fallback) {
    if (!seen.has(def.key)) {
      seen.add(def.key);
      out.push(def);
    }
  }
  return out;
}

export function normalizePrintTemplate(
  raw: Partial<PrintTemplateSettings> | null | undefined,
  fallback: PrintTemplateSettings,
): PrintTemplateSettings {
  if (!raw) return fallback;
  return {
    ...fallback,
    ...raw,
    header_blocks: raw.header_blocks ?? fallback.header_blocks,
    detail_blocks: migrateDetailBlocks(raw.detail_blocks, fallback.detail_blocks),
    receipt_columns: {
      ...fallback.receipt_columns,
      ...(raw.receipt_columns ?? {}),
      modifiers_display_mode:
        raw.receipt_columns?.modifiers_display_mode === 'paid_only' ||
        raw.receipt_columns?.modifiers_display_mode === 'none'
          ? raw.receipt_columns.modifiers_display_mode
          : 'all',
    },
    kitchen_columns: { ...fallback.kitchen_columns, ...(raw.kitchen_columns ?? {}) },
    custom_fonts: Array.isArray(raw.custom_fonts) ? raw.custom_fonts : [],
    typography: {
      ...DEFAULT_TYPOGRAPHY_CONFIG,
      ...(raw.typography ?? {}),
      header_title: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.header_title ?? {}) },
      invoice_title: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.invoice_title ?? {}) },
      header_sub: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.header_sub ?? {}) },
      details: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.details ?? {}) },
      table_header: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.table_header ?? {}) },
      table_body: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.table_body ?? {}) },
      totals: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.totals ?? {}) },
      footer: { ...DEFAULT_TEXT_STYLE, ...(raw.typography?.footer ?? {}) },
    },
    tables: {
      ...DEFAULT_TABLES_CONFIG,
      ...(raw.tables ?? {}),
      items_table: { ...DEFAULT_TABLES_CONFIG.items_table, ...(raw.tables?.items_table ?? {}) },
      totals_table: { ...DEFAULT_TABLES_CONFIG.totals_table, ...(raw.tables?.totals_table ?? {}) },
      kitchen_table: { ...DEFAULT_TABLES_CONFIG.kitchen_table, ...(raw.tables?.kitchen_table ?? {}) },
      column_widths: {
        ...DEFAULT_TABLES_CONFIG.column_widths,
        ...(raw.tables?.column_widths ?? {}),
      },
    },
    show_footer_branch_address: raw.show_footer_branch_address ?? fallback.show_footer_branch_address ?? true,
    show_footer_branch_phone: raw.show_footer_branch_phone ?? fallback.show_footer_branch_phone ?? true,
    show_footer_message: raw.show_footer_message ?? fallback.show_footer_message ?? true,
    custom_branch_address: raw.custom_branch_address ?? fallback.custom_branch_address ?? '',
    custom_branch_phone: raw.custom_branch_phone ?? fallback.custom_branch_phone ?? '',
    qr_label: raw.qr_label ?? fallback.qr_label ?? 'امسح الـ QR Code',
    show_kitchen_footer_note: raw.show_kitchen_footer_note ?? fallback.show_kitchen_footer_note ?? false,
    kitchen_footer_note: raw.kitchen_footer_note ?? fallback.kitchen_footer_note ?? '',
  };
}

const BUILTIN_FONT_OPTIONS: Array<{ value: string; labelAr: string; labelEn: string }> = [
  { value: 'calibri', labelAr: 'Calibri — الافتراضي (خفيف ومضغوط)', labelEn: 'Calibri — Default (Compact & Clean)' },
  { value: 'tahoma', labelAr: 'Tahoma — واضح جداً للحراري', labelEn: 'Tahoma — Crisp Thermal' },
  { value: 'segoe_ui', labelAr: 'Segoe UI — عصري ونظيف', labelEn: 'Segoe UI — Modern Clean' },
  { value: 'arial', labelAr: 'Arial — قياسي متوازن', labelEn: 'Arial — Classic Balanced' },
  { value: 'simplified_arabic', labelAr: 'Simplified Arabic — عربي رسمي', labelEn: 'Simplified Arabic' },
  { value: 'sakkal_majalla', labelAr: 'Sakkal Majalla — عربي أنيق', labelEn: 'Sakkal Majalla' },
  { value: 'traditional_arabic', labelAr: 'Traditional Arabic — تقليدي', labelEn: 'Traditional Arabic' },
  { value: 'andalus', labelAr: 'Andalus — أندلسي مميز', labelEn: 'Andalus' },
  { value: 'courier_new', labelAr: 'Courier New — ثابت العرض', labelEn: 'Courier New — Monospace' },
  { value: 'default', labelAr: 'نظام افتراضي احتياطي', labelEn: 'System Fallback' },
];

type TypographySectionKey =
  | 'header_title'
  | 'invoice_title'
  | 'header_sub'
  | 'details'
  | 'table_header'
  | 'table_body'
  | 'totals'
  | 'footer';

export function ReceiptTypographyControls({
  tmpl,
  onUpdate,
}: {
  tmpl: PrintTemplateSettings;
  onUpdate: (updater: (prev: PrintTemplateSettings) => PrintTemplateSettings) => void;
}) {
  const { t } = useI18n();
  const { pushToast } = useToast();
  const [newFontName, setNewFontName] = useState('');

  const customFonts = tmpl.custom_fonts ?? [];
  const typography = tmpl.typography ?? DEFAULT_TYPOGRAPHY_CONFIG;

  const fontChoices = [
    ...BUILTIN_FONT_OPTIONS.map((f) => ({ value: f.value, label: t(f.labelAr, f.labelEn) })),
    ...customFonts.map((f) => ({
      value: `custom:${f.id}`,
      label: `★ ${f.name} (${f.format.toUpperCase()})`,
    })),
  ];

  const sectionFontChoices = [
    { value: 'inherit', label: t('نفس الخط العام للفاتورة', 'Inherit Global Font') },
    ...fontChoices,
  ];

  function handleFontFileChange(file: File | undefined) {
    if (!file) return;
    if (customFonts.length >= 6) {
      pushToast(t('الحد الأقصى 6 خطوط خارجية مخصصة', 'Maximum 6 custom fonts allowed'), 'warn');
      return;
    }
    if (file.size > 3_500_000) {
      pushToast(t('حجم ملف الخط يجب ألا يتجاوز 3.5 ميجابايت', 'Font file must be under 3.5 MB'), 'bad');
      return;
    }
    const ext = file.name.split('.').pop()?.toLowerCase() ?? '';
    let format: ReceiptCustomFont['format'];
    if (ext === 'ttf') format = 'truetype';
    else if (ext === 'otf') format = 'opentype';
    else if (ext === 'woff') format = 'woff';
    else if (ext === 'woff2') format = 'woff2';
    else {
      pushToast(
        t('صيغة الخط غير مدعومة. استخدم TTF أو OTF أو WOFF أو WOFF2', 'Unsupported font format (use TTF/OTF/WOFF/WOFF2)'),
        'bad',
      );
      return;
    }

    const baseName = newFontName.trim() || file.name.replace(/\.[^.]+$/, '').slice(0, 40);
    const safeId = `f_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = typeof reader.result === 'string' ? reader.result : '';
      if (!dataUrl.startsWith('data:') || !dataUrl.includes(';base64,')) {
        pushToast(t('تعذر قراءة ملف الخط', 'Failed reading font file'), 'bad');
        return;
      }
      onUpdate((prev) => ({
        ...prev,
        custom_fonts: [
          ...(prev.custom_fonts ?? []),
          { id: safeId, name: baseName, format, data_url: dataUrl },
        ],
      }));
      setNewFontName('');
      pushToast(t(`تم إضافة الخط "${baseName}" بنجاح`, `Added custom font "${baseName}"`), 'good');
    };
    reader.readAsDataURL(file);
  }

  function removeCustomFont(id: string) {
    onUpdate((prev) => {
      const nextFonts = (prev.custom_fonts ?? []).filter((f) => f.id !== id);
      const removedKey = `custom:${id}`;
      const cleanStyle = (st: ReceiptTextStyle): ReceiptTextStyle =>
        st.font_family === removedKey ? { ...st, font_family: 'inherit' } : st;
      const ty = prev.typography ?? DEFAULT_TYPOGRAPHY_CONFIG;
      return {
        ...prev,
        custom_fonts: nextFonts,
        typography: {
          global_font: ty.global_font === removedKey ? 'calibri' : ty.global_font,
          header_title: cleanStyle(ty.header_title),
          invoice_title: cleanStyle(ty.invoice_title),
          header_sub: cleanStyle(ty.header_sub),
          details: cleanStyle(ty.details),
          table_header: cleanStyle(ty.table_header),
          table_body: cleanStyle(ty.table_body),
          totals: cleanStyle(ty.totals),
          footer: cleanStyle(ty.footer),
        },
      };
    });
  }

  function updateSection(key: TypographySectionKey, patch: Partial<ReceiptTextStyle>) {
    onUpdate((prev) => {
      const ty = prev.typography ?? DEFAULT_TYPOGRAPHY_CONFIG;
      return {
        ...prev,
        typography: {
          ...ty,
          [key]: { ...ty[key], ...patch },
        },
      };
    });
  }

  function applyGlobalToAll() {
    onUpdate((prev) => {
      const ty = prev.typography ?? DEFAULT_TYPOGRAPHY_CONFIG;
      const reset = (s: ReceiptTextStyle): ReceiptTextStyle => ({ ...s, font_family: 'inherit' });
      return {
        ...prev,
        typography: {
          ...ty,
          header_title: reset(ty.header_title),
          invoice_title: reset(ty.invoice_title),
          header_sub: reset(ty.header_sub),
          details: reset(ty.details),
          table_header: reset(ty.table_header),
          table_body: reset(ty.table_body),
          totals: reset(ty.totals),
          footer: reset(ty.footer),
        },
      };
    });
  }

  const sections: Array<{ key: TypographySectionKey; label: string }> = [
    { key: 'header_title', label: t('اسم المقهى (العنوان الرئيسي)', 'Cafe Name (Main Header)') },
    { key: 'invoice_title', label: t('عنوان ورقم الفاتورة / الطلب', 'Invoice / Order Title') },
    { key: 'header_sub', label: t('بيانات الفرع في الرأس', 'Branch Info in Header') },
    { key: 'details', label: t('بيانات الطلب والعميل', 'Order & Customer Details') },
    { key: 'table_header', label: t('عناوين جدول الأصناف', 'Items Table Header') },
    { key: 'table_body', label: t('صفوف الأصناف والكميات', 'Items Table Rows') },
    { key: 'totals', label: t('جدول الإجماليات والدفع', 'Totals & Payment Table') },
    { key: 'footer', label: t('رسالة التذييل والباركود', 'Footer Message & QR Label') },
  ];

  const weightOptions = [
    { value: '0', label: t('افتراضي', 'Default') },
    { value: '400', label: t('عادي (400)', 'Normal (400)') },
    { value: '600', label: t('متوسط (600)', 'Semi-Bold (600)') },
    { value: '700', label: t('عريض (700)', 'Bold (700)') },
    { value: '800', label: t('سميك (800)', 'Extra Bold (800)') },
  ];

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <Surface
        title={t('الخط العام للفاتورة والخطوط الخارجية', 'Global Font & External Custom Fonts')}
        subtitle={t(
          'اختر من مكتبة الخطوط العربية المدمجة أو ارفع خطاً خارجياً (.ttf / .otf / .woff / .woff2) يعمل بدون إنترنت',
          'Pick from built-in Arabic fonts or upload an offline custom font (.ttf/.otf/.woff/.woff2)',
        )}
        action={
          <Button size="compact" variant="secondary" onClick={applyGlobalToAll}>
            {t('تطبيق الخط العام على الكل', 'Apply Global to All')}
          </Button>
        }
      >
        <div className="prn-form-grid">
          <Select
            label={t('الخط الافتراضي العام للفاتورة', 'Global Default Font')}
            value={typography.global_font}
            options={fontChoices}
            onChange={(e) =>
              onUpdate((prev) => ({
                ...prev,
                typography: {
                  ...(prev.typography ?? DEFAULT_TYPOGRAPHY_CONFIG),
                  global_font: e.target.value,
                },
              }))
            }
          />

          <div
            style={{
              display: 'grid',
              gap: 10,
              padding: 12,
              borderRadius: 8,
              border: '1px solid var(--ids-border)',
            }}
          >
            <strong style={{ fontSize: 13 }}>
              {t('إضافة خط خارجي مخصص (حتى 6 خطوط)', 'Upload Custom Font (up to 6)')}
            </strong>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'flex-end' }}>
              <div style={{ flex: 1, minWidth: 160 }}>
                <Input
                  label={t('اسم الخط (اختياري)', 'Display Name (Optional)')}
                  placeholder={t('مثال: خط الكافيه', 'e.g. Brand Arabic')}
                  value={newFontName}
                  onChange={(e) => setNewFontName(e.target.value)}
                />
              </div>
              <label className="ids-btn ids-btn-primary ids-btn-compact" style={{ cursor: 'pointer', marginBottom: 2 }}>
                {t('رفع ملف خط', 'Upload Font File')}
                <input
                  type="file"
                  accept=".ttf,.otf,.woff,.woff2"
                  style={{ display: 'none' }}
                  onChange={(e) => {
                    handleFontFileChange(e.target.files?.[0]);
                    e.target.value = '';
                  }}
                />
              </label>
            </div>
            {customFonts.length > 0 && (
              <div style={{ display: 'grid', gap: 6 }}>
                {customFonts.map((f) => (
                  <div
                    key={f.id}
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      padding: '6px 10px',
                      borderRadius: 6,
                      border: '1px solid var(--ids-border)',
                      fontSize: 12.5,
                    }}
                  >
                    <span>
                      <strong>{f.name}</strong>{' '}
                      <span className="ids-muted">({f.format.toUpperCase()})</span>
                    </span>
                    <Button size="compact" variant="danger" onClick={() => removeCustomFont(f.id)}>
                      {t('حذف', 'Remove')}
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </Surface>

      <Surface
        title={t('تخصيص خط وحجم ووزن كل قسم في الفاتورة', 'Per-Section Font, Size & Weight')}
        subtitle={t(
          'يمكنك اختيار خط مختلف لكل نص داخل الفاتورة بشكل مستقل',
          'Assign a different font, scale %, and weight to every section independently',
        )}
      >
        <div style={{ display: 'grid', gap: 10 }}>
          {sections.map(({ key, label }) => {
            const st = typography[key] ?? DEFAULT_TEXT_STYLE;
            return (
              <div
                key={key}
                style={{
                  display: 'grid',
                  gap: 8,
                  padding: 10,
                  borderRadius: 8,
                  border: '1px solid var(--ids-border)',
                }}
              >
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 12.5 }}>
                  <strong>{label}</strong>
                  <span className="ids-muted" dir="ltr">
                    {st.size_pct}%
                  </span>
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: 'minmax(160px, 1.5fr) minmax(110px, 1fr) minmax(110px, 1fr)', gap: 8, alignItems: 'end' }}>
                  <Select
                    label={t('الخط', 'Font')}
                    value={st.font_family}
                    options={sectionFontChoices}
                    onChange={(e) => updateSection(key, { font_family: e.target.value })}
                  />
                  <Select
                    label={t('الوزن', 'Weight')}
                    value={String(st.font_weight)}
                    options={weightOptions}
                    onChange={(e) => updateSection(key, { font_weight: Number(e.target.value) || 0 })}
                  />
                  <div className="prn-slider-field">
                    <div className="prn-slider-head">
                      <span>{t('الحجم %', 'Scale %')}</span>
                    </div>
                    <input
                      type="range"
                      min={65}
                      max={180}
                      step={5}
                      value={st.size_pct}
                      onChange={(e) => updateSection(key, { size_pct: Number(e.target.value) || 100 })}
                    />
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      </Surface>
    </div>
  );
}

export function ReceiptTablesControls({
  tmpl,
  onUpdate,
}: {
  tmpl: PrintTemplateSettings;
  onUpdate: (updater: (prev: PrintTemplateSettings) => PrintTemplateSettings) => void;
}) {
  const { t } = useI18n();
  const tables = tmpl.tables ?? DEFAULT_TABLES_CONFIG;

  function applyDensityPreset(preset: 'ultra_compact' | 'compact' | 'balanced' | 'spacious') {
    const map = {
      ultra_compact: { gap: 7, row: 2, col: 6, py: 3, px: 4, my: 5 },
      compact: { gap: 12, row: 4, col: 10, py: 5, px: 6, my: 10 },
      balanced: { gap: 16, row: 6, col: 12, py: 8, px: 9, my: 14 },
      spacious: { gap: 22, row: 9, col: 16, py: 12, px: 12, my: 18 },
    }[preset];

    onUpdate((prev) => {
      const cur = prev.tables ?? DEFAULT_TABLES_CONFIG;
      return {
        ...prev,
        tables: {
          ...cur,
          density_preset: preset,
          global_section_gap_tenths_mm: map.gap,
          details_row_gap_tenths_mm: map.row,
          details_col_gap_tenths_mm: map.col,
          items_table: { ...cur.items_table, cell_pad_y_tenths_mm: map.py, cell_pad_x_tenths_mm: map.px, margin_y_tenths_mm: map.my },
          totals_table: { ...cur.totals_table, cell_pad_y_tenths_mm: map.py, cell_pad_x_tenths_mm: map.px, margin_y_tenths_mm: Math.max(4, map.my - 2) },
          kitchen_table: { ...cur.kitchen_table, cell_pad_y_tenths_mm: map.py, cell_pad_x_tenths_mm: map.px, margin_y_tenths_mm: map.my },
        },
      };
    });
  }

  function patchTableSection(
    key: 'items_table' | 'totals_table' | 'kitchen_table',
    patch: Partial<TableSectionStyle>,
  ) {
    onUpdate((prev) => {
      const cur = prev.tables ?? DEFAULT_TABLES_CONFIG;
      return {
        ...prev,
        tables: {
          ...cur,
          density_preset: 'custom',
          [key]: { ...cur[key], ...patch },
        },
      };
    });
  }

  const borderOptions: Array<{ value: ReceiptTableBorderStyle; label: string }> = [
    { value: 'full', label: t('حدود كاملة (شبكة)', 'Full Grid') },
    { value: 'horizontal', label: t('خطوط أفقية فقط', 'Horizontal Only') },
    { value: 'dashed', label: t('خطوط متقطعة', 'Dashed') },
    { value: 'none', label: t('بدون حدود', 'No Borders') },
  ];

  const renderSectionCard = (
    key: 'items_table' | 'totals_table' | 'kitchen_table',
    title: string,
    extra?: React.ReactNode,
  ) => {
    const s = tables[key];
    return (
      <Surface title={title}>
        <div style={{ display: 'grid', gap: 12 }}>
          <div className="prn-form-2">
            <Select
              label={t('شكل الحدود', 'Border Style')}
              value={s.border_style}
              options={borderOptions}
              onChange={(e) => patchTableSection(key, { border_style: e.target.value as ReceiptTableBorderStyle })}
            />
            <div className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{t('عرض الجدول', 'Table Width')}</span>
                <strong dir="ltr">{s.width_pct}%</strong>
              </div>
              <input
                type="range"
                min={60}
                max={100}
                step={2}
                value={s.width_pct}
                onChange={(e) => patchTableSection(key, { width_pct: Number(e.target.value) || 100 })}
              />
            </div>
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 10 }}>
            <div className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{t('حشو رأسي', 'Pad Y')}</span>
                <strong dir="ltr">{(s.cell_pad_y_tenths_mm / 10).toFixed(1)}mm</strong>
              </div>
              <input
                type="range"
                min={1}
                max={30}
                step={1}
                value={s.cell_pad_y_tenths_mm}
                onChange={(e) => patchTableSection(key, { cell_pad_y_tenths_mm: Number(e.target.value) || 5 })}
              />
            </div>
            <div className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{t('حشو أفقي', 'Pad X')}</span>
                <strong dir="ltr">{(s.cell_pad_x_tenths_mm / 10).toFixed(1)}mm</strong>
              </div>
              <input
                type="range"
                min={1}
                max={30}
                step={1}
                value={s.cell_pad_x_tenths_mm}
                onChange={(e) => patchTableSection(key, { cell_pad_x_tenths_mm: Number(e.target.value) || 6 })}
              />
            </div>
            <div className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{t('هامش علوي/سفلي', 'Margin Y')}</span>
                <strong dir="ltr">{(s.margin_y_tenths_mm / 10).toFixed(1)}mm</strong>
              </div>
              <input
                type="range"
                min={0}
                max={40}
                step={1}
                value={s.margin_y_tenths_mm}
                onChange={(e) => patchTableSection(key, { margin_y_tenths_mm: Number(e.target.value) || 0 })}
              />
            </div>
          </div>
          {extra}
        </div>
      </Surface>
    );
  };

  const cw = tables.column_widths;
  const cwSum = cw.index_pct + cw.product_pct + cw.quantity_pct + cw.unit_price_pct + cw.line_total_pct;

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <Surface
        title={t('التحكم العام في كثافة الجداول والمسافات', 'Global Table Density & Spacing')}
        subtitle={t(
          'تحكم سريع في الفراغات بين الأقسام وحشو الخلايا على مستوى الفاتورة بالكامل',
          'Quickly tighten or relax section gaps and cell padding across the entire receipt',
        )}
      >
        <div style={{ display: 'grid', gap: 12 }}>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {(
              [
                ['ultra_compact', t('مضغوط جداً (موفّر للورق)', 'Ultra Compact')],
                ['compact', t('مضغوط (افتراضي)', 'Compact')],
                ['balanced', t('متوازن', 'Balanced')],
                ['spacious', t('واسع', 'Spacious')],
              ] as const
            ).map(([preset, label]) => (
              <Button
                key={preset}
                size="compact"
                variant={tables.density_preset === preset ? 'primary' : 'secondary'}
                onClick={() => applyDensityPreset(preset)}
              >
                {label}
              </Button>
            ))}
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 10 }}>
            <div className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{t('المسافة بين الأقسام', 'Section Gap')}</span>
                <strong dir="ltr">{(tables.global_section_gap_tenths_mm / 10).toFixed(1)}mm</strong>
              </div>
              <input
                type="range"
                min={2}
                max={40}
                value={tables.global_section_gap_tenths_mm}
                onChange={(e) =>
                  onUpdate((prev) => ({
                    ...prev,
                    tables: {
                      ...(prev.tables ?? DEFAULT_TABLES_CONFIG),
                      density_preset: 'custom',
                      global_section_gap_tenths_mm: Number(e.target.value) || 12,
                    },
                  }))
                }
              />
            </div>

            <Select
              label={t('إطار قسم تفاصيل الطلب', 'Details Section Border')}
              value={tables.details_border_style}
              options={[
                { value: 'none', label: t('بدون إطار', 'None') },
                { value: 'bottom', label: t('خط سفلي فاصل', 'Bottom Line') },
                { value: 'box', label: t('إطار كامل متصل', 'Solid Box') },
                { value: 'dashed_box', label: t('إطار متقطع', 'Dashed Box') },
              ]}
              onChange={(e) =>
                onUpdate((prev) => ({
                  ...prev,
                  tables: {
                    ...(prev.tables ?? DEFAULT_TABLES_CONFIG),
                    details_border_style: e.target.value as ReceiptTablesConfig['details_border_style'],
                  },
                }))
              }
            />

            <div className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{t('تباعد أسطر التفاصيل', 'Details Row Gap')}</span>
                <strong dir="ltr">{(tables.details_row_gap_tenths_mm / 10).toFixed(1)}mm</strong>
              </div>
              <input
                type="range"
                min={1}
                max={25}
                value={tables.details_row_gap_tenths_mm}
                onChange={(e) =>
                  onUpdate((prev) => ({
                    ...prev,
                    tables: {
                      ...(prev.tables ?? DEFAULT_TABLES_CONFIG),
                      density_preset: 'custom',
                      details_row_gap_tenths_mm: Number(e.target.value) || 4,
                    },
                  }))
                }
              />
            </div>

            <div className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{t('المسافة بين عمودي التفاصيل', 'Details Column Gap')}</span>
                <strong dir="ltr">{(tables.details_col_gap_tenths_mm / 10).toFixed(1)}mm</strong>
              </div>
              <input
                type="range"
                min={2}
                max={30}
                value={tables.details_col_gap_tenths_mm}
                onChange={(e) =>
                  onUpdate((prev) => ({
                    ...prev,
                    tables: {
                      ...(prev.tables ?? DEFAULT_TABLES_CONFIG),
                      density_preset: 'custom',
                      details_col_gap_tenths_mm: Number(e.target.value) || 10,
                    },
                  }))
                }
              />
            </div>
          </div>
        </div>
      </Surface>

      <Surface
        title={t('نسب عرض أعمدة جدول الأصناف', 'Items Table Column Widths')}
        subtitle={t(
          `تتم موازنة النسب تلقائياً عند إخفاء أي عمود (المجموع الحالي: ${cwSum}%)`,
          `Proportions auto-normalize when columns are hidden (Current sum: ${cwSum}%)`,
        )}
        action={
          <Button
            size="compact"
            variant="secondary"
            onClick={() =>
              onUpdate((prev) => ({
                ...prev,
                tables: {
                  ...(prev.tables ?? DEFAULT_TABLES_CONFIG),
                  column_widths: { ...DEFAULT_TABLES_CONFIG.column_widths },
                },
              }))
            }
          >
            {t('توزيع افتراضي متوازن', 'Reset Widths')}
          </Button>
        }
      >
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 10 }}>
          {(
            [
              ['index_pct', t('المسلسل (#)', 'Index (#)'), 4, 25],
              ['product_pct', t('اسم المنتج', 'Product Name'), 20, 75],
              ['quantity_pct', t('الكمية', 'Quantity'), 6, 30],
              ['unit_price_pct', t('السعر', 'Unit Price'), 8, 35],
              ['line_total_pct', t('الإجمالي', 'Line Total'), 10, 35],
            ] as const
          ).map(([colKey, label, min, max]) => (
            <div key={colKey} className="prn-slider-field">
              <div className="prn-slider-head">
                <span>{label}</span>
                <strong dir="ltr">{cw[colKey]}%</strong>
              </div>
              <input
                type="range"
                min={min}
                max={max}
                value={cw[colKey]}
                onChange={(e) =>
                  onUpdate((prev) => ({
                    ...prev,
                    tables: {
                      ...(prev.tables ?? DEFAULT_TABLES_CONFIG),
                      column_widths: {
                        ...(prev.tables?.column_widths ?? DEFAULT_TABLES_CONFIG.column_widths),
                        [colKey]: Number(e.target.value) || min,
                      },
                    },
                  }))
                }
              />
            </div>
          ))}
        </div>
      </Surface>

      {renderSectionCard('items_table', t('تخصيص جدول الأصناف (المنتجات)', 'Items Table Style'))}
      {renderSectionCard(
        'totals_table',
        t('تخصيص جدول الإجماليات والدفع', 'Totals Table Style'),
        <div className="prn-slider-field">
          <div className="prn-slider-head">
            <span>{t('عرض عمود التسمية مقابل القيمة', 'Label vs Value Column Split')}</span>
            <strong dir="ltr">
              {tables.totals_label_pct}% / {100 - tables.totals_label_pct}%
            </strong>
          </div>
          <input
            type="range"
            min={40}
            max={80}
            value={tables.totals_label_pct}
            onChange={(e) =>
              onUpdate((prev) => ({
                ...prev,
                tables: {
                  ...(prev.tables ?? DEFAULT_TABLES_CONFIG),
                  totals_label_pct: Number(e.target.value) || 64,
                },
              }))
            }
          />
        </div>,
      )}
      {renderSectionCard('kitchen_table', t('تخصيص جدول بون المطبخ / الباريستا', 'Kitchen Slip Table Style'))}
    </div>
  );
}
