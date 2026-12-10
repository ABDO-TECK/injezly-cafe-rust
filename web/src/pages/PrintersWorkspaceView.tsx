import { useCallback, useEffect, useState, type FormEvent } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
  Input,
  Select,
  StatCard,
  Surface,
  Switch,
  useToast,
  type TableColumn,
} from '../components/iids';
import {
  apiClient,
  ApiError,
  type NodeInfoPayload,
  type PrintDispatchPayload,
  type PrintJobRecord,
  type PrinterConnectionType,
  type PrinterPrintMode,
  type PrinterRecord,
  type PrinterRole,
  type UserRole,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

export interface PrintersWorkspaceViewProps {
  branchId: number | null;
  userRole: UserRole;
}

function fmtUptime(seconds: number): string {
  const hrs = Math.floor(seconds / 3600);
  const mins = Math.floor((seconds % 3600) / 60);
  const secs = seconds % 60;
  return `${String(hrs).padStart(2, '0')}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}

export function PrintersWorkspaceView({ branchId, userRole }: PrintersWorkspaceViewProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [nodeInfo, setNodeInfo] = useState<NodeInfoPayload | null>(null);
  const [printers, setPrinters] = useState<PrinterRecord[]>([]);
  const [jobs, setJobs] = useState<PrintJobRecord[]>([]);
  const [systemPrinters, setSystemPrinters] = useState<string[]>([]);
  const [loading, setLoading] = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [busyActionId, setBusyActionId] = useState<number | null>(null);
  const [drawerBusy, setDrawerBusy] = useState(false);

  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<PrinterRecord | null>(null);
  const [name, setName] = useState('');
  const [role, setRole] = useState<PrinterRole>('receipt');
  const [connType, setConnType] = useState<PrinterConnectionType>('windows_spooler');
  const [printMode, setPrintMode] = useState<PrinterPrintMode>('html_silent');
  const [target, setTarget] = useState('');
  const [paperWidth, setPaperWidth] = useState('80');
  const [copies, setCopies] = useState('1');
  const [codepage, setCodepage] = useState('0');
  const [autoCut, setAutoCut] = useState(true);
  const [openDrawer, setOpenDrawer] = useState(false);
  const [autoPrint, setAutoPrint] = useState(true);
  const [isDefault, setIsDefault] = useState(true);
  const [isActive, setIsActive] = useState(true);

  const [previewDispatch, setPreviewDispatch] = useState<PrintDispatchPayload | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<PrinterRecord | null>(null);

  const canManage = userRole === 'cashier';

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [info, prnList, jobList] = await Promise.all([
        apiClient.getNodeInfo(),
        branchId ? apiClient.getPrinters(branchId) : Promise.resolve([]),
        branchId ? apiClient.getPrintJobs(branchId, 40) : Promise.resolve([]),
      ]);
      setNodeInfo(info);
      setPrinters(prnList);
      setJobs(jobList);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : t('تعذر تحميل إعدادات الطابعات', 'Failed to load printer configuration'));
    } finally {
      setLoading(false);
    }
  }, [branchId, t]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const wsState = useRealtimeReload(
    (ev) =>
      (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) &&
      (ev.event === 'printers_updated' ||
        ev.event === 'print_job_created' ||
        ev.event === 'branch_updated'),
    () => {
      void loadAll();
    },
    150,
  );

  async function handleDiscoverOsPrinters() {
    setDiscovering(true);
    try {
      const res = await apiClient.discoverSystemPrinters();
      setSystemPrinters(res.printers);
      if (res.printers.length === 0) {
        pushToast(
          t(`لم يُعثر على طابعات نظام (${res.platform})`, `No OS printer queues detected (${res.platform})`),
          'warn',
        );
      } else {
        pushToast(
          t(`تم اكتشاف ${res.printers.length} طابعة على النظام`, `Discovered ${res.printers.length} OS printer(s)`),
          'good',
        );
      }
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل اكتشاف الطابعات', 'Discovery failed'), 'bad');
    } finally {
      setDiscovering(false);
    }
  }

  function openModal(item: PrinterRecord | null) {
    setEditing(item);
    if (item) {
      setName(item.name);
      setRole(item.role);
      setConnType(item.connection_type);
      setPrintMode(item.print_mode ?? 'html_silent');
      setTarget(item.target);
      setPaperWidth(String(item.paper_width_mm));
      setCopies(String(item.copies));
      setCodepage(String(item.codepage));
      setAutoCut(item.auto_cut);
      setOpenDrawer(item.open_cash_drawer);
      setAutoPrint(item.auto_print);
      setIsDefault(item.is_default);
      setIsActive(item.is_active);
    } else {
      setName('');
      setRole('receipt');
      setConnType('windows_spooler');
      setPrintMode('html_silent');
      setTarget('');
      setPaperWidth('80');
      setCopies('1');
      setCodepage('0');
      setAutoCut(true);
      setOpenDrawer(true);
      setAutoPrint(true);
      setIsDefault(true);
      setIsActive(true);
    }
    setDialogOpen(true);
  }

  async function handleSavePrinter(e: FormEvent) {
    e.preventDefault();
    if (!branchId) return;
    setSubmitting(true);
    try {
      const payload = {
        branch_id: branchId,
        name: name.trim(),
        role,
        connection_type: connType,
        print_mode: printMode,
        target: connType === 'preview_only' ? '' : target.trim(),
        paper_width_mm: Number(paperWidth) || 80,
        copies: Number(copies) || 1,
        auto_cut: autoCut,
        open_cash_drawer: openDrawer,
        auto_print: autoPrint,
        is_default: isDefault,
        is_active: isActive,
        codepage: Number(codepage) || 0,
      };
      if (editing) {
        await apiClient.updatePrinter(editing.id, payload);
        pushToast(t('تم تحديث الطابعة', 'Printer updated'), 'good');
      } else {
        await apiClient.createPrinter(payload);
        pushToast(t('تمت إضافة الطابعة بنجاح', 'Printer registered'), 'good');
      }
      setDialogOpen(false);
      await loadAll();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الطابعة', 'Failed to save printer'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleDeletePrinter() {
    if (!deleteTarget || !branchId) return;
    setSubmitting(true);
    try {
      await apiClient.deletePrinter(deleteTarget.id, branchId);
      pushToast(t('تم حذف الطابعة', 'Printer removed'), 'good');
      setDeleteTarget(null);
      await loadAll();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حذف الطابعة', 'Delete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleTestPrinter(printer: PrinterRecord) {
    if (!branchId) return;
    setBusyActionId(printer.id);
    try {
      const res = await apiClient.testPrinter(printer.id, { branch_id: branchId });
      setPreviewDispatch(res);
      pushToast(
        res.dispatched_hardware
          ? t(`تم إرسال إيصال الاختبار إلى ${printer.name}`, `Sent test slip to ${printer.name}`)
          : t(`تمت معاينة إيصال الاختبار (${printer.name})`, `Previewed test slip (${printer.name})`),
        'good',
      );
      await loadAll();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشلت طباعة الاختبار', 'Test print failed'), 'bad');
      await loadAll();
    } finally {
      setBusyActionId(null);
    }
  }

  async function handleOpenDrawer() {
    if (!branchId) return;
    setDrawerBusy(true);
    try {
      const res = await apiClient.openCashDrawer({ branch_id: branchId });
      setPreviewDispatch(res);
      pushToast(t('تم إرسال نبضة فتح درج النقدية', 'Cash drawer pulse sent'), 'good');
      await loadAll();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر فتح الدرج', 'Cash drawer kick failed'), 'bad');
      await loadAll();
    } finally {
      setDrawerBusy(false);
    }
  }

  function copyLanUrl(url: string) {
    void navigator.clipboard?.writeText(url);
    pushToast(t(`تم نسخ الرابط: ${url}`, `Copied URL: ${url}`), 'good');
  }

  const printerCols: TableColumn<PrinterRecord>[] = [
    {
      key: 'name',
      header: t('الطابعة', 'Printer'),
      render: (row) => (
        <div>
          <strong>{row.name}</strong>
          <div className="ids-muted ids-mono" style={{ fontSize: 11.5 }}>
            {row.target || t('معاينة فقط (بدون منفذ)', 'Preview-only')}
          </div>
        </div>
      ),
    },
    {
      key: 'role',
      header: t('الدور', 'Role'),
      render: (row) => (
        <Badge tone={row.role === 'receipt' ? 'accent' : row.role === 'kitchen' ? 'warn' : 'info'}>
          {row.role}
        </Badge>
      ),
    },
    {
      key: 'transport',
      header: t('البروتوكول والوضع', 'Transport & Mode'),
      render: (row) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
          <span className="ids-mono" style={{ fontSize: 12 }}>
            {row.connection_type} · {row.paper_width_mm}mm
          </span>
          <Badge tone={row.print_mode === 'html_silent' ? 'accent' : 'neutral'}>
            {row.print_mode === 'html_silent' ? t('HTML صامت', 'Silent HTML') : 'ESC/POS'}
          </Badge>
        </div>
      ),
    },
    {
      key: 'flags',
      header: t('الخيارات', 'Options'),
      render: (row) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          {row.is_default && <Badge tone="good">{t('افتراضية', 'Default')}</Badge>}
          {!row.is_active && <Badge tone="bad">{t('معطلة', 'Disabled')}</Badge>}
          {row.open_cash_drawer && <Badge tone="neutral">{t('درج', 'Drawer')}</Badge>}
          <Badge tone="neutral" mono>
            ×{row.copies}
          </Badge>
        </div>
      ),
    },
    {
      key: 'actions',
      header: t('إجراءات', 'Actions'),
      render: (row) => (
        <div className="prn-row-actions">
          <Button
            size="compact"
            variant="secondary"
            icon="printer"
            loading={busyActionId === row.id}
            onClick={() => void handleTestPrinter(row)}
          >
            {t('اختبار', 'Test')}
          </Button>
          {canManage && (
            <>
              <Button size="compact" variant="ghost" onClick={() => openModal(row)}>
                {t('تعديل', 'Edit')}
              </Button>
              <Button
                size="compact"
                variant="danger"
                onClick={() => setDeleteTarget(row)}
              >
                {t('حذف', 'Delete')}
              </Button>
            </>
          )}
        </div>
      ),
    },
  ];

  const jobCols: TableColumn<PrintJobRecord>[] = [
    {
      key: 'id',
      header: '#',
      numeric: true,
      render: (row) => <span className="ids-num">#{row.id}</span>,
    },
    {
      key: 'printer_name',
      header: t('الطابعة', 'Printer'),
      render: (row) => <strong>{row.printer_name}</strong>,
    },
    {
      key: 'job_type',
      header: t('النوع', 'Job Type'),
      render: (row) => <Badge tone="neutral" mono>{row.job_type}</Badge>,
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge
          tone={
            row.status === 'sent' ? 'good' : row.status === 'previewed' ? 'info' : 'bad'
          }
        >
          {row.status}
        </Badge>
      ),
    },
    {
      key: 'bytes_count',
      header: t('الحجم', 'Bytes'),
      numeric: true,
      render: (row) => <span className="ids-num">{row.bytes_count} B</span>,
    },
    {
      key: 'error',
      header: t('المرجع / ملاحظات', 'Ref / Notes'),
      render: (row) =>
        row.error_message ? (
          <span style={{ color: 'var(--ids-danger)', fontSize: 12 }}>{row.error_message}</span>
        ) : (
          <span className="ids-muted ids-num" style={{ fontSize: 12 }}>
            {row.reference_id ? `#${row.reference_id}` : '—'} ·{' '}
            {new Date(row.created_at).toLocaleTimeString()}
          </span>
        ),
    },
  ];

  return (
    <div className="prn-wrap">
      <header className="prn-head">
        <div>
          <div className="ids-eyebrow">{t('المرحلة 14 · محرك الطباعة الصامت المدمج (بديل QZ Tray)', 'STAGE 14 · EMBEDDED SILENT HTML PRINT ENGINE')}</div>
          <h1>{t('الطابعات الحرارية وعقدة سطح المكتب', 'Thermal Printers & Master Node')}</h1>
        </div>

        <div className="prn-head-actions">
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'neutral'}>
            {wsState === 'live' ? t('مزامنة لحظية', 'Live Sync') : wsState}
          </Badge>
          <Button
            size="compact"
            variant="secondary"
            icon="key"
            loading={drawerBusy}
            disabled={!branchId}
            onClick={() => void handleOpenDrawer()}
          >
            {t('فتح الدرج', 'Open Drawer')}
          </Button>
          {canManage && (
            <Button
              size="compact"
              variant="secondary"
              icon="search"
              loading={discovering}
              onClick={() => void handleDiscoverOsPrinters()}
            >
              {t('اكتشاف طابعات النظام', 'Scan OS Printers')}
            </Button>
          )}
          {canManage && (
            <Button
              size="compact"
              variant="primary"
              icon="plus"
              disabled={!branchId}
              onClick={() => openModal(null)}
            >
              {t('إضافة طابعة', 'Add Printer')}
            </Button>
          )}
        </div>
      </header>

      {error && <Alert tone="bad">{error}</Alert>}

      {nodeInfo && (
        <Surface
          title={t('تشخيص العقدة الرئيسية وشبكة LAN', 'Master Node & LAN Access Diagnostics')}
          subtitle={t('عناوين الاتصال المحلية للأجهزة الطرفية على الشبكة', 'Local LAN URLs for cashier, waiter, and kitchen devices')}
        >
          <div className="prn-node-grid">
            <StatCard
              label={t('إصدار الخادم', 'Engine Version')}
              value={<span className="ids-num">{nodeInfo.version}</span>}
              hint={`${nodeInfo.node_mode} · ${nodeInfo.platform}`}
              icon="shield"
              tone="accent"
            />
            <StatCard
              label={t('منفذ الشبكة المحلية', 'LAN Bind Socket')}
              value={<span className="ids-mono">{`${nodeInfo.bind_host}:${nodeInfo.bind_port}`}</span>}
              hint={t(`وقت التشغيل ${fmtUptime(nodeInfo.uptime_seconds)}`, `Uptime ${fmtUptime(nodeInfo.uptime_seconds)}`)}
              icon="globe"
              tone="info"
            />
            <StatCard
              label={t('طابعات الفرع النشطة', 'Branch Printers')}
              value={<span className="ids-num">{printers.filter((p) => p.is_active).length}</span>}
              hint={t(`من أصل ${printers.length} مسجلة`, `of ${printers.length} registered`)}
              icon="printer"
              tone="good"
            />
            <StatCard
              label={t('محرك الطباعة المدمج', 'Embedded Print Engine')}
              value={
                nodeInfo.html_print_available
                  ? t('نشط (تطبيق واحد)', 'Active (Single App)')
                  : t('خادم LAN فقط', 'LAN Server Only')
              }
              hint={
                nodeInfo.html_print_available
                  ? t('WebView2 الصامت بدون QZ Tray', 'WebView2 Silent · No QZ Tray')
                  : t('شغّل InjezlyCafe.exe للطباعة الصامتة', 'Run InjezlyCafe.exe for silent HTML')
              }
              icon="check"
              tone={nodeInfo.html_print_available ? 'good' : 'warn'}
            />
          </div>

          <div className="prn-lan-chips">
            {nodeInfo.lan_urls.map((url) => (
              <button
                key={url}
                type="button"
                className="prn-lan-chip"
                onClick={() => copyLanUrl(url)}
                title={t('نسخ الرابط', 'Copy URL')}
              >
                <span>{url}</span>
                <Badge tone="neutral">{t('نسخ', 'Copy')}</Badge>
              </button>
            ))}
          </div>
          <div className="ids-muted ids-mono" style={{ fontSize: 11.5, marginTop: 10 }}>
            {t('مجلد النسخ الاحتياطي:', 'Backup Vault Dir:')} {nodeInfo.backup_dir}
          </div>
        </Surface>
      )}

      {!branchId && (
        <Alert tone="warn">
          {t('اختر فرعاً محدداً من الشريط العلوي لعرض وإدارة طابعات الفرع.', 'Select a branch from the top bar to manage its printers.')}
        </Alert>
      )}

      {systemPrinters.length > 0 && (
        <Surface
          title={t('طابعات نظام التشغيل المكتشفة', 'Discovered OS Print Queues')}
          subtitle={t('اضغط على اسم الطابعة لإنشاء إعداد Windows Spooler مباشر', 'Click a queue name to register it for RAW Windows Spooler printing')}
        >
          <div className="prn-os-chips">
            {systemPrinters.map((q) => (
              <button
                key={q}
                type="button"
                className="prn-os-chip"
                onClick={() => {
                  setEditing(null);
                  setName(q);
                  setRole('receipt');
                  setConnType('windows_spooler');
                  setPrintMode('html_silent');
                  setTarget(q);
                  setPaperWidth('80');
                  setCopies('1');
                  setCodepage('0');
                  setAutoCut(true);
                  setOpenDrawer(true);
                  setAutoPrint(true);
                  setIsDefault(true);
                  setIsActive(true);
                  setDialogOpen(true);
                }}
              >
                + {q}
              </button>
            ))}
          </div>
        </Surface>
      )}

      <Surface
        title={t('الطابعات الحرارية المسجلة للفرع', 'Branch Thermal Printers')}
        subtitle={t(
          'طباعة صامتة مدمجة بتصميم الفاتورة الكامل (WebView2) أو أوامر ESC/POS خام عبر TCP/9100 بدون أي برامج خارجية مثل QZ Tray',
          'Built-in silent HTML receipt/ticket printing (WebView2) or raw ESC/POS over TCP/9100 — zero external QZ Tray required',
        )}
        noPadding
      >
        <DataTable
          columns={printerCols}
          rows={printers}
          rowKey={(r) => String(r.id)}
          loading={loading}
          emptyTitle={t('لا توجد طابعات مضافة لهذا الفرع', 'No thermal printers registered for this branch')}
        />
      </Surface>

      <Surface
        title={t('سجل مهام الطباعة الحرارية', 'ESC/POS Print Job Audit Log')}
        subtitle={t('آخر 40 مهمة طباعة فواتير وتذاكر مطبخ وفتح الدرج', 'Latest 40 receipts, kitchen slips, test prints, and drawer kicks')}
        noPadding
      >
        <DataTable
          columns={jobCols}
          rows={jobs}
          rowKey={(j) => String(j.id)}
          loading={loading}
          emptyTitle={t('لم تُسجل مهام طباعة بعد', 'No print jobs recorded yet')}
        />
      </Surface>

      {/* Add / Edit Printer Dialog */}
      <Dialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        title={editing ? t('تعديل الطابعة الحرارية', 'Edit Thermal Printer') : t('إضافة طابعة حرارية جديدة', 'Add Thermal Printer')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button type="submit" form="prn-upsert-form" variant="primary" loading={submitting}>
              {t('حفظ الطابعة', 'Save Printer')}
            </Button>
          </>
        }
      >
        <form id="prn-upsert-form" className="prn-form-grid" onSubmit={(e) => void handleSavePrinter(e)}>
          <Input
            label={t('اسم الطابعة', 'Printer Name')}
            required
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={t('طابعة الكاشير الرئيسية', 'Main Counter Printer')}
          />

          <div className="prn-form-2">
            <Select
              label={t('دور الطابعة', 'Printer Role')}
              options={[
                { value: 'receipt', label: t('فواتير الكاشير (Receipt)', 'Receipt (POS)') },
                { value: 'kitchen', label: t('المطبخ (Kitchen)', 'Kitchen (KDS)') },
                { value: 'bar', label: t('البار (Bar)', 'Bar') },
                { value: 'both', label: t('فواتير + مطبخ (Both)', 'Both') },
              ]}
              value={role}
              onChange={(e) => setRole(e.target.value as PrinterRole)}
            />
            <Select
              label={t('طريقة الاتصال', 'Connection Type')}
              options={[
                { value: 'windows_spooler', label: t('طابعة ويندوز المدمجة (Windows Spooler)', 'Windows Spooler (Recommended)') },
                { value: 'network_tcp', label: 'TCP/IP LAN (Port 9100)' },
                { value: 'raw_device', label: 'USB / Serial Device Path' },
                { value: 'preview_only', label: t('معاينة / محاكاة فقط', 'Preview Only (Dry Run)') },
              ]}
              value={connType}
              onChange={(e) => {
                const nextConn = e.target.value as PrinterConnectionType;
                setConnType(nextConn);
                setPrintMode(
                  nextConn === 'windows_spooler' || nextConn === 'preview_only'
                    ? 'html_silent'
                    : 'escpos_raw',
                );
              }}
            />
          </div>

          <Select
            label={t('وضع الطباعة والتنسيق', 'Print Mode & Layout')}
            options={[
              {
                value: 'html_silent',
                label: t(
                  'طباعة HTML صامتة مدمجة (تصميم الفاتورة والمطبخ الكامل · بديل QZ Tray)',
                  'Embedded Silent HTML (Legacy Full Receipt & Kitchen Layout · No QZ Tray)',
                ),
              },
              {
                value: 'escpos_raw',
                label: t('أوامر ESC/POS خام (لطابعات TCP/9100 أو Raw USB)', 'Raw ESC/POS Bytes (TCP/9100 or Raw USB)'),
              },
            ]}
            value={printMode}
            onChange={(e) => setPrintMode(e.target.value as PrinterPrintMode)}
          />

          {connType !== 'preview_only' && (
            <Input
              label={
                connType === 'network_tcp'
                  ? t('عنوان IP والمنفذ', 'IP Address & Port')
                  : connType === 'windows_spooler'
                    ? t('اسم الطابعة في ويندوز', 'Windows Printer Queue Name')
                    : t('مسار منفذ الجهاز', 'Device Path')
              }
              mono
              required
              value={target}
              onChange={(e) => setTarget(e.target.value)}
              placeholder={
                connType === 'network_tcp'
                  ? '192.168.1.200:9100'
                  : connType === 'windows_spooler'
                    ? 'EPSON TM-T20III'
                    : '/dev/usb/lp0'
              }
            />
          )}

          <div className="prn-form-2">
            <Select
              label={t('عرض ورق الرول', 'Roll Paper Width')}
              options={[
                { value: '80', label: '80mm (48 columns)' },
                { value: '58', label: '58mm (32 columns)' },
              ]}
              value={paperWidth}
              onChange={(e) => setPaperWidth(e.target.value)}
            />
            <div className="prn-form-2">
              <Input
                label={t('النسخ', 'Copies')}
                mono
                value={copies}
                onChange={(e) => setCopies(e.target.value)}
              />
              {printMode === 'escpos_raw' && (
                <Input
                  label="Codepage"
                  mono
                  value={codepage}
                  onChange={(e) => setCodepage(e.target.value)}
                />
              )}
            </div>
          </div>

          <div className="prn-switch-grid">
            <Switch
              checked={autoCut}
              label={t('قص الورق تلقائياً', 'Auto Cut Paper')}
              onChange={setAutoCut}
            />
            <Switch
              checked={openDrawer}
              label={t('فتح درج النقدية مع الفاتورة', 'Kick Cash Drawer')}
              onChange={setOpenDrawer}
            />
            <Switch
              checked={autoPrint}
              label={t('طباعة تلقائية عند التحصيل', 'Auto Print on Pay')}
              onChange={setAutoPrint}
            />
            <Switch
              checked={isDefault}
              label={t('تعيين كطابعة افتراضية', 'Default Printer')}
              onChange={setIsDefault}
            />
            <Switch
              checked={isActive}
              label={t('مفعلة', 'Active')}
              onChange={setIsActive}
            />
          </div>
        </form>
      </Dialog>

      {/* Slip Preview Dialog */}
      <Dialog
        open={Boolean(previewDispatch)}
        onClose={() => setPreviewDispatch(null)}
        title={previewDispatch ? `${previewDispatch.printer_name} · ${previewDispatch.job.job_type}` : ''}
        footer={
          <Button variant="primary" onClick={() => setPreviewDispatch(null)}>
            {t('إغلاق', 'Close')}
          </Button>
        }
      >
        {previewDispatch && (
          <div>
            <div style={{ display: 'flex', gap: 8, marginBottom: 10, flexWrap: 'wrap' }}>
              <Badge tone={previewDispatch.dispatched_hardware ? 'good' : 'info'}>
                {previewDispatch.dispatched_hardware
                  ? t('تم الإرسال للعتاد', 'Hardware Dispatched')
                  : t('معاينة نصية', 'Preview Rendered')}
              </Badge>
              <Badge tone="neutral" mono>
                {previewDispatch.connection_type} · {previewDispatch.bytes_count} B
              </Badge>
            </div>
            {previewDispatch.preview_html ? (
              <div className="prn-html-frame-wrap">
                <iframe
                  title="Print Slip Preview"
                  className="prn-html-frame"
                  style={{ width: previewDispatch.preview_html.includes('size: 58mm') ? 240 : 320 }}
                  srcDoc={previewDispatch.preview_html}
                />
              </div>
            ) : (
              <pre className="prn-paper-preview">{previewDispatch.preview_text || '(Cash drawer pulse)'}</pre>
            )}
            <div className="prn-hex-box">ESC/POS Header Hex: {previewDispatch.escpos_hex_prefix}</div>
          </div>
        )}
      </Dialog>

      {/* Delete Confirm Dialog */}
      <Dialog
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        title={t('حذف الطابعة', 'Delete Printer')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={submitting} onClick={() => void handleDeletePrinter()}>
              {t('تأكيد الحذف', 'Confirm Delete')}
            </Button>
          </>
        }
      >
        <p style={{ margin: 0 }}>
          {deleteTarget &&
            t(
              `هل تريد حذف الطابعة "${deleteTarget.name}" من إعدادات الفرع؟`,
              `Remove printer "${deleteTarget.name}" from this branch?`,
            )}
        </p>
      </Dialog>
    </div>
  );
}
