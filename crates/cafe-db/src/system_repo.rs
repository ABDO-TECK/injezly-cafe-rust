use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockStatus {
    Valid,
    RolledBack { last_valid: i64, current: i64 },
}

/// Allowed backwards drift (seconds) before treating the clock as rolled back.
/// Absorbs concurrent-request races, NTP corrections after sleep/resume, and RTC drift.
pub const CLOCK_ROLLBACK_TOLERANCE_SECS: i64 = 300;

pub async fn validate_and_update_monotonic_clock(
    pool: &PgPool,
    now_unix: i64,
) -> Result<ClockStatus, sqlx::Error> {
    let existing: Option<String> = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    if let Some(raw) = existing {
        if let Ok(last_valid) = raw.trim().parse::<i64>() {
            if now_unix.saturating_add(CLOCK_ROLLBACK_TOLERANCE_SECS) < last_valid {
                return Ok(ClockStatus::RolledBack {
                    last_valid,
                    current: now_unix,
                });
            }
        }
    }

    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value, setting_description)
         VALUES ('last_valid_time', $1, 'آخر وقت صالح للنظام')
         ON CONFLICT (setting_key)
         DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()
         WHERE (CASE WHEN system_settings.setting_value ~ '^[0-9]{1,18}$'
                     THEN system_settings.setting_value::BIGINT ELSE 0 END)
               < EXCLUDED.setting_value::BIGINT",
    )
    .bind(now_unix.to_string())
    .execute(pool)
    .await?;

    Ok(ClockStatus::Valid)
}

#[derive(Debug, FromRow)]
struct ActivationRow {
    id: i64,
    serial_key: String,
    processor_id: Option<String>,
    hdd_id: Option<String>,
}

pub async fn is_system_activated(
    pool: &PgPool,
    expected_serial: &str,
    cpu: &str,
    hdd: &str,
    constant_time_cmp: fn(&str, &str) -> bool,
) -> Result<bool, sqlx::Error> {
    let active = sqlx::query_as::<_, ActivationRow>(
        "SELECT id, serial_key, processor_id, hdd_id
         FROM system_activations
         WHERE is_activated = TRUE
         ORDER BY id DESC
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let Some(row) = active else {
        return Ok(false);
    };

    let serial_ok = constant_time_cmp(&row.serial_key, expected_serial);
    let cpu_ok = row.processor_id.as_deref() == Some(cpu);
    let hdd_ok = row.hdd_id.as_deref() == Some(hdd);

    if serial_ok && cpu_ok && hdd_ok {
        return Ok(true);
    }

    sqlx::query("UPDATE system_activations SET is_activated = FALSE WHERE id = $1")
        .bind(row.id)
        .execute(pool)
        .await?;

    Ok(false)
}

pub async fn activate_system(
    pool: &PgPool,
    serial: &str,
    cpu: &str,
    hdd: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE system_activations SET is_activated = FALSE WHERE is_activated = TRUE")
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO system_activations (serial_key, is_activated, processor_id, hdd_id)
         VALUES ($1, TRUE, $2, $3)",
    )
    .bind(serial)
    .bind(cpu)
    .bind(hdd)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn ensure_dev_activation(
    pool: &PgPool,
    expected_serial: &str,
    cpu: &str,
    hdd: &str,
    constant_time_cmp: fn(&str, &str) -> bool,
) -> Result<(), sqlx::Error> {
    if !is_system_activated(pool, expected_serial, cpu, hdd, constant_time_cmp).await? {
        activate_system(pool, expected_serial, cpu, hdd).await?;
    }
    Ok(())
}

pub async fn get_system_setting_value(
    pool: &PgPool,
    key: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT setting_value FROM system_settings WHERE setting_key = $1 LIMIT 1")
        .bind(key)
        .fetch_optional(pool)
        .await
}

pub async fn upsert_system_setting_value(
    pool: &PgPool,
    key: &str,
    value: &str,
    description: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value, setting_description)
         VALUES ($1, $2, $3)
         ON CONFLICT (setting_key)
         DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
    )
    .bind(key)
    .bind(value)
    .bind(description)
    .execute(pool)
    .await?;
    Ok(())
}
