import { useCallback, useEffect, useMemo, useState, type FormEvent } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
  Input,
  Select,
  Surface,
  useToast,
  type TableColumn,
} from './iids';
import {
  apiClient,
  ApiError,
  type ErrorSeverity,
  type ErrorSource,
  type SystemErrorReport,
} from '../lib/api';
import { clientInfoString, formatDiagnosticSummaryText } from '../lib/diagnostics';
import { useI18n } from '../lib/i18n';

function severityMeta(
  severity: ErrorSeverity,
  t: (ar: string, en: string) => string,
): { label: string; tone: 'warn' | 'bad' | 'neutral' } {
  switch (severity) {
    case 'warning':
      return { label: t('تحذير', 'Warning'), tone: 'warn' };
    case 'critical':
      return { label: t('حرج', 'Critical'), tone: 'bad' };
    default:
      return { label: t('خطأ', 'Error'), tone: 'bad' };
  }
}

function sourceLabel(source: ErrorSource, t: (ar: string, en: string) => string): string {
  switch (source) {
    case 'database':
      return t('قاعدة البيانات', 'Database');
    case 'backup':
      return t('النسخ الاحتياطي', 'Backup');
    case 'frontend':
      return t('واجهة الاستخدام', 'Frontend');
    case 'printer':
      return t('الطباعة', 'Printing');
    case 'network':
      return t('الشبكة', 'Network');
    case 'user_report':
      return t('بلاغ مستخدم', 'User Report');
    default:
      return t('الخادم', 'Server');
  }
}

export interface ErrorReportsSettingsSectionProps {
  mode: 'owner' | 'manager';
  branchId?: number | null;
}

type FilterKey = 'all' | 'unresolved' | 'db_backup' | 'frontend' | 'user_report';

export function ErrorReportsSettingsSection({ mode, branchId }: ErrorReportsSettingsSectionProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [reports, setReports] = useState<SystemErrorReport[]>([]);
  const [loading, setLoading] = useState(false);
  const [filter, setFilter] = useState<FilterKey>('unresolved');
  const [selectedReport, setSelectedReport] = useState<SystemErrorReport | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [clearing, setClearing] = useState(false);
  const [downloading, setDownloading] = useState(false);

  // Manual Report Dialog
  const [submitOpen, setSubmitOpen] = useState(false);
  const [reportModule, setReportModule] = useState('backups');
  const [reportTitle, setReportTitle] = useState('');
  const [reportMessage, setReportMessage] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const loadReports = useCallback(async () => {
    setLoading(true);
    try {
      const rows = await apiClient.listErrorReports({
        branch_id: mode === 'manager' ? branchId : undefined,
        limit: 150,
      });
      setReports(rows);
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تحميل تقارير الأعطال', 'Failed to load error reports'),
        'bad',
      );
    } finally {
      setLoading(false);
    }
  }, [mode, branchId, pushToast, t]);

  useEffect(() => {
    void loadReports();
  }, [loadReports]);

  const filteredReports = useMemo(() => {
    return reports.filter((r) => {
      if (filter === 'unresolved') return !r.is_resolved;
      if (filter === 'db_backup') return r.source === 'database' || r.source === 'backup';
      if (filter === 'frontend') return r.source === 'frontend';
      if (filter === 'user_report') return r.source === 'user_report';
      return true;
    });
  }, [reports, filter]);

  const unresolvedCount = useMemo(
    () => reports.filter((r) => !r.is_resolved).length,
    [reports],
  );
  const criticalCount = useMemo(
    () => reports.filter((r) => !r.is_resolved && r.severity === 'critical').length,
    [reports],
  );

  async function handleToggleResolved(row: SystemErrorReport) {
    setBusyId(row.id);
    try {
      const updated = await apiClient.setErrorReportResolved(
        row.id,
        !row.is_resolved,
        mode === 'manager' ? branchId : undefined,
      );
      setReports((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      setSelectedReport((prev) => (prev?.id === updated.id ? updated : prev));
      pushToast(
        updated.is_resolved
          ? t('تم تحديد البلاغ كمحلول', 'Marked as resolved')
          : t('تم إعادة فتح البلاغ', 'Report reopened'),
        'good',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تحديث حالة البلاغ', 'Failed to update report'),
        'bad',
      );
    } finally {
      setBusyId(null);
    }
  }

  async function handleClearResolved() {
    setClearing(true);
    try {
      const res = await apiClient.clearResolvedErrorReports(mode === 'manager' ? branchId : undefined);
      pushToast(
        t(`تم مسح ${res.deleted} بلاغ محلول`, `Cleared ${res.deleted} resolved report(s)`),
        'good',
      );
      await loadReports();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر مسح البلاغات المحلولة', 'Clear failed'),
        'bad',
      );
    } finally {
      setClearing(false);
    }
  }

  async function handleDownloadBundle() {
    setDownloading(true);
    try {
      await apiClient.downloadDiagnosticsBundle(mode === 'manager' ? branchId : undefined);
      pushToast(t('تم تنزيل ملف التشخيص الكامل بنجاح', 'Diagnostics bundle downloaded'), 'good');
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تجهيز ملف التشخيص', 'Failed to download bundle'),
        'bad',
      );
    } finally {
      setDownloading(false);
    }
  }

  async function handleCopySummary(targetReports: SystemErrorReport[]) {
    const text = formatDiagnosticSummaryText(targetReports);
    try {
      await navigator.clipboard.writeText(text);
      pushToast(t('تم نسخ ملخص الأعطال — يمكنك إرساله مباشرة للدعم', 'Diagnostics summary copied'), 'good');
    } catch {
      pushToast(t('تعذر النسخ التلقائي للحافظة', 'Clipboard copy failed'), 'warn');
    }
  }

  async function handleSubmitManual(e: FormEvent) {
    e.preventDefault();
    if (!reportTitle.trim() || !reportMessage.trim()) return;
    setSubmitting(true);
    try {
      await apiClient.reportSystemError({
        error_code: 'manual_user_report',
        severity: 'error',
        source: 'user_report',
        module: reportModule,
        title: reportTitle.trim(),
        message: reportMessage.trim(),
        client_info: clientInfoString(),
      });
      pushToast(t('تم حفظ بلاغ المشكلة بنجاح', 'Issue report submitted'), 'good');
      setSubmitOpen(false);
      setReportTitle('');
      setReportMessage('');
      await loadReports();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر إرسال بلاغ المشكلة', 'Failed to submit report'),
        'bad',
      );
    } finally {
      setSubmitting(false);
    }
  }

  const columns: TableColumn<SystemErrorReport>[] = [
    {
      key: 'id',
      header: '#',
      numeric: true,
      render: (r) => <span className="ids-num">#{r.id}</span>,
    },
    {
      key: 'severity',
      header: t('الخطورة', 'Severity'),
      render: (r) => {
        const meta = severityMeta(r.severity, t);
        return <Badge tone={meta.tone}>{meta.label}</Badge>;
      },
    },
    {
      key: 'source',
      header: t('المصدر', 'Source'),
      render: (r) => <Badge tone="neutral">{sourceLabel(r.source, t)}</Badge>,
    },
    {
      key: 'title',
      header: t('المشكلة', 'Issue'),
      render: (r) => (
        <div style={{ display: 'grid', gap: 2 }}>
          <strong style={{ fontSize: 13 }}>{r.title}</strong>
          <span className="ids-muted" style={{ fontSize: 12 }}>
            {r.message.slice(0, 120)}
            {r.message.length > 120 ? '...' : ''}
          </span>
        </div>
      ),
    },
    {
      key: 'time',
      header: t('الوقت', 'Time'),
      numeric: true,
      render: (r) => new Date(r.created_at).toLocaleString(),
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (r) => (
        <Badge tone={r.is_resolved ? 'good' : 'warn'}>
          {r.is_resolved ? t('محلولة', 'Resolved') : t('قيد المتابعة', 'Open')}
        </Badge>
      ),
    },
    {
      key: 'actions',
      header: t('إجراء', 'Actions'),
      render: (r) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          <Button size="compact" variant="secondary" onClick={() => setSelectedReport(r)}>
            {t('التفاصيل', 'Details')}
          </Button>
          <Button
            size="compact"
            variant={r.is_resolved ? 'secondary' : 'primary'}
            loading={busyId === r.id}
            onClick={() => void handleToggleResolved(r)}
          >
            {r.is_resolved ? t('إعادة فتح', 'Reopen') : t('تم الحل', 'Resolve')}
          </Button>
        </div>
      ),
    },
  ];

  return (
    <>
      <Surface
        title={t('سجل الأعطال والتشخيص وإرسال التقارير', 'System Error Reports & Diagnostics')}
        subtitle={t(
          'يتم تسجيل أخطاء قاعدة البيانات والنسخ الاحتياطي والواجهة تلقائياً لتسهيل إرسالها للدعم الفني وحلها بسرعة.',
          'Automatically records backend, database, backup, and frontend errors for easy support troubleshooting.',
        )}
        action={
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
            <Badge tone={unresolvedCount > 0 ? 'warn' : 'good'}>
              {t(`غير محلولة: ${unresolvedCount}`, `Open: ${unresolvedCount}`)}
            </Badge>
            {criticalCount > 0 && (
              <Badge tone="bad">
                {t(`حرجة: ${criticalCount}`, `Critical: ${criticalCount}`)}
              </Badge>
            )}
            <Button size="compact" variant="secondary" icon="refresh" loading={loading} onClick={() => void loadReports()}>
              {t('تحديث', 'Refresh')}
            </Button>
          </div>
        }
      >
        <div style={{ display: 'grid', gap: 12 }}>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <Button size="compact" variant="primary" icon="plus" onClick={() => setSubmitOpen(true)}>
              {t('الإبلاغ عن مشكلة', 'Report Issue')}
            </Button>
            <Button
              size="compact"
              variant="secondary"
              icon="download"
              loading={downloading}
              onClick={() => void handleDownloadBundle()}
            >
              {t('تنزيل تقرير التشخيص الكامل', 'Download Diagnostics')}
            </Button>
            <Button
              size="compact"
              variant="secondary"
              onClick={() => void handleCopySummary(filteredReports)}
            >
              {t('نسخ ملخص الأخطاء للإرسال', 'Copy Summary')}
            </Button>
            <Button
              size="compact"
              variant="danger"
              loading={clearing}
              onClick={() => void handleClearResolved()}
            >
              {t('مسح البلاغات المحلولة', 'Clear Resolved')}
            </Button>
          </div>

          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {(
              [
                ['unresolved', t('غير المحلولة', 'Unresolved')],
                ['all', t('الكل', 'All')],
                ['db_backup', t('قاعدة البيانات والنسخ الاحتياطي', 'DB & Backup')],
                ['frontend', t('الواجهة', 'Frontend')],
                ['user_report', t('بلاغات المستخدمين', 'User Reports')],
              ] as const
            ).map(([key, label]) => (
              <Button
                key={key}
                size="compact"
                variant={filter === key ? 'primary' : 'secondary'}
                onClick={() => setFilter(key)}
              >
                {label}
              </Button>
            ))}
          </div>

          <DataTable
            columns={columns}
            rows={filteredReports}
            rowKey={(r) => String(r.id)}
            loading={loading}
            emptyTitle={t('لا توجد أعطال مسجلة في هذا التصنيف.', 'No error reports in this filter.')}
          />
        </div>
      </Surface>

      {/* Details Dialog */}
      <Dialog
        open={Boolean(selectedReport)}
        onClose={() => setSelectedReport(null)}
        size="lg"
        title={selectedReport ? `${t('تفاصيل البلاغ', 'Report Details')} #${selectedReport.id}` : ''}
        footer={
          selectedReport ? (
            <>
              <Button
                variant="secondary"
                onClick={() => void handleCopySummary([selectedReport])}
              >
                {t('نسخ التفاصيل', 'Copy Details')}
              </Button>
              <Button
                variant={selectedReport.is_resolved ? 'secondary' : 'primary'}
                loading={busyId === selectedReport.id}
                onClick={() => void handleToggleResolved(selectedReport)}
              >
                {selectedReport.is_resolved ? t('إعادة فتح', 'Reopen') : t('تحديد كمحلول', 'Mark Resolved')}
              </Button>
            </>
          ) : undefined
        }
      >
        {selectedReport && (
          <div style={{ display: 'grid', gap: 10 }}>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <Badge tone={severityMeta(selectedReport.severity, t).tone}>
                {severityMeta(selectedReport.severity, t).label}
              </Badge>
              <Badge tone="neutral">{sourceLabel(selectedReport.source, t)}</Badge>
              <Badge tone="info">{selectedReport.module}</Badge>
              <Badge tone="neutral">{selectedReport.app_version || '—'}</Badge>
            </div>
            <div>
              <strong>{selectedReport.title}</strong>
              <p style={{ margin: '6px 0 0', fontSize: 13 }}>{selectedReport.message}</p>
            </div>
            {(selectedReport.endpoint || selectedReport.user_name) && (
              <div className="ids-muted" style={{ fontSize: 12 }}>
                {selectedReport.endpoint && (
                  <div dir="ltr">
                    {selectedReport.http_method ?? ''} {selectedReport.endpoint}{' '}
                    {selectedReport.http_status ? `(${selectedReport.http_status})` : ''}
                  </div>
                )}
                {selectedReport.user_name && (
                  <div>
                    {t('المستخدم:', 'User:')} {selectedReport.user_name} ({selectedReport.user_role ?? '—'})
                  </div>
                )}
              </div>
            )}
            {selectedReport.technical_details && (
              <Alert tone="bad" title={t('التفاصيل التقنية', 'Technical Details')}>
                <pre
                  dir="ltr"
                  style={{
                    margin: 0,
                    fontSize: 11.5,
                    maxHeight: 240,
                    overflow: 'auto',
                    whiteSpace: 'pre-wrap',
                    wordBreak: 'break-word',
                  }}
                >
                  {selectedReport.technical_details}
                </pre>
              </Alert>
            )}
          </div>
        )}
      </Dialog>

      {/* Submit Manual Report Dialog */}
      <Dialog
        open={submitOpen}
        onClose={() => !submitting && setSubmitOpen(false)}
        title={t('الإبلاغ عن مشكلة أو توقف ميزة', 'Report an Issue')}
        footer={
          <>
            <Button variant="secondary" disabled={submitting} onClick={() => setSubmitOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="manual-err-form" variant="primary" loading={submitting}>
              {t('حفظ وإرسال البلاغ', 'Submit Report')}
            </Button>
          </>
        }
      >
        <form id="manual-err-form" onSubmit={(e) => void handleSubmitManual(e)} style={{ display: 'grid', gap: 12 }}>
          <Select
            label={t('القسم المتأثر', 'Affected Section')}
            value={reportModule}
            onChange={(e) => setReportModule(e.target.value)}
            options={[
              { value: 'backups', label: t('النسخ الاحتياطي والاستعادة', 'Backup & Restore') },
              { value: 'pos', label: t('الكاشير ونقطة البيع', 'Cashier & POS') },
              { value: 'operations', label: t('الباريستا والنادل والطاولات', 'Barista & Floor') },
              { value: 'inventory', label: t('المخزون والمنتجات', 'Inventory & Catalog') },
              { value: 'printing', label: t('الطباعة والفواتير', 'Printing & Receipts') },
              { value: 'remote_access', label: t('الوصول عن بُعد والشبكة', 'Remote Access & Network') },
              { value: 'general', label: t('أخرى', 'Other') },
            ]}
          />
          <Input
            label={t('عنوان مختصر للمشكلة', 'Short Title')}
            required
            value={reportTitle}
            onChange={(e) => setReportTitle(e.target.value)}
            placeholder={t('مثال: خطأ عند استعادة النسخة الاحتياطية', 'e.g. Restore error')}
          />
          <div className="ids-field">
            <label className="ids-label" htmlFor="err-desc">
              {t('وصف المشكلة والخطوات التي أدت إليها', 'Description & Steps')}
            </label>
            <textarea
              id="err-desc"
              className="ids-input"
              rows={4}
              required
              value={reportMessage}
              onChange={(e) => setReportMessage(e.target.value)}
              placeholder={t('اكتب ما حدث بالضبط والرسالة التي ظهرت...', 'Describe what happened...')}
            />
          </div>
        </form>
      </Dialog>
    </>
  );
}
