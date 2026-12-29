use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::PgPool;
use std::str::FromStr;

#[derive(Debug, Clone, Serialize)]
pub struct SeedSummary {
    pub settings_seeded: usize,
    pub currencies_seeded: usize,
    pub main_branch_id: i64,
    pub admin_user_id: i64,
}

pub async fn seed_defaults(
    pool: &PgPool,
    admin_password_hash: &str,
) -> Result<SeedSummary, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let settings = [
        ("tax_rate", "0", "نسبة الضريبة المضافة (%)"),
        ("service_fee_rate", "0", "نسبة رسوم الخدمة (%)"),
        ("cafe_name", "injezly cafe", "اسم المقهى"),
        ("receipt_footer", "شكراً لزيارتكم", "تذييل الإيصال"),
        ("cafe_logo", "", "مسار شعار المقهى"),
        (
            "qr_code_url",
            "https://injezly.com/",
            "رابط رمز الاستجابة السريعة",
        ),
        ("timezone", "Africa/Cairo", "المنطقة الزمنية"),
        ("time_format", "12", "تنسيق الوقت (12/24)"),
        ("show_kitchen_buttons", "1", "إظهار أزرار المطبخ"),
        ("show_financial_details", "1", "إظهار التفاصيل المالية"),
        (
            "inventory_enabled",
            "true",
            "تفعيل نظام المخزون والخصم التلقائي",
        ),
        (
            "allow_negative_stock",
            "false",
            "السماح بالبيع بالسالب عند نفاد المخزون",
        ),
        (
            "require_open_shift_for_sales",
            "true",
            "منع الكاشير من البيع بدون وردية مفتوحة",
        ),
        (
            "reset_order_counter_on_shift",
            "true",
            "إعادة ترقيم الطلبات من 1 عند فتح كل وردية جديدة",
        ),
    ];

    for (key, val, desc) in settings {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, setting_description)
             VALUES ($1, $2, $3)
             ON CONFLICT (setting_key) DO NOTHING",
        )
        .bind(key)
        .bind(val)
        .bind(desc)
        .execute(&mut *tx)
        .await?;
    }

    let currencies = [
        ("جنيه مصري", "EGP", "ج.م", "1.0000", true),
        ("دولار أمريكي", "USD", "$", "0.0323", false),
        ("يورو", "EUR", "€", "0.0296", false),
        ("ريال سعودي", "SAR", "ر.س", "0.1211", false),
    ];

    for (name, code, symbol, rate, is_default) in currencies {
        let rate_dec = Decimal::from_str(rate).expect("valid decimal literal");
        sqlx::query(
            "INSERT INTO currencies (name, code, symbol, exchange_rate, is_default)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (code) DO NOTHING",
        )
        .bind(name)
        .bind(code)
        .bind(symbol)
        .bind(rate_dec)
        .bind(is_default)
        .execute(&mut *tx)
        .await?;
    }

    let branch_id: i64 =
        match sqlx::query_scalar::<_, i64>("SELECT id FROM branches ORDER BY id ASC LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?
        {
            Some(id) => id,
            None => {
                sqlx::query_scalar::<_, i64>(
                    "INSERT INTO branches (name, address) VALUES ($1, $2) RETURNING id",
                )
                .bind("الفرع الرئيسي")
                .bind("العنوان الرئيسي")
                .fetch_one(&mut *tx)
                .await?
            }
        };

    let admin_id: i64 = match sqlx::query_scalar::<_, i64>(
        "SELECT id FROM users WHERE username = $1 AND deleted_at IS NULL LIMIT 1",
    )
    .bind("admin")
    .fetch_optional(&mut *tx)
    .await?
    {
        Some(id) => id,
        None => match sqlx::query_scalar::<_, i64>(
            "SELECT id FROM users WHERE role = 'owner' AND deleted_at IS NULL ORDER BY id ASC LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?
        {
            Some(id) => id,
            None => {
                sqlx::query_scalar::<_, i64>(
                    "INSERT INTO users (username, password, role, branch_id, name, email)
                     VALUES ($1, $2, 'owner', $3, $4, $5)
                     RETURNING id",
                )
                .bind("admin")
                .bind(admin_password_hash)
                .bind(branch_id)
                .bind("مدير النظام")
                .bind("admin@example.com")
                .fetch_one(&mut *tx)
                .await?
            }
        },
    };

    sqlx::query("UPDATE branches SET manager_id = $1 WHERE id = $2 AND manager_id IS NULL")
        .bind(admin_id)
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;

    let existing_tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tables")
        .fetch_one(&mut *tx)
        .await?;

    if existing_tables == 0 {
        let tables = [
            (1_i32, 2_i32),
            (2_i32, 4_i32),
            (3_i32, 4_i32),
            (4_i32, 4_i32),
            (5_i32, 6_i32),
            (6_i32, 2_i32),
        ];
        for (number, capacity) in tables {
            sqlx::query(
                "INSERT INTO tables (branch_id, number, status, location, capacity)
                 VALUES ($1, $2, 'available', 'الصالة الرئيسية', $3)
                 ON CONFLICT (branch_id, number) DO NOTHING",
            )
            .bind(branch_id)
            .bind(number)
            .bind(capacity)
            .execute(&mut *tx)
            .await?;
        }
    }

    let existing_categories: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM product_categories")
        .fetch_one(&mut *tx)
        .await?;

    if existing_categories == 0 {
        let categories = [
            ("Coffee", "قهوة ساخنة", "Coffee"),
            ("Cold Drinks", "مشروبات باردة", "Cold Drinks"),
            ("Food", "مخبوزات وساندويتشات", "Food"),
            ("Desserts", "حلويات", "Desserts"),
        ];

        let mut category_ids: Vec<(&str, i64)> = Vec::new();
        for (name, name_ar, name_en) in categories {
            let cat_id: i64 = sqlx::query_scalar(
                "INSERT INTO product_categories (branch_id, name_en, name_ar, name, availability)
                 VALUES ($1, $2, $3, $4, TRUE)
                 RETURNING id",
            )
            .bind(branch_id)
            .bind(name_en)
            .bind(name_ar)
            .bind(name)
            .fetch_one(&mut *tx)
            .await?;

            sqlx::query(
                "INSERT INTO category_branches (category_id, branch_id)
                 VALUES ($1, $2)
                 ON CONFLICT (category_id, branch_id) DO NOTHING",
            )
            .bind(cat_id)
            .bind(branch_id)
            .execute(&mut *tx)
            .await?;

            category_ids.push((name, cat_id));
        }

        type SeedVariant = (&'static str, &'static str, &'static str);
        type SeedProduct = (
            &'static str,
            &'static str,
            &'static str,
            bool,
            &'static [SeedVariant],
        );

        let products: [SeedProduct; 8] = [
            (
                "Coffee",
                "إسبريسو دبل",
                "قهوة إسبريسو مركزة محمصة حديثاً",
                false,
                &[("قياسي", "55.00", "18.00")],
            ),
            (
                "Coffee",
                "كابتشينو",
                "إسبريسو مع رغوة حليب مخملية",
                true,
                &[("وسط", "75.00", "24.00"), ("كبير", "95.00", "30.00")],
            ),
            (
                "Coffee",
                "فلات وايت",
                "دبل ريستريتو مع حليب مبخر ناعم",
                false,
                &[("قياسي", "90.00", "28.00")],
            ),
            (
                "Cold Drinks",
                "آيس سبانيش لاتيه",
                "إسبريسو بارد مع حليب مكثف وثلج",
                true,
                &[("وسط", "105.00", "34.00"), ("كبير", "125.00", "40.00")],
            ),
            (
                "Cold Drinks",
                "كولد برو",
                "قهوة مقطرة على البارد مع مكعبات الثلج",
                false,
                &[("قياسي", "95.00", "30.00")],
            ),
            (
                "Food",
                "كرواسون زبدة",
                "كرواسون فرنسي طازج مخبوز بالزبدة",
                false,
                &[("قياسي", "65.00", "22.00")],
            ),
            (
                "Food",
                "بانيني دجاج مشوي",
                "ساندويتش دجاج مشوي مع جبن موتزاريلا",
                false,
                &[("قياسي", "145.00", "55.00")],
            ),
            (
                "Desserts",
                "تشيز كيك سان سيباستيان",
                "كيكة الجبن الباسكية المخبوزة",
                false,
                &[("قياسي", "135.00", "48.00")],
            ),
        ];

        for (cat_key, name, desc, use_variants, variants) in products {
            let cat_id = category_ids
                .iter()
                .find(|(k, _)| *k == cat_key)
                .map(|(_, id)| *id)
                .expect("seeded category id");
            let base_price = Decimal::from_str(variants[0].1).expect("valid decimal price");
            let base_cost = Decimal::from_str(variants[0].2).expect("valid decimal cost");

            let prod_id: i64 = sqlx::query_scalar(
                "INSERT INTO products (name, description, category, category_id, price, cost_price, use_variants, availability)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, TRUE)
                 RETURNING id",
            )
            .bind(name)
            .bind(desc)
            .bind(cat_key)
            .bind(cat_id)
            .bind(base_price)
            .bind(base_cost)
            .bind(use_variants)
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

            for (size, price_str, cost_str) in variants {
                let price = Decimal::from_str(price_str).expect("valid variant price");
                let cost = Decimal::from_str(cost_str).expect("valid variant cost");

                let variant_id: i64 = sqlx::query_scalar(
                    "INSERT INTO product_variants (product_id, size, price, cost_price)
                     VALUES ($1, $2, $3, $4)
                     RETURNING id",
                )
                .bind(prod_id)
                .bind(*size)
                .bind(price)
                .bind(cost)
                .fetch_one(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO inventory (product_variant_id, branch_id, quantity)
                     VALUES ($1, $2, 50)
                     ON CONFLICT (branch_id, product_variant_id) DO NOTHING",
                )
                .bind(variant_id)
                .bind(branch_id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    tx.commit().await?;

    Ok(SeedSummary {
        settings_seeded: settings.len(),
        currencies_seeded: currencies.len(),
        main_branch_id: branch_id,
        admin_user_id: admin_id,
    })
}
