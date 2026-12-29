import { appRealtime, WsTransportError } from './realtime';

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
  database_error?: string;
  database_error_code?: string;
  database_source?: string;
  suggested_fix_ar?: string;
  suggested_fix_en?: string;
}

export interface DesktopDiagnosticsPayload {
  version: string;
  stage: string;
  server_listening: boolean;
  bind_address: string;
  actual_port: number;
  bind_error: string | null;
  ipc_bridge_ready: boolean;
  self_probe_ok: boolean | null;
  self_probe_detail: string | null;
  windows_proxy: string | null;
  database_mode: string;
  database_source: string;
  database_url_masked: string | null;
  database_connected: boolean;
  database_error: string | null;
  error_code: string | null;
  summary_ar: string | null;
  summary_en: string | null;
  suggested_fix_ar: string | null;
  suggested_fix_en: string | null;
  data_dir: string;
  install_dir: string;
  boot_log_path: string;
  boot_log_tail: string[];
  pg_log_tail: string[];
  legacy_env_detected: string | null;
  updated_at: string;
}

export interface ActivationStatusPayload {
  activated: boolean;
  license_mode: string;
  plan_code: string;
  plan_label_ar: string;
  plan_label_en: string;
  machine_code: string;
  processor_id: string;
  hdd_id: string;
  install_volume_id: string;
  data_volume_id: string;
  expires_at: string | null;
  days_remaining: number | null;
  trial_used: boolean;
  lock_reason: string | null;
  clock_status: string;
  clock_message: string | null;
  clock_diff_secs: number;
}

export interface LoginPayload {
  user: AuthUser;
  token: string;
  redirect_path: string;
}

export interface MePayload {
  user: AuthUser;
  redirect_path: string;
  access_mode?: 'local' | 'remote';
  remote_read_only?: boolean;
  client_ip?: string;
}

export interface RemoteAccessPolicy {
  remote_access_enabled: boolean;
  remote_allow_branch_manager: boolean;
  remote_read_only: boolean;
  remote_custom_cidrs: string;
}

export interface TailscaleStatusPayload {
  installed: boolean;
  connected: boolean;
  backend_state: string;
  tailscale_ipv4: string | null;
  dns_name: string | null;
  host_name: string | null;
  primary_url: string | null;
  remote_urls: string[];
  qr_svg: string | null;
}

export interface ActiveSessionRow {
  id: number;
  user_id: number;
  username: string;
  user_name: string;
  role: string;
  branch_id: number | null;
  branch_name: string | null;
  ip_address: string | null;
  user_agent: string | null;
  last_activity: string;
  expires_at: string;
  created_at: string;
  is_current: boolean;
  is_remote: boolean;
}

export interface RemoteAccessOverviewPayload {
  policy: RemoteAccessPolicy;
  tailscale: TailscaleStatusPayload;
  active_port: number;
  lan_urls: string[];
  current_access_mode: 'local' | 'remote';
  sessions: ActiveSessionRow[];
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
export type PaymentMethod = string;
export type ServiceChargeType = 'fixed' | 'percentage';

export interface PaymentMethodOption {
  code: string;
  label_ar: string;
  label_en: string;
  icon: string;
  is_active: boolean;
  is_system?: boolean;
}

export interface PosConfig {
  tax_rate: string;
  service_fee_rate: string;
  cafe_name: string;
  receipt_footer: string;
  cafe_logo: string;
  logo_size: string;
  qr_code_url: string;
  currency_code: string;
  currency_symbol: string;
  barista_workflow_mode: 'ticket_only' | 'screen_only' | 'screen_and_ticket';
  auto_print_customer_receipt: boolean;
  auto_print_kitchen_ticket: boolean;
  barista_enable_keyboard_bump: boolean;
  barista_enable_double_tap_bump: boolean;
  barista_auto_clear_minutes: number;
  inventory_enabled: boolean;
  allow_negative_stock: boolean;
  require_open_shift_for_sales: boolean;
  remote_access_enabled?: boolean;
  reset_order_counter_on_shift: boolean;
  show_unavailable_products_in_pos?: boolean;
  allow_waiter_table_requests?: boolean;
  allow_waiter_reservations?: boolean;
  show_kitchen_buttons?: boolean;
  numeral_system?: 'western' | 'arabic_indic';
  payment_methods?: PaymentMethodOption[];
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
  available_servings: number | null;
  stock_deduction_qty: number;
  stock_deduction_unit: string;
  stock_unit: string;
  is_available: boolean;
}

export interface ModifierOption {
  id: number;
  group_id: number;
  name: string;
  price: string;
  material_id: number | null;
  material_name: string | null;
  material_unit: string | null;
  deduct_quantity: number;
  deduct_unit: string;
  sort_order: number;
  is_active: boolean;
}

export interface ModifierGroup {
  id: number;
  branch_id: number | null;
  name: string;
  selection_mode: 'single' | 'multiple';
  is_required: boolean;
  max_selections: number | null;
  sort_order: number;
  is_active: boolean;
  options: ModifierOption[];
  category_ids: number[];
  product_ids: number[];
}

export interface ModifierGroupUpsertPayload {
  branch_id?: number | null;
  name: string;
  selection_mode: 'single' | 'multiple';
  is_required: boolean;
  max_selections?: number | null;
  sort_order?: number;
  is_active: boolean;
  options: Array<{
    id?: number | null;
    name: string;
    price: string | number;
    material_id?: number | null;
    deduct_quantity?: string | number;
    deduct_unit?: string;
    is_active?: boolean;
  }>;
  category_ids: number[];
  product_ids: number[];
}

export interface OrderItemModifier {
  id: number;
  order_item_id: number;
  modifier_option_id: number | null;
  group_name: string;
  modifier_name: string;
  price: string;
}

export interface PosProduct {
  id: number;
  name: string;
  description: string | null;
  category: string | null;
  category_id: number | null;
  base_price: string;
  use_variants: boolean;
  requires_barista: boolean;
  stock_unit: string;
  track_inventory: boolean;
  sell_by_weight: boolean;
  shared_product_stock: boolean;
  is_available?: boolean;
  modifier_group_ids: number[];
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
  modifier_groups: ModifierGroup[];
}

export interface OrderItemRequest {
  product_id: number;
  variant_id: number | null;
  quantity: number;
  notes?: string;
  modifier_option_ids?: number[];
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
  modifiers?: OrderItemModifier[];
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
  payment_status: 'unpaid' | 'paid';
  order_type: OrderType;
  amount: string;
  notes: string | null;
  customer_name: string | null;
  customer_phone: string | null;
  customer_address: string | null;
  driver_name: string | null;
  requires_barista: boolean;
  barista_dismissed_at: string | null;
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
  amount_paid: string;
  change_amount: string;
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
  modifiers_text?: string | null;
}

export interface InvoiceReceipt extends InvoiceSummary {
  items: InvoiceItemRow[];
  cafe_name: string;
  receipt_footer: string;
  cafe_logo: string;
  logo_size: string;
  qr_code_url: string;
  qr_code_svg: string | null;
  currency_code: string;
  currency_symbol: string;
  branch_name: string;
}

export interface DeliveryCustomerSuggestion {
  customer_name: string;
  customer_phone: string;
  customer_address: string;
  order_count: number;
  last_order_date: string;
}

export interface VerifyManagerResponse {
  authorized: boolean;
  manager_id: number;
  manager_name: string;
  role: UserRole;
}

export interface ProfileActivityRow {
  id: number;
  action: string;
  details: string | null;
  created_at: string;
}

export interface UserProfilePayload {
  id: number;
  username: string;
  name: string;
  email: string;
  phone: string | null;
  role: UserRole;
  branch_id: number | null;
  branch_name: string | null;
  recent_activities: ProfileActivityRow[];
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

export interface DeliveryDriverRecord {
  id: number;
  branch_id: number;
  name: string;
  phone: string | null;
  is_active: boolean;
  created_at: string;
}

export interface CashierShiftRecord {
  id: number;
  branch_id: number;
  cashier_id: number;
  cashier_name: string;
  status: 'open' | 'closed' | string;
  opening_cash: string;
  closing_cash: string | null;
  expected_cash: string;
  cash_variance: string;
  opening_notes: string | null;
  closing_notes: string | null;
  opened_at: string;
  closed_at: string | null;
}

export interface ShiftReportOrderTypeBreakdown {
  order_type: string;
  orders_count: number;
  sales_total: string;
}

export interface ShiftReportProductLine {
  product_name: string;
  quantity_sold: number;
  revenue: string;
}

export interface ShiftReportDriverLine {
  driver_name: string;
  orders_count: number;
  paid_total: string;
  unpaid_total: string;
}

export interface ShiftReportInvoiceRow {
  id: number;
  daily_order_number: number | null;
  order_type: string;
  final_amount: string;
  payment_method: string;
  status: string;
  driver_name: string | null;
  created_at: string;
}

export interface ShiftFullReport {
  shift: CashierShiftRecord;
  cafe_name: string;
  branch_name: string;
  branch_address: string;
  branch_phone: string | null;
  currency_symbol: string;
  completed_invoices: number;
  cancelled_invoices: number;
  gross_subtotal: string;
  total_discounts: string;
  total_tax: string;
  total_service_charge: string;
  net_sales: string;
  cash_sales: string;
  card_sales: string;
  bank_transfer_sales: string;
  other_sales: string;
  open_orders: number;
  cancelled_orders: number;
  total_orders: number;
  by_order_type: ShiftReportOrderTypeBreakdown[];
  top_products: ShiftReportProductLine[];
  drivers_summary: ShiftReportDriverLine[];
  invoices: ShiftReportInvoiceRow[];
}

export interface ActiveShiftPayload {
  active_shift: CashierShiftRecord | null;
  live_report: ShiftFullReport | null;
  daily_summary: ShiftSummary;
}

export type OrderStatus =
  | 'pending'
  | 'preparing'
  | 'ready'
  | 'out_for_delivery'
  | 'delivered'
  | 'completed'
  | 'cancelled';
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
  modifiers?: OrderItemModifier[];
}

export interface KdsTicket {
  id: number;
  daily_order_number: number | null;
  branch_id: number;
  table_id: number | null;
  table_number: number | null;
  order_type: OrderType;
  status: OrderStatus;
  payment_status: 'unpaid' | 'paid';
  driver_name: string | null;
  barista_dismissed_at: string | null;
  needs_kitchen_attention?: boolean;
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

export interface BranchCashierSummary {
  id: number;
  name: string;
  username: string;
}

export type InventoryAdjustMode = 'add' | 'remove' | 'set' | 'waste' | 'audit';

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

export interface ActiveShiftOverviewRow {
  shift_id: number;
  branch_id: number;
  branch_name: string;
  cashier_id: number;
  cashier_name: string;
  opened_at: string;
  opening_cash: string;
  invoices_count: number;
  sales_total: string;
}

export interface OverviewStockAlertRow {
  kind: 'material' | 'recipe' | 'direct';
  branch_id: number;
  branch_name: string;
  item_id: number;
  name: string;
  subtitle: string | null;
  status: 'out' | 'low';
  quantity_display: string;
  limiting_material_name: string | null;
}

export interface BranchOverview {
  branch_id: number;
  branch_name: string;
  currency_code: string;
  currency_symbol: string;
  sales_today: string;
  discounts_today: string;
  orders_today: number;
  cancelled_orders_today: number;
  open_tickets: number;
  awaiting_kitchen: number;
  tables_total: number;
  tables_occupied: number;
  tables_available: number;
  tables_reserved: number;
  pending_table_requests: number;
  staff_count: number;
  inventory_enabled: boolean;
  allow_negative_stock: boolean;
  require_open_shift_for_sales: boolean;
  remote_access_enabled?: boolean;
  reset_order_counter_on_shift: boolean;
  low_stock_count: number;
  out_of_stock_count: number;
  direct_low_stock_count: number;
  direct_out_of_stock_count: number;
  recipe_low_stock_count: number;
  recipe_out_of_stock_count: number;
  materials_count: number;
  materials_low_stock_count: number;
  materials_out_of_stock_count: number;
  unavailable_items_count: number;
  active_shifts_count: number;
  active_shifts: ActiveShiftOverviewRow[];
  unpaid_cod_orders_count: number;
  unpaid_cod_total: string;
  active_drivers_count: number;
  modifier_groups_count: number;
  payment_breakdown_today: PaymentBreakdownRow[];
  recent_orders: ManagerRecentOrder[];
}

export interface InventoryRecipeComponent {
  material_id: number;
  material_name: string;
  required_qty: number;
  required_unit: string;
  material_stock: number;
  material_unit: string;
  max_servings: number;
}

export interface InventoryItem {
  inventory_id: number | null;
  branch_id: number;
  branch_name: string;
  variant_id: number;
  product_id: number;
  product_name: string;
  category_name: string | null;
  size: string;
  price: string;
  quantity: number;
  unit: string;
  min_stock_level: number;
  cost_per_unit: string | null;
  stock_deduction_qty: number;
  stock_deduction_unit: string;
  track_inventory: boolean;
  sell_by_weight: boolean;
  shared_product_stock: boolean;
  has_recipe: boolean;
  available_servings: number | null;
  limiting_material_name: string | null;
  recipe_components: InventoryRecipeComponent[];
  is_available: boolean;
  last_updated: string | null;
}

export interface InventoryHistoryEntry {
  id: number;
  inventory_id: number;
  product_variant_id: number;
  branch_id: number;
  branch_name: string;
  product_name: string;
  size: string;
  type: 'add' | 'remove' | 'order' | 'waste' | 'audit' | 'transfer_in' | 'transfer_out';
  change_amount: number;
  old_quantity: number;
  new_quantity: number;
  unit: string;
  notes: string | null;
  user_id: number;
  user_name: string;
  created_at: string;
}

export interface MaterialStockItem {
  material_id: number;
  stock_id: number | null;
  branch_id: number;
  branch_name: string;
  scope_branch_id: number | null;
  name: string;
  sku: string | null;
  category: string | null;
  unit: string;
  cost_per_unit: string;
  quantity: number;
  min_stock_level: number;
  is_active: boolean;
  linked_variants_count: number;
  last_updated: string | null;
}

export interface MaterialHistoryEntry {
  id: number;
  material_id: number;
  material_name: string;
  branch_id: number;
  branch_name: string;
  type: 'add' | 'remove' | 'order' | 'waste' | 'audit' | 'transfer_in' | 'transfer_out';
  change_amount: number;
  old_quantity: number;
  new_quantity: number;
  unit: string;
  notes: string | null;
  user_id: number;
  user_name: string;
  created_at: string;
}

export interface MaterialLinkResult {
  material_id: number;
  material_name: string;
  mode: 'link' | 'unlink';
  affected_variants: number;
  converted_from_direct: number;
  reverted_to_direct: number;
  tracking_enabled_products: number;
}

export interface AutoBackupSchedulePayload {
  enabled: boolean;
  frequency: 'daily' | 'every_6h' | 'every_12h' | 'weekly';
  backup_time: string;
  weekday: number;
  retention_count: number;
  last_run_at: string | null;
  last_error: string | null;
}

export interface BranchSettingsPayload {
  branch_id: number;
  branch_address: string;
  branch_phone: string | null;
  cafe_name: string;
  tax_rate: string;
  service_fee_rate: string;
  time_format: string;
  show_kitchen_buttons: boolean;
  show_financial_details: boolean;
  barista_workflow_mode: 'ticket_only' | 'screen_only' | 'screen_and_ticket';
  auto_print_customer_receipt: boolean;
  auto_print_kitchen_ticket: boolean;
  barista_enable_keyboard_bump: boolean;
  barista_enable_double_tap_bump: boolean;
  barista_auto_clear_minutes: number;
  barista_grid_columns: number;
  barista_card_density: 'compact' | 'balanced' | 'comfortable';
  barista_max_rows: number;
  inventory_enabled: boolean;
  allow_negative_stock: boolean;
  require_open_shift_for_sales: boolean;
  remote_access_enabled?: boolean;
  reset_order_counter_on_shift: boolean;
  show_unavailable_products_in_pos: boolean;
  allow_waiter_table_requests: boolean;
  allow_waiter_reservations: boolean;
  barista_sound_preset: string;
  barista_custom_sound: string;
  barista_custom_sound_name: string;
  waiter_notifications_enabled?: boolean;
  waiter_sound_enabled?: boolean;
  waiter_sound_preset?: string;
  waiter_custom_sound?: string;
  waiter_custom_sound_name?: string;
  numeral_system: 'western' | 'arabic_indic';
  payment_methods?: PaymentMethodOption[];
  has_overrides: boolean;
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

export interface DailySalesPoint {
  date: string;
  current_sales: string;
  previous_sales: string;
  orders_count: number;
}

export interface BranchPerformanceRow {
  branch_id: number;
  branch_name: string;
  sales_today: string;
  sales_30d: string;
  orders_count: number;
  share_percent: string;
}

export interface OwnerRecentOrder {
  id: number;
  daily_order_number: number | null;
  branch_id: number;
  branch_name: string;
  order_type: string;
  status: string;
  amount: string;
  created_at: string;
}

export interface OwnerOverview {
  branch_id: number | null;
  currency_code: string;
  currency_symbol: string;
  net_sales_today: string;
  discounts_today: string;
  net_sales_30d: string;
  paid_orders_today: number;
  paid_orders_30d: number;
  cancelled_orders_today: number;
  average_ticket: string;
  active_branches: number;
  total_users: number;
  total_products: number;
  total_categories: number;
  open_tickets: number;
  awaiting_kitchen: number;
  tables_total: number;
  tables_occupied: number;
  active_shifts_count: number;
  active_shifts: ActiveShiftOverviewRow[];
  unpaid_cod_orders_count: number;
  unpaid_cod_total: string;
  active_drivers_count: number;
  modifier_groups_count: number;
  inventory_enabled: boolean;
  allow_negative_stock: boolean;
  require_open_shift_for_sales: boolean;
  remote_access_enabled?: boolean;
  low_stock_count: number;
  out_of_stock_count: number;
  materials_count: number;
  materials_low_stock_count: number;
  materials_out_of_stock_count: number;
  recipe_out_of_stock_count: number;
  critical_stock_watch: OverviewStockAlertRow[];
  payment_breakdown_today: PaymentBreakdownRow[];
  sales_last_7_days: DailySalesPoint[];
  branch_performance: BranchPerformanceRow[];
  recent_orders: OwnerRecentOrder[];
}

export interface OwnerBranch {
  id: number;
  name: string;
  address: string;
  phone: string | null;
  manager_id: number | null;
  manager_name: string | null;
  users_count: number;
  tables_count: number;
  orders_count: number;
  sales_today: string;
  created_at: string;
}

export interface OwnerCategory {
  id: number;
  name: string;
  name_ar: string | null;
  name_en: string | null;
  description: string | null;
  availability: boolean;
  branch_ids: number[];
  modifier_group_ids?: number[];
  product_count: number;
}

export interface VariantRecipeItem {
  material_id: number;
  material_name?: string | null;
  material_unit?: string | null;
  quantity_required: number;
  unit: string;
}

export interface VariantRecipeInput {
  material_id: number;
  quantity_required: string | number;
  unit: string;
}

export interface OwnerVariant {
  id: number;
  product_id: number;
  size: string;
  price: string;
  cost_price: string | null;
  stock_deduction_qty: number;
  stock_deduction_unit: string;
  recipes: VariantRecipeItem[];
}

export interface OwnerProduct {
  id: number;
  name: string;
  description: string | null;
  category_id: number | null;
  category_name: string | null;
  price: string;
  cost_price: string | null;
  use_variants: boolean;
  availability: boolean;
  requires_barista: boolean;
  stock_unit: string;
  track_inventory: boolean;
  sell_by_weight: boolean;
  shared_product_stock: boolean;
  branch_ids: number[];
  modifier_group_ids?: number[];
  variants: OwnerVariant[];
}

export interface OwnerCatalog {
  categories: OwnerCategory[];
  products: OwnerProduct[];
}

export interface OwnerUser {
  id: number;
  username: string;
  name: string;
  email: string;
  phone: string | null;
  role: UserRole;
  branch_id: number | null;
  branch_name: string | null;
  active_sessions: number;
  created_at: string;
}

export interface PaymentBreakdownRow {
  payment_method: string;
  invoices_count: number;
  total_amount: string;
}

export interface FinancialDailyRow {
  date: string;
  invoices_count: number;
  gross_sales: string;
  discounts: string;
  tax_amount: string;
  service_charge: string;
  net_sales: string;
  estimated_cost: string;
  waste_cost: string;
  estimated_profit: string;
  profit_margin_pct: string;
  cancelled_orders_count: number;
}

export interface TopProductReportRow {
  product_name: string;
  units_sold: number;
  revenue: string;
  estimated_cost: string;
  estimated_profit: string;
  profit_margin_pct: string;
}

export interface StaffReportRow {
  user_id: number;
  user_name: string;
  role: string;
  invoices_count: number;
  total_sales: string;
  total_discounts: string;
  average_invoice: string;
}

export interface OrderTypeReportRow {
  order_type: string;
  invoices_count: number;
  gross_sales: string;
  net_sales: string;
  estimated_cost: string;
  estimated_profit: string;
  share_percent: string;
}

export interface ShiftPeriodRow {
  shift_id: number;
  branch_id: number;
  branch_name: string;
  cashier_name: string;
  status: string;
  opened_at: string;
  closed_at: string | null;
  opening_cash: string;
  expected_cash: string;
  closing_cash: string | null;
  cash_variance: string;
  invoices_count: number;
  net_sales: string;
}

export interface ShiftsPeriodSummary {
  total_shifts: number;
  open_shifts: number;
  closed_shifts: number;
  total_opening_cash: string;
  total_expected_cash: string;
  total_closing_cash: string;
  total_cash_variance: string;
  shifts: ShiftPeriodRow[];
}

export interface DriverReportRow {
  driver_name: string;
  orders_count: number;
  paid_orders_count: number;
  unpaid_orders_count: number;
  paid_total: string;
  unpaid_total: string;
  total_sales: string;
}

export interface ModifierReportRow {
  modifier_name: string;
  group_name: string;
  times_selected: number;
  revenue: string;
  estimated_cost: string;
}

export interface InventoryFinancialSummary {
  direct_stock_value: string;
  materials_stock_value: string;
  total_stock_value: string;
  low_stock_products: number;
  out_of_stock_products: number;
  low_stock_materials: number;
  out_of_stock_materials: number;
  period_waste_cost: string;
  period_restock_cost: string;
}

export interface BranchFinancialRow {
  branch_id: number;
  branch_name: string;
  invoices_count: number;
  gross_sales: string;
  discounts: string;
  net_sales: string;
  estimated_cost: string;
  waste_cost: string;
  estimated_profit: string;
  profit_margin_pct: string;
  cancelled_orders_count: number;
  share_percent: string;
}

export interface FinancialReport {
  start_date: string;
  end_date: string;
  branch_id: number | null;
  currency_code: string;
  currency_symbol: string;
  gross_sales: string;
  total_discounts: string;
  total_tax: string;
  total_service_charge: string;
  net_sales: string;
  items_cogs: string;
  modifiers_cogs: string;
  manual_costs: string;
  estimated_cost: string;
  estimated_profit: string;
  profit_margin_pct: string;
  waste_cost: string;
  net_profit_after_waste: string;
  net_margin_after_waste_pct: string;
  modifiers_revenue: string;
  invoices_count: number;
  cancelled_orders_count: number;
  cancelled_orders_amount: string;
  cancelled_invoices_count: number;
  cancelled_invoices_amount: string;
  unpaid_orders_count: number;
  unpaid_orders_amount: string;
  average_invoice: string;
  payment_breakdown: PaymentBreakdownRow[];
  order_type_breakdown: OrderTypeReportRow[];
  daily_series: FinancialDailyRow[];
  branch_breakdown: BranchPerformanceRow[];
  branch_financials: BranchFinancialRow[];
  top_products: TopProductReportRow[];
  top_modifiers: ModifierReportRow[];
  staff_performance: StaffReportRow[];
  delivery_drivers: DriverReportRow[];
  shifts_summary: ShiftsPeriodSummary;
  inventory_summary: InventoryFinancialSummary;
}

export interface WorkflowSettingsPayload {
  barista_workflow_mode: 'ticket_only' | 'screen_only' | 'screen_and_ticket';
  auto_print_customer_receipt: boolean;
  auto_print_kitchen_ticket: boolean;
  barista_enable_keyboard_bump: boolean;
  barista_enable_double_tap_bump: boolean;
  barista_auto_clear_minutes: number;
  barista_sound_preset: string;
  barista_custom_sound: string;
  barista_custom_sound_name: string;
  barista_grid_columns?: number;
  barista_card_density?: 'compact' | 'balanced' | 'comfortable';
  barista_max_rows?: number;
  waiter_notifications_enabled?: boolean;
  waiter_sound_enabled?: boolean;
  waiter_sound_preset?: string;
  waiter_custom_sound?: string;
  waiter_custom_sound_name?: string;
}

export interface ReceiptFieldSlot {
  key: 'logo' | 'cafe_name' | 'invoice_title' | 'branch_name' | 'branch_phone' | 'branch_address';
  visible: boolean;
  align: 'right' | 'center' | 'left';
}

export interface ReceiptDetailSlot {
  key:
    | 'date'
    | 'time'
    | 'cashier'
    | 'branch'
    | 'order_type'
    | 'table_number'
    | 'waiter_name'
    | 'table_or_waiter'
    | 'customer_name'
    | 'customer_phone'
    | 'customer_address'
    | 'driver_name';
  visible: boolean;
  align: 'right' | 'center' | 'left';
  zone: 'right' | 'left' | 'full';
}

export interface ReceiptColumnsConfig {
  show_index: boolean;
  show_product: boolean;
  show_quantity: boolean;
  show_unit_price: boolean;
  show_line_total: boolean;
  show_item_notes: boolean;
  modifiers_display_mode?: 'all' | 'paid_only' | 'none';
  show_payment_method: boolean;
  show_amount_paid: boolean;
  show_change_amount: boolean;
  show_discount_row: boolean;
  show_tax_row: boolean;
  show_service_charge_row: boolean;
}

export interface KitchenColumnsConfig {
  show_index: boolean;
  show_product: boolean;
  show_quantity: boolean;
  show_notes: boolean;
}

export interface ReceiptCustomFont {
  id: string;
  name: string;
  format: 'truetype' | 'opentype' | 'woff' | 'woff2';
  data_url: string;
}

export interface ReceiptTextStyle {
  font_family: string;
  size_pct: number;
  font_weight: number;
}

export interface ReceiptTypographyConfig {
  global_font: string;
  header_title: ReceiptTextStyle;
  invoice_title: ReceiptTextStyle;
  header_sub: ReceiptTextStyle;
  details: ReceiptTextStyle;
  table_header: ReceiptTextStyle;
  table_body: ReceiptTextStyle;
  totals: ReceiptTextStyle;
  footer: ReceiptTextStyle;
}

export type ReceiptTableBorderStyle = 'full' | 'horizontal' | 'dashed' | 'none';

export interface TableSectionStyle {
  width_pct: number;
  cell_pad_y_tenths_mm: number;
  cell_pad_x_tenths_mm: number;
  margin_y_tenths_mm: number;
  border_style: ReceiptTableBorderStyle;
}

export interface ReceiptColumnWidths {
  index_pct: number;
  product_pct: number;
  quantity_pct: number;
  unit_price_pct: number;
  line_total_pct: number;
}

export interface ReceiptTablesConfig {
  density_preset: 'ultra_compact' | 'compact' | 'balanced' | 'spacious' | 'custom';
  global_section_gap_tenths_mm: number;
  details_row_gap_tenths_mm: number;
  details_col_gap_tenths_mm: number;
  details_border_style: 'none' | 'bottom' | 'box' | 'dashed_box';
  items_table: TableSectionStyle;
  totals_table: TableSectionStyle;
  totals_label_pct: number;
  column_widths: ReceiptColumnWidths;
  kitchen_table: TableSectionStyle;
}

export interface PrintTemplateSettings {
  show_logo: boolean;
  show_qr: boolean;
  qr_size_mm: number;
  header_blocks: ReceiptFieldSlot[];
  detail_blocks: ReceiptDetailSlot[];
  receipt_columns: ReceiptColumnsConfig;
  kitchen_columns: KitchenColumnsConfig;
  custom_fonts: ReceiptCustomFont[];
  typography: ReceiptTypographyConfig;
  tables: ReceiptTablesConfig;
  show_footer_branch_address?: boolean;
  show_footer_branch_phone?: boolean;
  show_footer_message?: boolean;
  custom_branch_address?: string;
  custom_branch_phone?: string;
  qr_label?: string;
  show_kitchen_footer_note?: boolean;
  kitchen_footer_note?: string;
}

export interface CashierPrintSettingsPayload {
  cafe_name: string;
  receipt_footer: string;
  cafe_logo: string;
  logo_size: string;
  qr_code_url: string;
  barista_workflow_mode: 'ticket_only' | 'screen_only' | 'screen_and_ticket';
  auto_print_customer_receipt: boolean;
  auto_print_kitchen_ticket: boolean;
  barista_enable_keyboard_bump: boolean;
  barista_enable_double_tap_bump: boolean;
  barista_auto_clear_minutes: number;
  template: PrintTemplateSettings;
}

export interface SystemSettingsPayload {
  cafe_name: string;
  tax_rate: string;
  service_fee_rate: string;
  receipt_footer: string;
  cafe_logo: string;
  logo_size: string;
  qr_code_url: string;
  timezone: string;
  time_format: string;
  show_kitchen_buttons: boolean;
  show_financial_details: boolean;
  barista_workflow_mode: 'ticket_only' | 'screen_only' | 'screen_and_ticket';
  auto_print_customer_receipt: boolean;
  auto_print_kitchen_ticket: boolean;
  barista_enable_keyboard_bump: boolean;
  barista_enable_double_tap_bump: boolean;
  barista_auto_clear_minutes: number;
  barista_sound_preset: string;
  barista_custom_sound: string;
  barista_custom_sound_name: string;
  barista_grid_columns: number;
  barista_card_density: 'compact' | 'balanced' | 'comfortable';
  barista_max_rows: number;
  inventory_enabled: boolean;
  allow_negative_stock: boolean;
  require_open_shift_for_sales: boolean;
  remote_access_enabled?: boolean;
  reset_order_counter_on_shift: boolean;
  show_unavailable_products_in_pos: boolean;
  allow_waiter_table_requests: boolean;
  allow_waiter_reservations: boolean;
  waiter_notifications_enabled?: boolean;
  waiter_sound_enabled?: boolean;
  waiter_sound_preset?: string;
  waiter_custom_sound?: string;
  waiter_custom_sound_name?: string;
  numeral_system: 'western' | 'arabic_indic';
  payment_methods?: PaymentMethodOption[];
}

export interface BranchDetailStaffRow {
  id: number;
  username: string;
  name: string;
  role: UserRole;
  email: string;
  phone: string | null;
}

export interface BranchDetailTableRow {
  id: number;
  number: number;
  status: TableStatus;
  capacity: number;
  location: string | null;
}

export interface OwnerBranchDetails {
  branch: OwnerBranch;
  currency_symbol: string;
  sales_30d: string;
  paid_orders_30d: number;
  open_shifts_count: number;
  open_tickets: number;
  unpaid_cod_total: string;
  low_stock_count: number;
  out_of_stock_count: number;
  inventory_enabled: boolean;
  has_custom_settings: boolean;
  staff: BranchDetailStaffRow[];
  tables: BranchDetailTableRow[];
  recent_orders: OwnerRecentOrder[];
}

export interface CurrencyRecord {
  id: number;
  name: string;
  code: string;
  symbol: string;
  exchange_rate: string;
  is_default: boolean;
  created_at: string;
}

export interface ActivityLogRecord {
  id: number;
  user_id: number;
  user_name: string;
  user_role: string;
  action: string;
  details: string | null;
  ip_address: string | null;
  created_at: string;
}

export interface BackupRecord {
  id: number;
  filename: string;
  size_bytes: number;
  checksum_sha256: string;
  created_by: number | null;
  created_by_name: string | null;
  created_at: string;
}

export interface BackupVerifyResult {
  id: number;
  filename: string;
  exists_on_disk: boolean;
  checksum_match: boolean;
  decrypt_ok: boolean;
  valid: boolean;
  message: string;
}

export interface RestoreBackupSummary {
  format: string;
  tables_restored: number;
  rows_restored: number;
  safety_backup_filename: string | null;
}

export interface ResetDatabaseSummary {
  safety_backup_filename: string;
  tables_cleared: number;
  seeded_sample_menu: boolean;
  main_branch_id: number;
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

interface TauriInternalsBridge {
  invoke?: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
}

interface DesktopApiResponsePayload {
  status: number;
  headers: Record<string, string>;
  body_base64: string;
}

let detectedLocalPort: number | null = null;
let ipcFallbackActive = false;

export function setDetectedLocalPort(port: number | null | undefined): void {
  if (typeof port === 'number' && Number.isFinite(port) && port > 0) {
    detectedLocalPort = port;
  }
}

export function getDetectedLocalPort(): number {
  return detectedLocalPort ?? 8080;
}

export function hasCustomApiBaseUrl(): boolean {
  if (typeof window === 'undefined') return false;
  return Boolean(window.localStorage.getItem(API_BASE_STORAGE_KEY)?.trim());
}

export function isIpcTransportActive(): boolean {
  return ipcFallbackActive;
}

function getTauriInvoke(): TauriInternalsBridge['invoke'] | null {
  if (!isTauriRuntime()) {
    return null;
  }
  const internals = (window as Window & { __TAURI_INTERNALS__?: TauriInternalsBridge })
    .__TAURI_INTERNALS__;
  return internals?.invoke ?? null;
}

export async function getDesktopDiagnostics(): Promise<DesktopDiagnosticsPayload | null> {
  const invoke = getTauriInvoke();
  if (!invoke) {
    return null;
  }
  try {
    const diag = await invoke<DesktopDiagnosticsPayload>('get_desktop_diagnostics');
    if (diag?.actual_port && diag.actual_port > 0) {
      setDetectedLocalPort(diag.actual_port);
    }
    return diag;
  } catch {
    return null;
  }
}

export function getApiBaseUrl(): string {
  const custom = window.localStorage.getItem(API_BASE_STORAGE_KEY)?.trim();
  if (custom) {
    return custom.replace(/\/+$/, '');
  }
  return isTauriRuntime() ? `http://127.0.0.1:${getDetectedLocalPort()}` : '';
}

function bytesToBase64(bytes: Uint8Array): string {
  if (bytes.length === 0) return '';
  let binary = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const chunk = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
}

function base64ToBytes(b64: string): Uint8Array {
  if (!b64) return new Uint8Array(0);
  const binary = atob(b64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

function serializeInitBodyToBase64(body: RequestInit['body']): string | undefined {
  if (body === undefined || body === null) {
    return undefined;
  }
  if (typeof body === 'string') {
    if (body.length === 0) return undefined;
    return bytesToBase64(new TextEncoder().encode(body));
  }
  if (body instanceof Uint8Array) {
    return bytesToBase64(body);
  }
  if (body instanceof ArrayBuffer) {
    return bytesToBase64(new Uint8Array(body));
  }
  return undefined;
}

function headersToRecord(headers: Headers): Record<string, string> {
  const record: Record<string, string> = {};
  headers.forEach((value, key) => {
    record[key] = value;
  });
  return record;
}

function canUseLocalIpcBridge(path: string): boolean {
  return (
    path.startsWith('/api/v1/') &&
    !hasCustomApiBaseUrl() &&
    Boolean(getTauriInvoke())
  );
}

async function invokeDesktopApi(
  method: string,
  path: string,
  headers: Headers,
  body?: RequestInit['body'],
): Promise<{ status: number; headers: Record<string, string>; bytes: Uint8Array }> {
  const invoke = getTauriInvoke();
  if (!invoke) {
    throw new ApiError(0, 'ipc_unavailable', 'Tauri IPC bridge unavailable');
  }
  const encodedBody = serializeInitBodyToBase64(body);
  const res = await invoke<DesktopApiResponsePayload>('desktop_api_request', {
    method,
    path,
    headers: headersToRecord(headers),
    body: encodedBody ?? null,
  });
  return {
    status: res.status,
    headers: res.headers ?? {},
    bytes: base64ToBytes(res.body_base64 ?? ''),
  };
}

function parseJsonErrorPayload(text: string, fallbackStatus: number): { code: string; message: string } {
  let code = 'http_error';
  let message = `HTTP ${fallbackStatus}`;
  try {
    const errBody = JSON.parse(text) as { error?: string; message?: string };
    if (errBody && typeof errBody === 'object') {
      if (errBody.error) code = errBody.error;
      if (errBody.message) message = errBody.message;
    }
  } catch {
    // keep fallback HTTP error
  }
  return { code, message };
}

export function setApiBaseUrl(url: string): void {
  ipcFallbackActive = false;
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

function shouldBypassWsRpc(path: string, body: BodyInit | null | undefined): boolean {
  if (
    path.startsWith('/api/v1/catalog/menu-import/analyze') ||
    path.startsWith('/api/v1/owner/ai-settings/test') ||
    path.startsWith('/api/v1/owner/updates/') ||
    path.startsWith('/api/v1/owner/backups') ||
    path.startsWith('/api/v1/printers/preview-layout')
  ) {
    return true;
  }
  if (typeof body === 'string' && body.length > 256_000) {
    return true;
  }
  return false;
}

async function apiFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const method = (init.method ?? 'GET').toUpperCase();
  const token = getStoredToken();
  const isBootstrapPublicPath =
    path === '/api/v1/health' ||
    path === '/api/v1/system/activation' ||
    path === '/api/v1/auth/login';
  const hasStringOrEmptyBody = init.body === undefined || typeof init.body === 'string';
  const bypassWsRpc = shouldBypassWsRpc(path, init.body);

  if (
    path.startsWith('/api/v1/') &&
    !isBootstrapPublicPath &&
    !ipcFallbackActive &&
    !bypassWsRpc &&
    hasStringOrEmptyBody &&
    appRealtime.isLive()
  ) {
    let parsedBody: unknown = undefined;
    if (typeof init.body === 'string' && init.body.trim().length > 0) {
      try {
        parsedBody = JSON.parse(init.body);
      } catch {
        parsedBody = init.body;
      }
    }

    const timeoutMs =
      path.includes('/owner/updates/') || path.includes('/owner/backups') ? 120_000 : 30_000;

    try {
      const res = await appRealtime.rpc<T>(method, path, parsedBody, timeoutMs);
      if (res.status >= 400) {
        let code = 'ws_rpc_error';
        let message = `HTTP ${res.status}`;
        const errBody = res.body as { error?: string; message?: string } | null;
        if (errBody && typeof errBody === 'object') {
          if (errBody.error) code = errBody.error;
          if (errBody.message) message = errBody.message;
        }
        throw new ApiError(res.status, code, message);
      }
      return res.body;
    } catch (err) {
      if (err instanceof ApiError) {
        throw err;
      }
      if (err instanceof WsTransportError) {
        if (err.stage !== 'not_open' && method !== 'GET') {
          const isEn =
            typeof document !== 'undefined' && document.documentElement.lang.startsWith('en');
          throw new ApiError(
            0,
            'ws_disconnected',
            isEn
              ? 'WebSocket disconnected while executing this action. Please check the log before retrying.'
              : 'انقطع اتصال WebSocket أثناء تنفيذ العملية، يرجى التحقق من السجل قبل إعادة المحاولة.',
          );
        }
        // Safe HTTP fallback for GETs or if WS closed cleanly before send
      } else {
        throw err;
      }
    }
  }

  const baseUrl = getApiBaseUrl();
  const headers = new Headers(init.headers);
  if (!headers.has('Content-Type') && init.body) {
    headers.set('Content-Type', 'application/json');
  }

  if (token && !headers.has('Authorization')) {
    headers.set('Authorization', `Bearer ${token}`);
  }

  const localIpcEligible = canUseLocalIpcBridge(path);

  const runViaIpc = async (): Promise<T> => {
    const ipcRes = await invokeDesktopApi(method, path, headers, init.body);
    ipcFallbackActive = true;
    const text = new TextDecoder().decode(ipcRes.bytes);
    if (ipcRes.status < 200 || ipcRes.status >= 300) {
      const { code, message } = parseJsonErrorPayload(text, ipcRes.status);
      throw new ApiError(ipcRes.status, code, message);
    }
    if (!text.trim()) {
      return undefined as T;
    }
    return JSON.parse(text) as T;
  };

  if (localIpcEligible && ipcFallbackActive) {
    return runViaIpc();
  }

  const targetUrl = `${baseUrl}${path}`;
  const isLocalTauriLoopback = isTauriRuntime() && !hasCustomApiBaseUrl();
  let response: Response | null = null;
  let fetchError: unknown = null;
  try {
    response = await fetch(targetUrl, {
      ...init,
      headers,
      credentials: isLocalTauriLoopback ? 'omit' : 'include',
    });
  } catch (err) {
    fetchError = err;
  }

  if (
    response &&
    isLocalTauriLoopback &&
    !response.headers.get('x-injezly-instance-id')
  ) {
    response = null;
    fetchError = new Error('Loopback response did not originate from Injezly Cafe server');
  }

  if (!response) {
    if (localIpcEligible) {
      try {
        return await runViaIpc();
      } catch (ipcErr) {
        if (ipcErr instanceof ApiError && ipcErr.status > 0) {
          throw ipcErr;
        }
      }
    }
    const detail = fetchError instanceof Error && fetchError.message ? fetchError.message : '';
    const displayTarget = baseUrl || window.location.origin;
    const suffix = detail ? ` — ${detail}` : '';
    const isEn = typeof document !== 'undefined' && document.documentElement.lang.startsWith('en');
    throw new ApiError(
      0,
      'network_error',
      isEn
        ? `Unable to reach local server (${displayTarget}${suffix})`
        : `تعذر الاتصال بخادم Rust المحلي (${displayTarget}${suffix})`,
    );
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

async function apiDownloadBlob(path: string, fallbackName: string): Promise<void> {
  const baseUrl = getApiBaseUrl();
  const headers = new Headers();
  const token = getStoredToken();
  if (token) {
    headers.set('Authorization', `Bearer ${token}`);
  }

  const localIpcEligible = canUseLocalIpcBridge(path);
  const isLocalTauriLoopback = isTauriRuntime() && !hasCustomApiBaseUrl();

  const triggerBlobDownload = (blob: Blob) => {
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = fallbackName;
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  if (localIpcEligible && ipcFallbackActive) {
    const ipcRes = await invokeDesktopApi('GET', path, headers);
    if (ipcRes.status < 200 || ipcRes.status >= 300) {
      throw new ApiError(ipcRes.status, 'download_error', `HTTP ${ipcRes.status}`);
    }
    const mime = ipcRes.headers['content-type'] || 'application/octet-stream';
    triggerBlobDownload(new Blob([ipcRes.bytes.slice().buffer], { type: mime }));
    return;
  }

  let response: Response | null = null;
  try {
    response = await fetch(`${baseUrl}${path}`, {
      headers,
      credentials: isLocalTauriLoopback ? 'omit' : 'include',
    });
  } catch {
    response = null;
  }

  if (
    response &&
    isLocalTauriLoopback &&
    !response.headers.get('x-injezly-instance-id')
  ) {
    response = null;
  }

  if (!response) {
    if (localIpcEligible) {
      try {
        const ipcRes = await invokeDesktopApi('GET', path, headers);
        ipcFallbackActive = true;
        if (ipcRes.status < 200 || ipcRes.status >= 300) {
          throw new ApiError(ipcRes.status, 'download_error', `HTTP ${ipcRes.status}`);
        }
        const mime = ipcRes.headers['content-type'] || 'application/octet-stream';
        triggerBlobDownload(new Blob([ipcRes.bytes.slice().buffer], { type: mime }));
        return;
      } catch (ipcErr) {
        if (ipcErr instanceof ApiError && ipcErr.status > 0) {
          throw ipcErr;
        }
      }
    }
    throw new ApiError(0, 'network_error', 'تعذر الاتصال بخادم Rust المحلي.');
  }

  if (!response.ok) {
    throw new ApiError(response.status, 'download_error', `HTTP ${response.status}`);
  }

  const blob = await response.blob();
  triggerBlobDownload(blob);
}

export const apiClient = {
  getHealth: () => apiFetch<HealthPayload>('/api/v1/health'),
  getActivationStatus: () => apiFetch<ActivationStatusPayload>('/api/v1/system/activation'),
  postActivate: (serialKey: string) =>
    apiFetch<ActivationStatusPayload>('/api/v1/system/activation', {
      method: 'POST',
      body: JSON.stringify({ serial_key: serialKey }),
    }),
  recheckSystemClock: (unlockCode?: string) =>
    apiFetch<ActivationStatusPayload>('/api/v1/system/clock/recheck', {
      method: 'POST',
      body: JSON.stringify({ unlock_code: unlockCode?.trim() || undefined }),
    }),
  getOwnerLicense: () => apiFetch<ActivationStatusPayload>('/api/v1/owner/license'),
  renewOwnerLicense: (serialKey: string) =>
    apiFetch<ActivationStatusPayload>('/api/v1/owner/license/renew', {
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
  getUserProfile: () => apiFetch<UserProfilePayload>('/api/v1/auth/profile'),
  updateUserProfile: (payload: { name: string; email: string; phone?: string }) =>
    apiFetch<UserProfilePayload>('/api/v1/auth/profile', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  changeUserPassword: (payload: { current_password: string; new_password: string }) =>
    apiFetch<{ success: boolean }>('/api/v1/auth/change-password', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getBranches: () => apiFetch<BranchesPayload>('/api/v1/branches'),
  getOwnerPing: () => apiFetch<OwnerPingPayload>('/api/v1/owner/ping'),
  getBranchScopeCheck: () => apiFetch<BranchScopePayload>('/api/v1/branch/scope-check'),
  getPosCatalog: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<PosCatalogPayload>(`/api/v1/pos/catalog${qs}`);
  },
  listPosOrders: (branchId?: number | null, status?: string, limit = 200) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    if (status) params.set('status', status);
    params.set('limit', String(limit));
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
    driver_name?: string;
    notes?: string;
    items: OrderItemRequest[];
  }) =>
    apiFetch<OrderDetail>('/api/v1/pos/orders', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getPosOrder: (orderId: number, branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}${qs}`);
  },
  editPosOrder: (
    orderId: number,
    payload: {
      branch_id?: number | null;
      table_id?: number | null;
      notes?: string;
      customer_name?: string;
      customer_phone?: string;
      customer_address?: string;
      driver_name?: string;
      items: OrderItemRequest[];
      manager_username?: string;
      manager_password?: string;
      approval_request_id?: number;
    },
  ) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/edit`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  addPosOrderItems: (
    orderId: number,
    payload: { branch_id?: number | null; items: OrderItemRequest[]; notes?: string },
  ) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/items`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  removePosOrderItem: (orderId: number, itemId: number, branchId?: number | null) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/items/${itemId}/remove`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  updatePosOrderItem: (
    orderId: number,
    itemId: number,
    payload: { branch_id?: number | null; quantity: number; notes?: string },
  ) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/items/${itemId}/update`, {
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
      amount_paid?: string | number | null;
      notes?: string;
      approval_request_id?: number;
    },
  ) =>
    apiFetch<InvoiceReceipt>(`/api/v1/pos/orders/${orderId}/pay`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  cancelPosOrder: (
    orderId: number,
    branchId?: number | null,
    reason?: string,
    managerAuth?: { manager_username?: string; manager_password?: string; approval_request_id?: number },
  ) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/cancel`, {
      method: 'POST',
      body: JSON.stringify({
        branch_id: branchId ?? null,
        reason,
        manager_username: managerAuth?.manager_username,
        manager_password: managerAuth?.manager_password,
        approval_request_id: managerAuth?.approval_request_id,
      }),
    }),
  restorePosOrder: (orderId: number, branchId?: number | null) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/restore`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  dispatchDeliveryOrder: (orderId: number, driverName?: string, branchId?: number | null) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/dispatch`, {
      method: 'POST',
      body: JSON.stringify({
        branch_id: branchId ?? null,
        driver_name: driverName ?? null,
      }),
    }),
  completePrepaidDeliveryOrder: (orderId: number, branchId?: number | null) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/complete-delivery`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  listDeliveryDrivers: (branchId?: number | null, includeInactive = false) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    if (includeInactive) params.set('include_inactive', 'true');
    const qs = params.toString() ? `?${params.toString()}` : '';
    return apiFetch<DeliveryDriverRecord[]>(`/api/v1/pos/drivers${qs}`);
  },
  createDeliveryDriver: (payload: {
    branch_id?: number | null;
    name: string;
    phone?: string;
  }) =>
    apiFetch<DeliveryDriverRecord>('/api/v1/pos/drivers', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateDeliveryDriver: (
    driverId: number,
    payload: {
      branch_id?: number | null;
      name: string;
      phone?: string;
      is_active?: boolean;
    },
  ) =>
    apiFetch<DeliveryDriverRecord>(`/api/v1/pos/drivers/${driverId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteDeliveryDriver: (driverId: number, branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<{ ok: boolean }>(`/api/v1/pos/drivers/${driverId}${qs}`, {
      method: 'DELETE',
    });
  },
  updateOrderDriver: (orderId: number, driverName: string, branchId?: number | null) =>
    apiFetch<OrderDetail>(`/api/v1/pos/orders/${orderId}/driver`, {
      method: 'POST',
      body: JSON.stringify({
        branch_id: branchId ?? null,
        driver_name: driverName.trim() || null,
      }),
    }),
  verifyManagerAuthorization: (payload: {
    branch_id?: number | null;
    username: string;
    password: string;
    action?: string;
  }) =>
    apiFetch<VerifyManagerResponse>('/api/v1/pos/verify-manager', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  searchDeliveryCustomers: (q: string, branchId?: number | null) => {
    const params = new URLSearchParams({ q });
    if (branchId) params.set('branch_id', String(branchId));
    return apiFetch<DeliveryCustomerSuggestion[]>(`/api/v1/pos/customers/search?${params.toString()}`);
  },
  directPosCheckout: (payload: {
    branch_id?: number | null;
    order_type: OrderType;
    table_id?: number | null;
    customer_name?: string;
    customer_phone?: string;
    customer_address?: string;
    driver_name?: string;
    payment_method: PaymentMethod;
    discount?: string;
    discount_reason?: string;
    amount_paid?: string | number | null;
    notes?: string;
    items: OrderItemRequest[];
    approval_request_id?: number;
  }) =>
    apiFetch<InvoiceReceipt>('/api/v1/pos/checkout', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  listPosInvoices: (branchId?: number | null, limit = 200) => {
    const params = new URLSearchParams({ limit: String(limit) });
    if (branchId) params.set('branch_id', String(branchId));
    return apiFetch<InvoiceSummary[]>(`/api/v1/pos/invoices?${params.toString()}`);
  },
  getPosInvoice: (invoiceId: number, branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<InvoiceReceipt>(`/api/v1/pos/invoices/${invoiceId}${qs}`);
  },
  cancelPosInvoice: (
    invoiceId: number,
    payload: {
      branch_id?: number | null;
      reason?: string;
      manager_username?: string;
      manager_password?: string;
      approval_request_id?: number;
    },
  ) =>
    apiFetch<InvoiceReceipt>(`/api/v1/pos/invoices/${invoiceId}/cancel`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getPosShiftSummary: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<ShiftSummary>(`/api/v1/pos/shift-summary${qs}`);
  },
  getActiveShift: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<ActiveShiftPayload>(`/api/v1/pos/shifts/active${qs}`);
  },
  openShift: (payload: {
    branch_id?: number | null;
    opening_cash?: string;
    opening_notes?: string;
  }) =>
    apiFetch<CashierShiftRecord>('/api/v1/pos/shifts/open', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  closeShift: (
    shiftId: number,
    payload: {
      branch_id?: number | null;
      closing_cash: string;
      closing_notes?: string;
    },
  ) =>
    apiFetch<ShiftFullReport>(`/api/v1/pos/shifts/${shiftId}/close`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  listShifts: (branchId?: number | null, limit = 40) => {
    const params = new URLSearchParams({ limit: String(limit) });
    if (branchId) params.set('branch_id', String(branchId));
    return apiFetch<CashierShiftRecord[]>(`/api/v1/pos/shifts?${params.toString()}`);
  },
  getShiftReport: (shiftId: number, branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<ShiftFullReport>(`/api/v1/pos/shifts/${shiftId}/report${qs}`);
  },
  getWorkflowSettings: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<WorkflowSettingsPayload>(`/api/v1/ops/workflow-settings${qs}`);
  },
  getKdsQueue: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<KdsTicket[]>(`/api/v1/kds/queue${qs}`);
  },
  getKdsRecent: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<KdsTicket[]>(`/api/v1/kds/recent${qs}`);
  },
  dismissBaristaTakeaway: (orderId: number, branchId?: number | null) =>
    apiFetch<OrderDetail>(`/api/v1/kds/takeaway/${orderId}/dismiss`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  bumpBaristaTakeawayByNumber: (dailyOrderNumber: number, branchId?: number | null) =>
    apiFetch<OrderDetail>('/api/v1/kds/takeaway/bump-by-number', {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null, daily_order_number: dailyOrderNumber }),
    }),
  undoBaristaTakeaway: (orderId: number, branchId?: number | null) =>
    apiFetch<OrderDetail>(`/api/v1/kds/takeaway/${orderId}/undo`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  transitionOrderStatus: (
    orderId: number,
    status: OrderStatus,
    branchId?: number | null,
    options?: string | { cashier_id?: number | null; release_table?: boolean; notes?: string },
  ) => {
    const opts = typeof options === 'string' ? { notes: options } : (options ?? {});
    return apiFetch<OrderDetail>(`/api/v1/orders/${orderId}/status`, {
      method: 'POST',
      body: JSON.stringify({
        branch_id: branchId ?? null,
        status,
        notes: opts.notes,
        cashier_id: opts.cashier_id ?? null,
        release_table: opts.release_table ?? false,
      }),
    });
  },
  updateOrderItemStatus: (
    orderId: number,
    itemId: number,
    status: 'pending' | 'preparing' | 'ready' | 'completed',
    branchId?: number | null,
  ) =>
    apiFetch<KdsTicket>(`/api/v1/orders/${orderId}/items/${itemId}/status`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null, status }),
    }),
  listBranchCashiers: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<BranchCashierSummary[]>(`/api/v1/floor/cashiers${qs}`);
  },
  getFloorTables: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<FloorTableSummary[]>(`/api/v1/floor/tables${qs}`);
  },
  updateTableStatus: (tableId: number, status: TableStatus, branchId?: number | null) =>
    apiFetch<PosTable>(`/api/v1/floor/tables/${tableId}/status`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null, status }),
    }),
  listReservations: (branchId?: number | null, activeOnly = false) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    if (activeOnly) params.set('active_only', 'true');
    const qs = params.toString() ? `?${params.toString()}` : '';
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
  createMergedReservation: (payload: {
    branch_id?: number | null;
    table_ids: number[];
    customer_name: string;
    customer_phone?: string;
    reservation_datetime: string;
    persons: number;
    notes?: string;
  }) =>
    apiFetch<TableReservation[]>('/api/v1/floor/reservations/merge', {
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
  getManagerCatalog: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<OwnerCatalog>(`/api/v1/manager/catalog${qs}`);
  },
  createManagerCategory: (payload: {
    branch_id?: number | null;
    name: string;
    name_ar?: string;
    name_en?: string;
    description?: string;
    availability: boolean;
    modifier_group_ids?: number[];
  }) =>
    apiFetch<OwnerCategory>('/api/v1/manager/categories', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateManagerCategory: (
    categoryId: number,
    payload: {
      branch_id?: number | null;
      name: string;
      name_ar?: string;
      name_en?: string;
      description?: string;
      availability: boolean;
      modifier_group_ids?: number[];
    },
  ) =>
    apiFetch<OwnerCategory>(`/api/v1/manager/categories/${categoryId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteManagerCategory: (categoryId: number, branchId?: number | null) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/manager/categories/${categoryId}/delete`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  createManagerProduct: (payload: {
    branch_id?: number | null;
    name: string;
    description?: string;
    category_id?: number | null;
    price: string | number;
    cost_price?: string | number | null;
    use_variants: boolean;
    availability: boolean;
    requires_barista?: boolean;
    stock_unit?: string;
    track_inventory?: boolean;
    sell_by_weight?: boolean;
    shared_product_stock?: boolean;
    modifier_group_ids?: number[];
    variants: Array<{
      id?: number | null;
      size: string;
      price: string | number;
      cost_price?: string | number | null;
      stock_deduction_qty?: string | number;
      stock_deduction_unit?: string;
      recipes?: VariantRecipeInput[];
    }>;
  }) =>
    apiFetch<OwnerProduct>('/api/v1/manager/products', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateManagerProduct: (
    productId: number,
    payload: {
      branch_id?: number | null;
      name: string;
      description?: string;
      category_id?: number | null;
      price: string | number;
      cost_price?: string | number | null;
      use_variants: boolean;
      availability: boolean;
      requires_barista?: boolean;
      stock_unit?: string;
      track_inventory?: boolean;
      sell_by_weight?: boolean;
      shared_product_stock?: boolean;
      modifier_group_ids?: number[];
      variants: Array<{
        id?: number | null;
        size: string;
        price: string | number;
        cost_price?: string | number | null;
        stock_deduction_qty?: string | number;
        stock_deduction_unit?: string;
        recipes?: VariantRecipeInput[];
      }>;
    },
  ) =>
    apiFetch<OwnerProduct>(`/api/v1/manager/products/${productId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteManagerProduct: (productId: number, branchId?: number | null) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/manager/products/${productId}/delete`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  getManagerModifiers: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<ModifierGroup[]>(`/api/v1/manager/modifiers${qs}`);
  },
  createManagerModifier: (payload: ModifierGroupUpsertPayload) =>
    apiFetch<ModifierGroup>('/api/v1/manager/modifiers', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateManagerModifier: (groupId: number, payload: ModifierGroupUpsertPayload) =>
    apiFetch<ModifierGroup>(`/api/v1/manager/modifiers/${groupId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteManagerModifier: (groupId: number, branchId?: number | null) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/manager/modifiers/${groupId}/delete`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  getBranchSettings: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<BranchSettingsPayload>(`/api/v1/manager/settings${qs}`);
  },
  updateBranchSettings: (payload: BranchSettingsPayload, branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<BranchSettingsPayload>(`/api/v1/manager/settings${qs}`, {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  },
  resetBranchSettings: (branchId?: number | null) =>
    apiFetch<BranchSettingsPayload>('/api/v1/manager/settings/reset', {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  createManagerTable: (payload: {
    branch_id?: number | null;
    number: number;
    capacity: number;
    location?: string;
    status?: TableStatus;
  }) =>
    apiFetch<PosTable>('/api/v1/manager/tables', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateManagerTable: (
    tableId: number,
    payload: {
      branch_id?: number | null;
      number: number;
      capacity: number;
      location?: string;
      status?: TableStatus;
    },
  ) =>
    apiFetch<PosTable>(`/api/v1/manager/tables/${tableId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteManagerTable: (tableId: number, branchId?: number | null) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/manager/tables/${tableId}/delete`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  getManagerFinancialReport: (params: {
    startDate: string;
    endDate: string;
    branchId?: number | null;
  }) => {
    const qs = new URLSearchParams({
      start_date: params.startDate,
      end_date: params.endDate,
    });
    if (params.branchId) qs.set('branch_id', String(params.branchId));
    return apiFetch<FinancialReport>(`/api/v1/manager/reports/financial?${qs.toString()}`);
  },
  downloadManagerReportCsv: (params: {
    startDate: string;
    endDate: string;
    branchId?: number | null;
  }) => {
    const qs = new URLSearchParams({
      start_date: params.startDate,
      end_date: params.endDate,
    });
    if (params.branchId) qs.set('branch_id', String(params.branchId));
    return apiDownloadBlob(
      `/api/v1/manager/reports/export.csv?${qs.toString()}`,
      `injezly-branch-report-${params.startDate}-${params.endDate}.csv`,
    );
  },
  downloadManagerReportExcel: (params: {
    startDate: string;
    endDate: string;
    branchId?: number | null;
  }) => {
    const qs = new URLSearchParams({
      start_date: params.startDate,
      end_date: params.endDate,
    });
    if (params.branchId) qs.set('branch_id', String(params.branchId));
    return apiDownloadBlob(
      `/api/v1/manager/reports/export.xlsx?${qs.toString()}`,
      `injezly-branch-report-${params.startDate}-${params.endDate}.xlsx`,
    );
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
    amount: string | number;
    unit_cost?: string | number | null;
    min_stock_level?: string | number | null;
    notes?: string;
  }) =>
    apiFetch<InventoryItem>('/api/v1/manager/inventory/adjust', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateManagerInventoryMeta: (payload: {
    branch_id?: number | null;
    variant_id: number;
    unit?: string;
    min_stock_level?: string | number | null;
    cost_per_unit?: string | number | null;
  }) =>
    apiFetch<InventoryItem>('/api/v1/manager/inventory/meta', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getManagerMaterials: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<MaterialStockItem[]>(`/api/v1/manager/materials${qs}`);
  },
  createManagerMaterial: (payload: {
    branch_id?: number | null;
    name: string;
    sku?: string;
    category?: string;
    unit: string;
    cost_per_unit?: string | number;
    min_stock_level?: string | number;
    initial_quantity?: string | number;
    is_active?: boolean;
  }) =>
    apiFetch<MaterialStockItem>('/api/v1/manager/materials', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateManagerMaterial: (
    materialId: number,
    payload: {
      branch_id?: number | null;
      name: string;
      sku?: string;
      category?: string;
      unit: string;
      cost_per_unit?: string | number;
      min_stock_level?: string | number;
      is_active?: boolean;
    },
  ) =>
    apiFetch<MaterialStockItem>(`/api/v1/manager/materials/${materialId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteManagerMaterial: (materialId: number, branchId?: number | null) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/manager/materials/${materialId}/delete`, {
      method: 'POST',
      body: JSON.stringify({ branch_id: branchId ?? null }),
    }),
  linkManagerMaterialVariants: (
    materialId: number,
    payload: {
      branch_id?: number | null;
      variant_ids: number[];
      quantity_required?: string;
      unit?: string;
      mode: 'link' | 'unlink';
    },
  ) =>
    apiFetch<MaterialLinkResult>(`/api/v1/manager/materials/${materialId}/link-variants`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  adjustManagerMaterial: (payload: {
    branch_id?: number | null;
    material_id: number;
    mode: InventoryAdjustMode;
    amount: string | number;
    unit_cost?: string | number | null;
    notes?: string;
  }) =>
    apiFetch<MaterialStockItem>('/api/v1/manager/materials/adjust', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getManagerMaterialHistory: (branchId?: number | null, limit = 50) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    params.set('limit', String(limit));
    return apiFetch<MaterialHistoryEntry[]>(`/api/v1/manager/materials/history?${params.toString()}`);
  },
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
  getOwnerOverview: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<OwnerOverview>(`/api/v1/owner/overview${qs}`);
  },
  getOwnerBranches: () => apiFetch<OwnerBranch[]>('/api/v1/owner/branches'),
  createOwnerBranch: (payload: {
    name: string;
    address: string;
    phone?: string;
    manager_id?: number | null;
  }) =>
    apiFetch<OwnerBranch>('/api/v1/owner/branches', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateOwnerBranch: (
    branchId: number,
    payload: { name: string; address: string; phone?: string; manager_id?: number | null },
  ) =>
    apiFetch<OwnerBranch>(`/api/v1/owner/branches/${branchId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteOwnerBranch: (branchId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/branches/${branchId}/delete`, {
      method: 'POST',
    }),
  getOwnerCatalog: () => apiFetch<OwnerCatalog>('/api/v1/owner/catalog'),
  createOwnerCategory: (payload: {
    name: string;
    name_ar?: string;
    name_en?: string;
    description?: string;
    availability: boolean;
    branch_ids: number[];
    modifier_group_ids?: number[];
  }) =>
    apiFetch<OwnerCategory>('/api/v1/owner/categories', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateOwnerCategory: (
    categoryId: number,
    payload: {
      name: string;
      name_ar?: string;
      name_en?: string;
      description?: string;
      availability: boolean;
      branch_ids: number[];
      modifier_group_ids?: number[];
    },
  ) =>
    apiFetch<OwnerCategory>(`/api/v1/owner/categories/${categoryId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteOwnerCategory: (categoryId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/categories/${categoryId}/delete`, {
      method: 'POST',
    }),
  createOwnerProduct: (payload: {
    name: string;
    description?: string;
    category_id?: number | null;
    price: string;
    cost_price?: string | null;
    use_variants: boolean;
    availability: boolean;
    requires_barista?: boolean;
    stock_unit?: string;
    track_inventory?: boolean;
    sell_by_weight?: boolean;
    shared_product_stock?: boolean;
    branch_ids: number[];
    modifier_group_ids?: number[];
    variants: Array<{
      id?: number | null;
      size: string;
      price: string;
      cost_price?: string | null;
      stock_deduction_qty?: string | number;
      stock_deduction_unit?: string;
      recipes?: VariantRecipeInput[];
    }>;
  }) =>
    apiFetch<OwnerProduct>('/api/v1/owner/products', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateOwnerProduct: (
    productId: number,
    payload: {
      name: string;
      description?: string;
      category_id?: number | null;
      price: string;
      cost_price?: string | null;
      use_variants: boolean;
      availability: boolean;
      requires_barista?: boolean;
      stock_unit?: string;
      track_inventory?: boolean;
      sell_by_weight?: boolean;
      shared_product_stock?: boolean;
      branch_ids: number[];
      modifier_group_ids?: number[];
      variants: Array<{
        id?: number | null;
        size: string;
        price: string;
        cost_price?: string | null;
        stock_deduction_qty?: string | number;
        stock_deduction_unit?: string;
        recipes?: VariantRecipeInput[];
      }>;
    },
  ) =>
    apiFetch<OwnerProduct>(`/api/v1/owner/products/${productId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getOwnerModifiers: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<ModifierGroup[]>(`/api/v1/owner/modifiers${qs}`);
  },
  createOwnerModifier: (payload: ModifierGroupUpsertPayload) =>
    apiFetch<ModifierGroup>('/api/v1/owner/modifiers', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateOwnerModifier: (groupId: number, payload: ModifierGroupUpsertPayload) =>
    apiFetch<ModifierGroup>(`/api/v1/owner/modifiers/${groupId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteOwnerModifier: (groupId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/modifiers/${groupId}/delete`, {
      method: 'POST',
    }),
  getOwnerInventory: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<InventoryItem[]>(`/api/v1/owner/inventory${qs}`);
  },
  getOwnerInventoryHistory: (branchId?: number | null, limit = 60) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    params.set('limit', String(limit));
    return apiFetch<InventoryHistoryEntry[]>(`/api/v1/owner/inventory/history?${params.toString()}`);
  },
  adjustOwnerInventory: (payload: {
    branch_id: number;
    variant_id: number;
    mode: InventoryAdjustMode;
    amount: string | number;
    unit_cost?: string | number | null;
    min_stock_level?: string | number | null;
    notes?: string;
  }) =>
    apiFetch<InventoryItem>('/api/v1/owner/inventory/adjust', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateOwnerInventoryMeta: (payload: {
    branch_id: number;
    variant_id: number;
    unit?: string;
    min_stock_level?: string | number | null;
    cost_per_unit?: string | number | null;
  }) =>
    apiFetch<InventoryItem>('/api/v1/owner/inventory/meta', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  transferOwnerInventory: (payload: {
    from_branch_id: number;
    to_branch_id: number;
    variant_id: number;
    amount: string | number;
    notes?: string;
  }) =>
    apiFetch<{ from: InventoryItem; to: InventoryItem }>('/api/v1/owner/inventory/transfer', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getOwnerMaterials: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<MaterialStockItem[]>(`/api/v1/owner/materials${qs}`);
  },
  createOwnerMaterial: (payload: {
    branch_id?: number | null;
    name: string;
    sku?: string;
    category?: string;
    unit: string;
    cost_per_unit?: string | number;
    min_stock_level?: string | number;
    initial_quantity?: string | number;
    is_active?: boolean;
  }) =>
    apiFetch<MaterialStockItem>('/api/v1/owner/materials', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateOwnerMaterial: (
    materialId: number,
    payload: {
      branch_id?: number | null;
      name: string;
      sku?: string;
      category?: string;
      unit: string;
      cost_per_unit?: string | number;
      min_stock_level?: string | number;
      is_active?: boolean;
    },
  ) =>
    apiFetch<MaterialStockItem>(`/api/v1/owner/materials/${materialId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteOwnerMaterial: (materialId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/materials/${materialId}/delete`, {
      method: 'POST',
    }),
  linkOwnerMaterialVariants: (
    materialId: number,
    payload: {
      variant_ids: number[];
      quantity_required?: string;
      unit?: string;
      mode: 'link' | 'unlink';
    },
  ) =>
    apiFetch<MaterialLinkResult>(`/api/v1/owner/materials/${materialId}/link-variants`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  adjustOwnerMaterial: (payload: {
    branch_id: number;
    material_id: number;
    mode: InventoryAdjustMode;
    amount: string | number;
    unit_cost?: string | number | null;
    notes?: string;
  }) =>
    apiFetch<MaterialStockItem>('/api/v1/owner/materials/adjust', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getOwnerMaterialHistory: (branchId?: number | null, limit = 60) => {
    const params = new URLSearchParams();
    if (branchId) params.set('branch_id', String(branchId));
    params.set('limit', String(limit));
    return apiFetch<MaterialHistoryEntry[]>(`/api/v1/owner/materials/history?${params.toString()}`);
  },
  transferOwnerMaterial: (payload: {
    from_branch_id: number;
    to_branch_id: number;
    material_id: number;
    amount: string | number;
    notes?: string;
  }) =>
    apiFetch<{ from: MaterialStockItem; to: MaterialStockItem }>('/api/v1/owner/materials/transfer', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteOwnerProduct: (productId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/products/${productId}/delete`, {
      method: 'POST',
    }),
  getOwnerUsers: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<OwnerUser[]>(`/api/v1/owner/users${qs}`);
  },
  createOwnerUser: (payload: {
    username: string;
    password: string;
    name: string;
    email?: string;
    phone?: string;
    role: UserRole;
    branch_id?: number | null;
  }) =>
    apiFetch<OwnerUser>('/api/v1/owner/users', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updateOwnerUser: (
    userId: number,
    payload: {
      name: string;
      email?: string;
      phone?: string;
      role: UserRole;
      branch_id?: number | null;
    },
  ) =>
    apiFetch<OwnerUser>(`/api/v1/owner/users/${userId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  resetOwnerUserPassword: (userId: number, newPassword: string) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/users/${userId}/reset-password`, {
      method: 'POST',
      body: JSON.stringify({ new_password: newPassword }),
    }),
  deleteOwnerUser: (userId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/users/${userId}/delete`, {
      method: 'POST',
    }),
  getOwnerFinancialReport: (params: {
    startDate: string;
    endDate: string;
    branchId?: number | null;
  }) => {
    const qs = new URLSearchParams({
      start_date: params.startDate,
      end_date: params.endDate,
    });
    if (params.branchId) qs.set('branch_id', String(params.branchId));
    return apiFetch<FinancialReport>(`/api/v1/owner/reports/financial?${qs.toString()}`);
  },
  getOwnerBranchDetails: (branchId: number) =>
    apiFetch<OwnerBranchDetails>(`/api/v1/owner/branches/${branchId}/details`),
  downloadOwnerReportCsv: (params: {
    startDate: string;
    endDate: string;
    branchId?: number | null;
  }) => {
    const qs = new URLSearchParams({
      start_date: params.startDate,
      end_date: params.endDate,
    });
    if (params.branchId) qs.set('branch_id', String(params.branchId));
    return apiDownloadBlob(
      `/api/v1/owner/reports/export.csv?${qs.toString()}`,
      `injezly-report-${params.startDate}-${params.endDate}.csv`,
    );
  },
  downloadOwnerReportExcel: (params: {
    startDate: string;
    endDate: string;
    branchId?: number | null;
  }) => {
    const qs = new URLSearchParams({
      start_date: params.startDate,
      end_date: params.endDate,
    });
    if (params.branchId) qs.set('branch_id', String(params.branchId));
    return apiDownloadBlob(
      `/api/v1/owner/reports/export.xlsx?${qs.toString()}`,
      `injezly-report-${params.startDate}-${params.endDate}.xlsx`,
    );
  },
  getDisplayPreferences: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<{ numeral_system: 'western' | 'arabic_indic' }>(
      `/api/v1/system/display-preferences${qs}`,
    );
  },
  getBackupSchedule: () => apiFetch<AutoBackupSchedulePayload>('/api/v1/backups/schedule'),
  updateBackupSchedule: (payload: AutoBackupSchedulePayload) =>
    apiFetch<AutoBackupSchedulePayload>('/api/v1/backups/schedule', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  listBackupsShared: () => apiFetch<BackupRecord[]>('/api/v1/backups/list'),
  runBackupNowShared: () =>
    apiFetch<BackupRecord>('/api/v1/backups/run-now', { method: 'POST' }),
  getOwnerSettings: () => apiFetch<SystemSettingsPayload>('/api/v1/owner/settings'),
  updateOwnerSettings: (payload: SystemSettingsPayload) =>
    apiFetch<SystemSettingsPayload>('/api/v1/owner/settings', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getOwnerRemoteAccess: () =>
    apiFetch<RemoteAccessOverviewPayload>('/api/v1/owner/remote-access'),
  updateOwnerRemoteAccess: (payload: RemoteAccessPolicy) =>
    apiFetch<RemoteAccessOverviewPayload>('/api/v1/owner/remote-access', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  revokeOwnerSession: (sessionId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/sessions/${sessionId}/revoke`, {
      method: 'POST',
    }),
  revokeAllRemoteSessions: () =>
    apiFetch<{ success: boolean; revoked_count: number }>(
      '/api/v1/owner/sessions/revoke-remote',
      { method: 'POST' },
    ),
  getOwnerCurrencies: () => apiFetch<CurrencyRecord[]>('/api/v1/owner/currencies'),
  upsertOwnerCurrency: (payload: {
    id?: number | null;
    name: string;
    code: string;
    symbol: string;
    exchange_rate: string;
  }) =>
    apiFetch<CurrencyRecord>('/api/v1/owner/currencies', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  setDefaultOwnerCurrency: (currencyId: number) =>
    apiFetch<CurrencyRecord>(`/api/v1/owner/currencies/${currencyId}/default`, {
      method: 'POST',
    }),
  deleteOwnerCurrency: (currencyId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/currencies/${currencyId}/delete`, {
      method: 'POST',
    }),
  getOwnerActivityLog: (limit = 50) =>
    apiFetch<ActivityLogRecord[]>(`/api/v1/owner/activity-log?limit=${limit}`),
  getOwnerBackups: () => apiFetch<BackupRecord[]>('/api/v1/owner/backups'),
  createOwnerBackup: () =>
    apiFetch<BackupRecord>('/api/v1/owner/backups', { method: 'POST' }),
  verifyOwnerBackup: (backupId: number) =>
    apiFetch<BackupVerifyResult>(`/api/v1/owner/backups/${backupId}/verify`, { method: 'POST' }),
  downloadOwnerBackup: (backupId: number, filename: string) =>
    apiDownloadBlob(`/api/v1/owner/backups/${backupId}/download`, filename),
  restoreOwnerBackup: (backupId: number) =>
    apiFetch<RestoreBackupSummary>(`/api/v1/owner/backups/${backupId}/restore`, {
      method: 'POST',
    }),
  restoreOwnerBackupUpload: (file: File) =>
    apiFetch<RestoreBackupSummary>('/api/v1/owner/backups/restore-upload', {
      method: 'POST',
      headers: { 'Content-Type': 'application/octet-stream' },
      body: file,
    }),
  resetOwnerDatabase: (payload: {
    password: string;
    confirmation_text: string;
    seed_sample_menu: boolean;
  }) =>
    apiFetch<ResetDatabaseSummary>('/api/v1/owner/database/reset', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deleteOwnerBackup: (backupId: number) =>
    apiFetch<{ success: boolean; id: number }>(`/api/v1/owner/backups/${backupId}/delete`, {
      method: 'POST',
    }),
  reportSystemError: (payload: CreateErrorReportPayload) =>
    apiFetch<SystemErrorReport>('/api/v1/diagnostics/reports', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  listErrorReports: (params?: {
    branch_id?: number | null;
    only_unresolved?: boolean;
    source?: string;
    limit?: number;
  }) => {
    const sp = new URLSearchParams();
    if (params?.branch_id) sp.set('branch_id', String(params.branch_id));
    if (params?.only_unresolved) sp.set('only_unresolved', 'true');
    if (params?.source && params.source !== 'all') sp.set('source', params.source);
    if (params?.limit) sp.set('limit', String(params.limit));
    const qs = sp.toString() ? `?${sp.toString()}` : '';
    return apiFetch<SystemErrorReport[]>(`/api/v1/diagnostics/reports${qs}`);
  },
  setErrorReportResolved: (id: number, is_resolved: boolean, branch_id?: number | null) =>
    apiFetch<SystemErrorReport>(`/api/v1/diagnostics/reports/${id}/resolve`, {
      method: 'POST',
      body: JSON.stringify({ is_resolved, branch_id: branch_id ?? null }),
    }),
  clearResolvedErrorReports: (branch_id?: number | null) =>
    apiFetch<{ deleted: number }>('/api/v1/diagnostics/reports/clear-resolved', {
      method: 'POST',
      body: JSON.stringify({ branch_id: branch_id ?? null }),
    }),
  downloadDiagnosticsBundle: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiDownloadBlob(
      `/api/v1/diagnostics/bundle${qs}`,
      `injezly-diagnostics-${new Date().toISOString().slice(0, 10)}.json`,
    );
  },
  getNodeInfo: () => apiFetch<NodeInfoPayload>('/api/v1/system/node-info'),
  getPrinters: (branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<PrinterRecord[]>(`/api/v1/printers${qs}`);
  },
  discoverSystemPrinters: () => apiFetch<SystemPrintersPayload>('/api/v1/printers/system'),
  getPrinterSettings: () => apiFetch<CashierPrintSettingsPayload>('/api/v1/printers/settings'),
  updatePrinterSettings: (payload: CashierPrintSettingsPayload) =>
    apiFetch<CashierPrintSettingsPayload>('/api/v1/printers/settings', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  previewPrinterLayout: (payload: {
    branch_id?: number | null;
    sample_type: 'receipt' | 'kitchen';
    printer_name?: string;
    auto_layout?: boolean;
    printer_kind?: PrinterKind;
    layout: PrinterLayoutSettings;
    template?: PrintTemplateSettings;
    qr_code_url?: string;
    logo_size?: string;
    cafe_logo?: string;
    receipt_footer?: string;
    lang?: 'ar' | 'en';
  }) =>
    apiFetch<PrintHtmlPreviewPayload>('/api/v1/printers/preview-layout', {
      method: 'POST',
      body: JSON.stringify({ ...payload, lang: payload.lang ?? getCurrentPrintLang() }),
    }),
  createPrinter: (payload: PrinterUpsertPayload) =>
    apiFetch<PrinterRecord>('/api/v1/printers', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updatePrinter: (printerId: number, payload: PrinterUpsertPayload) =>
    apiFetch<PrinterRecord>(`/api/v1/printers/${printerId}/update`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deletePrinter: (printerId: number, branchId?: number | null) => {
    const qs = branchId ? `?branch_id=${branchId}` : '';
    return apiFetch<{ ok: boolean; deleted: string }>(`/api/v1/printers/${printerId}/delete${qs}`, {
      method: 'POST',
    });
  },
  getPrintJobs: (branchId?: number | null, limit = 50) => {
    const qs = new URLSearchParams({ limit: String(limit) });
    if (branchId) qs.set('branch_id', String(branchId));
    return apiFetch<PrintJobRecord[]>(`/api/v1/printers/jobs?${qs.toString()}`);
  },
  testPrinter: (printerId: number, payload: PrintActionPayload = {}) =>
    apiFetch<PrintDispatchPayload>(`/api/v1/printers/${printerId}/test`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  printInvoiceReceipt: (invoiceId: number, payload: PrintActionPayload = {}) =>
    apiFetch<PrintDispatchPayload>(`/api/v1/print/receipt/${invoiceId}`, {
      method: 'POST',
      body: JSON.stringify({ ...payload, lang: payload.lang ?? getCurrentPrintLang() }),
    }),
  getReceiptPrintHtml: (invoiceId: number, branchId?: number | null, paperWidthMm?: number) => {
    const qs = new URLSearchParams();
    if (branchId) qs.set('branch_id', String(branchId));
    if (paperWidthMm) qs.set('paper_width_mm', String(paperWidthMm));
    qs.set('lang', getCurrentPrintLang());
    const q = qs.toString();
    return apiFetch<PrintHtmlPreviewPayload>(
      `/api/v1/print/receipt/${invoiceId}/html${q ? `?${q}` : ''}`,
    );
  },
  printKitchenTicket: (orderId: number, payload: PrintActionPayload = {}) =>
    apiFetch<PrintDispatchPayload>(`/api/v1/print/kitchen/${orderId}`, {
      method: 'POST',
      body: JSON.stringify({ ...payload, lang: payload.lang ?? getCurrentPrintLang() }),
    }),
  getKitchenPrintHtml: (orderId: number, branchId?: number | null, paperWidthMm?: number) => {
    const qs = new URLSearchParams();
    if (branchId) qs.set('branch_id', String(branchId));
    if (paperWidthMm) qs.set('paper_width_mm', String(paperWidthMm));
    qs.set('lang', getCurrentPrintLang());
    const q = qs.toString();
    return apiFetch<PrintHtmlPreviewPayload>(
      `/api/v1/print/kitchen/${orderId}/html${q ? `?${q}` : ''}`,
    );
  },
  printShiftReport: (
    shiftId: number,
    payload: {
      branch_id?: number | null;
      printer_id?: number | null;
      format?: 'thermal' | 'a4';
      lang?: 'ar' | 'en';
    } = {},
  ) =>
    apiFetch<PrintDispatchPayload>(`/api/v1/print/shift-report/${shiftId}`, {
      method: 'POST',
      body: JSON.stringify({ ...payload, lang: payload.lang ?? getCurrentPrintLang() }),
    }),
  getShiftReportPrintHtml: (
    shiftId: number,
    options: { branchId?: number | null; printerId?: number | null; format?: 'thermal' | 'a4' } = {},
  ) => {
    const qs = new URLSearchParams();
    if (options.branchId) qs.set('branch_id', String(options.branchId));
    if (options.printerId) qs.set('printer_id', String(options.printerId));
    if (options.format) qs.set('format', options.format);
    qs.set('lang', getCurrentPrintLang());
    const q = qs.toString();
    return apiFetch<PrintHtmlPreviewPayload>(
      `/api/v1/print/shift-report/${shiftId}/html${q ? `?${q}` : ''}`,
    );
  },
  createApprovalRequest: (payload: {
    branch_id?: number | null;
    action_type: ApprovalActionType;
    target_order_id?: number | null;
    target_invoice_id?: number | null;
    summary: string;
    reason?: string;
    payload?: Record<string, unknown>;
  }) =>
    apiFetch<ApprovalRequestRecord>('/api/v1/approvals', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  listApprovalRequests: (params: {
    branchId?: number | null;
    status?: 'pending' | 'history' | 'all';
    limit?: number;
  } = {}) => {
    const qs = new URLSearchParams();
    if (params.branchId) qs.set('branch_id', String(params.branchId));
    if (params.status) qs.set('status', params.status);
    if (params.limit) qs.set('limit', String(params.limit));
    const q = qs.toString();
    return apiFetch<ListApprovalsResponse>(`/api/v1/approvals${q ? `?${q}` : ''}`);
  },
  getApprovalRequest: (id: number) => apiFetch<ApprovalRequestRecord>(`/api/v1/approvals/${id}`),
  approveApprovalRequest: (id: number, note?: string) =>
    apiFetch<ApprovalRequestRecord>(`/api/v1/approvals/${id}/approve`, {
      method: 'POST',
      body: JSON.stringify(note ? { note } : {}),
    }),
  rejectApprovalRequest: (id: number, note?: string) =>
    apiFetch<ApprovalRequestRecord>(`/api/v1/approvals/${id}/reject`, {
      method: 'POST',
      body: JSON.stringify(note ? { note } : {}),
    }),
  cancelApprovalRequest: (id: number) =>
    apiFetch<ApprovalRequestRecord>(`/api/v1/approvals/${id}/cancel`, {
      method: 'POST',
    }),
  getOwnerAiSettings: () => apiFetch<OwnerAiSettings>('/api/v1/owner/ai-settings'),
  saveOwnerAiSettings: (payload: UpdateOwnerAiSettingsInput) =>
    apiFetch<OwnerAiSettings>('/api/v1/owner/ai-settings', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  testOwnerAiSettings: (payload?: UpdateOwnerAiSettingsInput) =>
    apiFetch<AiConnectionTestResult>('/api/v1/owner/ai-settings/test', {
      method: 'POST',
      body: payload ? JSON.stringify(payload) : undefined,
    }),
  getMenuImportStatus: () => apiFetch<MenuImportStatus>('/api/v1/catalog/menu-import/status'),
  analyzeMenuImport: (payload: AnalyzeMenuRequestPayload) =>
    apiFetch<MenuImportDraft>('/api/v1/catalog/menu-import/analyze', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  commitMenuImport: (payload: MenuImportCommitPayload) =>
    apiFetch<MenuImportCommitResult>('/api/v1/catalog/menu-import/commit', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  openCashDrawer: (payload: PrintActionPayload = {}) =>
    apiFetch<PrintDispatchPayload>('/api/v1/print/cash-drawer', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  getUpdateConfig: () => apiFetch<UpdateConfigPayload>('/api/v1/owner/updates/config'),
  saveUpdateConfig: (payload: UpdateConfigSavePayload) =>
    apiFetch<UpdateConfigPayload>('/api/v1/owner/updates/config', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  checkUpdates: (channel?: UpdateChannel) =>
    apiFetch<UpdateCheckPayload>('/api/v1/owner/updates/check', {
      method: 'POST',
      body: JSON.stringify(channel ? { channel } : {}),
    }),
  downloadUpdate: (channel?: UpdateChannel) =>
    apiFetch<StagedUpdatePayload>('/api/v1/owner/updates/download', {
      method: 'POST',
      body: JSON.stringify(channel ? { channel } : {}),
    }),
  stageLocalUpdate: (file: File, targetVersion?: string) => {
    const qs = new URLSearchParams({ filename: file.name });
    if (targetVersion && targetVersion.trim()) {
      qs.set('target_version', targetVersion.trim());
    }
    return apiFetch<StagedUpdatePayload>(`/api/v1/owner/updates/stage-local?${qs.toString()}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/octet-stream' },
      body: file,
    });
  },
  applyUpdate: () =>
    apiFetch<UpdateApplyPayload>('/api/v1/owner/updates/apply', {
      method: 'POST',
    }),
};

export type PrinterRole = 'receipt' | 'kitchen' | 'bar' | 'both';
export type PrinterConnectionType =
  | 'network_tcp'
  | 'windows_spooler'
  | 'raw_device'
  | 'preview_only';
export type PrinterPrintMode = 'html_silent' | 'escpos_raw';
export type PrinterKind = 'thermal_80' | 'thermal_58' | 'a4_office' | 'pdf_virtual';

export interface PrinterLayoutSettings {
  paper_width_mm: number;
  printable_width_mm: number;
  font_size_px: number;
  font_weight: number;
  border_width_pt: number;
  margin_mm: number;
  print_scale: number;
  line_height_pct: number;
}

export interface DriverPaperMetrics {
  physical_width_mm: number;
  physical_height_mm: number;
  printable_width_mm: number;
  printable_height_mm: number;
  offset_x_mm: number;
  offset_y_mm: number;
  right_offset_mm: number;
  dpi_x: number;
  dpi_y: number;
  is_roll_paper: boolean;
}

export interface DetectedSystemPrinter {
  name: string;
  driver_name: string;
  port_name: string;
  status: string;
  driver_paper_size: string;
  horizontal_dpi: number | null;
  vertical_dpi: number | null;
  is_os_default: boolean;
  printer_kind: PrinterKind;
  detected_label_ar: string;
  detected_label_en: string;
  detection_reason_ar: string;
  detection_reason_en: string;
  recommended_layout: PrinterLayoutSettings;
  recommended_auto_cut: boolean;
  recommended_open_drawer: boolean;
  driver_metrics?: DriverPaperMetrics | null;
  driver_warning_ar?: string | null;
  driver_warning_en?: string | null;
}

export interface NodeInfoPayload {
  version: string;
  node_mode: string;
  platform: string;
  bind_host: string;
  bind_port: number;
  preferred_port?: number;
  lan_urls: string[];
  backup_dir: string;
  uptime_seconds: number;
  html_print_engine: string;
  html_print_available: boolean;
}

export interface SystemPrintersPayload {
  platform: string;
  printers: string[];
  detailed: DetectedSystemPrinter[];
}

export interface PrinterRecord {
  id: number;
  branch_id: number;
  name: string;
  role: PrinterRole;
  connection_type: PrinterConnectionType;
  print_mode: PrinterPrintMode;
  target: string;
  paper_width_mm: number;
  copies: number;
  auto_cut: boolean;
  open_cash_drawer: boolean;
  auto_print: boolean;
  is_default: boolean;
  is_active: boolean;
  codepage: number;
  driver_name: string;
  printer_kind: PrinterKind;
  auto_layout: boolean;
  printable_width_mm: number;
  font_size_px: number;
  font_weight: number;
  border_width_pt: number;
  margin_mm: number;
  print_scale: number;
  line_height_pct: number;
  created_at: string;
  updated_at: string;
}

export interface PrinterUpsertPayload {
  branch_id?: number | null;
  name: string;
  role: PrinterRole;
  connection_type: PrinterConnectionType;
  print_mode?: PrinterPrintMode;
  target: string;
  paper_width_mm: number;
  copies: number;
  auto_cut: boolean;
  open_cash_drawer: boolean;
  auto_print: boolean;
  is_default: boolean;
  is_active: boolean;
  codepage: number;
  driver_name?: string;
  printer_kind?: PrinterKind;
  auto_layout?: boolean;
  printable_width_mm?: number;
  font_size_px?: number;
  font_weight?: number;
  border_width_pt?: number;
  margin_mm?: number;
  print_scale?: number;
  line_height_pct?: number;
}

export interface PrintJobRecord {
  id: number;
  branch_id: number;
  printer_id: number | null;
  printer_name: string;
  job_type: 'receipt' | 'kitchen_ticket' | 'test_slip' | 'drawer_kick';
  reference_id: number | null;
  status: 'sent' | 'previewed' | 'failed';
  bytes_count: number;
  error_message: string | null;
  created_by: number | null;
  created_at: string;
}

export interface PrintDispatchPayload {
  job: PrintJobRecord;
  printer_name: string;
  connection_type: string;
  print_mode?: string;
  dispatched_hardware: boolean;
  bytes_count: number;
  escpos_hex_prefix: string;
  preview_text: string;
  preview_html?: string | null;
}

export interface PrintHtmlPreviewPayload {
  html: string;
  paper_width_mm: number;
  title: string;
  pdf_base64?: string | null;
  preview_engine?: string;
  driver_metrics?: DriverPaperMetrics | null;
  applied_layout?: PrinterLayoutSettings | null;
}

function getCurrentPrintLang(): 'ar' | 'en' {
  try {
    return window.localStorage.getItem('injezly_lang') === 'en' ? 'en' : 'ar';
  } catch {
    return 'ar';
  }
}

export type ApprovalActionType =
  | 'discount'
  | 'cancel_order'
  | 'cancel_invoice'
  | 'edit_completed_order'
  | 'waiter_remove_item'
  | 'waiter_cancel_order';

export interface ApprovalRequestRecord {
  id: number;
  branch_id: number;
  branch_name: string;
  requester_id: number;
  requester_name: string;
  requester_role: UserRole;
  action_type: ApprovalActionType;
  target_order_id: number | null;
  target_invoice_id: number | null;
  summary: string;
  reason: string | null;
  payload_json: string;
  status: 'pending' | 'approved' | 'rejected' | 'cancelled' | 'consumed';
  reviewer_id: number | null;
  reviewer_name: string | null;
  reviewer_note: string | null;
  created_at: string;
  decided_at: string | null;
  consumed_at: string | null;
}

export interface ListApprovalsResponse {
  pending_count: number;
  items: ApprovalRequestRecord[];
}

export interface PrintActionPayload {
  branch_id?: number | null;
  printer_id?: number | null;
  open_drawer?: boolean;
  lang?: 'ar' | 'en';
}

export type UpdateChannel = 'stable' | 'beta';
export type TransferMode = 'binary_delta' | 'app_file_diff' | 'full_setup' | 'none';

export interface StagedUpdatePayload {
  target_version: string;
  from_version: string;
  channel: UpdateChannel;
  transfer_mode: TransferMode;
  staged_dir: string;
  reconstructed_files: number;
  deleted_files: number;
  staged_at: string;
}

export interface UpdateConfigPayload {
  current_version: string;
  channel: UpdateChannel;
  github_repo: string;
  custom_feed_url: string;
  has_github_token: boolean;
  auto_check: boolean;
  last_checked_at: string | null;
  staged: StagedUpdatePayload | null;
  install_dir: string;
  updates_dir: string;
}

export interface UpdateConfigSavePayload {
  channel?: UpdateChannel;
  github_repo?: string;
  custom_feed_url?: string;
  github_token?: string;
  auto_check?: boolean;
}

export interface UpdateCheckPayload {
  current_version: string;
  active_channel: UpdateChannel;
  update_available: boolean;
  latest_version: string | null;
  latest_channel: UpdateChannel | null;
  transfer_mode: TransferMode;
  download_filename: string | null;
  download_url: string | null;
  download_size: number;
  download_sha256: string | null;
  app_bundle_filename?: string | null;
  app_bundle_url?: string | null;
  app_bundle_size?: number;
  app_bundle_sha256?: string | null;
  full_setup_filename: string | null;
  full_setup_url: string | null;
  full_setup_size: number;
  saved_bytes: number;
  savings_percent: number;
  changed_files_count: number;
  deleted_files_count: number;
  notes: string;
  published_at: string | null;
  stable_migration_available: boolean;
  latest_stable_version: string | null;
  latest_stable_notes: string | null;
}

export interface UpdateApplyPayload {
  launched: boolean;
  target_version: string;
  requires_elevation: boolean;
  script_path: string;
  plan_path: string;
  log_path: string;
}

export type ErrorSeverity = 'warning' | 'error' | 'critical';
export type ErrorSource =
  | 'backend'
  | 'frontend'
  | 'database'
  | 'backup'
  | 'printer'
  | 'network'
  | 'user_report';

export interface SystemErrorReport {
  id: number;
  error_code: string;
  severity: ErrorSeverity;
  source: ErrorSource;
  module: string;
  title: string;
  message: string;
  technical_details: string | null;
  http_method: string | null;
  endpoint: string | null;
  http_status: number | null;
  branch_id: number | null;
  user_id: number | null;
  user_name: string | null;
  user_role: string | null;
  app_version: string;
  client_info: string | null;
  is_resolved: boolean;
  resolved_by: number | null;
  resolved_at: string | null;
  created_at: string;
}

export interface CreateErrorReportPayload {
  error_code?: string;
  severity?: ErrorSeverity;
  source?: ErrorSource;
  module?: string;
  title: string;
  message: string;
  technical_details?: string;
  endpoint?: string;
  http_status?: number;
  client_info?: string;
}

export type AiMenuProvider = 'gemini' | 'openai_compatible' | 'ollama' | 'injezly_proxy';

export interface OwnerAiSettings {
  enabled: boolean;
  provider: AiMenuProvider;
  model: string;
  base_url: string;
  has_api_key: boolean;
  api_key_masked: string | null;
  ready_for_vision: boolean;
  supports_direct_pdf: boolean;
}

export interface UpdateOwnerAiSettingsInput {
  enabled: boolean;
  provider: AiMenuProvider;
  model?: string;
  base_url?: string;
  api_key?: string;
  clear_api_key?: boolean;
  ui_lang?: 'ar' | 'en';
}

export interface AiConnectionTestResult {
  ok: boolean;
  latency_ms: number;
  provider: string;
  model: string;
  message_ar: string;
  message_en: string;
}

export interface MenuImportStatus {
  enabled: boolean;
  provider: AiMenuProvider;
  model: string;
  ready_for_vision: boolean;
  supports_direct_pdf: boolean;
  offline_text_supported: boolean;
}

export interface MenuImportFileInput {
  mime_type: string;
  data_base64: string;
  filename?: string;
}

export interface AnalyzeMenuRequestPayload {
  files: MenuImportFileInput[];
  raw_text?: string;
  language_hint?: string;
  ui_lang?: 'ar' | 'en';
  use_ai_for_text?: boolean;
  branch_id?: number | null;
}

export interface MenuImportDraftCategory {
  temp_id: string;
  name: string;
  name_ar: string | null;
  name_en: string | null;
  description: string | null;
  existing_category_id: number | null;
}

export interface MenuImportDraftVariant {
  size: string;
  price: string;
}

export interface MenuImportDraftProduct {
  name: string;
  description: string | null;
  category_temp_id: string | null;
  category_name: string | null;
  price: string;
  use_variants: boolean;
  variants: MenuImportDraftVariant[];
  requires_barista: boolean;
  existing_product_id: number | null;
  warning: string | null;
}

export interface MenuImportDraftModifierOption {
  name: string;
  price: string;
}

export interface MenuImportDraftModifierGroup {
  name: string;
  selection_mode: 'single' | 'multiple';
  is_required: boolean;
  options: MenuImportDraftModifierOption[];
  category_temp_ids: string[];
  product_names: string[];
}

export interface MenuImportDraft {
  source_mode: string;
  provider_used: string;
  model_used: string;
  categories: MenuImportDraftCategory[];
  products: MenuImportDraftProduct[];
  modifier_groups: MenuImportDraftModifierGroup[];
  warnings: string[];
}

export interface MenuImportCommitPayload {
  branch_ids: number[];
  duplicate_policy: 'skip' | 'update_existing' | 'create_new';
  categories: Array<{
    temp_id: string;
    name: string;
    name_ar?: string | null;
    name_en?: string | null;
    description?: string | null;
    existing_category_id?: number | null;
  }>;
  products: Array<{
    name: string;
    description?: string | null;
    category_temp_id?: string | null;
    category_id?: number | null;
    price: string;
    use_variants: boolean;
    variants: Array<{ size: string; price: string }>;
    requires_barista: boolean;
    existing_product_id?: number | null;
  }>;
  modifier_groups: Array<{
    name: string;
    selection_mode: 'single' | 'multiple';
    is_required: boolean;
    options: Array<{ name: string; price: string }>;
    category_temp_ids: string[];
    product_names: string[];
  }>;
}

export interface MenuImportCommitResult {
  categories_created: number;
  categories_reused: number;
  products_created: number;
  products_updated: number;
  products_skipped: number;
  variants_saved: number;
  modifier_groups_created: number;
  modifier_groups_reused: number;
  modifier_options_created: number;
  branch_ids: number[];
}
