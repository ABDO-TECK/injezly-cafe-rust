use crate::pos_repo::PosRepoError;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ExistingCategoryHint {
    pub id: i64,
    pub name: String,
    pub name_ar: Option<String>,
    pub name_en: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ExistingProductHint {
    pub id: i64,
    pub name: String,
    pub category_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ExistingModifierGroupHint {
    pub id: i64,
    pub name: String,
    pub branch_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct ExistingCatalogHints {
    pub categories: Vec<ExistingCategoryHint>,
    pub products: Vec<ExistingProductHint>,
    pub modifier_groups: Vec<ExistingModifierGroupHint>,
}

pub async fn load_existing_catalog_hints(
    pool: &PgPool,
) -> Result<ExistingCatalogHints, PosRepoError> {
    let categories = sqlx::query_as::<_, ExistingCategoryHint>(
        "SELECT id, name, name_ar, name_en
         FROM product_categories
         ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;

    let products = sqlx::query_as::<_, ExistingProductHint>(
        "SELECT id, name, category_id
         FROM products
         ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;

    let modifier_groups = sqlx::query_as::<_, ExistingModifierGroupHint>(
        "SELECT id, name, branch_id
         FROM modifier_groups
         ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(ExistingCatalogHints {
        categories,
        products,
        modifier_groups,
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuImportCategoryInput {
    pub temp_id: String,
    pub name: String,
    #[serde(default)]
    pub name_ar: Option<String>,
    #[serde(default)]
    pub name_en: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub existing_category_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuImportVariantInput {
    pub size: String,
    pub price: Decimal,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuImportProductInput {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category_temp_id: Option<String>,
    #[serde(default)]
    pub category_id: Option<i64>,
    #[serde(default)]
    pub price: Decimal,
    #[serde(default)]
    pub use_variants: bool,
    #[serde(default)]
    pub variants: Vec<MenuImportVariantInput>,
    #[serde(default = "default_true")]
    pub requires_barista: bool,
    #[serde(default)]
    pub existing_product_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuImportModifierOptionInput {
    pub name: String,
    #[serde(default)]
    pub price: Decimal,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuImportModifierGroupInput {
    pub name: String,
    #[serde(default = "default_multiple")]
    pub selection_mode: String,
    #[serde(default)]
    pub is_required: bool,
    #[serde(default)]
    pub options: Vec<MenuImportModifierOptionInput>,
    #[serde(default)]
    pub category_temp_ids: Vec<String>,
    #[serde(default)]
    pub product_names: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuImportCommitInput {
    #[serde(default)]
    pub branch_ids: Vec<i64>,
    #[serde(default = "default_skip")]
    pub duplicate_policy: String,
    #[serde(default)]
    pub categories: Vec<MenuImportCategoryInput>,
    #[serde(default)]
    pub products: Vec<MenuImportProductInput>,
    #[serde(default)]
    pub modifier_groups: Vec<MenuImportModifierGroupInput>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MenuImportCommitResult {
    pub categories_created: usize,
    pub categories_reused: usize,
    pub products_created: usize,
    pub products_updated: usize,
    pub products_skipped: usize,
    pub variants_saved: usize,
    pub modifier_groups_created: usize,
    pub modifier_groups_reused: usize,
    pub modifier_options_created: usize,
    pub branch_ids: Vec<i64>,
}

fn default_true() -> bool {
    true
}

fn default_multiple() -> String {
    "multiple".to_string()
}

fn default_skip() -> String {
    "skip".to_string()
}

fn normalize_key(s: &str) -> String {
    s.trim().to_lowercase()
}

fn normalize_price(p: Decimal) -> Decimal {
    if p < Decimal::ZERO {
        Decimal::ZERO
    } else {
        p.round_dp(2)
    }
}

pub async fn commit_menu_import(
    pool: &PgPool,
    input: MenuImportCommitInput,
) -> Result<MenuImportCommitResult, PosRepoError> {
    let policy = match input.duplicate_policy.trim().to_ascii_lowercase().as_str() {
        "update_existing" | "update" => "update_existing",
        "create_new" | "create" => "create_new",
        _ => "skip",
    };

    let mut tx = pool.begin().await?;

    // Resolve & validate target branches
    let target_branches: Vec<i64> = if input.branch_ids.is_empty() {
        sqlx::query_scalar::<_, i64>("SELECT id FROM branches ORDER BY id ASC")
            .fetch_all(&mut *tx)
            .await?
    } else {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for bid in &input.branch_ids {
            if *bid > 0 && seen.insert(*bid) {
                let exists: Option<i64> =
                    sqlx::query_scalar("SELECT id FROM branches WHERE id = $1 LIMIT 1")
                        .bind(bid)
                        .fetch_optional(&mut *tx)
                        .await?;
                if exists.is_none() {
                    return Err(PosRepoError::NotFound(format!("الفرع رقم {bid} غير موجود")));
                }
                out.push(*bid);
            }
        }
        out
    };

    if target_branches.is_empty() {
        return Err(PosRepoError::Validation(
            "يجب اختيار فرع واحد على الأقل للاستيراد".to_string(),
        ));
    }

    let mut result = MenuImportCommitResult {
        categories_created: 0,
        categories_reused: 0,
        products_created: 0,
        products_updated: 0,
        products_skipped: 0,
        variants_saved: 0,
        modifier_groups_created: 0,
        modifier_groups_reused: 0,
        modifier_options_created: 0,
        branch_ids: target_branches.clone(),
    };

    // Build lookup maps for existing categories
    let existing_cats = sqlx::query_as::<_, ExistingCategoryHint>(
        "SELECT id, name, name_ar, name_en FROM product_categories ORDER BY id ASC",
    )
    .fetch_all(&mut *tx)
    .await?;

    let mut cat_by_name: HashMap<String, (i64, String)> = HashMap::new();
    let mut cat_name_by_id: HashMap<i64, String> = HashMap::new();
    for c in existing_cats {
        cat_name_by_id.insert(c.id, c.name.clone());
        cat_by_name
            .entry(normalize_key(&c.name))
            .or_insert_with(|| (c.id, c.name.clone()));
        if let Some(ref ar) = c.name_ar {
            let k = normalize_key(ar);
            if !k.is_empty() {
                cat_by_name
                    .entry(k)
                    .or_insert_with(|| (c.id, c.name.clone()));
            }
        }
        if let Some(ref en) = c.name_en {
            let k = normalize_key(en);
            if !k.is_empty() {
                cat_by_name
                    .entry(k)
                    .or_insert_with(|| (c.id, c.name.clone()));
            }
        }
    }

    let mut temp_cat_map: HashMap<String, i64> = HashMap::new();

    // -------------------------------------------------------------------------
    // A) Categories (Create or Reuse + link target branches)
    // -------------------------------------------------------------------------
    for cat in &input.categories {
        let trimmed = cat.name.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = normalize_key(trimmed);
        let matched = cat
            .existing_category_id
            .and_then(|eid| cat_name_by_id.get(&eid).map(|n| (eid, n.clone())))
            .or_else(|| cat_by_name.get(&key).cloned());

        let cat_id = if let Some((eid, _)) = matched {
            result.categories_reused += 1;
            eid
        } else {
            let name_ar = cat
                .name_ar
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let name_en = cat
                .name_en
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let desc = cat
                .description
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let new_id: i64 = sqlx::query_scalar(
                "INSERT INTO product_categories (name, name_ar, name_en, description, availability)
                 VALUES ($1, $2, $3, $4, TRUE)
                 RETURNING id",
            )
            .bind(trimmed)
            .bind(name_ar)
            .bind(name_en)
            .bind(desc)
            .fetch_one(&mut *tx)
            .await?;

            cat_by_name.insert(key, (new_id, trimmed.to_string()));
            cat_name_by_id.insert(new_id, trimmed.to_string());
            result.categories_created += 1;
            new_id
        };

        for &bid in &target_branches {
            sqlx::query(
                "INSERT INTO category_branches (category_id, branch_id)
                 VALUES ($1, $2)
                 ON CONFLICT (category_id, branch_id) DO NOTHING",
            )
            .bind(cat_id)
            .bind(bid)
            .execute(&mut *tx)
            .await?;
        }

        if !cat.temp_id.trim().is_empty() {
            temp_cat_map.insert(cat.temp_id.trim().to_string(), cat_id);
        }
    }

    // Build lookup map for existing products
    let existing_prods =
        sqlx::query_as::<_, ExistingProductHint>("SELECT id, name, category_id FROM products")
            .fetch_all(&mut *tx)
            .await?;
    let mut prod_by_name: HashMap<String, i64> = HashMap::new();
    let mut prod_ids_set: HashSet<i64> = HashSet::new();
    for p in existing_prods {
        prod_ids_set.insert(p.id);
        prod_by_name.entry(normalize_key(&p.name)).or_insert(p.id);
    }

    let mut imported_prod_by_name: HashMap<String, i64> = HashMap::new();

    // -------------------------------------------------------------------------
    // B) Products & Variants
    // -------------------------------------------------------------------------
    for prod in &input.products {
        let pname = prod.name.trim();
        if pname.is_empty() {
            continue;
        }
        let pkey = normalize_key(pname);
        let cat_id = prod
            .category_temp_id
            .as_deref()
            .map(str::trim)
            .and_then(|tid| temp_cat_map.get(tid).copied())
            .or_else(|| {
                prod.category_id
                    .filter(|id| cat_name_by_id.contains_key(id))
            });
        let cat_name = cat_id.and_then(|cid| cat_name_by_id.get(&cid).map(String::as_str));

        let desc = prod
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let clean_variants: Vec<(String, Decimal)> =
            if prod.use_variants && !prod.variants.is_empty() {
                let mut seen_sizes = HashSet::new();
                let mut list = Vec::new();
                for v in &prod.variants {
                    let s = v.size.trim();
                    if s.is_empty() {
                        continue;
                    }
                    let sk = normalize_key(s);
                    if seen_sizes.insert(sk) {
                        list.push((s.to_string(), normalize_price(v.price)));
                    }
                }
                list
            } else {
                Vec::new()
            };

        let use_variants =
            clean_variants.len() > 1 || (prod.use_variants && !clean_variants.is_empty());
        let final_variants: Vec<(String, Decimal)> = if clean_variants.is_empty() {
            vec![("قياسي".to_string(), normalize_price(prod.price))]
        } else {
            clean_variants
        };
        let base_price = final_variants
            .iter()
            .map(|(_, p)| *p)
            .min()
            .unwrap_or_else(|| normalize_price(prod.price));

        let existing_pid = prod
            .existing_product_id
            .filter(|id| prod_ids_set.contains(id))
            .or_else(|| prod_by_name.get(&pkey).copied());

        let target_pid = if let Some(eid) = existing_pid {
            match policy {
                "skip" => {
                    result.products_skipped += 1;
                    imported_prod_by_name.insert(pkey, eid);
                    continue;
                }
                "update_existing" => {
                    sqlx::query(
                        "UPDATE products
                         SET description = COALESCE($1, description),
                             category = COALESCE($2, category),
                             category_id = COALESCE($3, category_id),
                             price = $4,
                             use_variants = $5,
                             requires_barista = $6,
                             version = version + 1,
                             updated_at = NOW()
                         WHERE id = $7",
                    )
                    .bind(desc)
                    .bind(cat_name)
                    .bind(cat_id)
                    .bind(base_price)
                    .bind(use_variants)
                    .bind(prod.requires_barista)
                    .bind(eid)
                    .execute(&mut *tx)
                    .await?;
                    result.products_updated += 1;
                    eid
                }
                _ => {
                    let new_id: i64 = sqlx::query_scalar(
                        "INSERT INTO products
                         (name, description, category, category_id, price, cost_price,
                          use_variants, availability, requires_barista, stock_unit,
                          track_inventory, sell_by_weight, shared_product_stock)
                         VALUES ($1, $2, $3, $4, $5, NULL, $6, TRUE, $7, 'piece', FALSE, FALSE, FALSE)
                         RETURNING id",
                    )
                    .bind(pname)
                    .bind(desc)
                    .bind(cat_name)
                    .bind(cat_id)
                    .bind(base_price)
                    .bind(use_variants)
                    .bind(prod.requires_barista)
                    .fetch_one(&mut *tx)
                    .await?;
                    result.products_created += 1;
                    new_id
                }
            }
        } else {
            let new_id: i64 = sqlx::query_scalar(
                "INSERT INTO products
                 (name, description, category, category_id, price, cost_price,
                  use_variants, availability, requires_barista, stock_unit,
                  track_inventory, sell_by_weight, shared_product_stock)
                 VALUES ($1, $2, $3, $4, $5, NULL, $6, TRUE, $7, 'piece', FALSE, FALSE, FALSE)
                 RETURNING id",
            )
            .bind(pname)
            .bind(desc)
            .bind(cat_name)
            .bind(cat_id)
            .bind(base_price)
            .bind(use_variants)
            .bind(prod.requires_barista)
            .fetch_one(&mut *tx)
            .await?;
            prod_ids_set.insert(new_id);
            prod_by_name.insert(pkey.clone(), new_id);
            result.products_created += 1;
            new_id
        };

        imported_prod_by_name.insert(pkey, target_pid);

        let mut variant_ids = Vec::with_capacity(final_variants.len());
        for (size_label, vprice) in final_variants {
            let vid: i64 = sqlx::query_scalar(
                "INSERT INTO product_variants
                 (product_id, size, price, cost_price, stock_deduction_qty, stock_deduction_unit)
                 VALUES ($1, $2, $3, NULL, 1, 'piece')
                 ON CONFLICT (product_id, size)
                 DO UPDATE SET price = EXCLUDED.price,
                               updated_at = NOW()
                 RETURNING id",
            )
            .bind(target_pid)
            .bind(&size_label)
            .bind(vprice)
            .fetch_one(&mut *tx)
            .await?;
            variant_ids.push(vid);
            result.variants_saved += 1;
        }

        for &bid in &target_branches {
            sqlx::query(
                "INSERT INTO product_branches (product_id, branch_id)
                 VALUES ($1, $2)
                 ON CONFLICT (product_id, branch_id) DO NOTHING",
            )
            .bind(target_pid)
            .bind(bid)
            .execute(&mut *tx)
            .await?;

            for &vid in &variant_ids {
                sqlx::query(
                    "INSERT INTO inventory (product_variant_id, branch_id, quantity, unit)
                     VALUES ($1, $2, 0, 'piece')
                     ON CONFLICT (branch_id, product_variant_id) DO NOTHING",
                )
                .bind(vid)
                .bind(bid)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    // -------------------------------------------------------------------------
    // C) Modifier Groups & Options
    // -------------------------------------------------------------------------
    let existing_groups = sqlx::query_as::<_, ExistingModifierGroupHint>(
        "SELECT id, name, branch_id FROM modifier_groups ORDER BY id ASC",
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut group_by_name: HashMap<String, i64> = HashMap::new();
    for g in existing_groups {
        group_by_name.entry(normalize_key(&g.name)).or_insert(g.id);
    }

    let scope_branch_for_new: Option<i64> = if target_branches.len() == 1 {
        Some(target_branches[0])
    } else {
        None
    };

    for grp in &input.modifier_groups {
        let gname = grp.name.trim();
        if gname.is_empty() || grp.options.is_empty() {
            continue;
        }
        let gkey = normalize_key(gname);
        let sel_mode = if grp.selection_mode.trim().eq_ignore_ascii_case("single") {
            "single"
        } else {
            "multiple"
        };

        let group_id = if let Some(&eid) = group_by_name.get(&gkey) {
            result.modifier_groups_reused += 1;
            eid
        } else {
            let new_gid: i64 = sqlx::query_scalar(
                "INSERT INTO modifier_groups
                 (branch_id, name, selection_mode, is_required, max_selections, sort_order, is_active)
                 VALUES ($1, $2, $3, $4, NULL, 0, TRUE)
                 RETURNING id",
            )
            .bind(scope_branch_for_new)
            .bind(gname)
            .bind(sel_mode)
            .bind(grp.is_required)
            .fetch_one(&mut *tx)
            .await?;
            group_by_name.insert(gkey, new_gid);
            result.modifier_groups_created += 1;
            new_gid
        };

        let existing_opt_names: Vec<String> =
            sqlx::query_scalar("SELECT name FROM modifier_options WHERE group_id = $1")
                .bind(group_id)
                .fetch_all(&mut *tx)
                .await?;
        let mut opt_seen: HashSet<String> = existing_opt_names
            .into_iter()
            .map(|n| normalize_key(&n))
            .collect();

        for (idx, opt) in grp.options.iter().enumerate() {
            let oname = opt.name.trim();
            if oname.is_empty() {
                continue;
            }
            let okey = normalize_key(oname);
            if opt_seen.insert(okey) {
                sqlx::query(
                    "INSERT INTO modifier_options
                     (group_id, name, price, material_id, deduct_quantity, deduct_unit, sort_order, is_active)
                     VALUES ($1, $2, $3, NULL, 0, 'piece', $4, TRUE)",
                )
                .bind(group_id)
                .bind(oname)
                .bind(normalize_price(opt.price))
                .bind(idx as i32)
                .execute(&mut *tx)
                .await?;
                result.modifier_options_created += 1;
            }
        }

        for tid in &grp.category_temp_ids {
            if let Some(&cid) = temp_cat_map.get(tid.trim()) {
                sqlx::query(
                    "INSERT INTO category_modifier_groups (category_id, modifier_group_id)
                     VALUES ($1, $2)
                     ON CONFLICT (category_id, modifier_group_id) DO NOTHING",
                )
                .bind(cid)
                .bind(group_id)
                .execute(&mut *tx)
                .await?;
            }
        }

        for pname in &grp.product_names {
            let pk = normalize_key(pname);
            if let Some(&pid) = imported_prod_by_name
                .get(&pk)
                .or_else(|| prod_by_name.get(&pk))
            {
                sqlx::query(
                    "INSERT INTO product_modifier_groups (product_id, modifier_group_id)
                     VALUES ($1, $2)
                     ON CONFLICT (product_id, modifier_group_id) DO NOTHING",
                )
                .bind(pid)
                .bind(group_id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    tx.commit().await?;
    Ok(result)
}
