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
        ("qr_code_url", "", "رابط رمز الاستجابة السريعة"),
        ("timezone", "Africa/Cairo", "المنطقة الزمنية"),
        ("time_format", "12", "تنسيق الوقت (12/24)"),
        ("show_kitchen_buttons", "1", "إظهار أزرار المطبخ"),
        ("show_financial_details", "1", "إظهار التفاصيل المالية"),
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
        match sqlx::query_scalar::<_, i64>("SELECT id FROM branches WHERE name = $1 LIMIT 1")
            .bind("الفرع الرئيسي")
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
    };

    sqlx::query("UPDATE branches SET manager_id = $1 WHERE id = $2 AND manager_id IS NULL")
        .bind(admin_id)
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(SeedSummary {
        settings_seeded: settings.len(),
        currencies_seeded: currencies.len(),
        main_branch_id: branch_id,
        admin_user_id: admin_id,
    })
}
