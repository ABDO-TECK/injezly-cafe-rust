export type UserRole = 'owner' | 'branch_manager' | 'employee' | 'cashier' | 'waiter';

export interface AuthUser {
  id: number;
  username: string;
  name: string;
  email: string;
  role: UserRole;
  branch_id: number | null;
  branch_name: string | null;
}

export interface BranchSummary {
  id: number;
  name: string;
  address: string;
  phone: string | null;
}

export interface HealthPayload {
  status: string;
  service: string;
  version: string;
  engine: string;
  database: string;
}

export interface ActivationStatusPayload {
  activated: boolean;
  processor_id: string;
  hdd_id: string;
}

export interface LoginPayload {
  user: AuthUser;
  token: string;
  redirect_path: string;
}

export interface MePayload {
  user: AuthUser;
  redirect_path: string;
}

export interface BranchesPayload {
  branches: BranchSummary[];
  assigned_branch_id: number | null;
}

export interface OwnerPingPayload {
  ok: boolean;
  role: string;
}

export interface BranchScopePayload {
  ok: boolean;
  branch_id: number;
  role: UserRole;
}

export type OrderType = 'dine_in' | 'delivery' | 'takeaway';
export type PaymentMethod = 'cash' | 'credit_card' | 'bank_transfer' | 'other';
export type ServiceChargeType = 'fixed' | 'percentage';

export interface PosConfig {
  tax_rate: string;
  service_fee_rate: string;
  cafe_name: string;
  receipt_footer: string;
  currency_code: string;
  currency_symbol: string;
}

export interface PosCategory {
  id: number;
  name: string;
  name_ar: string | null;
  name_en: string | null;
}

export interface PosVariant {
  id: number;
  product_id: number;
  size: string;
  price: string;
  stock_qty: number | null;
  is_available: boolean;
}

export interface PosProduct {
  id: number;
  name: string;
  description: string | null;
  category: string | null;
  category_id: number | null;
  base_price: string;
  use_variants: boolean;
  variants: PosVariant[];
}

export interface PosTable {
  id: number;
  number: number;
  status: string;
  location: string | null;
  capacity: number;
}

export interface PosCatalogPayload {
  branch_id: number;
  config: PosConfig;
  categories: PosCategory[];
  products: PosProduct[];
  tables: PosTable[];
}

export interface OrderItemRequest {
  product_id: number;
  variant_id: number | null;
  quantity: number;
  notes?: string;
}

export interface OrderItemDetail {
  id: number;
  order_id: number;
  product_id: number;
  product_name: string;
  product_variant_id: number | null;
  variant_size: string | null;
  quantity: number;
  price: string;
  notes: string | null;
  status: string;
}

export interface OrderDetail {
  id: number;
  daily_order_number: number | null;
  branch_id: number;
  table_id: number | null;
  table_number: number | null;
  waiter_id: number;
  cashier_id: number | null;
  status: string;
  order_type: OrderType;
  amount: string;
  notes: string | null;
  customer_name: string | null;
  customer_phone: string | null;
  customer_address: string | null;
  created_at: string;
  invoice_id: number | null;
  items: OrderItemDetail[];
}

export interface InvoiceSummary {
  id: number;
  branch_id: number;
  order_id: number | null;
  daily_order_number: number | null;
  cashier_id: number;
  cashier_name: string;
  amount: string;
  discount: string;
  tax_rate: string;
  tax_amount: string;
  final_amount: string;
  payment_method: PaymentMethod;
  service_charge: string;
  service_charge_type: ServiceChargeType;
  service_charge_rate: string;
  status: string;
  discount_reason: string | null;
  notes: string | null;
  created_at: string;
}

export interface InvoiceItemRow {
  id: number;
  invoice_id: number;
  product_name: string;
  quantity: number;
  price: string;
  total: string;
}

export interface InvoiceReceipt extends InvoiceSummary {
  items: InvoiceItemRow[];
  cafe_name: string;
  receipt_footer: string;
  currency_code: string;
  currency_symbol: string;
  branch_name: string;
}

export interface ShiftSummary {
  branch_id: number;
  completed_invoices: number;
  total_sales: string;
  cash_sales: string;
  card_sales: string;
  other_sales: string;
  open_orders: number;
  cancelled_orders: number;
}

export type OrderStatus = 'pending' | 'preparing' | 'ready' | 'delivered' | 'completed' | 'cancelled';
export type TableStatus = 'available' | 'occupied' | 'reserved';
export type ReservationStatus = 'pending' | 'confirmed' | 'completed' | 'cancelled';

export interface KdsTicketItem {
  id: number;
  order_id: number;
  product_id: number;
  product_name: string;
  category_name: string;
  variant_size: string | null;
  quantity: number;
  notes: string | null;
  status: string;
}

export interface KdsTicket {
  id: number;
  daily_order_number: number | null;
  branch_id: number;
  table_id: number | null;
  table_number: number | null;
  order_type: OrderType;
  status: OrderStatus;
  notes: string | null;
  customer_name: string | null;
  created_at: string;
  items: KdsTicketItem[];
}

export interface FloorTableSummary {
  id: number;
  number: number;
  status: TableStatus;
  location: string | null;
  capacity: number;
  active_order_id: number | null;
  active_order_number: number | null;
  active_order_status: OrderStatus | null;
  active_order_amount: string | null;
  active_items_count: number;
  next_reservation_id: number | null;
  next_reservation_customer: string | null;
  next_reservation_time: string | null;
}

export interface TableReservation {
  id: number;
  table_id: number;
  table_number: number;
  branch_id: number;
  customer_name: string;
  customer_phone: string | null;
  reservation_datetime: string;
  end_datetime: string | null;
  persons: number;
  status: ReservationStatus;
  notes: string | null;
  created_by: number;
  created_at: string;
}

export interface TableRequest {
  id: number;
  branch_id: number;
  waiter_id: number;
  waiter_name: string;
  capacity: number;
  location: string | null;
  notes: string | null;
  status: 'pending' | 'approved' | 'rejected';
  manager_id: number | null;
  response_notes: string | null;
  created_at: string;
  updated_at: string;
}

export interface TableRequestDecision {
  request: TableRequest;
  created_table: PosTable | null;
}

export type InventoryAdjustMode = 'add' | 'remove' | 'set';

export interface ManagerRecentOrder {
  id: number;
  daily_order_number: number | null;
  status: string;
  order_type: string;
  table_number: number | null;
  waiter_name: string | null;
  amount: string;
  created_at: string;
}

export interface BranchOverview {
  branch_id: number;
  branch_name: string;
  currency_code: string;
  currency_symbol: string;
  sales_today: string;
  discounts_today: string;
  orders_today: number;
  open_tickets: number;
  awaiting_kitchen: number;
  tables_total: number;
  tables_occupied: number;
  tables_available: number;
  tables_reserved: number;
  pending_table_requests: number;
  staff_count: number;
  low_stock_count: number;
  out_of_stock_count: number;
  unavailable_items_count: number;
  recent_orders: ManagerRecentOrder[];
}

export interface InventoryItem {
  inventory_id: number | null;
  variant_id: number;
  product_id: number;
  product_name: string;
  category_name: string | null;
  size: string;
  price: string;
  quantity: number;
  is_available: boolean;
  last_updated: string | null;
}

export interface InventoryHistoryEntry {
  id: number;
  inventory_id: number;
  product_variant_id: number;
  product_name: string;
  size: string;
  type: 'add' | 'remove' | 'order';
  change_amount: number;
  old_quantity: number;
  new_quantity: number;
  notes: string | null;
  user_id: number;
  user_name: string;
  created_at: string;
}

export interface BranchCategoryAvailability {
  id: number;
  name: string;
  name_ar: string | null;
  name_en: string | null;
  global_available: boolean;
  is_available: boolean;
  product_count: number;
}

export interface BranchVariantAvailability {
  id: number;
  product_id: number;
  size: string;
  price: string;
  stock_qty: number | null;
  is_available: boolean;
}

export interface BranchProductAvailability {
  id: number;
  name: string;
  category_id: number | null;
  category_name: string | null;
  price: string | null;
  use_variants: boolean;
  global_available: boolean;
  is_available: boolean;
  variants: BranchVariantAvailability[];
}

export interface BranchAvailabilityCatalog {
  branch_id: number;
  categories: BranchCategoryAvailability[];
  products: BranchProductAvailability[];
}

export interface StaffMember {
  id: number;
  username: string;
  name: string;
  email: string;
  phone: string | null;
  role: UserRole;
  branch_id: number | null;
  active_sessions: number;
  created_at: string;
}

export class ApiError extends Error {
  status: number;
  code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

const TOKEN_STORAGE_KEY = 'injezly_token';
const API_BASE_STORAGE_KEY = 'injezly_api_base';

export function isTauriRuntime(): boolean {
  if (typeof window === 'undefined') return false;
  return (
    '__TAURI_INTERNALS__' in window ||
    window.location.protocol === 'tauri:' ||
    window.location.hostname === 'tauri.localhost'
  );
}

export function getApiBaseUrl(): string {
  const custom = window.localStorage.getItem(API_BASE_STORAGE_KEY)?.trim();
  if (custom) {
    return custom.replace(/\/+$/, '');
  }
  return isTauriRuntime() ? 'http://127.0.0.1:8080' : '';
}

export function setApiBaseUrl(url: string): void {
  const normalized = url.trim().replace(/\/+$/, '');
  if (normalized) {
    window.localStorage.setItem(API_BASE_STORAGE_KEY, normalized);
  } else {
    window.localStorage.removeItem(API_BASE_STORAGE_KEY);
  }
}

export function getStoredToken(): string | null {
  return window.sessionStorage.getItem(TOKEN_STORAGE_KEY);
}

export function setStoredToken(token: string | null): void {
  if (token) {
    window.sessionStorage.setItem(TOKEN_STORAGE_KEY, token);
  } else {
    window.sessionStorage.removeItem(TOKEN_STORAGE_KEY);
  }
}

async function apiFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const baseUrl = getApiBaseUrl();
  const headers = new Headers(init.headers);
  if (!headers.has('Content-Type') && init.body) {
    headers.set('Content-Type', 'application/json');
  }

  const token = getStoredToken();
  if (token && !headers.has('Authorization')) {
    headers.set('Authorization', `Bearer ${token}`);
  }

  let response: Response;
  try {
    response = await fetch(`${baseUrl}${path}`, {
      ...init,
      headers,
      credentials: 'include',
    });
  } catch {
    throw new ApiError(0, 'network_error', 'تعذر الاتصال بخادم Rust المحلي.');
  }

  if (!response.ok) {
    let code = 'http_error';
    let message = `HTTP ${response.status}`;
    try {
      const errBody = (await response.json()) as { error?: string; message?: string };
      if (errBody.error) code = errBody.error;
      if (errBody.message) message = errBody.message;
    } catch {
      // keep fallback HTTP error
    }
    throw new ApiError(response.status, code, message);
  }

  return (await response.json()) as T;
}

export const apiClient = {
  getHealth: () => apiFetch<HealthPayload>('/api/v1/health'),
  getActivationStatus: () => apiFetch<ActivationStatusPayload>('/api/v1/system/activation'),
  postActivate: (serialKey: string) =>
    apiFetch<ActivationStatusPayload>('/api/v1/system/activation', {
      method: 'POST',
      body: JSON.stringify({ serial_key: serialKey }),
    }),
  postLogin: (username: string, password: string) =>
    apiFetch<LoginPayload>('/api/v1/auth/login', {
      method: 'POST',
      body: JSON.stringify({ username, password }),
    }),
  postLogout: () => apiFetch<{ success: boolean }>('/api/v1/auth/logout', { method: 'POST' }),
  getMe: () => apiFetch<MePayload>('/api/v1/auth/me'),
  getBranches: () => apiFetch<BranchesPayload>('/api/v1/branches'),
  getOwnerPing: () => apiFetch<OwnerPingPayload>('/api/v1/owner/ping'),
  getBranchScopeCheck: () => apiFetch<BranchScopePayload>('/api/v1/branch/scope-check'),
  getPosCatalog: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<PosCatalogPayload>(`/api/v1/pos/catalog${qs}`);
  },
  listPosOrders: (branchId?: number | null, status?: string) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    if (status) params.set('status', status);
    const qs = params.toString() ? `?${params.toString()}` : '';
    return apiFetch<OrderDetail[]>(`/api/v1/pos/orders${qs}`);
  },
  createPosOrder: (payload: {
    branch_id?: number | null;
    order_type: OrderType;
    table_id?: number | null;
    customer_name?: string;
    customer_phone?: string;
    customer_address?: string;
    notes?: string;
    items: OrderItemRequest[];
  }) =>
    apiFetch<OrderDetail>('/api/v1/pos/orders', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  payPosOrder: (
    orderId: number,
    payload: {
      branch_id?: number | null;
      payment_method: PaymentMethod;
      discount?: string;
      discount_reason?: string;
      notes?: string;
    },
  ) =>
    apiFetch<InvoiceReceipt>(`/api/v1/pos/orders/${orderId}/pay`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  cancelPosOrder: (orderId: number, branchId?: number | null, reason?: string) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/cancel`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null, reason }),
    }),
  directPosCheckout: (payload: {
    branch_id?: number | null;
    order_type: OrderType;
    table_id?: number | null;
    customer_name?: string;
    customer_phone?: string;
    customer_address?: string;
    payment_method: PaymentMethod;
    discount?: string;
    discount_reason?: string;
    notes?: string;
    items: OrderItemRequest[];
  }) =>
    apiFetch<InvoiceReceipt>('/api/v1/pos/checkout', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  listPosInvoices: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<InvoiceSummary[]>(`/api/v1/pos/invoices${qs}`);
  },
  getPosInvoice: (invoiceId: number, branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<InvoiceReceipt>(`/api/v1/pos/invoices/${invoiceId}${qs}`);
  },
  getPosShiftSummary: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<ShiftSummary>(`/api/v1/pos/shift-summary${qs}`);
  },
  getKdsQueue: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<KdsTicket[]>(`/api/v1/kds/queue${qs}`);
  },
  transitionOrderStatus: (
    orderId: number,
    status: OrderStatus,
    branchId?: number | null,
    notes?: string,
  ) =>
    apiFetch<OrderDetail>(`/api/v1/orders/${orderId}/status`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null, status, notes }),
    }),
  getFloorTables: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<FloorTableSummary[]>(`/api/v1/floor/tables${qs}`);
  },
  updateTableStatus: (tableId: number, status: TableStatus, branchId?: number | null) =>
    apiFetch<PosTable>(`/api/v1/floor/tables/${tableId}/status`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null, status }),
    }),
  listReservations: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<TableReservation[]>(`/api/v1/floor/reservations${qs}`);
  },
  createReservation: (payload: {
    branch_id?: number | null;
    table_id: number;
    customer_name: string;
    customer_phone?: string;
    reservation_datetime: string;
    persons: number;
    notes?: string;
  }) =>
    apiFetch<TableReservation>('/api/v1/floor/reservations', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateReservationStatus: (
    reservationId: number,
    status: ReservationStatus,
    branchId?: number | null,
  ) =>
    apiFetch<TableReservation>(`/api/v1/floor/reservations/${reservationId}/status`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null, status }),
    }),
  listTableRequests: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<TableRequest[]>(`/api/v1/floor/table-requests${qs}`);
  },
  createTableRequest: (payload: {
    branch_id?: number | null;
    capacity: number;
    location?: string;
    notes?: string;
  }) =>
    apiFetch<TableRequest>('/api/v1/floor/table-requests', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  respondTableRequest: (
    requestId: number,
    approve: boolean,
    branchId?: number | null,
    responseNotes?: string,
  ) =>
    apiFetch<TableRequestDecision>(`/api/v1/floor/table-requests/${requestId}/respond`, {
      method: 'POST',
      body: JSON.stringify({
        branch_id: branchId ?? null,
        approve,
        response_notes: responseNotes,
      }),
    }),
  getManagerOverview: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<BranchOverview>(`/api/v1/manager/overview${qs}`);
  },
  getManagerInventory: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<InventoryItem[]>(`/api/v1/manager/inventory${qs}`);
  },
  getManagerInventoryHistory: (branchId?: number | null, limit = 50) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    params.set('limit', String(limit));
    return apiFetch<InventoryHistoryEntry[]>(`/api/v1/manager/inventory/history?${params.toString()}`);
  },
  adjustManagerInventory: (payload: {
    branch_id?: number | null;
    variant_id: number;
    mode: InventoryAdjustMode;
    amount: number;
    notes?: string;
  }) =>
    apiFetch<InventoryItem>('/api/v1/manager/inventory/adjust', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getManagerAvailability: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<BranchAvailabilityCatalog>(`/api/v1/manager/availability${qs}`);
  },
  toggleManagerCategoryAvailability: (
    categoryId: number,
    isAvailable: boolean,
    branchId?: number | null,
  ) =>
    apiFetch<{ id: number; branch_id: number; is_available: boolean }>(
      `/api/v1/manager/availability/categories/${categoryId}`,
      {
        method: 'POST',
        body: JSON.stringify({ branch_id: branchId ?? null, is_available: isAvailable }),
      },
    ),
  toggleManagerProductAvailability: (
    productId: number,
    isAvailable: boolean,
    branchId?: number | null,
  ) =>
    apiFetch<{ id: number; branch_id: number; is_available: boolean }>(
      `/api/v1/manager/availability/products/${productId}`,
      {
        method: 'POST',
        body: JSON.stringify({ branch_id: branchId ?? null, is_available: isAvailable }),
      },
    ),
  toggleManagerVariantAvailability: (
    variantId: number,
    isAvailable: boolean,
    branchId?: number | null,
  ) =>
    apiFetch<{ id: number; branch_id: number; is_available: boolean }>(
      `/api/v1/manager/availability/variants/${variantId}`,
      {
        method: 'POST',
        body: JSON.stringify({ branch_id: branchId ?? null, is_available: isAvailable }),
      },
    ),
  getManagerStaff: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<StaffMember[]>(`/api/v1/manager/staff${qs}`);
  },
  createManagerStaff: (payload: {
    branch_id?: number | null;
    username: string;
    password: string;
    name: string;
    email?: string;
    phone?: string;
    role: 'cashier' | 'waiter' | 'employee';
  }) =>
    apiFetch<StaffMember>('/api/v1/manager/staff', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateManagerStaff: (
    staffId: number,
    payload: {
      branch_id?: number | null;
      name: string;
      email?: string;
      phone?: string;
      role: 'cashier' | 'waiter' | 'employee';
    },
  ) =>
    apiFetch<StaffMember>(`/api/v1/manager/staff/${staffId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  resetManagerStaffPassword: (
    staffId: number,
    newPassword: string,
    branchId?: number | null,
  ) =>
    apiFetch<{ success: boolean; id: number }>(
      `/api/v1/manager/staff/${staffId}/reset-password`,
      {
        method: 'POST',
        body: JSON.stringify({ branch_id: branchId ?? null, new_password: newPassword }),
      },
    ),
  deleteManagerStaff: (staffId: number, branchId?: number | null) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/manager/staff/${staffId}/delete`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
};
