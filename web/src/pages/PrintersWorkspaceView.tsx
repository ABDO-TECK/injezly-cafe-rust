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
  type CashierPrintSettingsPayload,
  type DetectedSystemPrinter,
  type DriverPaperMetrics,
  type KitchenColumnsConfig,
  type NodeInfoPayload,
  type PrintDispatchPayload,
  type PrintJobRecord,
  type PrintTemplateSettings,
  type PrinterConnectionType,
  type PrinterKind,
  type PrinterLayoutSettings,
  type PrinterPrintMode,
  type PrinterRecord,
  type PrinterRole,
  type ReceiptColumnsConfig,
  type ReceiptDetailSlot,
  type ReceiptFieldSlot,
  type UserRole,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';
import {
  DEFAULT_TABLES_CONFIG,
  DEFAULT_TYPOGRAPHY_CONFIG,
  normalizePrintTemplate,
  ReceiptTablesControls,
  ReceiptTypographyControls,
} from '../components/ReceiptDesignerAdvancedControls';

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

const DEFAULT_PRINT_TEMPLATE: PrintTemplateSettings = {
  show_logo: true,
  show_qr: true,
  qr_size_mm: 28,
  header_blocks: [
    { key: 'logo', visible: true, align: 'center' },
    { key: 'cafe_name', visible: true, align: 'center' },
    { key: 'invoice_title', visible: true, align: 'center' },
    { key: 'branch_name', visible: false, align: 'center' },
    { key: 'branch_phone', visible: false, align: 'center' },
    { key: 'branch_address', visible: false, align: 'center' },
  ],
  detail_blocks: [
    { key: 'date', visible: true, align: 'right', zone: 'right' },
    { key: 'time', visible: true, align: 'right', zone: 'right' },
    { key: 'cashier', visible: true, align: 'right', zone: 'right' },
    { key: 'branch', visible: true, align: 'right', zone: 'left' },
    { key: 'order_type', visible: true, align: 'right', zone: 'left' },
    { key: 'table_number', visible: true, align: 'right', zone: 'left' },
    { key: 'waiter_name', visible: true, align: 'right', zone: 'right' },
    { key: 'customer_name', visible: true, align: 'right', zone: 'right' },
    { key: 'driver_name', visible: true, align: 'right', zone: 'left' },
    { key: 'customer_phone', visible: true, align: 'right', zone: 'left' },
    { key: 'customer_address', visible: true, align: 'center', zone: 'full' },
  ],
  receipt_columns: {
    show_index: true,
    show_product: true,
    show_quantity: true,
    show_unit_price: true,
    show_line_total: true,
    show_item_notes: true,
    modifiers_display_mode: 'all',
    show_payment_method: true,
    show_amount_paid: true,
    show_change_amount: true,
    show_discount_row: true,
    show_tax_row: true,
    show_service_charge_row: true,
  },
  kitchen_columns: {
    show_index: true,
    show_product: true,
    show_quantity: true,
    show_notes: true,
  },
  custom_fonts: [],
  typography: DEFAULT_TYPOGRAPHY_CONFIG,
  tables: DEFAULT_TABLES_CONFIG,
  show_footer_branch_address: true,
  show_footer_branch_phone: true,
  show_footer_message: true,
  custom_branch_address: '',
  custom_branch_phone: '',
  qr_label: 'امسح الـ QR Code',
  show_kitchen_footer_note: false,
  kitchen_footer_note: '',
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

  const [activeTab, setActiveTab] = useState<'printers' | 'design'>('printers');
  const [designSubTab, setDesignSubTab] = useState<'brand' | 'fonts' | 'tables' | 'workflow'>('brand');
  const [printSettings, setPrintSettings] = useState<CashierPrintSettingsPayload | null>(null);
  const [settingsSaving, setSettingsSaving] = useState(false);
  const [designPreviewSample, setDesignPreviewSample] = useState<'receipt' | 'kitchen'>('receipt');
  const [designPreviewHtml, setDesignPreviewHtml] = useState('');
  const [designPreviewPdfUrl, setDesignPreviewPdfUrl] = useState<string | null>(null);
  const [designPreviewEngine, setDesignPreviewEngine] = useState('html-fallback');
  const [designPreviewLoading, setDesignPreviewLoading] = useState(false);
  const designPdfUrlRef = useRef<string | null>(null);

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
      const [info, prnList, jobList, cfg] = await Promise.all([
        apiClient.getNodeInfo(),
        branchId ? apiClient.getPrinters(branchId) : Promise.resolve([]),
        branchId ? apiClient.getPrintJobs(branchId, 40) : Promise.resolve([]),
        apiClient.getPrinterSettings().catch(() => null),
      ]);
      setNodeInfo(info);
      setPrinters(prnList);
      setJobs(jobList);
      if (cfg) {
        setPrintSettings({
          ...cfg,
          template: normalizePrintTemplate(cfg.template, DEFAULT_PRINT_TEMPLATE),
        });
      }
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
        ev.event === 'settings_updated' ||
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
      if (designPdfUrlRef.current) {
        URL.revokeObjectURL(designPdfUrlRef.current);
        designPdfUrlRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    if (activeTab !== 'design' || !branchId || !printSettings) return;
    let active = true;
    const timer = window.setTimeout(async () => {
      setDesignPreviewLoading(true);
      try {
        const refPrinter =
          printers.find(
            (p) =>
              p.is_active &&
              (designPreviewSample === 'kitchen'
                ? p.role === 'kitchen' || p.role === 'both'
                : p.role === 'receipt' || p.role === 'both'),
          ) ?? printers.find((p) => p.is_active);
        const layoutToUse: PrinterLayoutSettings = refPrinter
          ? {
              paper_width_mm: refPrinter.paper_width_mm || 80,
              printable_width_mm: refPrinter.printable_width_mm || 72,
              font_size_px: refPrinter.font_size_px || 11,
              font_weight: refPrinter.font_weight || 600,
              border_width_pt: refPrinter.border_width_pt || 1,
              margin_mm: refPrinter.margin_mm ?? 1,
              print_scale: refPrinter.print_scale || 95,
              line_height_pct: refPrinter.line_height_pct || 125,
            }
          : DEFAULT_LAYOUT_BY_KIND.thermal_80;
        const res = await apiClient.previewPrinterLayout({
          branch_id: branchId,
          sample_type: designPreviewSample,
          printer_name:
            refPrinter?.connection_type === 'windows_spooler' && refPrinter.target.trim()
              ? refPrinter.target.trim()
              : undefined,
          auto_layout: refPrinter?.auto_layout ?? false,
          printer_kind: refPrinter?.printer_kind ?? 'thermal_80',
          layout: layoutToUse,
          template: printSettings.template,
          qr_code_url: printSettings.qr_code_url,
          logo_size: printSettings.logo_size,
          cafe_logo: printSettings.cafe_logo,
          receipt_footer: printSettings.receipt_footer,
        });
        if (active) {
          setDesignPreviewHtml(res.html);
          setDesignPreviewEngine(res.preview_engine ?? 'html-fallback');
          if (res.pdf_base64) {
            const nextUrl = base64ToPdfBlobUrl(res.pdf_base64);
            if (designPdfUrlRef.current) {
              URL.revokeObjectURL(designPdfUrlRef.current);
            }
            designPdfUrlRef.current = nextUrl;
            setDesignPreviewPdfUrl(nextUrl);
          } else {
            if (designPdfUrlRef.current) {
              URL.revokeObjectURL(designPdfUrlRef.current);
              designPdfUrlRef.current = null;
            }
            setDesignPreviewPdfUrl(null);
          }
        }
      } catch {
        // Keep last preview rendered on transient error
      } finally {
        if (active) {
          setDesignPreviewLoading(false);
        }
      }
    }, 220);

    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [activeTab, branchId, designPreviewSample, printers, printSettings]);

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

  function handleDesignLogoChange(file: File | undefined) {
    if (!file || !printSettings) return;
    if (file.size > 300 * 1024) {
      pushToast(t('الحد الأقصى لحجم الشعار 300 كيلوبايت', 'Logo max size is 300 KB'), 'warn');
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        setPrintSettings((prev) => (prev ? { ...prev, cafe_logo: reader.result as string } : prev));
      }
    };
    reader.readAsDataURL(file);
  }

  async function handleSaveDesignSettings() {
    if (!printSettings || !canManage) return;
    setSettingsSaving(true);
    try {
      const updated = await apiClient.updatePrinterSettings(printSettings);
      setPrintSettings({
        ...updated,
        template: normalizePrintTemplate(updated.template, DEFAULT_PRINT_TEMPLATE),
      });
      pushToast(
        t('تم حفظ تصميم الفاتورة وإعدادات الطباعة بنجاح', 'Saved receipt design and print settings'),
        'good',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر حفظ إعدادات الطباعة', 'Failed saving print settings'),
        'bad',
      );
    } finally {
      setSettingsSaving(false);
    }
  }

  function updateTemplate(updater: (prev: PrintTemplateSettings) => PrintTemplateSettings) {
    setPrintSettings((prev) =>
      prev
        ? {
            ...prev,
            template: updater(normalizePrintTemplate(prev.template, DEFAULT_PRINT_TEMPLATE)),
          }
        : prev,
    );
  }

  function moveHeaderBlock(idx: number, dir: -1 | 1) {
    updateTemplate((tmpl) => {
      const targetIdx = idx + dir;
      if (targetIdx < 0 || targetIdx >= tmpl.header_blocks.length) return tmpl;
      const next = [...tmpl.header_blocks];
      const [item] = next.splice(idx, 1);
      next.splice(targetIdx, 0, item);
      return { ...tmpl, header_blocks: next };
    });
  }

  function moveDetailBlock(idx: number, dir: -1 | 1) {
    updateTemplate((tmpl) => {
      const targetIdx = idx + dir;
      if (targetIdx < 0 || targetIdx >= tmpl.detail_blocks.length) return tmpl;
      const next = [...tmpl.detail_blocks];
      const [item] = next.splice(idx, 1);
      next.splice(targetIdx, 0, item);
      return { ...tmpl, detail_blocks: next };
    });
  }

  function headerSlotLabel(key: ReceiptFieldSlot['key']): string {
    switch (key) {
      case 'logo':
        return t('شعار المقهى', 'Cafe Logo');
      case 'cafe_name':
        return t('اسم الكافيه', 'Cafe Name');
      case 'invoice_title':
        return t('عنوان ورقم الفاتورة', 'Invoice / Order Title');
      case 'branch_name':
        return t('اسم الفرع (في الرأس)', 'Branch Name (Header)');
      case 'branch_phone':
        return t('رقم هاتف الفرع (في الرأس)', 'Branch Phone (Header)');
      case 'branch_address':
        return t('عنوان الفرع (في الرأس)', 'Branch Address (Header)');
    }
  }

  function detailSlotLabel(key: ReceiptDetailSlot['key']): string {
    switch (key) {
      case 'date':
        return t('التاريخ', 'Date');
      case 'time':
        return t('الوقت', 'Time');
      case 'cashier':
        return t('اسم الكاشير', 'Cashier Name');
      case 'branch':
        return t('اسم الفرع', 'Branch');
      case 'order_type':
        return t('نوع الطلب', 'Order Type');
      case 'table_number':
        return t('رقم الطاولة', 'Table Number');
      case 'waiter_name':
        return t('اسم النادل', 'Waiter Name');
      case 'table_or_waiter':
        return t('الطاولة والنادل', 'Table & Waiter');
      case 'customer_name':
        return t('اسم العميل', 'Customer Name');
      case 'customer_phone':
        return t('هاتف العميل', 'Customer Phone');
      case 'customer_address':
        return t('عنوان العميل', 'Customer Address');
      case 'driver_name':
        return t('اسم الطيّار', 'Driver Name');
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
      render: (row) => {
        const label =
          row.job_type === 'receipt'
            ? t('فاتورة عميل', 'Receipt')
            : row.job_type === 'kitchen_ticket'
              ? t('تذكرة باريستا', 'Kitchen Ticket')
              : row.job_type === 'test_slip'
                ? t('طباعة تجريبية', 'Test Slip')
                : row.job_type === 'drawer_kick'
                  ? t('فتح الدرج', 'Drawer Kick')
                  : row.job_type === 'shift_report'
                    ? t('تقرير وردية', 'Shift Report')
                    : row.job_type;
        return <Badge tone="neutral">{label}</Badge>;
      },
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge tone={row.status === 'sent' ? 'good' : row.status === 'previewed' ? 'info' : 'bad'}>
          {row.status === 'sent'
            ? t('تمت الطباعة', 'Sent')
            : row.status === 'previewed'
              ? t('معاينة', 'Previewed')
              : row.status === 'failed'
                ? t('فشل', 'Failed')
                : row.status === 'pending'
                  ? t('قيد الانتظار', 'Pending')
                  : row.status === 'completed'
                    ? t('مكتمل', 'Completed')
                    : row.status}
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

      <div className="prn-tabs">
        <Button
          size="compact"
          variant={activeTab === 'printers' ? 'primary' : 'secondary'}
          icon="printer"
          onClick={() => setActiveTab('printers')}
        >
          {t('الطابعات المتصلة ومعايرة الورق', 'Printers & Paper Calibration')}
        </Button>
        <Button
          size="compact"
          variant={activeTab === 'design' ? 'primary' : 'secondary'}
          icon="edit"
          onClick={() => setActiveTab('design')}
        >
          {t('تصميم الفاتورة وإعدادات الطباعة', 'Receipt Designer & Print Settings')}
        </Button>
      </div>

      {!branchId && (
        <Alert tone="warn">
          {t('اختر فرعاً محدداً من الشريط العلوي لعرض وإدارة طابعات الفرع.', 'Select a branch from the top bar to manage its printers.')}
        </Alert>
      )}

      {activeTab === 'design' && printSettings && (() => {
        const tmpl = normalizePrintTemplate(printSettings.template, DEFAULT_PRINT_TEMPLATE);
        return (
          <div className="prn-design-split">
            <div style={{ display: 'grid', gap: 14, alignContent: 'start' }}>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                <Button
                  size="compact"
                  variant={designSubTab === 'brand' ? 'primary' : 'secondary'}
                  icon="store"
                  onClick={() => setDesignSubTab('brand')}
                >
                  {t('الهوية والعناصر', 'Branding & Layout')}
                </Button>
                <Button
                  size="compact"
                  variant={designSubTab === 'fonts' ? 'primary' : 'secondary'}
                  icon="edit"
                  onClick={() => setDesignSubTab('fonts')}
                >
                  {t('الخطوط والنصوص', 'Fonts & Typography')}
                </Button>
                <Button
                  size="compact"
                  variant={designSubTab === 'tables' ? 'primary' : 'secondary'}
                  icon="layers"
                  onClick={() => setDesignSubTab('tables')}
                >
                  {t('الجداول والأحجام', 'Tables & Sizing')}
                </Button>
                <Button
                  size="compact"
                  variant={designSubTab === 'workflow' ? 'primary' : 'secondary'}
                  icon="settings"
                  onClick={() => setDesignSubTab('workflow')}
                >
                  {t('التلقائي والباريستا', 'Auto-Print & Barista')}
                </Button>
              </div>

              {designSubTab === 'brand' && (
                <>
              <Surface
                title={t('الهوية والشعار والتذييل ورمز المسح السريع', 'Branding, Footer & QR Code')}
                subtitle={t(
                  'تحكم في الشعار والتذييل ورابط وحجم رمز الاستجابة السريعة الظاهر أسفل الفاتورة',
                  'Manage receipt logo, footer message, and QR Code link & print size',
                )}
                action={
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    <Button
                      size="compact"
                      variant="secondary"
                      onClick={() => updateTemplate(() => DEFAULT_PRINT_TEMPLATE)}
                    >
                      {t('استعادة التصميم الافتراضي', 'Reset Layout')}
                    </Button>
                    <Button
                      size="compact"
                      variant="primary"
                      icon="check"
                      loading={settingsSaving}
                      disabled={!canManage}
                      onClick={() => void handleSaveDesignSettings()}
                    >
                      {t('حفظ جميع الإعدادات', 'Save All Settings')}
                    </Button>
                  </div>
                }
              >
                <div className="prn-form-grid">
                  <div className="prn-form-2">
                    <Input
                      label={t('رسالة تذييل الفاتورة (اتركها فارغة لإخفائها)', 'Receipt Footer Message (leave blank to hide)')}
                      value={printSettings.receipt_footer}
                      placeholder={t('بدون رسالة تذييل', 'No footer message')}
                      onChange={(e) =>
                        setPrintSettings({ ...printSettings, receipt_footer: e.target.value })
                      }
                    />
                    <Input
                      label={t('رابط رمز الاستجابة السريعة', 'QR Code URL (Optional)')}
                      dir="ltr"
                      mono
                      placeholder="https://injezly.com/"
                      value={printSettings.qr_code_url}
                      onChange={(e) =>
                        setPrintSettings({ ...printSettings, qr_code_url: e.target.value })
                      }
                    />
                  </div>

                  <div className="prn-form-2">
                    <Input
                      label={t('عنوان الفرع في الفاتورة (فارغ = عنوان الفرع الأصلي)', 'Footer Address Override (blank = branch default)')}
                      value={tmpl.custom_branch_address ?? ''}
                      placeholder={t('اتركه فارغاً لاستخدام عنوان الفرع', 'Leave blank to use branch address')}
                      onChange={(e) =>
                        updateTemplate((prev) => ({ ...prev, custom_branch_address: e.target.value }))
                      }
                    />
                    <Input
                      label={t('رقم هاتف الفرع في الفاتورة (فارغ = هاتف الفرع الأصلي)', 'Footer Phone Override (blank = branch default)')}
                      dir="ltr"
                      mono
                      value={tmpl.custom_branch_phone ?? ''}
                      placeholder={t('اتركه فارغاً لاستخدام هاتف الفرع', 'Leave blank to use branch phone')}
                      onChange={(e) =>
                        updateTemplate((prev) => ({ ...prev, custom_branch_phone: e.target.value }))
                      }
                    />
                  </div>

                  <div className="prn-form-2">
                    <Input
                      label={t('النص أسفل رمز QR (اتركه فارغاً لإخفائه)', 'QR Code Label (blank to hide)')}
                      value={tmpl.qr_label ?? ''}
                      placeholder={t('مثال: امسح الـ QR Code', 'e.g. Scan QR Code')}
                      onChange={(e) =>
                        updateTemplate((prev) => ({ ...prev, qr_label: e.target.value }))
                      }
                    />
                    <Input
                      label={t('ملاحظة تذييل بون المطبخ (اختياري)', 'Kitchen Slip Footer Note (Optional)')}
                      value={tmpl.kitchen_footer_note ?? ''}
                      placeholder={t('ملاحظة ثابتة أسفل بون المطبخ...', 'Optional note on kitchen slip...')}
                      onChange={(e) =>
                        updateTemplate((prev) => ({ ...prev, kitchen_footer_note: e.target.value }))
                      }
                    />
                  </div>

                  <div className="prn-form-2">
                    <Select
                      label={t('حجم الشعار', 'Logo Size')}
                      value={printSettings.logo_size || 'medium'}
                      onChange={(e) =>
                        setPrintSettings({ ...printSettings, logo_size: e.target.value })
                      }
                      options={[
                        { value: 'small', label: t('صغير', 'Small') },
                        { value: 'medium', label: t('متوسط', 'Medium') },
                        { value: 'large', label: t('كبير', 'Large') },
                      ]}
                    />
                    <div className="prn-slider-field">
                      <div className="prn-slider-head">
                        <span>{t('حجم رمز الاستجابة السريعة في الفاتورة', 'QR Code Size')}</span>
                        <strong>{tmpl.qr_size_mm} mm</strong>
                      </div>
                      <input
                        type="range"
                        min={12}
                        max={55}
                        step={1}
                        value={tmpl.qr_size_mm}
                        onChange={(e) => {
                          const nextVal = Number(e.target.value) || 28;
                          updateTemplate((prev) => ({ ...prev, qr_size_mm: nextVal }));
                        }}
                      />
                      <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
                        {[16, 20, 28, 38, 48].map((sz) => (
                          <button
                            key={sz}
                            type="button"
                            className={`prn-mini-btn${tmpl.qr_size_mm === sz ? ' is-active' : ''}`}
                            onClick={() => updateTemplate((prev) => ({ ...prev, qr_size_mm: sz }))}
                          >
                            {sz}mm
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="prn-switch-grid">
                    <Switch
                      checked={tmpl.show_logo}
                      label={t('إظهار الشعار في الفاتورة', 'Show Logo on Receipt')}
                      onChange={(v) => updateTemplate((prev) => ({ ...prev, show_logo: v }))}
                    />
                    <Switch
                      checked={tmpl.show_qr}
                      label={t('إظهار رمز الاستجابة السريعة في الفاتورة', 'Show QR Code on Receipt')}
                      onChange={(v) => updateTemplate((prev) => ({ ...prev, show_qr: v }))}
                    />
                    <Switch
                      checked={tmpl.show_footer_message ?? true}
                      label={t('إظهار رسالة التذييل', 'Show Footer Message')}
                      onChange={(v) => updateTemplate((prev) => ({ ...prev, show_footer_message: v }))}
                    />
                    <Switch
                      checked={tmpl.show_footer_branch_address ?? true}
                      label={t('إظهار العنوان في تذييل الفاتورة', 'Show Address in Footer')}
                      onChange={(v) => updateTemplate((prev) => ({ ...prev, show_footer_branch_address: v }))}
                    />
                    <Switch
                      checked={tmpl.show_footer_branch_phone ?? true}
                      label={t('إظهار رقم الهاتف في تذييل الفاتورة', 'Show Phone in Footer')}
                      onChange={(v) => updateTemplate((prev) => ({ ...prev, show_footer_branch_phone: v }))}
                    />
                    <Switch
                      checked={tmpl.show_kitchen_footer_note ?? false}
                      label={t('إظهار ملاحظة تذييل بون المطبخ', 'Show Kitchen Slip Footer Note')}
                      onChange={(v) => updateTemplate((prev) => ({ ...prev, show_kitchen_footer_note: v }))}
                    />
                  </div>

                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap', padding: 10, borderRadius: 8, border: '1px solid var(--ids-border)' }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
                      {printSettings.cafe_logo && (
                        <img
                          src={printSettings.cafe_logo}
                          alt="Cafe Logo"
                          style={{ maxHeight: 50, maxWidth: 140, objectFit: 'contain', borderRadius: 4, background: '#fff', padding: 4 }}
                        />
                      )}
                      <div>
                        <strong style={{ fontSize: 13 }}>{t('شعار الفاتورة', 'Receipt Logo Image')}</strong>
                        <div className="ids-muted" style={{ fontSize: 11.5 }}>
                          {t('صورة بحد أقصى 300 كيلوبايت', 'PNG/JPG up to 300 KB')}
                        </div>
                      </div>
                    </div>
                    <div style={{ display: 'flex', gap: 8 }}>
                      <label className="ids-btn ids-btn-secondary ids-btn-compact" style={{ cursor: 'pointer' }}>
                        {t('رفع شعار', 'Upload Logo')}
                        <input
                          type="file"
                          accept="image/png,image/jpeg,image/webp,image/svg+xml"
                          style={{ display: 'none' }}
                          onChange={(e) => handleDesignLogoChange(e.target.files?.[0])}
                        />
                      </label>
                      {printSettings.cafe_logo && (
                        <Button
                          size="compact"
                          variant="danger"
                          onClick={() => setPrintSettings({ ...printSettings, cafe_logo: '' })}
                        >
                          {t('حذف الشعار', 'Remove')}
                        </Button>
                      )}
                    </div>
                  </div>

                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      gap: 10,
                      padding: '8px 12px',
                      borderRadius: 8,
                      border: '1px dashed var(--ids-border)',
                      fontSize: 12,
                    }}
                  >
                    <span className="ids-muted">
                      {t('العلامة المائية الثابتة أسفل الفاتورة (غير قابلة للتعديل)', 'Permanent Non-Editable Footer Watermark')}
                    </span>
                    <Badge tone="info" mono>
                      Powered by injezly.com
                    </Badge>
                  </div>
                </div>
              </Surface>

              <Surface
                title={t('تحريك ومحاذاة عناصر رأس الفاتورة', 'Header Elements Order & Alignment')}
                subtitle={t(
                  'رتّب العناصر بالأعلى/الأسفل وانقل اسم الكافيه أو الفرع أو الرقم لليمين أو المنتصف أو اليسار',
                  'Reorder blocks and align cafe name, branch, phone, and address to Right, Center, or Left',
                )}
              >
                <div className="prn-slot-list">
                  {tmpl.header_blocks.map((slot, idx) => (
                    <div key={slot.key} className="prn-slot-row">
                      <div className="prn-slot-label">
                        <Switch
                          checked={slot.visible}
                          label={headerSlotLabel(slot.key)}
                          onChange={(vis) =>
                            updateTemplate((prev) => ({
                              ...prev,
                              header_blocks: prev.header_blocks.map((item) =>
                                item.key === slot.key ? { ...item, visible: vis } : item,
                              ),
                            }))
                          }
                        />
                      </div>

                      <div className="prn-mini-group" title={t('المحاذاة', 'Alignment')}>
                        {(
                          [
                            ['right', t('يمين', 'Right')],
                            ['center', t('وسط', 'Center')],
                            ['left', t('يسار', 'Left')],
                          ] as const
                        ).map(([alignVal, alignLbl]) => (
                          <button
                            key={alignVal}
                            type="button"
                            className={`prn-mini-btn${slot.align === alignVal ? ' is-active' : ''}`}
                            onClick={() =>
                              updateTemplate((prev) => ({
                                ...prev,
                                header_blocks: prev.header_blocks.map((item) =>
                                  item.key === slot.key ? { ...item, align: alignVal } : item,
                                ),
                              }))
                            }
                          >
                            {alignLbl}
                          </button>
                        ))}
                      </div>

                      <div className="prn-mini-group">
                        <button
                          type="button"
                          className="prn-mini-btn"
                          disabled={idx === 0}
                          onClick={() => moveHeaderBlock(idx, -1)}
                        >
                          ▲
                        </button>
                        <button
                          type="button"
                          className="prn-mini-btn"
                          disabled={idx === tmpl.header_blocks.length - 1}
                          onClick={() => moveHeaderBlock(idx, 1)}
                        >
                          ▼
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </Surface>

              <Surface
                title={t('ترتيب ونقل حقول بيانات الفاتورة', 'Order Metadata Positioning & Alignment')}
                subtitle={t(
                  'انقل أي حقل إلى العمود الأيمن أو الأيسر أو على عرض الفاتورة بالكامل وحدد محاذاته',
                  'Move any detail field between Right column, Left column, or Full-width row and set its alignment',
                )}
              >
                <div className="prn-slot-list">
                  {tmpl.detail_blocks.map((slot, idx) => (
                    <div key={slot.key} className="prn-slot-row">
                      <div className="prn-slot-label">
                        <Switch
                          checked={slot.visible}
                          label={detailSlotLabel(slot.key)}
                          onChange={(vis) =>
                            updateTemplate((prev) => ({
                              ...prev,
                              detail_blocks: prev.detail_blocks.map((item) =>
                                item.key === slot.key ? { ...item, visible: vis } : item,
                              ),
                            }))
                          }
                        />
                      </div>

                      <div className="prn-mini-group" title={t('العمود', 'Column Zone')}>
                        {(
                          [
                            ['right', t('عمود يمين', 'Right Col')],
                            ['left', t('عمود يسار', 'Left Col')],
                            ['full', t('سطر كامل', 'Full')],
                          ] as const
                        ).map(([zVal, zLbl]) => (
                          <button
                            key={zVal}
                            type="button"
                            className={`prn-mini-btn${slot.zone === zVal ? ' is-active' : ''}`}
                            onClick={() =>
                              updateTemplate((prev) => ({
                                ...prev,
                                detail_blocks: prev.detail_blocks.map((item) =>
                                  item.key === slot.key ? { ...item, zone: zVal } : item,
                                ),
                              }))
                            }
                          >
                            {zLbl}
                          </button>
                        ))}
                      </div>

                      <div className="prn-mini-group" title={t('المحاذاة', 'Alignment')}>
                        {(
                          [
                            ['right', t('يمين', 'R')],
                            ['center', t('وسط', 'C')],
                            ['left', t('يسار', 'L')],
                          ] as const
                        ).map(([aVal, aLbl]) => (
                          <button
                            key={aVal}
                            type="button"
                            className={`prn-mini-btn${slot.align === aVal ? ' is-active' : ''}`}
                            onClick={() =>
                              updateTemplate((prev) => ({
                                ...prev,
                                detail_blocks: prev.detail_blocks.map((item) =>
                                  item.key === slot.key ? { ...item, align: aVal } : item,
                                ),
                              }))
                            }
                          >
                            {aLbl}
                          </button>
                        ))}
                      </div>

                      <div className="prn-mini-group">
                        <button
                          type="button"
                          className="prn-mini-btn"
                          disabled={idx === 0}
                          onClick={() => moveDetailBlock(idx, -1)}
                        >
                          ▲
                        </button>
                        <button
                          type="button"
                          className="prn-mini-btn"
                          disabled={idx === tmpl.detail_blocks.length - 1}
                          onClick={() => moveDetailBlock(idx, 1)}
                        >
                          ▼
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </Surface>
                </>
              )}

              {designSubTab === 'fonts' && (
                <ReceiptTypographyControls tmpl={tmpl} onUpdate={updateTemplate} />
              )}

              {designSubTab === 'tables' && (
                <>
                  <ReceiptTablesControls tmpl={tmpl} onUpdate={updateTemplate} />
              <Surface
                title={t('إظهار وإخفاء أعمدة الجداول (الفاتورة والبون)', 'Table Columns Visibility (Receipt & Kitchen)')}
              >
                <div style={{ display: 'grid', gap: 14 }}>
                  <div>
                    <div className="ids-label" style={{ marginBottom: 8 }}>
                      {t('أعمدة جدول فاتورة العميل', 'Customer Receipt Table Columns')}
                    </div>
                    <div style={{ marginBottom: 12, maxWidth: 420 }}>
                      <Select
                        label={t('إظهار الإضافات (الـ Add-ons) في فاتورة العميل', 'Customer Receipt Add-ons Display')}
                        value={tmpl.receipt_columns.modifiers_display_mode ?? 'all'}
                        options={[
                          { value: 'all', label: t('إظهار جميع الإضافات دائماً (المدفوعة والمجانية)', 'Always Show All Add-ons (Paid & Free)') },
                          { value: 'paid_only', label: t('إظهار الإضافات المدفوعة فقط', 'Show Paid Add-ons Only') },
                          { value: 'none', label: t('إخفاء الإضافات تماماً من فاتورة العميل', 'Hide All Add-ons') },
                        ]}
                        onChange={(e) =>
                          updateTemplate((prev) => ({
                            ...prev,
                            receipt_columns: {
                              ...prev.receipt_columns,
                              modifiers_display_mode: e.target.value as 'all' | 'paid_only' | 'none',
                            },
                          }))
                        }
                      />
                    </div>
                    <div className="prn-switch-grid">
                      {(
                        [
                          ['show_index', t('عمود المسلسل (#)', 'Index (#)')],
                          ['show_product', t('عمود المنتج', 'Product Name')],
                          ['show_quantity', t('عمود الكمية', 'Quantity')],
                          ['show_unit_price', t('عمود سعر الوحدة', 'Unit Price')],
                          ['show_line_total', t('عمود الإجمالي', 'Line Total')],
                          ['show_item_notes', t('إظهار ملاحظات كل منتج', 'Show Item Notes')],
                          ['show_amount_paid', t('إظهار صف المدفوع من العميل', 'Show Customer Amount Paid')],
                          ['show_change_amount', t('إظهار صف الباقي للعميل', 'Show Customer Change Due')],
                          ['show_payment_method', t('إظهار صف طريقة الدفع', 'Show Payment Method Row')],
                          ['show_discount_row', t('إظهار صف الخصم', 'Show Discount Row')],
                          ['show_tax_row', t('إظهار صف الضريبة', 'Show Tax Row')],
                          ['show_service_charge_row', t('إظهار صف رسوم الخدمة', 'Show Service Charge Row')],
                        ] as const
                      ).map(([colKey, colLabel]) => (
                        <Switch
                          key={colKey}
                          checked={tmpl.receipt_columns[colKey]}
                          label={colLabel}
                          onChange={(val) =>
                            updateTemplate((prev) => ({
                              ...prev,
                              receipt_columns: {
                                ...prev.receipt_columns,
                                [colKey]: val,
                              } as ReceiptColumnsConfig,
                            }))
                          }
                        />
                      ))}
                    </div>
                  </div>

                  <div>
                    <div className="ids-label" style={{ marginBottom: 8 }}>
                      {t('أعمدة جدول بون المطبخ / الباريستا', 'Kitchen / Barista Slip Table Columns')}
                    </div>
                    <div className="prn-switch-grid">
                      {(
                        [
                          ['show_index', t('عمود المسلسل (#)', 'Index (#)')],
                          ['show_product', t('عمود المنتج والحجم', 'Product & Size')],
                          ['show_quantity', t('عمود الكمية', 'Quantity')],
                          ['show_notes', t('عمود الملاحظات', 'Notes Column')],
                        ] as const
                      ).map(([colKey, colLabel]) => (
                        <Switch
                          key={colKey}
                          checked={tmpl.kitchen_columns[colKey]}
                          label={colLabel}
                          onChange={(val) =>
                            updateTemplate((prev) => ({
                              ...prev,
                              kitchen_columns: {
                                ...prev.kitchen_columns,
                                [colKey]: val,
                              } as KitchenColumnsConfig,
                            }))
                          }
                        />
                      ))}
                    </div>
                  </div>
                </div>
              </Surface>
                </>
              )}

              {designSubTab === 'workflow' && (() => {
                const wfMode = printSettings.barista_workflow_mode ?? 'ticket_only';
                return (
              <Surface
                title={t('إعدادات الطباعة التلقائية وسير عمل الباريستا', 'Auto-Print & Barista Workflow Settings')}
              >
                <div className="prn-form-grid">
                  <div className="prn-form-2">
                    <Select
                      label={t('وضع تشغيل الباريستا', 'Barista Workflow Mode')}
                      value={wfMode}
                      onChange={(e) => {
                        const mode = e.target.value as CashierPrintSettingsPayload['barista_workflow_mode'];
                        setPrintSettings({
                          ...printSettings,
                          barista_workflow_mode: mode,
                          auto_print_kitchen_ticket: mode !== 'screen_only',
                        });
                      }}
                      options={[
                        { value: 'ticket_only', label: t('طباعة بون مطبخ تلقائياً', 'Ticket Only') },
                        { value: 'screen_only', label: t('شاشة الباريستا فقط بدون بون', 'Screen Only') },
                        { value: 'screen_and_ticket', label: t('شاشة الباريستا + بون معاً', 'Screen + Ticket') },
                      ]}
                    />
                    {wfMode !== 'ticket_only' && (
                      <Input
                        label={t('إخفاء تلقائي للتيك أواي المدفوع (دقائق)', 'Auto-Clear Paid Takeaway (min)')}
                        type="number"
                        min="0"
                        max="720"
                        mono
                        value={String(printSettings.barista_auto_clear_minutes ?? 30)}
                        onChange={(e) =>
                          setPrintSettings({
                            ...printSettings,
                            barista_auto_clear_minutes: Math.max(0, Math.min(720, Number(e.target.value) || 0)),
                          })
                        }
                      />
                    )}
                  </div>
                  <div className="prn-switch-grid">
                    <Switch
                      checked={printSettings.auto_print_customer_receipt}
                      label={t('طباعة الفاتورة تلقائياً عند التحصيل', 'Auto-Print Receipt on Pay')}
                      onChange={(v) =>
                        setPrintSettings({ ...printSettings, auto_print_customer_receipt: v })
                      }
                    />
                    <Switch
                      checked={printSettings.auto_print_kitchen_ticket}
                      disabled={wfMode === 'ticket_only' || wfMode === 'screen_only'}
                      label={t('طباعة بون المطبخ تلقائياً للطلبات', 'Auto-Print Kitchen Slip')}
                      onChange={(v) =>
                        setPrintSettings({ ...printSettings, auto_print_kitchen_ticket: v })
                      }
                    />
                    {wfMode !== 'ticket_only' && (
                      <>
                        <Switch
                          checked={printSettings.barista_enable_keyboard_bump}
                          label={t('تفعيل الإنهاء برقم الطلب ومفتاح الإدخال أو المسافة', 'Enable Keypad & Space Bump')}
                          onChange={(v) =>
                            setPrintSettings({ ...printSettings, barista_enable_keyboard_bump: v })
                          }
                        />
                        <Switch
                          checked={printSettings.barista_enable_double_tap_bump}
                          label={t('تفعيل النقر المزدوج عند الباريستا', 'Enable Double-Tap Bump')}
                          onChange={(v) =>
                            setPrintSettings({ ...printSettings, barista_enable_double_tap_bump: v })
                          }
                        />
                      </>
                    )}
                  </div>
                </div>
              </Surface>
                );
              })()}
            </div>

            <div className="prn-preview-pane">
              <div className="prn-preview-head">
                <div>
                  <strong style={{ fontSize: 13.5 }}>
                    {t('معاينة فورية حية للتصميم', 'Live Receipt & Slip Preview')}
                  </strong>
                  <div className="ids-muted" style={{ fontSize: 11.5 }}>
                    {designPreviewEngine === 'webview2-driver-pdf'
                      ? t('معاينة دقيقة مطابقة للطباعة الفعلية', 'Exact Print Output Preview')
                      : t('معاينة مباشرة للتصميم والترتيب', 'Instant Layout Preview')}
                  </div>
                </div>
                <div className="prn-segmented" style={{ minWidth: 190 }}>
                  <button
                    type="button"
                    className={`prn-seg-btn${designPreviewSample === 'receipt' ? ' is-active' : ''}`}
                    onClick={() => setDesignPreviewSample('receipt')}
                  >
                    {t('فاتورة العميل', 'Receipt')}
                  </button>
                  <button
                    type="button"
                    className={`prn-seg-btn${designPreviewSample === 'kitchen' ? ' is-active' : ''}`}
                    onClick={() => setDesignPreviewSample('kitchen')}
                  >
                    {t('بون المطبخ', 'Kitchen Slip')}
                  </button>
                </div>
              </div>

              <div className="prn-html-frame-wrap" style={{ maxHeight: 620 }}>
                {designPreviewLoading && !designPreviewHtml && !designPreviewPdfUrl ? (
                  <div className="ids-muted" style={{ padding: 40 }}>
                    {t('جاري توليد المعاينة الحية...', 'Generating live preview...')}
                  </div>
                ) : designPreviewPdfUrl ? (
                  <iframe
                    title="Design Live PDF Preview"
                    className="prn-pdf-frame"
                    style={{ height: 560 }}
                    src={`${designPreviewPdfUrl}#toolbar=0&navpanes=0&view=FitH`}
                  />
                ) : (
                  <iframe
                    title="Design Live HTML Preview"
                    className="prn-html-frame"
                    style={{
                      width: `${Math.min(540, Math.max(250, Math.round((80 + 4) * 3.9)))}px`,
                      minHeight: 540,
                    }}
                    srcDoc={designPreviewHtml}
                  />
                )}
              </div>

              <Button
                variant="primary"
                icon="check"
                fullWidth
                loading={settingsSaving}
                disabled={!canManage}
                onClick={() => void handleSaveDesignSettings()}
              >
                {t('حفظ تصميم الفاتورة وإعدادات الطباعة', 'Save Receipt Design & Settings')}
              </Button>
            </div>
          </div>
        );
      })()}

      {activeTab === 'printers' && canManage && detectedPrinters.length > 0 && (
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

      {activeTab === 'printers' && (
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
      )}

      {activeTab === 'printers' && (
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
      )}

      {activeTab === 'printers' && showTechSection && (
        <>
          {nodeInfo && (
            <Surface
              title={t('معلومات الجهاز الرئيسي وروابط الشبكة المحلية', 'Master Node & LAN Tablet Access')}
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
                      : t('خادم شبكة محلية فقط', 'LAN Server Only')
                  }
                  hint={
                    nodeInfo.html_print_available
                      ? t('يطبع مباشرة بدون برامج إضافية', 'Prints silently without QZ Tray')
                      : t('شغّل تطبيق سطح المكتب على جهاز الكاشير', 'Run InjezlyCafe.exe on the cashier PC')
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
                      ? t('عنوان الشبكة والمنفذ للطابعة', 'Network Printer IP:Port')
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
                  ? t('إخفاء الخيارات المتقدمة', 'Hide Advanced Settings')
                  : t('خيارات التوصيل المتقدمة (طابعات الشبكة أو التوصيل المباشر)', 'Advanced Connection Options (Network or USB)')}
              </Button>
            </div>

            {showAdvanced && (
              <div className="prn-layout-box">
                <div className="prn-form-2">
                  <Select
                    label={t('طريقة الاتصال', 'Connection Type')}
                    options={[
                      { value: 'windows_spooler', label: t('طابعة ويندوز (الموصى به)', 'Windows Printer (Recommended)') },
                      { value: 'network_tcp', label: t('طابعة شبكة محلية', 'Network Printer (LAN)') },
                      { value: 'raw_device', label: t('منفذ توصيل مباشر', 'Direct Port (USB)') },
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
                      { value: 'html_silent', label: t('الطباعة الصامتة الموصى بها (دعم عربي كامل)', 'Silent Print Mode (Recommended)') },
                      { value: 'escpos_raw', label: t('وضع الأوامر المباشرة للطابعات الحرارية', 'Direct Thermal Mode') },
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
                    ? t('معاينة مطابقة تماماً للطابعة', 'Exact Printer Preview')
                    : t('معاينة سريعة للتصميم', 'Quick Layout Preview')}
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
        size="lg"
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
        size="sm"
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
