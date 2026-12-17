use crate::modifier_repo::{sync_category_modifier_groups_conn, sync_product_modifier_groups_conn};
use crate::owner_repo::{
    get_branch_settings, list_owner_catalog, sync_variant_recipes_conn, ActiveShiftOverviewRow,
    CategoryUpsertInput, OwnerCatalog, OwnerCategoryRow, OwnerProductRow, PaymentBreakdownRow,
    ProductUpsertInput, ProductVariantInput,
};
use crate::pos_repo::{PosRepoError, PosTable};
use cafe_domain::units::{
    convert_unit_quantity, is_valid_unit, normalize_unit, serialize_opt_qty_number,
    serialize_qty_number, units_compatible,
};
use cafe_domain::{TableStatus, UserRole};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgPool};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ManagerRecentOrder {
    pub id: i64,
    pub daily_order_number: Option<i32>,
    pub status: String,
    pub order_type: String,
    pub table_number: Option<i32>,
    pub waiter_name: Option<String>,
    pub amount: Decimal,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BranchOverview {
    pub branch_id: i64,
    pub branch_name: String,
    pub currency_code: String,
    pub currency_symbol: String,
    pub sales_today: Decimal,
    pub discounts_today: Decimal,
    pub orders_today: i64,
    pub cancelled_orders_today: i64,
    pub open_tickets: i64,
    pub awaiting_kitchen: i64,
    pub tables_total: i64,
    pub tables_occupied: i64,
    pub tables_available: i64,
    pub tables_reserved: i64,
    pub pending_table_requests: i64,
    pub staff_count: i64,
    pub inventory_enabled: bool,
    pub allow_negative_stock: bool,
    pub require_open_shift_for_sales: bool,
    pub reset_order_counter_on_shift: bool,
    pub low_stock_count: i64,
    pub out_of_stock_count: i64,
    pub direct_low_stock_count: i64,
    pub direct_out_of_stock_count: i64,
    pub recipe_low_stock_count: i64,
    pub recipe_out_of_stock_count: i64,
    pub materials_count: i64,
    pub materials_low_stock_count: i64,
    pub materials_out_of_stock_count: i64,
    pub unavailable_items_count: i64,
    pub active_shifts_count: i64,
    pub active_shifts: Vec<ActiveShiftOverviewRow>,
    pub unpaid_cod_orders_count: i64,
    pub unpaid_cod_total: Decimal,
    pub active_drivers_count: i64,
    pub modifier_groups_count: i64,
    pub payment_breakdown_today: Vec<PaymentBreakdownRow>,
    pub recent_orders: Vec<ManagerRecentOrder>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InventoryAdjustMode {
    Add,
    Remove,
    Set,
    Waste,
    Audit,
}

#[derive(Debug, Clone, Serialize)]
pub struct InventoryRecipeComponent {
    pub material_id: i64,
    pub material_name: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub required_qty: Decimal,
    pub required_unit: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub material_stock: Decimal,
    pub material_unit: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub max_servings: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InventoryItemRow {
    pub inventory_id: Option<i64>,
    pub branch_id: i64,
    pub branch_name: String,
    pub variant_id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub category_name: Option<String>,
    pub size: String,
    pub price: Decimal,
    pub cost_price: Option<Decimal>,
    #[serde(serialize_with = "serialize_qty_number")]
    pub quantity: Decimal,
    pub unit: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub min_stock_level: Decimal,
    pub cost_per_unit: Option<Decimal>,
    #[serde(serialize_with = "serialize_qty_number")]
    pub stock_deduction_qty: Decimal,
    pub stock_deduction_unit: String,
    pub track_inventory: bool,
    pub shared_product_stock: bool,
    pub sell_by_weight: bool,
    pub has_recipe: bool,
    #[sqlx(skip)]
    #[serde(serialize_with = "serialize_opt_qty_number")]
    pub available_servings: Option<Decimal>,
    #[sqlx(skip)]
    pub limiting_material_name: Option<String>,
    #[sqlx(skip)]
    pub recipe_components: Vec<InventoryRecipeComponent>,
    pub is_available: bool,
    pub last_updated: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InventoryHistoryRow {
    pub id: i64,
    pub inventory_id: i64,
    pub branch_id: i64,
    pub branch_name: String,
    pub product_variant_id: i64,
    pub product_name: String,
    pub size: String,
    #[serde(rename = "type")]
    pub change_type: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub change_amount: Decimal,
    #[serde(serialize_with = "serialize_qty_number")]
    pub old_quantity: Decimal,
    #[serde(serialize_with = "serialize_qty_number")]
    pub new_quantity: Decimal,
    pub unit: String,
    pub notes: Option<String>,
    pub user_id: i64,
    pub user_name: String,
    pub created_at: DateTime<Utc>,
}

pub struct AdjustInventoryInput {
    pub branch_id: i64,
    pub user_id: i64,
    pub variant_id: i64,
    pub mode: InventoryAdjustMode,
    pub amount: Decimal,
    pub unit_cost: Option<Decimal>,
    pub min_stock_level: Option<Decimal>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MaterialStockRow {
    pub material_id: i64,
    pub stock_id: Option<i64>,
    pub branch_id: i64,
    pub branch_name: String,
    pub scope_branch_id: Option<i64>,
    pub name: String,
    pub sku: Option<String>,
    pub category: Option<String>,
    pub unit: String,
    pub cost_per_unit: Decimal,
    #[serde(serialize_with = "serialize_qty_number")]
    pub quantity: Decimal,
    #[serde(serialize_with = "serialize_qty_number")]
    pub min_stock_level: Decimal,
    pub is_active: bool,
    pub linked_variants_count: i64,
    pub last_updated: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MaterialHistoryRow {
    pub id: i64,
    pub material_id: i64,
    pub material_name: String,
    pub branch_id: i64,
    pub branch_name: String,
    #[serde(rename = "type")]
    pub change_type: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub change_amount: Decimal,
    #[serde(serialize_with = "serialize_qty_number")]
    pub old_quantity: Decimal,
    #[serde(serialize_with = "serialize_qty_number")]
    pub new_quantity: Decimal,
    pub unit: String,
    pub notes: Option<String>,
    pub user_id: i64,
    pub user_name: String,
    pub created_at: DateTime<Utc>,
}

pub struct MaterialUpsertInput {
    pub name: String,
    pub sku: Option<String>,
    pub category: Option<String>,
    pub unit: String,
    pub cost_per_unit: Decimal,
    pub min_stock_level: Decimal,
    pub initial_quantity: Decimal,
    pub is_active: bool,
}

pub struct AdjustMaterialStockInput {
    pub branch_id: i64,
    pub user_id: i64,
    pub material_id: i64,
    pub mode: InventoryAdjustMode,
    pub amount: Decimal,
    pub unit_cost: Option<Decimal>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BranchCategoryAvailability {
    pub id: i64,
    pub name: String,
    pub name_ar: Option<String>,
    pub name_en: Option<String>,
    pub global_available: bool,
    pub is_available: bool,
    pub product_count: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BranchVariantAvailability {
    pub id: i64,
    pub product_id: i64,
    pub size: String,
    pub price: Decimal,
    #[serde(serialize_with = "serialize_opt_qty_number")]
    pub stock_qty: Option<Decimal>,
    pub unit: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub stock_deduction_qty: Decimal,
    pub stock_deduction_unit: String,
    pub is_available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BranchProductAvailability {
    pub id: i64,
    pub name: String,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub price: Option<Decimal>,
    pub use_variants: bool,
    pub global_available: bool,
    pub is_available: bool,
    pub requires_barista: bool,
    pub stock_unit: String,
    pub track_inventory: bool,
    pub sell_by_weight: bool,
    pub shared_product_stock: bool,
    pub variants: Vec<BranchVariantAvailability>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BranchAvailabilityCatalog {
    pub branch_id: i64,
    pub categories: Vec<BranchCategoryAvailability>,
    pub products: Vec<BranchProductAvailability>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StaffMemberRow {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub role: String,
    pub branch_id: Option<i64>,
    pub active_sessions: i64,
    pub created_at: DateTime<Utc>,
}

pub struct CreateBranchStaffInput {
    pub branch_id: i64,
    pub username: String,
    pub password_hash: String,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub role: UserRole,
}

pub struct UpdateBranchStaffInput {
    pub branch_id: i64,
    pub staff_id: i64,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub role: UserRole,
}

pub struct BranchTableUpsertInput {
    pub branch_id: i64,
    pub number: i32,
    pub capacity: i32,
    pub location: Option<String>,
    pub status: Option<TableStatus>,
}

#[derive(Debug, FromRow)]
struct BranchProductAvailRow {
    id: i64,
    name: String,
    category_id: Option<i64>,
    category_name: Option<String>,
    price: Option<Decimal>,
    use_variants: bool,
    global_available: bool,
    is_available: bool,
    requires_barista: bool,
    stock_unit: String,
    track_inventory: bool,
    sell_by_weight: bool,
    shared_product_stock: bool,
}

const INVENTORY_ITEMS_SQL: &str = "
SELECT inv.id AS inventory_id,
       b.id AS branch_id,
       b.name AS branch_name,
       pv.id AS variant_id,
       p.id AS product_id,
       p.name AS product_name,
       pc.name AS category_name,
       pv.size,
       pv.price,
       COALESCE(pv.cost_price, p.cost_price) AS cost_price,
       COALESCE(inv.quantity, 0::NUMERIC) AS quantity,
       COALESCE(NULLIF(inv.unit, ''), p.stock_unit, 'piece') AS unit,
       COALESCE(inv.min_stock_level, 5::NUMERIC) AS min_stock_level,
       COALESCE(inv.cost_per_unit, pv.cost_price, p.cost_price) AS cost_per_unit,
       COALESCE(pv.stock_deduction_qty, 1::NUMERIC) AS stock_deduction_qty,
       COALESCE(NULLIF(pv.stock_deduction_unit, ''), p.stock_unit, 'piece') AS stock_deduction_unit,
       COALESCE(p.track_inventory, TRUE) AS track_inventory,
       COALESCE(p.shared_product_stock, FALSE) AS shared_product_stock,
       COALESCE(p.sell_by_weight, FALSE) AS sell_by_weight,
       EXISTS (SELECT 1 FROM variant_stock_recipes r WHERE r.product_variant_id = pv.id) AS has_recipe,
       (p.availability
        AND COALESCE(pba.is_available, TRUE)
        AND COALESCE(cba.is_available, TRUE)
        AND COALESCE(pvba.is_available, TRUE)) AS is_available,
       inv.last_updated
FROM branches b
JOIN product_variants pv ON TRUE
JOIN products p ON p.id = pv.product_id
LEFT JOIN product_categories pc ON pc.id = p.category_id
LEFT JOIN inventory inv
  ON inv.product_variant_id = pv.id AND inv.branch_id = b.id
LEFT JOIN product_branch_availability pba
  ON pba.product_id = p.id AND pba.branch_id = b.id
LEFT JOIN category_branch_availability cba
  ON cba.category_id = p.category_id AND cba.branch_id = b.id
LEFT JOIN product_variant_branch_availability pvba
  ON pvba.product_variant_id = pv.id AND pvba.branch_id = b.id
WHERE ($1::BIGINT IS NULL OR b.id = $1)
  AND (
    NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
    OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = b.id)
  )
  AND ($2::BIGINT IS NULL OR pv.id = $2)
ORDER BY COALESCE(inv.quantity, 0::NUMERIC) ASC, b.id ASC, p.name ASC, pv.price ASC, pv.id ASC";

const STAFF_SELECT_SQL: &str = "
SELECT u.id,
       u.username,
       u.name,
       u.email,
       u.phone,
       u.role,
       u.branch_id,
       (SELECT COUNT(*)
        FROM user_sessions s
        WHERE s.user_id = u.id AND s.expires_at > NOW()) AS active_sessions,
       u.created_at
FROM users u";

fn ensure_manageable_staff_role(role: UserRole) -> Result<(), PosRepoError> {
    match role {
        UserRole::Cashier | UserRole::Waiter | UserRole::Employee => Ok(()),
        UserRole::Owner | UserRole::BranchManager => Err(PosRepoError::Validation(
            "الدور المسموح للموظفين هو كاشير أو نادل أو مطبخ فقط".to_string(),
        )),
    }
}

async fn ensure_branch_exists(
    conn: &mut PgConnection,
    branch_id: i64,
) -> Result<String, PosRepoError> {
    sqlx::query_scalar::<_, String>("SELECT name FROM branches WHERE id = $1 LIMIT 1")
        .bind(branch_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("الفرع غير موجود".to_string()))
}

async fn ensure_manageable_staff_exists_conn(
    conn: &mut PgConnection,
    branch_id: i64,
    staff_id: i64,
) -> Result<(String, String), PosRepoError> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT name, role
         FROM users
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         LIMIT 1",
    )
    .bind(staff_id)
    .bind(branch_id)
    .fetch_optional(&mut *conn)
    .await?;

    let (name, role) =
        row.ok_or_else(|| PosRepoError::NotFound("الموظف غير موجود في هذا الفرع".to_string()))?;

    if !matches!(role.as_str(), "cashier" | "waiter" | "employee") {
        return Err(PosRepoError::Validation(
            "لا يمكن تعديل حساب المالك أو مدير الفرع من هذا المسار".to_string(),
        ));
    }

    Ok((name, role))
}

async fn load_staff_member_conn(
    conn: &mut PgConnection,
    staff_id: i64,
) -> Result<StaffMemberRow, PosRepoError> {
    let sql = format!("{STAFF_SELECT_SQL} WHERE u.id = $1 AND u.deleted_at IS NULL LIMIT 1");
    sqlx::query_as::<_, StaffMemberRow>(&sql)
        .bind(staff_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("الموظف غير موجود".to_string()))
}

pub async fn get_branch_overview(
    pool: &PgPool,
    branch_id: i64,
) -> Result<BranchOverview, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let branch_name = ensure_branch_exists(&mut conn, branch_id).await?;

    let currency: Option<(String, String)> = sqlx::query_as(
        "SELECT code, symbol
         FROM currencies
         ORDER BY is_default DESC, id ASC
         LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    let (currency_code, currency_symbol) =
        currency.unwrap_or_else(|| ("EGP".to_string(), "ج.م".to_string()));

    let (sales_today, discounts_today, orders_today): (Decimal, Decimal, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(final_amount), 0),
                COALESCE(SUM(discount), 0),
                COUNT(*)
         FROM invoices
         WHERE branch_id = $1
           AND status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= DATE_TRUNC('day', NOW())",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let (open_tickets, awaiting_kitchen): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE status IN ('pending', 'preparing', 'ready', 'delivered')),
                COUNT(*) FILTER (WHERE status IN ('pending', 'preparing'))
         FROM orders
         WHERE branch_id = $1 AND deleted_at IS NULL",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let (tables_total, tables_occupied, tables_available, tables_reserved): (i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT COUNT(*),
                    COUNT(*) FILTER (WHERE status = 'occupied'),
                    COUNT(*) FILTER (WHERE status = 'available'),
                    COUNT(*) FILTER (WHERE status = 'reserved')
             FROM tables
             WHERE branch_id = $1",
        )
        .bind(branch_id)
        .fetch_one(&mut *conn)
        .await?;

    let pending_table_requests: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM table_requests WHERE branch_id = $1 AND status = 'pending'",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let staff_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE branch_id = $1 AND deleted_at IS NULL",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let branch_cfg = get_branch_settings(pool, branch_id).await.ok();
    let inv_enabled = branch_cfg
        .as_ref()
        .map(|c| c.inventory_enabled)
        .unwrap_or(true);
    let allow_negative_stock = branch_cfg
        .as_ref()
        .map(|c| c.allow_negative_stock)
        .unwrap_or(false);
    let require_open_shift_for_sales = branch_cfg
        .as_ref()
        .map(|c| c.require_open_shift_for_sales)
        .unwrap_or(true);
    let reset_order_counter_on_shift = branch_cfg
        .as_ref()
        .map(|c| c.reset_order_counter_on_shift)
        .unwrap_or(true);

    let materials = list_materials_with_stock(pool, Some(branch_id)).await?;
    let materials_count = materials.len() as i64;

    let mut direct_low: i64 = 0;
    let mut direct_out: i64 = 0;
    let mut recipe_low: i64 = 0;
    let mut recipe_out: i64 = 0;
    let mut mat_low: i64 = 0;
    let mut mat_out: i64 = 0;

    if inv_enabled {
        let inv_items = list_branch_inventory(pool, branch_id).await?;
        for item in inv_items {
            if !item.track_inventory {
                continue;
            }
            if item.has_recipe {
                let cap = item.available_servings.unwrap_or(Decimal::ZERO);
                if cap <= Decimal::ZERO {
                    recipe_out += 1;
                } else if cap <= Decimal::from(5) {
                    recipe_low += 1;
                }
            } else if item.shared_product_stock {
                let cap = item.available_servings.unwrap_or(item.quantity);
                if cap <= Decimal::ZERO {
                    direct_out += 1;
                } else if cap <= Decimal::from(5) {
                    direct_low += 1;
                }
            } else if item.quantity <= Decimal::ZERO {
                direct_out += 1;
            } else if item.quantity <= item.min_stock_level {
                direct_low += 1;
            }
        }

        for m in materials {
            if !m.is_active {
                continue;
            }
            if m.quantity <= Decimal::ZERO {
                mat_out += 1;
            } else if m.quantity <= m.min_stock_level {
                mat_low += 1;
            }
        }
    }

    let low_stock_count = direct_low + recipe_low + mat_low;
    let out_of_stock_count = direct_out + recipe_out + mat_out;

    let active_shifts = sqlx::query_as::<_, ActiveShiftOverviewRow>(
        "SELECT cs.id AS shift_id,
                cs.branch_id,
                b.name AS branch_name,
                cs.cashier_id,
                u.name AS cashier_name,
                cs.opened_at,
                cs.opening_cash,
                COALESCE((
                  SELECT COUNT(*)
                  FROM invoices i
                  WHERE i.shift_id = cs.id AND i.status = 'completed' AND i.deleted_at IS NULL
                ), 0) AS invoices_count,
                COALESCE((
                  SELECT SUM(i.final_amount)
                  FROM invoices i
                  WHERE i.shift_id = cs.id AND i.status = 'completed' AND i.deleted_at IS NULL
                ), 0::NUMERIC) AS sales_total
         FROM cashier_shifts cs
         JOIN branches b ON b.id = cs.branch_id
         JOIN users u ON u.id = cs.cashier_id
         WHERE cs.branch_id = $1 AND cs.status = 'open'
         ORDER BY cs.opened_at ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;
    let active_shifts_count = active_shifts.len() as i64;

    let (unpaid_cod_orders_count, unpaid_cod_total): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(amount), 0::NUMERIC)
         FROM orders
         WHERE branch_id = $1
           AND deleted_at IS NULL
           AND order_type = 'delivery'
           AND COALESCE(payment_status, 'unpaid') = 'unpaid'
           AND status <> 'cancelled'",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let active_drivers_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM delivery_drivers WHERE branch_id = $1 AND is_active = TRUE",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let modifier_groups_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM modifier_groups WHERE is_active = TRUE AND (branch_id IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let cancelled_orders_today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM orders
         WHERE branch_id = $1
           AND deleted_at IS NULL
           AND status = 'cancelled'
           AND created_at >= DATE_TRUNC('day', NOW())",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let payment_breakdown_today = sqlx::query_as::<_, PaymentBreakdownRow>(
        "SELECT COALESCE(NULLIF(payment_method, ''), 'cash') AS payment_method,
                COUNT(*) AS invoices_count,
                COALESCE(SUM(final_amount), 0::NUMERIC) AS total_amount
         FROM invoices
         WHERE branch_id = $1
           AND status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= DATE_TRUNC('day', NOW())
         GROUP BY 1
         ORDER BY total_amount DESC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let unavailable_items_count: i64 = sqlx::query_scalar(
        "SELECT
           (SELECT COUNT(*) FROM product_branch_availability
            WHERE branch_id = $1 AND is_available = FALSE)
         + (SELECT COUNT(*) FROM product_variant_branch_availability
            WHERE branch_id = $1 AND is_available = FALSE)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let recent_orders = sqlx::query_as::<_, ManagerRecentOrder>(
        "SELECT o.id,
                o.daily_order_number,
                o.status,
                o.order_type,
                t.number AS table_number,
                u.name AS waiter_name,
                o.amount,
                o.created_at
         FROM orders o
         LEFT JOIN tables t ON t.id = o.table_id
         LEFT JOIN users u ON u.id = o.waiter_id
         WHERE o.branch_id = $1 AND o.deleted_at IS NULL
         ORDER BY o.created_at DESC, o.id DESC
         LIMIT 8",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(BranchOverview {
        branch_id,
        branch_name,
        currency_code,
        currency_symbol,
        sales_today,
        discounts_today,
        orders_today,
        cancelled_orders_today,
        open_tickets,
        awaiting_kitchen,
        tables_total,
        tables_occupied,
        tables_available,
        tables_reserved,
        pending_table_requests,
        staff_count,
        inventory_enabled: inv_enabled,
        allow_negative_stock,
        require_open_shift_for_sales,
        reset_order_counter_on_shift,
        low_stock_count,
        out_of_stock_count,
        direct_low_stock_count: direct_low,
        direct_out_of_stock_count: direct_out,
        recipe_low_stock_count: recipe_low,
        recipe_out_of_stock_count: recipe_out,
        materials_count,
        materials_low_stock_count: mat_low,
        materials_out_of_stock_count: mat_out,
        unavailable_items_count,
        active_shifts_count,
        active_shifts,
        unpaid_cod_orders_count,
        unpaid_cod_total,
        active_drivers_count,
        modifier_groups_count,
        payment_breakdown_today,
        recent_orders,
    })
}

#[derive(Debug, Clone, FromRow)]
struct InvRecipeDbRow {
    product_variant_id: i64,
    material_id: i64,
    material_name: String,
    quantity_required: Decimal,
    recipe_unit: String,
    material_unit: String,
}

#[derive(Debug, Clone, FromRow)]
struct InvBranchMaterialStockDbRow {
    branch_id: i64,
    material_id: i64,
    quantity: Decimal,
}

#[derive(Debug, Clone, FromRow)]
struct InvSharedPrimaryStockDbRow {
    branch_id: i64,
    product_id: i64,
    quantity: Decimal,
    unit: String,
}

async fn hydrate_inventory_servings_conn(
    conn: &mut PgConnection,
    items: &mut [InventoryItemRow],
) -> Result<(), PosRepoError> {
    if items.is_empty() {
        return Ok(());
    }

    let branch_ids: Vec<i64> = items
        .iter()
        .map(|i| i.branch_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let recipe_variant_ids: Vec<i64> = items
        .iter()
        .filter(|i| i.has_recipe)
        .map(|i| i.variant_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let shared_product_ids: Vec<i64> = items
        .iter()
        .filter(|i| i.shared_product_stock && !i.has_recipe)
        .map(|i| i.product_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let mut recipes_by_variant: HashMap<i64, Vec<InvRecipeDbRow>> = HashMap::new();
    let mut mat_stock_map: HashMap<(i64, i64), Decimal> = HashMap::new();

    if !recipe_variant_ids.is_empty() {
        let recipe_rows: Vec<InvRecipeDbRow> = sqlx::query_as(
            "SELECT r.product_variant_id,
                    r.material_id,
                    m.name AS material_name,
                    r.quantity_required,
                    COALESCE(NULLIF(r.unit, ''), m.unit, 'piece') AS recipe_unit,
                    COALESCE(NULLIF(m.unit, ''), 'piece') AS material_unit
             FROM variant_stock_recipes r
             JOIN inventory_materials m ON m.id = r.material_id
             WHERE r.product_variant_id = ANY($1)
             ORDER BY r.id ASC",
        )
        .bind(&recipe_variant_ids)
        .fetch_all(&mut *conn)
        .await?;

        let mat_ids: Vec<i64> = recipe_rows
            .iter()
            .map(|r| r.material_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        if !mat_ids.is_empty() {
            let stock_rows: Vec<InvBranchMaterialStockDbRow> = sqlx::query_as(
                "SELECT branch_id, material_id, quantity
                 FROM branch_material_stock
                 WHERE branch_id = ANY($1) AND material_id = ANY($2)",
            )
            .bind(&branch_ids)
            .bind(&mat_ids)
            .fetch_all(&mut *conn)
            .await?;

            for sr in stock_rows {
                mat_stock_map.insert((sr.branch_id, sr.material_id), sr.quantity);
            }
        }

        for r in recipe_rows {
            recipes_by_variant
                .entry(r.product_variant_id)
                .or_default()
                .push(r);
        }
    }

    let mut shared_stock_map: HashMap<(i64, i64), (Decimal, String)> = HashMap::new();
    if !shared_product_ids.is_empty() {
        let shared_rows: Vec<InvSharedPrimaryStockDbRow> = sqlx::query_as(
            "WITH primary_vars AS (
                SELECT DISTINCT ON (product_id) product_id, id AS primary_variant_id
                FROM product_variants
                WHERE product_id = ANY($1)
                ORDER BY product_id, id ASC
             )
             SELECT b.id AS branch_id,
                    pv.product_id,
                    COALESCE(inv.quantity, 0::NUMERIC) AS quantity,
                    COALESCE(NULLIF(inv.unit, ''), p.stock_unit, 'piece') AS unit
             FROM branches b
             CROSS JOIN primary_vars pv
             JOIN products p ON p.id = pv.product_id
             LEFT JOIN inventory inv
               ON inv.branch_id = b.id AND inv.product_variant_id = pv.primary_variant_id
             WHERE b.id = ANY($2)",
        )
        .bind(&shared_product_ids)
        .bind(&branch_ids)
        .fetch_all(&mut *conn)
        .await?;

        for row in shared_rows {
            shared_stock_map.insert((row.branch_id, row.product_id), (row.quantity, row.unit));
        }
    }

    for item in items.iter_mut() {
        if !item.track_inventory {
            item.available_servings = None;
            item.limiting_material_name = None;
            item.recipe_components = Vec::new();
            continue;
        }

        if item.has_recipe {
            if let Some(recs) = recipes_by_variant.get(&item.variant_id) {
                let mut components = Vec::with_capacity(recs.len());
                let mut min_srv: Option<(Decimal, String)> = None;
                for r in recs {
                    let mat_stock = mat_stock_map
                        .get(&(item.branch_id, r.material_id))
                        .copied()
                        .unwrap_or(Decimal::ZERO);
                    let req_in_mat = convert_unit_quantity(
                        r.quantity_required,
                        &r.recipe_unit,
                        &r.material_unit,
                    )
                    .unwrap_or(r.quantity_required);
                    let max_srv = if req_in_mat > Decimal::ZERO {
                        (mat_stock.max(Decimal::ZERO) / req_in_mat).floor()
                    } else {
                        Decimal::ZERO
                    };
                    match &min_srv {
                        None => min_srv = Some((max_srv, r.material_name.clone())),
                        Some((cur_min, _)) if max_srv < *cur_min => {
                            min_srv = Some((max_srv, r.material_name.clone()));
                        }
                        _ => {}
                    }
                    components.push(InventoryRecipeComponent {
                        material_id: r.material_id,
                        material_name: r.material_name.clone(),
                        required_qty: r.quantity_required,
                        required_unit: r.recipe_unit.clone(),
                        material_stock: mat_stock,
                        material_unit: r.material_unit.clone(),
                        max_servings: max_srv,
                    });
                }
                item.available_servings = min_srv.as_ref().map(|(s, _)| *s);
                item.limiting_material_name = min_srv.map(|(_, n)| n);
                item.recipe_components = components;
            } else {
                item.available_servings = Some(Decimal::ZERO);
                item.limiting_material_name = None;
                item.recipe_components = Vec::new();
            }
            continue;
        }

        item.recipe_components = Vec::new();
        item.limiting_material_name = None;

        let (eff_qty, eff_unit) = if item.shared_product_stock {
            if let Some((q, u)) = shared_stock_map.get(&(item.branch_id, item.product_id)) {
                (*q, u.clone())
            } else {
                (item.quantity, item.unit.clone())
            }
        } else {
            (item.quantity, item.unit.clone())
        };

        if item.sell_by_weight {
            item.available_servings = Some(eff_qty.max(Decimal::ZERO).round_dp(3));
        } else {
            let ded_in_stock = convert_unit_quantity(
                item.stock_deduction_qty,
                &item.stock_deduction_unit,
                &eff_unit,
            )
            .unwrap_or(item.stock_deduction_qty);
            item.available_servings = if ded_in_stock > Decimal::ZERO {
                Some((eff_qty.max(Decimal::ZERO) / ded_in_stock).floor())
            } else {
                Some(eff_qty.max(Decimal::ZERO).floor())
            };
        }
    }

    Ok(())
}

pub async fn list_branch_inventory(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<InventoryItemRow>, PosRepoError> {
    let mut items = sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(Some(branch_id))
        .bind(None::<i64>)
        .fetch_all(pool)
        .await?;
    let mut conn = pool.acquire().await?;
    hydrate_inventory_servings_conn(&mut conn, &mut items).await?;
    Ok(items)
}

pub async fn list_owner_inventory(
    pool: &PgPool,
    branch_id: Option<i64>,
) -> Result<Vec<InventoryItemRow>, PosRepoError> {
    let mut items = sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(branch_id)
        .bind(None::<i64>)
        .fetch_all(pool)
        .await?;
    let mut conn = pool.acquire().await?;
    hydrate_inventory_servings_conn(&mut conn, &mut items).await?;
    Ok(items)
}

pub async fn list_inventory_history(
    pool: &PgPool,
    branch_id: i64,
    limit: i64,
) -> Result<Vec<InventoryHistoryRow>, PosRepoError> {
    list_owner_inventory_history(pool, Some(branch_id), limit).await
}

pub async fn list_owner_inventory_history(
    pool: &PgPool,
    branch_id: Option<i64>,
    limit: i64,
) -> Result<Vec<InventoryHistoryRow>, PosRepoError> {
    let clamped = limit.clamp(1, 200);
    sqlx::query_as::<_, InventoryHistoryRow>(
        "SELECT ih.id,
                ih.inventory_id,
                ih.branch_id,
                b.name AS branch_name,
                ih.product_variant_id,
                p.name AS product_name,
                pv.size,
                ih.type AS change_type,
                ih.change_amount,
                ih.old_quantity,
                ih.new_quantity,
                COALESCE(NULLIF(ih.unit, ''), p.stock_unit, 'piece') AS unit,
                ih.notes,
                ih.user_id,
                COALESCE(u.name, 'النظام') AS user_name,
                ih.created_at
         FROM inventory_history ih
         JOIN branches b ON b.id = ih.branch_id
         JOIN product_variants pv ON pv.id = ih.product_variant_id
         JOIN products p ON p.id = pv.product_id
         LEFT JOIN users u ON u.id = ih.user_id
         WHERE ($1::BIGINT IS NULL OR ih.branch_id = $1)
         ORDER BY ih.created_at DESC, ih.id DESC
         LIMIT $2",
    )
    .bind(branch_id)
    .bind(clamped)
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

async fn branch_allows_negative_stock_conn(
    conn: &mut PgConnection,
    branch_id: i64,
) -> Result<bool, PosRepoError> {
    let branch_val: Option<Option<String>> = sqlx::query_scalar(
        "SELECT setting_value FROM branch_settings WHERE branch_id = $1 AND setting_key = 'allow_negative_stock' LIMIT 1",
    )
    .bind(branch_id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(Some(v)) = branch_val {
        return Ok(v == "1" || v == "true");
    }
    let sys_val: Option<Option<String>> = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'allow_negative_stock' LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(matches!(sys_val.flatten().as_deref(), Some("1" | "true")))
}

pub async fn adjust_inventory(
    pool: &PgPool,
    input: AdjustInventoryInput,
) -> Result<InventoryItemRow, PosRepoError> {
    match input.mode {
        InventoryAdjustMode::Add | InventoryAdjustMode::Remove | InventoryAdjustMode::Waste
            if input.amount <= Decimal::ZERO =>
        {
            return Err(PosRepoError::Validation(
                "الكمية يجب أن تكون أكبر من صفر".to_string(),
            ));
        }
        InventoryAdjustMode::Set | InventoryAdjustMode::Audit if input.amount < Decimal::ZERO => {
            return Err(PosRepoError::Validation(
                "رصيد المخزون لا يمكن أن يكون سالباً في الجرد المباشر".to_string(),
            ));
        }
        _ => {}
    }
    if input.unit_cost.is_some_and(|c| c < Decimal::ZERO) {
        return Err(PosRepoError::Validation(
            "تكلفة الوحدة لا يمكن أن تكون سالبة".to_string(),
        ));
    }
    if input.min_stock_level.is_some_and(|m| m < Decimal::ZERO) {
        return Err(PosRepoError::Validation(
            "حد التنبيه الأدنى لا يمكن أن يكون سالباً".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, input.branch_id).await?;
    let allow_negative = branch_allows_negative_stock_conn(&mut tx, input.branch_id).await?;

    let scoped_unit: Option<String> = sqlx::query_scalar(
        "SELECT COALESCE(p.stock_unit, 'piece')
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         WHERE pv.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
             OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(input.variant_id)
    .bind(input.branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(prod_unit) = scoped_unit else {
        return Err(PosRepoError::NotFound(
            "حجم الصنف غير موجود في هذا الفرع".to_string(),
        ));
    };

    sqlx::query(
        "INSERT INTO inventory (product_variant_id, branch_id, quantity, unit)
         VALUES ($1, $2, 0, $3)
         ON CONFLICT (branch_id, product_variant_id) DO NOTHING",
    )
    .bind(input.variant_id)
    .bind(input.branch_id)
    .bind(&prod_unit)
    .execute(&mut *tx)
    .await?;

    let (inventory_id, old_quantity, inv_unit): (i64, Decimal, String) = sqlx::query_as(
        "SELECT id, quantity, COALESCE(NULLIF(unit, ''), $3)
         FROM inventory
         WHERE branch_id = $1 AND product_variant_id = $2
         FOR UPDATE",
    )
    .bind(input.branch_id)
    .bind(input.variant_id)
    .bind(&prod_unit)
    .fetch_one(&mut *tx)
    .await?;

    let amt = input.amount.round_dp(3);
    let new_quantity = match input.mode {
        InventoryAdjustMode::Add => (old_quantity + amt).round_dp(3),
        InventoryAdjustMode::Remove | InventoryAdjustMode::Waste => {
            (old_quantity - amt).round_dp(3)
        }
        InventoryAdjustMode::Set | InventoryAdjustMode::Audit => amt,
    };

    if new_quantity < Decimal::ZERO && !allow_negative {
        return Err(PosRepoError::Validation(
            "الكمية المطلوب خصمها أكبر من الرصيد الحالي".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE inventory
         SET quantity = $1,
             cost_per_unit = COALESCE($2, cost_per_unit),
             min_stock_level = COALESCE($3, min_stock_level),
             last_updated = NOW()
         WHERE id = $4",
    )
    .bind(new_quantity)
    .bind(input.unit_cost)
    .bind(input.min_stock_level.map(|m| m.round_dp(3)))
    .bind(inventory_id)
    .execute(&mut *tx)
    .await?;

    let delta = (new_quantity - old_quantity).round_dp(3);
    if !delta.is_zero() || input.mode == InventoryAdjustMode::Audit {
        let change_type = match input.mode {
            InventoryAdjustMode::Add => "add",
            InventoryAdjustMode::Remove => "remove",
            InventoryAdjustMode::Waste => "waste",
            InventoryAdjustMode::Audit => "audit",
            InventoryAdjustMode::Set => {
                if delta >= Decimal::ZERO {
                    "add"
                } else {
                    "remove"
                }
            }
        };
        let default_note = match input.mode {
            InventoryAdjustMode::Waste => "تسجيل هالك / تالف",
            InventoryAdjustMode::Audit => "جرد فعلي للمخزون",
            _ => "تعديل مخزون من لوحة الإدارة",
        };
        let notes = input
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_note);

        sqlx::query(
            "INSERT INTO inventory_history
             (inventory_id, product_variant_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(inventory_id)
        .bind(input.variant_id)
        .bind(input.branch_id)
        .bind(input.user_id)
        .bind(delta)
        .bind(old_quantity)
        .bind(new_quantity)
        .bind(&inv_unit)
        .bind(change_type)
        .bind(notes)
        .execute(&mut *tx)
        .await?;
    }

    let mut item = sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(Some(input.branch_id))
        .bind(Some(input.variant_id))
        .fetch_one(&mut *tx)
        .await?;
    hydrate_inventory_servings_conn(&mut tx, std::slice::from_mut(&mut item)).await?;

    tx.commit().await?;
    Ok(item)
}

pub async fn update_inventory_item_meta(
    pool: &PgPool,
    branch_id: i64,
    variant_id: i64,
    unit: Option<&str>,
    min_stock_level: Option<Decimal>,
    cost_per_unit: Option<Decimal>,
) -> Result<InventoryItemRow, PosRepoError> {
    if min_stock_level.is_some_and(|m| m < Decimal::ZERO) {
        return Err(PosRepoError::Validation(
            "حد التنبيه الأدنى لا يمكن أن يكون سالباً".to_string(),
        ));
    }
    if cost_per_unit.is_some_and(|c| c < Decimal::ZERO) {
        return Err(PosRepoError::Validation(
            "تكلفة الوحدة لا يمكن أن تكون سالبة".to_string(),
        ));
    }
    let clean_unit = if let Some(u) = unit.map(str::trim).filter(|s| !s.is_empty()) {
        if !is_valid_unit(u) {
            return Err(PosRepoError::Validation(format!(
                "وحدة القياس '{u}' غير صالحة"
            )));
        }
        Some(normalize_unit(u).to_string())
    } else {
        None
    };

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let prod_info: Option<(i64, String)> = sqlx::query_as(
        "SELECT p.id, COALESCE(p.stock_unit, 'piece')
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         WHERE pv.id = $1 LIMIT 1",
    )
    .bind(variant_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((product_id, existing_unit)) = prod_info else {
        return Err(PosRepoError::NotFound("حجم الصنف غير موجود".to_string()));
    };

    let target_unit = clean_unit.unwrap_or(existing_unit);
    sqlx::query(
        "INSERT INTO inventory (product_variant_id, branch_id, quantity, unit, min_stock_level, cost_per_unit)
         VALUES ($1, $2, 0, $3, COALESCE($4, 5::NUMERIC), $5)
         ON CONFLICT (branch_id, product_variant_id)
         DO UPDATE SET unit = $3,
                       min_stock_level = COALESCE($4, inventory.min_stock_level),
                       cost_per_unit = COALESCE($5, inventory.cost_per_unit),
                       last_updated = NOW()",
    )
    .bind(variant_id)
    .bind(branch_id)
    .bind(&target_unit)
    .bind(min_stock_level.map(|m| m.round_dp(3)))
    .bind(cost_per_unit)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE products SET stock_unit = $1 WHERE id = $2")
        .bind(&target_unit)
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    let mut item = sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(Some(branch_id))
        .bind(Some(variant_id))
        .fetch_one(&mut *tx)
        .await?;
    hydrate_inventory_servings_conn(&mut tx, std::slice::from_mut(&mut item)).await?;
    tx.commit().await?;
    Ok(item)
}

pub async fn transfer_variant_stock(
    pool: &PgPool,
    user_id: i64,
    from_branch_id: i64,
    to_branch_id: i64,
    variant_id: i64,
    amount: Decimal,
    notes: Option<&str>,
) -> Result<(InventoryItemRow, InventoryItemRow), PosRepoError> {
    if from_branch_id == to_branch_id {
        return Err(PosRepoError::Validation(
            "يجب اختيار فرع مختلف للتحويل إليه".to_string(),
        ));
    }
    if amount <= Decimal::ZERO {
        return Err(PosRepoError::Validation(
            "كمية التحويل يجب أن تكون أكبر من صفر".to_string(),
        ));
    }
    let amt = amount.round_dp(3);
    let mut tx = pool.begin().await?;
    let from_name = ensure_branch_exists(&mut tx, from_branch_id).await?;
    let to_name = ensure_branch_exists(&mut tx, to_branch_id).await?;
    let allow_neg = branch_allows_negative_stock_conn(&mut tx, from_branch_id).await?;

    let prod_info: Option<(i64, Option<i64>, String)> = sqlx::query_as(
        "SELECT pv.product_id, p.category_id, COALESCE(p.stock_unit, 'piece')
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         WHERE pv.id = $1 LIMIT 1",
    )
    .bind(variant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((product_id, category_id, unit)) = prod_info else {
        return Err(PosRepoError::NotFound("حجم الصنف غير موجود".to_string()));
    };

    let product_branch_scoped: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM product_branches WHERE product_id = $1)")
            .bind(product_id)
            .fetch_one(&mut *tx)
            .await?;
    if product_branch_scoped {
        for bid in [from_branch_id, to_branch_id] {
            sqlx::query(
                "INSERT INTO product_branches (product_id, branch_id)
                 VALUES ($1, $2)
                 ON CONFLICT (product_id, branch_id) DO NOTHING",
            )
            .bind(product_id)
            .bind(bid)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(cid) = category_id {
        let cat_branch_scoped: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM category_branches WHERE category_id = $1)",
        )
        .bind(cid)
        .fetch_one(&mut *tx)
        .await?;
        if cat_branch_scoped {
            for bid in [from_branch_id, to_branch_id] {
                sqlx::query(
                    "INSERT INTO category_branches (category_id, branch_id)
                     VALUES ($1, $2)
                     ON CONFLICT (category_id, branch_id) DO NOTHING",
                )
                .bind(cid)
                .bind(bid)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    for bid in [from_branch_id, to_branch_id] {
        sqlx::query(
            "INSERT INTO inventory (product_variant_id, branch_id, quantity, unit)
             VALUES ($1, $2, 0, $3)
             ON CONFLICT (branch_id, product_variant_id) DO NOTHING",
        )
        .bind(variant_id)
        .bind(bid)
        .bind(&unit)
        .execute(&mut *tx)
        .await?;
    }

    let first_bid = from_branch_id.min(to_branch_id);
    let second_bid = from_branch_id.max(to_branch_id);
    let r1: (i64, i64, Decimal, String) = sqlx::query_as(
        "SELECT id, branch_id, quantity, COALESCE(NULLIF(unit, ''), $3)
         FROM inventory WHERE branch_id = $1 AND product_variant_id = $2 FOR UPDATE",
    )
    .bind(first_bid)
    .bind(variant_id)
    .bind(&unit)
    .fetch_one(&mut *tx)
    .await?;
    let r2: (i64, i64, Decimal, String) = sqlx::query_as(
        "SELECT id, branch_id, quantity, COALESCE(NULLIF(unit, ''), $3)
         FROM inventory WHERE branch_id = $1 AND product_variant_id = $2 FOR UPDATE",
    )
    .bind(second_bid)
    .bind(variant_id)
    .bind(&unit)
    .fetch_one(&mut *tx)
    .await?;

    let ((from_inv_id, _, from_old, from_unit), (to_inv_id, _, to_old, to_unit)) =
        if r1.1 == from_branch_id {
            (r1, r2)
        } else {
            (r2, r1)
        };

    let from_new = (from_old - amt).round_dp(3);
    if from_new < Decimal::ZERO && !allow_neg {
        return Err(PosRepoError::Validation(
            "رصيد الفرع المصدر غير كافٍ لإتمام التحويل".to_string(),
        ));
    }
    let to_new = (to_old + amt).round_dp(3);

    sqlx::query("UPDATE inventory SET quantity = $1, last_updated = NOW() WHERE id = $2")
        .bind(from_new)
        .bind(from_inv_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE inventory SET quantity = $1, last_updated = NOW() WHERE id = $2")
        .bind(to_new)
        .bind(to_inv_id)
        .execute(&mut *tx)
        .await?;

    let clean_note = notes.map(str::trim).filter(|s| !s.is_empty());
    let out_note = clean_note
        .map(|n| format!("تحويل إلى فرع {to_name}: {n}"))
        .unwrap_or_else(|| format!("تحويل صادر إلى فرع {to_name}"));
    let in_note = clean_note
        .map(|n| format!("تحويل من فرع {from_name}: {n}"))
        .unwrap_or_else(|| format!("تحويل وارد من فرع {from_name}"));

    sqlx::query(
        "INSERT INTO inventory_history
         (inventory_id, product_variant_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'transfer_out', $9)",
    )
    .bind(from_inv_id)
    .bind(variant_id)
    .bind(from_branch_id)
    .bind(user_id)
    .bind(-amt)
    .bind(from_old)
    .bind(from_new)
    .bind(&from_unit)
    .bind(&out_note)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO inventory_history
         (inventory_id, product_variant_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'transfer_in', $9)",
    )
    .bind(to_inv_id)
    .bind(variant_id)
    .bind(to_branch_id)
    .bind(user_id)
    .bind(amt)
    .bind(to_old)
    .bind(to_new)
    .bind(&to_unit)
    .bind(&in_note)
    .execute(&mut *tx)
    .await?;

    let mut from_item = sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(Some(from_branch_id))
        .bind(Some(variant_id))
        .fetch_one(&mut *tx)
        .await?;
    let mut to_item = sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(Some(to_branch_id))
        .bind(Some(variant_id))
        .fetch_one(&mut *tx)
        .await?;
    hydrate_inventory_servings_conn(&mut tx, std::slice::from_mut(&mut from_item)).await?;
    hydrate_inventory_servings_conn(&mut tx, std::slice::from_mut(&mut to_item)).await?;

    tx.commit().await?;
    Ok((from_item, to_item))
}

const MATERIALS_STOCK_SQL: &str = "
SELECT m.id AS material_id,
       bms.id AS stock_id,
       b.id AS branch_id,
       b.name AS branch_name,
       m.branch_id AS scope_branch_id,
       m.name,
       m.sku,
       m.category,
       m.unit,
       m.cost_per_unit,
       COALESCE(bms.quantity, 0::NUMERIC) AS quantity,
       COALESCE(bms.min_stock_level, m.min_stock_level, 0::NUMERIC) AS min_stock_level,
       m.is_active,
       (SELECT COUNT(*) FROM variant_stock_recipes r WHERE r.material_id = m.id) AS linked_variants_count,
       bms.last_updated
FROM branches b
JOIN inventory_materials m ON (m.branch_id IS NULL OR m.branch_id = b.id)
LEFT JOIN branch_material_stock bms ON bms.material_id = m.id AND bms.branch_id = b.id
WHERE ($1::BIGINT IS NULL OR b.id = $1)
  AND ($2::BIGINT IS NULL OR m.id = $2)
ORDER BY COALESCE(bms.quantity, 0::NUMERIC) ASC, m.name ASC, b.id ASC";

pub async fn list_materials_with_stock(
    pool: &PgPool,
    branch_id: Option<i64>,
) -> Result<Vec<MaterialStockRow>, PosRepoError> {
    sqlx::query_as::<_, MaterialStockRow>(MATERIALS_STOCK_SQL)
        .bind(branch_id)
        .bind(None::<i64>)
        .fetch_all(pool)
        .await
        .map_err(Into::into)
}

pub async fn create_material(
    pool: &PgPool,
    branch_id: Option<i64>,
    user_id: i64,
    input: MaterialUpsertInput,
) -> Result<MaterialStockRow, PosRepoError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم المادة الخام مطلوب".to_string(),
        ));
    }
    if !is_valid_unit(&input.unit) {
        return Err(PosRepoError::Validation(format!(
            "وحدة القياس '{}' غير صالحة",
            input.unit
        )));
    }
    if input.cost_per_unit < Decimal::ZERO
        || input.min_stock_level < Decimal::ZERO
        || input.initial_quantity < Decimal::ZERO
    {
        return Err(PosRepoError::Validation(
            "الكميات والتكلفة وحد التنبيه لا يمكن أن تكون سالبة".to_string(),
        ));
    }
    let unit = normalize_unit(&input.unit).to_string();
    let sku = input
        .sku
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let category = input
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    if let Some(bid) = branch_id {
        ensure_branch_exists(&mut tx, bid).await?;
    }

    let mat_id: i64 = sqlx::query_scalar(
        "INSERT INTO inventory_materials (name, sku, category, unit, cost_per_unit, min_stock_level, branch_id, is_active)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING id",
    )
    .bind(name)
    .bind(sku)
    .bind(category)
    .bind(&unit)
    .bind(input.cost_per_unit)
    .bind(input.min_stock_level.round_dp(3))
    .bind(branch_id)
    .bind(input.is_active)
    .fetch_one(&mut *tx)
    .await?;

    let target_branches: Vec<i64> = if let Some(bid) = branch_id {
        vec![bid]
    } else {
        sqlx::query_scalar::<_, i64>("SELECT id FROM branches ORDER BY id ASC")
            .fetch_all(&mut *tx)
            .await?
    };

    let init_qty = input.initial_quantity.round_dp(3);
    for bid in &target_branches {
        sqlx::query(
            "INSERT INTO branch_material_stock (material_id, branch_id, quantity, min_stock_level)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (branch_id, material_id) DO NOTHING",
        )
        .bind(mat_id)
        .bind(bid)
        .bind(init_qty)
        .bind(input.min_stock_level.round_dp(3))
        .execute(&mut *tx)
        .await?;

        if init_qty > Decimal::ZERO {
            sqlx::query(
                "INSERT INTO material_stock_history
                 (material_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
                 VALUES ($1, $2, $3, $4, 0, $4, $5, 'add', 'رصيد افتتاحي عند إنشاء المادة الخام')",
            )
            .bind(mat_id)
            .bind(bid)
            .bind(user_id)
            .bind(init_qty)
            .bind(&unit)
            .execute(&mut *tx)
            .await?;
        }
    }

    let first_bid = target_branches.first().copied();
    let row = sqlx::query_as::<_, MaterialStockRow>(MATERIALS_STOCK_SQL)
        .bind(first_bid)
        .bind(Some(mat_id))
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn update_material(
    pool: &PgPool,
    scope_branch_id: Option<i64>,
    material_id: i64,
    input: MaterialUpsertInput,
) -> Result<MaterialStockRow, PosRepoError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم المادة الخام مطلوب".to_string(),
        ));
    }
    if !is_valid_unit(&input.unit) {
        return Err(PosRepoError::Validation(format!(
            "وحدة القياس '{}' غير صالحة",
            input.unit
        )));
    }
    if input.cost_per_unit < Decimal::ZERO || input.min_stock_level < Decimal::ZERO {
        return Err(PosRepoError::Validation(
            "التكلفة وحد التنبيه لا يمكن أن يكونا سالبين".to_string(),
        ));
    }
    let next_unit = normalize_unit(&input.unit).to_string();
    let sku = input
        .sku
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let category = input
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    let existing: Option<(Option<i64>, String)> =
        sqlx::query_as("SELECT branch_id, unit FROM inventory_materials WHERE id = $1 LIMIT 1")
            .bind(material_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some((mat_branch_id, old_unit)) = existing else {
        return Err(PosRepoError::NotFound(
            "المادة الخام غير موجودة".to_string(),
        ));
    };

    if let Some(s_bid) = scope_branch_id {
        if mat_branch_id != Some(s_bid) {
            return Err(PosRepoError::Forbidden(
                "لا يمكن تعديل مادة خام مركزية من لوحة الفرع (يمكنك تعديل رصيد فرعك فقط)"
                    .to_string(),
            ));
        }
    }

    if old_unit != next_unit && !units_compatible(&old_unit, &next_unit) {
        let linked: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM variant_stock_recipes WHERE material_id = $1")
                .bind(material_id)
                .fetch_one(&mut *tx)
                .await?;
        if linked > 0 {
            return Err(PosRepoError::Conflict(
                "لا يمكن تغيير عائلة وحدة المادة الخام لأنها مرتبطة بوصفات منتجات حالية".to_string(),
            ));
        }
    }

    sqlx::query(
        "UPDATE inventory_materials
         SET name = $1, sku = $2, category = $3, unit = $4, cost_per_unit = $5,
             min_stock_level = $6, is_active = $7, updated_at = NOW()
         WHERE id = $8",
    )
    .bind(name)
    .bind(sku)
    .bind(category)
    .bind(&next_unit)
    .bind(input.cost_per_unit)
    .bind(input.min_stock_level.round_dp(3))
    .bind(input.is_active)
    .bind(material_id)
    .execute(&mut *tx)
    .await?;

    let row = sqlx::query_as::<_, MaterialStockRow>(MATERIALS_STOCK_SQL)
        .bind(scope_branch_id)
        .bind(Some(material_id))
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn delete_material(
    pool: &PgPool,
    scope_branch_id: Option<i64>,
    material_id: i64,
) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let existing: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT name, branch_id FROM inventory_materials WHERE id = $1 LIMIT 1")
            .bind(material_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some((mat_name, mat_branch_id)) = existing else {
        return Err(PosRepoError::NotFound(
            "المادة الخام غير موجودة".to_string(),
        ));
    };

    if let Some(s_bid) = scope_branch_id {
        if mat_branch_id != Some(s_bid) {
            return Err(PosRepoError::Forbidden(
                "لا يمكن حذف مادة خام مركزية من لوحة مدير الفرع".to_string(),
            ));
        }
    }

    let linked_products: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT p.name
         FROM variant_stock_recipes r
         JOIN product_variants pv ON pv.id = r.product_variant_id
         JOIN products p ON p.id = pv.product_id
         WHERE r.material_id = $1
         LIMIT 5",
    )
    .bind(material_id)
    .fetch_all(&mut *tx)
    .await?;

    if !linked_products.is_empty() {
        return Err(PosRepoError::Conflict(format!(
            "لا يمكن حذف المادة الخام '{mat_name}' لأنها مستخدمة في وصفات: {}",
            linked_products.join("، ")
        )));
    }

    sqlx::query("DELETE FROM inventory_materials WHERE id = $1")
        .bind(material_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(mat_name)
}

#[derive(Debug, Clone, Deserialize)]
pub struct BulkLinkMaterialInput {
    pub variant_ids: Vec<i64>,
    #[serde(default)]
    pub quantity_required: Option<Decimal>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BulkLinkMaterialResult {
    pub material_id: i64,
    pub material_name: String,
    pub mode: String,
    pub affected_variants: i64,
    pub converted_from_direct: i64,
    pub reverted_to_direct: i64,
    pub tracking_enabled_products: i64,
}

#[derive(Debug, FromRow)]
struct BulkVariantTargetRow {
    variant_id: i64,
    product_id: i64,
    product_name: String,
    track_inventory: bool,
    had_recipe: bool,
}

pub async fn bulk_link_material_to_variants(
    pool: &PgPool,
    scope_branch_id: Option<i64>,
    material_id: i64,
    input: BulkLinkMaterialInput,
) -> Result<BulkLinkMaterialResult, PosRepoError> {
    let mode_norm = input
        .mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("link")
        .to_lowercase();
    if mode_norm != "link" && mode_norm != "unlink" {
        return Err(PosRepoError::Validation("وضع الربط غير صالح".to_string()));
    }

    let mut seen_variants = HashSet::new();
    let mut unique_variant_ids = Vec::with_capacity(input.variant_ids.len());
    for vid in input.variant_ids {
        if seen_variants.insert(vid) {
            unique_variant_ids.push(vid);
        }
    }
    if unique_variant_ids.is_empty() {
        return Err(PosRepoError::Validation(
            "اختر صنفاً واحداً على الأقل".to_string(),
        ));
    }
    if unique_variant_ids.len() > 500 {
        return Err(PosRepoError::Validation(
            "الحد الأقصى للربط الجماعي في المرة الواحدة هو 500 صنف".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let mat_row: Option<(String, String, Option<i64>)> = sqlx::query_as(
        "SELECT name, unit, branch_id FROM inventory_materials WHERE id = $1 LIMIT 1",
    )
    .bind(material_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((mat_name, mat_unit, mat_branch_id)) = mat_row else {
        return Err(PosRepoError::NotFound(
            "المادة الخام غير موجودة".to_string(),
        ));
    };

    if let (Some(s_bid), Some(mat_bid)) = (scope_branch_id, mat_branch_id) {
        if mat_bid != s_bid {
            return Err(PosRepoError::Forbidden(
                "لا يمكن استخدام مادة خام تابعة لفرع آخر".to_string(),
            ));
        }
    }

    let link_spec = if mode_norm == "link" {
        let raw_qty = input
            .quantity_required
            .filter(|q| *q > Decimal::ZERO)
            .ok_or_else(|| {
                PosRepoError::Validation(
                    "الكمية المخصومة لكل بيعة يجب أن تكون أكبر من صفر".to_string(),
                )
            })?;
        let qty = raw_qty.round_dp(3);
        if qty <= Decimal::ZERO {
            return Err(PosRepoError::Validation(
                "الكمية المخصومة لكل بيعة يجب أن تكون أكبر من صفر".to_string(),
            ));
        }
        let recipe_unit = match input
            .unit
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => normalize_unit(&mat_unit).to_string(),
            Some(raw) => {
                if !is_valid_unit(raw) {
                    return Err(PosRepoError::Validation(format!(
                        "وحدة الخصم '{raw}' غير صالحة"
                    )));
                }
                normalize_unit(raw).to_string()
            }
        };
        if !units_compatible(&recipe_unit, &mat_unit) {
            return Err(PosRepoError::Validation(format!(
                "وحدة الوصفة ({recipe_unit}) غير متوافقة مع وحدة المادة الخام ({mat_unit})"
            )));
        }
        Some((qty, recipe_unit))
    } else {
        None
    };

    let mut targets = Vec::with_capacity(unique_variant_ids.len());
    for vid in unique_variant_ids {
        let target = sqlx::query_as::<_, BulkVariantTargetRow>(
            "SELECT pv.id AS variant_id,
                    pv.product_id,
                    p.name AS product_name,
                    COALESCE(p.track_inventory, TRUE) AS track_inventory,
                    EXISTS(SELECT 1 FROM variant_stock_recipes r WHERE r.product_variant_id = pv.id) AS had_recipe
             FROM product_variants pv
             JOIN products p ON p.id = pv.product_id
             WHERE pv.id = $1
             LIMIT 1",
        )
        .bind(vid)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("أحد الأصناف المحددة غير موجود".to_string()))?;

        if let Some(s_bid) = scope_branch_id {
            let visible_in_branch: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1
                    FROM products p
                    WHERE p.id = $1
                      AND (
                        NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
                        OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
                      )
                )",
            )
            .bind(target.product_id)
            .bind(s_bid)
            .fetch_one(&mut *tx)
            .await?;

            if !visible_in_branch {
                return Err(PosRepoError::NotFound(
                    "الصنف غير موجود في هذا الفرع".to_string(),
                ));
            }
        }

        targets.push(target);
    }

    let mut affected_variants: i64 = 0;
    let mut converted_from_direct: i64 = 0;
    let mut reverted_to_direct: i64 = 0;
    let mut tracking_enabled_products: i64 = 0;

    if let Some((qty, recipe_unit)) = link_spec {
        let mut untracked_products: Vec<(i64, String)> = Vec::new();
        let mut seen_untracked = HashSet::new();

        for t in targets {
            if t.track_inventory && !t.had_recipe {
                converted_from_direct += 1;
            }
            if !t.track_inventory && seen_untracked.insert(t.product_id) {
                untracked_products.push((t.product_id, t.product_name));
            }

            sqlx::query(
                "INSERT INTO variant_stock_recipes (product_variant_id, material_id, quantity_required, unit)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (product_variant_id, material_id)
                 DO UPDATE SET quantity_required = EXCLUDED.quantity_required, unit = EXCLUDED.unit",
            )
            .bind(t.variant_id)
            .bind(material_id)
            .bind(qty)
            .bind(&recipe_unit)
            .execute(&mut *tx)
            .await?;

            affected_variants += 1;
        }

        for (product_id, product_name) in untracked_products {
            let missing_variants: i64 = sqlx::query_scalar(
                "SELECT COUNT(*)
                 FROM product_variants pv
                 WHERE pv.product_id = $1
                   AND NOT EXISTS (
                       SELECT 1 FROM variant_stock_recipes r WHERE r.product_variant_id = pv.id
                   )",
            )
            .bind(product_id)
            .fetch_one(&mut *tx)
            .await?;

            if missing_variants == 0 {
                sqlx::query(
                    "UPDATE products
                     SET track_inventory = TRUE, version = version + 1, updated_at = NOW()
                     WHERE id = $1",
                )
                .bind(product_id)
                .execute(&mut *tx)
                .await?;
                tracking_enabled_products += 1;
            } else {
                return Err(PosRepoError::Validation(format!(
                    "الصنف '{product_name}' مضبوط على «بدون تتبع»؛ اختر جميع أحجامه أو غيّر وضع مخزونه أولاً"
                )));
            }
        }
    } else {
        for t in targets {
            let res = sqlx::query(
                "DELETE FROM variant_stock_recipes
                 WHERE product_variant_id = $1 AND material_id = $2",
            )
            .bind(t.variant_id)
            .bind(material_id)
            .execute(&mut *tx)
            .await?;

            let deleted = res.rows_affected() as i64;
            affected_variants += deleted;

            if deleted > 0 && t.track_inventory {
                let has_remaining: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                        SELECT 1 FROM variant_stock_recipes WHERE product_variant_id = $1
                    )",
                )
                .bind(t.variant_id)
                .fetch_one(&mut *tx)
                .await?;
                if !has_remaining {
                    reverted_to_direct += 1;
                }
            }
        }
    }

    tx.commit().await?;
    Ok(BulkLinkMaterialResult {
        material_id,
        material_name: mat_name,
        mode: mode_norm,
        affected_variants,
        converted_from_direct,
        reverted_to_direct,
        tracking_enabled_products,
    })
}

pub async fn adjust_material_stock(
    pool: &PgPool,
    input: AdjustMaterialStockInput,
) -> Result<MaterialStockRow, PosRepoError> {
    match input.mode {
        InventoryAdjustMode::Add | InventoryAdjustMode::Remove | InventoryAdjustMode::Waste
            if input.amount <= Decimal::ZERO =>
        {
            return Err(PosRepoError::Validation(
                "الكمية يجب أن تكون أكبر من صفر".to_string(),
            ));
        }
        InventoryAdjustMode::Set | InventoryAdjustMode::Audit if input.amount < Decimal::ZERO => {
            return Err(PosRepoError::Validation(
                "رصيد المخزون لا يمكن أن يكون سالباً في الجرد المباشر".to_string(),
            ));
        }
        _ => {}
    }

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, input.branch_id).await?;
    let allow_negative = branch_allows_negative_stock_conn(&mut tx, input.branch_id).await?;

    let mat_info: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT unit, branch_id FROM inventory_materials WHERE id = $1 LIMIT 1")
            .bind(input.material_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((mat_unit, scope_bid)) = mat_info else {
        return Err(PosRepoError::NotFound(
            "المادة الخام غير موجودة".to_string(),
        ));
    };
    if let Some(sb) = scope_bid {
        if sb != input.branch_id {
            return Err(PosRepoError::Forbidden(
                "هذه المادة الخام مخصصة لفرع آخر".to_string(),
            ));
        }
    }

    sqlx::query(
        "INSERT INTO branch_material_stock (material_id, branch_id, quantity)
         VALUES ($1, $2, 0)
         ON CONFLICT (branch_id, material_id) DO NOTHING",
    )
    .bind(input.material_id)
    .bind(input.branch_id)
    .execute(&mut *tx)
    .await?;

    let (stock_id, old_qty): (i64, Decimal) = sqlx::query_as(
        "SELECT id, quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2 FOR UPDATE",
    )
    .bind(input.branch_id)
    .bind(input.material_id)
    .fetch_one(&mut *tx)
    .await?;

    let amt = input.amount.round_dp(3);
    let new_qty = match input.mode {
        InventoryAdjustMode::Add => (old_qty + amt).round_dp(3),
        InventoryAdjustMode::Remove | InventoryAdjustMode::Waste => (old_qty - amt).round_dp(3),
        InventoryAdjustMode::Set | InventoryAdjustMode::Audit => amt,
    };

    if new_qty < Decimal::ZERO && !allow_negative {
        return Err(PosRepoError::Validation(
            "الكمية المطلوب خصمها أكبر من رصيد المادة الخام الحالي".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE branch_material_stock SET quantity = $1, last_updated = NOW() WHERE id = $2",
    )
    .bind(new_qty)
    .bind(stock_id)
    .execute(&mut *tx)
    .await?;

    if let Some(cost) = input.unit_cost.filter(|c| *c >= Decimal::ZERO) {
        sqlx::query(
            "UPDATE inventory_materials SET cost_per_unit = $1, updated_at = NOW() WHERE id = $2",
        )
        .bind(cost)
        .bind(input.material_id)
        .execute(&mut *tx)
        .await?;
    }

    let delta = (new_qty - old_qty).round_dp(3);
    if !delta.is_zero() || input.mode == InventoryAdjustMode::Audit {
        let change_type = match input.mode {
            InventoryAdjustMode::Add => "add",
            InventoryAdjustMode::Remove => "remove",
            InventoryAdjustMode::Waste => "waste",
            InventoryAdjustMode::Audit => "audit",
            InventoryAdjustMode::Set => {
                if delta >= Decimal::ZERO {
                    "add"
                } else {
                    "remove"
                }
            }
        };
        let notes = input
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("تعديل رصيد مادة خام");

        sqlx::query(
            "INSERT INTO material_stock_history
             (material_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(input.material_id)
        .bind(input.branch_id)
        .bind(input.user_id)
        .bind(delta)
        .bind(old_qty)
        .bind(new_qty)
        .bind(&mat_unit)
        .bind(change_type)
        .bind(notes)
        .execute(&mut *tx)
        .await?;
    }

    let row = sqlx::query_as::<_, MaterialStockRow>(MATERIALS_STOCK_SQL)
        .bind(Some(input.branch_id))
        .bind(Some(input.material_id))
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn list_material_history(
    pool: &PgPool,
    branch_id: Option<i64>,
    limit: i64,
) -> Result<Vec<MaterialHistoryRow>, PosRepoError> {
    let clamped = limit.clamp(1, 200);
    sqlx::query_as::<_, MaterialHistoryRow>(
        "SELECT mh.id,
                mh.material_id,
                m.name AS material_name,
                mh.branch_id,
                b.name AS branch_name,
                mh.type AS change_type,
                mh.change_amount,
                mh.old_quantity,
                mh.new_quantity,
                mh.unit,
                mh.notes,
                mh.user_id,
                COALESCE(u.name, 'النظام') AS user_name,
                mh.created_at
         FROM material_stock_history mh
         JOIN inventory_materials m ON m.id = mh.material_id
         JOIN branches b ON b.id = mh.branch_id
         LEFT JOIN users u ON u.id = mh.user_id
         WHERE ($1::BIGINT IS NULL OR mh.branch_id = $1)
         ORDER BY mh.created_at DESC, mh.id DESC
         LIMIT $2",
    )
    .bind(branch_id)
    .bind(clamped)
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

pub async fn transfer_material_stock(
    pool: &PgPool,
    user_id: i64,
    from_branch_id: i64,
    to_branch_id: i64,
    material_id: i64,
    amount: Decimal,
    notes: Option<&str>,
) -> Result<(MaterialStockRow, MaterialStockRow), PosRepoError> {
    if from_branch_id == to_branch_id {
        return Err(PosRepoError::Validation(
            "يجب اختيار فرع مختلف للتحويل إليه".to_string(),
        ));
    }
    if amount <= Decimal::ZERO {
        return Err(PosRepoError::Validation(
            "كمية التحويل يجب أن تكون أكبر من صفر".to_string(),
        ));
    }
    let amt = amount.round_dp(3);
    let mut tx = pool.begin().await?;
    let from_name = ensure_branch_exists(&mut tx, from_branch_id).await?;
    let to_name = ensure_branch_exists(&mut tx, to_branch_id).await?;
    let allow_neg = branch_allows_negative_stock_conn(&mut tx, from_branch_id).await?;

    let mat_info: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT unit, branch_id FROM inventory_materials WHERE id = $1 LIMIT 1")
            .bind(material_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((mat_unit, scope_bid)) = mat_info else {
        return Err(PosRepoError::NotFound(
            "المادة الخام غير موجودة".to_string(),
        ));
    };
    if scope_bid.is_some() {
        return Err(PosRepoError::Conflict(
            "لا يمكن تحويل مادة خام مقيدة بفرع واحد؛ أنشئها كمادة عامة أولاً".to_string(),
        ));
    }

    for bid in [from_branch_id, to_branch_id] {
        sqlx::query(
            "INSERT INTO branch_material_stock (material_id, branch_id, quantity)
             VALUES ($1, $2, 0)
             ON CONFLICT (branch_id, material_id) DO NOTHING",
        )
        .bind(material_id)
        .bind(bid)
        .execute(&mut *tx)
        .await?;
    }

    let first_bid = from_branch_id.min(to_branch_id);
    let second_bid = from_branch_id.max(to_branch_id);
    let r1: (i64, i64, Decimal) = sqlx::query_as(
        "SELECT id, branch_id, quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2 FOR UPDATE",
    )
    .bind(first_bid)
    .bind(material_id)
    .fetch_one(&mut *tx)
    .await?;
    let r2: (i64, i64, Decimal) = sqlx::query_as(
        "SELECT id, branch_id, quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2 FOR UPDATE",
    )
    .bind(second_bid)
    .bind(material_id)
    .fetch_one(&mut *tx)
    .await?;

    let (from_stock_id, _, from_old) = if r1.1 == from_branch_id { r1 } else { r2 };
    let (to_stock_id, _, to_old) = if r1.1 == to_branch_id { r1 } else { r2 };

    let from_new = (from_old - amt).round_dp(3);
    if from_new < Decimal::ZERO && !allow_neg {
        return Err(PosRepoError::Validation(
            "رصيد المادة الخام في الفرع المصدر غير كافٍ للتحويل".to_string(),
        ));
    }
    let to_new = (to_old + amt).round_dp(3);

    sqlx::query(
        "UPDATE branch_material_stock SET quantity = $1, last_updated = NOW() WHERE id = $2",
    )
    .bind(from_new)
    .bind(from_stock_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE branch_material_stock SET quantity = $1, last_updated = NOW() WHERE id = $2",
    )
    .bind(to_new)
    .bind(to_stock_id)
    .execute(&mut *tx)
    .await?;

    let clean_note = notes.map(str::trim).filter(|s| !s.is_empty());
    let out_note = clean_note
        .map(|n| format!("تحويل إلى فرع {to_name}: {n}"))
        .unwrap_or_else(|| format!("تحويل صادر إلى فرع {to_name}"));
    let in_note = clean_note
        .map(|n| format!("تحويل من فرع {from_name}: {n}"))
        .unwrap_or_else(|| format!("تحويل وارد من فرع {from_name}"));

    sqlx::query(
        "INSERT INTO material_stock_history
         (material_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'transfer_out', $8)",
    )
    .bind(material_id)
    .bind(from_branch_id)
    .bind(user_id)
    .bind(-amt)
    .bind(from_old)
    .bind(from_new)
    .bind(&mat_unit)
    .bind(&out_note)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO material_stock_history
         (material_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'transfer_in', $8)",
    )
    .bind(material_id)
    .bind(to_branch_id)
    .bind(user_id)
    .bind(amt)
    .bind(to_old)
    .bind(to_new)
    .bind(&mat_unit)
    .bind(&in_note)
    .execute(&mut *tx)
    .await?;

    let from_row = sqlx::query_as::<_, MaterialStockRow>(MATERIALS_STOCK_SQL)
        .bind(Some(from_branch_id))
        .bind(Some(material_id))
        .fetch_one(&mut *tx)
        .await?;
    let to_row = sqlx::query_as::<_, MaterialStockRow>(MATERIALS_STOCK_SQL)
        .bind(Some(to_branch_id))
        .bind(Some(material_id))
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((from_row, to_row))
}

pub async fn list_branch_availability(
    pool: &PgPool,
    branch_id: i64,
) -> Result<BranchAvailabilityCatalog, PosRepoError> {
    let mut conn = pool.acquire().await?;
    ensure_branch_exists(&mut conn, branch_id).await?;

    let categories = sqlx::query_as::<_, BranchCategoryAvailability>(
        "SELECT c.id,
                c.name,
                c.name_ar,
                c.name_en,
                c.availability AS global_available,
                COALESCE(cba.is_available, TRUE) AS is_available,
                COUNT(DISTINCT p.id) FILTER (
                  WHERE p.id IS NOT NULL AND (
                    NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
                    OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $1)
                  )
                ) AS product_count
         FROM product_categories c
         LEFT JOIN category_branch_availability cba
           ON cba.category_id = c.id AND cba.branch_id = $1
         LEFT JOIN products p ON p.category_id = c.id
         WHERE NOT EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id)
            OR EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id AND cb.branch_id = $1)
         GROUP BY c.id, c.name, c.name_ar, c.name_en, c.availability, cba.is_available
         ORDER BY c.id ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let product_rows = sqlx::query_as::<_, BranchProductAvailRow>(
        "SELECT p.id,
                p.name,
                p.category_id,
                pc.name AS category_name,
                p.price,
                p.use_variants,
                p.availability AS global_available,
                COALESCE(pba.is_available, TRUE) AS is_available,
                COALESCE(p.requires_barista, TRUE) AS requires_barista,
                COALESCE(p.stock_unit, 'piece') AS stock_unit,
                COALESCE(p.track_inventory, TRUE) AS track_inventory,
                COALESCE(p.sell_by_weight, FALSE) AS sell_by_weight,
                COALESCE(p.shared_product_stock, FALSE) AS shared_product_stock
         FROM products p
         LEFT JOIN product_categories pc ON pc.id = p.category_id
         LEFT JOIN product_branch_availability pba
           ON pba.product_id = p.id AND pba.branch_id = $1
         WHERE NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
            OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $1)
         ORDER BY p.name ASC, p.id ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let variant_rows = sqlx::query_as::<_, BranchVariantAvailability>(
        "SELECT pv.id,
                pv.product_id,
                pv.size,
                pv.price,
                inv.quantity AS stock_qty,
                COALESCE(NULLIF(inv.unit, ''), p.stock_unit, 'piece') AS unit,
                COALESCE(pv.stock_deduction_qty, 1::NUMERIC) AS stock_deduction_qty,
                COALESCE(NULLIF(pv.stock_deduction_unit, ''), p.stock_unit, 'piece') AS stock_deduction_unit,
                COALESCE(pvba.is_available, TRUE) AS is_available
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         LEFT JOIN inventory inv
           ON inv.product_variant_id = pv.id AND inv.branch_id = $1
         LEFT JOIN product_variant_branch_availability pvba
           ON pvba.product_variant_id = pv.id AND pvba.branch_id = $1
         ORDER BY pv.price ASC, pv.id ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let products = product_rows
        .into_iter()
        .map(|p| {
            let variants = variant_rows
                .iter()
                .filter(|v| v.product_id == p.id)
                .cloned()
                .collect();
            BranchProductAvailability {
                id: p.id,
                name: p.name,
                category_id: p.category_id,
                category_name: p.category_name,
                price: p.price,
                use_variants: p.use_variants,
                global_available: p.global_available,
                is_available: p.is_available,
                requires_barista: p.requires_barista,
                stock_unit: p.stock_unit,
                track_inventory: p.track_inventory,
                sell_by_weight: p.sell_by_weight,
                shared_product_stock: p.shared_product_stock,
                variants,
            }
        })
        .collect();

    Ok(BranchAvailabilityCatalog {
        branch_id,
        categories,
        products,
    })
}

pub async fn set_category_availability(
    pool: &PgPool,
    branch_id: i64,
    category_id: i64,
    user_id: i64,
    is_available: bool,
) -> Result<bool, PosRepoError> {
    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let exists: Option<i64> = sqlx::query_scalar(
        "SELECT c.id
         FROM product_categories c
         WHERE c.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id)
             OR EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id AND cb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(category_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if exists.is_none() {
        return Err(PosRepoError::NotFound(
            "الفئة غير موجودة في هذا الفرع".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO category_branch_availability (category_id, branch_id, is_available, updated_by, updated_at)
         VALUES ($1, $2, $3, $4, NOW())
         ON CONFLICT (category_id, branch_id)
         DO UPDATE SET is_available = EXCLUDED.is_available,
                       updated_by = EXCLUDED.updated_by,
                       updated_at = NOW()",
    )
    .bind(category_id)
    .bind(branch_id)
    .bind(is_available)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(is_available)
}

pub async fn set_product_availability(
    pool: &PgPool,
    branch_id: i64,
    product_id: i64,
    user_id: i64,
    is_available: bool,
) -> Result<bool, PosRepoError> {
    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let exists: Option<i64> = sqlx::query_scalar(
        "SELECT p.id
         FROM products p
         WHERE p.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
             OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(product_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if exists.is_none() {
        return Err(PosRepoError::NotFound(
            "الصنف غير موجود في هذا الفرع".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO product_branch_availability (product_id, branch_id, is_available, updated_by, updated_at)
         VALUES ($1, $2, $3, $4, NOW())
         ON CONFLICT (product_id, branch_id)
         DO UPDATE SET is_available = EXCLUDED.is_available,
                       updated_by = EXCLUDED.updated_by,
                       updated_at = NOW()",
    )
    .bind(product_id)
    .bind(branch_id)
    .bind(is_available)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(is_available)
}

pub async fn set_variant_availability(
    pool: &PgPool,
    branch_id: i64,
    variant_id: i64,
    user_id: i64,
    is_available: bool,
) -> Result<bool, PosRepoError> {
    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let exists: Option<i64> = sqlx::query_scalar(
        "SELECT pv.id
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         WHERE pv.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
             OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(variant_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if exists.is_none() {
        return Err(PosRepoError::NotFound(
            "حجم الصنف غير موجود في هذا الفرع".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO product_variant_branch_availability (product_variant_id, branch_id, is_available, updated_by, updated_at)
         VALUES ($1, $2, $3, $4, NOW())
         ON CONFLICT (product_variant_id, branch_id)
         DO UPDATE SET is_available = EXCLUDED.is_available,
                       updated_by = EXCLUDED.updated_by,
                       updated_at = NOW()",
    )
    .bind(variant_id)
    .bind(branch_id)
    .bind(is_available)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(is_available)
}

pub async fn list_branch_staff(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<StaffMemberRow>, PosRepoError> {
    let mut conn = pool.acquire().await?;
    ensure_branch_exists(&mut conn, branch_id).await?;

    let sql = format!(
        "{STAFF_SELECT_SQL}
         WHERE u.branch_id = $1 AND u.deleted_at IS NULL
         ORDER BY CASE u.role
                    WHEN 'branch_manager' THEN 1
                    WHEN 'cashier' THEN 2
                    WHEN 'waiter' THEN 3
                    WHEN 'employee' THEN 4
                    ELSE 5
                  END,
                  u.name ASC,
                  u.id ASC"
    );

    sqlx::query_as::<_, StaffMemberRow>(&sql)
        .bind(branch_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(Into::into)
}

pub async fn create_branch_staff(
    pool: &PgPool,
    input: CreateBranchStaffInput,
) -> Result<StaffMemberRow, PosRepoError> {
    ensure_manageable_staff_role(input.role)?;
    let username = input.username.trim();
    if username.len() < 3 {
        return Err(PosRepoError::Validation(
            "اسم المستخدم يجب أن يكون 3 أحرف على الأقل".to_string(),
        ));
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الموظف مطلوب".to_string()));
    }

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, input.branch_id).await?;

    let dup: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM users WHERE username = $1 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(username)
    .fetch_optional(&mut *tx)
    .await?;
    if dup.is_some() {
        return Err(PosRepoError::Conflict(
            "اسم المستخدم مستخدم بالفعل".to_string(),
        ));
    }

    let email = input.email.trim();
    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let insert_res = sqlx::query_scalar::<_, i64>(
        "INSERT INTO users (username, password, role, branch_id, name, email, phone)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(username)
    .bind(&input.password_hash)
    .bind(input.role.as_str())
    .bind(input.branch_id)
    .bind(name)
    .bind(email)
    .bind(phone)
    .fetch_one(&mut *tx)
    .await;

    let staff_id = match insert_res {
        Ok(id) => id,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(PosRepoError::Conflict(
                "اسم المستخدم مستخدم بالفعل".to_string(),
            ));
        }
        Err(err) => return Err(PosRepoError::Database(err)),
    };

    let row = load_staff_member_conn(&mut tx, staff_id).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn update_branch_staff(
    pool: &PgPool,
    input: UpdateBranchStaffInput,
) -> Result<StaffMemberRow, PosRepoError> {
    ensure_manageable_staff_role(input.role)?;
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الموظف مطلوب".to_string()));
    }

    let mut tx = pool.begin().await?;
    ensure_manageable_staff_exists_conn(&mut tx, input.branch_id, input.staff_id).await?;

    let email = input.email.trim();
    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    sqlx::query(
        "UPDATE users
         SET name = $1, email = $2, phone = $3, role = $4, updated_at = NOW()
         WHERE id = $5",
    )
    .bind(name)
    .bind(email)
    .bind(phone)
    .bind(input.role.as_str())
    .bind(input.staff_id)
    .execute(&mut *tx)
    .await?;

    let row = load_staff_member_conn(&mut tx, input.staff_id).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn reset_branch_staff_password(
    pool: &PgPool,
    branch_id: i64,
    staff_id: i64,
    new_password_hash: &str,
) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let (staff_name, _) = ensure_manageable_staff_exists_conn(&mut tx, branch_id, staff_id).await?;

    sqlx::query("UPDATE users SET password = $1, updated_at = NOW() WHERE id = $2")
        .bind(new_password_hash)
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM user_sessions WHERE user_id = $1")
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(staff_name)
}

pub async fn delete_branch_staff(
    pool: &PgPool,
    branch_id: i64,
    actor_id: i64,
    staff_id: i64,
) -> Result<String, PosRepoError> {
    if actor_id == staff_id {
        return Err(PosRepoError::Validation(
            "لا يمكن حذف حسابك الشخصي".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let (staff_name, _) = ensure_manageable_staff_exists_conn(&mut tx, branch_id, staff_id).await?;

    sqlx::query("UPDATE users SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM user_sessions WHERE user_id = $1")
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(staff_name)
}

pub async fn create_branch_table(
    pool: &PgPool,
    input: BranchTableUpsertInput,
) -> Result<PosTable, PosRepoError> {
    if input.number <= 0 || input.capacity <= 0 {
        return Err(PosRepoError::Validation(
            "رقم الطاولة والسعة يجب أن يكونا أكبر من صفر".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, input.branch_id).await?;

    let exists: Option<i64> =
        sqlx::query_scalar("SELECT id FROM tables WHERE branch_id = $1 AND number = $2 LIMIT 1")
            .bind(input.branch_id)
            .bind(input.number)
            .fetch_optional(&mut *tx)
            .await?;
    if exists.is_some() {
        return Err(PosRepoError::Conflict(
            "يوجد طاولة بنفس الرقم في هذا الفرع بالفعل".to_string(),
        ));
    }

    let location = input
        .location
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let status = input.status.unwrap_or(TableStatus::Available);

    let table = sqlx::query_as::<_, PosTable>(
        "INSERT INTO tables (branch_id, number, capacity, status, location)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id, number, status, location, capacity",
    )
    .bind(input.branch_id)
    .bind(input.number)
    .bind(input.capacity)
    .bind(status.as_str())
    .bind(location)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(table)
}

pub async fn update_branch_table(
    pool: &PgPool,
    table_id: i64,
    input: BranchTableUpsertInput,
) -> Result<PosTable, PosRepoError> {
    if input.number <= 0 || input.capacity <= 0 {
        return Err(PosRepoError::Validation(
            "رقم الطاولة والسعة يجب أن يكونا أكبر من صفر".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let current_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM tables WHERE id = $1 AND branch_id = $2 FOR UPDATE")
            .bind(table_id)
            .bind(input.branch_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some(curr_status) = current_status else {
        return Err(PosRepoError::NotFound(
            "الطاولة غير موجودة في هذا الفرع".to_string(),
        ));
    };

    let duplicate: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM tables WHERE branch_id = $1 AND number = $2 AND id <> $3 LIMIT 1",
    )
    .bind(input.branch_id)
    .bind(input.number)
    .bind(table_id)
    .fetch_optional(&mut *tx)
    .await?;
    if duplicate.is_some() {
        return Err(PosRepoError::Conflict(
            "يوجد طاولة أخرى بنفس الرقم في هذا الفرع".to_string(),
        ));
    }

    let next_status = input
        .status
        .map(|s| s.as_str().to_string())
        .unwrap_or(curr_status);
    let location = input
        .location
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let updated = sqlx::query_as::<_, PosTable>(
        "UPDATE tables
         SET number = $1, capacity = $2, location = $3, status = $4
         WHERE id = $5 AND branch_id = $6
         RETURNING id, number, status, location, capacity",
    )
    .bind(input.number)
    .bind(input.capacity)
    .bind(location)
    .bind(&next_status)
    .bind(table_id)
    .bind(input.branch_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(updated)
}

pub async fn delete_branch_table(
    pool: &PgPool,
    branch_id: i64,
    table_id: i64,
) -> Result<i32, PosRepoError> {
    let mut tx = pool.begin().await?;
    let table_num: Option<i32> =
        sqlx::query_scalar("SELECT number FROM tables WHERE id = $1 AND branch_id = $2 FOR UPDATE")
            .bind(table_id)
            .bind(branch_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some(num) = table_num else {
        return Err(PosRepoError::NotFound(
            "الطاولة غير موجودة في هذا الفرع".to_string(),
        ));
    };

    let active_orders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders
         WHERE table_id = $1
           AND deleted_at IS NULL
           AND status IN ('pending', 'preparing', 'ready', 'delivered')",
    )
    .bind(table_id)
    .fetch_one(&mut *tx)
    .await?;
    if active_orders > 0 {
        return Err(PosRepoError::Conflict(
            "لا يمكن حذف طاولة مرتبطة بطلب نشط".to_string(),
        ));
    }

    sqlx::query("DELETE FROM tables WHERE id = $1 AND branch_id = $2")
        .bind(table_id)
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(num)
}

pub async fn list_branch_catalog_for_manager(
    pool: &PgPool,
    branch_id: i64,
) -> Result<OwnerCatalog, PosRepoError> {
    let full = list_owner_catalog(pool).await?;
    let categories = full
        .categories
        .into_iter()
        .filter(|c| c.branch_ids.is_empty() || c.branch_ids.contains(&branch_id))
        .collect();
    let products = full
        .products
        .into_iter()
        .filter(|p| p.branch_ids.is_empty() || p.branch_ids.contains(&branch_id))
        .collect();
    Ok(OwnerCatalog {
        categories,
        products,
    })
}

pub async fn create_branch_category(
    pool: &PgPool,
    branch_id: i64,
    input: CategoryUpsertInput,
) -> Result<OwnerCategoryRow, PosRepoError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الفئة مطلوب".to_string()));
    }

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let name_ar = input
        .name_ar
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(name);
    let name_en = input
        .name_en
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let res = sqlx::query_scalar::<_, i64>(
        "INSERT INTO product_categories (branch_id, name, name_ar, name_en, description, availability)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(branch_id)
    .bind(name)
    .bind(name_ar)
    .bind(name_en)
    .bind(desc)
    .bind(input.availability)
    .fetch_one(&mut *tx)
    .await;

    let cat_id = match res {
        Ok(id) => id,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(PosRepoError::Conflict("اسم الفئة موجود بالفعل".to_string()));
        }
        Err(err) => return Err(PosRepoError::Database(err)),
    };

    sqlx::query(
        "INSERT INTO category_branches (category_id, branch_id)
         VALUES ($1, $2)
         ON CONFLICT (category_id, branch_id) DO NOTHING",
    )
    .bind(cat_id)
    .bind(branch_id)
    .execute(&mut *tx)
    .await?;

    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_category_modifier_groups_conn(&mut tx, cat_id, group_ids).await?;
    }

    tx.commit().await?;
    let cat = list_branch_catalog_for_manager(pool, branch_id).await?;
    cat.categories
        .into_iter()
        .find(|c| c.id == cat_id)
        .ok_or_else(|| PosRepoError::NotFound("الفئة غير موجودة".to_string()))
}

pub async fn update_branch_category(
    pool: &PgPool,
    branch_id: i64,
    category_id: i64,
    input: CategoryUpsertInput,
) -> Result<OwnerCategoryRow, PosRepoError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الفئة مطلوب".to_string()));
    }

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let visible: Option<i64> = sqlx::query_scalar(
        "SELECT c.id
         FROM product_categories c
         WHERE c.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id)
             OR EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id AND cb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(category_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if visible.is_none() {
        return Err(PosRepoError::NotFound(
            "الفئة غير موجودة في هذا الفرع".to_string(),
        ));
    }

    let name_ar = input
        .name_ar
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(name);
    let name_en = input
        .name_en
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let res = sqlx::query(
        "UPDATE product_categories
         SET name = $1, name_ar = $2, name_en = $3, description = $4, availability = $5, updated_at = NOW()
         WHERE id = $6",
    )
    .bind(name)
    .bind(name_ar)
    .bind(name_en)
    .bind(desc)
    .bind(input.availability)
    .bind(category_id)
    .execute(&mut *tx)
    .await;

    if let Err(err) = res {
        if let sqlx::Error::Database(db_err) = &err {
            if db_err.code().as_deref() == Some("23505") {
                return Err(PosRepoError::Conflict(
                    "اسم الفئة مستخدم بالفعل".to_string(),
                ));
            }
        }
        return Err(PosRepoError::Database(err));
    }

    sqlx::query("UPDATE products SET category = $1 WHERE category_id = $2")
        .bind(name)
        .bind(category_id)
        .execute(&mut *tx)
        .await?;

    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_category_modifier_groups_conn(&mut tx, category_id, group_ids).await?;
    }

    tx.commit().await?;
    let cat = list_branch_catalog_for_manager(pool, branch_id).await?;
    cat.categories
        .into_iter()
        .find(|c| c.id == category_id)
        .ok_or_else(|| PosRepoError::NotFound("الفئة غير موجودة".to_string()))
}

pub async fn delete_branch_category(
    pool: &PgPool,
    branch_id: i64,
    category_id: i64,
) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let cat_name: Option<String> = sqlx::query_scalar(
        "SELECT c.name
         FROM product_categories c
         WHERE c.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id)
             OR EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id AND cb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(category_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let name = cat_name
        .ok_or_else(|| PosRepoError::NotFound("الفئة غير موجودة في هذا الفرع".to_string()))?;

    let linked_here: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM products p
         WHERE p.category_id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
             OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
           )",
    )
    .bind(category_id)
    .bind(branch_id)
    .fetch_one(&mut *tx)
    .await?;

    if linked_here > 0 {
        return Err(PosRepoError::Conflict(
            "لا يمكن حذف فئة تحتوي على أصناف مرتبطة في هذا الفرع".to_string(),
        ));
    }

    let scoped_branches: Vec<i64> =
        sqlx::query_scalar("SELECT branch_id FROM category_branches WHERE category_id = $1")
            .bind(category_id)
            .fetch_all(&mut *tx)
            .await?;

    let other_branches: Vec<i64> = if scoped_branches.is_empty() {
        sqlx::query_scalar("SELECT id FROM branches WHERE id <> $1")
            .bind(branch_id)
            .fetch_all(&mut *tx)
            .await?
    } else {
        scoped_branches
            .into_iter()
            .filter(|bid| *bid != branch_id)
            .collect()
    };

    if other_branches.is_empty() {
        let has_any_products: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM products WHERE category_id = $1)")
                .bind(category_id)
                .fetch_one(&mut *tx)
                .await?;
        if has_any_products {
            return Err(PosRepoError::Conflict(
                "لا يمكن حذف فئة تحتوي على أصناف مرتبطة".to_string(),
            ));
        }
        sqlx::query("DELETE FROM product_categories WHERE id = $1")
            .bind(category_id)
            .execute(&mut *tx)
            .await?;
    } else {
        for other_bid in other_branches {
            sqlx::query(
                "INSERT INTO category_branches (category_id, branch_id)
                 VALUES ($1, $2)
                 ON CONFLICT (category_id, branch_id) DO NOTHING",
            )
            .bind(category_id)
            .bind(other_bid)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM category_branches WHERE category_id = $1 AND branch_id = $2")
            .bind(category_id)
            .bind(branch_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(name)
}

pub async fn delete_branch_product(
    pool: &PgPool,
    branch_id: i64,
    product_id: i64,
) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;

    let prod_name: Option<String> = sqlx::query_scalar(
        "SELECT p.name
         FROM products p
         WHERE p.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
             OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(product_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let name = prod_name
        .ok_or_else(|| PosRepoError::NotFound("الصنف غير موجود في هذا الفرع".to_string()))?;

    let scoped_branches: Vec<i64> =
        sqlx::query_scalar("SELECT branch_id FROM product_branches WHERE product_id = $1")
            .bind(product_id)
            .fetch_all(&mut *tx)
            .await?;

    let other_branches: Vec<i64> = if scoped_branches.is_empty() {
        sqlx::query_scalar("SELECT id FROM branches WHERE id <> $1")
            .bind(branch_id)
            .fetch_all(&mut *tx)
            .await?
    } else {
        scoped_branches
            .into_iter()
            .filter(|bid| *bid != branch_id)
            .collect()
    };

    if other_branches.is_empty() {
        let has_orders: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM order_items WHERE product_id = $1)")
                .bind(product_id)
                .fetch_one(&mut *tx)
                .await?;
        if has_orders {
            return Err(PosRepoError::Conflict(
                "لا يمكن حذف صنف مرتبط بطلبات سابقة؛ يمكنك إيقاف توفره بدلاً من ذلك".to_string(),
            ));
        }
        sqlx::query("DELETE FROM products WHERE id = $1")
            .bind(product_id)
            .execute(&mut *tx)
            .await?;
    } else {
        for other_bid in other_branches {
            sqlx::query(
                "INSERT INTO product_branches (product_id, branch_id)
                 VALUES ($1, $2)
                 ON CONFLICT (product_id, branch_id) DO NOTHING",
            )
            .bind(product_id)
            .bind(other_bid)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM product_branches WHERE product_id = $1 AND branch_id = $2")
            .bind(product_id)
            .bind(branch_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(name)
}

type NormalizedVariantsResult = (
    Vec<ProductVariantInput>,
    bool,
    Decimal,
    Option<Decimal>,
    String,
);

fn validate_branch_variants(
    input: &ProductUpsertInput,
) -> Result<NormalizedVariantsResult, PosRepoError> {
    let raw_unit = input.stock_unit.trim();
    if !raw_unit.is_empty() && !is_valid_unit(raw_unit) {
        return Err(PosRepoError::Validation(format!(
            "وحدة القياس '{raw_unit}' غير صالحة"
        )));
    }
    let stock_unit = normalize_unit(raw_unit).to_string();

    let mut variants = if input.variants.is_empty() {
        vec![ProductVariantInput {
            id: None,
            size: "قياسي".to_string(),
            price: input.price,
            cost_price: input.cost_price,
            stock_deduction_qty: Decimal::ONE,
            stock_deduction_unit: stock_unit.clone(),
            recipes: Vec::new(),
        }]
    } else {
        input.variants.clone()
    };

    let mut seen_sizes = HashSet::new();
    for v in &mut variants {
        let trimmed = v.size.trim().to_string();
        if trimmed.is_empty() {
            return Err(PosRepoError::Validation(
                "اسم الحجم مطلوب لكل متغير".to_string(),
            ));
        }
        if v.price < Decimal::ZERO || v.cost_price.is_some_and(|c| c < Decimal::ZERO) {
            return Err(PosRepoError::Validation(
                "الأسعار والتكلفة لا يمكن أن تكون سالبة".to_string(),
            ));
        }
        if v.stock_deduction_qty <= Decimal::ZERO {
            v.stock_deduction_qty = Decimal::ONE;
        }
        let ded_raw = v.stock_deduction_unit.trim();
        let ded_unit = if ded_raw.is_empty() {
            stock_unit.clone()
        } else if !is_valid_unit(ded_raw) {
            return Err(PosRepoError::Validation(format!(
                "وحدة الخصم '{ded_raw}' غير صالحة"
            )));
        } else {
            normalize_unit(ded_raw).to_string()
        };
        if v.recipes.is_empty() && !units_compatible(&ded_unit, &stock_unit) {
            return Err(PosRepoError::Validation(format!(
                "وحدة الخصم ({ded_unit}) للحجم '{trimmed}' غير متوافقة مع وحدة مخزون الصنف ({stock_unit})"
            )));
        }
        v.stock_deduction_unit = ded_unit;

        if !seen_sizes.insert(trimmed.to_lowercase()) {
            return Err(PosRepoError::Validation(
                "لا يمكن تكرار اسم الحجم داخل نفس الصنف".to_string(),
            ));
        }
        v.size = trimmed;
    }

    let base_price = variants.first().map(|v| v.price).unwrap_or(input.price);
    let base_cost = variants
        .first()
        .and_then(|v| v.cost_price)
        .or(input.cost_price);
    let use_variants = input.use_variants || variants.len() > 1;
    Ok((variants, use_variants, base_price, base_cost, stock_unit))
}

async fn resolve_branch_category_name(
    conn: &mut PgConnection,
    branch_id: i64,
    category_id: Option<i64>,
) -> Result<Option<String>, PosRepoError> {
    let Some(cid) = category_id else {
        return Ok(None);
    };
    let row: Option<String> = sqlx::query_scalar(
        "SELECT c.name
         FROM product_categories c
         WHERE c.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id)
             OR EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id AND cb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(cid)
    .bind(branch_id)
    .fetch_optional(&mut *conn)
    .await?;

    let name = row.ok_or_else(|| {
        PosRepoError::NotFound("الفئة غير موجودة أو غير متاحة لهذا الفرع".to_string())
    })?;
    Ok(Some(name))
}

pub async fn create_branch_product(
    pool: &PgPool,
    branch_id: i64,
    input: ProductUpsertInput,
) -> Result<OwnerProductRow, PosRepoError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الصنف مطلوب".to_string()));
    }
    let (variants, use_variants, base_price, base_cost, stock_unit) =
        validate_branch_variants(&input)?;
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, branch_id).await?;
    let category_name = resolve_branch_category_name(&mut tx, branch_id, input.category_id).await?;

    let prod_id: i64 = sqlx::query_scalar(
        "INSERT INTO products
         (name, description, category, category_id, price, cost_price, use_variants, availability, requires_barista,
          stock_unit, track_inventory, sell_by_weight, shared_product_stock)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING id",
    )
    .bind(&name)
    .bind(desc)
    .bind(category_name.as_deref())
    .bind(input.category_id)
    .bind(base_price)
    .bind(base_cost)
    .bind(use_variants)
    .bind(input.availability)
    .bind(input.requires_barista)
    .bind(&stock_unit)
    .bind(input.track_inventory)
    .bind(input.sell_by_weight)
    .bind(input.shared_product_stock)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO product_branches (product_id, branch_id)
         VALUES ($1, $2)
         ON CONFLICT (product_id, branch_id) DO NOTHING",
    )
    .bind(prod_id)
    .bind(branch_id)
    .execute(&mut *tx)
    .await?;

    for v in variants {
        let vid: i64 = sqlx::query_scalar(
            "INSERT INTO product_variants (product_id, size, price, cost_price, stock_deduction_qty, stock_deduction_unit)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id",
        )
        .bind(prod_id)
        .bind(&v.size)
        .bind(v.price)
        .bind(v.cost_price)
        .bind(v.stock_deduction_qty.round_dp(3))
        .bind(&v.stock_deduction_unit)
        .fetch_one(&mut *tx)
        .await?;

        sync_variant_recipes_conn(&mut tx, vid, &v.recipes).await?;

        sqlx::query(
            "INSERT INTO inventory (product_variant_id, branch_id, quantity, unit)
             VALUES ($1, $2, 0, $3)
             ON CONFLICT (branch_id, product_variant_id) DO UPDATE SET unit = EXCLUDED.unit",
        )
        .bind(vid)
        .bind(branch_id)
        .bind(&stock_unit)
        .execute(&mut *tx)
        .await?;
    }

    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_product_modifier_groups_conn(&mut tx, prod_id, group_ids).await?;
    }

    tx.commit().await?;
    let cat = list_branch_catalog_for_manager(pool, branch_id).await?;
    cat.products
        .into_iter()
        .find(|p| p.id == prod_id)
        .ok_or_else(|| PosRepoError::NotFound("الصنف غير موجود".to_string()))
}

pub async fn update_branch_product(
    pool: &PgPool,
    branch_id: i64,
    product_id: i64,
    input: ProductUpsertInput,
) -> Result<OwnerProductRow, PosRepoError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الصنف مطلوب".to_string()));
    }
    let (variants, use_variants, base_price, base_cost, stock_unit) =
        validate_branch_variants(&input)?;
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    let visible: Option<i64> = sqlx::query_scalar(
        "SELECT p.id
         FROM products p
         WHERE p.id = $1
           AND (
             NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
             OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
           )
         LIMIT 1",
    )
    .bind(product_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if visible.is_none() {
        return Err(PosRepoError::NotFound(
            "الصنف غير موجود في هذا الفرع".to_string(),
        ));
    }

    let category_name = resolve_branch_category_name(&mut tx, branch_id, input.category_id).await?;

    sqlx::query(
        "UPDATE products
         SET name = $1,
             description = $2,
             category = $3,
             category_id = $4,
             price = $5,
             cost_price = $6,
             use_variants = $7,
             availability = $8,
             requires_barista = $9,
             stock_unit = $10,
             track_inventory = $11,
             sell_by_weight = $12,
             shared_product_stock = $13,
             version = version + 1,
             updated_at = NOW()
         WHERE id = $14",
    )
    .bind(&name)
    .bind(desc)
    .bind(category_name.as_deref())
    .bind(input.category_id)
    .bind(base_price)
    .bind(base_cost)
    .bind(use_variants)
    .bind(input.availability)
    .bind(input.requires_barista)
    .bind(&stock_unit)
    .bind(input.track_inventory)
    .bind(input.sell_by_weight)
    .bind(input.shared_product_stock)
    .bind(product_id)
    .execute(&mut *tx)
    .await?;

    let mut kept_variant_ids = Vec::with_capacity(variants.len());
    for v in variants {
        let vid: i64 = if let Some(existing_vid) = v.id {
            let updated: Option<i64> = sqlx::query_scalar(
                "UPDATE product_variants
                 SET size = $1, price = $2, cost_price = $3, stock_deduction_qty = $4, stock_deduction_unit = $5, updated_at = NOW()
                 WHERE id = $6 AND product_id = $7
                 RETURNING id",
            )
            .bind(&v.size)
            .bind(v.price)
            .bind(v.cost_price)
            .bind(v.stock_deduction_qty.round_dp(3))
            .bind(&v.stock_deduction_unit)
            .bind(existing_vid)
            .bind(product_id)
            .fetch_optional(&mut *tx)
            .await?;
            updated
                .ok_or_else(|| PosRepoError::NotFound("أحد أحجام الصنف غير موجود".to_string()))?
        } else {
            sqlx::query_scalar(
                "INSERT INTO product_variants (product_id, size, price, cost_price, stock_deduction_qty, stock_deduction_unit)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (product_id, size)
                 DO UPDATE SET price = EXCLUDED.price,
                               cost_price = EXCLUDED.cost_price,
                               stock_deduction_qty = EXCLUDED.stock_deduction_qty,
                               stock_deduction_unit = EXCLUDED.stock_deduction_unit,
                               updated_at = NOW()
                 RETURNING id",
            )
            .bind(product_id)
            .bind(&v.size)
            .bind(v.price)
            .bind(v.cost_price)
            .bind(v.stock_deduction_qty.round_dp(3))
            .bind(&v.stock_deduction_unit)
            .fetch_one(&mut *tx)
            .await?
        };
        sync_variant_recipes_conn(&mut tx, vid, &v.recipes).await?;
        kept_variant_ids.push(vid);

        sqlx::query(
            "INSERT INTO inventory (product_variant_id, branch_id, quantity, unit)
             VALUES ($1, $2, 0, $3)
             ON CONFLICT (branch_id, product_variant_id) DO UPDATE SET unit = EXCLUDED.unit",
        )
        .bind(vid)
        .bind(branch_id)
        .bind(&stock_unit)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "DELETE FROM product_variants
         WHERE product_id = $1 AND NOT (id = ANY($2))",
    )
    .bind(product_id)
    .bind(&kept_variant_ids)
    .execute(&mut *tx)
    .await?;

    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_product_modifier_groups_conn(&mut tx, product_id, group_ids).await?;
    }

    tx.commit().await?;
    let cat = list_branch_catalog_for_manager(pool, branch_id).await?;
    cat.products
        .into_iter()
        .find(|p| p.id == product_id)
        .ok_or_else(|| PosRepoError::NotFound("الصنف غير موجود".to_string()))
}
