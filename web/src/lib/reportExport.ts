import type { FinancialReport, InvoiceSummary } from './api';
import { formatDigits, type NumeralSystem } from './numerals';

export type XlsxCell = string | number | null | undefined;

export interface XlsxSheetInput {
  name: string;
  rows: XlsxCell[][];
}

function escapeXml(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function colLetters(index1Based: number): string {
  let n = index1Based;
  let s = '';
  while (n > 0) {
    const rem = (n - 1) % 26;
    s = String.fromCharCode(65 + rem) + s;
    n = Math.floor((n - 1) / 26);
  }
  return s;
}

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) {
    crc = CRC_TABLE[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function buildZipStore(files: Array<{ name: string; content: string }>): Blob {
  const enc = new TextEncoder();
  const localParts: Uint8Array[] = [];
  const centralParts: Uint8Array[] = [];
  let offset = 0;

  for (const file of files) {
    const nameBytes = enc.encode(file.name);
    const data = enc.encode(file.content);
    const crc = crc32(data);

    const lh = new Uint8Array(30 + nameBytes.length);
    const lhv = new DataView(lh.buffer);
    lhv.setUint32(0, 0x04034b50, true);
    lhv.setUint16(4, 20, true);
    lhv.setUint16(6, 0, true);
    lhv.setUint16(8, 0, true);
    lhv.setUint16(10, 0, true);
    lhv.setUint16(12, 0, true);
    lhv.setUint32(14, crc, true);
    lhv.setUint32(18, data.length, true);
    lhv.setUint32(22, data.length, true);
    lhv.setUint16(26, nameBytes.length, true);
    lhv.setUint16(28, 0, true);
    lh.set(nameBytes, 30);

    localParts.push(lh, data);

    const ch = new Uint8Array(46 + nameBytes.length);
    const chv = new DataView(ch.buffer);
    chv.setUint32(0, 0x02014b50, true);
    chv.setUint16(4, 20, true);
    chv.setUint16(6, 20, true);
    chv.setUint16(8, 0, true);
    chv.setUint16(10, 0, true);
    chv.setUint16(12, 0, true);
    chv.setUint16(14, 0, true);
    chv.setUint32(16, crc, true);
    chv.setUint32(20, data.length, true);
    chv.setUint32(24, data.length, true);
    chv.setUint16(28, nameBytes.length, true);
    chv.setUint16(30, 0, true);
    chv.setUint16(32, 0, true);
    chv.setUint16(34, 0, true);
    chv.setUint16(36, 0, true);
    chv.setUint32(38, 0, true);
    chv.setUint32(42, offset, true);
    ch.set(nameBytes, 46);
    centralParts.push(ch);

    offset += lh.length + data.length;
  }

  let cdSize = 0;
  for (const part of centralParts) cdSize += part.length;

  const eocd = new Uint8Array(22);
  const eocdv = new DataView(eocd.buffer);
  eocdv.setUint32(0, 0x06054b50, true);
  eocdv.setUint16(4, 0, true);
  eocdv.setUint16(6, 0, true);
  eocdv.setUint16(8, files.length, true);
  eocdv.setUint16(10, files.length, true);
  eocdv.setUint32(12, cdSize, true);
  eocdv.setUint32(16, offset, true);
  eocdv.setUint16(20, 0, true);

  return new Blob([...localParts, ...centralParts, eocd] as BlobPart[], {
    type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  });
}

function buildWorksheetXml(rows: XlsxCell[][]): string {
  let xml =
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
    '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">' +
    '<sheetViews><sheetView rightToLeft="1" workbookViewId="0"/></sheetViews>' +
    '<sheetFormatPr defaultRowHeight="19"/><sheetData>';

  for (let r = 0; r < rows.length; r++) {
    const rowNum = r + 1;
    const styleId = r === 0 ? 1 : 0;
    xml += `<row r="${rowNum}">`;
    const row = rows[r];
    for (let c = 0; c < row.length; c++) {
      const ref = `${colLetters(c + 1)}${rowNum}`;
      const val = row[c];
      if (typeof val === 'number' && Number.isFinite(val)) {
        xml += `<c r="${ref}" t="n" s="${styleId}"><v>${val}</v></c>`;
      } else {
        const text = val === null || val === undefined ? '' : String(val);
        xml += `<c r="${ref}" t="inlineStr" s="${styleId}"><is><t xml:space="preserve">${escapeXml(text)}</t></is></c>`;
      }
    }
    xml += '</row>';
  }

  xml += '</sheetData></worksheet>';
  return xml;
}

export function buildXlsxBlob(sheets: XlsxSheetInput[]): Blob {
  let ctOverrides = '';
  let wbSheets = '';
  let wbRels = '';
  const files: Array<{ name: string; content: string }> = [];

  for (let i = 0; i < sheets.length; i++) {
    const n = i + 1;
    ctOverrides += `<Override PartName="/xl/worksheets/sheet${n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>`;
    wbSheets += `<sheet name="${escapeXml(sheets[i].name)}" sheetId="${n}" r:id="rId${n}"/>`;
    wbRels += `<Relationship Id="rId${n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet${n}.xml"/>`;
  }
  const stylesRid = sheets.length + 1;
  wbRels += `<Relationship Id="rId${stylesRid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>`;

  files.push({
    name: '[Content_Types].xml',
    content:
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
      '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">' +
      '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>' +
      '<Default Extension="xml" ContentType="application/xml"/>' +
      '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>' +
      '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>' +
      `${ctOverrides}</Types>`,
  });
  files.push({
    name: '_rels/.rels',
    content:
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
      '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' +
      '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>' +
      '</Relationships>',
  });
  files.push({
    name: 'xl/workbook.xml',
    content:
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
      '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" ' +
      'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">' +
      `<sheets>${wbSheets}</sheets></workbook>`,
  });
  files.push({
    name: 'xl/_rels/workbook.xml.rels',
    content:
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
      '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' +
      `${wbRels}</Relationships>`,
  });
  files.push({
    name: 'xl/styles.xml',
    content:
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
      '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">' +
      '<fonts count="2"><font><sz val="11"/><name val="Calibri"/></font>' +
      '<font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font></fonts>' +
      '<fills count="3"><fill><patternFill patternType="none"/></fill>' +
      '<fill><patternFill patternType="gray125"/></fill>' +
      '<fill><patternFill patternType="solid"><fgColor rgb="FF1F2937"/><bgColor indexed="64"/></patternFill></fill></fills>' +
      '<borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border>' +
      '<border><left style="thin"><color rgb="FFD1D5DB"/></left><right style="thin"><color rgb="FFD1D5DB"/></right>' +
      '<top style="thin"><color rgb="FFD1D5DB"/></top><bottom style="thin"><color rgb="FFD1D5DB"/></bottom><diagonal/></border></borders>' +
      '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>' +
      '<cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>' +
      '<xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/></cellXfs>' +
      '</styleSheet>',
  });

  for (let i = 0; i < sheets.length; i++) {
    files.push({
      name: `xl/worksheets/sheet${i + 1}.xml`,
      content: buildWorksheetXml(sheets[i].rows),
    });
  }

  return buildZipStore(files);
}

function downloadBlobFile(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1500);
}

function printHtmlAsPdf(html: string) {
  const iframe = document.createElement('iframe');
  iframe.style.position = 'fixed';
  iframe.style.right = '0';
  iframe.style.bottom = '0';
  iframe.style.width = '0';
  iframe.style.height = '0';
  iframe.style.border = '0';
  iframe.setAttribute('aria-hidden', 'true');
  document.body.appendChild(iframe);

  const cleanup = () => {
    iframe.onload = null;
    window.setTimeout(() => iframe.remove(), 1200);
  };
  iframe.onload = () => {
    try {
      iframe.contentWindow?.focus();
      iframe.contentWindow?.print();
    } finally {
      cleanup();
    }
  };
  iframe.srcdoc = html;
}

function fmtMoney(val: string | number, sym: string, numSys: NumeralSystem): string {
  const n = Number(val ?? 0);
  const base = Number.isFinite(n)
    ? n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
    : String(val ?? '0.00');
  return formatDigits(`${base} ${sym}`, numSys);
}

export function exportFinancialReportPdf(
  report: FinancialReport,
  opts: {
    title: string;
    startDate: string;
    endDate: string;
    numeralSystem: NumeralSystem;
    lang: 'ar' | 'en';
  },
) {
  const { title, startDate, endDate, numeralSystem, lang } = opts;
  const dir = lang === 'ar' ? 'rtl' : 'ltr';
  const sym = report.currency_symbol;
  const fd = (v: string | number) => escapeHtml(formatDigits(v, numeralSystem));
  const fm = (v: string | number) => escapeHtml(fmtMoney(v, sym, numeralSystem));

  const dailyRows = report.daily_series
    .map(
      (d) =>
        `<tr><td>${fd(d.date)}</td><td>${fd(d.invoices_count)}</td><td>${fm(d.gross_sales)}</td><td>${fm(d.discounts)}</td><td>${fm(d.net_sales)}</td><td>${fm(d.estimated_cost)}</td><td>${fm(d.waste_cost)}</td><td>${fm(d.estimated_profit)}</td></tr>`,
    )
    .join('');

  const productRows = report.top_products
    .slice(0, 25)
    .map(
      (p) =>
        `<tr><td>${escapeHtml(p.product_name)}</td><td>${fd(p.units_sold)}</td><td>${fm(p.revenue)}</td><td>${fm(p.estimated_cost)}</td><td>${fm(p.estimated_profit)}</td><td>${fd(p.profit_margin_pct)}%</td></tr>`,
    )
    .join('');

  const payRows = report.payment_breakdown
    .map(
      (p) =>
        `<tr><td>${escapeHtml(p.payment_method)}</td><td>${fd(p.invoices_count)}</td><td>${fm(p.total_amount)}</td></tr>`,
    )
    .join('');

  const branchSection =
    report.branch_financials.length > 0
      ? `<h3>${lang === 'ar' ? 'مقارنة الفروع' : 'Branches Comparison'}</h3>
         <table><thead><tr><th>${lang === 'ar' ? 'الفرع' : 'Branch'}</th><th>${lang === 'ar' ? 'الفواتير' : 'Invoices'}</th><th>${lang === 'ar' ? 'الصافي' : 'Net'}</th><th>${lang === 'ar' ? 'التكلفة' : 'Cost'}</th><th>${lang === 'ar' ? 'الربح' : 'Profit'}</th><th>${lang === 'ar' ? 'الحصة' : 'Share'}</th></tr></thead>
         <tbody>${report.branch_financials
           .map(
             (b) =>
               `<tr><td>${escapeHtml(b.branch_name)}</td><td>${fd(b.invoices_count)}</td><td>${fm(b.net_sales)}</td><td>${fm(b.estimated_cost)}</td><td>${fm(b.estimated_profit)}</td><td>${fd(b.share_percent)}%</td></tr>`,
           )
           .join('')}</tbody></table>`
      : '';

  const html = `<!doctype html>
<html lang="${lang}" dir="${dir}">
<head>
<meta charset="utf-8" />
<title>${escapeHtml(title)}</title>
<style>
  @page { size: A4; margin: 12mm; }
  body { font-family: 'Segoe UI', Tahoma, Arial, sans-serif; color: #111827; font-size: 11px; margin: 0; }
  .head { display: flex; justify-content: space-between; align-items: baseline; border-bottom: 2px solid #111827; padding-bottom: 8px; margin-bottom: 12px; }
  .head h1 { margin: 0; font-size: 18px; }
  .kpis { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin-bottom: 14px; }
  .kpi { border: 1px solid #d1d5db; border-radius: 6px; padding: 8px 10px; background: #f9fafb; }
  .kpi small { color: #6b7280; display: block; font-size: 10px; }
  .kpi strong { font-size: 13px; }
  h3 { margin: 14px 0 6px; font-size: 12.5px; color: #1f2937; }
  table { width: 100%; border-collapse: collapse; margin-bottom: 10px; }
  th, td { border: 1px solid #d1d5db; padding: 5px 7px; text-align: ${lang === 'ar' ? 'right' : 'left'}; }
  th { background: #1f2937; color: #ffffff; font-weight: 600; font-size: 10.5px; }
  .foot { margin-top: 18px; text-align: center; font-size: 10px; color: #6b7280; }
</style>
</head>
<body>
  <div class="head">
    <h1>${escapeHtml(title)}</h1>
    <span>${fd(startDate)} → ${fd(endDate)}</span>
  </div>
  <div class="kpis">
    <div class="kpi"><small>${lang === 'ar' ? 'صافي المبيعات' : 'Net Sales'}</small><strong>${fm(report.net_sales)}</strong></div>
    <div class="kpi"><small>${lang === 'ar' ? 'إجمالي التكلفة' : 'Estimated Cost'}</small><strong>${fm(report.estimated_cost)}</strong></div>
    <div class="kpi"><small>${lang === 'ar' ? 'تكلفة الهالك' : 'Waste Cost'}</small><strong>${fm(report.waste_cost)}</strong></div>
    <div class="kpi"><small>${lang === 'ar' ? 'صافي الربح بعد الهالك' : 'Net Profit'}</small><strong>${fm(report.net_profit_after_waste)} (${fd(report.net_margin_after_waste_pct)}%)</strong></div>
    <div class="kpi"><small>${lang === 'ar' ? 'عدد الفواتير' : 'Invoices'}</small><strong>${fd(report.invoices_count)}</strong></div>
    <div class="kpi"><small>${lang === 'ar' ? 'متوسط الفاتورة' : 'Avg Invoice'}</small><strong>${fm(report.average_invoice)}</strong></div>
    <div class="kpi"><small>${lang === 'ar' ? 'الخصومات' : 'Discounts'}</small><strong>${fm(report.total_discounts)}</strong></div>
    <div class="kpi"><small>${lang === 'ar' ? 'قيمة المخزون' : 'Stock Value'}</small><strong>${fm(report.inventory_summary.total_stock_value)}</strong></div>
  </div>
  <h3>${lang === 'ar' ? 'التفصيل اليومي' : 'Daily Breakdown'}</h3>
  <table>
    <thead><tr><th>${lang === 'ar' ? 'التاريخ' : 'Date'}</th><th>${lang === 'ar' ? 'الفواتير' : 'Count'}</th><th>${lang === 'ar' ? 'الإجمالي' : 'Gross'}</th><th>${lang === 'ar' ? 'الخصم' : 'Disc.'}</th><th>${lang === 'ar' ? 'الصافي' : 'Net'}</th><th>${lang === 'ar' ? 'التكلفة' : 'Cost'}</th><th>${lang === 'ar' ? 'الهالك' : 'Waste'}</th><th>${lang === 'ar' ? 'الربح' : 'Profit'}</th></tr></thead>
    <tbody>${dailyRows || `<tr><td colspan="8">${lang === 'ar' ? 'لا توجد بيانات' : 'No data'}</td></tr>`}</tbody>
  </table>
  <h3>${lang === 'ar' ? 'الأصناف الأكثر مبيعاً' : 'Top Products'}</h3>
  <table>
    <thead><tr><th>${lang === 'ar' ? 'الصنف' : 'Product'}</th><th>${lang === 'ar' ? 'الكمية' : 'Units'}</th><th>${lang === 'ar' ? 'الإيرادات' : 'Revenue'}</th><th>${lang === 'ar' ? 'التكلفة' : 'Cost'}</th><th>${lang === 'ar' ? 'الربح' : 'Profit'}</th><th>${lang === 'ar' ? 'الهامش' : 'Margin'}</th></tr></thead>
    <tbody>${productRows || `<tr><td colspan="6">${lang === 'ar' ? 'لا توجد بيانات' : 'No data'}</td></tr>`}</tbody>
  </table>
  <h3>${lang === 'ar' ? 'توزيع وسائل الدفع' : 'Payment Breakdown'}</h3>
  <table>
    <thead><tr><th>${lang === 'ar' ? 'الوسيلة' : 'Method'}</th><th>${lang === 'ar' ? 'الفواتير' : 'Invoices'}</th><th>${lang === 'ar' ? 'الإجمالي' : 'Total'}</th></tr></thead>
    <tbody>${payRows || `<tr><td colspan="3">${lang === 'ar' ? 'لا توجد بيانات' : 'No data'}</td></tr>`}</tbody>
  </table>
  ${branchSection}
  <div class="foot">Powered by injezly.com</div>
</body>
</html>`;

  printHtmlAsPdf(html);
}

export function exportInvoicesExcel(
  invoices: InvoiceSummary[],
  currencySymbol: string,
  lang: 'ar' | 'en',
) {
  const header: XlsxCell[] =
    lang === 'ar'
      ? ['رقم الفاتورة', 'رقم الطلب', 'التاريخ', 'الحالة', 'الوسيلة', 'المبلغ', 'الخصم', 'الضريبة', 'الخدمة', 'الصافي', 'الكاشير']
      : ['Invoice #', 'Order #', 'Date', 'Status', 'Method', 'Amount', 'Discount', 'Tax', 'Service', 'Final', 'Cashier'];
  const rows: XlsxCell[][] = [header];
  for (const inv of invoices) {
    rows.push([
      inv.id,
      inv.daily_order_number ?? inv.order_id ?? '',
      inv.created_at,
      inv.status,
      inv.payment_method,
      Number(inv.amount),
      Number(inv.discount),
      Number(inv.tax_amount),
      Number(inv.service_charge),
      Number(inv.final_amount),
      `${inv.cashier_name} (${currencySymbol})`,
    ]);
  }
  const blob = buildXlsxBlob([{ name: 'Invoices', rows }]);
  downloadBlobFile(blob, `invoices-${new Date().toISOString().slice(0, 10)}.xlsx`);
}

export function exportInvoicesPdf(
  invoices: InvoiceSummary[],
  opts: { currencySymbol: string; numeralSystem: NumeralSystem; lang: 'ar' | 'en' },
) {
  const { currencySymbol, numeralSystem, lang } = opts;
  const dir = lang === 'ar' ? 'rtl' : 'ltr';
  const fd = (v: string | number) => formatDigits(v, numeralSystem);
  const fm = (v: string | number) => fmtMoney(v, currencySymbol, numeralSystem);
  const total = invoices.reduce((acc, inv) => acc + (inv.status === 'cancelled' ? 0 : Number(inv.final_amount)), 0);

  const bodyRows = invoices
    .map(
      (inv) =>
        `<tr><td>#${fd(inv.id)}</td><td>${inv.daily_order_number ? `#${fd(inv.daily_order_number)}` : '—'}</td><td>${fd(new Date(inv.created_at).toLocaleString(lang === 'ar' ? 'ar-EG' : 'en-US'))}</td><td>${escapeHtml(inv.status)}</td><td>${escapeHtml(inv.payment_method)}</td><td>${fm(inv.final_amount)}</td><td>${escapeHtml(inv.cashier_name)}</td></tr>`,
    )
    .join('');

  const html = `<!doctype html>
<html lang="${lang}" dir="${dir}">
<head><meta charset="utf-8" /><title>${lang === 'ar' ? 'تقرير الفواتير' : 'Invoices Report'}</title>
<style>
  @page { size: A4; margin: 12mm; }
  body { font-family: 'Segoe UI', Tahoma, Arial, sans-serif; color: #111827; font-size: 11px; margin: 0; }
  h1 { margin: 0 0 6px; font-size: 17px; }
  .meta { margin-bottom: 12px; color: #4b5563; }
  table { width: 100%; border-collapse: collapse; }
  th, td { border: 1px solid #d1d5db; padding: 5px 7px; text-align: ${lang === 'ar' ? 'right' : 'left'}; }
  th { background: #1f2937; color: #fff; font-size: 10.5px; }
  .foot { margin-top: 16px; text-align: center; font-size: 10px; color: #6b7280; }
</style></head>
<body>
  <h1>${lang === 'ar' ? 'تقرير الطلبات والفواتير' : 'Orders & Invoices Report'}</h1>
  <div class="meta">${lang === 'ar' ? 'العدد:' : 'Count:'} ${fd(invoices.length)} · ${lang === 'ar' ? 'إجمالي المحصّل:' : 'Collected Total:'} <strong>${fm(total)}</strong></div>
  <table>
    <thead><tr><th>${lang === 'ar' ? 'الفاتورة' : 'Invoice'}</th><th>${lang === 'ar' ? 'الطلب' : 'Order'}</th><th>${lang === 'ar' ? 'التاريخ' : 'Date'}</th><th>${lang === 'ar' ? 'الحالة' : 'Status'}</th><th>${lang === 'ar' ? 'الوسيلة' : 'Method'}</th><th>${lang === 'ar' ? 'الصافي' : 'Final'}</th><th>${lang === 'ar' ? 'الكاشير' : 'Cashier'}</th></tr></thead>
    <tbody>${bodyRows || `<tr><td colspan="7">${lang === 'ar' ? 'لا توجد فواتير' : 'No invoices'}</td></tr>`}</tbody>
  </table>
  <div class="foot">Powered by injezly.com</div>
</body></html>`;

  printHtmlAsPdf(html);
}
