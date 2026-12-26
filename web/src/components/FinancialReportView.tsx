import { useState } from 'react';
import {
  Badge,
  Button,
  DataTable,
  Input,
  StatCard,
  Surface,
  type TableColumn,
} from './iids';
import type {
  BranchFinancialRow,
  DriverReportRow,
  FinancialDailyRow,
  FinancialReport,
  ModifierReportRow,
  OrderTypeReportRow,
  ShiftPeriodRow,
  StaffReportRow,
  TopProductReportRow,
} from '../lib/api';
import { useI18n } from '../lib/i18n';

export interface FinancialReportViewProps {
  report: FinancialReport | null;
  loading: boolean;
  startDate: string;
  endDate: string;
  onChangeStartDate: (val: string) => void;
  onChangeEndDate: (val: string) => void;
  onReload: () => void;
  onExportCsv?: () => void;
  onExportExcel?: () => void;
  onExportPdf?: () => void;
  showBranchComparison?: boolean;
}

type ReportSubTab = 'daily' | 'profitability' | 'operations' | 'inventory';

function moneyFmt(val: string | number | null | undefined, symbol: string): string {
  const num = Number(val ?? 0);
  const formatted = Number.isFinite(num)
    ? num.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
    : String(val ?? '0.00');
  return `${formatted} ${symbol}`;
}

function isoDate(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

function isoDaysAgo(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() - days);
  return isoDate(d);
}

function monthStartIso(): string {
  const d = new Date();
  d.setDate(1);
  return isoDate(d);
}

function formatDateTimeShort(iso: string | null | undefined): string {
  if (!iso) return '—';
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return iso;
  return dt.toLocaleString([], {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function FinancialReportView({
  report,
  loading,
  startDate,
  endDate,
  onChangeStartDate,
  onChangeEndDate,
  onReload,
  onExportCsv,
  onExportExcel,
  onExportPdf,
  showBranchComparison = false,
}: FinancialReportViewProps) {
  const { t, roleLabel } = useI18n();
  const [subTab, setSubTab] = useState<ReportSubTab>('daily');
  const sym = report?.currency_symbol ?? 'ج.م';

  function paymentLabel(method: string): string {
    switch (method) {
      case 'cash':
        return t('نقدي', 'Cash');
      case 'credit_card':
        return t('بطاقة ائتمان', 'Card');
      case 'bank_transfer':
        return t('تحويل بنكي', 'Bank Transfer');
      case 'wallet':
        return t('محفظة إلكترونية', 'Wallet');
      case 'other':
        return t('أخرى', 'Other');
      default:
        return method;
    }
  }

  function orderTypeLabel(ot: string): string {
    switch (ot) {
      case 'dine_in':
        return t('صالة', 'Dine-In');
      case 'takeaway':
        return t('تيك أواي', 'Takeaway');
      case 'delivery':
        return t('دليفري', 'Delivery');
      case 'manual':
        return t('فاتورة يدوية', 'Manual');
      default:
        return ot;
    }
  }

  function applyPreset(start: string, end: string) {
    onChangeStartDate(start);
    onChangeEndDate(end);
  }

  const dailyCols: TableColumn<FinancialDailyRow>[] = [
    { key: 'date', header: t('التاريخ', 'Date'), numeric: true, render: (r) => r.date },
    { key: 'inv', header: t('الفواتير', 'Invoices'), numeric: true, render: (r) => r.invoices_count },
    { key: 'gross', header: t('الإجمالي', 'Gross'), numeric: true, render: (r) => moneyFmt(r.gross_sales, sym) },
    { key: 'disc', header: t('الخصم', 'Discount'), numeric: true, render: (r) => moneyFmt(r.discounts, sym) },
    {
      key: 'tax',
      header: t('ضريبة وخدمة', 'Tax & Svc'),
      numeric: true,
      render: (r) => moneyFmt(Number(r.tax_amount) + Number(r.service_charge), sym),
    },
    { key: 'net', header: t('الصافي', 'Net Sales'), numeric: true, render: (r) => <strong>{moneyFmt(r.net_sales, sym)}</strong> },
    { key: 'cogs', header: t('التكلفة', 'COGS'), numeric: true, render: (r) => moneyFmt(r.estimated_cost, sym) },
    { key: 'waste', header: t('الهالك', 'Waste'), numeric: true, render: (r) => moneyFmt(r.waste_cost, sym) },
    {
      key: 'profit',
      header: t('الربح', 'Profit'),
      numeric: true,
      render: (r) => (
        <span style={{ color: Number(r.estimated_profit) >= 0 ? 'var(--ids-good)' : 'var(--ids-bad)', fontWeight: 700 }}>
          {moneyFmt(r.estimated_profit, sym)}
        </span>
      ),
    },
    { key: 'margin', header: t('الهامش', 'Margin'), numeric: true, render: (r) => `${r.profit_margin_pct}%` },
    { key: 'cancel', header: t('ملغي', 'Cancelled'), numeric: true, render: (r) => r.cancelled_orders_count },
  ];

  const orderTypeCols: TableColumn<OrderTypeReportRow>[] = [
    { key: 'ot', header: t('نوع الطلب', 'Order Type'), render: (r) => orderTypeLabel(r.order_type) },
    { key: 'cnt', header: t('الفواتير', 'Count'), numeric: true, render: (r) => r.invoices_count },
    { key: 'net', header: t('صافي المبيعات', 'Net Sales'), numeric: true, render: (r) => moneyFmt(r.net_sales, sym) },
    { key: 'cost', header: t('التكلفة', 'COGS'), numeric: true, render: (r) => moneyFmt(r.estimated_cost, sym) },
    { key: 'prof', header: t('الربح', 'Profit'), numeric: true, render: (r) => moneyFmt(r.estimated_profit, sym) },
    { key: 'share', header: t('النسبة', 'Share'), numeric: true, render: (r) => `${r.share_percent}%` },
  ];

  const topProdCols: TableColumn<TopProductReportRow>[] = [
    { key: 'name', header: t('الصنف', 'Product'), render: (r) => r.product_name },
    { key: 'qty', header: t('الكمية', 'Units'), numeric: true, render: (r) => r.units_sold },
    { key: 'rev', header: t('الإيراد', 'Revenue'), numeric: true, render: (r) => moneyFmt(r.revenue, sym) },
    { key: 'cost', header: t('التكلفة', 'COGS'), numeric: true, render: (r) => moneyFmt(r.estimated_cost, sym) },
    {
      key: 'prof',
      header: t('الربح', 'Profit'),
      numeric: true,
      render: (r) => (
        <span style={{ color: Number(r.estimated_profit) >= 0 ? 'var(--ids-good)' : 'var(--ids-bad)', fontWeight: 700 }}>
          {moneyFmt(r.estimated_profit, sym)}
        </span>
      ),
    },
    { key: 'm', header: t('الهامش', 'Margin'), numeric: true, render: (r) => `${r.profit_margin_pct}%` },
  ];

  const topModCols: TableColumn<ModifierReportRow>[] = [
    { key: 'mod', header: t('الإضافة', 'Add-on'), render: (r) => r.modifier_name },
    { key: 'grp', header: t('المجموعة', 'Group'), render: (r) => r.group_name || '—' },
    { key: 'cnt', header: t('مرات الطلب', 'Qty'), numeric: true, render: (r) => r.times_selected },
    { key: 'rev', header: t('الإيراد', 'Revenue'), numeric: true, render: (r) => moneyFmt(r.revenue, sym) },
    { key: 'cost', header: t('تكلفة الخام', 'Material Cost'), numeric: true, render: (r) => moneyFmt(r.estimated_cost, sym) },
  ];

  const shiftCols: TableColumn<ShiftPeriodRow>[] = [
    { key: 'id', header: '#', numeric: true, render: (r) => `#${r.shift_id}` },
    { key: 'cashier', header: t('الكاشير', 'Cashier'), render: (r) => r.cashier_name },
    ...(showBranchComparison
      ? [{ key: 'branch', header: t('الفرع', 'Branch'), render: (r: ShiftPeriodRow) => r.branch_name }]
      : []),
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (r) => (
        <Badge tone={r.status === 'open' ? 'good' : 'neutral'}>
          {r.status === 'open' ? t('مفتوحة', 'Open') : t('مغلقة', 'Closed')}
        </Badge>
      ),
    },
    { key: 'open_at', header: t('الفتح', 'Opened'), numeric: true, render: (r) => formatDateTimeShort(r.opened_at) },
    { key: 'open', header: t('الافتتاحي', 'Opening'), numeric: true, render: (r) => moneyFmt(r.opening_cash, sym) },
    { key: 'exp', header: t('المتوقع', 'Expected'), numeric: true, render: (r) => moneyFmt(r.expected_cash, sym) },
    {
      key: 'cls',
      header: t('الفعلي', 'Closing'),
      numeric: true,
      render: (r) => (r.closing_cash !== null ? moneyFmt(r.closing_cash, sym) : '—'),
    },
    {
      key: 'var',
      header: t('الفارق', 'Variance'),
      numeric: true,
      render: (r) => {
        const v = Number(r.cash_variance);
        const color = v < 0 ? 'var(--ids-bad)' : v > 0 ? 'var(--ids-warn)' : 'var(--ids-good)';
        return <span style={{ color, fontWeight: 700 }}>{moneyFmt(r.cash_variance, sym)}</span>;
      },
    },
    { key: 'sales', header: t('المبيعات', 'Sales'), numeric: true, render: (r) => moneyFmt(r.net_sales, sym) },
  ];

  const staffCols: TableColumn<StaffReportRow>[] = [
    { key: 'name', header: t('الموظف', 'Staff'), render: (r) => r.user_name },
    { key: 'role', header: t('الدور', 'Role'), render: (r) => roleLabel(r.role as 'owner') },
    { key: 'cnt', header: t('الفواتير', 'Invoices'), numeric: true, render: (r) => r.invoices_count },
    { key: 'sales', header: t('المبيعات', 'Sales'), numeric: true, render: (r) => moneyFmt(r.total_sales, sym) },
    { key: 'avg', header: t('متوسط الفاتورة', 'Avg'), numeric: true, render: (r) => moneyFmt(r.average_invoice, sym) },
    { key: 'disc', header: t('الخصومات', 'Discounts'), numeric: true, render: (r) => moneyFmt(r.total_discounts, sym) },
  ];

  const driverCols: TableColumn<DriverReportRow>[] = [
    { key: 'name', header: t('الطيار', 'Driver'), render: (r) => r.driver_name },
    { key: 'cnt', header: t('الطلبات', 'Orders'), numeric: true, render: (r) => r.orders_count },
    {
      key: 'paid',
      header: t('المحصّل', 'Paid'),
      numeric: true,
      render: (r) => `${moneyFmt(r.paid_total, sym)} (${r.paid_orders_count})`,
    },
    {
      key: 'unpaid',
      header: t('آجل غير محصّل', 'Unpaid COD'),
      numeric: true,
      render: (r) => (
        <span style={{ color: Number(r.unpaid_total) > 0 ? 'var(--ids-warn)' : undefined, fontWeight: Number(r.unpaid_total) > 0 ? 700 : 400 }}>
          {moneyFmt(r.unpaid_total, sym)} ({r.unpaid_orders_count})
        </span>
      ),
    },
    { key: 'tot', header: t('الإجمالي', 'Total'), numeric: true, render: (r) => moneyFmt(r.total_sales, sym) },
  ];

  const branchCols: TableColumn<BranchFinancialRow>[] = [
    { key: 'name', header: t('الفرع', 'Branch'), render: (r) => <strong>{r.branch_name}</strong> },
    { key: 'cnt', header: t('الفواتير', 'Invoices'), numeric: true, render: (r) => r.invoices_count },
    { key: 'gross', header: t('الإجمالي', 'Gross'), numeric: true, render: (r) => moneyFmt(r.gross_sales, sym) },
    { key: 'disc', header: t('الخصم', 'Discount'), numeric: true, render: (r) => moneyFmt(r.discounts, sym) },
    { key: 'net', header: t('الصافي', 'Net Sales'), numeric: true, render: (r) => moneyFmt(r.net_sales, sym) },
    { key: 'cost', header: t('التكلفة', 'COGS'), numeric: true, render: (r) => moneyFmt(r.estimated_cost, sym) },
    { key: 'waste', header: t('الهالك', 'Waste'), numeric: true, render: (r) => moneyFmt(r.waste_cost, sym) },
    {
      key: 'prof',
      header: t('الربح', 'Profit'),
      numeric: true,
      render: (r) => (
        <span style={{ color: Number(r.estimated_profit) >= 0 ? 'var(--ids-good)' : 'var(--ids-bad)', fontWeight: 700 }}>
          {moneyFmt(r.estimated_profit, sym)}
        </span>
      ),
    },
    { key: 'margin', header: t('الهامش', 'Margin'), numeric: true, render: (r) => `${r.profit_margin_pct}%` },
    { key: 'share', header: t('الحصة', 'Share'), numeric: true, render: (r) => `${r.share_percent}%` },
    { key: 'cancel', header: t('ملغي', 'Cancelled'), numeric: true, render: (r) => r.cancelled_orders_count },
  ];

  const today = isoDate(new Date());

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <Surface title={t('تحديد الفترة المالية', 'Financial Report Period')}>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, alignItems: 'flex-end', justifyContent: 'space-between' }}>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, alignItems: 'flex-end' }}>
            <Input
              label={t('من تاريخ', 'Start Date')}
              type="date"
              dir="ltr"
              value={startDate}
              onChange={(e) => onChangeStartDate(e.target.value)}
            />
            <Input
              label={t('إلى تاريخ', 'End Date')}
              type="date"
              dir="ltr"
              value={endDate}
              onChange={(e) => onChangeEndDate(e.target.value)}
            />
            <Button variant="primary" icon="refresh" loading={loading} onClick={onReload}>
              {t('تطبيق الفلتر', 'Apply Filter')}
            </Button>
            {onExportCsv && (
              <Button variant="secondary" icon="download" onClick={onExportCsv}>
                {t('تصدير CSV', 'CSV')}
              </Button>
            )}
            {onExportExcel && (
              <Button variant="secondary" icon="download" onClick={onExportExcel}>
                {t('تصدير Excel', 'Excel')}
              </Button>
            )}
            {onExportPdf && (
              <Button variant="secondary" icon="printer" onClick={onExportPdf}>
                {t('تصدير PDF', 'PDF')}
              </Button>
            )}
          </div>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <Button size="compact" variant={startDate === today && endDate === today ? 'primary' : 'secondary'} onClick={() => applyPreset(today, today)}>
              {t('اليوم', 'Today')}
            </Button>
            <Button size="compact" variant={startDate === isoDaysAgo(6) && endDate === today ? 'primary' : 'secondary'} onClick={() => applyPreset(isoDaysAgo(6), today)}>
              {t('آخر 7 أيام', '7 Days')}
            </Button>
            <Button size="compact" variant={startDate === monthStartIso() && endDate === today ? 'primary' : 'secondary'} onClick={() => applyPreset(monthStartIso(), today)}>
              {t('هذا الشهر', 'This Month')}
            </Button>
            <Button size="compact" variant={startDate === isoDaysAgo(29) && endDate === today ? 'primary' : 'secondary'} onClick={() => applyPreset(isoDaysAgo(29), today)}>
              {t('آخر 30 يوم', '30 Days')}
            </Button>
          </div>
        </div>
      </Surface>

      {report && (
        <>
          <div className="ids-stat-grid">
            <StatCard
              label={t('صافي المبيعات', 'Net Sales')}
              value={moneyFmt(report.net_sales, sym)}
              hint={t(
                `الإجمالي قبل الخصم: ${moneyFmt(report.gross_sales, sym)}`,
                `Gross: ${moneyFmt(report.gross_sales, sym)}`,
              )}
              icon="orders"
              tone="good"
            />
            <StatCard
              label={t('إجمالي التكلفة (COGS)', 'Total COGS')}
              value={moneyFmt(report.estimated_cost, sym)}
              hint={t(
                `أصناف ${moneyFmt(report.items_cogs, sym)} · إضافات ${moneyFmt(report.modifiers_cogs, sym)}`,
                `Items ${moneyFmt(report.items_cogs, sym)} · Add-ons ${moneyFmt(report.modifiers_cogs, sym)}`,
              )}
              icon="layers"
              tone="warn"
            />
            <StatCard
              label={t('إجمالي الربح والهامش', 'Gross Profit & Margin')}
              value={moneyFmt(report.estimated_profit, sym)}
              hint={t(`هامش الربح: ${report.profit_margin_pct}%`, `Margin: ${report.profit_margin_pct}%`)}
              icon="all"
              tone={Number(report.estimated_profit) >= 0 ? 'accent' : 'bad'}
            />
            <StatCard
              label={t('صافي الربح بعد الهالك', 'Net Profit (After Waste)')}
              value={moneyFmt(report.net_profit_after_waste, sym)}
              hint={t(
                `الهالك: ${moneyFmt(report.waste_cost, sym)} · الهامش: ${report.net_margin_after_waste_pct}%`,
                `Waste: ${moneyFmt(report.waste_cost, sym)} · Margin: ${report.net_margin_after_waste_pct}%`,
              )}
              icon="cash"
              tone={Number(report.net_profit_after_waste) >= 0 ? 'good' : 'bad'}
            />
            <StatCard
              label={t('الخصومات والضرائب والخدمة', 'Discounts, Tax & Service')}
              value={moneyFmt(Number(report.total_tax) + Number(report.total_service_charge), sym)}
              hint={t(
                `خصم: ${moneyFmt(report.total_discounts, sym)} · ضريبة: ${moneyFmt(report.total_tax, sym)}`,
                `Disc: ${moneyFmt(report.total_discounts, sym)} · Tax: ${moneyFmt(report.total_tax, sym)}`,
              )}
              icon="settings"
              tone="info"
            />
            <StatCard
              label={t('الفواتير المكتملة', 'Completed Invoices')}
              value={<span className="ids-num">{report.invoices_count}</span>}
              hint={t(
                `متوسط الفاتورة: ${moneyFmt(report.average_invoice, sym)}`,
                `Avg: ${moneyFmt(report.average_invoice, sym)}`,
              )}
              icon="pos"
            />
            <StatCard
              label={t('الملغي والمعلّق', 'Cancelled & Unpaid')}
              value={moneyFmt(report.cancelled_orders_amount, sym)}
              hint={t(
                `ملغي: ${report.cancelled_orders_count} طلب · غير محصّل: ${report.unpaid_orders_count} (${moneyFmt(report.unpaid_orders_amount, sym)})`,
                `Cancelled: ${report.cancelled_orders_count} · Unpaid: ${report.unpaid_orders_count} (${moneyFmt(report.unpaid_orders_amount, sym)})`,
              )}
              icon="alert"
              tone={report.cancelled_orders_count > 0 || report.unpaid_orders_count > 0 ? 'warn' : 'good'}
            />
            <StatCard
              label={t('قيمة المخزون الحالي', 'Current Stock Value')}
              value={moneyFmt(report.inventory_summary.total_stock_value, sym)}
              hint={t(
                `منخفض: ${report.inventory_summary.low_stock_products + report.inventory_summary.low_stock_materials} · نافذ: ${report.inventory_summary.out_of_stock_products + report.inventory_summary.out_of_stock_materials}`,
                `Low: ${report.inventory_summary.low_stock_products + report.inventory_summary.low_stock_materials} · Out: ${report.inventory_summary.out_of_stock_products + report.inventory_summary.out_of_stock_materials}`,
              )}
              icon="store"
              tone="info"
            />
          </div>

          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <Button
              size="compact"
              variant={subTab === 'daily' ? 'primary' : 'secondary'}
              icon="orders"
              onClick={() => setSubTab('daily')}
            >
              {t('اليومي والمبيعات', 'Daily P&L & Sales')}
            </Button>
            <Button
              size="compact"
              variant={subTab === 'profitability' ? 'primary' : 'secondary'}
              icon="coffee"
              onClick={() => setSubTab('profitability')}
            >
              {t('التكاليف والأرباح والأصناف', 'Costs, Profit & Items')}
            </Button>
            <Button
              size="compact"
              variant={subTab === 'operations' ? 'primary' : 'secondary'}
              icon="shift"
              onClick={() => setSubTab('operations')}
            >
              {t('الورديات والموظفون والتوصيل', 'Shifts, Staff & Delivery')}
            </Button>
            <Button
              size="compact"
              variant={subTab === 'inventory' ? 'primary' : 'secondary'}
              icon="layers"
              onClick={() => setSubTab('inventory')}
            >
              {showBranchComparison
                ? t('المخزون والهالك والفروع', 'Inventory, Waste & Branches')
                : t('المخزون والهالك والتوريد', 'Inventory, Waste & Restock')}
            </Button>
          </div>

          {subTab === 'daily' && (
            <>
              <div className="own-grid-2">
                <Surface title={t('توزيع وسائل الدفع', 'Payment Methods')} noPadding>
                  <DataTable
                    columns={[
                      { key: 'm', header: t('الوسيلة', 'Method'), render: (r) => paymentLabel(r.payment_method) },
                      { key: 'c', header: t('الفواتير', 'Count'), numeric: true, render: (r) => r.invoices_count },
                      { key: 'a', header: t('الإجمالي', 'Total'), numeric: true, render: (r) => moneyFmt(r.total_amount, sym) },
                    ]}
                    rows={report.payment_breakdown}
                    rowKey={(r) => r.payment_method}
                    emptyTitle={t('لا توجد مدفوعات بالفترة', 'No payments in period')}
                  />
                </Surface>

                <Surface title={t('المبيعات والأرباح حسب نوع الطلب', 'Sales & Profit by Order Type')} noPadding>
                  <DataTable
                    columns={orderTypeCols}
                    rows={report.order_type_breakdown}
                    rowKey={(r) => r.order_type}
                    emptyTitle={t('لا توجد طلبات بالفترة', 'No orders in period')}
                  />
                </Surface>
              </div>

              <Surface title={t('التقرير المالي اليومي المفصّل (الأرباح والخسائر)', 'Daily P&L Breakdown')} noPadding>
                <DataTable
                  columns={dailyCols}
                  rows={report.daily_series}
                  rowKey={(r) => r.date}
                  emptyTitle={t('لا توجد مبيعات يومية', 'No daily rows')}
                />
              </Surface>
            </>
          )}

          {subTab === 'profitability' && (
            <>
              <div className="ids-stat-grid">
                <StatCard
                  label={t('تكلفة الأصناف والوصفات', 'Items & Recipes COGS')}
                  value={moneyFmt(report.items_cogs, sym)}
                  icon="coffee"
                  tone="warn"
                />
                <StatCard
                  label={t('إيراد الإضافات', 'Add-ons Revenue')}
                  value={moneyFmt(report.modifiers_revenue, sym)}
                  hint={t(
                    `تكلفة خام الإضافات: ${moneyFmt(report.modifiers_cogs, sym)}`,
                    `Material cost: ${moneyFmt(report.modifiers_cogs, sym)}`,
                  )}
                  icon="plus"
                  tone="good"
                />
                <StatCard
                  label={t('التكاليف اليدوية للفواتير', 'Manual Invoice Costs')}
                  value={moneyFmt(report.manual_costs, sym)}
                  icon="orders"
                  tone="info"
                />
                <StatCard
                  label={t('تكلفة الهالك والتالف', 'Waste & Spoilage Cost')}
                  value={moneyFmt(report.waste_cost, sym)}
                  hint={t(
                    `فواتير ملغاة: ${report.cancelled_invoices_count} (${moneyFmt(report.cancelled_invoices_amount, sym)})`,
                    `Cancelled invoices: ${report.cancelled_invoices_count} (${moneyFmt(report.cancelled_invoices_amount, sym)})`,
                  )}
                  icon="alert"
                  tone={Number(report.waste_cost) > 0 ? 'bad' : 'good'}
                />
              </div>

              <Surface title={t('الأصناف الأكثر مبيعاً مع التكلفة وهامش الربح', 'Top Products with COGS & Margin')} noPadding>
                <DataTable
                  columns={topProdCols}
                  rows={report.top_products}
                  rowKey={(r) => r.product_name}
                  emptyTitle={t('لا توجد مبيعات أصناف', 'No product sales')}
                />
              </Surface>

              <Surface title={t('أداء الإضافات (Modifiers)', 'Top Add-ons & Modifiers')} noPadding>
                <DataTable
                  columns={topModCols}
                  rows={report.top_modifiers}
                  rowKey={(r) => `${r.group_name}-${r.modifier_name}`}
                  emptyTitle={t('لا توجد إضافات مطلوبة في الفترة', 'No modifiers sold in period')}
                />
              </Surface>
            </>
          )}

          {subTab === 'operations' && (
            <>
              <div className="ids-stat-grid">
                <StatCard
                  label={t('إجمالي الورديات بالفترة', 'Total Shifts')}
                  value={<span className="ids-num">{report.shifts_summary.total_shifts}</span>}
                  hint={t(
                    `مفتوحة: ${report.shifts_summary.open_shifts} · مغلقة: ${report.shifts_summary.closed_shifts}`,
                    `Open: ${report.shifts_summary.open_shifts} · Closed: ${report.shifts_summary.closed_shifts}`,
                  )}
                  icon="shift"
                />
                <StatCard
                  label={t('إجمالي العهدة الافتتاحية', 'Total Opening Cash')}
                  value={moneyFmt(report.shifts_summary.total_opening_cash, sym)}
                  icon="cash"
                  tone="info"
                />
                <StatCard
                  label={t('إجمالي النقدي المتوقع / الفعلي', 'Expected / Closing Cash')}
                  value={moneyFmt(report.shifts_summary.total_expected_cash, sym)}
                  hint={t(
                    `الفعلي: ${moneyFmt(report.shifts_summary.total_closing_cash, sym)}`,
                    `Closing: ${moneyFmt(report.shifts_summary.total_closing_cash, sym)}`,
                  )}
                  icon="pos"
                  tone="good"
                />
                <StatCard
                  label={t('صافي فرق الخزينة (العجز/الزيادة)', 'Total Cash Variance')}
                  value={moneyFmt(report.shifts_summary.total_cash_variance, sym)}
                  icon="alert"
                  tone={Number(report.shifts_summary.total_cash_variance) < 0 ? 'bad' : Number(report.shifts_summary.total_cash_variance) > 0 ? 'warn' : 'good'}
                />
              </div>

              <Surface title={t('ملخص الورديات ومطابقة الخزينة', 'Shifts & Cash Reconciliation')} noPadding>
                <DataTable
                  columns={shiftCols}
                  rows={report.shifts_summary.shifts}
                  rowKey={(r) => String(r.shift_id)}
                  emptyTitle={t('لا توجد ورديات في الفترة المحددة', 'No shifts in selected period')}
                />
              </Surface>

              <div className="own-grid-2">
                <Surface title={t('أداء الكاشير والموظفين', 'Staff Sales Performance')} noPadding>
                  <DataTable
                    columns={staffCols}
                    rows={report.staff_performance}
                    rowKey={(r) => String(r.user_id)}
                    emptyTitle={t('لا توجد فواتير موظفين', 'No staff invoices')}
                  />
                </Surface>

                <Surface title={t('أداء الطيارين والتحصيل (الدليفري)', 'Delivery Drivers COD')} noPadding>
                  <DataTable
                    columns={driverCols}
                    rows={report.delivery_drivers}
                    rowKey={(r) => r.driver_name}
                    emptyTitle={t('لا توجد طلبات توصيل بطيارين في الفترة', 'No delivery driver orders')}
                  />
                </Surface>
              </div>
            </>
          )}

          {subTab === 'inventory' && (
            <>
              <div className="ids-stat-grid">
                <StatCard
                  label={t('قيمة مخزون المنتجات المباشر', 'Direct Product Stock Value')}
                  value={moneyFmt(report.inventory_summary.direct_stock_value, sym)}
                  hint={t(
                    `منخفض: ${report.inventory_summary.low_stock_products} · نافذ: ${report.inventory_summary.out_of_stock_products}`,
                    `Low: ${report.inventory_summary.low_stock_products} · Out: ${report.inventory_summary.out_of_stock_products}`,
                  )}
                  icon="layers"
                  tone="info"
                />
                <StatCard
                  label={t('قيمة مخزون المواد الخام', 'Raw Materials Stock Value')}
                  value={moneyFmt(report.inventory_summary.materials_stock_value, sym)}
                  hint={t(
                    `منخفض: ${report.inventory_summary.low_stock_materials} · نافذ: ${report.inventory_summary.out_of_stock_materials}`,
                    `Low: ${report.inventory_summary.low_stock_materials} · Out: ${report.inventory_summary.out_of_stock_materials}`,
                  )}
                  icon="coffee"
                  tone="accent"
                />
                <StatCard
                  label={t('تكلفة التوريدات خلال الفترة', 'Period Restock Cost')}
                  value={moneyFmt(report.inventory_summary.period_restock_cost, sym)}
                  icon="plus"
                  tone="good"
                />
                <StatCard
                  label={t('تكلفة الهالك والتالف خلال الفترة', 'Period Waste Cost')}
                  value={moneyFmt(report.inventory_summary.period_waste_cost, sym)}
                  icon="alert"
                  tone={Number(report.inventory_summary.period_waste_cost) > 0 ? 'bad' : 'good'}
                />
              </div>

              {showBranchComparison && (
                <Surface title={t('مقارنة الأرباح والتكاليف بين الفروع', 'Branch Financial P&L Comparison')} noPadding>
                  <DataTable
                    columns={branchCols}
                    rows={report.branch_financials}
                    rowKey={(r) => String(r.branch_id)}
                    emptyTitle={t('لا توجد بيانات فروع', 'No branch data')}
                  />
                </Surface>
              )}
            </>
          )}
        </>
      )}
    </div>
  );
}
