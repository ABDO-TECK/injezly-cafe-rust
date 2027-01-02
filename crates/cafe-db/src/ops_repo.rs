use crate::modifier_repo::{load_modifiers_for_order_items_conn, OrderItemModifierDetail};
use crate::owner_repo::get_workflow_settings;
use crate::pos_repo::{
    load_order_detail_conn, parse_order_status, OrderDetail, PosRepoError, PosTable,
};
use cafe_domain::{serialize_qty_number, OrderStatus, ReservationStatus, TableStatus};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::{FromRow, PgConnection, PgPool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct KdsTicketItem {
    pub id: i64,
    pub order_id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub category_name: String,
    pub variant_size: Option<String>,
    #[serde(serialize_with = "serialize_qty_number")]
    pub quantity: Decimal,
    pub notes: Option<String>,
    pub status: String,
    #[sqlx(skip)]
    pub modifiers: Vec<OrderItemModifierDetail>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct KdsOrderHeader {
    pub id: i64,
    pub daily_order_number: Option<i32>,
    pub branch_id: i64,
    pub table_id: Option<i64>,
    pub table_number: Option<i32>,
    pub order_type: String,
    pub status: String,
    pub payment_status: String,
    pub driver_name: Option<String>,
    pub barista_dismissed_at: Option<DateTime<Utc>>,
    pub needs_kitchen_attention: bool,
    pub notes: Option<String>,
    pub customer_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KdsTicket {
    #[serde(flatten)]
    pub order: KdsOrderHeader,
    pub items: Vec<KdsTicketItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FloorTableSummary {
    #[serde(flatten)]
    pub table: PosTable,
    pub active_order_id: Option<i64>,
    pub active_order_number: Option<i32>,
    pub active_order_status: Option<String>,
    pub active_order_amount: Option<Decimal>,
    pub active_items_count: i64,
    pub next_reservation_id: Option<i64>,
    pub next_reservation_customer: Option<String>,
    pub next_reservation_time: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TableReservationRow {
    pub id: i64,
    pub table_id: i64,
    pub table_number: i32,
    pub branch_id: i64,
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub reservation_datetime: DateTime<Utc>,
    pub end_datetime: Option<DateTime<Utc>>,
    pub persons: i32,
    pub status: String,
    pub notes: Option<String>,
    pub created_by: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TableRequestRow {
    pub id: i64,
    pub branch_id: i64,
    pub waiter_id: i64,
    pub waiter_name: String,
    pub capacity: i32,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub status: String,
    pub manager_id: Option<i64>,
    pub response_notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableRequestDecision {
    pub request: TableRequestRow,
    pub created_table: Option<PosTable>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BranchCashierSummary {
    pub id: i64,
    pub name: String,
    pub username: String,
}

#[derive(Debug, Clone)]
pub struct CreateReservationInput {
    pub branch_id: i64,
    pub table_id: i64,
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub reservation_datetime: DateTime<Utc>,
    pub end_datetime: Option<DateTime<Utc>>,
    pub persons: i32,
    pub notes: Option<String>,
    pub created_by: i64,
}

#[derive(Debug, Clone)]
pub struct CreateMergedReservationInput {
    pub branch_id: i64,
    pub table_ids: Vec<i64>,
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub reservation_datetime: DateTime<Utc>,
    pub end_datetime: Option<DateTime<Utc>>,
    pub persons: i32,
    pub notes: Option<String>,
    pub created_by: i64,
}

#[derive(Debug, Clone)]
pub struct CreateTableRequestInput {
    pub branch_id: i64,
    pub waiter_id: i64,
    pub capacity: i32,
    pub location: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, FromRow)]
struct ActiveTableOrderRow {
    id: i64,
    daily_order_number: Option<i32>,
    table_id: i64,
    status: String,
    amount: Decimal,
    items_count: i64,
}

#[derive(Debug, FromRow)]
struct UpcomingResRow {
    id: i64,
    table_id: i64,
    customer_name: String,
    reservation_datetime: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct LockedOrderStatusRow {
    id: i64,
    table_id: Option<i64>,
    status: String,
}

#[derive(Debug, FromRow)]
struct LockedTableRow {
    id: i64,
    status: String,
}

#[derive(Debug, FromRow)]
struct LockedReservationRow {
    id: i64,
    table_id: i64,
    status: String,
}

#[derive(Debug, FromRow)]
struct LockedTableRequestRow {
    id: i64,
    capacity: i32,
    location: Option<String>,
    status: String,
}

async fn hydrate_kds_tickets(
    conn: &mut PgConnection,
    headers: Vec<KdsOrderHeader>,
) -> Result<Vec<KdsTicket>, PosRepoError> {
    let mut out = Vec::with_capacity(headers.len());
    for header in headers {
        let mut items = sqlx::query_as::<_, KdsTicketItem>(
            "SELECT oi.id, oi.order_id, oi.product_id, p.name AS product_name,
                    COALESCE(pc.name_ar, pc.name, p.category, 'عام') AS category_name,
                    pv.size AS variant_size, oi.quantity, oi.notes, oi.status
             FROM order_items oi
             INNER JOIN products p ON p.id = oi.product_id
             LEFT JOIN product_categories pc ON pc.id = p.category_id
             LEFT JOIN product_variants pv ON pv.id = oi.product_variant_id
             WHERE oi.order_id = $1
             ORDER BY category_name ASC, oi.id ASC",
        )
        .bind(header.id)
        .fetch_all(&mut *conn)
        .await?;

        let item_ids: Vec<i64> = items.iter().map(|it| it.id).collect();
        let mut mod_map = load_modifiers_for_order_items_conn(conn, &item_ids).await?;
        for it in &mut items {
            it.modifiers = mod_map.remove(&it.id).unwrap_or_default();
        }

        out.push(KdsTicket {
            order: header,
            items,
        });
    }
    Ok(out)
}

pub async fn list_kds_queue(pool: &PgPool, branch_id: i64) -> Result<Vec<KdsTicket>, PosRepoError> {
    let workflow = get_workflow_settings(pool, Some(branch_id))
        .await
        .unwrap_or_default();
    if workflow.barista_workflow_mode == "ticket_only" {
        return Ok(Vec::new());
    }
    let auto_clear_mins = workflow.barista_auto_clear_minutes.max(0);
    let mut conn = pool.acquire().await?;

    let headers = sqlx::query_as::<_, KdsOrderHeader>(
        "SELECT o.id, o.daily_order_number, o.branch_id, o.table_id, t.number AS table_number,
                o.order_type, o.status, COALESCE(o.payment_status, 'unpaid') AS payment_status,
                o.driver_name, o.barista_dismissed_at,
                COALESCE(o.needs_kitchen_attention, FALSE) AS needs_kitchen_attention,
                o.notes, o.customer_name, o.created_at
         FROM orders o
         LEFT JOIN tables t ON t.id = o.table_id
         WHERE o.branch_id = $1
           AND o.deleted_at IS NULL
           AND COALESCE(o.requires_barista, TRUE) = TRUE
           AND o.barista_dismissed_at IS NULL
           AND o.status IN ('pending', 'preparing')
           AND NOT (
             o.order_type = 'takeaway'
             AND COALESCE(o.payment_status, 'unpaid') <> 'paid'
           )
           AND NOT (
             o.order_type = 'takeaway'
             AND COALESCE(o.payment_status, 'unpaid') = 'paid'
             AND $2 > 0
             AND o.created_at < NOW() - ($2 * INTERVAL '1 minute')
           )
         ORDER BY o.created_at ASC",
    )
    .bind(branch_id)
    .bind(auto_clear_mins)
    .fetch_all(&mut *conn)
    .await?;

    hydrate_kds_tickets(&mut conn, headers).await
}

pub async fn list_recent_dismissed_kds(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<KdsTicket>, PosRepoError> {
    let workflow = get_workflow_settings(pool, Some(branch_id))
        .await
        .unwrap_or_default();
    if workflow.barista_workflow_mode == "ticket_only" {
        return Ok(Vec::new());
    }
    let auto_clear_mins = workflow.barista_auto_clear_minutes.max(0);
    let mut conn = pool.acquire().await?;

    let headers = sqlx::query_as::<_, KdsOrderHeader>(
        "SELECT o.id, o.daily_order_number, o.branch_id, o.table_id, t.number AS table_number,
                o.order_type, o.status, COALESCE(o.payment_status, 'unpaid') AS payment_status,
                o.driver_name, o.barista_dismissed_at,
                COALESCE(o.needs_kitchen_attention, FALSE) AS needs_kitchen_attention,
                o.notes, o.customer_name, o.created_at
         FROM orders o
         LEFT JOIN tables t ON t.id = o.table_id
         WHERE o.branch_id = $1
           AND o.deleted_at IS NULL
           AND o.status <> 'cancelled'
           AND COALESCE(o.requires_barista, TRUE) = TRUE
           AND (
             (o.order_type = 'takeaway' AND COALESCE(o.payment_status, 'unpaid') = 'paid')
             OR (o.order_type IN ('delivery', 'dine_in') AND o.barista_dismissed_at IS NOT NULL)
           )
           AND (
             (o.barista_dismissed_at IS NOT NULL AND o.barista_dismissed_at >= NOW() - INTERVAL '60 minutes')
             OR (
               o.order_type = 'takeaway'
               AND o.barista_dismissed_at IS NULL
               AND $2 > 0
               AND o.created_at < NOW() - ($2 * INTERVAL '1 minute')
               AND o.created_at >= NOW() - INTERVAL '60 minutes'
             )
           )
         ORDER BY COALESCE(o.barista_dismissed_at, o.created_at) DESC
         LIMIT 50",
    )
    .bind(branch_id)
    .bind(auto_clear_mins)
    .fetch_all(&mut *conn)
    .await?;

    hydrate_kds_tickets(&mut conn, headers).await
}

pub async fn get_kds_ticket_by_order_id(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
) -> Result<KdsTicket, PosRepoError> {
    let mut conn = pool.acquire().await?;

    let header = sqlx::query_as::<_, KdsOrderHeader>(
        "SELECT o.id, o.daily_order_number, o.branch_id, o.table_id, t.number AS table_number,
                o.order_type, o.status, COALESCE(o.payment_status, 'unpaid') AS payment_status,
                o.driver_name, o.barista_dismissed_at,
                COALESCE(o.needs_kitchen_attention, FALSE) AS needs_kitchen_attention,
                o.notes, o.customer_name, o.created_at
         FROM orders o
         LEFT JOIN tables t ON t.id = o.table_id
         WHERE o.id = $1 AND o.branch_id = $2 AND o.deleted_at IS NULL
         LIMIT 1",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    let mut tickets = hydrate_kds_tickets(&mut conn, vec![header]).await?;
    Ok(tickets.remove(0))
}

pub async fn list_branch_cashiers(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<BranchCashierSummary>, PosRepoError> {
    let rows = sqlx::query_as::<_, BranchCashierSummary>(
        "SELECT id, name, username
         FROM users
         WHERE branch_id = $1
           AND role = 'cashier'
           AND deleted_at IS NULL
         ORDER BY name ASC, id ASC",
    )
    .bind(branch_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct TransitionOrderStatusInput<'a> {
    pub branch_id: i64,
    pub order_id: i64,
    pub user_id: i64,
    pub next_status: OrderStatus,
    pub notes: Option<&'a str>,
    pub cashier_id: Option<i64>,
    pub release_table: bool,
}

pub async fn transition_order_status(
    pool: &PgPool,
    input: TransitionOrderStatusInput<'_>,
) -> Result<OrderDetail, PosRepoError> {
    let branch_id = input.branch_id;
    let order_id = input.order_id;
    let user_id = input.user_id;
    let next_status = input.next_status;
    let notes = input.notes;
    let cashier_id = input.cashier_id;
    let release_table = input.release_table;
    if next_status == OrderStatus::Completed {
        return Err(PosRepoError::Validation(
            "استخدم مسار تحصيل الفاتورة لإكمال الطلب".to_string(),
        ));
    }
    if next_status == OrderStatus::Cancelled {
        return Err(PosRepoError::Validation(
            "استخدم مسار إلغاء الطلب لاسترجاع المخزون".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, LockedOrderStatusRow>(
        "SELECT id, table_id, status
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    let current = parse_order_status(&locked.status)
        .ok_or_else(|| PosRepoError::InvalidTransition("حالة الطلب غير معروفة".to_string()))?;

    if !current.can_transition_to(next_status) {
        return Err(PosRepoError::InvalidTransition(format!(
            "لا يمكن نقل الطلب من '{}' إلى '{}'",
            current.as_str(),
            next_status.as_str()
        )));
    }

    let next_str = next_status.as_str();
    if next_status == OrderStatus::Delivered {
        sqlx::query(
            "UPDATE orders
             SET status = $1,
                 delivered_at = NOW(),
                 barista_dismissed_at = COALESCE(barista_dismissed_at, NOW()),
                 needs_kitchen_attention = FALSE,
                 cashier_id = COALESCE($2, cashier_id),
                 updated_at = NOW()
             WHERE id = $3",
        )
        .bind(next_str)
        .bind(cashier_id)
        .bind(locked.id)
        .execute(&mut *tx)
        .await?;

        if release_table {
            if let Some(tid) = locked.table_id {
                let other_kitchen_orders: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*)
                     FROM orders
                     WHERE table_id = $1
                       AND id <> $2
                       AND deleted_at IS NULL
                       AND status IN ('pending', 'preparing', 'ready')",
                )
                .bind(tid)
                .bind(locked.id)
                .fetch_one(&mut *tx)
                .await?;

                if other_kitchen_orders == 0 {
                    sqlx::query(
                        "UPDATE tables
                         SET status = 'available'
                         WHERE id = $1 AND status = 'occupied'",
                    )
                    .bind(tid)
                    .execute(&mut *tx)
                    .await?;
                }
            }
        }
    } else {
        sqlx::query(
            "UPDATE orders
             SET status = $1,
                 barista_dismissed_at = CASE
                     WHEN $1 IN ('ready', 'delivered', 'completed', 'cancelled')
                         THEN COALESCE(barista_dismissed_at, NOW())
                     ELSE barista_dismissed_at
                 END,
                 needs_kitchen_attention = CASE
                     WHEN $1 IN ('ready', 'delivered', 'completed', 'cancelled') THEN FALSE
                     ELSE needs_kitchen_attention
                 END,
                 updated_at = NOW()
             WHERE id = $2",
        )
        .bind(next_str)
        .bind(locked.id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE order_items SET status = $1 WHERE order_id = $2")
        .bind(next_str)
        .bind(locked.id)
        .execute(&mut *tx)
        .await?;

    let log_note = notes.unwrap_or(match next_status {
        OrderStatus::Preparing => "بدأ التحضير في المطبخ",
        OrderStatus::Ready => "الطلب جاهز للتسليم",
        OrderStatus::OutForDelivery => "خرج الطلب مع الطيّار للتوصيل",
        OrderStatus::Delivered => "تم تسليم الطلب وإرسال الفاتورة للكاشير",
        _ => "تحديث حالة الطلب",
    });

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(locked.id)
    .bind(user_id)
    .bind(current.as_str())
    .bind(next_str)
    .bind(log_note)
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok(detail)
}

pub async fn list_floor_tables(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<FloorTableSummary>, PosRepoError> {
    let mut conn = pool.acquire().await?;

    let tables = sqlx::query_as::<_, PosTable>(
        "SELECT id, number, status, location, capacity
         FROM tables
         WHERE branch_id = $1
         ORDER BY number ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let active_orders = sqlx::query_as::<_, ActiveTableOrderRow>(
        "SELECT o.id, o.daily_order_number, o.table_id, o.status, o.amount,
                COALESCE(SUM(oi.quantity), 0)::BIGINT AS items_count
         FROM orders o
         INNER JOIN tables t ON t.id = o.table_id
         LEFT JOIN order_items oi ON oi.order_id = o.id
         WHERE o.branch_id = $1
           AND o.table_id IS NOT NULL
           AND o.deleted_at IS NULL
           AND (
             o.status IN ('pending', 'preparing', 'ready')
             OR (o.status = 'delivered' AND t.status = 'occupied')
           )
         GROUP BY o.id
         ORDER BY o.created_at DESC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let upcoming_res = sqlx::query_as::<_, UpcomingResRow>(
        "SELECT id, table_id, customer_name, reservation_datetime
         FROM table_reservations
         WHERE branch_id = $1 AND status IN ('pending', 'confirmed')
         ORDER BY reservation_datetime ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut out = Vec::with_capacity(tables.len());
    for tb in tables {
        let ord = active_orders.iter().find(|o| o.table_id == tb.id);
        let res = upcoming_res.iter().find(|r| r.table_id == tb.id);

        out.push(FloorTableSummary {
            active_order_id: ord.map(|o| o.id),
            active_order_number: ord.and_then(|o| o.daily_order_number),
            active_order_status: ord.map(|o| o.status.clone()),
            active_order_amount: ord.map(|o| o.amount),
            active_items_count: ord.map(|o| o.items_count).unwrap_or(0),
            next_reservation_id: res.map(|r| r.id),
            next_reservation_customer: res.map(|r| r.customer_name.clone()),
            next_reservation_time: res.map(|r| r.reservation_datetime),
            table: tb,
        });
    }

    Ok(out)
}

pub async fn update_table_status(
    pool: &PgPool,
    branch_id: i64,
    table_id: i64,
    next_status: TableStatus,
) -> Result<PosTable, PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, LockedTableRow>(
        "SELECT id, status
         FROM tables
         WHERE id = $1 AND branch_id = $2
         FOR UPDATE",
    )
    .bind(table_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطاولة غير موجودة في هذا الفرع".to_string()))?;

    if next_status == TableStatus::Available {
        let active_orders: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)
             FROM orders
             WHERE table_id = $1
               AND deleted_at IS NULL
               AND status IN ('pending', 'preparing', 'ready')",
        )
        .bind(locked.id)
        .fetch_one(&mut *tx)
        .await?;

        if active_orders > 0 {
            return Err(PosRepoError::Conflict(
                "لا يمكن تحرير الطاولة لوجود طلب قيد التحضير عليها؛ سلّم الطلب للكاشير أولاً"
                    .to_string(),
            ));
        }
    }

    let updated = sqlx::query_as::<_, PosTable>(
        "UPDATE tables
         SET status = $1
         WHERE id = $2
         RETURNING id, number, status, location, capacity",
    )
    .bind(next_status.as_str())
    .bind(locked.id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(updated)
}

async fn load_reservation_row_conn(
    conn: &mut PgConnection,
    reservation_id: i64,
) -> Result<TableReservationRow, PosRepoError> {
    sqlx::query_as::<_, TableReservationRow>(
        "SELECT r.id, r.table_id, t.number AS table_number, r.branch_id,
                r.customer_name, r.customer_phone, r.reservation_datetime,
                r.end_datetime, r.persons, r.status, r.notes, r.created_by, r.created_at
         FROM table_reservations r
         INNER JOIN tables t ON t.id = r.table_id
         WHERE r.id = $1
         LIMIT 1",
    )
    .bind(reservation_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الحجز غير موجود".to_string()))
}

pub async fn list_reservations(
    pool: &PgPool,
    branch_id: i64,
    active_only: bool,
) -> Result<Vec<TableReservationRow>, PosRepoError> {
    let rows = sqlx::query_as::<_, TableReservationRow>(
        "SELECT r.id, r.table_id, t.number AS table_number, r.branch_id,
                r.customer_name, r.customer_phone, r.reservation_datetime,
                r.end_datetime, r.persons, r.status, r.notes, r.created_by, r.created_at
         FROM table_reservations r
         INNER JOIN tables t ON t.id = r.table_id
         WHERE r.branch_id = $1
           AND ($2 = FALSE OR r.status IN ('pending', 'confirmed'))
         ORDER BY
           CASE WHEN $2 THEN r.reservation_datetime END ASC,
           r.reservation_datetime DESC
         LIMIT 100",
    )
    .bind(branch_id)
    .bind(active_only)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

async fn ensure_table_reservable_conn(
    tx: &mut PgConnection,
    table: &LockedTableRow,
) -> Result<(), PosRepoError> {
    if table.status == TableStatus::Occupied.as_str() {
        return Err(PosRepoError::Conflict(
            "لا يمكن حجز طاولة مشغولة حالياً".to_string(),
        ));
    }
    if table.status == TableStatus::Reserved.as_str() {
        return Err(PosRepoError::Conflict(
            "هذه الطاولة محجوزة بالفعل".to_string(),
        ));
    }
    let active_orders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM orders
         WHERE table_id = $1
           AND deleted_at IS NULL
           AND status IN ('pending', 'preparing', 'ready')",
    )
    .bind(table.id)
    .fetch_one(&mut *tx)
    .await?;
    if active_orders > 0 {
        return Err(PosRepoError::Conflict(
            "لا يمكن حجز الطاولة لوجود طلب مفتوح عليها".to_string(),
        ));
    }
    Ok(())
}

pub async fn create_reservation(
    pool: &PgPool,
    input: CreateReservationInput,
) -> Result<TableReservationRow, PosRepoError> {
    if input.customer_name.trim().is_empty() {
        return Err(PosRepoError::Validation(
            "اسم العميل مطلوب للحجز".to_string(),
        ));
    }
    if input.persons <= 0 {
        return Err(PosRepoError::Validation(
            "عدد الأشخاص يجب أن يكون أكبر من صفر".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;

    let table = sqlx::query_as::<_, LockedTableRow>(
        "SELECT id, status
         FROM tables
         WHERE id = $1 AND branch_id = $2
         FOR UPDATE",
    )
    .bind(input.table_id)
    .bind(input.branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطاولة غير موجودة في هذا الفرع".to_string()))?;

    ensure_table_reservable_conn(&mut tx, &table).await?;

    let res_id: i64 = sqlx::query_scalar(
        "INSERT INTO table_reservations
         (table_id, branch_id, customer_name, customer_phone, reservation_datetime, end_datetime, persons, status, notes, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'confirmed', $8, $9)
         RETURNING id",
    )
    .bind(table.id)
    .bind(input.branch_id)
    .bind(input.customer_name.trim())
    .bind(input.customer_phone.as_deref())
    .bind(input.reservation_datetime)
    .bind(input.end_datetime)
    .bind(input.persons)
    .bind(input.notes.as_deref())
    .bind(input.created_by)
    .fetch_one(&mut *tx)
    .await?;

    if table.status == TableStatus::Available.as_str() {
        sqlx::query("UPDATE tables SET status = 'reserved' WHERE id = $1")
            .bind(table.id)
            .execute(&mut *tx)
            .await?;
    }

    let row = load_reservation_row_conn(&mut tx, res_id).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn create_merged_reservations(
    pool: &PgPool,
    input: CreateMergedReservationInput,
) -> Result<Vec<TableReservationRow>, PosRepoError> {
    if input.customer_name.trim().is_empty() {
        return Err(PosRepoError::Validation(
            "اسم العميل مطلوب للحجز المجمع".to_string(),
        ));
    }
    if input.persons <= 0 {
        return Err(PosRepoError::Validation(
            "عدد الأشخاص يجب أن يكون أكبر من صفر".to_string(),
        ));
    }

    let mut unique_tables = Vec::new();
    for tid in input.table_ids {
        if tid > 0 && !unique_tables.contains(&tid) {
            unique_tables.push(tid);
        }
    }
    // Canonical ascending table_id order prevents AB/BA deadlocks on overlapping merges.
    unique_tables.sort_unstable();
    unique_tables.dedup();
    if unique_tables.len() < 2 {
        return Err(PosRepoError::Validation(
            "يرجى اختيار طاولتين على الأقل للحجز المجمع".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let mut created_rows = Vec::with_capacity(unique_tables.len());
    let base_note = input.notes.as_deref().map(str::trim).unwrap_or("");
    let merged_note = if base_note.is_empty() {
        format!(
            "حجز طاولات مجمعة ({} طاولات) للعميل: {}",
            unique_tables.len(),
            input.customer_name.trim()
        )
    } else {
        format!(
            "{base_note} | حجز طاولات مجمعة ({} طاولات)",
            unique_tables.len()
        )
    };

    for tid in unique_tables {
        let table = sqlx::query_as::<_, LockedTableRow>(
            "SELECT id, status
             FROM tables
             WHERE id = $1 AND branch_id = $2
             FOR UPDATE",
        )
        .bind(tid)
        .bind(input.branch_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| {
            PosRepoError::NotFound("إحدى الطاولات المحددة غير موجودة في هذا الفرع".to_string())
        })?;

        ensure_table_reservable_conn(&mut tx, &table).await?;

        let res_id: i64 = sqlx::query_scalar(
            "INSERT INTO table_reservations
             (table_id, branch_id, customer_name, customer_phone, reservation_datetime, end_datetime, persons, status, notes, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'confirmed', $8, $9)
             RETURNING id",
        )
        .bind(table.id)
        .bind(input.branch_id)
        .bind(input.customer_name.trim())
        .bind(input.customer_phone.as_deref())
        .bind(input.reservation_datetime)
        .bind(input.end_datetime)
        .bind(input.persons)
        .bind(&merged_note)
        .bind(input.created_by)
        .fetch_one(&mut *tx)
        .await?;

        if table.status == TableStatus::Available.as_str() {
            sqlx::query("UPDATE tables SET status = 'reserved' WHERE id = $1")
                .bind(table.id)
                .execute(&mut *tx)
                .await?;
        }

        created_rows.push(load_reservation_row_conn(&mut tx, res_id).await?);
    }

    tx.commit().await?;
    Ok(created_rows)
}

pub async fn update_order_item_status(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    item_id: i64,
    next_status: OrderStatus,
) -> Result<KdsTicket, PosRepoError> {
    if !matches!(
        next_status,
        OrderStatus::Pending | OrderStatus::Preparing | OrderStatus::Ready
    ) {
        return Err(PosRepoError::Validation(
            "حالة عنصر المطبخ يجب أن تكون pending أو preparing أو ready".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let order_exists: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM orders WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if order_exists.is_none() {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    }

    let updated: Option<i64> = sqlx::query_scalar(
        "UPDATE order_items
         SET status = $1
         WHERE id = $2 AND order_id = $3
         RETURNING id",
    )
    .bind(next_status.as_str())
    .bind(item_id)
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?;

    if updated.is_none() {
        return Err(PosRepoError::NotFound(
            "الصنف غير موجود في هذا الطلب".to_string(),
        ));
    }

    tx.commit().await?;
    get_kds_ticket_by_order_id(pool, branch_id, order_id).await
}

pub async fn update_reservation_status(
    pool: &PgPool,
    branch_id: i64,
    reservation_id: i64,
    next_status: ReservationStatus,
) -> Result<TableReservationRow, PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, LockedReservationRow>(
        "SELECT id, table_id, status
         FROM table_reservations
         WHERE id = $1 AND branch_id = $2
         FOR UPDATE",
    )
    .bind(reservation_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الحجز غير موجود في هذا الفرع".to_string()))?;

    if locked.status == ReservationStatus::Cancelled.as_str() {
        return Err(PosRepoError::Conflict(
            "تم إلغاء هذا الحجز مسبقاً".to_string(),
        ));
    }

    sqlx::query("UPDATE table_reservations SET status = $1, updated_at = NOW() WHERE id = $2")
        .bind(next_status.as_str())
        .bind(locked.id)
        .execute(&mut *tx)
        .await?;

    match next_status {
        ReservationStatus::Completed => {
            sqlx::query("UPDATE tables SET status = 'occupied' WHERE id = $1")
                .bind(locked.table_id)
                .execute(&mut *tx)
                .await?;
        }
        ReservationStatus::Cancelled => {
            let other_res: i64 = sqlx::query_scalar(
                "SELECT COUNT(*)
                 FROM table_reservations
                 WHERE table_id = $1 AND id <> $2 AND status IN ('pending', 'confirmed')",
            )
            .bind(locked.table_id)
            .bind(locked.id)
            .fetch_one(&mut *tx)
            .await?;

            if other_res == 0 {
                sqlx::query(
                    "UPDATE tables SET status = 'available' WHERE id = $1 AND status = 'reserved'",
                )
                .bind(locked.table_id)
                .execute(&mut *tx)
                .await?;
            }
        }
        _ => {}
    }

    let row = load_reservation_row_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok(row)
}

async fn load_table_request_row_conn(
    conn: &mut PgConnection,
    request_id: i64,
) -> Result<TableRequestRow, PosRepoError> {
    sqlx::query_as::<_, TableRequestRow>(
        "SELECT tr.id, tr.branch_id, tr.waiter_id, u.name AS waiter_name,
                tr.capacity, tr.location, tr.notes, tr.status, tr.manager_id,
                tr.response_notes, tr.created_at, tr.updated_at
         FROM table_requests tr
         INNER JOIN users u ON u.id = tr.waiter_id
         WHERE tr.id = $1
         LIMIT 1",
    )
    .bind(request_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("طلب الطاولة غير موجود".to_string()))
}

pub async fn list_table_requests(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<TableRequestRow>, PosRepoError> {
    let rows = sqlx::query_as::<_, TableRequestRow>(
        "SELECT tr.id, tr.branch_id, tr.waiter_id, u.name AS waiter_name,
                tr.capacity, tr.location, tr.notes, tr.status, tr.manager_id,
                tr.response_notes, tr.created_at, tr.updated_at
         FROM table_requests tr
         INNER JOIN users u ON u.id = tr.waiter_id
         WHERE tr.branch_id = $1
         ORDER BY tr.created_at DESC
         LIMIT 50",
    )
    .bind(branch_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn create_table_request(
    pool: &PgPool,
    input: CreateTableRequestInput,
) -> Result<TableRequestRow, PosRepoError> {
    if input.capacity <= 0 {
        return Err(PosRepoError::Validation(
            "سعة الطاولة يجب أن تكون أكبر من صفر".to_string(),
        ));
    }

    let mut conn = pool.acquire().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO table_requests (branch_id, waiter_id, capacity, location, notes, status)
         VALUES ($1, $2, $3, $4, $5, 'pending')
         RETURNING id",
    )
    .bind(input.branch_id)
    .bind(input.waiter_id)
    .bind(input.capacity)
    .bind(input.location.as_deref())
    .bind(input.notes.as_deref())
    .fetch_one(&mut *conn)
    .await?;

    load_table_request_row_conn(&mut conn, id).await
}

pub async fn respond_table_request(
    pool: &PgPool,
    branch_id: i64,
    request_id: i64,
    manager_id: i64,
    approve: bool,
    response_notes: Option<&str>,
) -> Result<TableRequestDecision, PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, LockedTableRequestRow>(
        "SELECT id, capacity, location, status
         FROM table_requests
         WHERE id = $1 AND branch_id = $2
         FOR UPDATE",
    )
    .bind(request_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("طلب الطاولة غير موجود في هذا الفرع".to_string()))?;

    if locked.status != "pending" {
        return Err(PosRepoError::Conflict(
            "تم البت في هذا الطلب مسبقاً".to_string(),
        ));
    }

    let new_status = if approve { "approved" } else { "rejected" };
    sqlx::query(
        "UPDATE table_requests
         SET status = $1, manager_id = $2, response_notes = $3, updated_at = NOW()
         WHERE id = $4",
    )
    .bind(new_status)
    .bind(manager_id)
    .bind(response_notes)
    .bind(locked.id)
    .execute(&mut *tx)
    .await?;

    let created_table = if approve {
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(branch_id)
            .execute(&mut *tx)
            .await?;

        let next_num: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(number), 0) + 1 FROM tables WHERE branch_id = $1",
        )
        .bind(branch_id)
        .fetch_one(&mut *tx)
        .await?;

        let loc = locked
            .location
            .unwrap_or_else(|| "الصالة الرئيسية".to_string());

        let tb = sqlx::query_as::<_, PosTable>(
            "INSERT INTO tables (branch_id, number, status, location, capacity)
             VALUES ($1, $2, 'available', $3, $4)
             RETURNING id, number, status, location, capacity",
        )
        .bind(branch_id)
        .bind(next_num)
        .bind(loc)
        .bind(locked.capacity)
        .fetch_one(&mut *tx)
        .await?;

        Some(tb)
    } else {
        None
    };

    let req_row = load_table_request_row_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok(TableRequestDecision {
        request: req_row,
        created_table,
    })
}

async fn dismiss_barista_takeaway_conn(
    tx: &mut PgConnection,
    order_id: i64,
    user_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let locked: Option<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, status, order_type, COALESCE(payment_status, 'unpaid')
         FROM orders
         WHERE id = $1 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((oid, current_status, order_type, pay_status)) = locked else {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    };

    let is_paid_takeaway = order_type == "takeaway" && pay_status == "paid";
    let is_delivery = order_type == "delivery";
    let is_dine_in = order_type == "dine_in";

    if !is_paid_takeaway && !is_delivery && !is_dine_in {
        return Err(PosRepoError::Forbidden(
            "يمكن للباريستا إخفاء طلبات الصالة والتيك أواي المدفوعة والتوصيل فقط".to_string(),
        ));
    }

    if current_status == OrderStatus::Cancelled.as_str() {
        return Err(PosRepoError::InvalidTransition(
            "لا يمكن إخفاء طلب ملغي".to_string(),
        ));
    }

    if is_paid_takeaway {
        sqlx::query(
            "UPDATE orders
             SET status = 'completed',
                 barista_dismissed_at = NOW(),
                 needs_kitchen_attention = FALSE,
                 completed_at = COALESCE(completed_at, NOW()),
                 updated_at = NOW()
             WHERE id = $1",
        )
        .bind(oid)
        .execute(&mut *tx)
        .await?;

        sqlx::query("UPDATE order_items SET status = 'completed' WHERE order_id = $1")
            .bind(oid)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
             VALUES ($1, $2, $3, 'completed', 'تم تسليم طلب التيك أواي المدفوع من شاشة الباريستا')",
        )
        .bind(oid)
        .bind(user_id)
        .bind(&current_status)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE orders
             SET barista_dismissed_at = NOW(),
                 needs_kitchen_attention = FALSE,
                 status = CASE
                     WHEN status IN ('pending', 'preparing') THEN 'ready'
                     ELSE status
                 END,
                 updated_at = NOW()
             WHERE id = $1",
        )
        .bind(oid)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE order_items
             SET status = 'ready'
             WHERE order_id = $1 AND status IN ('pending', 'preparing')",
        )
        .bind(oid)
        .execute(&mut *tx)
        .await?;

        let note_msg = if is_dine_in {
            "تم إنهاء تحضير طلب الصالة وإخفاؤه من شاشة الباريستا (يبقى مفتوحاً لدى الكاشير والصالة)"
        } else {
            "تم إنهاء تحضير طلب التوصيل وإخفاؤه من شاشة الباريستا (يبقى مفتوحاً لدى الكاشير)"
        };
        sqlx::query(
            "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
             VALUES ($1, $2, $3, 'ready', $4)",
        )
        .bind(oid)
        .bind(user_id)
        .bind(&current_status)
        .bind(note_msg)
        .execute(&mut *tx)
        .await?;
    }

    load_order_detail_conn(&mut *tx, oid).await
}

pub async fn dismiss_barista_takeaway(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    user_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;
    let belongs: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM orders WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    if belongs.is_none() {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    }

    let detail = dismiss_barista_takeaway_conn(&mut tx, order_id, user_id).await?;
    tx.commit().await?;
    Ok(detail)
}

pub async fn bump_barista_takeaway_by_number(
    pool: &PgPool,
    branch_id: i64,
    daily_order_number: i32,
    user_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    if daily_order_number <= 0 {
        return Err(PosRepoError::Validation(
            "رقم الطلب يجب أن يكون أكبر من صفر".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let candidate_id: Option<i64> = sqlx::query_scalar(
        "SELECT id
         FROM orders
         WHERE branch_id = $1
           AND daily_order_number = $2
           AND deleted_at IS NULL
           AND (
             (order_type = 'takeaway' AND COALESCE(payment_status, 'unpaid') = 'paid')
             OR order_type IN ('delivery', 'dine_in')
           )
           AND barista_dismissed_at IS NULL
           AND status IN ('pending', 'preparing')
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(branch_id)
    .bind(daily_order_number)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(oid) = candidate_id else {
        return Err(PosRepoError::NotFound(format!(
            "لا يوجد طلب نشط للباريستا برقم #{daily_order_number}"
        )));
    };

    let detail = dismiss_barista_takeaway_conn(&mut tx, oid, user_id).await?;
    tx.commit().await?;
    Ok(detail)
}

#[derive(Debug, FromRow)]
struct UndoKdsLockedRow {
    id: i64,
    status: String,
    order_type: String,
    pay_status: String,
    barista_dismissed_at: Option<DateTime<Utc>>,
}

pub async fn undo_barista_takeaway(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    user_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;
    let locked = sqlx::query_as::<_, UndoKdsLockedRow>(
        "SELECT id, status, order_type, COALESCE(payment_status, 'unpaid') AS pay_status, barista_dismissed_at
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL AND status <> 'cancelled'
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    let is_paid_takeaway = locked.order_type == "takeaway" && locked.pay_status == "paid";
    let is_delivery = locked.order_type == "delivery";
    let is_dine_in = locked.order_type == "dine_in";

    if !is_paid_takeaway && !is_delivery && !is_dine_in {
        return Err(PosRepoError::Forbidden(
            "التراجع متاح فقط لطلبات الصالة والتيك أواي المدفوعة والتوصيل".to_string(),
        ));
    }

    if is_delivery
        && matches!(
            locked.status.as_str(),
            "out_for_delivery" | "delivered" | "completed"
        )
    {
        return Err(PosRepoError::Conflict(
            "لا يمكن إعادة طلب توصيل خرج مع الطيّار أو تم إغلاقه لدى الكاشير".to_string(),
        ));
    }
    if is_dine_in && locked.status == "completed" {
        return Err(PosRepoError::Conflict(
            "لا يمكن إعادة طلب صالة تم تحصيله وإغلاقه لدى الكاشير".to_string(),
        ));
    }

    if let Some(ts) = locked.barista_dismissed_at {
        if (Utc::now() - ts).num_minutes() > 60 {
            return Err(PosRepoError::Conflict(
                "انتهت مدة التراجع (الحد الأقصى 60 دقيقة)".to_string(),
            ));
        }
    }

    sqlx::query(
        "UPDATE orders
         SET status = 'pending',
             barista_dismissed_at = NULL,
             completed_at = CASE WHEN order_type = 'takeaway' THEN NULL ELSE completed_at END,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(locked.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE order_items SET status = 'pending' WHERE order_id = $1")
        .bind(locked.id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, 'pending', 'تراجع الباريستا عن إخفاء الطلب وإعادته للشاشة')",
    )
    .bind(locked.id)
    .bind(user_id)
    .bind(&locked.status)
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok(detail)
}
