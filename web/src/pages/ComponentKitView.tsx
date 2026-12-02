import { useMemo, useState } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
  Input,
  Select,
  Surface,
  Switch,
  useToast,
  type TableColumn,
} from '../components/iids';
import { useI18n } from '../lib/i18n';

interface TokenSample {
  name: string;
  hex: string;
  usage: string;
}

const TOKEN_SAMPLES: TokenSample[] = [
  { name: 'Canvas', hex: '#101113', usage: 'App background' },
  { name: 'Rail', hex: '#151619', usage: 'Navigation rail & topbar' },
  { name: 'Panel', hex: '#181A1E', usage: 'Primary card surface' },
  { name: 'Raised', hex: '#1E2025', usage: 'Controls & table headers' },
  { name: 'Accent', hex: '#FF783E', usage: 'Primary CTA & active state' },
  { name: 'Success', hex: '#68C99B', usage: 'Completed & healthy status' },
];

export function ComponentKitView() {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [sampleInput, setSampleInput] = useState('ESP-001');
  const [sampleSelect, setSampleSelect] = useState('dine_in');
  const [switchEnabled, setSwitchEnabled] = useState(true);
  const [tableLoading, setTableLoading] = useState(false);
  const [searchTerm, setSearchTerm] = useState('');
  const [dialogOpen, setDialogOpen] = useState(false);

  const filteredTokens = useMemo(() => {
    const q = searchTerm.trim().toLowerCase();
    if (!q) return TOKEN_SAMPLES;
    return TOKEN_SAMPLES.filter(
      (item) => item.name.toLowerCase().includes(q) || item.hex.toLowerCase().includes(q),
    );
  }, [searchTerm]);

  const columns: TableColumn<TokenSample>[] = [
    { key: 'name', header: t('المتغير', 'Token'), render: (row) => <strong>{row.name}</strong> },
    {
      key: 'hex',
      header: t('اللون', 'Hex'),
      numeric: true,
      render: (row) => (
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
          <span
            style={{
              width: 14,
              height: 14,
              borderRadius: 3,
              background: row.hex,
              border: '1px solid var(--ids-border-strong)',
              display: 'inline-block',
            }}
          />
          <span className="ids-mono">{row.hex}</span>
        </span>
      ),
    },
    { key: 'usage', header: t('الاستخدام', 'Usage'), render: (row) => row.usage },
  ];

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <div className="ids-grid-2">
        <Surface
          title={t('الأزرار والحالات (Buttons)', 'Buttons & Densities')}
          subtitle={t('نظام Injezly Industrial Pro v1.0', 'Injezly Industrial Pro v1.0')}
        >
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 14 }}>
            <Button
              variant="primary"
              icon="check"
              onClick={() => pushToast(t('تم تنفيذ الإجراء الرئيسي', 'Primary action triggered'), 'good')}
            >
              {t('إجراء رئيسي', 'Primary CTA')}
            </Button>
            <Button variant="secondary" icon="settings" onClick={() => setDialogOpen(true)}>
              {t('فتح نافذة تأكيد', 'Open Dialog')}
            </Button>
            <Button variant="ghost">{t('إجراء ثانوي', 'Ghost')}</Button>
            <Button variant="danger" icon="trash">
              {t('حذف', 'Destructive')}
            </Button>
          </div>

          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
            <Button variant="primary" size="compact">
              {t('كثافة مضغوطة', 'Compact 34px')}
            </Button>
            <Button variant="secondary" size="touch">
              {t('وضع اللمس 50px', 'Touch Target 50px')}
            </Button>
            <Button variant="primary" loading>
              {t('جاري الحفظ', 'Submitting')}
            </Button>
          </div>
        </Surface>

        <Surface
          title={t('الشارات والتنبيهات والمفاتيح', 'Badges, Alerts & Switches')}
          subtitle={t('دلالات لونية مقترنة بنص واضح', 'Semantic states paired with explicit text')}
        >
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 14 }}>
            <Badge tone="neutral">{t('افتراضي', 'Neutral')}</Badge>
            <Badge tone="accent">{t('نشط', 'Accent')}</Badge>
            <Badge tone="good">{t('مكتمل', 'Success')}</Badge>
            <Badge tone="warn">{t('تنبيه', 'Warning')}</Badge>
            <Badge tone="bad">{t('خطأ', 'Danger')}</Badge>
            <Badge tone="info">{t('معلومة', 'Info')}</Badge>
          </div>

          <div style={{ display: 'grid', gap: 10 }}>
            <Switch
              checked={switchEnabled}
              onChange={setSwitchEnabled}
              label={
                switchEnabled
                  ? t('التحديث اللحظي مفعل', 'Realtime sync enabled')
                  : t('التحديث اللحظي متوقف', 'Realtime sync paused')
              }
            />
            <Alert tone="info">
              {t(
                'جميع المكونات مبنية بخصائص CSS منطقية للتبديل الفوري بين العربية والإنجليزية.',
                'All primitives use logical CSS properties for instant RTL/LTR mirroring.',
              )}
            </Alert>
          </div>
        </Surface>
      </div>

      <Surface title={t('حقول الإدخال والاختيار', 'Inputs & Selects')}>
        <div className="ids-grid-2">
          <Input
            label={t('كود الصنف (حقل قياسي)', 'Item Code (Standard Input)')}
            value={sampleInput}
            onChange={(e) => setSampleInput(e.target.value)}
            mono
            leadingIcon="search"
            hint={t('أدخل الكود بأحرف إنجليزية وأرقام', 'Alphanumeric item code')}
          />
          <Select
            label={t('نوع الطلب', 'Order Type')}
            value={sampleSelect}
            onChange={(e) => setSampleSelect(e.target.value)}
            options={[
              { value: 'dine_in', label: t('صالة', 'Dine-in') },
              { value: 'takeaway', label: t('تيك أواي', 'Takeaway') },
              { value: 'delivery', label: t('توصيل', 'Delivery') },
            ]}
          />
        </div>
      </Surface>

      <Surface
        title={t('جدول البيانات المرجعي', 'Reference DataTable')}
        subtitle={t('يدعم التحميل والبحث وحالة عدم وجود نتائج', 'Supports loading, search, and empty states')}
        noPadding
        action={
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <Input
              label=""
              aria-label={t('بحث في الألوان', 'Filter tokens')}
              placeholder={t('ابحث باللون...', 'Filter hex...')}
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              leadingIcon="search"
            />
            <Button
              variant="secondary"
              size="compact"
              onClick={() => setTableLoading((prev) => !prev)}
            >
              {tableLoading ? t('عرض البيانات', 'Show Rows') : t('وضع التحميل', 'Skeleton')}
            </Button>
          </div>
        }
      >
        <DataTable
          columns={columns}
          rows={filteredTokens}
          rowKey={(row) => row.name}
          loading={tableLoading}
          emptyTitle={t('لا توجد متغيرات مطابقة للبحث', 'No matching tokens found')}
          emptyActionLabel={t('إعادة تعيين البحث', 'Reset Search')}
          onEmptyReset={() => setSearchTerm('')}
        />
      </Surface>

      <Dialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        title={t('تأكيد التصميم الصناعي', 'Industrial Dialog Specimen')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDialogOpen(false)}>
              {t('إغلاق', 'Close')}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                setDialogOpen(false);
                pushToast(t('تمت معاينة الحوار بنجاح', 'Dialog verified'), 'good');
              }}
            >
              {t('تأكيد', 'Confirm')}
            </Button>
          </>
        }
      >
        <p className="ids-muted">
          {t(
            'تستخدم النوافذ الحوارية عنصر dialog القياسي مع دعم الإغلاق عبر ESC والتركيز التلقائي.',
            'Dialogs wrap the native HTML <dialog> element with ESC handling and WCAG focus management.',
          )}
        </p>
      </Dialog>
    </div>
  );
}
