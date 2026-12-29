import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
  Icon,
  Input,
  Pagination,
  StatCard,
  Surface,
  Switch,
  useToast,
  type IconName,
  type TableColumn,
} from '../components/iids';
import {
  apiClient,
  ApiError,
  type ActiveShiftPayload,
  type CashierShiftRecord,
  type DeliveryCustomerSuggestion,
  type DeliveryDriverRecord,
  type InvoiceReceipt,
  type InvoiceSummary,
  type OrderDetail,
  type OrderType,
  type PaymentMethod,
  type PosCatalogPayload,
  type PosProduct,
  type PosVariant,
  type PrinterRecord,
  type ShiftFullReport,
  type UserRole,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import {
  getActivePaymentMethods,
  resolvePaymentMethodIcon,
  resolvePaymentMethodLabel,
} from '../lib/paymentMethods';
import { exportInvoicesExcel, exportInvoicesPdf } from '../lib/reportExport';
import { reconcileCartWithCatalog, type SelectedCartModifier } from '../lib/cartSync';
import {
  buildCartLineKey,
  getProductModifierGroups,
  ProductCustomizeDialog,
  productHasRequiredModifiers,
} from '../components/ProductCustomizeDialog';
import { useRealtimeReload } from '../lib/realtime';
import { ApprovalRequestControl } from '../components/ApprovalRequestControl';
import { formatQty, isFractionalUnit, unitShortLabel } from '../lib/units';

interface CartEntry {
  key: string;
  productId: number;
  variantId: number | null;
  productName: string;
  variantSize: string;
  baseUnitPrice: number;
  unitPrice: number;
  modifiers: SelectedCartModifier[];
  stockQty: number | null;
  trackInventory?: boolean;
  sellByWeight?: boolean;
  stockUnit?: string;
  requiresBarista: boolean;
  quantity: number;
  notes: string;
}

interface PersistedPosDraft {
  cart: CartEntry[];
  orderType: OrderType;
  selectedTableId: number | null;
  customerName: string;
  customerPhone: string;
  customerAddress: string;
  driverName: string;
  orderNotes: string;
  discountInput: string;
  discountReason: string;
  editingOrder: OrderDetail | null;
}

function posDraftStorageKey(branchId: number | null): string | null {
  return branchId ? `injezly_pos_cart_v1_${branchId}` : null;
}

interface CategoryTone {
  color: string;
  bg: string;
  line: string;
  icon: IconName;
}

const CATEGORY_TONES: Record<string, CategoryTone> = {
  Coffee: { color: '#c8a17d', bg: '#2b2420', line: '#40332a', icon: 'coffee' },
  'Cold Drinks': { color: '#88b7ca', bg: '#202b32', line: '#30424d', icon: 'cold' },
  Food: { color: '#b8b89a', bg: '#292a24', line: '#3b3d31', icon: 'food' },
  Desserts: { color: '#c4a0bb', bg: '#2b232c', line: '#403143', icon: 'dessert' },
};

function moneyFmt(value: number | string): string {
  const num = typeof value === 'string' ? Number(value) : value;
  if (!Number.isFinite(num)) return '0.00';
  return num.toLocaleString('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
}

function round2(n: number): number {
  return Math.round((n + Number.EPSILON) * 100) / 100;
}

function orderStatusMeta(
  status: string,
  t: (ar: string, en: string) => string,
): { label: string; tone: 'good' | 'warn' | 'info' | 'bad' | 'accent' } {
  switch (status) {
    case 'out_for_delivery':
      return { label: t('مع الطيّار · للتوصيل', 'Out for Delivery'), tone: 'info' };
    case 'delivered':
      return { label: t('مسلّم للكاشير · جاهز للدفع', 'Delivered · Ready'), tone: 'good' };
    case 'ready':
      return { label: t('جاهز من المطبخ', 'Kitchen Ready'), tone: 'info' };
    case 'preparing':
      return { label: t('قيد التحضير', 'Preparing'), tone: 'warn' };
    case 'pending':
      return { label: t('بانتظار التحضير', 'Pending'), tone: 'accent' };
    case 'completed':
      return { label: t('مكتمل ومدفوع', 'Completed'), tone: 'good' };
    case 'cancelled':
      return { label: t('ملغي', 'Cancelled'), tone: 'bad' };
    default:
      return { label: status, tone: 'info' };
  }
}

export interface CashierPosViewProps {
  tab: 'pos' | 'orders' | 'shift' | 'drivers';
  branchId: number | null;
  operatorName: string;
  readOnly?: boolean;
  userRole?: UserRole;
  onNavigateTab?: (nextTab: string) => void;
}

export function CashierPosView({
  tab,
  branchId,
  operatorName,
  readOnly = false,
  userRole = 'cashier',
  onNavigateTab,
}: CashierPosViewProps) {
  const { isAr, lang, numeralSystem, t } = useI18n();
  const { pushToast } = useToast();
  const searchRef = useRef<HTMLInputElement>(null);

  const [catalog, setCatalog] = useState<PosCatalogPayload | null>(null);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);

  const [orders, setOrders] = useState<OrderDetail[]>([]);
  const [invoices, setInvoices] = useState<InvoiceSummary[]>([]);
  const [ordersLoading, setOrdersLoading] = useState(false);

  const [activeShiftData, setActiveShiftData] = useState<ActiveShiftPayload | null>(null);
  const [shiftsHistory, setShiftsHistory] = useState<CashierShiftRecord[]>([]);
  const [shiftLoading, setShiftLoading] = useState(false);
  const [openingCashInput, setOpeningCashInput] = useState('0');
  const [openingNotesInput, setOpeningNotesInput] = useState('');
  const [shiftActionBusy, setShiftActionBusy] = useState(false);
  const [openShiftDialogOpen, setOpenShiftDialogOpen] = useState(false);
  const [closeShiftOpen, setCloseShiftOpen] = useState(false);
  const [closingCashInput, setClosingCashInput] = useState('0');
  const [closingNotesInput, setClosingNotesInput] = useState('');

  const [shiftReportTarget, setShiftReportTarget] = useState<ShiftFullReport | null>(null);
  const [shiftReportFormat, setShiftReportFormat] = useState<'thermal' | 'a4'>('thermal');
  const [shiftReportPrinterId, setShiftReportPrinterId] = useState<number | null>(null);
  const [shiftReportHtml, setShiftReportHtml] = useState<string>('');
  const [shiftReportPdfUrl, setShiftReportPdfUrl] = useState<string | null>(null);
  const [shiftReportEngine, setShiftReportEngine] = useState<string>('html-fallback');
  const [shiftReportLoading, setShiftReportLoading] = useState(false);
  const [shiftPrintBusy, setShiftPrintBusy] = useState(false);
  const shiftReportPdfRef = useRef<string | null>(null);
  const shiftReportIframeRef = useRef<HTMLIFrameElement | null>(null);
  const [branchPrinters, setBranchPrinters] = useState<PrinterRecord[]>([]);

  const [search, setSearch] = useState('');
  const [selectedCategoryId, setSelectedCategoryId] = useState<number | 'all'>('all');
  const [posPage, setPosPage] = useState(1);
  const [posPageSize, setPosPageSize] = useState(12);

  const [cart, setCart] = useState<CartEntry[]>([]);
  const [orderType, setOrderType] = useState<OrderType>('takeaway');
  const [selectedTableId, setSelectedTableId] = useState<number | null>(null);
  const [customerName, setCustomerName] = useState('');
  const [customerPhone, setCustomerPhone] = useState('');
  const [customerAddress, setCustomerAddress] = useState('');
  const [driverName, setDriverName] = useState('');
  const [driversList, setDriversList] = useState<DeliveryDriverRecord[]>([]);
  const [driversAllList, setDriversAllList] = useState<DeliveryDriverRecord[]>([]);
  const [driversModalOpen, setDriversModalOpen] = useState(false);
  const [newDriverName, setNewDriverName] = useState('');
  const [newDriverPhone, setNewDriverPhone] = useState('');
  const [driverManageBusy, setDriverManageBusy] = useState(false);
  const [driverSearch, setDriverSearch] = useState('');
  const [driverEditing, setDriverEditing] = useState<DeliveryDriverRecord | null>(null);
  const [driverFormName, setDriverFormName] = useState('');
  const [driverFormPhone, setDriverFormPhone] = useState('');
  const [driverFormActive, setDriverFormActive] = useState(true);
  const [orderNotes, setOrderNotes] = useState('');
  const [discountInput, setDiscountInput] = useState('0');
  const [discountReason, setDiscountReason] = useState('');
  const [driverDrafts, setDriverDrafts] = useState<Record<number, string>>({});
  const [lastIssuedReceipt, setLastIssuedReceipt] = useState<InvoiceReceipt | null>(null);
  const [editingOrder, setEditingOrder] = useState<OrderDetail | null>(null);
  const [expandedItemNotes, setExpandedItemNotes] = useState<Record<string, boolean>>({});
  const [customizeDialogState, setCustomizeDialogState] = useState<{
    product: PosProduct;
    initialVariantId: number | null;
    initialModifierIds: number[];
    initialNotes: string;
    replaceKey?: string;
  } | null>(null);
  const [deliveryExpanded, setDeliveryExpanded] = useState(true);
  const [mobilePane, setMobilePane] = useState<'catalog' | 'cart'>('catalog');
  const [tablePickerOpen, setTablePickerOpen] = useState(false);
  const [tablePickerSearch, setTablePickerSearch] = useState('');
  const [tablePickerStatus, setTablePickerStatus] = useState<
    'all' | 'available' | 'occupied' | 'reserved'
  >('all');
  const [tablePickerLocation, setTablePickerLocation] = useState<string>('all');
  const hydratedBranchRef = useRef<number | null>(null);

  const [submitting, setSubmitting] = useState(false);
  const [clearConfirmOpen, setClearConfirmOpen] = useState(false);
  const [paymentDialogOpen, setPaymentDialogOpen] = useState(false);
  const [payingOrderTarget, setPayingOrderTarget] = useState<OrderDetail | null>(null);
  const [paymentMethod, setPaymentMethod] = useState<PaymentMethod>('cash');
  const [cashTendered, setCashTendered] = useState('');
  const [cashTenderedDirty, setCashTenderedDirty] = useState(false);
  const [cancelTarget, setCancelTarget] = useState<OrderDetail | null>(null);
  const [receipt, setReceipt] = useState<InvoiceReceipt | null>(null);
  const [receiptHtml, setReceiptHtml] = useState<string | null>(null);
  const [receiptPaperWidth, setReceiptPaperWidth] = useState(80);
  const [receiptHtmlLoading, setReceiptHtmlLoading] = useState(false);
  const receiptIframeRef = useRef<HTMLIFrameElement | null>(null);
  const [kitchenPreview, setKitchenPreview] = useState<{
    orderId: number;
    label: string;
    html: string;
    paperWidth: number;
  } | null>(null);
  const [kitchenPrintBusy, setKitchenPrintBusy] = useState(false);
  const kitchenIframeRef = useRef<HTMLIFrameElement | null>(null);
  const [thermalBusy, setThermalBusy] = useState(false);
  const [drawerBusy, setDrawerBusy] = useState(false);

  const [orderTypeFilter, setOrderTypeFilter] = useState<'all' | OrderType>('all');
  const [orderSearchFilter, setOrderSearchFilter] = useState('');
  const [orderDetailsTarget, setOrderDetailsTarget] = useState<OrderDetail | null>(null);

  const [invSearch, setInvSearch] = useState('');
  const [invMethodFilter, setInvMethodFilter] = useState<'all' | PaymentMethod>('all');
  const [invStatusFilter, setInvStatusFilter] = useState<'all' | 'completed' | 'cancelled'>('all');
  const [invDateFrom, setInvDateFrom] = useState('');
  const [invDateTo, setInvDateTo] = useState('');
  const [cancelInvoiceTarget, setCancelInvoiceTarget] = useState<InvoiceSummary | null>(null);
  const [cancelInvReason, setCancelInvReason] = useState('');

  const [mgrAuthOpen, setMgrAuthOpen] = useState(false);
  const [mgrAuthAction, setMgrAuthAction] = useState<'discount' | 'cancel_invoice' | 'edit_completed_order'>('discount');
  const [mgrUsername, setMgrUsername] = useState('');
  const [mgrPassword, setMgrPassword] = useState('');
  const [mgrAuthBusy, setMgrAuthBusy] = useState(false);
  const [authorizedManager, setAuthorizedManager] = useState<{
    name: string;
    amount: string;
    approvalRequestId?: number;
  } | null>(null);

  const [customerSuggestions, setCustomerSuggestions] = useState<DeliveryCustomerSuggestion[]>([]);
  const custSearchTimeoutRef = useRef<number | null>(null);
  const catalogReqSeqRef = useRef(0);
  const ordersReqSeqRef = useRef(0);
  const shiftReqSeqRef = useRef(0);

  const loadCatalog = useCallback(async () => {
    if (!branchId) return;
    const seq = ++catalogReqSeqRef.current;
    setCatalogLoading(true);
    setCatalogError(null);
    try {
      const data = await apiClient.getPosCatalog(branchId);
      if (seq !== catalogReqSeqRef.current) return;
      setCatalog(data);
      setSelectedTableId((prev) => {
        if (prev && data.tables.some((tb) => tb.id === prev)) return prev;
        return data.tables.find((tb) => tb.status === 'available')?.id ?? data.tables[0]?.id ?? null;
      });
    } catch (err) {
      if (seq !== catalogReqSeqRef.current) return;
      setCatalogError(err instanceof ApiError ? err.message : t('تعذر تحميل القائمة', 'Failed to load catalog'));
    } finally {
      if (seq === catalogReqSeqRef.current) {
        setCatalogLoading(false);
      }
    }
  }, [branchId, t]);

  const loadOrdersAndInvoices = useCallback(async () => {
    if (!branchId) return;
    const seq = ++ordersReqSeqRef.current;
    setOrdersLoading(true);
    try {
      const [ordList, invList, drvList] = await Promise.all([
        apiClient.listPosOrders(branchId, 'all'),
        apiClient.listPosInvoices(branchId),
        apiClient.listDeliveryDrivers(branchId).catch(() => [] as DeliveryDriverRecord[]),
      ]);
      if (seq !== ordersReqSeqRef.current) return;
      setOrders(ordList);
      setInvoices(invList);
      setDriversList(drvList);
    } catch (err) {
      if (seq !== ordersReqSeqRef.current) return;
      if (err instanceof ApiError) {
        pushToast(err.message, 'bad');
      }
    } finally {
      if (seq === ordersReqSeqRef.current) {
        setOrdersLoading(false);
      }
    }
  }, [branchId, pushToast]);

  const loadDriversList = useCallback(async () => {
    if (!branchId) return;
    try {
      const [activeRows, allRows] = await Promise.all([
        apiClient.listDeliveryDrivers(branchId, false),
        apiClient.listDeliveryDrivers(branchId, true),
      ]);
      setDriversList(activeRows);
      setDriversAllList(allRows);
    } catch {
      // ignore non-critical driver autocomplete load failures
    }
  }, [branchId]);

  const loadShiftSummary = useCallback(async () => {
    if (!branchId) return;
    const seq = ++shiftReqSeqRef.current;
    setShiftLoading(true);
    try {
      const [activePayload, history, printers] = await Promise.all([
        apiClient.getActiveShift(branchId),
        apiClient.listShifts(branchId, 40),
        userRole === 'cashier' ? apiClient.getPrinters(branchId).catch(() => [] as PrinterRecord[]) : Promise.resolve([] as PrinterRecord[]),
      ]);
      if (seq !== shiftReqSeqRef.current) return;
      setActiveShiftData(activePayload);
      setShiftsHistory(history);
      setBranchPrinters(printers);
    } catch (err) {
      if (seq !== shiftReqSeqRef.current) return;
      if (err instanceof ApiError) {
        pushToast(err.message, 'bad');
      }
    } finally {
      if (seq === shiftReqSeqRef.current) {
        setShiftLoading(false);
      }
    }
  }, [branchId, pushToast, userRole]);

  useEffect(() => {
    if (!branchId) {
      hydratedBranchRef.current = null;
      return;
    }
    const key = posDraftStorageKey(branchId);
    if (key && hydratedBranchRef.current !== branchId) {
      hydratedBranchRef.current = branchId;
      try {
        const raw = window.sessionStorage.getItem(key);
        if (raw) {
          const parsed = JSON.parse(raw) as Partial<PersistedPosDraft>;
          if (Array.isArray(parsed.cart)) {
            setCart(
              parsed.cart.map((entry) => {
                const modifiers = Array.isArray(entry.modifiers) ? entry.modifiers : [];
                const unitPrice = Number(entry.unitPrice) || 0;
                const modSum = modifiers.reduce((s, m) => s + (Number(m.price) || 0), 0);
                const baseUnitPrice =
                  typeof entry.baseUnitPrice === 'number'
                    ? entry.baseUnitPrice
                    : Math.max(0, round2(unitPrice - modSum));
                return {
                  ...entry,
                  modifiers,
                  baseUnitPrice,
                  notes: typeof entry.notes === 'string' ? entry.notes : '',
                };
              }),
            );
          }
          if (parsed.orderType) setOrderType(parsed.orderType);
          if (parsed.selectedTableId !== undefined) setSelectedTableId(parsed.selectedTableId);
          if (typeof parsed.customerName === 'string') setCustomerName(parsed.customerName);
          if (typeof parsed.customerPhone === 'string') setCustomerPhone(parsed.customerPhone);
          if (typeof parsed.customerAddress === 'string') setCustomerAddress(parsed.customerAddress);
          if (typeof parsed.driverName === 'string') setDriverName(parsed.driverName);
          if (typeof parsed.orderNotes === 'string') setOrderNotes(parsed.orderNotes);
          if (typeof parsed.discountInput === 'string') setDiscountInput(parsed.discountInput);
          if (typeof parsed.discountReason === 'string') setDiscountReason(parsed.discountReason);
          if (parsed.editingOrder !== undefined) setEditingOrder(parsed.editingOrder ?? null);
        }
      } catch {
        // ignore corrupted draft payload
      }
    }
  }, [branchId]);

  useEffect(() => {
    const key = posDraftStorageKey(branchId);
    if (!key || hydratedBranchRef.current !== branchId) return;
    const isPristine =
      cart.length === 0 &&
      !editingOrder &&
      !customerName &&
      !customerPhone &&
      !customerAddress &&
      !driverName &&
      !orderNotes &&
      discountInput === '0' &&
      !discountReason;
    try {
      if (isPristine) {
        window.sessionStorage.removeItem(key);
      } else {
        const draft: PersistedPosDraft = {
          cart,
          orderType,
          selectedTableId,
          customerName,
          customerPhone,
          customerAddress,
          driverName,
          orderNotes,
          discountInput,
          discountReason,
          editingOrder,
        };
        window.sessionStorage.setItem(key, JSON.stringify(draft));
      }
    } catch {
      // ignore storage quota failures
    }
  }, [
    branchId,
    cart,
    orderType,
    selectedTableId,
    customerName,
    customerPhone,
    customerAddress,
    driverName,
    orderNotes,
    discountInput,
    discountReason,
    editingOrder,
  ]);

  useEffect(() => {
    if (!branchId) return;
    if (tab === 'pos') {
      void loadCatalog();
      void loadOrdersAndInvoices();
      void loadShiftSummary();
    } else if (tab === 'orders') {
      void loadOrdersAndInvoices();
    } else if (tab === 'drivers') {
      void loadDriversList();
      void loadOrdersAndInvoices();
    } else if (tab === 'shift') {
      void loadShiftSummary();
    }
  }, [tab, branchId, loadCatalog, loadOrdersAndInvoices, loadDriversList, loadShiftSummary]);

  const wsState = useRealtimeReload(
    (ev) =>
      (ev.branch_id === 0 || branchId === null || ev.branch_id === branchId) &&
      (ev.event === 'order_created' ||
        ev.event === 'order_status_changed' ||
        ev.event === 'order_paid' ||
        ev.event === 'order_cancelled' ||
        ev.event === 'invoice_cancelled' ||
        ev.event === 'table_updated' ||
        ev.event === 'reservation_updated' ||
        ev.event === 'inventory_updated' ||
        ev.event === 'availability_updated' ||
        ev.event === 'catalog_updated' ||
        ev.event === 'settings_updated' ||
        ev.event === 'currency_updated' ||
        ev.event === 'shift_updated' ||
        ev.event === 'drivers_updated' ||
        ev.event === 'branch_updated'),
    () => {
      if (tab === 'pos') {
        void loadCatalog();
        void loadOrdersAndInvoices();
        void loadShiftSummary();
      }
      if (tab === 'orders') void loadOrdersAndInvoices();
      if (tab === 'drivers') {
        void loadDriversList();
        void loadOrdersAndInvoices();
      }
      if (tab === 'shift') void loadShiftSummary();
    },
    150,
  );

  useEffect(() => {
    return () => {
      if (shiftReportPdfRef.current) {
        URL.revokeObjectURL(shiftReportPdfRef.current);
        shiftReportPdfRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    if (!shiftReportTarget || !branchId) return;
    let active = true;
    setShiftReportLoading(true);
    void apiClient
      .getShiftReportPrintHtml(shiftReportTarget.shift.id, {
        branchId,
        printerId: shiftReportPrinterId,
        format: shiftReportFormat,
      })
      .then((res) => {
        if (!active) return;
        setShiftReportHtml(res.html);
        setShiftReportEngine(res.preview_engine ?? 'html-fallback');
        if (res.pdf_base64) {
          const raw = window.atob(res.pdf_base64);
          const bytes = new Uint8Array(raw.length);
          for (let i = 0; i < raw.length; i += 1) {
            bytes[i] = raw.charCodeAt(i);
          }
          const url = URL.createObjectURL(new Blob([bytes], { type: 'application/pdf' }));
          if (shiftReportPdfRef.current) {
            URL.revokeObjectURL(shiftReportPdfRef.current);
          }
          shiftReportPdfRef.current = url;
          setShiftReportPdfUrl(url);
        } else {
          if (shiftReportPdfRef.current) {
            URL.revokeObjectURL(shiftReportPdfRef.current);
            shiftReportPdfRef.current = null;
          }
          setShiftReportPdfUrl(null);
        }
      })
      .catch(() => {
        if (active) setShiftReportHtml('');
      })
      .finally(() => {
        if (active) setShiftReportLoading(false);
      });
    return () => {
      active = false;
    };
  }, [shiftReportTarget, shiftReportFormat, shiftReportPrinterId, branchId]);

  useEffect(() => {
    if (!catalog?.products) return;
    setCart((prev) => {
      const res = reconcileCartWithCatalog(
        prev,
        catalog.products,
        catalog.modifier_groups ?? [],
      );
      if (!res.changed) return prev;
      if (res.priceChangedCount > 0 || res.removedCount > 0) {
        pushToast(
          t(
            'تم تحديث أسعار أو توفر بعض أصناف السلة تلقائياً',
            'Cart prices or availability synced automatically',
          ),
          'warn',
        );
      }
      return res.nextLines;
    });
  }, [catalog?.products, catalog?.modifier_groups, pushToast, t]);

  useEffect(() => {
    if (tab !== 'pos') return;
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === 'F2') {
        e.preventDefault();
        searchRef.current?.focus();
      }
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [tab]);

  const filteredProducts = useMemo(() => {
    if (!catalog) return [];
    const q = search.trim().toLowerCase();
    return catalog.products.filter((prod) => {
      if (selectedCategoryId !== 'all' && prod.category_id !== selectedCategoryId) {
        return false;
      }
      if (!q) return true;
      return `${prod.name} ${prod.description ?? ''} ${prod.category ?? ''} #${prod.id}`
        .toLowerCase()
        .includes(q);
    });
  }, [catalog, selectedCategoryId, search]);

  useEffect(() => {
    setPosPage(1);
  }, [search, selectedCategoryId]);

  const paginatedProducts = useMemo(() => {
    const start = (posPage - 1) * posPageSize;
    return filteredProducts.slice(start, start + posPageSize);
  }, [filteredProducts, posPage, posPageSize]);

  const enforceStockLimits =
    (catalog?.config.inventory_enabled ?? true) &&
    !(catalog?.config.allow_negative_stock ?? false);
  const shiftRequiredAndMissing =
    !readOnly &&
    userRole === 'cashier' &&
    Boolean(catalog?.config.require_open_shift_for_sales) &&
    !activeShiftData?.active_shift;

  function upsertConfiguredCartItem(
    product: PosProduct,
    variant: PosVariant | null,
    modifiers: SelectedCartModifier[],
    noteText: string,
    replaceKey?: string,
  ) {
    if (shiftRequiredAndMissing) {
      pushToast(
        t('يرجى فتح وردية جديدة أولاً قبل إضافة أصناف وبدء البيع', 'Please open a cashier shift before selling'),
        'warn',
      );
      setOpenShiftDialogOpen(true);
      return;
    }
    if (variant && !variant.is_available) {
      pushToast(t('هذا الحجم غير متاح حالياً', 'Variant unavailable'), 'warn');
      return;
    }

    const modifierIds = modifiers.map((m) => m.id);
    const key = buildCartLineKey(product.id, variant ? variant.id : null, modifierIds);
    const baseUnitPrice = Number(variant ? variant.price : product.base_price) || 0;
    const modSum = modifiers.reduce((s, m) => s + (Number(m.price) || 0), 0);
    const unitPrice = round2(baseUnitPrice + modSum);
    const stockQty = variant ? (variant.available_servings ?? variant.stock_qty) : null;
    const checkStock = enforceStockLimits && product.track_inventory;
    const sizeLabel = variant ? variant.size : t('قياسي', 'Standard');
    const stepDefault = product.sell_by_weight ? 0.5 : 1;

    setCart((prev) => {
      if (replaceKey) {
        const editedLine = prev.find((item) => item.key === replaceKey);
        if (!editedLine) return prev;
        const targetConflict = replaceKey !== key ? prev.find((item) => item.key === key) : undefined;
        if (targetConflict) {
          const mergedQty = Math.round((targetConflict.quantity + editedLine.quantity) * 1000) / 1000;
          return prev
            .filter((item) => item.key !== replaceKey)
            .map((item) =>
              item.key === key
                ? {
                    ...item,
                    quantity: mergedQty,
                    notes: noteText.trim() || item.notes,
                  }
                : item,
            );
        }
        return prev.map((item) =>
          item.key === replaceKey
            ? {
                ...item,
                key,
                variantId: variant ? variant.id : null,
                variantSize: sizeLabel,
                baseUnitPrice,
                unitPrice,
                modifiers,
                stockQty,
                stockUnit: variant?.stock_unit || product.stock_unit,
                notes: noteText,
              }
            : item,
        );
      }

      const existing = prev.find((item) => item.key === key);
      if (existing) {
        const nextQty = Math.round((existing.quantity + stepDefault) * 1000) / 1000;
        if (checkStock && stockQty !== null && nextQty > stockQty) {
          pushToast(
            t(`الحد الأقصى بالمخزون هو ${formatQty(stockQty)}`, `Max stock reached (${formatQty(stockQty)})`),
            'warn',
          );
          return prev;
        }
        return prev.map((item) =>
          item.key === key ? { ...item, quantity: nextQty } : item,
        );
      }

      if (checkStock && stockQty !== null && stockQty <= 0) {
        pushToast(t('نفذت الكمية من المخزون', 'Out of stock'), 'warn');
        return prev;
      }

      return [
        ...prev,
        {
          key,
          productId: product.id,
          variantId: variant ? variant.id : null,
          productName: product.name,
          variantSize: sizeLabel,
          baseUnitPrice,
          unitPrice,
          modifiers,
          stockQty,
          trackInventory: product.track_inventory,
          sellByWeight: product.sell_by_weight,
          stockUnit: variant?.stock_unit || product.stock_unit,
          requiresBarista: product.requires_barista ?? true,
          quantity: stepDefault,
          notes: noteText,
        },
      ];
    });
  }

  function addVariantToCart(product: PosProduct, variant: PosVariant | null) {
    if (product.is_available === false) return;
    if (shiftRequiredAndMissing) {
      pushToast(
        t('يرجى فتح وردية جديدة أولاً قبل إضافة أصناف وبدء البيع', 'Please open a cashier shift before selling'),
        'warn',
      );
      setOpenShiftDialogOpen(true);
      return;
    }
    const groups = catalog?.modifier_groups ?? [];
    if (productHasRequiredModifiers(product, groups)) {
      setCustomizeDialogState({
        product,
        initialVariantId: variant ? variant.id : null,
        initialModifierIds: [],
        initialNotes: '',
      });
      return;
    }
    upsertConfiguredCartItem(product, variant, [], '');
  }

  function handleProductCardClick(product: PosProduct) {
    if (product.is_available === false) return;
    if (shiftRequiredAndMissing) {
      pushToast(
        t('يرجى فتح وردية جديدة أولاً قبل إضافة أصناف وبدء البيع', 'Please open a cashier shift before selling'),
        'warn',
      );
      setOpenShiftDialogOpen(true);
      return;
    }
    const groups = catalog?.modifier_groups ?? [];
    const hasRequired = productHasRequiredModifiers(product, groups);
    const hasMultiVariants = product.use_variants || product.variants.length > 1;
    const preferred =
      product.variants.find((v) => {
        const eff = v.available_servings ?? v.stock_qty;
        return v.is_available && (!enforceStockLimits || !product.track_inventory || eff === null || eff > 0);
      }) ?? product.variants[0] ?? null;

    if (hasMultiVariants || hasRequired) {
      setCustomizeDialogState({
        product,
        initialVariantId: preferred ? preferred.id : null,
        initialModifierIds: [],
        initialNotes: '',
      });
      return;
    }

    upsertConfiguredCartItem(product, preferred, [], '');
  }

  function updateCartItemNote(key: string, note: string) {
    setCart((prev) => prev.map((item) => (item.key === key ? { ...item, notes: note } : item)));
  }

  function startEditingOrderInCart(order: OrderDetail) {
    const mergedMap = new Map<string, CartEntry>();
    for (const it of order.items) {
      const catProduct = catalog?.products.find((p) => p.id === it.product_id);
      const catVariant =
        it.product_variant_id != null
          ? catProduct?.variants.find((v) => v.id === it.product_variant_id) ?? null
          : null;
      const modifiers: SelectedCartModifier[] = (it.modifiers ?? []).map((m) => ({
        id: m.modifier_option_id ?? 0,
        name: m.modifier_name,
        price: Number(m.price) || 0,
      })).filter((m) => m.id > 0);
      const unitPrice = Number(it.price) || 0;
      const modSum = modifiers.reduce((s, m) => s + m.price, 0);
      const lineKey = buildCartLineKey(
        it.product_id,
        it.product_variant_id,
        modifiers.map((m) => m.id),
      );
      const qty = Number(it.quantity) || 1;
      const existing = mergedMap.get(lineKey);
      if (existing) {
        existing.quantity = round2(existing.quantity + qty);
        if (!existing.notes && it.notes) existing.notes = it.notes;
      } else {
        mergedMap.set(lineKey, {
          key: lineKey,
          productId: it.product_id,
          variantId: it.product_variant_id,
          productName: it.product_name,
          variantSize: it.variant_size ?? t('قياسي', 'Standard'),
          baseUnitPrice: Math.max(0, round2(unitPrice - modSum)),
          unitPrice,
          modifiers,
          stockQty: catVariant ? (catVariant.available_servings ?? catVariant.stock_qty) : null,
          trackInventory: catProduct?.track_inventory ?? true,
          sellByWeight: catProduct?.sell_by_weight ?? false,
          stockUnit: catVariant?.stock_unit || catProduct?.stock_unit || 'piece',
          requiresBarista: catProduct?.requires_barista ?? true,
          quantity: qty,
          notes: it.notes ?? '',
        });
      }
    }
    const hydrated = Array.from(mergedMap.values());
    const noteMap: Record<string, boolean> = {};
    hydrated.forEach((entry) => {
      if (entry.notes.trim()) noteMap[entry.key] = true;
    });
    setExpandedItemNotes(noteMap);
    setCart(hydrated);
    setEditingOrder(order);
    setOrderType(order.order_type);
    setSelectedTableId(order.table_id ?? null);
    setCustomerName(order.customer_name ?? '');
    setCustomerPhone(order.customer_phone ?? '');
    setCustomerAddress(order.customer_address ?? '');
    setDriverName(order.driver_name ?? '');
    setOrderNotes(order.notes ?? '');
    setDiscountInput('0');
    setDiscountReason('');
    setAuthorizedManager(null);
    setDeliveryExpanded(true);
    pushToast(
      t(
        `تم إرجاع الطلب #${order.daily_order_number ?? order.id} إلى السلة للتعديل`,
        `Loaded Order #${order.daily_order_number ?? order.id} into cart for editing`,
      ),
      'info',
    );
    onNavigateTab?.('overview');
  }

  function updateCartQty(key: string, delta: number) {
    setCart((prev) =>
      prev
        .map((item) => {
          if (item.key !== key) return item;
          const next = Math.round((item.quantity + delta) * 1000) / 1000;
          if (next <= 0) return null;
          const checkStock = enforceStockLimits && (item.trackInventory ?? true);
          if (checkStock && item.stockQty !== null && next > item.stockQty) {
            pushToast(
              t(`المتاح في المخزون: ${formatQty(item.stockQty)}`, `Available stock: ${formatQty(item.stockQty)}`),
              'warn',
            );
            return item;
          }
          return { ...item, quantity: next };
        })
        .filter((x): x is CartEntry => x !== null),
    );
  }

  function setCartExactQty(key: string, rawQty: number) {
    if (!Number.isFinite(rawQty)) return;
    const next = Math.round(rawQty * 1000) / 1000;
    if (next <= 0) {
      setCart((prev) => prev.filter((item) => item.key !== key));
      return;
    }
    setCart((prev) =>
      prev.map((item) => {
        if (item.key !== key) return item;
        const checkStock = enforceStockLimits && (item.trackInventory ?? true);
        if (checkStock && item.stockQty !== null && next > item.stockQty) {
          pushToast(
            t(`المتاح في المخزون: ${formatQty(item.stockQty)}`, `Available stock: ${formatQty(item.stockQty)}`),
            'warn',
          );
          return item;
        }
        return { ...item, quantity: next };
      }),
    );
  }

  const totals = useMemo(() => {
    const subtotal = round2(cart.reduce((sum, item) => sum + item.unitPrice * item.quantity, 0));
    const parsedDiscount = Math.max(0, Number(discountInput) || 0);
    const discount = Math.min(subtotal, round2(parsedDiscount));
    const taxable = round2(subtotal - discount);
    const taxRate = Number(catalog?.config.tax_rate ?? 0);
    const serviceRate = Number(catalog?.config.service_fee_rate ?? 0);
    const taxAmount = round2((taxable * taxRate) / 100);
    const serviceCharge = round2((taxable * serviceRate) / 100);
    const finalTotal = round2(taxable + taxAmount + serviceCharge);
    const itemCount = cart.reduce((sum, item) => sum + item.quantity, 0);
    const hasBaristaItems = cart.some((item) => item.requiresBarista);
    return {
      subtotal,
      discount,
      taxRate,
      taxAmount,
      serviceRate,
      serviceCharge,
      finalTotal,
      itemCount,
      hasBaristaItems,
    };
  }, [cart, discountInput, catalog]);

  const activePaymentMethods = useMemo(
    () => getActivePaymentMethods(catalog?.config.payment_methods),
    [catalog?.config.payment_methods],
  );

  useEffect(() => {
    if (!activePaymentMethods.some((m) => m.code === paymentMethod)) {
      setPaymentMethod(activePaymentMethods[0]?.code ?? 'cash');
    }
  }, [activePaymentMethods, paymentMethod]);

  const invoiceMethodFilterOptions = useMemo(() => {
    const map = new Map<string, string>();
    for (const m of catalog?.config.payment_methods ?? []) {
      map.set(m.code, isAr ? m.label_ar || m.label_en : m.label_en || m.label_ar);
    }
    for (const inv of invoices) {
      if (!map.has(inv.payment_method)) {
        map.set(
          inv.payment_method,
          resolvePaymentMethodLabel(inv.payment_method, catalog?.config.payment_methods, isAr),
        );
      }
    }
    if (!map.has('cash')) {
      map.set('cash', t('نقدي', 'Cash'));
    }
    return Array.from(map.entries());
  }, [catalog?.config.payment_methods, invoices, isAr, t]);

  const paymentBreakdown = useMemo(() => {
    if (!payingOrderTarget) {
      return {
        subtotal: totals.subtotal,
        discount: totals.discount,
        taxRate: totals.taxRate,
        taxAmount: totals.taxAmount,
        serviceRate: totals.serviceRate,
        serviceCharge: totals.serviceCharge,
        total: totals.finalTotal,
      };
    }
    const subtotal = round2(Number(payingOrderTarget.amount) || 0);
    const discount = Math.min(subtotal, round2(Math.max(0, Number(discountInput) || 0)));
    const taxable = round2(subtotal - discount);
    const taxRate = Number(catalog?.config.tax_rate ?? 0);
    const taxAmount = round2((taxable * taxRate) / 100);
    const serviceRate = Number(catalog?.config.service_fee_rate ?? 0);
    const serviceCharge = round2((taxable * serviceRate) / 100);
    return {
      subtotal,
      discount,
      taxRate,
      taxAmount,
      serviceRate,
      serviceCharge,
      total: round2(taxable + taxAmount + serviceCharge),
    };
  }, [payingOrderTarget, totals, discountInput, catalog]);

  const paymentDueTotal = paymentBreakdown.total;

  useEffect(() => {
    if (paymentDialogOpen && payingOrderTarget && !cashTenderedDirty) {
      setCashTendered(paymentDueTotal.toFixed(2));
    }
  }, [paymentDialogOpen, payingOrderTarget, cashTenderedDirty, paymentDueTotal]);

  const inlineCashChange = useMemo(() => {
    const tendered = Number(cashTendered);
    if (!Number.isFinite(tendered) || tendered <= 0) return 0;
    return round2(tendered - totals.finalTotal);
  }, [cashTendered, totals.finalTotal]);

  const changeAmount = useMemo(() => {
    const tendered = Number(cashTendered);
    if (!Number.isFinite(tendered) || tendered <= 0) return 0;
    return round2(tendered - paymentDueTotal);
  }, [cashTendered, paymentDueTotal]);

  const selectedTable = useMemo(
    () => catalog?.tables.find((tb) => tb.id === selectedTableId) ?? null,
    [catalog?.tables, selectedTableId],
  );

  const tableLocations = useMemo(() => {
    const set = new Set<string>();
    (catalog?.tables ?? []).forEach((tb) => {
      if (tb.location && tb.location.trim()) set.add(tb.location.trim());
    });
    return Array.from(set);
  }, [catalog?.tables]);

  const filteredPickerTables = useMemo(() => {
    const q = tablePickerSearch.trim().toLowerCase();
    return [...(catalog?.tables ?? [])]
      .sort((a, b) => a.number - b.number)
      .filter((tb) => {
        if (tablePickerStatus !== 'all' && tb.status !== tablePickerStatus) return false;
        if (tablePickerLocation !== 'all' && (tb.location?.trim() ?? '') !== tablePickerLocation) {
          return false;
        }
        if (!q) return true;
        return (
          String(tb.number).includes(q) ||
          (tb.location ?? '').toLowerCase().includes(q) ||
          String(tb.capacity).includes(q)
        );
      });
  }, [catalog?.tables, tablePickerSearch, tablePickerStatus, tablePickerLocation]);

  const resetCartState = useCallback(() => {
    setCart([]);
    setEditingOrder(null);
    setExpandedItemNotes({});
    setDiscountInput('0');
    setDiscountReason('');
    setCashTendered('');
    setAuthorizedManager(null);
    setOrderNotes('');
    setCustomerName('');
    setCustomerPhone('');
    setCustomerAddress('');
    setDriverName('');
    setCustomerSuggestions([]);
    const key = posDraftStorageKey(branchId);
    if (key) {
      try {
        window.sessionStorage.removeItem(key);
      } catch {
        // ignore storage errors
      }
    }
  }, [branchId]);

  useEffect(() => {
    if (payingOrderTarget) {
      const latest = orders.find((o) => o.id === payingOrderTarget.id);
      if (
        latest &&
        (latest.payment_status === 'paid' ||
          latest.status === 'completed' ||
          latest.status === 'cancelled')
      ) {
        setPaymentDialogOpen(false);
        setPayingOrderTarget(null);
        pushToast(t('تم سداد هذا الطلب أو إغلاقه بالفعل', 'This order was already settled'), 'info');
      }
    }
    if (editingOrder) {
      const latestEditing = orders.find((o) => o.id === editingOrder.id);
      if (
        latestEditing &&
        (latestEditing.status === 'cancelled' ||
          (editingOrder.status !== 'completed' && latestEditing.status === 'completed') ||
          (editingOrder.payment_status !== 'paid' && latestEditing.payment_status === 'paid'))
      ) {
        resetCartState();
        pushToast(t('تم سداد هذا الطلب أو إغلاقه بالفعل', 'This order was already settled'), 'info');
      }
    }
  }, [orders, payingOrderTarget, editingOrder, resetCartState, pushToast, t]);

  function triggerCustomerSearch(queryText: string) {
    if (!branchId) return;
    if (custSearchTimeoutRef.current) {
      window.clearTimeout(custSearchTimeoutRef.current);
    }
    const q = queryText.trim();
    if (q.length < 2) {
      setCustomerSuggestions([]);
      return;
    }
    custSearchTimeoutRef.current = window.setTimeout(async () => {
      try {
        const res = await apiClient.searchDeliveryCustomers(q, branchId);
        setCustomerSuggestions(res);
      } catch {
        setCustomerSuggestions([]);
      }
    }, 250);
  }

  function openPayOrderDialog(order: OrderDetail) {
    if (readOnly) return;
    if (shiftRequiredAndMissing) {
      pushToast(
        t('يرجى فتح وردية جديدة أولاً قبل تحصيل الفواتير', 'Open a cashier shift before collecting payment'),
        'warn',
      );
      setOpenShiftDialogOpen(true);
      return;
    }
    const sub = round2(Number(order.amount) || 0);
    const taxRate = Number(catalog?.config.tax_rate ?? 0);
    const serviceRate = Number(catalog?.config.service_fee_rate ?? 0);
    const dueTotal = round2(sub + round2((sub * taxRate) / 100) + round2((sub * serviceRate) / 100));
    setPayingOrderTarget(order);
    setPaymentMethod(activePaymentMethods[0]?.code ?? 'cash');
    setDiscountInput('0');
    setDiscountReason('');
    setAuthorizedManager(null);
    setCashTenderedDirty(false);
    setCashTendered(dueTotal.toFixed(2));
    setPaymentDialogOpen(true);
  }

  async function submitManagerAuth(actionOverride?: 'discount' | 'cancel_invoice') {
    if (!branchId) return;
    const action = actionOverride ?? mgrAuthAction;
    setMgrAuthBusy(true);
    try {
      const res = await apiClient.verifyManagerAuthorization({
        branch_id: branchId,
        username: mgrUsername.trim(),
        password: mgrPassword,
        action,
      });
      if (action === 'discount') {
        const discVal = payingOrderTarget
          ? round2(Math.max(0, Number(discountInput) || 0)).toFixed(2)
          : totals.discount.toFixed(2);
        setAuthorizedManager({ name: res.manager_name, amount: discVal });
        setMgrAuthOpen(false);
        setMgrPassword('');
        pushToast(t(`تم اعتماد الخصم بواسطة ${res.manager_name}`, `Approved by ${res.manager_name}`), 'good');
      }
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل التحقق من المدير', 'Verification failed'), 'bad');
    } finally {
      setMgrAuthBusy(false);
    }
  }

  async function handleConfirmCancelInvoice(approvalRequestId?: number) {
    if (!cancelInvoiceTarget || !branchId) return;
    setSubmitting(true);
    try {
      await apiClient.cancelPosInvoice(cancelInvoiceTarget.id, {
        branch_id: branchId,
        reason: cancelInvReason.trim() || undefined,
        manager_username: userRole === 'cashier' && !approvalRequestId ? mgrUsername.trim() : undefined,
        manager_password: userRole === 'cashier' && !approvalRequestId ? mgrPassword : undefined,
        approval_request_id: approvalRequestId,
      });
      pushToast(t('تم إلغاء الفاتورة', 'Invoice cancelled'), 'good');
      setCancelInvoiceTarget(null);
      setCancelInvReason('');
      setMgrUsername('');
      setMgrPassword('');
      await loadOrdersAndInvoices();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إلغاء الفاتورة', 'Cancel invoice failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleConfirmPayment() {
    if (!branchId || readOnly) return;
    if (shiftRequiredAndMissing) {
      pushToast(t('يجب فتح وردية جديدة أولاً قبل التحصيل', 'Open a shift before payment'), 'warn');
      setOpenShiftDialogOpen(true);
      return;
    }
    const discVal = payingOrderTarget
      ? round2(Math.max(0, Number(discountInput) || 0))
      : totals.discount;
    if (
      discVal > 0 &&
      userRole === 'cashier' &&
      (!authorizedManager || authorizedManager.amount !== discVal.toFixed(2))
    ) {
      setMgrAuthAction('discount');
      setMgrAuthOpen(true);
      return;
    }
    const parsedPaid = Number(cashTendered);
    const resolvedPaidStr =
      paymentMethod === 'cash' && Number.isFinite(parsedPaid) && parsedPaid > 0
        ? round2(parsedPaid).toFixed(2)
        : undefined;
    setSubmitting(true);
    try {
      let issued: InvoiceReceipt;
      if (payingOrderTarget) {
        issued = await apiClient.payPosOrder(payingOrderTarget.id, {
          branch_id: branchId,
          payment_method: paymentMethod,
          discount: round2(Math.max(0, Number(discountInput) || 0)).toFixed(2),
          discount_reason: discountReason.trim() || undefined,
          amount_paid: resolvedPaidStr,
          approval_request_id: discVal > 0 ? authorizedManager?.approvalRequestId : undefined,
        });
        pushToast(
          t(`تم سداد الطلب وإصدار الفاتورة #${issued.id}`, `Paid order — Invoice #${issued.id}`),
          'good',
        );
        await loadOrdersAndInvoices();
        await loadCatalog();
      } else {
        issued = await apiClient.directPosCheckout({
          branch_id: branchId,
          order_type: orderType,
          table_id: orderType === 'dine_in' ? selectedTableId : null,
          customer_name: customerName.trim() || undefined,
          customer_phone: customerPhone.trim() || undefined,
          customer_address: customerAddress.trim() || undefined,
          driver_name: orderType === 'delivery' ? driverName.trim() || undefined : undefined,
          payment_method: paymentMethod,
          discount: totals.discount.toFixed(2),
          discount_reason: discountReason.trim() || undefined,
          amount_paid: resolvedPaidStr,
          notes: orderNotes.trim() || undefined,
          approval_request_id: discVal > 0 ? authorizedManager?.approvalRequestId : undefined,
          items: cart.map((entry) => ({
            product_id: entry.productId,
            variant_id: entry.variantId,
            quantity: entry.quantity,
            notes: entry.notes.trim() || undefined,
            modifier_option_ids: (entry.modifiers ?? []).map((m) => m.id).filter((id) => id > 0),
          })),
        });
        pushToast(t(`تم إصدار الفاتورة #${issued.id}`, `Issued Invoice #${issued.id}`), 'good');
        resetCartState();
        await Promise.all([loadCatalog(), loadOrdersAndInvoices()]);
      }
      setPaymentDialogOpen(false);
      setPayingOrderTarget(null);
      setLastIssuedReceipt(issued);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل تحصيل الفاتورة', 'Payment failed'), 'bad');
      if (err instanceof ApiError && err.status === 409 && payingOrderTarget) {
        void loadOrdersAndInvoices();
      }
    } finally {
      setSubmitting(false);
    }
  }

  async function handleOneScreenDirectCheckout() {
    if (!branchId || readOnly || cart.length === 0) return;
    if (shiftRequiredAndMissing) {
      pushToast(t('يجب فتح وردية جديدة أولاً قبل البيع', 'Open a shift before selling'), 'warn');
      setOpenShiftDialogOpen(true);
      return;
    }
    const discVal = totals.discount;
    if (
      discVal > 0 &&
      userRole === 'cashier' &&
      (!authorizedManager || authorizedManager.amount !== discVal.toFixed(2))
    ) {
      pushToast(
        t('أدخل اعتماد المدير أسفل السلة للموافقة على الخصم أولاً', 'Authorize discount with manager credentials first'),
        'warn',
      );
      return;
    }

    const parsedPaid = Number(cashTendered);
    const resolvedPaidStr =
      paymentMethod === 'cash' && Number.isFinite(parsedPaid) && parsedPaid > 0
        ? round2(parsedPaid).toFixed(2)
        : undefined;

    setSubmitting(true);
    try {
      const issued = await apiClient.directPosCheckout({
        branch_id: branchId,
        order_type: orderType,
        table_id: orderType === 'dine_in' ? selectedTableId : null,
        customer_name: customerName.trim() || undefined,
        customer_phone: customerPhone.trim() || undefined,
        customer_address: customerAddress.trim() || undefined,
        driver_name: orderType === 'delivery' ? driverName.trim() || undefined : undefined,
        payment_method: paymentMethod,
        discount: totals.discount.toFixed(2),
        discount_reason: discountReason.trim() || undefined,
        amount_paid: resolvedPaidStr,
        notes: orderNotes.trim() || undefined,
        approval_request_id: discVal > 0 ? authorizedManager?.approvalRequestId : undefined,
        items: cart.map((entry) => ({
          product_id: entry.productId,
          variant_id: entry.variantId,
          quantity: entry.quantity,
          notes: entry.notes.trim() || undefined,
          modifier_option_ids: (entry.modifiers ?? []).map((m) => m.id).filter((id) => id > 0),
        })),
      });
      setLastIssuedReceipt(issued);
      pushToast(
        orderType === 'takeaway' && totals.hasBaristaItems
          ? catalog?.config.barista_workflow_mode === 'ticket_only'
            ? t(
                `تم التحصيل وإغلاق الطلب (#${issued.id}) وطباعة بون المطبخ`,
                `Paid, closed (#${issued.id}) & printed kitchen slip`,
              )
            : t(
                `تم التحصيل (#${issued.id}) وإرسال الطلب للباريستا`,
                `Paid (#${issued.id}) & sent to Barista`,
              )
          : orderType === 'delivery'
            ? t(
                `تم إصدار فاتورة التوصيل المدفوعة مقدماً (#${issued.id}) وإرسالها للباريستا`,
                `Prepaid delivery (#${issued.id}) sent to Barista`,
              )
            : t(`تم تحصيل وإغلاق الفاتورة #${issued.id}`, `Paid & closed Invoice #${issued.id}`),
        'good',
      );
      resetCartState();
      await Promise.all([loadCatalog(), loadOrdersAndInvoices()]);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل إتمام العملية', 'Checkout failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleAssignDriverOnly(order: OrderDetail) {
    if (!branchId || readOnly) return;
    const driver = (driverDrafts[order.id] ?? order.driver_name ?? '').trim();
    if (!driver) {
      pushToast(t('أدخل اسم الطيّار أولاً', 'Enter driver name first'), 'warn');
      return;
    }
    setSubmitting(true);
    try {
      const updated = await apiClient.updateOrderDriver(order.id, driver, branchId);
      pushToast(
        t(
          `تم تعيين الطيّار (${driver}) للطلب #${updated.daily_order_number ?? updated.id}`,
          `Assigned driver ${driver} to Order #${updated.daily_order_number ?? updated.id}`,
        ),
        'good',
      );
      if (orderDetailsTarget?.id === order.id) {
        setOrderDetailsTarget(updated);
      }
      await Promise.all([loadOrdersAndInvoices(), loadDriversList()]);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ اسم الطيّار', 'Failed to update driver'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleAddDriverToDirectory() {
    if (!branchId || !newDriverName.trim()) {
      pushToast(t('أدخل اسم الطيّار', 'Enter driver name'), 'warn');
      return;
    }
    setDriverManageBusy(true);
    try {
      const created = await apiClient.createDeliveryDriver({
        branch_id: branchId,
        name: newDriverName.trim(),
        phone: newDriverPhone.trim() || undefined,
      });
      setDriverName(created.name);
      setNewDriverName('');
      setNewDriverPhone('');
      pushToast(t(`تم حفظ الطيّار (${created.name})`, `Saved driver ${created.name}`), 'good');
      await loadDriversList();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إضافة الطيّار', 'Failed to add driver'), 'bad');
    } finally {
      setDriverManageBusy(false);
    }
  }

  async function handleSaveDriverForm(e: React.FormEvent) {
    e.preventDefault();
    if (!branchId || !driverFormName.trim()) {
      pushToast(t('اسم الطيّار مطلوب', 'Driver name is required'), 'warn');
      return;
    }
    setDriverManageBusy(true);
    try {
      if (driverEditing) {
        await apiClient.updateDeliveryDriver(driverEditing.id, {
          branch_id: branchId,
          name: driverFormName.trim(),
          phone: driverFormPhone.trim() || undefined,
          is_active: driverFormActive,
        });
        pushToast(
          t(`تم تحديث بيانات الطيّار (${driverFormName.trim()})`, `Updated driver ${driverFormName.trim()}`),
          'good',
        );
      } else {
        await apiClient.createDeliveryDriver({
          branch_id: branchId,
          name: driverFormName.trim(),
          phone: driverFormPhone.trim() || undefined,
        });
        pushToast(
          t(`تمت إضافة الطيّار (${driverFormName.trim()})`, `Added driver ${driverFormName.trim()}`),
          'good',
        );
      }
      setDriverEditing(null);
      setDriverFormName('');
      setDriverFormPhone('');
      setDriverFormActive(true);
      await loadDriversList();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ بيانات الطيّار', 'Failed saving driver'), 'bad');
    } finally {
      setDriverManageBusy(false);
    }
  }

  async function handleToggleDriverActive(drv: DeliveryDriverRecord) {
    if (!branchId) return;
    setDriverManageBusy(true);
    try {
      await apiClient.updateDeliveryDriver(drv.id, {
        branch_id: branchId,
        name: drv.name,
        phone: drv.phone ?? undefined,
        is_active: !drv.is_active,
      });
      pushToast(
        drv.is_active
          ? t(`تم تعطيل الطيّار (${drv.name})`, `Deactivated ${drv.name}`)
          : t(`تم تفعيل الطيّار (${drv.name})`, `Activated ${drv.name}`),
        'good',
      );
      await loadDriversList();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تغيير حالة الطيّار', 'Toggle failed'), 'bad');
    } finally {
      setDriverManageBusy(false);
    }
  }

  async function handleRemoveDriverFromDirectory(drv: DeliveryDriverRecord) {
    if (!branchId) return;
    setDriverManageBusy(true);
    try {
      await apiClient.deleteDeliveryDriver(drv.id, branchId);
      pushToast(t(`تم حذف الطيّار (${drv.name})`, `Removed driver ${drv.name}`), 'good');
      if (driverEditing?.id === drv.id) {
        setDriverEditing(null);
        setDriverFormName('');
        setDriverFormPhone('');
        setDriverFormActive(true);
      }
      await loadDriversList();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حذف الطيّار', 'Delete failed'), 'bad');
    } finally {
      setDriverManageBusy(false);
    }
  }

  async function handleOpenShift() {
    if (!branchId) return;
    setShiftActionBusy(true);
    try {
      const created = await apiClient.openShift({
        branch_id: branchId,
        opening_cash: openingCashInput.trim() || '0',
        opening_notes: openingNotesInput.trim() || undefined,
      });
      setOpeningNotesInput('');
      setOpenShiftDialogOpen(false);
      pushToast(t(`تم فتح الوردية رقم #${created.id} بنجاح`, `Shift #${created.id} opened`), 'good');
      await loadShiftSummary();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر فتح الوردية', 'Open shift failed'), 'bad');
    } finally {
      setShiftActionBusy(false);
    }
  }

  async function handleCloseShift() {
    if (!branchId || !activeShiftData?.active_shift) return;
    setShiftActionBusy(true);
    try {
      const report = await apiClient.closeShift(activeShiftData.active_shift.id, {
        branch_id: branchId,
        closing_cash: closingCashInput.trim() || '0',
        closing_notes: closingNotesInput.trim() || undefined,
      });
      setCloseShiftOpen(false);
      setClosingNotesInput('');
      pushToast(t(`تم إغلاق الوردية #${report.shift.id} وحساب التقرير الكامل`, `Shift #${report.shift.id} closed`), 'good');
      await loadShiftSummary();
      setShiftReportTarget(report);
      setShiftReportFormat('thermal');
      setShiftReportPrinterId(null);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إغلاق الوردية', 'Close shift failed'), 'bad');
    } finally {
      setShiftActionBusy(false);
    }
  }

  async function handleOpenShiftReport(shiftId: number, format: 'thermal' | 'a4' = 'thermal') {
    if (!branchId) return;
    setShiftActionBusy(true);
    try {
      const report = await apiClient.getShiftReport(shiftId, branchId);
      setShiftReportFormat(format);
      setShiftReportPrinterId(null);
      setShiftReportTarget(report);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل تقرير الوردية', 'Failed to load shift report'), 'bad');
    } finally {
      setShiftActionBusy(false);
    }
  }

  async function handleHardwarePrintShiftReport() {
    if (!branchId || !shiftReportTarget) return;
    setShiftPrintBusy(true);
    try {
      const res = await apiClient.printShiftReport(shiftReportTarget.shift.id, {
        branch_id: branchId,
        printer_id: shiftReportPrinterId,
        format: shiftReportFormat,
      });
      pushToast(
        res.dispatched_hardware
          ? t(`تمت طباعة تقرير الوردية #${shiftReportTarget.shift.id} (${res.printer_name})`, `Shift #${shiftReportTarget.shift.id} report printed (${res.printer_name})`)
          : t(`تم تجهيز تقرير الوردية #${shiftReportTarget.shift.id} (${res.printer_name})`, `Shift #${shiftReportTarget.shift.id} report queued (${res.printer_name})`),
        'good',
      );
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر طباعة تقرير الوردية', 'Shift print failed'), 'bad');
    } finally {
      setShiftPrintBusy(false);
    }
  }

  async function handleDispatchDelivery(order: OrderDetail) {
    if (!branchId || readOnly) return;
    const driver = (driverDrafts[order.id] ?? order.driver_name ?? '').trim();
    if (!driver) {
      pushToast(t('أدخل اسم الطيّار قبل التسليم للتوصيل', 'Enter driver name before dispatching'), 'warn');
      return;
    }
    setSubmitting(true);
    try {
      const updated = await apiClient.dispatchDeliveryOrder(order.id, driver, branchId);
      pushToast(
        t(
          `تم تسليم طلب التوصيل #${updated.daily_order_number ?? updated.id} للطيّار (${driver})`,
          `Dispatched #${updated.daily_order_number ?? updated.id} with driver ${driver}`,
        ),
        'good',
      );
      await Promise.all([loadOrdersAndInvoices(), loadDriversList()]);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تسليم الطلب للطيّار', 'Dispatch failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleCompletePrepaidDelivery(order: OrderDetail) {
    if (!branchId || readOnly) return;
    setSubmitting(true);
    try {
      const updated = await apiClient.completePrepaidDeliveryOrder(order.id, branchId);
      pushToast(
        t(
          `تم إغلاق طلب التوصيل المدفوع مقدماً #${updated.daily_order_number ?? updated.id}`,
          `Completed prepaid delivery #${updated.daily_order_number ?? updated.id}`,
        ),
        'good',
      );
      await loadOrdersAndInvoices();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إغلاق طلب التوصيل', 'Complete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleCompletePaidTakeaway(order: OrderDetail) {
    if (!branchId || readOnly) return;
    setSubmitting(true);
    try {
      const updated = await apiClient.dismissBaristaTakeaway(order.id, branchId);
      pushToast(
        t(
          `تم تأكيد تسليم وإغلاق طلب التيك أواي #${updated.daily_order_number ?? updated.id}`,
          `Completed takeaway #${updated.daily_order_number ?? updated.id}`,
        ),
        'good',
      );
      await loadOrdersAndInvoices();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إغلاق طلب التيك أواي', 'Complete failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleQuickFreeTable(tableId: number) {
    if (!branchId || readOnly) return;
    setSubmitting(true);
    try {
      await apiClient.updateTableStatus(tableId, 'available', branchId);
      pushToast(t('تم تحرير الطاولة وأصبحت متاحة الآن', 'Table released and marked available'), 'good');
      await loadCatalog();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحرير الطاولة', 'Release table failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleSendToKitchen() {
    if (!branchId || cart.length === 0) return;
    if (shiftRequiredAndMissing) {
      pushToast(t('يجب فتح وردية جديدة أولاً قبل البيع', 'Open a shift before selling'), 'warn');
      setOpenShiftDialogOpen(true);
      return;
    }
    setSubmitting(true);
    try {
      const created = await apiClient.createPosOrder({
        branch_id: branchId,
        order_type: orderType,
        table_id: orderType === 'dine_in' ? selectedTableId : null,
        customer_name: customerName.trim() || undefined,
        customer_phone: customerPhone.trim() || undefined,
        customer_address: customerAddress.trim() || undefined,
        driver_name: orderType === 'delivery' ? driverName.trim() || undefined : undefined,
        notes: orderNotes.trim() || undefined,
        items: cart.map((entry) => ({
          product_id: entry.productId,
          variant_id: entry.variantId,
          quantity: entry.quantity,
          notes: entry.notes.trim() || undefined,
          modifier_option_ids: (entry.modifiers ?? []).map((m) => m.id).filter((id) => id > 0),
        })),
      });
      pushToast(
        t(
          `تم إرسال الطلب اليومي #${created.daily_order_number ?? created.id} للباريستا`,
          `Sent Order #${created.daily_order_number ?? created.id} to Barista`,
        ),
        'good',
      );
      resetCartState();
      await Promise.all([loadCatalog(), loadOrdersAndInvoices()]);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل إرسال الطلب', 'Failed to send order'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleSaveEditedOrder(mgrOverride?: {
    username?: string;
    password?: string;
    approvalRequestId?: number;
  }) {
    if (!branchId || !editingOrder || cart.length === 0) return;
    if (editingOrder.status === 'completed' && userRole === 'cashier' && !mgrOverride) {
      setMgrUsername('');
      setMgrPassword('');
      setMgrAuthAction('edit_completed_order');
      setMgrAuthOpen(true);
      return;
    }
    setSubmitting(true);
    try {
      const updated = await apiClient.editPosOrder(editingOrder.id, {
        branch_id: branchId,
        table_id: orderType === 'dine_in' ? selectedTableId : null,
        notes: orderNotes.trim() || undefined,
        customer_name: orderType !== 'dine_in' ? customerName.trim() : undefined,
        customer_phone: orderType !== 'dine_in' ? customerPhone.trim() : undefined,
        customer_address: orderType === 'delivery' ? customerAddress.trim() : undefined,
        driver_name: orderType === 'delivery' ? driverName.trim() : undefined,
        manager_username: mgrOverride?.username,
        manager_password: mgrOverride?.password,
        approval_request_id: mgrOverride?.approvalRequestId,
        items: cart.map((entry) => ({
          product_id: entry.productId,
          variant_id: entry.variantId,
          quantity: entry.quantity,
          notes: entry.notes.trim() || undefined,
          modifier_option_ids: (entry.modifiers ?? []).map((m) => m.id).filter((id) => id > 0),
        })),
      });
      const diff = round2(Number(updated.amount) - Number(editingOrder.amount));
      const diffNote =
        editingOrder.payment_status === 'paid' && Math.abs(diff) > 0.009
          ? diff > 0
            ? t(
                ` · فرق مطلوب تحصيله: +${moneyFmt(diff)} ${currencySymbol}`,
                ` · Collect diff: +${moneyFmt(diff)} ${currencySymbol}`,
              )
            : t(
                ` · فرق يُرد للعميل: ${moneyFmt(Math.abs(diff))} ${currencySymbol}`,
                ` · Refund diff: ${moneyFmt(Math.abs(diff))} ${currencySymbol}`,
              )
          : '';
      pushToast(
        t(
          `تم حفظ تعديلات الطلب #${updated.daily_order_number ?? updated.id} وتحديث شاشة الباريستا${diffNote}`,
          `Saved changes to Order #${updated.daily_order_number ?? updated.id}${diffNote}`,
        ),
        'good',
      );
      setMgrAuthOpen(false);
      setMgrUsername('');
      setMgrPassword('');
      resetCartState();
      await Promise.all([loadCatalog(), loadOrdersAndInvoices()]);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ تعديلات الطلب', 'Failed updating order'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleReceiveFromBarista(order: OrderDetail) {
    if (!branchId) return;
    setSubmitting(true);
    try {
      const updated = await apiClient.transitionOrderStatus(order.id, 'ready', branchId);
      pushToast(
        t(
          `تم استلام الطلب #${updated.daily_order_number ?? updated.id} من الباريستا`,
          `Order #${updated.daily_order_number ?? updated.id} received from Barista`,
        ),
        'good',
      );
      await loadOrdersAndInvoices();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحديث حالة الطلب', 'Status update failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleCancelOrder(approvalRequestId?: number) {
    if (!cancelTarget || !branchId) return;
    setSubmitting(true);
    try {
      const mgrAuth =
        userRole === 'cashier' && cancelTarget.payment_status === 'paid'
          ? approvalRequestId
            ? { approval_request_id: approvalRequestId }
            : {
                manager_username: mgrUsername.trim(),
                manager_password: mgrPassword,
              }
          : approvalRequestId
            ? { approval_request_id: approvalRequestId }
            : undefined;
      await apiClient.cancelPosOrder(
        cancelTarget.id,
        branchId,
        t('إلغاء من الكاشير', 'Cancelled at POS'),
        mgrAuth,
      );
      pushToast(
        cancelTarget.payment_status === 'paid'
          ? t('تم إلغاء الطلب والفاتورة المرتبطة واسترجاع المخزون', 'Paid order & linked invoice cancelled, stock restored')
          : t('تم إلغاء الطلب واسترجاع المخزون', 'Order cancelled and stock restored'),
        'good',
      );
      setCancelTarget(null);
      setMgrUsername('');
      setMgrPassword('');
      await Promise.all([loadOrdersAndInvoices(), loadCatalog()]);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر إلغاء الطلب', 'Cancel failed'), 'bad');
    } finally {
      setSubmitting(false);
    }
  }

  async function openReceiptById(invoiceId: number) {
    if (!branchId) return;
    try {
      const data = await apiClient.getPosInvoice(invoiceId, branchId);
      setReceipt(data);
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تحميل الفاتورة', 'Failed to load receipt'), 'bad');
    }
  }

  useEffect(() => {
    let active = true;
    if (!receipt || !branchId) {
      setReceiptHtml(null);
      return;
    }
    setReceiptHtmlLoading(true);
    void apiClient
      .getReceiptPrintHtml(receipt.id, branchId)
      .then((res) => {
        if (!active) return;
        setReceiptHtml(res.html);
        setReceiptPaperWidth(res.paper_width_mm);
      })
      .catch(() => {
        if (active) setReceiptHtml(null);
      })
      .finally(() => {
        if (active) setReceiptHtmlLoading(false);
      });
    return () => {
      active = false;
    };
  }, [receipt, branchId]);

  async function handlePrintKitchenOrder(orderId: number) {
    if (!branchId) return;
    setKitchenPrintBusy(true);
    try {
      const res = await apiClient.printKitchenTicket(orderId, { branch_id: branchId });
      pushToast(
        res.dispatched_hardware
          ? t(`تمت طباعة بون المطبخ (${res.printer_name})`, `Kitchen ticket printed (${res.printer_name})`)
          : t(`تم تجهيز معاينة بون المطبخ (${res.printer_name})`, `Prepared kitchen preview (${res.printer_name})`),
        'good',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر طباعة بون المطبخ', 'Kitchen print failed'),
        'bad',
      );
    } finally {
      setKitchenPrintBusy(false);
    }
  }

  async function handlePreviewKitchenById(orderId: number, label: string) {
    if (!branchId) return;
    setKitchenPrintBusy(true);
    try {
      const res = await apiClient.getKitchenPrintHtml(orderId, branchId);
      setKitchenPreview({
        orderId,
        label,
        html: res.html,
        paperWidth: res.paper_width_mm,
      });
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تحميل معاينة بون المطبخ', 'Failed to load kitchen ticket'),
        'bad',
      );
    } finally {
      setKitchenPrintBusy(false);
    }
  }

  async function handlePreviewKitchenOrder(order: OrderDetail) {
    await handlePreviewKitchenById(order.id, `#${order.daily_order_number ?? order.id}`);
  }

  if (!branchId) {
    return (
      <Alert tone="warn" title={t('تحديد الفرع مطلوب', 'Branch Selection Required')}>
        {t(
          'اختر فرعاً محدداً من القائمة العلوية لتشغيل نقطة البيع والاطلاع على طلبات وفواتير ذلك الفرع.',
          'Select a specific branch from the top bar to operate POS and view branch orders/invoices.',
        )}
      </Alert>
    );
  }

  const currencySymbol = catalog?.config.currency_symbol ?? 'ج.م';

  const openOrders = useMemo(() => {
    const rank: Record<string, number> = {
      delivered: 0,
      ready: 1,
      out_for_delivery: 1,
      preparing: 2,
      pending: 3,
    };
    const q = orderSearchFilter.trim().toLowerCase();
    return orders
      .filter((o) => o.status !== 'completed' && o.status !== 'cancelled')
      .filter((o) => orderTypeFilter === 'all' || o.order_type === orderTypeFilter)
      .filter((o) => {
        if (!q) return true;
        const num = String(o.daily_order_number ?? o.id);
        const cust = (o.customer_name ?? '').toLowerCase();
        const drv = (o.driver_name ?? '').toLowerCase();
        const tbl = String(o.table_number ?? '');
        return num.includes(q) || cust.includes(q) || drv.includes(q) || tbl.includes(q);
      })
      .slice()
      .sort((a, b) => (rank[a.status] ?? 9) - (rank[b.status] ?? 9));
  }, [orders, orderTypeFilter, orderSearchFilter]);

  const openDeliveryOrders = useMemo(
    () => openOrders.filter((o) => o.order_type === 'delivery'),
    [openOrders],
  );

  const pendingTableBills = useMemo(
    () => openOrders.filter((o) => o.order_type !== 'delivery'),
    [openOrders],
  );

  const driverCashSummary = useMemo(() => {
    const map = new Map<string, { count: number; total: number }>();
    for (const o of openDeliveryOrders) {
      if (o.payment_status !== 'paid' && o.status === 'out_for_delivery') {
        const key = (o.driver_name ?? '').trim() || t('طيّار غير محدد', 'Unassigned Driver');
        const cur = map.get(key) ?? { count: 0, total: 0 };
        cur.count += 1;
        cur.total = round2(cur.total + (Number(o.amount) || 0));
        map.set(key, cur);
      }
    }
    return Array.from(map.entries());
  }, [openDeliveryOrders, t]);

  const filteredInvoices = useMemo(() => {
    const q = invSearch.trim().toLowerCase();
    return invoices.filter((inv) => {
      if (invMethodFilter !== 'all' && inv.payment_method !== invMethodFilter) return false;
      if (invStatusFilter !== 'all' && inv.status !== invStatusFilter) return false;
      const d = inv.created_at.slice(0, 10);
      if (invDateFrom && d < invDateFrom) return false;
      if (invDateTo && d > invDateTo) return false;
      if (!q) return true;
      return (
        String(inv.id).includes(q) ||
        String(inv.daily_order_number ?? '').includes(q) ||
        inv.cashier_name.toLowerCase().includes(q)
      );
    });
  }, [invoices, invMethodFilter, invStatusFilter, invDateFrom, invDateTo, invSearch]);

  function exportFilteredInvoicesCsv() {
    const lines = ['invoice_id,order_number,cashier,payment_method,amount,discount,tax,final_amount,status,created_at'];
    for (const inv of filteredInvoices) {
      lines.push(
        [
          inv.id,
          inv.daily_order_number ?? '',
          `"${inv.cashier_name.replace(/"/g, '""')}"`,
          inv.payment_method,
          inv.amount,
          inv.discount,
          inv.tax_amount,
          inv.final_amount,
          inv.status,
          inv.created_at,
        ].join(','),
      );
    }
    const blob = new Blob(['\uFEFF' + lines.join('\n')], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `invoices-${new Date().toISOString().slice(0, 10)}.csv`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  const invoiceColumns: TableColumn<InvoiceSummary>[] = [
    {
      key: 'id',
      header: t('الفاتورة', 'Invoice'),
      numeric: true,
      render: (row) => `#${row.id}`,
    },
    {
      key: 'order',
      header: t('الطلب', 'Order'),
      numeric: true,
      render: (row) => (row.daily_order_number ? `#${row.daily_order_number}` : '—'),
    },
    {
      key: 'method',
      header: t('طريقة الدفع', 'Method'),
      render: (row) => (
        <Badge tone="info">
          {resolvePaymentMethodLabel(row.payment_method, catalog?.config.payment_methods, isAr)}
        </Badge>
      ),
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => (
        <Badge tone={row.status === 'cancelled' ? 'bad' : 'good'}>
          {row.status === 'cancelled' ? t('ملغاة', 'Cancelled') : t('مكتملة', 'Completed')}
        </Badge>
      ),
    },
    {
      key: 'final_amount',
      header: t('الصافي', 'Final'),
      numeric: true,
      render: (row) => `${moneyFmt(row.final_amount)} ${currencySymbol}`,
    },
    {
      key: 'cashier',
      header: t('الكاشير', 'Cashier'),
      render: (row) => row.cashier_name,
    },
    {
      key: 'actions',
      header: t('الإيصال', 'Actions'),
      render: (row) => (
        <div style={{ display: 'flex', gap: 6 }}>
          <Button
            variant="secondary"
            size="compact"
            icon="orders"
            onClick={() => void openReceiptById(row.id)}
          >
            {t('عرض', 'View')}
          </Button>
          {!readOnly && row.order_id && (
            <Button
              variant="secondary"
              size="compact"
              icon="printer"
              loading={kitchenPrintBusy}
              onClick={() => void handlePrintKitchenOrder(row.order_id!)}
            >
              {t('بون المطبخ', 'Kitchen')}
            </Button>
          )}
          {!readOnly && row.status === 'completed' && row.order_id && Date.now() - Date.parse(row.created_at) <= 30 * 60_000 && (
            <Button
              variant="secondary"
              size="compact"
              icon="edit"
              disabled={submitting}
              onClick={async () => {
                if (!branchId || !row.order_id) return;
                setSubmitting(true);
                try {
                  const ord = await apiClient.getPosOrder(row.order_id, branchId);
                  startEditingOrderInCart(ord);
                } catch (err) {
                  pushToast(
                    err instanceof ApiError ? err.message : t('تعذر تحميل الطلب للتعديل', 'Failed to load order'),
                    'bad',
                  );
                } finally {
                  setSubmitting(false);
                }
              }}
            >
              {t('تعديل الطلب', 'Edit Order')}
            </Button>
          )}
          {!readOnly && row.status !== 'cancelled' && (
            <Button
              variant="danger"
              size="compact"
              icon="trash"
              onClick={() => {
                setCancelInvReason('');
                setMgrUsername('');
                setMgrPassword('');
                setCancelInvoiceTarget(row);
              }}
            >
              {t('إلغاء', 'Void')}
            </Button>
          )}
        </div>
      ),
    },
  ];

  const orderColumns: TableColumn<OrderDetail>[] = [
    {
      key: 'id',
      header: t('رقم الطلب', 'Order #'),
      numeric: true,
      render: (row) => `#${row.daily_order_number ?? row.id}`,
    },
    {
      key: 'type',
      header: t('النوع', 'Type'),
      render: (row) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
          <span>
            {row.order_type === 'dine_in'
              ? t(`صالة · طاولة ${row.table_number ?? '—'}`, `Dine-in · T${row.table_number ?? '—'}`)
              : row.order_type === 'delivery'
                ? t('توصيل', 'Delivery')
                : t('تيك أواي', 'Takeaway')}
          </span>
          {row.driver_name && (
            <Badge tone="info">{t(`الطيّار: ${row.driver_name}`, `Driver: ${row.driver_name}`)}</Badge>
          )}
        </div>
      ),
    },
    {
      key: 'items',
      header: t('الأصناف', 'Items'),
      render: (row) =>
        row.items
          .map((it) => {
            const mods =
              it.modifiers && it.modifiers.length > 0
                ? ` (${it.modifiers.map((m) => `+${m.modifier_name}`).join(', ')})`
                : '';
            return `${it.quantity}× ${it.product_name}${mods}`;
          })
          .join(' · '),
    },
    {
      key: 'amount',
      header: t('المبلغ', 'Subtotal'),
      numeric: true,
      render: (row) => `${moneyFmt(row.amount)} ${currencySymbol}`,
    },
    {
      key: 'status',
      header: t('الحالة', 'Status'),
      render: (row) => {
        const meta = orderStatusMeta(row.status, t);
        return (
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
            <Badge tone={meta.tone}>{meta.label}</Badge>
            {row.payment_status === 'paid' && <Badge tone="good">{t('مدفوع', 'Paid')}</Badge>}
          </div>
        );
      },
    },
    {
      key: 'actions',
      header: t('إجراء', 'Actions'),
      render: (row) => (
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          <Button
            variant="secondary"
            size="compact"
            icon="orders"
            onClick={() => setOrderDetailsTarget(row)}
          >
            {t('التفاصيل', 'Details')}
          </Button>
          {!readOnly && row.status !== 'completed' && row.status !== 'cancelled' && (
            <Button
              variant="secondary"
              size="compact"
              icon="edit"
              disabled={submitting}
              onClick={() => startEditingOrderInCart(row)}
            >
              {t('تعديل في السلة', 'Edit in Cart')}
            </Button>
          )}
          {!readOnly && (
            <Button
              variant="secondary"
              size="compact"
              icon="printer"
              disabled={kitchenPrintBusy}
              onClick={() => void handlePrintKitchenOrder(row.id)}
            >
              {t('بون المطبخ', 'Kitchen Slip')}
            </Button>
          )}
          {!readOnly && (
            <>
              {(row.status === 'pending' || row.status === 'preparing') && (
                <Button
                  variant="secondary"
                  size="compact"
                  icon="check"
                  disabled={submitting}
                  onClick={() => void handleReceiveFromBarista(row)}
                >
                  {t('استلام من الباريستا', 'Pickup from Barista')}
                </Button>
              )}
              {row.payment_status === 'unpaid' ? (
                <Button variant="primary" size="compact" icon="cash" onClick={() => openPayOrderDialog(row)}>
                  {row.order_type === 'delivery' ? t('استلام الحساب', 'Settle COD') : t('تحصيل', 'Pay')}
                </Button>
              ) : row.order_type === 'takeaway' ? (
                <Button
                  variant="primary"
                  size="compact"
                  icon="check"
                  disabled={submitting}
                  onClick={() => void handleCompletePaidTakeaway(row)}
                >
                  {t('تأكيد التسليم وإغلاق', 'Complete Takeaway')}
                </Button>
              ) : row.order_type === 'delivery' ? (
                <Button
                  variant="primary"
                  size="compact"
                  icon="check"
                  disabled={submitting}
                  onClick={() => void handleCompletePrepaidDelivery(row)}
                >
                  {t('تأكيد التسليم وإغلاق', 'Complete Delivery')}
                </Button>
              ) : null}
              <Button
                variant="danger"
                size="compact"
                icon="trash"
                onClick={() => {
                  setMgrUsername('');
                  setMgrPassword('');
                  setCancelTarget(row);
                }}
              >
                {t('إلغاء', 'Cancel')}
              </Button>
            </>
          )}
        </div>
      ),
    },
  ];

  return (
    <>
      <datalist id="injezly-drivers-list">
        {driversList.map((d) => (
          <option key={d.id} value={d.name} />
        ))}
      </datalist>

      {tab === 'pos' && (
        <>
          <div className="pos-mobile-tabs">
            <Button
              type="button"
              variant={mobilePane === 'catalog' ? 'primary' : 'secondary'}
              size="touch"
              icon="orders"
              onClick={() => setMobilePane('catalog')}
            >
              {t('قائمة الأصناف', 'Menu')}
            </Button>
            <Button
              type="button"
              variant={mobilePane === 'cart' ? 'primary' : 'secondary'}
              size="touch"
              icon="pos"
              onClick={() => setMobilePane('cart')}
            >
              {t(`السلة (${formatQty(totals.itemCount)})`, `Cart (${formatQty(totals.itemCount)})`)}
            </Button>
          </div>
          <div className={`pos-shell-split is-mobile-${mobilePane}`}>
          <section className="pos-catalog">
            <div className="pos-head">
              <div>
                <div className="ids-eyebrow">{t('نقطة البيع / الكاشير', 'POS TERMINAL / CASHIER')}</div>
                <h1>
                  {t('طلب جديد', 'New order')}
                  <span className="pos-dot">.</span>
                </h1>
                <p>
                  {t(
                    'اختر الأصناف والأحجام لبناء الطلب أو التحصيل الفوري.',
                    'Select items and variants to build a ticket or charge directly.',
                  )}
                </p>
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                {!readOnly && (
                  activeShiftData?.active_shift ? (
                    <Badge tone="good">
                      {t(
                        `وردية مفتوحة #${activeShiftData.active_shift.id}`,
                        `Open Shift #${activeShiftData.active_shift.id}`,
                      )}
                    </Badge>
                  ) : (
                    <Button
                      variant="primary"
                      size="compact"
                      icon="shift"
                      onClick={() => setOpenShiftDialogOpen(true)}
                    >
                      {t('فتح وردية الآن', 'Open Shift')}
                    </Button>
                  )
                )}
                {lastIssuedReceipt && (
                  <Button
                    variant="secondary"
                    size="compact"
                    icon="printer"
                    onClick={() => setReceipt(lastIssuedReceipt)}
                  >
                    {t(`آخر فاتورة #${lastIssuedReceipt.id}`, `Last Receipt #${lastIssuedReceipt.id}`)}
                  </Button>
                )}
                <Badge tone={wsState === 'live' ? 'good' : wsState === 'reconnecting' ? 'warn' : 'bad'}>
                  {wsState === 'live'
                    ? t('متصل مباشر', 'Live')
                    : wsState === 'reconnecting'
                      ? t('جاري المزامنة', 'Syncing')
                      : t('منقطع', 'Offline')}
                </Badge>
                <Button
                  variant="secondary"
                  size="compact"
                  icon="key"
                  loading={drawerBusy}
                  onClick={async () => {
                    if (!branchId) return;
                    setDrawerBusy(true);
                    try {
                      await apiClient.openCashDrawer({ branch_id: branchId });
                      pushToast(t('تم فتح درج النقدية', 'Cash drawer opened'), 'good');
                    } catch (err) {
                      pushToast(
                        err instanceof ApiError ? err.message : t('تعذر فتح الدرج', 'Failed to open drawer'),
                        'bad',
                      );
                    } finally {
                      setDrawerBusy(false);
                    }
                  }}
                >
                  {t('فتح الدرج', 'Open Drawer')}
                </Button>
                <Button variant="secondary" size="compact" icon="refresh" onClick={() => void loadCatalog()}>
                  {t('تحديث القائمة', 'Refresh Menu')}
                </Button>
              </div>
            </div>

            {shiftRequiredAndMissing && (
              <Alert
                tone="warn"
                title={t('البيع مقفول: لا توجد وردية مفتوحة حالياً', 'Sales Locked: No Open Shift')}
                action={
                  <Button variant="primary" size="compact" icon="shift" onClick={() => setOpenShiftDialogOpen(true)}>
                    {t('فتح وردية جديدة الآن', 'Open Shift Now')}
                  </Button>
                }
              >
                {t(
                  'ممنوع إصدار الفواتير أو الطلبات قبل فتح وردية للكاشير (وفق إعدادات الفرع والنظام).',
                  'Branch/system settings require an open shift before selling or collecting payment.',
                )}
              </Alert>
            )}

            {catalogError && (
              <Alert
                tone="bad"
                action={
                  <Button variant="secondary" size="compact" onClick={() => void loadCatalog()}>
                    {t('إعادة المحاولة', 'Retry')}
                  </Button>
                }
              >
                {catalogError}
              </Alert>
            )}

            {pendingTableBills.length > 0 && (
              <Surface
                title={t('فواتير الطاولات والطلبات المفتوحة للتحصيل', 'Open & Delivered Bills Ready to Pay')}
                subtitle={t(
                  'تصل تلقائياً فور تسليمها من النادل حتى بعد تحرير الطاولة',
                  'Synced live from floor service even after table release',
                )}
                action={
                  <Badge tone="good" mono>
                    {pendingTableBills.length}
                  </Badge>
                }
              >
                <div style={{ display: 'grid', gap: 8 }}>
                  {pendingTableBills.map((ord) => {
                    const meta = orderStatusMeta(ord.status, t);
                    return (
                      <div
                        key={ord.id}
                        className="ids-kv-row"
                        style={{
                          padding: '10px 12px',
                          borderRadius: 'var(--ids-radius-control)',
                          border:
                            ord.status === 'delivered'
                              ? '1px solid var(--ids-success)'
                              : '1px solid var(--ids-border)',
                          background:
                            ord.status === 'delivered' ? 'var(--ids-success-bg)' : 'var(--ids-raised)',
                          gap: 10,
                          flexWrap: 'wrap',
                        }}
                      >
                        <div style={{ display: 'grid', gap: 2 }}>
                          <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                            <strong className="ids-num">
                              #{ord.daily_order_number ?? ord.id}
                            </strong>
                            <span>
                              {ord.order_type === 'dine_in'
                                ? t(`طاولة ${ord.table_number ?? '—'}`, `Table ${ord.table_number ?? '—'}`)
                                : ord.order_type === 'delivery'
                                  ? t('توصيل', 'Delivery')
                                  : t('تيك أواي', 'Takeaway')}
                            </span>
                            <Badge tone={meta.tone}>{meta.label}</Badge>
                            {ord.payment_status === 'paid' && (
                              <Badge tone="good">{t('مدفوع', 'Paid')}</Badge>
                            )}
                          </div>
                          <div className="ids-muted" style={{ fontSize: 12 }}>
                            {ord.items.map((it) => `${it.quantity}× ${it.product_name}`).join(' · ')}
                          </div>
                        </div>

                        <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
                          <strong className="ids-num">
                            {moneyFmt(ord.amount)} {currencySymbol}
                          </strong>
                          {!readOnly && (
                            <Button
                              variant="secondary"
                              size="compact"
                              icon="edit"
                              disabled={submitting}
                              onClick={() => startEditingOrderInCart(ord)}
                            >
                              {t('تعديل', 'Edit')}
                            </Button>
                          )}
                          {!readOnly && (ord.status === 'pending' || ord.status === 'preparing') && (
                            <Button
                              variant="secondary"
                              size="compact"
                              icon="check"
                              disabled={submitting}
                              onClick={() => void handleReceiveFromBarista(ord)}
                            >
                              {t('استلام من الباريستا', 'Pickup from Barista')}
                            </Button>
                          )}
                          {ord.payment_status !== 'paid' ? (
                            <Button
                              variant="primary"
                              size="compact"
                              icon="cash"
                              onClick={() => openPayOrderDialog(ord)}
                            >
                              {t('تحصيل الفاتورة', 'Pay Bill')}
                            </Button>
                          ) : !readOnly && ord.order_type === 'takeaway' ? (
                            <Button
                              variant="primary"
                              size="compact"
                              icon="check"
                              disabled={submitting}
                              onClick={() => void handleCompletePaidTakeaway(ord)}
                            >
                              {t('تأكيد التسليم وإغلاق', 'Complete Takeaway')}
                            </Button>
                          ) : null}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </Surface>
            )}

            {openDeliveryOrders.length > 0 && (
              <Surface
                title={t(
                  `طلبات التوصيل المفتوحة · حساب الطيارين (${openDeliveryOrders.length})`,
                  `Open Delivery Orders · Driver Settlement (${openDeliveryOrders.length})`,
                )}
                subtitle={t(
                  'تعيين الطيّار عند الخروج ثم استلام الحساب النقدي وإغلاق الطلب فور عودته',
                  'Assign driver on dispatch, then settle COD cash and close when the driver returns',
                )}
              >
                {driverCashSummary.length > 0 && (
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 10 }}>
                    {driverCashSummary.map(([driver, agg]) => (
                      <Badge key={driver} tone="warn">
                        {driver} ({agg.count}): {moneyFmt(agg.total)} {currencySymbol}
                      </Badge>
                    ))}
                  </div>
                )}
                <div style={{ display: 'grid', gap: 8 }}>
                  {openDeliveryOrders.map((ord) => {
                    const meta = orderStatusMeta(ord.status, t);
                    return (
                      <div
                        key={ord.id}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          padding: '10px 12px',
                          borderRadius: 10,
                          border: '1px solid var(--ids-border)',
                          background: 'var(--ids-raised)',
                          gap: 10,
                          flexWrap: 'wrap',
                        }}
                      >
                        <div style={{ display: 'grid', gap: 2 }}>
                          <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                            <strong className="ids-num">#{ord.daily_order_number ?? ord.id}</strong>
                            <span>{ord.customer_name || t('عميل توصيل', 'Delivery Customer')}</span>
                            {ord.customer_phone && <span className="ids-muted ids-num">{ord.customer_phone}</span>}
                            <Badge tone={meta.tone}>{meta.label}</Badge>
                            <Badge tone={ord.payment_status === 'paid' ? 'good' : 'warn'}>
                              {ord.payment_status === 'paid'
                                ? t('مدفوع مقدماً', 'Prepaid')
                                : t('تحصيل عند الاستلام', 'COD Unpaid')}
                            </Badge>
                            {ord.driver_name && <Badge tone="info">{t(`الطيّار: ${ord.driver_name}`, `Driver: ${ord.driver_name}`)}</Badge>}
                          </div>
                          <div className="ids-muted" style={{ fontSize: 12 }}>
                            {ord.items.map((it) => `${it.quantity}× ${it.product_name}`).join(' · ')}
                            {ord.customer_address ? ` · ${ord.customer_address}` : ''}
                          </div>
                        </div>

                        <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                          <strong className="ids-num">
                            {moneyFmt(ord.amount)} {currencySymbol}
                          </strong>
                          {!readOnly && (
                            <>
                              <Button
                                variant="secondary"
                                size="compact"
                                icon="edit"
                                disabled={submitting}
                                onClick={() => startEditingOrderInCart(ord)}
                              >
                                {t('تعديل', 'Edit')}
                              </Button>
                              <Button
                                variant="secondary"
                                size="compact"
                                icon="printer"
                                disabled={kitchenPrintBusy}
                                onClick={() => void handlePrintKitchenOrder(ord.id)}
                              >
                                {t('بون المطبخ', 'Kitchen Slip')}
                              </Button>
                              <input
                                className="ids-input"
                                list="injezly-drivers-list"
                                style={{ width: 140, height: 32, fontSize: 12 }}
                                placeholder={t('اسم الطيّار...', 'Driver name...')}
                                value={driverDrafts[ord.id] ?? ord.driver_name ?? ''}
                                onChange={(e) =>
                                  setDriverDrafts((prev) => ({ ...prev, [ord.id]: e.target.value }))
                                }
                              />
                              <Button
                                variant="ghost"
                                size="compact"
                                disabled={submitting}
                                onClick={() => void handleAssignDriverOnly(ord)}
                              >
                                {t('حفظ الطيّار', 'Save Driver')}
                              </Button>
                              {ord.status !== 'out_for_delivery' && (
                                <Button
                                  variant="secondary"
                                  size="compact"
                                  icon="send"
                                  disabled={submitting}
                                  onClick={() => void handleDispatchDelivery(ord)}
                                >
                                  {t('تسليم للطيّار', 'Dispatch Driver')}
                                </Button>
                              )}
                            </>
                          )}
                          {ord.payment_status === 'unpaid' ? (
                            <Button
                              variant="primary"
                              size="compact"
                              icon="cash"
                              onClick={() => openPayOrderDialog(ord)}
                            >
                              {t('استلام الحساب من الطيّار', 'Settle Driver Cash')}
                            </Button>
                          ) : (
                            <Button
                              variant="primary"
                              size="compact"
                              icon="check"
                              disabled={submitting}
                              onClick={() => void handleCompletePrepaidDelivery(ord)}
                            >
                              {t('تأكيد التسليم وإغلاق', 'Close Prepaid Delivery')}
                            </Button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </Surface>
            )}

            <div className="pos-search">
              <Icon name="search" size={18} />
              <input
                ref={searchRef}
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t('ابحث عن صنف أو فئة...', 'Search menu items or categories...')}
                autoComplete="off"
              />
              <kbd>F2</kbd>
            </div>

            <div className="pos-categories" role="tablist" aria-label={t('فئات القائمة', 'Menu Categories')}>
              <button
                type="button"
                role="tab"
                aria-selected={selectedCategoryId === 'all'}
                className={`pos-cat-btn ${selectedCategoryId === 'all' ? 'is-active' : ''}`}
                onClick={() => setSelectedCategoryId('all')}
              >
                <Icon name="all" size={16} />
                <span>{t('كل الأصناف', 'All Products')}</span>
              </button>

              {catalog?.categories.map((cat) => {
                const tone = CATEGORY_TONES[cat.name];
                const label = isAr ? cat.name_ar || cat.name : cat.name_en || cat.name;
                return (
                  <button
                    key={cat.id}
                    type="button"
                    role="tab"
                    aria-selected={selectedCategoryId === cat.id}
                    className={`pos-cat-btn ${selectedCategoryId === cat.id ? 'is-active' : ''}`}
                    onClick={() => setSelectedCategoryId(cat.id)}
                  >
                    <Icon name={tone?.icon ?? 'coffee'} size={16} />
                    <span>{label}</span>
                  </button>
                );
              })}
            </div>

            <div className="pos-section-head">
              <h2>
                {selectedCategoryId === 'all'
                  ? t('جميع الأصناف المتاحة', 'All Available Items')
                  : (() => {
                      const cat = catalog?.categories.find((c) => c.id === selectedCategoryId);
                      return isAr ? cat?.name_ar || cat?.name : cat?.name_en || cat?.name;
                    })()}
              </h2>
              <span className="ids-muted ids-num" style={{ fontSize: 12 }}>
                {filteredProducts.length} {t('صنف', 'items')}
              </span>
            </div>

            {catalogLoading && !catalog ? (
              <Surface>
                <div style={{ display: 'grid', gap: 10 }}>
                  <div className="ids-skeleton-row" />
                  <div className="ids-skeleton-row" style={{ width: '80%' }} />
                </div>
              </Surface>
            ) : filteredProducts.length === 0 ? (
              <Surface>
                <div className="ids-table-state">
                  <Icon name="search" size={24} />
                  <div>{t('لا توجد أصناف مطابقة للبحث.', 'No matching menu items found.')}</div>
                  {search && (
                    <Button variant="secondary" size="compact" onClick={() => setSearch('')}>
                      {t('مسح البحث', 'Clear search')}
                    </Button>
                  )}
                </div>
              </Surface>
            ) : (
              <>
                <div className="pos-products">
                {paginatedProducts.map((product) => {
                  const tone = CATEGORY_TONES[product.category ?? 'Coffee'] ?? CATEGORY_TONES.Coffee;
                  const qtyInCart = cart
                    .filter((item) => item.productId === product.id)
                    .reduce((sum, item) => sum + item.quantity, 0);
                  const singleVariant =
                    !product.use_variants && product.variants.length <= 1
                      ? product.variants[0] ?? null
                      : null;
                  const singleEffStock = singleVariant
                    ? (singleVariant.available_servings ?? singleVariant.stock_qty)
                    : null;
                  const isUnavailable = product.is_available === false;
                  const outOfStock =
                    enforceStockLimits &&
                    product.track_inventory &&
                    singleEffStock !== null &&
                    singleEffStock <= 0;
                  const isBlocked = isUnavailable || outOfStock;

                  const toneStyle = {
                    '--tone': tone.color,
                    '--tone-bg': tone.bg,
                    '--tone-line': tone.line,
                  } as CSSProperties;

                  return (
                    <article
                      key={product.id}
                      role="button"
                      tabIndex={isBlocked ? -1 : 0}
                      className={`pos-product is-clickable ${qtyInCart > 0 ? 'is-incart' : ''} ${isBlocked ? 'is-out' : ''} ${isUnavailable ? 'is-unavailable' : ''}`}
                      style={toneStyle}
                      onClick={() => {
                        if (!isBlocked) handleProductCardClick(product);
                      }}
                      onKeyDown={(e) => {
                        if (!isBlocked && (e.key === 'Enter' || e.key === ' ')) {
                          e.preventDefault();
                          handleProductCardClick(product);
                        }
                      }}
                    >
                      <div className="pos-product-top">
                        <span className="pos-product-icon">
                          <Icon name={tone.icon} size={20} />
                        </span>
                        {isUnavailable ? (
                          <Badge tone="bad">{t('غير متاح', 'Unavailable')}</Badge>
                        ) : qtyInCart > 0 ? (
                          <span className="pos-product-stock ids-num">
                            {formatQty(qtyInCart)} {t('في الطلب', 'in cart')}
                          </span>
                        ) : (
                          <span className="ids-mono ids-muted" style={{ fontSize: 10.5 }}>
                            #{product.id}
                          </span>
                        )}
                      </div>

                      <div className="pos-product-name">
                        {product.name}
                        {product.sell_by_weight ? ` (${unitShortLabel(product.stock_unit, isAr)})` : ''}
                      </div>
                      <div className="pos-product-desc">{product.description ?? '—'}</div>

                      {product.use_variants || product.variants.length > 1 ? (
                        <div className="pos-variants-row">
                          {product.variants.map((variant) => {
                            const eff = variant.available_servings ?? variant.stock_qty;
                            const empty =
                              enforceStockLimits &&
                              product.track_inventory &&
                              eff !== null &&
                              eff <= 0;
                            return (
                              <button
                                key={variant.id}
                                type="button"
                                className="pos-variant-btn"
                                disabled={isUnavailable || !variant.is_available || empty}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  addVariantToCart(product, variant);
                                }}
                              >
                                <span>{variant.size}</span>
                                <span className="ids-num">{moneyFmt(variant.price)}</span>
                              </button>
                            );
                          })}
                        </div>
                      ) : (
                        <div className="pos-product-bottom">
                          <div className="pos-price ids-num">
                            {moneyFmt(product.base_price)}
                            <small>{currencySymbol}</small>
                          </div>
                          <button
                            type="button"
                            className="pos-add-btn"
                            disabled={isBlocked}
                            aria-label={t(`إضافة ${product.name}`, `Add ${product.name}`)}
                            onClick={(e) => {
                              e.stopPropagation();
                              addVariantToCart(product, singleVariant);
                            }}
                          >
                            <Icon name="plus" size={16} />
                          </button>
                        </div>
                      )}
                    </article>
                  );
                })}
              </div>
                <Pagination
                  totalItems={filteredProducts.length}
                  page={posPage}
                  pageSize={posPageSize}
                  pageSizeOptions={[12, 24, 36, 48]}
                  compact
                  onPageChange={setPosPage}
                  onPageSizeChange={setPosPageSize}
                />
              </>
            )}
          </section>

          <aside className="pos-cart" aria-label={t('سلة الطلب الحالي', 'Current Order Cart')}>
            <div className="pos-cart-head">
              <div className="pos-cart-title">
                <div>
                  <div className="ids-eyebrow">{t('الفاتورة النشطة', 'CURRENT TICKET')}</div>
                  <h2>
                    {t('الطلب', 'Order')} · <span className="ids-num">{totals.itemCount}</span>
                  </h2>
                </div>
                <Button
                  variant="ghost"
                  size="compact"
                  icon="trash"
                  disabled={cart.length === 0 || submitting}
                  aria-label={t('إفراغ السلة', 'Clear cart')}
                  onClick={() => setClearConfirmOpen(true)}
                >
                  {t('إفراغ', 'Clear')}
                </Button>
              </div>

              <div className="ids-muted" style={{ fontSize: 11.5, marginTop: 4 }}>
                {operatorName}
              </div>

              {editingOrder && (
                <div className="pos-edit-banner">
                  <div>
                    <strong>
                      {t(
                        `وضع تعديل الطلب #${editingOrder.daily_order_number ?? editingOrder.id}`,
                        `Editing Order #${editingOrder.daily_order_number ?? editingOrder.id}`,
                      )}
                    </strong>
                    <div className="ids-muted" style={{ fontSize: 11 }}>
                      {t('عدّل الأصناف والملاحظات ثم اضغط حفظ التعديلات', 'Modify items/notes and click Save Changes')}
                    </div>
                  </div>
                  <Button
                    size="compact"
                    variant="ghost"
                    onClick={() => resetCartState()}
                  >
                    {t('إلغاء', 'Cancel')}
                  </Button>
                </div>
              )}

              <div className="pos-order-types">
                {(
                  [
                    ['takeaway', 'bag', t('تيك أواي', 'Takeaway')],
                    ['delivery', 'delivery', t('توصيل', 'Delivery')],
                    ['dine_in', 'dine', t('صالة', 'Dine-in')],
                  ] as const
                ).map(([type, iconName, label]) => (
                  <button
                    key={type}
                    type="button"
                    disabled={Boolean(editingOrder && editingOrder.order_type !== type)}
                    className={`pos-type-btn ${orderType === type ? 'is-active' : ''}`}
                    onClick={() => setOrderType(type)}
                  >
                    <Icon name={iconName} size={14} />
                    <span>{label}</span>
                  </button>
                ))}
              </div>

              <div className="pos-cart-context">
                {orderType === 'dine_in' && (
                  <div className="ids-field">
                    <span className="ids-label">{t('الطاولة', 'Table')}</span>
                    <div style={{ display: 'flex', gap: 6, alignItems: 'stretch' }}>
                      <button
                        type="button"
                        className="pos-table-picker-btn"
                        style={{ flex: 1 }}
                        onClick={() => setTablePickerOpen(true)}
                      >
                        <div style={{ display: 'grid', gap: 2, minWidth: 0 }}>
                          {selectedTable ? (
                            <>
                              <strong className="ids-num" style={{ fontSize: 13 }}>
                                {t(`طاولة #${selectedTable.number}`, `Table #${selectedTable.number}`)}
                              </strong>
                              <span className="ids-muted" style={{ fontSize: 11.5 }}>
                                {selectedTable.capacity} {t('مقاعد', 'seats')}
                                {selectedTable.location ? ` · ${selectedTable.location}` : ''}
                              </span>
                            </>
                          ) : (
                            <>
                              <strong style={{ fontSize: 13 }}>
                                {t('اختر طاولة...', 'Select a table...')}
                              </strong>
                              <span className="ids-muted" style={{ fontSize: 11.5 }}>
                                {t('بحث واختيار بصري', 'Search & visual picker')}
                              </span>
                            </>
                          )}
                        </div>
                        {selectedTable ? (
                          <Badge
                            tone={
                              selectedTable.status === 'available'
                                ? 'good'
                                : selectedTable.status === 'occupied'
                                  ? 'warn'
                                  : 'info'
                            }
                          >
                            {selectedTable.status === 'available'
                              ? t('متاحة', 'Available')
                              : selectedTable.status === 'occupied'
                                ? t('مشغولة', 'Occupied')
                                : t('محجوزة', 'Reserved')}
                          </Badge>
                        ) : (
                          <Icon name="search" size={16} />
                        )}
                      </button>
                      {selectedTable && (
                        <Button
                          type="button"
                          variant="secondary"
                          size="compact"
                          icon="close"
                          aria-label={t('إلغاء تحديد الطاولة', 'Clear selected table')}
                          onClick={() => setSelectedTableId(null)}
                        >
                          {''}
                        </Button>
                      )}
                    </div>
                  </div>
                )}

                {orderType === 'delivery' && (
                  <div className="pos-delivery-card">
                    <div className="pos-delivery-card-head">
                      <span style={{ fontWeight: 700 }}>
                        {t('بيانات التوصيل والطيّار', 'Delivery & Driver Details')}
                        {!deliveryExpanded && (customerName.trim() || driverName.trim())
                          ? ` — ${[customerName.trim(), driverName.trim()].filter(Boolean).join(' · ')}`
                          : ''}
                      </span>
                      <div style={{ display: 'flex', gap: 4 }}>
                        <Button
                          size="compact"
                          variant="ghost"
                          onClick={() =>
                            onNavigateTab ? onNavigateTab('drivers') : setDriversModalOpen(true)
                          }
                        >
                          {t('إدارة الطيارين', 'Drivers')}
                        </Button>
                        <Button
                          size="compact"
                          variant="ghost"
                          onClick={() => setDeliveryExpanded((prev) => !prev)}
                        >
                          {deliveryExpanded ? t('طي', 'Collapse') : t('تعديل', 'Expand')}
                        </Button>
                      </div>
                    </div>

                    {deliveryExpanded && (
                      <>
                        <div className="pos-delivery-grid-2">
                          <Input
                            label={t('العميل', 'Customer')}
                            value={customerName}
                            onChange={(e) => {
                              setCustomerName(e.target.value);
                              triggerCustomerSearch(e.target.value);
                            }}
                            placeholder={t('اسم العميل', 'Full name')}
                          />
                          <Input
                            label={t('الهاتف', 'Phone')}
                            value={customerPhone}
                            onChange={(e) => {
                              setCustomerPhone(e.target.value);
                              triggerCustomerSearch(e.target.value);
                            }}
                            dir="ltr"
                            placeholder="010..."
                          />
                        </div>
                        {customerSuggestions.length > 0 && (
                          <div
                            style={{
                              display: 'grid',
                              gap: 4,
                              padding: 6,
                              borderRadius: 6,
                              border: '1px solid var(--ids-border)',
                              background: 'var(--ids-raised)',
                            }}
                          >
                            <div className="ids-muted" style={{ fontSize: 11 }}>
                              {t('عملاء مسجلون سابقاً:', 'Previous delivery customers:')}
                            </div>
                            {customerSuggestions.map((c, idx) => (
                              <button
                                key={`${c.customer_phone}-${idx}`}
                                type="button"
                                className="pos-cat-btn"
                                style={{ justifyContent: 'space-between', width: '100%', minHeight: 32, padding: '4px 8px' }}
                                onClick={() => {
                                  setCustomerName(c.customer_name);
                                  setCustomerPhone(c.customer_phone);
                                  setCustomerAddress(c.customer_address);
                                  setCustomerSuggestions([]);
                                }}
                              >
                                <span>{c.customer_name}</span>
                                <span className="ids-num ids-muted" style={{ fontSize: 11 }}>
                                  {c.customer_phone}
                                </span>
                              </button>
                            ))}
                          </div>
                        )}
                        <Input
                          label={t('العنوان', 'Delivery Address')}
                          value={customerAddress}
                          onChange={(e) => setCustomerAddress(e.target.value)}
                          placeholder={t('العنوان بالتفصيل', 'Street & building')}
                        />
                        <div style={{ display: 'grid', gap: 5 }}>
                          <span style={{ fontSize: 11, fontWeight: 600 }}>{t('الطيّار', 'Delivery Driver')}</span>
                          <input
                            className="ids-input"
                            style={{ minHeight: 34, padding: '5px 10px', fontSize: 12.5 }}
                            list="injezly-drivers-list"
                            value={driverName}
                            onChange={(e) => setDriverName(e.target.value)}
                            placeholder={t('اكتب اسم الطيّار أو اختر...', 'Type or pick driver...')}
                          />
                          {driversList.length > 0 && (
                            <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
                              {driversList.slice(0, 6).map((drv) => (
                                <button
                                  key={drv.id}
                                  type="button"
                                  className={`pos-cat-btn${driverName.trim() === drv.name ? ' is-active' : ''}`}
                                  style={{ fontSize: 11, minHeight: 28, padding: '2px 8px' }}
                                  onClick={() =>
                                    setDriverName((prev) => (prev.trim() === drv.name ? '' : drv.name))
                                  }
                                >
                                  {drv.name}
                                </button>
                              ))}
                            </div>
                          )}
                        </div>
                      </>
                    )}
                  </div>
                )}
              </div>
            </div>

            <div className="pos-cart-items">
              {cart.length === 0 ? (
                <div className="pos-cart-empty">
                  <Icon name="bag" size={30} />
                  <div>{t('السلة فارغة. اختر صنفاً للبدء.', 'Ticket is empty. Pick an item to begin.')}</div>
                </div>
              ) : (
                cart.map((entry) => {
                  const showNoteInput = Boolean(expandedItemNotes[entry.key] || entry.notes.trim());
                  const matchedProd = catalog?.products.find((p) => p.id === entry.productId);
                  const entryModifierGroups = matchedProd
                    ? getProductModifierGroups(matchedProd, catalog?.modifier_groups ?? [])
                    : [];
                  const selectedMods = entry.modifiers ?? [];
                  return (
                    <div key={entry.key} className="pos-cart-item">
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontWeight: 700 }}>{entry.productName}</div>
                        <div className="ids-muted" style={{ fontSize: 11.5 }}>
                          {entry.variantSize} · <span className="ids-num">{moneyFmt(entry.unitPrice)}</span>{' '}
                          {currencySymbol}
                        </div>
                        {selectedMods.length > 0 && (
                          <div className="ids-muted" style={{ fontSize: 11, marginTop: 2, color: 'var(--ids-accent)' }}>
                            {selectedMods.map((m) => `+ ${m.name}`).join(' · ')}
                          </div>
                        )}
                        <div className="pos-qty-bar" style={{ flexWrap: 'wrap' }}>
                          {entry.sellByWeight || isFractionalUnit(entry.stockUnit, false) ? (
                            <>
                              <input
                                type="number"
                                step="any"
                                min="0.001"
                                className="ids-input ids-num"
                                style={{ width: 68, minHeight: 28, padding: '2px 6px', fontSize: 12 }}
                                dir="ltr"
                                value={entry.quantity}
                                onChange={(e) => {
                                  const parsed = Number(e.target.value);
                                  if (Number.isFinite(parsed) && parsed > 0) {
                                    setCartExactQty(entry.key, parsed);
                                  }
                                }}
                              />
                              <span className="ids-muted" style={{ fontSize: 11 }}>
                                {unitShortLabel(entry.stockUnit, isAr)}
                              </span>
                              {[0.25, 0.5, 1].map((frac) => (
                                <button
                                  key={frac}
                                  type="button"
                                  className="pos-qty-btn"
                                  style={{ width: 'auto', padding: '0 6px', fontSize: 11 }}
                                  onClick={() => setCartExactQty(entry.key, frac)}
                                >
                                  {frac}
                                </button>
                              ))}
                            </>
                          ) : (
                            <>
                              <button
                                type="button"
                                className="pos-qty-btn"
                                aria-label={t('إنقاص الكمية', 'Decrease quantity')}
                                onClick={() => updateCartQty(entry.key, -1)}
                              >
                                <Icon name="minus" size={14} />
                              </button>
                              <span className="ids-num" style={{ minWidth: 22, textAlign: 'center', fontWeight: 700 }}>
                                {formatQty(entry.quantity)}
                              </span>
                              <button
                                type="button"
                                className="pos-qty-btn"
                                aria-label={t('زيادة الكمية', 'Increase quantity')}
                                onClick={() => updateCartQty(entry.key, 1)}
                              >
                                <Icon name="plus" size={14} />
                              </button>
                            </>
                          )}
                          <button
                            type="button"
                            className={`pos-item-note-btn${entry.notes.trim() ? ' has-note' : ''}`}
                            onClick={() =>
                              setExpandedItemNotes((prev) => ({
                                ...prev,
                                [entry.key]: !showNoteInput,
                              }))
                            }
                          >
                            {showNoteInput ? t('إخفاء الملاحظة', 'Hide note') : t('+ ملاحظة', '+ Note')}
                          </button>
                          {matchedProd && (entryModifierGroups.length > 0 || matchedProd.variants.length > 1) && (
                            <button
                              type="button"
                              className={`pos-item-note-btn${selectedMods.length > 0 ? ' has-note' : ''}`}
                              onClick={() =>
                                setCustomizeDialogState({
                                  product: matchedProd,
                                  initialVariantId: entry.variantId,
                                  initialModifierIds: selectedMods.map((m) => m.id),
                                  initialNotes: entry.notes,
                                  replaceKey: entry.key,
                                })
                              }
                            >
                              {selectedMods.length > 0
                                ? t(`إضافات (${selectedMods.length})`, `Add-ons (${selectedMods.length})`)
                                : t('+ إضافات', '+ Add-ons')}
                            </button>
                          )}
                        </div>
                        {showNoteInput && (
                          <div className="pos-item-note-row">
                            <input
                              className="ids-input pos-item-note-input"
                              value={entry.notes}
                              onChange={(e) => updateCartItemNote(entry.key, e.target.value)}
                              placeholder={t('مثال: بدون ثلج / زيادة سكر...', 'e.g. Less ice / extra hot...')}
                            />
                          </div>
                        )}
                      </div>

                      <div style={{ display: 'grid', alignContent: 'space-between', textAlign: 'end' }}>
                        <strong className="ids-num">
                          {moneyFmt(entry.unitPrice * entry.quantity)}
                        </strong>
                        <button
                          type="button"
                          className="pos-remove-btn"
                          title={t('حذف الصنف من السلة', 'Remove item')}
                          aria-label={t('حذف الصنف من السلة', 'Remove item')}
                          onClick={() => updateCartQty(entry.key, -entry.quantity)}
                        >
                          <Icon name="trash" size={15} />
                        </button>
                      </div>
                    </div>
                  );
                })
              )}
            </div>

            <div className="pos-cart-bottom">
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6, marginBottom: 6 }}>
                <Input
                  label={t('خصم', 'Discount')}
                  type="number"
                  min="0"
                  step="0.5"
                  value={discountInput}
                  onChange={(e) => {
                    setDiscountInput(e.target.value);
                    setAuthorizedManager(null);
                  }}
                  dir="ltr"
                  mono
                />
                <Input
                  label={t('ملاحظات الطلب', 'Notes')}
                  value={orderNotes}
                  onChange={(e) => setOrderNotes(e.target.value)}
                  placeholder={t('بدون سكر...', 'No sugar...')}
                />
              </div>

              {(orderType === 'takeaway' || orderType === 'delivery') && (
                <div style={{ display: 'grid', gap: 6, marginBottom: 6 }}>
                  {activePaymentMethods.length > 1 ? (
                    <div className="pos-methods-grid is-compact">
                      {activePaymentMethods.map((method) => (
                        <button
                          key={method.code}
                          type="button"
                          className={`pos-method-btn ${paymentMethod === method.code ? 'is-active' : ''}`}
                          style={{ padding: '6px 6px', fontSize: 11.5, justifyContent: 'center' }}
                          onClick={() => setPaymentMethod(method.code)}
                        >
                          <Icon name={resolvePaymentMethodIcon(method.icon)} size={13} />
                          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                            {isAr ? method.label_ar : method.label_en}
                          </span>
                        </button>
                      ))}
                    </div>
                  ) : null}

                  {paymentMethod === 'cash' && (
                    <div
                      style={{
                        display: 'grid',
                        gridTemplateColumns: activePaymentMethods.length === 1 ? 'auto 1fr auto' : '1fr auto',
                        gap: 8,
                        alignItems: 'end',
                      }}
                    >
                      {activePaymentMethods.length === 1 && (
                        <div className="pos-single-method-pill" style={{ marginBottom: 1 }}>
                          <Icon name="cash" size={14} />
                          <span>
                            {resolvePaymentMethodLabel(
                              activePaymentMethods[0].code,
                              catalog?.config.payment_methods,
                              isAr,
                            )}
                          </span>
                        </div>
                      )}
                      <Input
                        label={t('المدفوع نقداً', 'Cash Tendered')}
                        type="number"
                        step="0.5"
                        value={cashTendered}
                        onChange={(e) => setCashTendered(e.target.value)}
                        placeholder={totals.finalTotal.toFixed(2)}
                        dir="ltr"
                        mono
                      />
                      <div style={{ textAlign: 'end', paddingBottom: 4 }}>
                        <div className="ids-muted" style={{ fontSize: 10.5 }}>{t('الباقي', 'Change')}</div>
                        <strong
                          className="ids-num"
                          style={{
                            fontSize: 12.5,
                            color: inlineCashChange < 0 ? 'var(--ids-danger)' : 'var(--ids-success)',
                          }}
                        >
                          {moneyFmt(inlineCashChange)} {currencySymbol}
                        </strong>
                      </div>
                    </div>
                  )}
                </div>
              )}

              {totals.discount > 0 && (
                <div style={{ display: 'grid', gap: 8, marginBottom: 10, padding: '8px 10px', borderRadius: 8, border: '1px solid var(--ids-border)', background: 'var(--ids-raised)' }}>
                  <Input
                    label={t('سبب الخصم', 'Discount Reason')}
                    value={discountReason}
                    onChange={(e) => setDiscountReason(e.target.value)}
                    placeholder={t('مثال: عميل دائم / تعويض', 'Reason for discount')}
                  />
                  {userRole === 'cashier' &&
                    (!authorizedManager || authorizedManager.amount !== totals.discount.toFixed(2)) && (
                      <div style={{ display: 'grid', gap: 6 }}>
                        <div className="ids-muted" style={{ fontSize: 11.5 }}>
                          {t('يتطلب اعتماد المدير أو المالك للخصم:', 'Manager authorization required for discount:')}
                        </div>
                        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr auto', gap: 6, alignItems: 'end' }}>
                          <Input
                            label={t('المستخدم', 'Manager')}
                            value={mgrUsername}
                            onChange={(e) => setMgrUsername(e.target.value)}
                          />
                          <Input
                            label={t('كلمة المرور', 'Password')}
                            type="password"
                            value={mgrPassword}
                            onChange={(e) => setMgrPassword(e.target.value)}
                          />
                          <Button
                            size="compact"
                            variant="secondary"
                            loading={mgrAuthBusy}
                            onClick={() => void submitManagerAuth('discount')}
                          >
                            {t('اعتماد', 'Auth')}
                          </Button>
                        </div>
                        <ApprovalRequestControl
                          compact
                          branchId={branchId}
                          actionType="discount"
                          summary={t(
                            `طلب خصم ${totals.discount.toFixed(2)} ${currencySymbol}`,
                            `Discount request: ${totals.discount.toFixed(2)} ${currencySymbol}`,
                          )}
                          reason={discountReason}
                          payload={{ discount: totals.discount.toFixed(2) }}
                          onApproved={(req) => {
                            setAuthorizedManager({
                              name: req.reviewer_name ?? t('الإدارة', 'Management'),
                              amount: totals.discount.toFixed(2),
                              approvalRequestId: req.id,
                            });
                          }}
                        />
                      </div>
                    )}
                  {authorizedManager && authorizedManager.amount === totals.discount.toFixed(2) && (
                    <Badge tone="good">
                      {t(`✓ معتمد بواسطة ${authorizedManager.name}`, `✓ Authorized by ${authorizedManager.name}`)}
                    </Badge>
                  )}
                </div>
              )}

              <div className="pos-summary-line">
                <span>{t('المجموع الفرعي', 'Subtotal')}</span>
                <strong className="ids-num">
                  {moneyFmt(totals.subtotal)} {currencySymbol}
                </strong>
              </div>
              {totals.discount > 0 && (
                <div className="pos-summary-line">
                  <span>{t('الخصم', 'Discount')}</span>
                  <strong className="ids-num" style={{ color: 'var(--ids-warning)' }}>
                    -{moneyFmt(totals.discount)} {currencySymbol}
                  </strong>
                </div>
              )}
              <div className="pos-summary-line">
                <span>
                  {t('الضريبة', 'Tax')} (<span className="ids-num">{totals.taxRate}%</span>)
                </span>
                <strong className="ids-num">
                  {moneyFmt(totals.taxAmount)} {currencySymbol}
                </strong>
              </div>
              {totals.serviceCharge > 0 && (
                <div className="pos-summary-line">
                  <span>
                    {t('رسوم الخدمة', 'Service')} (<span className="ids-num">{totals.serviceRate}%</span>)
                  </span>
                  <strong className="ids-num">
                    {moneyFmt(totals.serviceCharge)} {currencySymbol}
                  </strong>
                </div>
              )}

              <div className="pos-total-row">
                <span style={{ fontWeight: 700 }}>{t('الإجمالي المستحق', 'Total Due')}</span>
                <span className="pos-total-amount ids-num">
                  {moneyFmt(totals.finalTotal)}{' '}
                  <small style={{ fontSize: 12, color: 'var(--ids-muted)' }}>{currencySymbol}</small>
                </span>
              </div>

              {editingOrder ? (
                <div style={{ display: 'grid', gap: 8 }}>
                  <Button
                    variant="primary"
                    size="touch"
                    icon="check"
                    fullWidth
                    loading={submitting}
                    disabled={cart.length === 0 || submitting}
                    onClick={() => void handleSaveEditedOrder()}
                  >
                    {t(
                      `حفظ التعديلات على الطلب #${editingOrder.daily_order_number ?? editingOrder.id}`,
                      `Save Order #${editingOrder.daily_order_number ?? editingOrder.id} Changes`,
                    )}{' '}
                    · {moneyFmt(totals.finalTotal)}
                  </Button>
                  <Button
                    variant="secondary"
                    fullWidth
                    disabled={submitting}
                    onClick={() => resetCartState()}
                  >
                    {t('إلغاء التعديل والبدء بطلب جديد', 'Cancel Edit')}
                  </Button>
                </div>
              ) : orderType === 'takeaway' ? (
                <Button
                  variant="primary"
                  size="touch"
                  icon="cash"
                  fullWidth
                  loading={submitting}
                  disabled={cart.length === 0 || submitting}
                  onClick={() => void handleOneScreenDirectCheckout()}
                >
                  {totals.hasBaristaItems
                    ? catalog?.config.barista_workflow_mode === 'ticket_only'
                      ? t('تحصيل وطباعة بون المطبخ', 'Collect & Print Slip')
                      : t('تحصيل وإرسال للباريستا', 'Collect & Send to Barista')
                    : t('تحصيل فوري وإغلاق', 'Instant Pay & Close')}{' '}
                  · {moneyFmt(totals.finalTotal)}
                </Button>
              ) : orderType === 'delivery' ? (
                <div style={{ display: 'grid', gap: 8 }}>
                  <Button
                    variant="primary"
                    size="touch"
                    icon="send"
                    fullWidth
                    loading={submitting}
                    disabled={cart.length === 0 || submitting}
                    onClick={() => void handleSendToKitchen()}
                  >
                    {t('إرسال للباريستا · الدفع عند الاستلام', 'Send to Barista · Cash on Delivery')} · {moneyFmt(totals.finalTotal)}
                  </Button>
                  <Button
                    variant="secondary"
                    icon="cash"
                    fullWidth
                    loading={submitting}
                    disabled={cart.length === 0 || submitting}
                    onClick={() => void handleOneScreenDirectCheckout()}
                  >
                    {t('مدفوع مقدماً وإرسال للباريستا', 'Prepaid & Send to Barista')}
                  </Button>
                </div>
              ) : (
                <Button
                  variant="primary"
                  size="touch"
                  icon="send"
                  fullWidth
                  loading={submitting}
                  disabled={cart.length === 0 || submitting}
                  onClick={() => void handleSendToKitchen()}
                >
                  {t('إرسال الطلب للطاولة / الباريستا', 'Send Table Order to Barista')} · {moneyFmt(totals.finalTotal)}
                </Button>
              )}
            </div>
          </aside>
        </div>
        </>
      )}

      {tab === 'orders' && (
        <div style={{ display: 'grid', gap: 18 }}>
          {readOnly && (
            <Alert tone="info" title={t('وضع الاطلاع والمراجعة فقط', 'Read-Only Monitoring Mode')}>
              {t(
                'تحصيل الفواتير وإلغاؤها مخصص لحساب الكاشير فقط. يمكنك متابعة تفاصيل الطلبات وعرض أو طباعة الإيصالات من هنا.',
                'Payment collection and invoice voiding are restricted to Cashier accounts. You can inspect order details and view receipts here.',
              )}
            </Alert>
          )}
          <Surface
            title={t('الطلبات المفتوحة بالفرع', 'Open Branch Orders')}
            subtitle={
              readOnly
                ? t('استعراض الطلبات النشطة وتفاصيل الأصناف', 'Inspect active orders and item breakdown')
                : t('يمكن تحصيلها أو إلغاؤها مع استرجاع المخزون تلقائياً', 'Collect payment or cancel with automatic stock restoration')
            }
            noPadding
            action={
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                {(['all', 'dine_in', 'takeaway', 'delivery'] as const).map((tp) => (
                  <Button
                    key={tp}
                    variant={orderTypeFilter === tp ? 'primary' : 'secondary'}
                    size="compact"
                    onClick={() => setOrderTypeFilter(tp)}
                  >
                    {tp === 'all'
                      ? t('الكل', 'All')
                      : tp === 'dine_in'
                        ? t('صالة', 'Dine-in')
                        : tp === 'takeaway'
                          ? t('تيك أواي', 'Takeaway')
                          : t('توصيل', 'Delivery')}
                  </Button>
                ))}
                <input
                  className="ids-input"
                  style={{ width: 160, height: 30, fontSize: 12 }}
                  placeholder={t('بحث برقم/عميل/طاولة', 'Search #/guest/table')}
                  value={orderSearchFilter}
                  onChange={(e) => setOrderSearchFilter(e.target.value)}
                />
                <Button
                  variant="secondary"
                  size="compact"
                  icon="refresh"
                  onClick={() => void loadOrdersAndInvoices()}
                >
                  {t('تحديث', 'Refresh')}
                </Button>
              </div>
            }
          >
            <DataTable
              columns={orderColumns}
              rows={openOrders}
              rowKey={(row) => String(row.id)}
              loading={ordersLoading}
              emptyTitle={t('لا توجد طلبات مفتوحة مطابقة.', 'No matching open orders.')}
            />
          </Surface>

          <Surface
            title={t('سجل الفواتير', 'Invoices History')}
            subtitle={t('تصفية، مراجعة، وتصدير فواتير الفرع', 'Filter, review and export branch invoices')}
            noPadding
            action={
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                <input
                  className="ids-input"
                  style={{ width: 140, height: 30, fontSize: 12 }}
                  placeholder={t('رقم الفاتورة / الكاشير', 'Invoice # / Cashier')}
                  value={invSearch}
                  onChange={(e) => setInvSearch(e.target.value)}
                />
                <select
                  className="ids-input"
                  style={{ width: 130, height: 30, fontSize: 12 }}
                  value={invMethodFilter}
                  onChange={(e) => setInvMethodFilter(e.target.value)}
                >
                  <option value="all">{t('كل الطرق', 'All Methods')}</option>
                  {invoiceMethodFilterOptions.map(([code, label]) => (
                    <option key={code} value={code}>
                      {label}
                    </option>
                  ))}
                </select>
                <select
                  className="ids-input"
                  style={{ width: 110, height: 30, fontSize: 12 }}
                  value={invStatusFilter}
                  onChange={(e) =>
                    setInvStatusFilter(e.target.value as 'all' | 'completed' | 'cancelled')
                  }
                >
                  <option value="all">{t('كل الحالات', 'All Status')}</option>
                  <option value="completed">{t('مكتملة', 'Completed')}</option>
                  <option value="cancelled">{t('ملغاة', 'Cancelled')}</option>
                </select>
                <input
                  type="date"
                  className="ids-input"
                  style={{ width: 130, height: 30, fontSize: 12 }}
                  value={invDateFrom}
                  onChange={(e) => setInvDateFrom(e.target.value)}
                />
                <input
                  type="date"
                  className="ids-input"
                  style={{ width: 130, height: 30, fontSize: 12 }}
                  value={invDateTo}
                  onChange={(e) => setInvDateTo(e.target.value)}
                />
                <Button
                  variant="secondary"
                  size="compact"
                  icon="download"
                  onClick={exportFilteredInvoicesCsv}
                >
                  {t('CSV', 'CSV')}
                </Button>
                <Button
                  variant="secondary"
                  size="compact"
                  icon="download"
                  onClick={() => {
                    try {
                      exportInvoicesExcel(filteredInvoices, currencySymbol, lang);
                      pushToast(
                        t('تم تصدير تقرير الفواتير بصيغة Excel بنجاح', 'Invoices Excel exported successfully'),
                        'good',
                      );
                    } catch (err) {
                      pushToast(
                        err instanceof ApiError ? err.message : t('تعذر تصدير ملف Excel', 'Excel export failed'),
                        'bad',
                      );
                    }
                  }}
                >
                  {t('Excel', 'Excel')}
                </Button>
                <Button
                  variant="secondary"
                  size="compact"
                  icon="printer"
                  onClick={() =>
                    exportInvoicesPdf(filteredInvoices, {
                      currencySymbol,
                      numeralSystem,
                      lang,
                    })
                  }
                >
                  {t('PDF', 'PDF')}
                </Button>
              </div>
            }
          >
            <DataTable
              columns={invoiceColumns}
              rows={filteredInvoices}
              rowKey={(row) => String(row.id)}
              loading={ordersLoading}
              emptyTitle={t('لا توجد فواتير مطابقة للبحث.', 'No matching invoices found.')}
            />
          </Surface>
        </div>
      )}

      {tab === 'drivers' && (() => {
        const deliveryOrders = orders.filter(
          (o) =>
            o.order_type === 'delivery' &&
            o.status !== 'completed' &&
            o.status !== 'cancelled',
        );
        const filteredDrivers = driversAllList.filter((drv) => {
          const q = driverSearch.trim().toLowerCase();
          if (!q) return true;
          return `${drv.name} ${drv.phone ?? ''}`.toLowerCase().includes(q);
        });
        const driverColumns: TableColumn<DeliveryDriverRecord>[] = [
          {
            key: 'name',
            header: t('اسم الطيّار', 'Driver Name'),
            render: (row) => <strong>{row.name}</strong>,
          },
          {
            key: 'phone',
            header: t('الهاتف', 'Phone'),
            numeric: true,
            render: (row) => row.phone || '—',
          },
          {
            key: 'status',
            header: t('الحالة', 'Status'),
            render: (row) => (
              <Badge tone={row.is_active ? 'good' : 'warn'}>
                {row.is_active ? t('نشط', 'Active') : t('معطل', 'Inactive')}
              </Badge>
            ),
          },
          {
            key: 'active_orders',
            header: t('طلبات التوصيل النشطة', 'Active Delivery Orders'),
            numeric: true,
            render: (row) => {
              const assigned = deliveryOrders.filter(
                (o) => (o.driver_name ?? '').trim() === row.name.trim(),
              );
              const codTotal = assigned
                .filter((o) => o.payment_status === 'unpaid')
                .reduce((sum, o) => sum + (Number(o.amount) || 0), 0);
              return (
                <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                  <Badge tone={assigned.length > 0 ? 'info' : 'neutral'}>{assigned.length}</Badge>
                  {codTotal > 0 && (
                    <span className="ids-num ids-muted" style={{ fontSize: 11.5 }}>
                      ({moneyFmt(codTotal)} {currencySymbol} {t('تحصيل', 'COD')})
                    </span>
                  )}
                </div>
              );
            },
          },
          {
            key: 'actions',
            header: t('الإجراءات', 'Actions'),
            render: (row) => (
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                <Button
                  size="compact"
                  variant="secondary"
                  icon="edit"
                  disabled={driverManageBusy}
                  onClick={() => {
                    setDriverEditing(row);
                    setDriverFormName(row.name);
                    setDriverFormPhone(row.phone ?? '');
                    setDriverFormActive(row.is_active);
                  }}
                >
                  {t('تعديل', 'Edit')}
                </Button>
                <Switch
                  checked={row.is_active}
                  label={row.is_active ? t('مفعل', 'On') : t('معطل', 'Off')}
                  onChange={() => void handleToggleDriverActive(row)}
                />
                <Button
                  size="compact"
                  variant="danger"
                  icon="trash"
                  disabled={driverManageBusy}
                  onClick={() => void handleRemoveDriverFromDirectory(row)}
                >
                  {t('حذف', 'Delete')}
                </Button>
              </div>
            ),
          },
        ];

        const activeDriversCount = driversAllList.filter((d) => d.is_active).length;
        const unpaidCodTotal = deliveryOrders
          .filter((o) => o.payment_status === 'unpaid')
          .reduce((sum, o) => sum + (Number(o.amount) || 0), 0);

        return (
          <div style={{ display: 'grid', gap: 18 }}>
            <div className="ids-page-head">
              <div>
                <div className="ids-eyebrow">{t('الكاشير · دليل طياري التوصيل', 'CASHIER · DELIVERY DRIVERS')}</div>
                <h1>
                  {t('إدارة الطيارين ومتابعة التوصيل', 'Delivery Drivers Management')}
                  <span style={{ color: 'var(--ids-accent)' }}>.</span>
                </h1>
                <p>
                  {t(
                    'إضافة وتعديل وتفعيل الطيارين ومتابعة العهد والطلبات المفتوحة مع كل طيّار.',
                    'Add, edit, toggle active status, and monitor active delivery dispatches.',
                  )}
                </p>
              </div>
              <Button
                variant="secondary"
                size="compact"
                icon="refresh"
                onClick={() => {
                  void loadDriversList();
                  void loadOrdersAndInvoices();
                }}
              >
                {t('تحديث', 'Refresh')}
              </Button>
            </div>

            <div className="ids-stat-grid">
              <StatCard
                label={t('إجمالي الطيارين', 'Total Drivers')}
                value={<span className="ids-num">{driversAllList.length}</span>}
                icon="delivery"
              />
              <StatCard
                label={t('الطيارين النشطين', 'Active Drivers')}
                value={<span className="ids-num">{activeDriversCount}</span>}
                tone="good"
                icon="check"
              />
              <StatCard
                label={t('طلبات توصيل جارية', 'Active Deliveries')}
                value={<span className="ids-num">{deliveryOrders.length}</span>}
                tone="info"
                icon="orders"
              />
              <StatCard
                label={t('تحصيل الدفع عند الاستلام لدى الطيارين', 'Unpaid COD Balance')}
                value={
                  <span className="ids-num">
                    {moneyFmt(unpaidCodTotal)} {currencySymbol}
                  </span>
                }
                tone="warn"
                icon="cash"
              />
            </div>

            <Surface
              title={
                driverEditing
                  ? t(`تعديل بيانات الطيّار: ${driverEditing.name}`, `Edit Driver: ${driverEditing.name}`)
                  : t('إضافة طيّار جديد', 'Add New Delivery Driver')
              }
            >
              <form
                onSubmit={(e) => void handleSaveDriverForm(e)}
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fit, minmax(200px, 1fr))',
                  gap: 12,
                  alignItems: 'end',
                }}
              >
                <Input
                  label={t('اسم الطيّار', 'Driver Name')}
                  leadingIcon="users"
                  value={driverFormName}
                  onChange={(e) => setDriverFormName(e.target.value)}
                  placeholder={t('الاسم الكامل للطيّار', 'Driver full name')}
                  required
                />
                <Input
                  label={t('رقم الهاتف (اختياري)', 'Phone (Optional)')}
                  leadingIcon="phone"
                  dir="ltr"
                  mono
                  value={driverFormPhone}
                  onChange={(e) => setDriverFormPhone(e.target.value)}
                  placeholder="010..."
                />
                {driverEditing && (
                  <div style={{ paddingBottom: 8 }}>
                    <Switch
                      checked={driverFormActive}
                      label={t('نشط ومتاح للتوصيل', 'Active for dispatch')}
                      onChange={setDriverFormActive}
                    />
                  </div>
                )}
                <div style={{ display: 'flex', gap: 8 }}>
                  <Button type="submit" variant="primary" icon="check" loading={driverManageBusy}>
                    {driverEditing ? t('حفظ التعديل', 'Save Changes') : t('إضافة الطيّار', 'Add Driver')}
                  </Button>
                  {driverEditing && (
                    <Button
                      type="button"
                      variant="secondary"
                      disabled={driverManageBusy}
                      onClick={() => {
                        setDriverEditing(null);
                        setDriverFormName('');
                        setDriverFormPhone('');
                        setDriverFormActive(true);
                      }}
                    >
                      {t('إلغاء', 'Cancel')}
                    </Button>
                  )}
                </div>
              </form>
            </Surface>

            <Surface
              title={t('سجل الطيارين بالفرع', 'Branch Drivers Directory')}
              noPadding
              action={
                <input
                  className="ids-input"
                  style={{ width: 210, minHeight: 34, fontSize: 12.5 }}
                  value={driverSearch}
                  onChange={(e) => setDriverSearch(e.target.value)}
                  placeholder={t('بحث بالاسم أو رقم الهاتف...', 'Search name or phone...')}
                />
              }
            >
              <DataTable
                columns={driverColumns}
                rows={filteredDrivers}
                rowKey={(r) => String(r.id)}
                loading={driverManageBusy}
                emptyTitle={t('لا يوجد طيارون مسجلون بهذا الفرع بعد.', 'No delivery drivers registered yet.')}
              />
            </Surface>

            {deliveryOrders.length > 0 && (
              <Surface
                title={t('طلبات التوصيل المفتوحة (تعيين سريع للطيّار)', 'Open Delivery Orders (Quick Driver Assignment)')}
                noPadding
              >
                <DataTable
                  columns={orderColumns}
                  rows={deliveryOrders}
                  rowKey={(r) => String(r.id)}
                  loading={ordersLoading}
                  emptyTitle={t('لا توجد طلبات توصيل نشطة', 'No active delivery orders')}
                />
              </Surface>
            )}
          </div>
        );
      })()}

      {tab === 'shift' && (() => {
        const activeShift = activeShiftData?.active_shift ?? null;
        const liveReport = activeShiftData?.live_report ?? null;
        const dailySummary = activeShiftData?.daily_summary ?? null;
        return (
          <div style={{ display: 'grid', gap: 16 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
              <div>
                <div className="ids-eyebrow">{t('إدارة الوردية وتصفية الدرج', 'CASHIER SHIFT & DRAWER RECONCILIATION')}</div>
                <h2>{t('نظام الوردية وتقارير الطباعة (حراري + A4)', 'Cashier Shift Lifecycle & Reports')}</h2>
              </div>
              <Button
                variant="secondary"
                size="compact"
                icon="refresh"
                loading={shiftLoading}
                onClick={() => void loadShiftSummary()}
              >
                {t('تحديث الأرقام', 'Refresh')}
              </Button>
            </div>

            {!readOnly && !activeShift && (
              <Surface
                title={t('لا توجد وردية مفتوحة حالياً', 'No Open Shift Right Now')}
                subtitle={t(
                  'اضغط فتح وردية لبدء تسجيل طلبات وفواتير ورديتك الحالية، وتظل تعمل حتى تقوم بإغلاقها بنفسك.',
                  'Open a new shift with your starting drawer cash; it remains open until you close it.',
                )}
              >
                <div style={{ display: 'grid', gap: 12, maxWidth: 520 }}>
                  <Input
                    label={t('الرصيد الافتتاحي بالدرج', 'Opening Drawer Cash')}
                    type="number"
                    min="0"
                    step="0.5"
                    dir="ltr"
                    mono
                    value={openingCashInput}
                    onChange={(e) => setOpeningCashInput(e.target.value)}
                  />
                  <Input
                    label={t('ملاحظات بداية الوردية (اختياري)', 'Opening Notes (optional)')}
                    value={openingNotesInput}
                    onChange={(e) => setOpeningNotesInput(e.target.value)}
                    placeholder={t('مثال: عهدة الصباح...', 'e.g. Morning float')}
                  />
                  <div>
                    <Button
                      variant="primary"
                      size="touch"
                      icon="shift"
                      loading={shiftActionBusy}
                      onClick={() => void handleOpenShift()}
                    >
                      {t('فتح وردية جديدة وبدء العمل', 'Open Shift & Start Work')}
                    </Button>
                  </div>
                </div>
              </Surface>
            )}

            {activeShift && (
              <Surface
                title={t(`الوردية الحالية #${activeShift.id} · ${activeShift.cashier_name}`, `Active Shift #${activeShift.id} · ${activeShift.cashier_name}`)}
                subtitle={t(
                  `بدأت في: ${new Date(activeShift.opened_at).toLocaleString()} — تظل مفتوحة حتى تضغط إغلاق الوردية`,
                  `Opened: ${new Date(activeShift.opened_at).toLocaleString()} — Stays active until closed`,
                )}
                action={
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    <Button
                      variant="secondary"
                      size="compact"
                      icon="printer"
                      loading={shiftActionBusy}
                      onClick={() => void handleOpenShiftReport(activeShift.id, 'thermal')}
                    >
                      {t('تقرير حراري (كاشير)', 'Thermal Report')}
                    </Button>
                    <Button
                      variant="secondary"
                      size="compact"
                      icon="orders"
                      loading={shiftActionBusy}
                      onClick={() => void handleOpenShiftReport(activeShift.id, 'a4')}
                    >
                      {t('تقرير A4', 'A4 Report')}
                    </Button>
                    {!readOnly && (
                      <Button
                        variant="danger"
                        size="compact"
                        icon="check"
                        onClick={() => {
                          setClosingCashInput(activeShift.expected_cash);
                          setClosingNotesInput('');
                          setCloseShiftOpen(true);
                        }}
                      >
                        {t('إغلاق الوردية', 'Close Shift')}
                      </Button>
                    )}
                  </div>
                }
              >
                <div style={{ display: 'grid', gap: 14 }}>
                  <div className="ids-stat-grid">
                    <StatCard
                      label={t('صافي مبيعات الوردية', 'Shift Net Sales')}
                      value={
                        <span className="ids-num">
                          {moneyFmt(liveReport?.net_sales ?? 0)} {currencySymbol}
                        </span>
                      }
                      icon="cash"
                      tone="accent"
                    />
                    <StatCard
                      label={t('النقدي المتوقع بالدرج', 'Expected Drawer Cash')}
                      value={
                        <span className="ids-num">
                          {moneyFmt(activeShift.expected_cash)} {currencySymbol}
                        </span>
                      }
                      icon="check"
                      tone="good"
                    />
                    <StatCard
                      label={t('الافتتاحي / مبيعات الكاش', 'Opening / Cash Sales')}
                      value={
                        <span className="ids-num" style={{ fontSize: 16 }}>
                          {moneyFmt(activeShift.opening_cash)} / {moneyFmt(liveReport?.cash_sales ?? 0)}
                        </span>
                      }
                      icon="card"
                      tone="info"
                    />
                    <StatCard
                      label={t('الفواتير / بطاقة وتحويل', 'Invoices / Non-Cash')}
                      value={
                        <span className="ids-num" style={{ fontSize: 16 }}>
                          {liveReport?.completed_invoices ?? 0} · {moneyFmt(Number(liveReport?.card_sales ?? 0) + Number(liveReport?.bank_transfer_sales ?? 0) + Number(liveReport?.other_sales ?? 0))}
                        </span>
                      }
                      icon="orders"
                      tone="warn"
                    />
                  </div>

                  {liveReport && liveReport.drivers_summary.length > 0 && (
                    <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                      <strong style={{ fontSize: 12.5 }}>{t('الطيارون في الوردية:', 'Shift Drivers:')}</strong>
                      {liveReport.drivers_summary.map((d) => (
                        <Badge key={d.driver_name} tone="info">
                          {d.driver_name} ({d.orders_count}): {t('محصّل', 'Paid')} {moneyFmt(d.paid_total)} · {t('آجل', 'COD')} {moneyFmt(d.unpaid_total)}
                        </Badge>
                      ))}
                    </div>
                  )}
                </div>
              </Surface>
            )}

            <div className="ids-stat-grid">
              <StatCard
                label={t('إجمالي مبيعات اليوم بالفرع', 'Branch Today Total Sales')}
                value={
                  <span className="ids-num">
                    {moneyFmt(dailySummary?.total_sales ?? 0)} {currencySymbol}
                  </span>
                }
                icon="cash"
                tone="accent"
              />
              <StatCard
                label={t('فواتير اليوم المكتملة', 'Today Completed Invoices')}
                value={<span className="ids-num">{dailySummary?.completed_invoices ?? 0}</span>}
                icon="check"
                tone="good"
              />
              <StatCard
                label={t('نقدي / بطاقة اليوم', 'Today Cash / Card')}
                value={
                  <span className="ids-num" style={{ fontSize: 18 }}>
                    {moneyFmt(dailySummary?.cash_sales ?? 0)} / {moneyFmt(dailySummary?.card_sales ?? 0)}
                  </span>
                }
                icon="card"
                tone="info"
              />
              <StatCard
                label={t('طلبات مفتوحة / ملغاة اليوم', 'Today Open / Cancelled')}
                value={
                  <span className="ids-num">
                    {dailySummary?.open_orders ?? 0} / {dailySummary?.cancelled_orders ?? 0}
                  </span>
                }
                icon="orders"
                tone="warn"
              />
            </div>

            <Surface
              title={t('سجل الورديات وتقارير الإغلاق', 'Shifts History & Closing Reports')}
              subtitle={t('يمكنك استعراض وطباعة تقرير أي وردية على الطابعة الحرارية أو A4 في أي وقت', 'View & print any shift report on Thermal or A4')}
              noPadding
            >
              <DataTable
                columns={[
                  {
                    key: 'id',
                    header: '#',
                    numeric: true,
                    render: (s) => <span className="ids-num">#{s.id}</span>,
                  },
                  {
                    key: 'cashier',
                    header: t('الكاشير', 'Cashier'),
                    render: (s) => <strong>{s.cashier_name}</strong>,
                  },
                  {
                    key: 'status',
                    header: t('الحالة', 'Status'),
                    render: (s) => (
                      <Badge tone={s.status === 'open' ? 'good' : 'neutral'}>
                        {s.status === 'open' ? t('مفتوحة', 'Open') : t('مغلقة', 'Closed')}
                      </Badge>
                    ),
                  },
                  {
                    key: 'opened_at',
                    header: t('وقت الفتح', 'Opened At'),
                    render: (s) => <span className="ids-num">{new Date(s.opened_at).toLocaleString()}</span>,
                  },
                  {
                    key: 'closed_at',
                    header: t('وقت الإغلاق', 'Closed At'),
                    render: (s) => (
                      <span className="ids-num">
                        {s.closed_at ? new Date(s.closed_at).toLocaleString() : '—'}
                      </span>
                    ),
                  },
                  {
                    key: 'expected',
                    header: t('المتوقع / الفعلي', 'Expected / Actual'),
                    numeric: true,
                    render: (s) => (
                      <span className="ids-num">
                        {moneyFmt(s.expected_cash)} / {s.closing_cash !== null ? moneyFmt(s.closing_cash) : '—'} {currencySymbol}
                      </span>
                    ),
                  },
                  {
                    key: 'variance',
                    header: t('الفارق', 'Variance'),
                    numeric: true,
                    render: (s) => {
                      const v = Number(s.cash_variance);
                      return (
                        <Badge tone={v < 0 ? 'bad' : v > 0 ? 'warn' : 'good'}>
                          <span className="ids-num">{moneyFmt(s.cash_variance)} {currencySymbol}</span>
                        </Badge>
                      );
                    },
                  },
                  {
                    key: 'actions',
                    header: t('التقرير والطباعة', 'Report & Print'),
                    render: (s) => (
                      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                        <Button
                          size="compact"
                          variant="secondary"
                          icon="printer"
                          onClick={() => void handleOpenShiftReport(s.id, 'thermal')}
                        >
                          {t('حراري', 'Thermal')}
                        </Button>
                        <Button
                          size="compact"
                          variant="ghost"
                          icon="orders"
                          onClick={() => void handleOpenShiftReport(s.id, 'a4')}
                        >
                          A4
                        </Button>
                      </div>
                    ),
                  },
                ]}
                rows={shiftsHistory}
                rowKey={(s) => String(s.id)}
                loading={shiftLoading}
                emptyTitle={t('لا توجد ورديات مسجلة بعد — اضغط «فتح وردية جديدة» للبدء.', 'No shifts recorded yet.')}
              />
            </Surface>
          </div>
        );
      })()}

      {/* Payment Dialog */}
      <Dialog
        open={paymentDialogOpen}
        onClose={() => !submitting && setPaymentDialogOpen(false)}
        size="lg"
        title={
          payingOrderTarget
            ? t(
                `تحصيل الطلب #${payingOrderTarget.daily_order_number ?? payingOrderTarget.id}`,
                `Collect Order #${payingOrderTarget.daily_order_number ?? payingOrderTarget.id}`,
              )
            : t('تحصيل قيمة الفاتورة', 'Take Payment')
        }
        footer={
          <>
            <Button
              variant="secondary"
              disabled={submitting}
              onClick={() => setPaymentDialogOpen(false)}
            >
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              size="touch"
              icon="check"
              loading={submitting}
              onClick={() => void handleConfirmPayment()}
            >
              {t('تأكيد وإصدار الفاتورة', 'Confirm Payment')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 12 }}>
          <div
            style={{
              display: 'grid',
              gap: 6,
              padding: '10px 12px',
              borderRadius: 8,
              border: '1px solid var(--ids-border)',
              background: 'var(--ids-raised)',
            }}
          >
            <div className="ids-kv-row">
              <span className="ids-muted">{t('المجموع الفرعي', 'Subtotal')}</span>
              <span className="ids-num">{moneyFmt(paymentBreakdown.subtotal)} {currencySymbol}</span>
            </div>
            {paymentBreakdown.discount > 0 && (
              <div className="ids-kv-row">
                <span className="ids-muted">{t('الخصم', 'Discount')}</span>
                <span className="ids-num" style={{ color: 'var(--ids-warning)' }}>
                  -{moneyFmt(paymentBreakdown.discount)} {currencySymbol}
                </span>
              </div>
            )}
            {paymentBreakdown.taxAmount > 0 && (
              <div className="ids-kv-row">
                <span className="ids-muted">
                  {t('الضريبة', 'Tax')} (<span className="ids-num">{paymentBreakdown.taxRate}%</span>)
                </span>
                <span className="ids-num">{moneyFmt(paymentBreakdown.taxAmount)} {currencySymbol}</span>
              </div>
            )}
            {paymentBreakdown.serviceCharge > 0 && (
              <div className="ids-kv-row">
                <span className="ids-muted">
                  {t('رسوم الخدمة', 'Service')} (<span className="ids-num">{paymentBreakdown.serviceRate}%</span>)
                </span>
                <span className="ids-num">{moneyFmt(paymentBreakdown.serviceCharge)} {currencySymbol}</span>
              </div>
            )}
            <div
              className="ids-kv-row"
              style={{ borderTop: '1px dashed var(--ids-border-strong)', paddingTop: 6, marginTop: 2 }}
            >
              <strong>{t('الإجمالي المستحق شامل الضريبة والخدمة', 'Total Due (incl. Tax & Service)')}</strong>
              <strong style={{ fontSize: 24, color: 'var(--ids-accent)' }} className="ids-num">
                {moneyFmt(paymentDueTotal)} <small style={{ fontSize: 13 }}>{currencySymbol}</small>
              </strong>
            </div>
          </div>

          {activePaymentMethods.length === 1 ? (
            <div className="ids-kv-row" style={{ alignItems: 'center' }}>
              <span className="ids-muted">{t('طريقة الدفع', 'Payment Method')}</span>
              <div className="pos-single-method-pill">
                <Icon name={resolvePaymentMethodIcon(activePaymentMethods[0].icon)} size={15} />
                <span>
                  {isAr ? activePaymentMethods[0].label_ar : activePaymentMethods[0].label_en}
                </span>
              </div>
            </div>
          ) : (
            <div className="pos-methods-grid">
              {activePaymentMethods.map((method) => (
                <button
                  key={method.code}
                  type="button"
                  className={`pos-method-btn ${paymentMethod === method.code ? 'is-active' : ''}`}
                  onClick={() => setPaymentMethod(method.code)}
                >
                  <Icon name={resolvePaymentMethodIcon(method.icon)} size={18} />
                  <span>{isAr ? method.label_ar : method.label_en}</span>
                </button>
              ))}
            </div>
          )}

          {payingOrderTarget && (
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
              <Input
                label={t('خصم إضافي', 'Discount')}
                type="number"
                min="0"
                step="0.5"
                value={discountInput}
                onChange={(e) => setDiscountInput(e.target.value)}
                dir="ltr"
                mono
              />
              <Input
                label={t('سبب الخصم', 'Discount Reason')}
                value={discountReason}
                onChange={(e) => setDiscountReason(e.target.value)}
              />
            </div>
          )}

          {paymentMethod === 'cash' && (
            <div style={{ display: 'grid', gap: 8 }}>
              <Input
                label={t('المبلغ المدفوع نقداً', 'Cash Tendered')}
                type="number"
                step="0.5"
                value={cashTendered}
                onChange={(e) => {
                  setCashTenderedDirty(true);
                  setCashTendered(e.target.value);
                }}
                dir="ltr"
                mono
              />
              <div className="ids-kv-row">
                <span className="ids-muted">{t('الباقي للعميل', 'Change Due')}</span>
                <strong
                  className="ids-num"
                  style={{
                    color: changeAmount < 0 ? 'var(--ids-danger)' : 'var(--ids-success)',
                  }}
                >
                  {moneyFmt(changeAmount)} {currencySymbol}
                </strong>
              </div>
            </div>
          )}
        </div>
      </Dialog>

      {/* Clear Cart Confirm Dialog */}
      <Dialog
        open={clearConfirmOpen}
        onClose={() => setClearConfirmOpen(false)}
        size="sm"
        title={t('تأكيد إفراغ السلة', 'Clear Current Ticket')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setClearConfirmOpen(false)}>
              {t('تراجع', 'Keep')}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                resetCartState();
                setClearConfirmOpen(false);
              }}
            >
              {t('نعم، أفرغ السلة', 'Yes, Clear')}
            </Button>
          </>
        }
      >
        <p className="ids-muted">
          {t('سيتم مسح جميع الأصناف المحددة من السلة الحالية.', 'All selected items will be removed from the current cart.')}
        </p>
      </Dialog>

      {/* Cancel Order Confirm Dialog */}
      <Dialog
        open={Boolean(cancelTarget)}
        onClose={() => !submitting && setCancelTarget(null)}
        size="sm"
        title={t('تأكيد إلغاء الطلب', 'Cancel Open Order')}
        footer={
          <>
            <Button variant="secondary" disabled={submitting} onClick={() => setCancelTarget(null)}>
              {t('تراجع', 'Keep Order')}
            </Button>
            <Button
              variant="danger"
              loading={submitting}
              onClick={() => void handleCancelOrder()}
            >
              {t('تأكيد الإلغاء واسترجاع المخزون', 'Cancel & Restore Stock')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 10 }}>
          <p className="ids-muted">
            {cancelTarget?.payment_status === 'paid'
              ? t(
                  'تحذير: هذا الطلب مدفوع ومرتبط بفاتورة. سيتم إلغاء الطلب والفاتورة المرتبطة معاً واسترجاع المخزون وتحرير الطاولة.',
                  'Warning: This order is paid. Cancelling it will also void its linked invoice, restore stock, and free the table.',
                )
              : t(
                  'سيتم إلغاء الطلب وإرجاع كميات الأصناف المخصومة إلى مخزون الفرع وتحرير الطاولة المرتبطة.',
                  'This will cancel the order, restore deducted inventory back to branch stock, and free any occupied table.',
                )}
          </p>
          {cancelTarget?.payment_status === 'paid' && userRole === 'cashier' && (
            <>
              <Input
                label={t('اسم مستخدم المدير للاعتماد', 'Manager Username')}
                value={mgrUsername}
                onChange={(e) => setMgrUsername(e.target.value)}
              />
              <Input
                label={t('كلمة مرور المدير', 'Manager Password')}
                type="password"
                value={mgrPassword}
                onChange={(e) => setMgrPassword(e.target.value)}
              />
              <ApprovalRequestControl
                branchId={branchId}
                actionType="cancel_order"
                targetOrderId={cancelTarget.id}
                summary={t(
                  `إلغاء الطلب المدفوع #${cancelTarget.daily_order_number ?? cancelTarget.id} (${cancelTarget.amount} ${currencySymbol})`,
                  `Cancel paid order #${cancelTarget.daily_order_number ?? cancelTarget.id} (${cancelTarget.amount} ${currencySymbol})`,
                )}
                onApproved={(req) => void handleCancelOrder(req.id)}
              />
            </>
          )}
        </div>
      </Dialog>

      {/* Receipt Preview & Print Dialog */}
      <Dialog
        open={Boolean(receipt)}
        onClose={() => setReceipt(null)}
        size="lg"
        title={receipt ? t(`فاتورة #${receipt.id}`, `Receipt #${receipt.id}`) : ''}
        footer={
          <>
            <Button variant="secondary" onClick={() => setReceipt(null)}>
              {t('إغلاق', 'Close')}
            </Button>
            {receipt?.order_id && (
              <Button
                variant="secondary"
                icon="orders"
                loading={kitchenPrintBusy}
                onClick={() =>
                  void handlePreviewKitchenById(
                    receipt.order_id!,
                    `#${receipt.daily_order_number ?? receipt.order_id}`,
                  )
                }
              >
                {t('معاينة بون المطبخ', 'Preview Kitchen')}
              </Button>
            )}
            {!readOnly && receipt?.order_id && (
              <Button
                variant="secondary"
                icon="printer"
                loading={kitchenPrintBusy}
                onClick={() => void handlePrintKitchenOrder(receipt.order_id!)}
              >
                {t('طباعة بون المطبخ', 'Print Kitchen')}
              </Button>
            )}
            <Button
              variant="secondary"
              icon="orders"
              onClick={() => {
                const win = receiptIframeRef.current?.contentWindow;
                if (win) {
                  win.focus();
                  win.print();
                } else {
                  window.print();
                }
              }}
            >
              {t('طباعة المتصفح', 'Browser Print')}
            </Button>
            {!readOnly && (
              <Button
                variant="primary"
                icon="printer"
                loading={thermalBusy}
                onClick={async () => {
                  if (!receipt || !branchId) return;
                  setThermalBusy(true);
                  try {
                    const res = await apiClient.printInvoiceReceipt(receipt.id, {
                      branch_id: branchId,
                    });
                    pushToast(
                      res.dispatched_hardware
                        ? t(`تمت الطباعة الفورية (${res.printer_name})`, `Silent print sent (${res.printer_name})`)
                        : t(`تم تجهيز معاينة الطابعة (${res.printer_name})`, `Prepared preview (${res.printer_name})`),
                      'good',
                    );
                  } catch (err) {
                    pushToast(
                      err instanceof ApiError ? err.message : t('تعذر الإرسال للطابعة', 'Print failed'),
                      'bad',
                    );
                  } finally {
                    setThermalBusy(false);
                  }
                }}
              >
                {t('طباعة فورية (المحرك المدمج)', 'Instant Silent Print')}
              </Button>
            )}
          </>
        }
      >
        {receipt && receiptHtml ? (
          <div className="prn-html-frame-wrap">
            <iframe
              ref={receiptIframeRef}
              title={`Receipt #${receipt.id}`}
              className="prn-html-frame"
              style={{ width: receiptPaperWidth <= 58 ? 240 : 320 }}
              srcDoc={receiptHtml}
            />
          </div>
        ) : receipt && (
          <div className="pos-receipt-sheet">
            {receiptHtmlLoading && (
              <div className="ids-muted" style={{ textAlign: 'center', fontSize: 12, marginBottom: 8 }}>
                {t('جاري تحميل قالب الطباعة...', 'Loading print template...')}
              </div>
            )}
            <div style={{ textAlign: 'center', borderBottom: '1px dashed var(--ids-border-strong)', paddingBottom: 10 }}>
              {receipt.cafe_logo && (
                <img
                  src={receipt.cafe_logo}
                  alt={receipt.cafe_name}
                  style={{
                    maxHeight:
                      receipt.logo_size === 'large'
                        ? 76
                        : receipt.logo_size === 'small'
                          ? 38
                          : 56,
                    maxWidth: '100%',
                    objectFit: 'contain',
                    display: 'block',
                    margin: '0 auto 8px',
                  }}
                />
              )}
              <strong style={{ fontSize: 16 }}>{receipt.cafe_name}</strong>
              <div className="ids-muted" style={{ fontSize: 12 }}>
                {receipt.branch_name} · {receipt.cashier_name}
              </div>
              <div className="ids-num ids-muted" style={{ fontSize: 11 }}>
                #{receipt.id} · {new Date(receipt.created_at).toLocaleString()}
              </div>
            </div>

            <div style={{ display: 'grid', gap: 6 }}>
              {receipt.items.map((item) => (
                <div key={item.id} className="ids-kv-row" style={{ alignItems: 'flex-start' }}>
                  <span>
                    <strong className="ids-num">{item.quantity}×</strong> {item.product_name}
                    {item.modifiers_text && (
                      <div className="ids-muted" style={{ fontSize: 11 }}>
                        + {item.modifiers_text}
                      </div>
                    )}
                  </span>
                  <span className="ids-num">
                    {moneyFmt(item.total)} {receipt.currency_symbol}
                  </span>
                </div>
              ))}
            </div>

            <div style={{ borderTop: '1px dashed var(--ids-border-strong)', paddingTop: 10, display: 'grid', gap: 6 }}>
              <div className="ids-kv-row">
                <span className="ids-muted">{t('المجموع الفرعي', 'Subtotal')}</span>
                <span className="ids-num">
                  {moneyFmt(receipt.amount)} {receipt.currency_symbol}
                </span>
              </div>
              {Number(receipt.discount) > 0 && (
                <div className="ids-kv-row">
                  <span className="ids-muted">{t('الخصم', 'Discount')}</span>
                  <span className="ids-num">
                    -{moneyFmt(receipt.discount)} {receipt.currency_symbol}
                  </span>
                </div>
              )}
              {Number(receipt.tax_amount) > 0 && (
                <div className="ids-kv-row">
                  <span className="ids-muted">{t('الضريبة', 'Tax')}</span>
                  <span className="ids-num">
                    {moneyFmt(receipt.tax_amount)} {receipt.currency_symbol}
                  </span>
                </div>
              )}
              {Number(receipt.service_charge) > 0 && (
                <div className="ids-kv-row">
                  <span className="ids-muted">{t('رسوم الخدمة', 'Service Charge')}</span>
                  <span className="ids-num">
                    {moneyFmt(receipt.service_charge)} {receipt.currency_symbol}
                  </span>
                </div>
              )}
              <div className="ids-kv-row" style={{ fontSize: 16, fontWeight: 750 }}>
                <span>{t('الإجمالي النهائي', 'Final Total')}</span>
                <span className="ids-num">
                  {moneyFmt(receipt.final_amount)} {receipt.currency_symbol}
                </span>
              </div>
            </div>

            <div style={{ textAlign: 'center', fontSize: 12 }} className="ids-muted">
              {receipt.receipt_footer}
            </div>
            {receipt.qr_code_svg && (
              <div
                style={{ display: 'flex', justifyContent: 'center', marginTop: 8 }}
                dangerouslySetInnerHTML={{ __html: receipt.qr_code_svg }}
              />
            )}
          </div>
        )}
      </Dialog>

      {/* Order Details Dialog */}
      <Dialog
        open={Boolean(orderDetailsTarget)}
        onClose={() => setOrderDetailsTarget(null)}
        size="lg"
        title={
          orderDetailsTarget
            ? t(
                `تفاصيل الطلب #${orderDetailsTarget.daily_order_number ?? orderDetailsTarget.id}`,
                `Order #${orderDetailsTarget.daily_order_number ?? orderDetailsTarget.id} Details`,
              )
            : ''
        }
        footer={
          orderDetailsTarget ? (
            <>
              <Button variant="secondary" onClick={() => setOrderDetailsTarget(null)}>
                {t('إغلاق', 'Close')}
              </Button>
              <Button
                variant="secondary"
                icon="orders"
                loading={kitchenPrintBusy}
                onClick={() => void handlePreviewKitchenOrder(orderDetailsTarget)}
              >
                {t('معاينة بون المطبخ', 'Preview Kitchen Slip')}
              </Button>
              {!readOnly && (
                <Button
                  variant="primary"
                  icon="printer"
                  loading={kitchenPrintBusy}
                  onClick={() => void handlePrintKitchenOrder(orderDetailsTarget.id)}
                >
                  {t('طباعة بون المطبخ', 'Print Kitchen Slip')}
                </Button>
              )}
            </>
          ) : null
        }
      >
        {orderDetailsTarget && (
          <div style={{ display: 'grid', gap: 10 }}>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <Badge tone={orderStatusMeta(orderDetailsTarget.status, t).tone}>
                {orderStatusMeta(orderDetailsTarget.status, t).label}
              </Badge>
              {orderDetailsTarget.table_number && (
                <Badge tone="info">
                  {t(`طاولة ${orderDetailsTarget.table_number}`, `Table ${orderDetailsTarget.table_number}`)}
                </Badge>
              )}
            </div>
            {orderDetailsTarget.customer_name && (
              <div className="ids-muted" style={{ fontSize: 13 }}>
                {t('العميل:', 'Customer:')} {orderDetailsTarget.customer_name}{' '}
                {orderDetailsTarget.customer_phone ? `(${orderDetailsTarget.customer_phone})` : ''}
              </div>
            )}
            {orderDetailsTarget.order_type === 'delivery' && (
              <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                <strong style={{ fontSize: 12.5 }}>{t('الطيّار:', 'Driver:')}</strong>
                <input
                  className="ids-input"
                  list="injezly-drivers-list"
                  style={{ width: 170, height: 32, fontSize: 12.5 }}
                  placeholder={t('اسم الطيّار...', 'Driver name...')}
                  value={driverDrafts[orderDetailsTarget.id] ?? orderDetailsTarget.driver_name ?? ''}
                  onChange={(e) =>
                    setDriverDrafts((prev) => ({
                      ...prev,
                      [orderDetailsTarget.id]: e.target.value,
                    }))
                  }
                />
                {!readOnly && (
                  <Button
                    size="compact"
                    variant="secondary"
                    disabled={submitting}
                    onClick={() => void handleAssignDriverOnly(orderDetailsTarget)}
                  >
                    {t('حفظ الطيّار', 'Save Driver')}
                  </Button>
                )}
              </div>
            )}
            <div style={{ display: 'grid', gap: 6, borderTop: '1px solid var(--ids-border)', paddingTop: 8 }}>
              {orderDetailsTarget.items.map((it) => (
                <div key={it.id} className="ids-kv-row" style={{ alignItems: 'flex-start' }}>
                  <span>
                    <strong className="ids-num">{it.quantity}×</strong> {it.product_name}
                    {it.variant_size && it.variant_size !== 'قياسي' ? ` (${it.variant_size})` : ''}
                    {it.modifiers && it.modifiers.length > 0 && (
                      <div className="ids-muted" style={{ fontSize: 11 }}>
                        {it.modifiers.map((m) => `+ ${m.modifier_name}`).join(' · ')}
                      </div>
                    )}
                  </span>
                  <span className="ids-num">
                    {moneyFmt(Number(it.price) * it.quantity)} {currencySymbol}
                  </span>
                </div>
              ))}
            </div>
            {orderDetailsTarget.notes && (
              <Alert tone="info">{orderDetailsTarget.notes}</Alert>
            )}
            <div className="ids-kv-row" style={{ fontWeight: 700, borderTop: '1px solid var(--ids-border)', paddingTop: 8 }}>
              <span>{t('الإجمالي', 'Subtotal')}</span>
              <span className="ids-num">
                {moneyFmt(orderDetailsTarget.amount)} {currencySymbol}
              </span>
            </div>
          </div>
        )}
      </Dialog>

      {/* Kitchen Ticket Preview & Print Dialog */}
      <Dialog
        open={Boolean(kitchenPreview)}
        onClose={() => setKitchenPreview(null)}
        size="lg"
        title={
          kitchenPreview
            ? t(`بون المطبخ ${kitchenPreview.label}`, `Kitchen Ticket ${kitchenPreview.label}`)
            : ''
        }
        footer={
          kitchenPreview ? (
            <>
              <Button variant="secondary" onClick={() => setKitchenPreview(null)}>
                {t('إغلاق', 'Close')}
              </Button>
              <Button
                variant="secondary"
                icon="orders"
                onClick={() => {
                  const win = kitchenIframeRef.current?.contentWindow;
                  if (win) {
                    win.focus();
                    win.print();
                  }
                }}
              >
                {t('طباعة المتصفح', 'Browser Print')}
              </Button>
              {!readOnly && (
                <Button
                  variant="primary"
                  icon="printer"
                  loading={kitchenPrintBusy}
                  onClick={() => void handlePrintKitchenOrder(kitchenPreview.orderId)}
                >
                  {t('طباعة فورية (المحرك المدمج)', 'Instant Silent Print')}
                </Button>
              )}
            </>
          ) : null
        }
      >
        {kitchenPreview && (
          <div className="prn-html-frame-wrap">
            <iframe
              ref={kitchenIframeRef}
              title={`Kitchen Ticket ${kitchenPreview.label}`}
              className="prn-html-frame"
              style={{ width: kitchenPreview.paperWidth <= 58 ? 240 : 320 }}
              srcDoc={kitchenPreview.html}
            />
          </div>
        )}
      </Dialog>

      {/* Manager Authorization Dialog for Discount / Completed Order Edit */}
      <Dialog
        open={mgrAuthOpen}
        onClose={() => !(mgrAuthBusy || submitting) && setMgrAuthOpen(false)}
        title={
          mgrAuthAction === 'edit_completed_order'
            ? t('اعتماد مدير الفرع / المالك لتعديل طلب مكتمل', 'Manager Authorization to Edit Completed Order')
            : t('تفويض مدير الفرع / المالك للخصم', 'Manager Authorization for Discount')
        }
        footer={
          <>
            <Button variant="secondary" disabled={mgrAuthBusy || submitting} onClick={() => setMgrAuthOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              loading={mgrAuthAction === 'edit_completed_order' ? submitting : mgrAuthBusy}
              onClick={() => {
                if (mgrAuthAction === 'edit_completed_order') {
                  void handleSaveEditedOrder({ username: mgrUsername.trim(), password: mgrPassword });
                } else {
                  void submitManagerAuth();
                }
              }}
            >
              {mgrAuthAction === 'edit_completed_order'
                ? t('اعتماد وحفظ التعديلات', 'Authorize & Save Changes')
                : t('اعتماد الخصم', 'Authorize Discount')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 10 }}>
          <Alert tone="warn">
            {mgrAuthAction === 'edit_completed_order'
              ? t(
                  'تعديل طلب مكتمل ومدفوع (خلال 30 دقيقة) يتطلب اسم مستخدم وكلمة مرور مدير الفرع أو المالك.',
                  'Editing a completed order (within 30 minutes) requires Manager or Owner credentials.',
                )
              : t(
                  'إدخال خصم من الكاشير يتطلب اسم مستخدم وكلمة مرور مدير الفرع أو المالك.',
                  'Applying a discount requires Manager or Owner credentials.',
                )}
          </Alert>
          <Input
            label={t('اسم مستخدم المدير', 'Manager Username')}
            value={mgrUsername}
            onChange={(e) => setMgrUsername(e.target.value)}
          />
          <Input
            label={t('كلمة مرور المدير', 'Manager Password')}
            type="password"
            value={mgrPassword}
            onChange={(e) => setMgrPassword(e.target.value)}
          />
          <ApprovalRequestControl
            branchId={branchId}
            actionType={mgrAuthAction === 'edit_completed_order' ? 'edit_completed_order' : 'discount'}
            targetOrderId={mgrAuthAction === 'edit_completed_order' ? editingOrder?.id ?? null : payingOrderTarget?.id ?? null}
            summary={
              mgrAuthAction === 'edit_completed_order'
                ? t(
                    `تعديل الطلب المكتمل #${editingOrder?.daily_order_number ?? editingOrder?.id ?? ''}`,
                    `Edit completed order #${editingOrder?.daily_order_number ?? editingOrder?.id ?? ''}`,
                  )
                : t(
                    `خصم ${(payingOrderTarget ? round2(Math.max(0, Number(discountInput) || 0)) : totals.discount).toFixed(2)} ${currencySymbol}`,
                    `Discount ${(payingOrderTarget ? round2(Math.max(0, Number(discountInput) || 0)) : totals.discount).toFixed(2)} ${currencySymbol}`,
                  )
            }
            reason={discountReason}
            onApproved={(req) => {
              if (mgrAuthAction === 'edit_completed_order') {
                setMgrAuthOpen(false);
                void handleSaveEditedOrder({ approvalRequestId: req.id });
              } else {
                const discVal = payingOrderTarget
                  ? round2(Math.max(0, Number(discountInput) || 0)).toFixed(2)
                  : totals.discount.toFixed(2);
                setAuthorizedManager({
                  name: req.reviewer_name ?? t('الإدارة', 'Management'),
                  amount: discVal,
                  approvalRequestId: req.id,
                });
                setMgrAuthOpen(false);
              }
            }}
          />
        </div>
      </Dialog>

      {/* Cancel Invoice Dialog */}
      <Dialog
        open={Boolean(cancelInvoiceTarget)}
        onClose={() => !submitting && setCancelInvoiceTarget(null)}
        title={
          cancelInvoiceTarget
            ? t(`إلغاء الفاتورة #${cancelInvoiceTarget.id}`, `Cancel Invoice #${cancelInvoiceTarget.id}`)
            : ''
        }
        footer={
          <>
            <Button
              variant="secondary"
              disabled={submitting}
              onClick={() => setCancelInvoiceTarget(null)}
            >
              {t('تراجع', 'Back')}
            </Button>
            <Button
              variant="danger"
              loading={submitting}
              onClick={() => void handleConfirmCancelInvoice()}
            >
              {t('تأكيد إلغاء الفاتورة', 'Confirm Void Invoice')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 10 }}>
          <Input
            label={t('سبب الإلغاء', 'Reason')}
            value={cancelInvReason}
            onChange={(e) => setCancelInvReason(e.target.value)}
            placeholder={t('خطأ في الصنف أو تراجع العميل', 'Mistake or refund')}
          />
          {userRole === 'cashier' && (
            <>
              <Input
                label={t('اسم مستخدم المدير للاعتماد', 'Manager Username')}
                value={mgrUsername}
                onChange={(e) => setMgrUsername(e.target.value)}
              />
              <Input
                label={t('كلمة مرور المدير', 'Manager Password')}
                type="password"
                value={mgrPassword}
                onChange={(e) => setMgrPassword(e.target.value)}
              />
              {cancelInvoiceTarget && (
                <ApprovalRequestControl
                  branchId={branchId}
                  actionType="cancel_invoice"
                  targetInvoiceId={cancelInvoiceTarget.id}
                  summary={t(
                    `إلغاء الفاتورة #${cancelInvoiceTarget.id} (${cancelInvoiceTarget.final_amount} ${currencySymbol})`,
                    `Void invoice #${cancelInvoiceTarget.id} (${cancelInvoiceTarget.final_amount} ${currencySymbol})`,
                  )}
                  reason={cancelInvReason}
                  onApproved={(req) => void handleConfirmCancelInvoice(req.id)}
                />
              )}
            </>
          )}
        </div>
      </Dialog>

      {/* Drivers Directory Dialog */}
      <Dialog
        open={driversModalOpen}
        onClose={() => !driverManageBusy && setDriversModalOpen(false)}
        size="lg"
        title={t('إدارة دليل الطيارين بالفرع', 'Branch Delivery Drivers')}
        footer={
          <Button variant="secondary" onClick={() => setDriversModalOpen(false)}>
            {t('إغلاق', 'Close')}
          </Button>
        }
      >
        <div style={{ display: 'grid', gap: 12 }}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr auto', gap: 8, alignItems: 'end' }}>
            <Input
              label={t('اسم الطيّار', 'Driver Name')}
              value={newDriverName}
              onChange={(e) => setNewDriverName(e.target.value)}
              placeholder={t('مثال: أحمد محمد', 'Driver full name')}
            />
            <Input
              label={t('رقم الهاتف (اختياري)', 'Phone (optional)')}
              value={newDriverPhone}
              onChange={(e) => setNewDriverPhone(e.target.value)}
              dir="ltr"
              placeholder="010..."
            />
            <Button
              variant="primary"
              size="compact"
              loading={driverManageBusy}
              onClick={() => void handleAddDriverToDirectory()}
            >
              {t('إضافة', 'Add')}
            </Button>
          </div>
          {driversList.length === 0 ? (
            <Alert tone="info">
              {t('لا يوجد طيارون مسجلون بعد. أضف أسماء الطيارين هنا للاختيار السريع في الطلبات.', 'No saved drivers yet.')}
            </Alert>
          ) : (
            <div style={{ display: 'grid', gap: 6, maxHeight: 260, overflowY: 'auto' }}>
              {driversList.map((drv) => (
                <div
                  key={drv.id}
                  className="ids-kv-row"
                  style={{
                    padding: '8px 10px',
                    borderRadius: 8,
                    border: '1px solid var(--ids-border)',
                    background: 'var(--ids-raised)',
                  }}
                >
                  <div>
                    <strong>{drv.name}</strong>
                    {drv.phone && <span className="ids-muted ids-num" style={{ marginInlineStart: 8 }}>{drv.phone}</span>}
                  </div>
                  <div style={{ display: 'flex', gap: 6 }}>
                    <Button
                      size="compact"
                      variant="secondary"
                      onClick={() => {
                        setDriverName(drv.name);
                        setDriversModalOpen(false);
                      }}
                    >
                      {t('اختيار', 'Select')}
                    </Button>
                    <Button
                      size="compact"
                      variant="danger"
                      disabled={driverManageBusy}
                      onClick={() => void handleRemoveDriverFromDirectory(drv)}
                    >
                      {t('حذف', 'Delete')}
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </Dialog>

      {/* Close Shift Dialog */}
      <Dialog
        open={closeShiftOpen}
        onClose={() => !shiftActionBusy && setCloseShiftOpen(false)}
        title={
          activeShiftData?.active_shift
            ? t(`إغلاق الوردية #${activeShiftData.active_shift.id}`, `Close Shift #${activeShiftData.active_shift.id}`)
            : t('إغلاق الوردية', 'Close Shift')
        }
        footer={
          <>
            <Button variant="secondary" disabled={shiftActionBusy} onClick={() => setCloseShiftOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={shiftActionBusy} onClick={() => void handleCloseShift()}>
              {t('تأكيد إغلاق الوردية واستخراج التقرير', 'Confirm Close & Generate Report')}
            </Button>
          </>
        }
      >
        {activeShiftData?.active_shift && (() => {
          const expected = Number(activeShiftData.active_shift.expected_cash);
          const actual = Number(closingCashInput);
          const variance = Number.isFinite(actual) ? round2(actual - expected) : 0;
          return (
            <div style={{ display: 'grid', gap: 12 }}>
              <div className="ids-kv-row">
                <span>{t('الرصيد الافتتاحي', 'Opening Cash')}</span>
                <strong className="ids-num">{moneyFmt(activeShiftData.active_shift.opening_cash)} {currencySymbol}</strong>
              </div>
              <div className="ids-kv-row">
                <span>{t('مبيعات النقدي في الوردية', 'Shift Cash Sales')}</span>
                <strong className="ids-num">{moneyFmt(activeShiftData.live_report?.cash_sales ?? 0)} {currencySymbol}</strong>
              </div>
              <div className="ids-kv-row">
                <span>{t('النقدي المتوقع في الدرج', 'Expected Drawer Cash')}</span>
                <strong className="ids-num">{moneyFmt(expected)} {currencySymbol}</strong>
              </div>
              <Input
                label={t('المبلغ النقدي الفعلي بعد عدّ الدرج', 'Actual Counted Cash')}
                type="number"
                min="0"
                step="0.5"
                dir="ltr"
                mono
                value={closingCashInput}
                onChange={(e) => setClosingCashInput(e.target.value)}
              />
              <Alert tone={variance < 0 ? 'bad' : variance > 0 ? 'warn' : 'good'}>
                {t('الفارق (العجز / الزيادة):', 'Cash Variance:')}{' '}
                <strong className="ids-num" dir="ltr">{moneyFmt(variance)} {currencySymbol}</strong>
              </Alert>
              <Input
                label={t('ملاحظات الإغلاق (اختياري)', 'Closing Notes (optional)')}
                value={closingNotesInput}
                onChange={(e) => setClosingNotesInput(e.target.value)}
                placeholder={t('تبرير أي عجز أو زيادة...', 'Optional notes...')}
              />
            </div>
          );
        })()}
      </Dialog>

      {/* Shift Report Preview & Print Dialog (Thermal & A4) */}
      <Dialog
        open={Boolean(shiftReportTarget)}
        onClose={() => !shiftPrintBusy && setShiftReportTarget(null)}
        size="xl"
        className="prn-dialog-wide"
        title={
          shiftReportTarget
            ? t(
                `تقرير الوردية #${shiftReportTarget.shift.id} (${shiftReportFormat === 'a4' ? 'A4 مكتبي' : 'حراري للكاشير'})`,
                `Shift #${shiftReportTarget.shift.id} Report (${shiftReportFormat === 'a4' ? 'A4' : 'Thermal'})`,
              )
            : ''
        }
        footer={
          shiftReportTarget ? (
            <>
              <Button variant="secondary" onClick={() => setShiftReportTarget(null)}>
                {t('إغلاق', 'Close')}
              </Button>
              <Button
                variant="secondary"
                icon="download"
                onClick={() => shiftReportIframeRef.current?.contentWindow?.print()}
              >
                {t('طباعة النظام / حفظ ملف', 'System Print / Save PDF')}
              </Button>
              {!readOnly && (
                <Button
                  variant="primary"
                  icon="printer"
                  loading={shiftPrintBusy}
                  onClick={() => void handleHardwarePrintShiftReport()}
                >
                  {t(
                    shiftReportFormat === 'a4' ? 'طباعة التقرير على ورق كبير' : 'طباعة على طابعة الكاشير',
                    shiftReportFormat === 'a4' ? 'Print A4 Report' : 'Print Thermal Report',
                  )}
                </Button>
              )}
            </>
          ) : null
        }
      >
        {shiftReportTarget && (
          <div style={{ display: 'grid', gap: 12 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
              <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                <Button
                  size="compact"
                  variant={shiftReportFormat === 'thermal' ? 'primary' : 'secondary'}
                  onClick={() => {
                    setShiftReportFormat('thermal');
                    setShiftReportPrinterId(null);
                  }}
                >
                  {t('طابعة الكاشير الصغيرة (تلقائي / يدوي)', 'Cashier Thermal (Auto/Manual)')}
                </Button>
                <Button
                  size="compact"
                  variant={shiftReportFormat === 'a4' ? 'primary' : 'secondary'}
                  onClick={() => {
                    setShiftReportFormat('a4');
                    setShiftReportPrinterId(null);
                  }}
                >
                  {t('تقرير مكتبي كبير', 'Office A4 Sheet')}
                </Button>
                <Badge tone={shiftReportEngine === 'webview2-driver-pdf' && shiftReportPdfUrl ? 'good' : 'neutral'}>
                  {shiftReportEngine === 'webview2-driver-pdf' && shiftReportPdfUrl
                    ? t('معاينة مطابقة للطباعة 100%', '100% Exact WYSIWYG PDF')
                    : t('معاينة الصفحة', 'HTML Preview')}
                </Badge>
              </div>

              {branchPrinters.length > 0 && (
                <select
                  className="ids-input"
                  style={{ width: 220, height: 34, fontSize: 12.5 }}
                  value={shiftReportPrinterId ?? ''}
                  onChange={(e) =>
                    setShiftReportPrinterId(e.target.value ? Number(e.target.value) : null)
                  }
                >
                  <option value="">{t('تحديد الطابعة تلقائياً حسب المقاس', 'Auto-select printer by format')}</option>
                  {branchPrinters
                    .filter((p) => p.is_active)
                    .map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name} ({p.paper_width_mm >= 200 ? 'A4' : `${p.paper_width_mm}mm`})
                      </option>
                    ))}
                </select>
              )}
            </div>

            <div className="prn-html-frame-wrap" style={{ minHeight: 420 }}>
              {shiftReportLoading ? (
                <div className="ids-muted">{t('جاري تجهيز التقرير...', 'Rendering shift report...')}</div>
              ) : shiftReportEngine === 'webview2-driver-pdf' && shiftReportPdfUrl ? (
                <iframe
                  ref={shiftReportIframeRef}
                  title="Shift Report WYSIWYG Preview"
                  className="prn-pdf-frame"
                  style={{ height: 480 }}
                  src={`${shiftReportPdfUrl}#toolbar=0&navpanes=0&view=FitH`}
                />
              ) : (
                <iframe
                  ref={shiftReportIframeRef}
                  title="Shift Report HTML Preview"
                  className="prn-html-frame"
                  style={{
                    width: shiftReportFormat === 'a4' ? '100%' : 320,
                    height: 480,
                  }}
                  srcDoc={shiftReportHtml}
                />
              )}
            </div>
          </div>
        )}
      </Dialog>

      {/* Inline Open Shift Dialog */}
      <Dialog
        open={openShiftDialogOpen}
        onClose={() => !shiftActionBusy && setOpenShiftDialogOpen(false)}
        title={t('فتح وردية كاشير جديدة', 'Open New Cashier Shift')}
        footer={
          <>
            <Button variant="secondary" disabled={shiftActionBusy} onClick={() => setOpenShiftDialogOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              icon="shift"
              loading={shiftActionBusy}
              onClick={() => void handleOpenShift()}
            >
              {t('بدء الوردية', 'Start Shift')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'grid', gap: 10 }}>
          <Input
            label={t('الرصيد الافتتاحي بالدرج', 'Opening Drawer Cash')}
            type="number"
            step="0.01"
            min="0"
            value={openingCashInput}
            onChange={(e) => setOpeningCashInput(e.target.value)}
            dir="ltr"
            mono
          />
          <Input
            label={t('ملاحظات فتح الوردية (اختياري)', 'Opening Notes (Optional)')}
            value={openingNotesInput}
            onChange={(e) => setOpeningNotesInput(e.target.value)}
          />
        </div>
      </Dialog>

      <Dialog
        open={tablePickerOpen}
        onClose={() => setTablePickerOpen(false)}
        size="lg"
        title={t('اختيار الطاولة', 'Select Table')}
      >
        <div style={{ display: 'grid', gap: 12 }}>
          <Input
            label={t('بحث عن طاولة', 'Search table')}
            leadingIcon="search"
            value={tablePickerSearch}
            onChange={(e) => setTablePickerSearch(e.target.value)}
            placeholder={t('ابحث برقم الطاولة أو المنطقة...', 'Search by table number or area...')}
          />

          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {(
              [
                ['all', t('الكل', 'All')],
                ['available', t('متاحة', 'Available')],
                ['occupied', t('مشغولة', 'Occupied')],
                ['reserved', t('محجوزة', 'Reserved')],
              ] as const
            ).map(([statusKey, label]) => (
              <Button
                key={statusKey}
                type="button"
                size="compact"
                variant={tablePickerStatus === statusKey ? 'primary' : 'secondary'}
                onClick={() => setTablePickerStatus(statusKey)}
              >
                {label}
              </Button>
            ))}
          </div>

          {tableLocations.length > 0 && (
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <Button
                type="button"
                size="compact"
                variant={tablePickerLocation === 'all' ? 'primary' : 'secondary'}
                onClick={() => setTablePickerLocation('all')}
              >
                {t('جميع المناطق', 'All Areas')}
              </Button>
              {tableLocations.map((loc) => (
                <Button
                  key={loc}
                  type="button"
                  size="compact"
                  variant={tablePickerLocation === loc ? 'primary' : 'secondary'}
                  onClick={() => setTablePickerLocation(loc)}
                >
                  {loc}
                </Button>
              ))}
            </div>
          )}

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <Button
                type="button"
                size="compact"
                variant={selectedTableId === null ? 'primary' : 'secondary'}
                onClick={() => {
                  setSelectedTableId(null);
                  setTablePickerOpen(false);
                }}
              >
                {t('بدون طاولة محددة', 'No specific table')}
              </Button>
              {userRole === 'cashier' && onNavigateTab && (
                <Button
                  type="button"
                  size="compact"
                  variant="secondary"
                  icon="shift"
                  onClick={() => {
                    setTablePickerOpen(false);
                    onNavigateTab('reservations');
                  }}
                >
                  {t('إدارة وحجز الطاولات', 'Manage Reservations')}
                </Button>
              )}
            </div>
            <span className="ids-muted" style={{ fontSize: 12 }}>
              {t(
                `${filteredPickerTables.length} طاولة مطابقة`,
                `${filteredPickerTables.length} matching table(s)`,
              )}
            </span>
          </div>

          {filteredPickerTables.length === 0 ? (
            <Alert tone="info">
              {t('لا توجد طاولات مطابقة للبحث أو التصفية.', 'No tables match the current filter.')}
            </Alert>
          ) : (
            <div className="pos-table-picker-grid">
              {filteredPickerTables.map((tb) => {
                const isSelected = tb.id === selectedTableId;
                const hasActiveOrder = orders.some(
                  (o) => o.table_id === tb.id && o.status !== 'completed' && o.status !== 'cancelled',
                );
                return (
                  <div
                    key={tb.id}
                    role="button"
                    tabIndex={0}
                    className={`pos-table-picker-card ${isSelected ? 'is-selected' : ''}`}
                    onClick={() => {
                      setSelectedTableId(tb.id);
                      setTablePickerOpen(false);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        setSelectedTableId(tb.id);
                        setTablePickerOpen(false);
                      }
                    }}
                  >
                    <div
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'center',
                        gap: 6,
                      }}
                    >
                      <strong className="ids-num" style={{ fontSize: 14 }}>
                        {t(`طاولة #${tb.number}`, `Table #${tb.number}`)}
                      </strong>
                      <Badge
                        tone={
                          tb.status === 'available'
                            ? 'good'
                            : tb.status === 'occupied'
                              ? 'warn'
                              : 'info'
                        }
                      >
                        {tb.status === 'available'
                          ? t('متاحة', 'Available')
                          : tb.status === 'occupied'
                            ? t('مشغولة', 'Occupied')
                            : t('محجوزة', 'Reserved')}
                      </Badge>
                    </div>
                    <div className="ids-muted" style={{ fontSize: 12 }}>
                      <span className="ids-num">{tb.capacity}</span> {t('مقاعد', 'seats')}
                      {tb.location ? ` · ${tb.location}` : ''}
                    </div>
                    {!readOnly && tb.status === 'occupied' && !hasActiveOrder && (
                      <div style={{ marginTop: 6 }}>
                        <Button
                          type="button"
                          variant="secondary"
                          size="compact"
                          icon="check"
                          disabled={submitting}
                          onClick={(e) => {
                            e.stopPropagation();
                            void handleQuickFreeTable(tb.id);
                          }}
                        >
                          {t('تحرير الطاولة', 'Free Table')}
                        </Button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </Dialog>

      <ProductCustomizeDialog
        open={Boolean(customizeDialogState)}
        product={customizeDialogState?.product ?? null}
        modifierGroups={catalog?.modifier_groups ?? []}
        initialVariantId={customizeDialogState?.initialVariantId ?? null}
        initialModifierIds={customizeDialogState?.initialModifierIds ?? []}
        initialNotes={customizeDialogState?.initialNotes ?? ''}
        currencySymbol={currencySymbol}
        enforceStockLimits={enforceStockLimits}
        mode={customizeDialogState?.replaceKey ? 'edit' : 'add'}
        onClose={() => setCustomizeDialogState(null)}
        onConfirm={(variant, modifiers, notesText) => {
          if (!customizeDialogState) return;
          upsertConfiguredCartItem(
            customizeDialogState.product,
            variant,
            modifiers,
            notesText,
            customizeDialogState.replaceKey,
          );
          setCustomizeDialogState(null);
        }}
      />
    </>
  );
}
