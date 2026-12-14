use crate::owner_repo::default_stock_unit;
use crate::pos_repo::PosRepoError;
use cafe_domain::units::{is_valid_unit, normalize_unit, serialize_qty_number, units_compatible};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgPool};
use std::collections::{HashMap, HashSet};

fn default_true() -> bool {
    true
}

fn default_multiple() -> String {
    "multiple".to_string()
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ModifierOptionRow {
    pub id: i64,
    pub group_id: i64,
    pub name: String,
    pub price: Decimal,
    pub material_id: Option<i64>,
    pub material_name: Option<String>,
    pub material_unit: Option<String>,
    #[serde(serialize_with = "serialize_qty_number")]
    pub deduct_quantity: Decimal,
    pub deduct_unit: String,
    pub sort_order: i32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModifierGroupRow {
    pub id: i64,
    pub branch_id: Option<i64>,
    pub name: String,
    pub selection_mode: String,
    pub is_required: bool,
    pub max_selections: Option<i32>,
    pub sort_order: i32,
    pub is_active: bool,
    pub options: Vec<ModifierOptionRow>,
    pub category_ids: Vec<i64>,
    pub product_ids: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierOptionInput {
    pub id: Option<i64>,
    pub name: String,
    #[serde(default)]
    pub price: Decimal,
    pub material_id: Option<i64>,
    #[serde(default)]
    pub deduct_quantity: Decimal,
    #[serde(default = "default_stock_unit")]
    pub deduct_unit: String,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierGroupUpsertInput {
    pub name: String,
    #[serde(default = "default_multiple")]
    pub selection_mode: String,
    #[serde(default)]
    pub is_required: bool,
    pub max_selections: Option<i32>,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default = "default_true")]
    pub is_active: bool,
    #[serde(default)]
    pub options: Vec<ModifierOptionInput>,
    #[serde(default)]
    pub category_ids: Vec<i64>,
    #[serde(default)]
    pub product_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OrderItemModifierDetail {
    pub id: i64,
    pub order_item_id: i64,
    pub modifier_option_id: Option<i64>,
    pub group_name: String,
    pub modifier_name: String,
    pub price: Decimal,
}

#[derive(Debug, Clone, FromRow)]
struct ModifierGroupDbRow {
    id: i64,
    branch_id: Option<i64>,
    name: String,
    selection_mode: String,
    is_required: bool,
    max_selections: Option<i32>,
    sort_order: i32,
    is_active: bool,
}

#[derive(Debug, Clone, FromRow)]
struct GroupCategoryLink {
    modifier_group_id: i64,
    category_id: i64,
}

#[derive(Debug, Clone, FromRow)]
struct GroupProductLink {
    modifier_group_id: i64,
    product_id: i64,
}

struct NormalizedOption {
    id: Option<i64>,
    name: String,
    price: Decimal,
    material_id: Option<i64>,
    deduct_quantity: Decimal,
    deduct_unit: String,
    is_active: bool,
    sort_order: i32,
}

struct NormalizedGroup {
    name: String,
    selection_mode: String,
    is_required: bool,
    max_selections: Option<i32>,
    sort_order: i32,
    is_active: bool,
    options: Vec<NormalizedOption>,
    category_ids: Vec<i64>,
    product_ids: Vec<i64>,
}

async fn validate_and_normalize_group_conn(
    conn: &mut PgConnection,
    input: &ModifierGroupUpsertInput,
) -> Result<NormalizedGroup, PosRepoError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم مجموعة الإضافات مطلوب".to_string(),
        ));
    }

    let selection_mode = input.selection_mode.trim().to_lowercase();
    if selection_mode != "single" && selection_mode != "multiple" {
        return Err(PosRepoError::Validation(
            "نوع الاختيار يجب أن يكون 'single' أو 'multiple'".to_string(),
        ));
    }

    if let Some(max_sel) = input.max_selections {
        if max_sel <= 0 {
            return Err(PosRepoError::Validation(
                "الحد الأقصى للاختيارات يجب أن يكون أكبر من صفر".to_string(),
            ));
        }
    }

    let max_selections = if selection_mode == "single" {
        Some(1)
    } else {
        input.max_selections
    };

    if input.options.is_empty() {
        return Err(PosRepoError::Validation(
            "أضف خيار إضافة واحداً على الأقل للمجموعة".to_string(),
        ));
    }

    let mut normalized_options = Vec::with_capacity(input.options.len());
    for (idx, opt) in input.options.iter().enumerate() {
        let opt_name = opt.name.trim().to_string();
        if opt_name.is_empty() {
            return Err(PosRepoError::Validation(
                "اسم كل خيار إضافة مطلوب".to_string(),
            ));
        }
        if opt.price < Decimal::ZERO {
            return Err(PosRepoError::Validation(format!(
                "سعر الإضافة '{opt_name}' لا يمكن أن يكون سالباً"
            )));
        }
        if opt.deduct_quantity < Decimal::ZERO {
            return Err(PosRepoError::Validation(format!(
                "كمية خصم المخزون للإضافة '{opt_name}' لا يمكن أن تكون سالبة"
            )));
        }

        let mut clean_unit = if opt.deduct_unit.trim().is_empty() {
            "piece".to_string()
        } else {
            let u = opt.deduct_unit.trim();
            if !is_valid_unit(u) {
                return Err(PosRepoError::Validation(format!(
                    "وحدة القياس '{u}' للإضافة '{opt_name}' غير صالحة"
                )));
            }
            normalize_unit(u).to_string()
        };

        let mut material_id = opt.material_id.filter(|id| *id > 0);
        let deduct_qty = if material_id.is_some() {
            opt.deduct_quantity.round_dp(3)
        } else {
            material_id = None;
            Decimal::ZERO
        };

        if let Some(mid) = material_id {
            let mat_unit: Option<String> =
                sqlx::query_scalar("SELECT unit FROM inventory_materials WHERE id = $1 LIMIT 1")
                    .bind(mid)
                    .fetch_optional(&mut *conn)
                    .await?;

            let Some(m_unit) = mat_unit else {
                return Err(PosRepoError::NotFound(
                    "المادة الخام المرتبطة بالإضافة غير موجودة".to_string(),
                ));
            };

            if opt.deduct_unit.trim().is_empty() {
                clean_unit = m_unit.clone();
            }
            if deduct_qty > Decimal::ZERO && !units_compatible(&clean_unit, &m_unit) {
                return Err(PosRepoError::Validation(format!(
                    "وحدة الخصم ({clean_unit}) للإضافة '{opt_name}' غير متوافقة مع وحدة المادة الخام ({m_unit})"
                )));
            }
        }

        normalized_options.push(NormalizedOption {
            id: opt.id.filter(|id| *id > 0),
            name: opt_name,
            price: opt.price.round_dp(2),
            material_id,
            deduct_quantity: deduct_qty,
            deduct_unit: clean_unit,
            is_active: opt.is_active,
            sort_order: idx as i32,
        });
    }

    let mut cat_seen = HashSet::new();
    let category_ids: Vec<i64> = input
        .category_ids
        .iter()
        .copied()
        .filter(|id| *id > 0 && cat_seen.insert(*id))
        .collect();

    let mut prod_seen = HashSet::new();
    let product_ids: Vec<i64> = input
        .product_ids
        .iter()
        .copied()
        .filter(|id| *id > 0 && prod_seen.insert(*id))
        .collect();

    Ok(NormalizedGroup {
        name,
        selection_mode,
        is_required: input.is_required,
        max_selections,
        sort_order: input.sort_order,
        is_active: input.is_active,
        options: normalized_options,
        category_ids,
        product_ids,
    })
}

pub async fn load_modifier_groups_conn(
    conn: &mut PgConnection,
    branch_id: Option<i64>,
    include_inactive: bool,
) -> Result<Vec<ModifierGroupRow>, PosRepoError> {
    let groups = sqlx::query_as::<_, ModifierGroupDbRow>(
        "SELECT id, branch_id, name, selection_mode, is_required, max_selections, sort_order, is_active
         FROM modifier_groups
         WHERE ($1::BIGINT IS NULL OR branch_id IS NULL OR branch_id = $1)
           AND ($2::BOOLEAN OR is_active = TRUE)
         ORDER BY sort_order ASC, id ASC",
    )
    .bind(branch_id)
    .bind(include_inactive)
    .fetch_all(&mut *conn)
    .await?;

    if groups.is_empty() {
        return Ok(Vec::new());
    }

    let group_ids: Vec<i64> = groups.iter().map(|g| g.id).collect();
    let options = sqlx::query_as::<_, ModifierOptionRow>(
        "SELECT mo.id,
                mo.group_id,
                mo.name,
                mo.price,
                mo.material_id,
                m.name AS material_name,
                m.unit AS material_unit,
                mo.deduct_quantity,
                mo.deduct_unit,
                mo.sort_order,
                mo.is_active
         FROM modifier_options mo
         LEFT JOIN inventory_materials m ON m.id = mo.material_id
         WHERE mo.group_id = ANY($1)
           AND ($2::BOOLEAN OR mo.is_active = TRUE)
         ORDER BY mo.sort_order ASC, mo.id ASC",
    )
    .bind(&group_ids)
    .bind(include_inactive)
    .fetch_all(&mut *conn)
    .await?;

    let cat_links = sqlx::query_as::<_, GroupCategoryLink>(
        "SELECT modifier_group_id, category_id
         FROM category_modifier_groups
         WHERE modifier_group_id = ANY($1)
         ORDER BY category_id ASC",
    )
    .bind(&group_ids)
    .fetch_all(&mut *conn)
    .await?;

    let prod_links = sqlx::query_as::<_, GroupProductLink>(
        "SELECT modifier_group_id, product_id
         FROM product_modifier_groups
         WHERE modifier_group_id = ANY($1)
         ORDER BY product_id ASC",
    )
    .bind(&group_ids)
    .fetch_all(&mut *conn)
    .await?;

    let mut opts_by_group: HashMap<i64, Vec<ModifierOptionRow>> = HashMap::new();
    for opt in options {
        opts_by_group.entry(opt.group_id).or_default().push(opt);
    }

    let mut cats_by_group: HashMap<i64, Vec<i64>> = HashMap::new();
    for link in cat_links {
        cats_by_group
            .entry(link.modifier_group_id)
            .or_default()
            .push(link.category_id);
    }

    let mut prods_by_group: HashMap<i64, Vec<i64>> = HashMap::new();
    for link in prod_links {
        prods_by_group
            .entry(link.modifier_group_id)
            .or_default()
            .push(link.product_id);
    }

    Ok(groups
        .into_iter()
        .map(|g| ModifierGroupRow {
            id: g.id,
            branch_id: g.branch_id,
            name: g.name,
            selection_mode: g.selection_mode,
            is_required: g.is_required,
            max_selections: g.max_selections,
            sort_order: g.sort_order,
            is_active: g.is_active,
            options: opts_by_group.remove(&g.id).unwrap_or_default(),
            category_ids: cats_by_group.remove(&g.id).unwrap_or_default(),
            product_ids: prods_by_group.remove(&g.id).unwrap_or_default(),
        })
        .collect())
}

async fn load_single_modifier_group_conn(
    conn: &mut PgConnection,
    group_id: i64,
) -> Result<ModifierGroupRow, PosRepoError> {
    let g = sqlx::query_as::<_, ModifierGroupDbRow>(
        "SELECT id, branch_id, name, selection_mode, is_required, max_selections, sort_order, is_active
         FROM modifier_groups WHERE id = $1 LIMIT 1",
    )
    .bind(group_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("مجموعة الإضافات غير موجودة".to_string()))?;

    let options = sqlx::query_as::<_, ModifierOptionRow>(
        "SELECT mo.id,
                mo.group_id,
                mo.name,
                mo.price,
                mo.material_id,
                m.name AS material_name,
                m.unit AS material_unit,
                mo.deduct_quantity,
                mo.deduct_unit,
                mo.sort_order,
                mo.is_active
         FROM modifier_options mo
         LEFT JOIN inventory_materials m ON m.id = mo.material_id
         WHERE mo.group_id = $1
         ORDER BY mo.sort_order ASC, mo.id ASC",
    )
    .bind(group_id)
    .fetch_all(&mut *conn)
    .await?;

    let category_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT category_id FROM category_modifier_groups WHERE modifier_group_id = $1 ORDER BY category_id ASC",
    )
    .bind(group_id)
    .fetch_all(&mut *conn)
    .await?;

    let product_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT product_id FROM product_modifier_groups WHERE modifier_group_id = $1 ORDER BY product_id ASC",
    )
    .bind(group_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(ModifierGroupRow {
        id: g.id,
        branch_id: g.branch_id,
        name: g.name,
        selection_mode: g.selection_mode,
        is_required: g.is_required,
        max_selections: g.max_selections,
        sort_order: g.sort_order,
        is_active: g.is_active,
        options,
        category_ids,
        product_ids,
    })
}

async fn sync_group_links_conn(
    conn: &mut PgConnection,
    group_id: i64,
    category_ids: &[i64],
    product_ids: &[i64],
) -> Result<(), PosRepoError> {
    sqlx::query("DELETE FROM category_modifier_groups WHERE modifier_group_id = $1")
        .bind(group_id)
        .execute(&mut *conn)
        .await?;

    for &cid in category_ids {
        sqlx::query(
            "INSERT INTO category_modifier_groups (category_id, modifier_group_id)
             SELECT id, $2 FROM product_categories WHERE id = $1
             ON CONFLICT (category_id, modifier_group_id) DO NOTHING",
        )
        .bind(cid)
        .bind(group_id)
        .execute(&mut *conn)
        .await?;
    }

    sqlx::query("DELETE FROM product_modifier_groups WHERE modifier_group_id = $1")
        .bind(group_id)
        .execute(&mut *conn)
        .await?;

    for &pid in product_ids {
        sqlx::query(
            "INSERT INTO product_modifier_groups (product_id, modifier_group_id)
             SELECT id, $2 FROM products WHERE id = $1
             ON CONFLICT (product_id, modifier_group_id) DO NOTHING",
        )
        .bind(pid)
        .bind(group_id)
        .execute(&mut *conn)
        .await?;
    }

    Ok(())
}

pub async fn list_modifier_groups(
    pool: &PgPool,
    branch_id: Option<i64>,
    include_inactive: bool,
) -> Result<Vec<ModifierGroupRow>, PosRepoError> {
    let mut conn = pool.acquire().await?;
    load_modifier_groups_conn(&mut conn, branch_id, include_inactive).await
}

pub async fn create_modifier_group(
    pool: &PgPool,
    scope_branch_id: Option<i64>,
    input: ModifierGroupUpsertInput,
) -> Result<ModifierGroupRow, PosRepoError> {
    let mut tx = pool.begin().await?;
    let norm = validate_and_normalize_group_conn(&mut tx, &input).await?;

    let group_id: i64 = sqlx::query_scalar(
        "INSERT INTO modifier_groups
         (branch_id, name, selection_mode, is_required, max_selections, sort_order, is_active)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(scope_branch_id)
    .bind(&norm.name)
    .bind(&norm.selection_mode)
    .bind(norm.is_required)
    .bind(norm.max_selections)
    .bind(norm.sort_order)
    .bind(norm.is_active)
    .fetch_one(&mut *tx)
    .await?;

    for opt in &norm.options {
        sqlx::query(
            "INSERT INTO modifier_options
             (group_id, name, price, material_id, deduct_quantity, deduct_unit, sort_order, is_active)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(group_id)
        .bind(&opt.name)
        .bind(opt.price)
        .bind(opt.material_id)
        .bind(opt.deduct_quantity)
        .bind(&opt.deduct_unit)
        .bind(opt.sort_order)
        .bind(opt.is_active)
        .execute(&mut *tx)
        .await?;
    }

    sync_group_links_conn(&mut tx, group_id, &norm.category_ids, &norm.product_ids).await?;
    let created = load_single_modifier_group_conn(&mut tx, group_id).await?;
    tx.commit().await?;
    Ok(created)
}

pub async fn update_modifier_group(
    pool: &PgPool,
    scope_branch_id: Option<i64>,
    group_id: i64,
    input: ModifierGroupUpsertInput,
) -> Result<ModifierGroupRow, PosRepoError> {
    let mut tx = pool.begin().await?;

    let existing_branch: Option<Option<i64>> =
        sqlx::query_scalar("SELECT branch_id FROM modifier_groups WHERE id = $1 LIMIT 1")
            .bind(group_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some(group_branch_id) = existing_branch else {
        return Err(PosRepoError::NotFound(
            "مجموعة الإضافات غير موجودة".to_string(),
        ));
    };

    if let Some(s_bid) = scope_branch_id {
        if group_branch_id != Some(s_bid) {
            return Err(PosRepoError::Forbidden(
                "لا يمكن تعديل مجموعة إضافات مركزية من لوحة مدير الفرع".to_string(),
            ));
        }
    }

    let norm = validate_and_normalize_group_conn(&mut tx, &input).await?;

    sqlx::query(
        "UPDATE modifier_groups
         SET name = $1,
             selection_mode = $2,
             is_required = $3,
             max_selections = $4,
             sort_order = $5,
             is_active = $6,
             updated_at = NOW()
         WHERE id = $7",
    )
    .bind(&norm.name)
    .bind(&norm.selection_mode)
    .bind(norm.is_required)
    .bind(norm.max_selections)
    .bind(norm.sort_order)
    .bind(norm.is_active)
    .bind(group_id)
    .execute(&mut *tx)
    .await?;

    let mut kept_option_ids = Vec::new();
    for opt in &norm.options {
        let oid = if let Some(existing_id) = opt.id {
            let updated: Option<i64> = sqlx::query_scalar(
                "UPDATE modifier_options
                 SET name = $1,
                     price = $2,
                     material_id = $3,
                     deduct_quantity = $4,
                     deduct_unit = $5,
                     sort_order = $6,
                     is_active = $7
                 WHERE id = $8 AND group_id = $9
                 RETURNING id",
            )
            .bind(&opt.name)
            .bind(opt.price)
            .bind(opt.material_id)
            .bind(opt.deduct_quantity)
            .bind(&opt.deduct_unit)
            .bind(opt.sort_order)
            .bind(opt.is_active)
            .bind(existing_id)
            .bind(group_id)
            .fetch_optional(&mut *tx)
            .await?;
            match updated {
                Some(id) => id,
                None => {
                    sqlx::query_scalar(
                        "INSERT INTO modifier_options
                         (group_id, name, price, material_id, deduct_quantity, deduct_unit, sort_order, is_active)
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                         RETURNING id",
                    )
                    .bind(group_id)
                    .bind(&opt.name)
                    .bind(opt.price)
                    .bind(opt.material_id)
                    .bind(opt.deduct_quantity)
                    .bind(&opt.deduct_unit)
                    .bind(opt.sort_order)
                    .bind(opt.is_active)
                    .fetch_one(&mut *tx)
                    .await?
                }
            }
        } else {
            sqlx::query_scalar(
                "INSERT INTO modifier_options
                 (group_id, name, price, material_id, deduct_quantity, deduct_unit, sort_order, is_active)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 RETURNING id",
            )
            .bind(group_id)
            .bind(&opt.name)
            .bind(opt.price)
            .bind(opt.material_id)
            .bind(opt.deduct_quantity)
            .bind(&opt.deduct_unit)
            .bind(opt.sort_order)
            .bind(opt.is_active)
            .fetch_one(&mut *tx)
            .await?
        };
        kept_option_ids.push(oid);
    }

    sqlx::query(
        "DELETE FROM modifier_options
         WHERE group_id = $1 AND NOT (id = ANY($2))",
    )
    .bind(group_id)
    .bind(&kept_option_ids)
    .execute(&mut *tx)
    .await?;

    sync_group_links_conn(&mut tx, group_id, &norm.category_ids, &norm.product_ids).await?;
    let updated = load_single_modifier_group_conn(&mut tx, group_id).await?;
    tx.commit().await?;
    Ok(updated)
}

pub async fn delete_modifier_group(
    pool: &PgPool,
    scope_branch_id: Option<i64>,
    group_id: i64,
) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let existing: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT name, branch_id FROM modifier_groups WHERE id = $1 LIMIT 1")
            .bind(group_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some((name, group_branch_id)) = existing else {
        return Err(PosRepoError::NotFound(
            "مجموعة الإضافات غير موجودة".to_string(),
        ));
    };

    if let Some(s_bid) = scope_branch_id {
        if group_branch_id != Some(s_bid) {
            return Err(PosRepoError::Forbidden(
                "لا يمكن حذف مجموعة إضافات مركزية من لوحة مدير الفرع".to_string(),
            ));
        }
    }

    sqlx::query("DELETE FROM modifier_groups WHERE id = $1")
        .bind(group_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(name)
}

pub async fn sync_category_modifier_groups_conn(
    conn: &mut PgConnection,
    category_id: i64,
    group_ids: &[i64],
) -> Result<(), PosRepoError> {
    sqlx::query("DELETE FROM category_modifier_groups WHERE category_id = $1")
        .bind(category_id)
        .execute(&mut *conn)
        .await?;

    let mut seen = HashSet::new();
    for &gid in group_ids {
        if gid > 0 && seen.insert(gid) {
            sqlx::query(
                "INSERT INTO category_modifier_groups (category_id, modifier_group_id)
                 SELECT $1, id FROM modifier_groups WHERE id = $2
                 ON CONFLICT (category_id, modifier_group_id) DO NOTHING",
            )
            .bind(category_id)
            .bind(gid)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

pub async fn sync_product_modifier_groups_conn(
    conn: &mut PgConnection,
    product_id: i64,
    group_ids: &[i64],
) -> Result<(), PosRepoError> {
    sqlx::query("DELETE FROM product_modifier_groups WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *conn)
        .await?;

    let mut seen = HashSet::new();
    for &gid in group_ids {
        if gid > 0 && seen.insert(gid) {
            sqlx::query(
                "INSERT INTO product_modifier_groups (product_id, modifier_group_id)
                 SELECT $1, id FROM modifier_groups WHERE id = $2
                 ON CONFLICT (product_id, modifier_group_id) DO NOTHING",
            )
            .bind(product_id)
            .bind(gid)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

pub async fn load_modifiers_for_order_items_conn(
    conn: &mut PgConnection,
    order_item_ids: &[i64],
) -> Result<HashMap<i64, Vec<OrderItemModifierDetail>>, PosRepoError> {
    if order_item_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, OrderItemModifierDetail>(
        "SELECT id, order_item_id, modifier_option_id, group_name, modifier_name, price
         FROM order_item_modifiers
         WHERE order_item_id = ANY($1)
         ORDER BY id ASC",
    )
    .bind(order_item_ids)
    .fetch_all(&mut *conn)
    .await?;

    let mut map: HashMap<i64, Vec<OrderItemModifierDetail>> = HashMap::new();
    for row in rows {
        map.entry(row.order_item_id).or_default().push(row);
    }
    Ok(map)
}
