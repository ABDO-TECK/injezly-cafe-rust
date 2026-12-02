use crate::pos_repo::PosRepoError;
use cafe_domain::UserRole;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgPool};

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
    pub open_tickets: i64,
    pub awaiting_kitchen: i64,
    pub tables_total: i64,
    pub tables_occupied: i64,
    pub tables_available: i64,
    pub tables_reserved: i64,
    pub pending_table_requests: i64,
    pub staff_count: i64,
    pub low_stock_count: i64,
    pub out_of_stock_count: i64,
    pub unavailable_items_count: i64,
    pub recent_orders: Vec<ManagerRecentOrder>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InventoryAdjustMode {
    Add,
    Remove,
    Set,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InventoryItemRow {
    pub inventory_id: Option<i64>,
    pub variant_id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub category_name: Option<String>,
    pub size: String,
    pub price: Decimal,
    pub quantity: i32,
    pub is_available: bool,
    pub last_updated: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InventoryHistoryRow {
    pub id: i64,
    pub inventory_id: i64,
    pub product_variant_id: i64,
    pub product_name: String,
    pub size: String,
    #[serde(rename = "type")]
    pub change_type: String,
    pub change_amount: i32,
    pub old_quantity: i32,
    pub new_quantity: i32,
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
    pub amount: i32,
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
    pub stock_qty: Option<i32>,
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
}

const INVENTORY_ITEMS_SQL: &str = "
SELECT inv.id AS inventory_id,
       pv.id AS variant_id,
       p.id AS product_id,
       p.name AS product_name,
       pc.name AS category_name,
       pv.size,
       pv.price,
       COALESCE(inv.quantity, 0) AS quantity,
       (p.availability
        AND COALESCE(pba.is_available, TRUE)
        AND COALESCE(cba.is_available, TRUE)
        AND COALESCE(pvba.is_available, TRUE)) AS is_available,
       inv.last_updated
FROM product_variants pv
JOIN products p ON p.id = pv.product_id
LEFT JOIN product_categories pc ON pc.id = p.category_id
LEFT JOIN inventory inv
  ON inv.product_variant_id = pv.id AND inv.branch_id = $1
LEFT JOIN product_branch_availability pba
  ON pba.product_id = p.id AND pba.branch_id = $1
LEFT JOIN category_branch_availability cba
  ON cba.category_id = p.category_id AND cba.branch_id = $1
LEFT JOIN product_variant_branch_availability pvba
  ON pvba.product_variant_id = pv.id AND pvba.branch_id = $1
WHERE (
  NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
  OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $1)
)
  AND ($2::BIGINT IS NULL OR pv.id = $2)
ORDER BY COALESCE(inv.quantity, 0) ASC, p.name ASC, pv.price ASC, pv.id ASC";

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

async fn ensure_branch_exists(conn: &mut PgConnection, branch_id: i64) -> Result<String, PosRepoError> {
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

    let (name, role) = row
        .ok_or_else(|| PosRepoError::NotFound("الموظف غير موجود في هذا الفرع".to_string()))?;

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

    let (low_stock_count, out_of_stock_count): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE COALESCE(inv.quantity, 0) > 0 AND COALESCE(inv.quantity, 0) <= 10),
                COUNT(*) FILTER (WHERE COALESCE(inv.quantity, 0) = 0)
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         LEFT JOIN inventory inv
           ON inv.product_variant_id = pv.id AND inv.branch_id = $1
         WHERE (
           NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
           OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $1)
         )",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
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
        open_tickets,
        awaiting_kitchen,
        tables_total,
        tables_occupied,
        tables_available,
        tables_reserved,
        pending_table_requests,
        staff_count,
        low_stock_count,
        out_of_stock_count,
        unavailable_items_count,
        recent_orders,
    })
}

pub async fn list_branch_inventory(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<InventoryItemRow>, PosRepoError> {
    sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(branch_id)
        .bind(None::<i64>)
        .fetch_all(pool)
        .await
        .map_err(Into::into)
}

pub async fn list_inventory_history(
    pool: &PgPool,
    branch_id: i64,
    limit: i64,
) -> Result<Vec<InventoryHistoryRow>, PosRepoError> {
    let clamped = limit.clamp(1, 100);
    sqlx::query_as::<_, InventoryHistoryRow>(
        "SELECT ih.id,
                ih.inventory_id,
                ih.product_variant_id,
                p.name AS product_name,
                pv.size,
                ih.type AS change_type,
                ih.change_amount,
                ih.old_quantity,
                ih.new_quantity,
                ih.notes,
                ih.user_id,
                COALESCE(u.name, 'النظام') AS user_name,
                ih.created_at
         FROM inventory_history ih
         JOIN product_variants pv ON pv.id = ih.product_variant_id
         JOIN products p ON p.id = pv.product_id
         LEFT JOIN users u ON u.id = ih.user_id
         WHERE ih.branch_id = $1
         ORDER BY ih.created_at DESC, ih.id DESC
         LIMIT $2",
    )
    .bind(branch_id)
    .bind(clamped)
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

pub async fn adjust_inventory(
    pool: &PgPool,
    input: AdjustInventoryInput,
) -> Result<InventoryItemRow, PosRepoError> {
    match input.mode {
        InventoryAdjustMode::Add | InventoryAdjustMode::Remove if input.amount <= 0 => {
            return Err(PosRepoError::Validation(
                "الكمية يجب أن تكون أكبر من صفر".to_string(),
            ));
        }
        InventoryAdjustMode::Set if input.amount < 0 => {
            return Err(PosRepoError::Validation(
                "رصيد المخزون لا يمكن أن يكون سالباً".to_string(),
            ));
        }
        _ => {}
    }

    let mut tx = pool.begin().await?;
    ensure_branch_exists(&mut tx, input.branch_id).await?;

    let scoped_variant: Option<i64> = sqlx::query_scalar(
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
    .bind(input.variant_id)
    .bind(input.branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if scoped_variant.is_none() {
        return Err(PosRepoError::NotFound(
            "حجم الصنف غير موجود في هذا الفرع".to_string(),
        ));
    }

    sqlx::query(
        "INSERT INTO inventory (product_variant_id, branch_id, quantity)
         VALUES ($1, $2, 0)
         ON CONFLICT (branch_id, product_variant_id) DO NOTHING",
    )
    .bind(input.variant_id)
    .bind(input.branch_id)
    .execute(&mut *tx)
    .await?;

    let (inventory_id, old_quantity): (i64, i32) = sqlx::query_as(
        "SELECT id, quantity
         FROM inventory
         WHERE branch_id = $1 AND product_variant_id = $2
         FOR UPDATE",
    )
    .bind(input.branch_id)
    .bind(input.variant_id)
    .fetch_one(&mut *tx)
    .await?;

    let new_quantity = match input.mode {
        InventoryAdjustMode::Add => old_quantity + input.amount,
        InventoryAdjustMode::Remove => old_quantity - input.amount,
        InventoryAdjustMode::Set => input.amount,
    };

    if new_quantity < 0 {
        return Err(PosRepoError::Validation(
            "الكمية المطلوب خصمها أكبر من الرصيد الحالي".to_string(),
        ));
    }

    sqlx::query("UPDATE inventory SET quantity = $1, last_updated = NOW() WHERE id = $2")
        .bind(new_quantity)
        .bind(inventory_id)
        .execute(&mut *tx)
        .await?;

    let delta = new_quantity - old_quantity;
    if delta != 0 {
        let change_type = if delta > 0 { "add" } else { "remove" };
        let notes = input
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("تعديل مخزون من لوحة مدير الفرع");

        sqlx::query(
            "INSERT INTO inventory_history
             (inventory_id, product_variant_id, branch_id, user_id, change_amount, old_quantity, new_quantity, type, notes)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(inventory_id)
        .bind(input.variant_id)
        .bind(input.branch_id)
        .bind(input.user_id)
        .bind(delta)
        .bind(old_quantity)
        .bind(new_quantity)
        .bind(change_type)
        .bind(notes)
        .execute(&mut *tx)
        .await?;
    }

    let item = sqlx::query_as::<_, InventoryItemRow>(INVENTORY_ITEMS_SQL)
        .bind(input.branch_id)
        .bind(Some(input.variant_id))
        .fetch_one(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(item)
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
                COALESCE(pba.is_available, TRUE) AS is_available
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
                COALESCE(pvba.is_available, TRUE) AS is_available
         FROM product_variants pv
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
    let (staff_name, _) =
        ensure_manageable_staff_exists_conn(&mut tx, branch_id, staff_id).await?;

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
    let (staff_name, _) =
        ensure_manageable_staff_exists_conn(&mut tx, branch_id, staff_id).await?;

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
