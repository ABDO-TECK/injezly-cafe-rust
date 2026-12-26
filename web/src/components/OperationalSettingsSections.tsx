import { Input, Select, Switch } from './iids';
import { BaristaSoundSettingsSection } from './BaristaSoundSettingsSection';
import { PaymentMethodsManager } from './PaymentMethodsManager';
import type { PaymentMethodOption } from '../lib/api';
import { useI18n } from '../lib/i18n';

export interface OperationalSettingsValues {
  inventory_enabled: boolean;
  allow_negative_stock: boolean;
  require_open_shift_for_sales: boolean;
  reset_order_counter_on_shift: boolean;
  show_unavailable_products_in_pos: boolean;
  auto_print_customer_receipt: boolean;
  auto_print_kitchen_ticket: boolean;
  barista_workflow_mode: 'ticket_only' | 'screen_only' | 'screen_and_ticket';
  barista_enable_keyboard_bump: boolean;
  barista_enable_double_tap_bump: boolean;
  barista_auto_clear_minutes: number;
  barista_grid_columns: number;
  barista_card_density: 'compact' | 'balanced' | 'comfortable';
  barista_max_rows: number;
  barista_sound_preset: string;
  barista_custom_sound: string;
  barista_custom_sound_name: string;
  show_kitchen_buttons?: boolean;
  allow_waiter_table_requests: boolean;
  allow_waiter_reservations: boolean;
  waiter_notifications_enabled?: boolean;
  waiter_sound_enabled?: boolean;
  waiter_sound_preset?: string;
  waiter_custom_sound?: string;
  waiter_custom_sound_name?: string;
  payment_methods?: PaymentMethodOption[];
}

export interface OperationalSettingsSectionsProps {
  values: OperationalSettingsValues;
  onChange: (patch: Partial<OperationalSettingsValues>) => void;
}

const SECTION_BOX_STYLE = {
  display: 'grid',
  gap: 10,
  padding: 12,
  borderRadius: 10,
  border: '1px solid var(--ids-border)',
  background: 'var(--ids-raised)',
} as const;

export function OperationalSettingsSections({
  values,
  onChange,
}: OperationalSettingsSectionsProps) {
  const { t } = useI18n();

  return (
    <div style={{ display: 'grid', gap: 12 }}>
      {/* Cashier, POS & Inventory */}
      <div style={SECTION_BOX_STYLE}>
        <strong style={{ fontSize: 13 }}>
          {t('إعدادات الكاشير ونقطة البيع والمخزون', 'Cashier, Point of Sale & Inventory')}
        </strong>
        <Switch
          checked={values.inventory_enabled}
          label={t(
            'تفعيل نظام المخزون والخصم التلقائي عند البيع',
            'Enable Inventory Tracking & Automatic Deduction',
          )}
          onChange={(v) => onChange({ inventory_enabled: v })}
        />
        <Switch
          checked={values.allow_negative_stock}
          label={t(
            'السماح بالبيع بالسالب حتى عند نفاد الرصيد',
            'Allow Negative Stock Sales',
          )}
          onChange={(v) => onChange({ allow_negative_stock: v })}
        />
        <Switch
          checked={values.require_open_shift_for_sales}
          label={t(
            'منع الكاشير من البيع والتحصيل بدون وردية مفتوحة',
            'Require Open Shift for Cashier Sales',
          )}
          onChange={(v) => onChange({ require_open_shift_for_sales: v })}
        />
        <Switch
          checked={values.reset_order_counter_on_shift}
          label={t(
            'بدء ترقيم الطلبات من #1 عند فتح كل وردية جديدة بعد الإغلاق',
            'Reset Order Counter (#1) on Each New Shift',
          )}
          onChange={(v) => onChange({ reset_order_counter_on_shift: v })}
        />
        <Switch
          checked={values.show_unavailable_products_in_pos}
          label={t(
            'إظهار الأصناف المعطّلة مشطوباً عليها في الكاشير والنادل (بدلاً من إخفائها)',
            'Show Disabled Products Crossed Out in Cashier & Waiter (instead of hiding)',
          )}
          onChange={(v) => onChange({ show_unavailable_products_in_pos: v })}
        />
        <Switch
          checked={values.auto_print_customer_receipt}
          label={t(
            'طباعة فاتورة العميل تلقائياً عند إتمام الدفع',
            'Auto-print Customer Receipt on Payment',
          )}
          onChange={(v) => onChange({ auto_print_customer_receipt: v })}
        />
        <Switch
          checked={values.auto_print_kitchen_ticket}
          disabled={values.barista_workflow_mode === 'ticket_only' || values.barista_workflow_mode === 'screen_only'}
          label={t(
            'طباعة تذكرة المطبخ والباريستا تلقائياً عند إرسال الطلب',
            'Auto-print Kitchen Ticket on Order Submit',
          )}
          onChange={(v) => onChange({ auto_print_kitchen_ticket: v })}
        />
      </div>

      {/* Customizable Payment Methods */}
      <PaymentMethodsManager
        value={values.payment_methods}
        onChange={(payment_methods) => onChange({ payment_methods })}
      />

      {/* Barista Display Controls */}
      <div style={SECTION_BOX_STYLE}>
        <strong style={{ fontSize: 13 }}>
          {t('إعدادات شاشة الباريستا (تنظيم وتقسيم العرض)', 'Barista Screen Layout & Controls')}
        </strong>

        <div className="own-form-2">
          <Select
            label={t('طريقة تشغيل الباريستا', 'Barista Workflow Mode')}
            value={values.barista_workflow_mode}
            onChange={(e) => {
              const mode = e.target.value as OperationalSettingsValues['barista_workflow_mode'];
              onChange({
                barista_workflow_mode: mode,
                auto_print_kitchen_ticket: mode !== 'screen_only',
              });
            }}
            options={[
              { value: 'ticket_only', label: t('ورقة مطبخ فقط (بدون شاشة)', 'Ticket Printer Only (No Screen)') },
              { value: 'screen_only', label: t('شاشة الباريستا فقط (بدون طباعة تلقائية)', 'Barista Screen Only') },
              { value: 'screen_and_ticket', label: t('شاشة الباريستا وورقة المطبخ معاً', 'Screen & Ticket Together') },
            ]}
          />
          {values.barista_workflow_mode !== 'ticket_only' ? (
            <Select
              label={t('عدد الأعمدة في الصف (حسب الشاشة)', 'Tickets Per Row (Columns)')}
              value={String(values.barista_grid_columns)}
              onChange={(e) => onChange({ barista_grid_columns: Number(e.target.value) })}
              options={[
                { value: '0', label: t('تلقائي حسب دقة الشاشة', 'Auto by Screen Resolution') },
                { value: '2', label: t('عمودان (طلبان في الصف)', '2 Columns') },
                { value: '3', label: t('3 أعمدة', '3 Columns') },
                { value: '4', label: t('4 أعمدة', '4 Columns') },
                { value: '5', label: t('5 أعمدة', '5 Columns') },
                { value: '6', label: t('6 أعمدة (شاشات عريضة)', '6 Columns (Wide)') },
              ]}
            />
          ) : (
            <div className="ids-muted" style={{ fontSize: 12.5, alignSelf: 'center', lineHeight: 1.5 }}>
              {t(
                'تم إيقاف شاشة الباريستا في هذا الوضع. تُطبع تذاكر المطبخ تلقائياً، وتُغلق طلبات التيك أواي المدفوعة مباشرةً لدى الكاشير.',
                'Barista screen is disabled in this mode. Kitchen slips auto-print and paid takeaway orders close immediately at POS.',
              )}
            </div>
          )}
        </div>

        {values.barista_workflow_mode !== 'ticket_only' && (
          <>
            <div className="own-form-2">
              <Select
                label={t('كثافة وحجم البطاقات', 'Ticket Card Density')}
                value={values.barista_card_density}
                onChange={(e) =>
                  onChange({
                    barista_card_density: e.target.value as OperationalSettingsValues['barista_card_density'],
                  })
                }
                options={[
                  { value: 'compact', label: t('مكثف (أكبر عدد طلبات)', 'Compact (Maximum Orders)') },
                  { value: 'balanced', label: t('متوازن', 'Balanced') },
                  { value: 'comfortable', label: t('مريح (خط أكبر)', 'Comfortable (Larger Font)') },
                ]}
              />
              <Select
                label={t('عدد الصفوف الظاهرة بدون تمرير', 'Visible Rows Without Scroll')}
                value={String(values.barista_max_rows)}
                onChange={(e) => onChange({ barista_max_rows: Number(e.target.value) })}
                options={[
                  { value: '0', label: t('تلقائي (تمدد طبيعي)', 'Auto (Natural Height)') },
                  { value: '1', label: t('صف واحد يملأ الشاشة', '1 Row Fit Viewport') },
                  { value: '2', label: t('صفان بدون تمرير', '2 Rows Fit Viewport') },
                  { value: '3', label: t('3 صفوف بدون تمرير', '3 Rows Fit Viewport') },
                ]}
              />
            </div>

            <div className="own-form-2">
              <Input
                label={t('مدة الإخفاء التلقائي للطلبات المنتهية (دقيقة، 0 = بدون)', 'Auto-Clear Minutes (0 = off)')}
                type="number"
                min={0}
                max={720}
                value={String(values.barista_auto_clear_minutes)}
                onChange={(e) => {
                  const parsed = Number(e.target.value);
                  onChange({
                    barista_auto_clear_minutes: Number.isFinite(parsed)
                      ? Math.max(0, Math.min(720, Math.trunc(parsed)))
                      : 0,
                  });
                }}
              />
              <div style={{ display: 'grid', gap: 8, alignContent: 'center' }}>
                <Switch
                  checked={values.barista_enable_keyboard_bump}
                  label={t('إنهاء الطلب برقم الطلب من لوحة المفاتيح', 'Allow Keyboard Number Bump')}
                  onChange={(v) => onChange({ barista_enable_keyboard_bump: v })}
                />
                <Switch
                  checked={values.barista_enable_double_tap_bump}
                  label={t('إنهاء الطلب بالنقر المزدوج على البطاقة', 'Allow Double-Tap Bump')}
                  onChange={(v) => onChange({ barista_enable_double_tap_bump: v })}
                />
              </div>
            </div>
          </>
        )}
      </div>

      {values.barista_workflow_mode !== 'ticket_only' && (
        <BaristaSoundSettingsSection
          preset={values.barista_sound_preset}
          customSound={values.barista_custom_sound}
          customSoundName={values.barista_custom_sound_name}
          onChange={(sound) => onChange(sound)}
        />
      )}

      {/* Waiter & Floor Controls */}
      <div style={SECTION_BOX_STYLE}>
        <strong style={{ fontSize: 13 }}>
          {t('إعدادات النادل والصالة والإشعارات', 'Waiter, Floor & Notifications')}
        </strong>
        <Switch
          checked={values.allow_waiter_table_requests}
          label={t(
            'السماح للنادل بإرسال طلبات إضافة طاولات جديدة',
            'Allow Waiter to Submit Table Requests',
          )}
          onChange={(v) => onChange({ allow_waiter_table_requests: v })}
        />
        <Switch
          checked={values.allow_waiter_reservations}
          label={t(
            'السماح للنادل بإنشاء وإدارة حجوزات الطاولات',
            'Allow Waiter to Create & Manage Table Reservations',
          )}
          onChange={(v) => onChange({ allow_waiter_reservations: v })}
        />
        <Switch
          checked={values.waiter_notifications_enabled !== false}
          label={t(
            'إرسال إشعار للنادل عند تسليم/جاهزية الطلب من الباريستا',
            'Notify Waiter When Barista Marks Order Ready',
          )}
          onChange={(v) => onChange({ waiter_notifications_enabled: v })}
        />
        <Switch
          checked={values.waiter_sound_enabled !== false}
          disabled={values.waiter_notifications_enabled === false}
          label={t(
            'تشغيل صوت تنبيه لدى النادل عند جاهزية الطلب',
            'Play Sound Alert for Waiter on Ready Orders',
          )}
          onChange={(v) => onChange({ waiter_sound_enabled: v })}
        />
        {values.waiter_notifications_enabled !== false && values.waiter_sound_enabled !== false && (
          <BaristaSoundSettingsSection
            title={t('صوت إشعارات النادل', 'Waiter Ready Notification Sound')}
            subtitle={t(
              'يُشغَّل هذا الصوت في شاشة النادل بمجرد قيام الباريستا بتسليم/إنهاء تحضير الطلب.',
              'Played on the Waiter device when the Barista finishes or delivers an order.',
            )}
            selectLabel={t('نغمة التنبيه للنادل عند جاهزية الطلب', 'Ready Order Alert Tone')}
            preset={values.waiter_sound_preset || 'chime'}
            customSound={values.waiter_custom_sound || ''}
            customSoundName={values.waiter_custom_sound_name || ''}
            onChange={(sound) =>
              onChange({
                waiter_sound_preset: sound.barista_sound_preset,
                waiter_custom_sound: sound.barista_custom_sound,
                waiter_custom_sound_name: sound.barista_custom_sound_name,
              })
            }
          />
        )}
      </div>
    </div>
  );
}
