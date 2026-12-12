import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from 'react';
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
  type DetectedSystemPrinter,
  type DriverPaperMetrics,
  type NodeInfoPayload,
  type PrintDispatchPayload,
  type PrintJobRecord,
  type PrinterConnectionType,
  type PrinterKind,
  type PrinterLayoutSettings,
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

const DEFAULT_LAYOUT_BY_KIND: Record<PrinterKind, PrinterLayoutSettings> = {
  thermal_58: {
    paper_width_mm: 58,
    printable_width_mm: 48,
    font_size_px: 10,
    font_weight: 600,
    border_width_pt: 0.75,
    margin_mm: 1,
    print_scale: 95,
    line_height_pct: 120,
  },
  thermal_80: {
    paper_width_mm: 80,
    printable_width_mm: 72,
    font_size_px: 11,
    font_weight: 600,
    border_width_pt: 1.0,
    margin_mm: 1,
    print_scale: 95,
    line_height_pct: 125,
  },
  a4_office: {
    paper_width_mm: 210,
    printable_width_mm: 76,
    font_size_px: 11,
    font_weight: 600,
    border_width_pt: 0.75,
    margin_mm: 6,
    print_scale: 100,
    line_height_pct: 125,
  },
  pdf_virtual: {
    paper_width_mm: 80,
    printable_width_mm: 74,
    font_size_px: 11,
    font_weight: 600,
    border_width_pt: 0.75,
    margin_mm: 2,
    print_scale: 100,
    line_height_pct: 125,
  },
};

function fmtUptime(seconds: number): string {
  const hrs = Math.floor(seconds / 3600);
  const mins = Math.floor((seconds % 3600) / 60);
  const secs = seconds % 60;
  return `${String(hrs).padStart(2, '0')}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}

function base64ToPdfBlobUrl(b64: string): string {
  const raw = window.atob(b64);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) {
    bytes[i] = raw.charCodeAt(i);
  }
  const blob = new Blob([bytes], { type: 'application/pdf' });
  return URL.createObjectURL(blob);
}

export function PrintersWorkspaceView({ branchId, userRole }: PrintersWorkspaceViewProps) {
  const { lang, t } = useI18n();
  const { pushToast } = useToast();

  const [nodeInfo, setNodeInfo] = useState<NodeInfoPayload | null>(null);
  const [printers, setPrinters] = useState<PrinterRecord[]>([]);
  const [jobs, setJobs] = useState<PrintJobRecord[]>([]);
  const [detectedPrinters, setDetectedPrinters] = useState<DetectedSystemPrinter[]>([]);
  const [loading, setLoading] = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [busyActionId, setBusyActionId] = useState<number | null>(null);
  const [drawerBusy, setDrawerBusy] = useState(false);
  const [showTechSection, setShowTechSection] = useState(false);

  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<PrinterRecord | null>(null);
  const [name, setName] = useState('');
  const [role, setRole] = useState<PrinterRole>('receipt');
  const [connType, setConnType] = useState<PrinterConnectionType>('windows_spooler');
  const [printMode, setPrintMode] = useState<PrinterPrintMode>('html_silent');
  const [target, setTarget] = useState('');
  const [copies, setCopies] = useState('1');
  const [codepage, setCodepage] = useState('0');
  const [autoCut, setAutoCut] = useState(true);
  const [openDrawer, setOpenDrawer] = useState(false);
  const [autoPrint, setAutoPrint] = useState(true);
  const [isDefault, setIsDefault] = useState(true);
  const [isActive, setIsActive] = useState(true);

  const [driverName, setDriverName] = useState('');
  const [printerKind, setPrinterKind] = useState<PrinterKind>('thermal_80');
  const [autoLayout, setAutoLayout] = useState(true);
  const [layout, setLayout] = useState<PrinterLayoutSettings>(DEFAULT_LAYOUT_BY_KIND.thermal_80);
  const [showAdvanced, setShowAdvanced] = useState(false);

  const [previewSampleType, setPreviewSampleType] = useState<'receipt' | 'kitchen'>('receipt');
  const [previewHtml, setPreviewHtml] = useState<string>('');
  const [pdfBlobUrl, setPdfBlobUrl] = useState<string | null>(null);
  const [previewEngine, setPreviewEngine] = useState<string>('html-fallback');
  const [liveDriverMetrics, setLiveDriverMetrics] = useState<DriverPaperMetrics | null>(null);
  const [appliedLayout, setAppliedLayout] = useState<PrinterLayoutSettings | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [testingFromModal, setTestingFromModal] = useState(false);
  const pdfUrlRef = useRef<string | null>(null);

  const [previewDispatch, setPreviewDispatch] = useState<PrintDispatchPayload | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<PrinterRecord | null>(null);

  const canManage = userRole === 'cashier';

  const scanSystemPrinters = useCallback(
    async (notify = false) => {
      if (!canManage) return;
      setDiscovering(true);
      try {
        const res = await apiClient.discoverSystemPrinters();
        setDetectedPrinters(res.detailed ?? []);
        if (notify) {
          if ((res.detailed ?? []).length === 0) {
            pushToast(
              t(`لم يُعثر على طابعات مثبتة على النظام (${res.platform})`, `No OS printers found (${res.platform})`),
              'warn',
            );
          } else {
            pushToast(
              t(`تم فحص ${res.detailed.length} طابعة وقراءة تعريفاتها تلقائياً`, `Scanned ${res.detailed.length} printer drivers`),
              'good',
            );
          }
        }
      } catch (err) {
        if (notify) {
          pushToast(err instanceof ApiError ? err.message : t('تعذر فحص الطابعات', 'Scan failed'), 'bad');
        }
      } finally {
        setDiscovering(false);
      }
    },
    [canManage, pushToast, t],
  );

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
      setError(
        err instanceof ApiError
          ? err.message
          : t('تعذر تحميل إعدادات الطابعات', 'Failed to load printer configuration'),
      );
    } finally {
      setLoading(false);
    }
  }, [branchId, t]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    void scanSystemPrinters(false);
  }, [scanSystemPrinters]);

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

  const selectedDetected = useMemo(
    () => detectedPrinters.find((d) => d.name === target.trim()) ?? null,
    [detectedPrinters, target],
  );

  useEffect(() => {
    return () => {
      if (pdfUrlRef.current) {
        URL.revokeObjectURL(pdfUrlRef.current);
        pdfUrlRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    if (!dialogOpen || !branchId) return;
    let active = true;
    const timer = window.setTimeout(async () => {
      setPreviewLoading(true);
      try {
        const res = await apiClient.previewPrinterLayout({
          branch_id: branchId,
          sample_type: previewSampleType,
          printer_name: connType === 'windows_spooler' && target.trim() ? target.trim() : undefined,
          auto_layout: autoLayout,
          printer_kind: printerKind,
          layout,
        });
        if (active) {
          setPreviewHtml(res.html);
          setPreviewEngine(res.preview_engine ?? 'html-fallback');
          setLiveDriverMetrics(res.driver_metrics ?? selectedDetected?.driver_metrics ?? null);
          setAppliedLayout(res.applied_layout ?? null);
          if (res.pdf_base64) {
            const nextUrl = base64ToPdfBlobUrl(res.pdf_base64);
            if (pdfUrlRef.current) {
              URL.revokeObjectURL(pdfUrlRef.current);
            }
            pdfUrlRef.current = nextUrl;
            setPdfBlobUrl(nextUrl);
          } else {
            if (pdfUrlRef.current) {
              URL.revokeObjectURL(pdfUrlRef.current);
              pdfUrlRef.current = null;
            }
            setPdfBlobUrl(null);
          }
        }
      } catch {
        // Keep last preview rendered on transient error
      } finally {
        if (active) {
          setPreviewLoading(false);
        }
      }
    }, 180);

    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [dialogOpen, branchId, previewSampleType, layout, target, connType, autoLayout, printerKind, selectedDetected]);

  function applyDetectedProfile(det: DetectedSystemPrinter, targetRole: PrinterRole) {
    setTarget(det.name);
    setDriverName(det.driver_name);
    setPrinterKind(det.printer_kind);
    setLayout({ ...det.recommended_layout });
    setAutoCut(det.recommended_auto_cut);
    setOpenDrawer(targetRole === 'receipt' || targetRole === 'both' ? det.recommended_open_drawer : false);
  }

  function openQuickSetupFromDetected(det: DetectedSystemPrinter, chosenRole: PrinterRole) {
    setEditing(null);
    const defaultLabel =
      chosenRole === 'receipt'
        ? t(`طابعة الكاشير - ${det.name}`, `Cashier - ${det.name}`)
        : chosenRole === 'kitchen'
          ? t(`طابعة المطبخ - ${det.name}`, `Kitchen - ${det.name}`)
          : det.name;
    setName(defaultLabel);
    setRole(chosenRole);
    setPreviewSampleType(chosenRole === 'kitchen' || chosenRole === 'bar' ? 'kitchen' : 'receipt');
    setConnType('windows_spooler');
    setPrintMode('html_silent');
    setCopies('1');
    setCodepage('0');
    setAutoPrint(true);
    setIsDefault(true);
    setIsActive(true);
    setAutoLayout(true);
    setShowAdvanced(false);
    applyDetectedProfile(det, chosenRole);
    setDialogOpen(true);
  }

  function openModal(item: PrinterRecord | null) {
    setEditing(item);
    setShowAdvanced(false);
    if (item) {
      setName(item.name);
      setRole(item.role);
      setPreviewSampleType(item.role === 'kitchen' || item.role === 'bar' ? 'kitchen' : 'receipt');
      setConnType(item.connection_type);
      setPrintMode(item.print_mode ?? 'html_silent');
      setTarget(item.target);
      setCopies(String(item.copies));
      setCodepage(String(item.codepage));
      setAutoCut(item.auto_cut);
      setOpenDrawer(item.open_cash_drawer);
      setAutoPrint(item.auto_print);
      setIsDefault(item.is_default);
      setIsActive(item.is_active);
      setDriverName(item.driver_name ?? '');
      const kind: PrinterKind =
        item.printer_kind ?? (item.paper_width_mm <= 58 ? 'thermal_58' : item.paper_width_mm >= 200 ? 'a4_office' : 'thermal_80');
      setPrinterKind(kind);
      setAutoLayout(item.auto_layout ?? true);
      setLayout({
        paper_width_mm: item.paper_width_mm || 80,
        printable_width_mm: item.printable_width_mm || 72,
        font_size_px: item.font_size_px || 11,
        font_weight: item.font_weight || 600,
        border_width_pt: item.border_width_pt || 1.0,
        margin_mm: item.margin_mm ?? 1,
        print_scale: item.print_scale || 95,
        line_height_pct: item.line_height_pct || 125,
      });
    } else if (detectedPrinters.length > 0) {
      openQuickSetupFromDetected(detectedPrinters[0], 'receipt');
      return;
    } else {
      setName('');
      setRole('receipt');
      setPreviewSampleType('receipt');
      setConnType('windows_spooler');
      setPrintMode('html_silent');
      setTarget('');
      setCopies('1');
      setCodepage('0');
      setAutoCut(true);
      setOpenDrawer(true);
      setAutoPrint(true);
      setIsDefault(true);
      setIsActive(true);
      setDriverName('');
      setPrinterKind('thermal_80');
      setAutoLayout(true);
      setLayout({ ...DEFAULT_LAYOUT_BY_KIND.thermal_80 });
    }
    setDialogOpen(true);
  }

  function handleRestoreAutoLayout() {
    setAutoLayout(true);
    if (selectedDetected) {
      applyDetectedProfile(selectedDetected, role);
    } else {
      setLayout({ ...DEFAULT_LAYOUT_BY_KIND[printerKind] });
    }
    pushToast(t('تمت استعادة الضبط التلقائي حسب تعريف الطابعة', 'Restored smart driver calibration'), 'good');
  }

  function buildUpsertPayload() {
    if (!branchId) return null;
    const effective = autoLayout && appliedLayout ? appliedLayout : layout;
    return {
      branch_id: branchId,
      name: name.trim(),
      role,
      connection_type: connType,
      print_mode: printMode,
      target: connType === 'preview_only' ? '' : target.trim(),
      paper_width_mm: effective.paper_width_mm,
      copies: Number(copies) || 1,
      auto_cut: autoCut,
      open_cash_drawer: openDrawer,
      auto_print: autoPrint,
      is_default: isDefault,
      is_active: isActive,
      codepage: Number(codepage) || 0,
      driver_name: driverName.trim(),
      printer_kind: printerKind,
      auto_layout: autoLayout,
      printable_width_mm: effective.printable_width_mm,
      font_size_px: effective.font_size_px,
      font_weight: effective.font_weight,
      border_width_pt: effective.border_width_pt,
      margin_mm: effective.margin_mm,
      print_scale: effective.print_scale,
      line_height_pct: effective.line_height_pct,
    };
  }

  async function handleSavePrinter(e: FormEvent) {
    e.preventDefault();
    const payload = buildUpsertPayload();
    if (!payload) return;
    setSubmitting(true);
    try {
      if (editing) {
        await apiClient.updatePrinter(editing.id, payload);
        pushToast(t('تم حفظ تعديلات الطابعة والمقاسات', 'Printer & layout updated'), 'good');
      } else {
        await apiClient.createPrinter(payload);
        pushToast(t('تمت إضافة الطابعة بنجاح', 'Printer added successfully'), 'good');
      }
      setDialogOpen(false);
      await loadAll();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الطابعة', 'Failed to save printer'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleSaveAndTestPrinter() {
    const payload = buildUpsertPayload();
    if (!payload || !branchId) return;
    if (!payload.name) {
      pushToast(t('أدخل اسم الطابعة أولاً', 'Enter a printer name first'), 'warn');
      return;
    }
    setTestingFromModal(true);
    try {
      const saved = editing
        ? await apiClient.updatePrinter(editing.id, payload)
        : await apiClient.createPrinter(payload);
      setEditing(saved);
      const res = await apiClient.testPrinter(saved.id, { branch_id: branchId });
      setPreviewDispatch(res);
      pushToast(
        res.dispatched_hardware
          ? t(`تم الحفظ وإرسال ورقة اختبار إلى ${saved.name}`, `Saved & sent test print to ${saved.name}`)
          : t(`تم الحفظ ومعاينة ورقة الاختبار (${saved.name})`, `Saved & rendered test slip (${saved.name})`),
        'good',
      );
      await loadAll();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر الحفظ أو اختبار الطباعة', 'Save & test print failed'), 'bad');
    } finally {
      setTestingFromModal(false);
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
          ? t(`تمت طباعة ورقة اختبار على ${printer.name}`, `Sent calibration slip to ${printer.name}`)
          : t(`تمت معاينة ورقة الاختبار (${printer.name})`, `Previewed calibration slip (${printer.name})`),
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
      pushToast(t('تم إرسال أمر فتح درج النقدية', 'Cash drawer pulse sent'), 'good');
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

  function roleLabel(r: PrinterRole): string {
    switch (r) {
      case 'receipt':
        return t('فواتير الكاشير', 'Cashier Receipts');
      case 'kitchen':
        return t('المطبخ والباريستا', 'Kitchen / Barista');
      case 'bar':
        return t('البار', 'Bar');
      case 'both':
        return t('فواتير + مطبخ', 'Receipts & Kitchen');
    }
  }

  const printerCols: TableColumn<PrinterRecord>[] = [
    {
      key: 'name',
      header: t('الطابعة', 'Printer'),
      render: (row) => (
        <div>
          <strong>{row.name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {row.target || t('معاينة على الشاشة فقط', 'Screen Preview Only')}
            {row.driver_name ? ` · ${row.driver_name}` : ''}
          </div>
        </div>
      ),
    },
    {
      key: 'role',
      header: t('الوظيفة', 'Use For'),
      render: (row) => (
        <Badge tone={row.role === 'receipt' ? 'accent' : row.role === 'kitchen' ? 'warn' : 'info'}>
          {roleLabel(row.role)}
        </Badge>
      ),
    },
    {
      key: 'layout',
      header: t('المقاس والخط', 'Size & Calibration'),
      render: (row) => (
        <div style={{ display: 'grid', gap: 4 }}>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
            <Badge tone={row.auto_layout ? 'good' : 'accent'}>
              {row.auto_layout ? t('تلقائي ذكي', 'Smart Auto') : t('مخصص يدوياً', 'Manual')}
            </Badge>
            <span className="ids-mono" style={{ fontSize: 12 }}>
              {row.paper_width_mm === 210 ? 'A4' : `${row.paper_width_mm}mm`} ({row.printable_width_mm}mm)
            </span>
          </div>
          <div className="ids-muted ids-mono" style={{ fontSize: 11.5 }}>
            {t('خط', 'Font')} {row.font_size_px}px · {t('سمك', 'W')} {row.font_weight} · {row.print_scale}%
          </div>
        </div>
      ),
    },
    {
      key: 'flags',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          {row.is_default && <Badge tone="good">{t('افتراضية', 'Default')}</Badge>}
          {!row.is_active && <Badge tone="bad">{t('معطلة', 'Disabled')}</Badge>}
          {row.open_cash_drawer && <Badge tone="neutral">{t('تفتح الدرج', 'Drawer')}</Badge>}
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
                {t('ضبط المقاس والتعديل', 'Adjust Size & Edit')}
              </Button>
              <Button size="compact" variant="danger" onClick={() => setDeleteTarget(row)}>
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
      header: t('النوع', 'Type'),
      render: (row) => <Badge tone="neutral" mono>{row.job_type}</Badge>,
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge tone={row.status === 'sent' ? 'good' : row.status === 'previewed' ? 'info' : 'bad'}>
          {row.status}
        </Badge>
      ),
    },
    {
      key: 'error',
      header: t('التفاصيل', 'Notes'),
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
          <div className="ids-eyebrow">
            {t('الطباعة الصامتة المدمجة · تعريف تلقائي ذكي وتحكم يدوي', 'SMART DRIVER PROFILING & SILENT PRINTING')}
          </div>
          <h1>{t('إعدادات الطابعات ومقاسات الفواتير', 'Printers & Receipt Calibration')}</h1>
        </div>

        <div className="prn-head-actions">
          <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'neutral'}>
            {wsState === 'live' ? t('متصل لحظياً', 'Live Sync') : wsState}
          </Badge>
          <Button
            size="compact"
            variant="secondary"
            icon="key"
            loading={drawerBusy}
            disabled={!branchId}
            onClick={() => void handleOpenDrawer()}
          >
            {t('فتح درج النقدية', 'Open Drawer')}
          </Button>
          {canManage && (
            <Button
              size="compact"
              variant="secondary"
              icon="refresh"
              loading={discovering}
              onClick={() => void scanSystemPrinters(true)}
            >
              {t('فحص الطابعات المتصلة', 'Refresh Printers')}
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

      {!branchId && (
        <Alert tone="warn">
          {t('اختر فرعاً محدداً من الشريط العلوي لعرض وإدارة طابعات الفرع.', 'Select a branch from the top bar to manage its printers.')}
        </Alert>
      )}

      {canManage && detectedPrinters.length > 0 && (
        <Surface
          title={t('الطابعات المكتشفة على جهازك (معايرة تلقائية عبر التعريف)', 'Connected Device Printers (Auto-Calibrated via Driver)')}
          subtitle={t(
            'تعرّف النظام تلقائياً على نوع كل طابعة ومقاسها الأمثل من تعريف ويندوز — اضغط زر الاستخدام لإضافتها فوراً.',
            'Each printer driver was analyzed automatically — click one button to register it with calibrated sizing.',
          )}
        >
          <div className="prn-detected-grid">
            {detectedPrinters.map((det) => (
              <div key={det.name} className="prn-detected-card">
                <div className="prn-detected-top">
                  <div>
                    <div className="prn-detected-name">{det.name}</div>
                    <div className="prn-detected-driver">
                      {det.driver_name || t('تعريف قياسي', 'Standard Driver')}
                      {det.driver_paper_size ? ` · ${det.driver_paper_size}` : ''}
                    </div>
                  </div>
                  <Badge tone={det.printer_kind.startsWith('thermal') ? 'good' : det.printer_kind === 'a4_office' ? 'info' : 'neutral'}>
                    {lang === 'ar' ? det.detected_label_ar : det.detected_label_en}
                  </Badge>
                </div>

                <div className="prn-detected-reason">
                  {lang === 'ar' ? det.detection_reason_ar : det.detection_reason_en}
                </div>

                {(lang === 'ar' ? det.driver_warning_ar : det.driver_warning_en) && (
                  <Alert tone="warn">
                    {lang === 'ar' ? det.driver_warning_ar : det.driver_warning_en}
                  </Alert>
                )}

                <div className="prn-spec-pills">
                  <span className="prn-spec-pill">
                    {t('ورق', 'Paper')}: {det.recommended_layout.paper_width_mm === 210 ? 'A4' : `${det.recommended_layout.paper_width_mm}mm`}
                  </span>
                  <span className="prn-spec-pill">
                    {t('منطقة الطباعة', 'Printable')}: {det.recommended_layout.printable_width_mm}mm
                  </span>
                  <span className="prn-spec-pill">
                    {t('خط', 'Font')}: {det.recommended_layout.font_size_px}px / {det.recommended_layout.font_weight}
                  </span>
                  <span className="prn-spec-pill">
                    {t('حجم', 'Scale')}: {det.recommended_layout.print_scale}%
                  </span>
                  {det.driver_metrics && (
                    <span className="prn-spec-pill">
                      {det.driver_metrics.dpi_x} DPI
                    </span>
                  )}
                </div>

                <div className="prn-detected-actions">
                  <Button
                    size="compact"
                    variant="primary"
                    disabled={!branchId}
                    onClick={() => openQuickSetupFromDetected(det, 'receipt')}
                  >
                    {t('استخدام للكاشير', 'Use for Cashier')}
                  </Button>
                  <Button
                    size="compact"
                    variant="secondary"
                    disabled={!branchId}
                    onClick={() => openQuickSetupFromDetected(det, 'kitchen')}
                  >
                    {t('استخدام للمطبخ', 'Use for Kitchen')}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        </Surface>
      )}

      <Surface
        title={t('طابعات الفرع المفعلة', 'Registered Branch Printers')}
        subtitle={t(
          'يمكنك اختبار الطباعة أو تعديل حجم الورق والخط والسمك يدوياً مع معاينة مباشرة لأي طابعة.',
          'Test print or customize exact paper size, font, thickness, and scaling with live preview.',
        )}
        noPadding
      >
        <DataTable
          columns={printerCols}
          rows={printers}
          rowKey={(r) => String(r.id)}
          loading={loading}
          emptyTitle={t('لا توجد طابعات مضافة بعد — اختر طابعة من القائمة المكتشفة أعلاه', 'No printers added yet — pick a connected printer above')}
        />
      </Surface>

      <div style={{ display: 'flex', justifyContent: 'flex-start' }}>
        <Button
          size="compact"
          variant="secondary"
          onClick={() => setShowTechSection((prev) => !prev)}
        >
          {showTechSection
            ? t('إخفاء تفاصيل الشبكة المحلية وسجل الطباعة', 'Hide LAN Diagnostics & Print Log')
            : t('إظهار تفاصيل الشبكة المحلية وسجل الطباعة', 'Show LAN Diagnostics & Print Log')}
        </Button>
      </div>

      {showTechSection && (
        <>
          {nodeInfo && (
            <Surface
              title={t('معلومات الجهاز الرئيسي وروابط الأجهزة الفرعية (LAN)', 'Master Node & LAN Tablet Access')}
              subtitle={t('استخدم أحد الروابط التالية لربط أجهزة النادل والباريستا على نفس الواي فاي', 'Use any URL below to connect waiter and barista devices on the same Wi-Fi')}
            >
              <div className="prn-node-grid">
                <StatCard
                  label={t('الإصدار', 'Version')}
                  value={<span className="ids-num">{nodeInfo.version}</span>}
                  hint={`${nodeInfo.node_mode} · ${nodeInfo.platform}`}
                  icon="shield"
                  tone="accent"
                />
                <StatCard
                  label={t('منفذ الشبكة', 'LAN Port')}
                  value={<span className="ids-mono">{`${nodeInfo.bind_host}:${nodeInfo.bind_port}`}</span>}
                  hint={t(`وقت التشغيل ${fmtUptime(nodeInfo.uptime_seconds)}`, `Uptime ${fmtUptime(nodeInfo.uptime_seconds)}`)}
                  icon="globe"
                  tone="info"
                />
                <StatCard
                  label={t('محرك الطباعة الصامت', 'Silent Print Engine')}
                  value={
                    nodeInfo.html_print_available
                      ? t('مدمج ونشط', 'Embedded & Active')
                      : t('خادم LAN فقط', 'LAN Server Only')
                  }
                  hint={
                    nodeInfo.html_print_available
                      ? t('يطبع مباشرة بدون QZ Tray', 'Prints silently without QZ Tray')
                      : t('شغّل InjezlyCafe.exe على جهاز الكاشير', 'Run InjezlyCafe.exe on the cashier PC')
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
            </Surface>
          )}

          <Surface
            title={t('سجل مهام الطباعة الأخير', 'Recent Print Jobs')}
            subtitle={t('آخر 40 عملية طباعة فواتير وتذاكر مطبخ واختبار', 'Latest 40 receipts, kitchen slips, and calibration tests')}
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
        </>
      )}

      {/* Wide Setup & Live Calibration Dialog */}
      <Dialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        className="prn-dialog-wide"
        title={editing ? t('ضبط مقاس وإعدادات الطابعة', 'Calibrate & Edit Printer') : t('إعداد طابعة جديدة بضبط تلقائي ذكي', 'Add Printer with Smart Calibration')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              type="button"
              variant="secondary"
              icon="printer"
              loading={testingFromModal}
              disabled={submitting}
              onClick={() => void handleSaveAndTestPrinter()}
            >
              {t('حفظ واختبار الطباعة', 'Save & Test Print')}
            </Button>
            <Button type="submit" form="prn-upsert-form" variant="primary" loading={submitting} disabled={testingFromModal}>
              {t('حفظ الإعدادات', 'Save Printer')}
            </Button>
          </>
        }
      >
        <div className="prn-modal-split">
          <form id="prn-upsert-form" className="prn-form-grid" onSubmit={(e) => void handleSavePrinter(e)}>
            {connType === 'windows_spooler' && detectedPrinters.length > 0 ? (
              <Select
                label={t('اختر الطابعة المتصلة بجهازك', 'Select Connected Windows Printer')}
                value={target}
                options={[
                  ...(detectedPrinters.some((d) => d.name === target) || !target
                    ? []
                    : [{ value: target, label: `${target} (${t('محفوظة مسبقاً', 'Saved')})` }]),
                  ...detectedPrinters.map((d) => ({
                    value: d.name,
                    label: `${d.name} — ${lang === 'ar' ? d.detected_label_ar : d.detected_label_en}`,
                  })),
                ]}
                onChange={(e) => {
                  const chosen = e.target.value;
                  setTarget(chosen);
                  const det = detectedPrinters.find((d) => d.name === chosen);
                  if (det) {
                    setDriverName(det.driver_name);
                    if (autoLayout) {
                      applyDetectedProfile(det, role);
                    }
                  }
                }}
              />
            ) : (
              connType !== 'preview_only' && (
                <Input
                  label={
                    connType === 'network_tcp'
                      ? t('عنوان IP والمنفذ للطابعة الشبكية', 'Network Printer IP:Port')
                      : connType === 'windows_spooler'
                        ? t('اسم الطابعة في ويندوز', 'Windows Printer Name')
                        : t('مسار منفذ الجهاز', 'USB / Serial Device Path')
                  }
                  mono
                  required
                  value={target}
                  onChange={(e) => setTarget(e.target.value)}
                  placeholder={connType === 'network_tcp' ? '192.168.1.200:9100' : 'EPSON TM-T20III'}
                />
              )
            )}

            <div>
              <div style={{ fontSize: 12.5, fontWeight: 600, marginBottom: 6 }}>
                {t('هذه الطابعة مخصصة لـ:', 'Print Role:')}
              </div>
              <div className="prn-segmented">
                {(
                  [
                    { id: 'receipt', ar: 'فواتير الكاشير', en: 'Cashier Receipts' },
                    { id: 'kitchen', ar: 'بون المطبخ والباريستا', en: 'Kitchen / Barista' },
                    { id: 'both', ar: 'الفواتير والمطبخ معاً', en: 'Both' },
                  ] as const
                ).map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className={`prn-seg-btn${role === item.id ? ' is-active' : ''}`}
                    onClick={() => {
                      setRole(item.id);
                      setPreviewSampleType(item.id === 'kitchen' ? 'kitchen' : 'receipt');
                    }}
                  >
                    {lang === 'ar' ? item.ar : item.en}
                  </button>
                ))}
              </div>
            </div>

            <div className="prn-form-2">
              <Input
                label={t('اسم الطابعة بالنظام', 'Display Name')}
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t('طابعة الكاشير الرئيسية', 'Main Cashier Printer')}
              />
              <Input
                label={t('عدد النسخ', 'Copies')}
                mono
                value={copies}
                onChange={(e) => setCopies(e.target.value)}
              />
            </div>

            {/* Smart Auto vs Manual Layout Calibration */}
            <div className="prn-layout-box">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                <strong style={{ fontSize: 13.5 }}>
                  {t('ضبط المقاس والخط والسمك', 'Size, Font & Thickness Calibration')}
                </strong>
                <div className="prn-segmented" style={{ minWidth: 230 }}>
                  <button
                    type="button"
                    className={`prn-seg-btn${autoLayout ? ' is-active' : ''}`}
                    onClick={handleRestoreAutoLayout}
                  >
                    {t('تلقائي ذكي', 'Smart Auto')}
                  </button>
                  <button
                    type="button"
                    className={`prn-seg-btn${!autoLayout ? ' is-active' : ''}`}
                    onClick={() => setAutoLayout(false)}
                  >
                    {t('تحكم يدوي', 'Manual Control')}
                  </button>
                </div>
              </div>

              {selectedDetected && (lang === 'ar' ? selectedDetected.driver_warning_ar : selectedDetected.driver_warning_en) && (
                <Alert tone="warn">
                  {lang === 'ar' ? selectedDetected.driver_warning_ar : selectedDetected.driver_warning_en}
                </Alert>
              )}

              {autoLayout ? (
                <div style={{ display: 'grid', gap: 8 }}>
                  <Alert tone="info">
                    {selectedDetected
                      ? lang === 'ar'
                        ? `${selectedDetected.detected_label_ar}: ${selectedDetected.detection_reason_ar}`
                        : `${selectedDetected.detected_label_en}: ${selectedDetected.detection_reason_en}`
                      : t(
                          'يتم استخدام الضبط التلقائي المحسوب مباشرة من أبعاد تعريف الطابعة الفعلي.',
                          'Calibrated dynamically from live OS printer driver geometry.',
                        )}
                  </Alert>
                  <div className="prn-spec-pills">
                    {(() => {
                      const shown = appliedLayout ?? layout;
                      return (
                        <>
                          <span className="prn-spec-pill">
                            {t('الورق', 'Paper')}: {shown.paper_width_mm === 210 ? 'A4' : `${shown.paper_width_mm}mm`}
                          </span>
                          <span className="prn-spec-pill">
                            {t('عرض الطباعة', 'Printable')}: {shown.printable_width_mm}mm
                          </span>
                          <span className="prn-spec-pill">
                            {t('الخط', 'Font')}: {shown.font_size_px}px
                          </span>
                          <span className="prn-spec-pill">
                            {t('السمك', 'Weight')}: {shown.font_weight}
                          </span>
                          <span className="prn-spec-pill">
                            {t('الحدود', 'Border')}: {shown.border_width_pt}pt
                          </span>
                          <span className="prn-spec-pill">
                            {t('التكبير', 'Scale')}: {shown.print_scale}%
                          </span>
                        </>
                      );
                    })()}
                  </div>
                  <div>
                    <Button size="compact" variant="secondary" onClick={() => setAutoLayout(false)}>
                      {t('تخصيص كل المقاسات يدوياً', 'Customize All Settings Manually')}
                    </Button>
                  </div>
                </div>
              ) : (
                <div style={{ display: 'grid', gap: 12 }}>
                  <div>
                    <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6 }}>
                      {t('نوع وحجم الورق', 'Paper Type & Roll Width')}
                    </div>
                    <div className="prn-segmented">
                      {[
                        { kind: 'thermal_58' as const, width: 58, ar: 'رول 58 مم', en: '58mm Roll' },
                        ...(liveDriverMetrics &&
                        Math.round(liveDriverMetrics.physical_width_mm) >= 40 &&
                        Math.round(liveDriverMetrics.physical_width_mm) <= 120 &&
                        ![58, 80, 210].includes(Math.round(liveDriverMetrics.physical_width_mm))
                          ? [
                              {
                                kind: (Math.round(liveDriverMetrics.physical_width_mm) <= 62
                                  ? 'thermal_58'
                                  : 'thermal_80') as PrinterKind,
                                width: Math.round(liveDriverMetrics.physical_width_mm),
                                ar: `درايفر ${Math.round(liveDriverMetrics.physical_width_mm)} مم`,
                                en: `Driver ${Math.round(liveDriverMetrics.physical_width_mm)}mm`,
                              },
                            ]
                          : []),
                        { kind: 'thermal_80' as const, width: 80, ar: 'رول 80 مم', en: '80mm Roll' },
                        { kind: 'a4_office' as const, width: 210, ar: 'ورق مكتبي A4', en: 'A4 Sheet' },
                      ].map((preset) => (
                        <button
                          key={`${preset.kind}-${preset.width}`}
                          type="button"
                          className={`prn-seg-btn${layout.paper_width_mm === preset.width ? ' is-active' : ''}`}
                          onClick={() => {
                            setPrinterKind(preset.kind);
                            setLayout((prev) => ({
                              ...prev,
                              paper_width_mm: preset.width,
                              printable_width_mm:
                                preset.width <= 58
                                  ? Math.min(prev.printable_width_mm, 54)
                                  : preset.width < 200
                                    ? Math.min(Math.max(prev.printable_width_mm, 50), preset.width - 2)
                                    : Math.max(prev.printable_width_mm, 76),
                            }));
                          }}
                        >
                          {lang === 'ar' ? preset.ar : preset.en}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="prn-slider-grid">
                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('عرض الورقة الإجمالي', 'Paper Roll Width')}</span>
                        <strong>{layout.paper_width_mm} mm</strong>
                      </span>
                      <input
                        type="range"
                        min={40}
                        max={250}
                        step={1}
                        value={layout.paper_width_mm}
                        onChange={(e) => {
                          const pw = Number(e.target.value);
                          setLayout((prev) => ({
                            ...prev,
                            paper_width_mm: pw,
                            printable_width_mm: Math.min(prev.printable_width_mm, pw),
                          }));
                        }}
                      />
                    </label>
                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('عرض الطباعة الفعلي', 'Printable Width')}</span>
                        <strong>{layout.printable_width_mm} mm</strong>
                      </span>
                      <input
                        type="range"
                        min={35}
                        max={layout.paper_width_mm}
                        step={1}
                        value={Math.min(layout.printable_width_mm, layout.paper_width_mm)}
                        onChange={(e) =>
                          setLayout((prev) => ({ ...prev, printable_width_mm: Number(e.target.value) }))
                        }
                      />
                    </label>

                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('حجم الخط', 'Font Size')}</span>
                        <strong>{layout.font_size_px} px</strong>
                      </span>
                      <input
                        type="range"
                        min={7}
                        max={20}
                        step={1}
                        value={layout.font_size_px}
                        onChange={(e) =>
                          setLayout((prev) => ({ ...prev, font_size_px: Number(e.target.value) }))
                        }
                      />
                    </label>

                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('سمك الخط', 'Font Weight')}</span>
                        <strong>{layout.font_weight}</strong>
                      </span>
                      <input
                        type="range"
                        min={400}
                        max={900}
                        step={100}
                        value={layout.font_weight}
                        onChange={(e) =>
                          setLayout((prev) => ({ ...prev, font_weight: Number(e.target.value) }))
                        }
                      />
                    </label>

                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('سمك حدود الجدول', 'Border Thickness')}</span>
                        <strong>{layout.border_width_pt.toFixed(2)} pt</strong>
                      </span>
                      <input
                        type="range"
                        min={0.25}
                        max={2.5}
                        step={0.25}
                        value={layout.border_width_pt}
                        onChange={(e) =>
                          setLayout((prev) => ({ ...prev, border_width_pt: Number(e.target.value) }))
                        }
                      />
                    </label>

                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('نسبة حجم الطباعة', 'Print Scale')}</span>
                        <strong>{layout.print_scale}%</strong>
                      </span>
                      <input
                        type="range"
                        min={50}
                        max={150}
                        step={5}
                        value={layout.print_scale}
                        onChange={(e) =>
                          setLayout((prev) => ({ ...prev, print_scale: Number(e.target.value) }))
                        }
                      />
                    </label>

                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('الهوامش الجانبية', 'Margins')}</span>
                        <strong>{layout.margin_mm} mm</strong>
                      </span>
                      <input
                        type="range"
                        min={0}
                        max={15}
                        step={1}
                        value={layout.margin_mm}
                        onChange={(e) =>
                          setLayout((prev) => ({ ...prev, margin_mm: Number(e.target.value) }))
                        }
                      />
                    </label>

                    <label className="prn-slider-field">
                      <span className="prn-slider-head">
                        <span>{t('تباعد الأسطر', 'Line Height')}</span>
                        <strong>{layout.line_height_pct}%</strong>
                      </span>
                      <input
                        type="range"
                        min={100}
                        max={180}
                        step={5}
                        value={layout.line_height_pct}
                        onChange={(e) =>
                          setLayout((prev) => ({ ...prev, line_height_pct: Number(e.target.value) }))
                        }
                      />
                    </label>
                  </div>
                </div>
              )}
            </div>

            <div className="prn-switch-grid">
              <Switch checked={autoPrint} label={t('طباعة تلقائية', 'Auto Print')} onChange={setAutoPrint} />
              <Switch checked={openDrawer} label={t('فتح درج النقدية', 'Open Cash Drawer')} onChange={setOpenDrawer} />
              <Switch checked={autoCut} label={t('قص الورق تلقائياً', 'Auto Cut')} onChange={setAutoCut} />
              <Switch checked={isDefault} label={t('طابعة افتراضية', 'Default Printer')} onChange={setIsDefault} />
              <Switch checked={isActive} label={t('مفعلة', 'Active')} onChange={setIsActive} />
            </div>

            <div>
              <Button
                type="button"
                size="compact"
                variant="ghost"
                onClick={() => setShowAdvanced((prev) => !prev)}
              >
                {showAdvanced
                  ? t('إخفاء الخيارات المتقدمة (شبكة TCP / ESC/POS)', 'Hide Advanced Settings')
                  : t('خيارات متقدمة (لطابعات الشبكة TCP/9100 أو USB الخام فقط)', 'Advanced Options (TCP/9100 or Raw USB)')}
              </Button>
            </div>

            {showAdvanced && (
              <div className="prn-layout-box">
                <div className="prn-form-2">
                  <Select
                    label={t('طريقة الاتصال', 'Connection Type')}
                    options={[
                      { value: 'windows_spooler', label: t('طابعة ويندوز (الموصى به)', 'Windows Printer (Recommended)') },
                      { value: 'network_tcp', label: 'TCP/IP LAN (Port 9100)' },
                      { value: 'raw_device', label: 'USB / Serial Path' },
                      { value: 'preview_only', label: t('معاينة فقط (بدون طباعة)', 'Preview Only') },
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
                  <Select
                    label={t('محرك الطباعة', 'Print Engine')}
                    options={[
                      { value: 'html_silent', label: t('تصميم عربي كامل صامت (WebView2)', 'Silent Arabic HTML (Recommended)') },
                      { value: 'escpos_raw', label: 'ESC/POS Raw Bytes' },
                    ]}
                    value={printMode}
                    onChange={(e) => setPrintMode(e.target.value as PrinterPrintMode)}
                  />
                </div>
                {printMode === 'escpos_raw' && (
                  <Input
                    label="Codepage"
                    mono
                    value={codepage}
                    onChange={(e) => setCodepage(e.target.value)}
                  />
                )}
              </div>
            )}
          </form>

          {/* Right Column: Live Receipt / Kitchen Ticket Preview */}
          <aside className="prn-preview-pane">
            <div className="prn-preview-head">
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                <strong style={{ fontSize: 13.5 }}>{t('معاينة فورية لشكل الورقة', 'Live Paper Preview')}</strong>
                <Badge tone={previewEngine === 'webview2-driver-pdf' && pdfBlobUrl ? 'good' : 'neutral'}>
                  {previewEngine === 'webview2-driver-pdf' && pdfBlobUrl
                    ? t('WYSIWYG مطابق 100% للدرايفر', '100% Driver-Exact PDF')
                    : t('معاينة HTML تقريبية', 'HTML Fallback')}
                </Badge>
              </div>
              <div className="prn-segmented" style={{ width: 'auto' }}>
                <button
                  type="button"
                  className={`prn-seg-btn${previewSampleType === 'receipt' ? ' is-active' : ''}`}
                  style={{ padding: '5px 10px', fontSize: 12 }}
                  onClick={() => setPreviewSampleType('receipt')}
                >
                  {t('فاتورة زبون', 'Receipt')}
                </button>
                <button
                  type="button"
                  className={`prn-seg-btn${previewSampleType === 'kitchen' ? ' is-active' : ''}`}
                  style={{ padding: '5px 10px', fontSize: 12 }}
                  onClick={() => setPreviewSampleType('kitchen')}
                >
                  {t('بون مطبخ', 'Kitchen')}
                </button>
              </div>
            </div>

            {liveDriverMetrics && (
              <div className="prn-driver-strip">
                <span>
                  {t('ورقة الدرايفر', 'Driver Sheet')}:{' '}
                  <strong>
                    {liveDriverMetrics.physical_width_mm.toFixed(1)}×{liveDriverMetrics.physical_height_mm.toFixed(0)}mm
                  </strong>
                </span>
                <span>
                  {t('القابل للطباعة', 'Printable')}:{' '}
                  <strong>{liveDriverMetrics.printable_width_mm.toFixed(1)}mm</strong>
                </span>
                <span>
                  {t('دقة', 'DPI')}: <strong>{liveDriverMetrics.dpi_x}</strong>
                </span>
                <span>
                  {t('هامش العتاد', 'HW Offset')}:{' '}
                  <strong>
                    L {liveDriverMetrics.offset_x_mm.toFixed(1)} / R {liveDriverMetrics.right_offset_mm.toFixed(1)}mm
                  </strong>
                </span>
              </div>
            )}

            <div className="prn-html-frame-wrap">
              {previewEngine === 'webview2-driver-pdf' && pdfBlobUrl ? (
                <iframe
                  title="Live WYSIWYG Driver PDF Preview"
                  className="prn-pdf-frame"
                  src={`${pdfBlobUrl}#toolbar=0&navpanes=0&view=FitH`}
                />
              ) : (
                <iframe
                  title="Live Layout Calibration Preview"
                  className="prn-html-frame"
                  style={{
                    width:
                      (appliedLayout ?? layout).paper_width_mm <= 58
                        ? 235
                        : (appliedLayout ?? layout).paper_width_mm >= 200
                          ? 360
                          : 320,
                  }}
                  srcDoc={previewHtml}
                />
              )}
            </div>

            <div className="ids-muted" style={{ fontSize: 11.5, textAlign: 'center' }}>
              {previewLoading
                ? t('جاري تحديث المعاينة من محرك الدرايفر...', 'Rendering driver preview...')
                : (() => {
                    const shown = autoLayout && appliedLayout ? appliedLayout : layout;
                    return t(
                      `عرض الورق: ${shown.paper_width_mm === 210 ? 'A4' : `${shown.paper_width_mm}mm`} · الطباعة الفعلية: ${shown.printable_width_mm}mm · الحجم: ${shown.print_scale}%`,
                      `Paper: ${shown.paper_width_mm === 210 ? 'A4' : `${shown.paper_width_mm}mm`} · Printable: ${shown.printable_width_mm}mm · Scale: ${shown.print_scale}%`,
                    );
                  })()}
            </div>
          </aside>
        </div>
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
                  ? t('تمت الطباعة', 'Dispatched')
                  : t('معاينة نصية', 'Preview Rendered')}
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
