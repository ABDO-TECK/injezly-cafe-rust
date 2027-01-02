use cafe_security::anchors::LocalLicenseAnchor;
use cafe_security::clock::{evaluate_clock, ClockVerdict};
use cafe_security::hardware::HardwareFingerprint;
use cafe_security::license::{
    plan_labels_from_code, unix_to_utc, utc_to_day_index, verify_signed_license, LicensePlan,
    VerifiedLicense,
};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use std::collections::HashSet;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockStatus {
    Valid,
    RolledBack { last_valid: i64, current: i64 },
}

/// Allowed backwards drift (seconds) before treating the clock as rolled back.
/// Absorbs concurrent-request races, NTP corrections after sleep/resume, and RTC drift.
pub const CLOCK_ROLLBACK_TOLERANCE_SECS: i64 = 300;
pub const TRIAL_DURATION_DAYS: i64 = 14;

#[derive(Debug, Error)]
pub enum LicenseApplyError {
    #[error("تم استخدام مفتاح التفعيل هذا مسبقاً ولا يمكن إعادة تفعيله مرة أخرى")]
    KeyAlreadyUsed,
    #[error("هذا الكود مخصص لفك قفل الوقت فقط وليس لتفعيل الاشتراك")]
    WrongKeyKind,
    #[error("تاريخ إصدار كود فك قفل الوقت منتهي الصلاحية أو غير صالح")]
    ExpiredClockUnlockKey,
    #[error("مفتاح التفعيل مخصص لجهاز مختلف")]
    MachineMismatch,
    #[error("خطأ في قاعدة البيانات: {0}")]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Serialize)]
pub struct LicenseEvaluation {
    pub activated: bool,
    pub license_mode: String,
    pub plan_code: String,
    pub plan_label_ar: String,
    pub plan_label_en: String,
    pub machine_code: String,
    pub processor_id: String,
    pub hdd_id: String,
    pub install_volume_id: String,
    pub data_volume_id: String,
    pub started_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub days_remaining: Option<i64>,
    pub trial_used: bool,
    pub trial_started_unix: Option<i64>,
    pub used_key_ids: Vec<u32>,
    pub lock_reason: Option<String>,
}

impl LicenseEvaluation {
    fn from_fp(fp: &HardwareFingerprint) -> Self {
        Self {
            activated: false,
            license_mode: "unactivated".to_string(),
            plan_code: "none".to_string(),
            plan_label_ar: "غير مفعّل".to_string(),
            plan_label_en: "Not Activated".to_string(),
            machine_code: fp.machine_code.clone(),
            processor_id: fp.processor_id.clone(),
            hdd_id: fp.hdd_id.clone(),
            install_volume_id: fp.install_volume_id.clone(),
            data_volume_id: fp.data_volume_id.clone(),
            started_at: None,
            expires_at: None,
            days_remaining: None,
            trial_used: false,
            trial_started_unix: None,
            used_key_ids: Vec::new(),
            lock_reason: None,
        }
    }

    pub fn to_anchor(&self, now_unix: i64) -> LocalLicenseAnchor {
        LocalLicenseAnchor {
            machine_code: self.machine_code.clone(),
            trial_started_unix: self.trial_started_unix,
            max_seen_utc: now_unix,
            used_key_ids: self.used_key_ids.clone(),
            active_plan: self.plan_code.clone(),
            active_expires_unix: self.expires_at.map(|dt| dt.timestamp()),
        }
    }
}

fn calc_days_remaining(expires_at: Option<DateTime<Utc>>, now_utc: DateTime<Utc>) -> Option<i64> {
    expires_at.map(|exp| {
        let secs = (exp - now_utc).num_seconds();
        if secs <= 0 {
            0
        } else {
            (secs + 86_399) / 86_400
        }
    })
}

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

pub async fn check_and_update_clock_v2(
    pool: &PgPool,
    now_unix: i64,
    anchor_max_utc: i64,
    live_drift_secs: i64,
    ntp_utc_opt: Option<i64>,
    forward_limit_secs: i64,
) -> Result<ClockVerdict, sqlx::Error> {
    let db_last_valid: i64 = sqlx::query_scalar::<_, Option<String>>(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .flatten()
    .and_then(|s| s.trim().parse::<i64>().ok())
    .unwrap_or(0);

    let max_invoice_unix: i64 = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT MAX(EXTRACT(EPOCH FROM created_at)::BIGINT) FROM invoices",
    )
    .fetch_one(pool)
    .await?
    .unwrap_or(0);

    let last_valid_unix = db_last_valid.max(anchor_max_utc);
    let verdict = evaluate_clock(
        now_unix,
        last_valid_unix,
        max_invoice_unix,
        live_drift_secs,
        ntp_utc_opt,
        forward_limit_secs,
    );

    if verdict.is_valid() {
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
    }

    Ok(verdict)
}

#[derive(Debug, FromRow)]
struct ActivationRow {
    id: i64,
    serial_key: String,
    processor_id: Option<String>,
    hdd_id: Option<String>,
    license_mode: String,
    plan_code: String,
    machine_code: Option<String>,
    install_volume_id: Option<String>,
    data_volume_id: Option<String>,
    started_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
struct TrialStateRow {
    trial_started_at: DateTime<Utc>,
}

async fn load_used_key_ids(pool: &PgPool) -> Result<Vec<u32>, sqlx::Error> {
    let rows: Vec<i64> = sqlx::query_scalar("SELECT key_id FROM used_license_keys ORDER BY key_id")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|k| u32::try_from(k).ok())
        .collect())
}

pub async fn is_system_activated(
    pool: &PgPool,
    expected_serial: &str,
    cpu: &str,
    hdd: &str,
    constant_time_cmp: fn(&str, &str) -> bool,
) -> Result<bool, sqlx::Error> {
    let active = sqlx::query_as::<_, ActivationRow>(
        "SELECT id, serial_key, processor_id, hdd_id, license_mode, plan_code,
                machine_code, install_volume_id, data_volume_id, started_at, expires_at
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

    if let Some(exp) = row.expires_at {
        if Utc::now() > exp {
            return Ok(false);
        }
    }

    let serial_ok = constant_time_cmp(&row.serial_key, expected_serial);
    let cpu_ok = row.processor_id.as_deref() == Some(cpu);
    let hdd_ok = row.hdd_id.as_deref() == Some(hdd);

    if (row.machine_code.is_some() && cpu_ok && hdd_ok) || (serial_ok && cpu_ok && hdd_ok) {
        return Ok(true);
    }

    sqlx::query("UPDATE system_activations SET is_activated = FALSE WHERE id = $1")
        .bind(row.id)
        .execute(pool)
        .await?;

    Ok(false)
}

#[allow(clippy::too_many_arguments)]
pub async fn evaluate_or_provision_license(
    pool: &PgPool,
    fp: &HardwareFingerprint,
    legacy_expected_serial: &str,
    is_production: bool,
    external_anchor: Option<&LocalLicenseAnchor>,
    now_utc: DateTime<Utc>,
    constant_time_cmp: fn(&str, &str) -> bool,
    license_public_key: &[u8; 32],
) -> Result<LicenseEvaluation, sqlx::Error> {
    let mut eval = LicenseEvaluation::from_fp(fp);
    eval.used_key_ids = load_used_key_ids(pool).await?;
    if let Some(anchor) = external_anchor {
        for &k in &anchor.used_key_ids {
            if !eval.used_key_ids.contains(&k) {
                eval.used_key_ids.push(k);
            }
        }
        eval.used_key_ids.sort_unstable();
    }

    let db_trial = sqlx::query_as::<_, TrialStateRow>(
        "SELECT trial_started_at
         FROM license_trial_state
         WHERE id = 1
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let earliest_trial_start: Option<DateTime<Utc>> = match (
        db_trial.as_ref().map(|t| t.trial_started_at),
        external_anchor.and_then(|a| a.trial_started_unix.map(unix_to_utc)),
    ) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    if let Some(ts) = earliest_trial_start {
        eval.trial_used = true;
        eval.trial_started_unix = Some(ts.timestamp());
    }

    let active = sqlx::query_as::<_, ActivationRow>(
        "SELECT id, serial_key, processor_id, hdd_id, license_mode, plan_code,
                machine_code, install_volume_id, data_volume_id, started_at, expires_at
         FROM system_activations
         WHERE is_activated = TRUE
         ORDER BY id DESC
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    if let Some(row) = active {
        if is_production && row.machine_code.is_none() && row.plan_code == "legacy" {
            // Legacy dev-activation row left behind by pre-beta.30 desktop installs:
            // deactivate cleanly and fall through to 14-day trial / anchor provisioning.
            sqlx::query("UPDATE system_activations SET is_activated = FALSE WHERE id = $1")
                .bind(row.id)
                .execute(pool)
                .await?;
        } else {
            let hw_ok = if let Some(ref stored_mc) = row.machine_code {
                stored_mc == &fp.machine_code
                    && row.processor_id.as_deref() == Some(fp.processor_id.as_str())
                    && row.install_volume_id.as_deref() == Some(fp.install_volume_id.as_str())
                    && row.data_volume_id.as_deref() == Some(fp.data_volume_id.as_str())
            } else if !is_production {
                constant_time_cmp(&row.serial_key, legacy_expected_serial)
                    && row.processor_id.as_deref() == Some(fp.processor_id.as_str())
                    && row.hdd_id.as_deref() == Some(fp.hdd_id.as_str())
            } else {
                false
            };

            if !hw_ok {
                sqlx::query("UPDATE system_activations SET is_activated = FALSE WHERE id = $1")
                    .bind(row.id)
                    .execute(pool)
                    .await?;
                eval.activated = false;
                eval.license_mode = "hardware_mismatch".to_string();
                eval.plan_code = row.plan_code;
                let (ar, en) = plan_labels_from_code(&eval.plan_code);
                eval.plan_label_ar = ar.to_string();
                eval.plan_label_en = en.to_string();
                eval.lock_reason = Some(
                    "تم رصد تغيير في المعالج أو نقل النظام/قاعدة البيانات إلى بارتشن مختلف. يرجى طلب مفتاح تفعيل جديد لهذا الجهاز."
                        .to_string(),
                );
                return Ok(eval);
            }

            // Cryptographically re-verify paid/lifetime activation rows against Ed25519
            // public key to detect direct SQL tampering in system_activations.
            if row.machine_code.is_some() && row.license_mode != "trial" {
                let verified_opt =
                    verify_signed_license(&row.serial_key, &fp.machine_code, license_public_key)
                        .ok();
                let mut tampered = false;
                match verified_opt {
                    None => tampered = true,
                    Some(ref v) => {
                        if v.plan == LicensePlan::ClockUnlockOnce
                            || row.plan_code != v.plan.plan_code()
                        {
                            tampered = true;
                        } else if v.plan == LicensePlan::Lifetime {
                            if row.license_mode != "lifetime" || row.expires_at.is_some() {
                                tampered = true;
                            }
                        } else if row.license_mode == "lifetime" || row.expires_at.is_none() {
                            tampered = true;
                        } else if let Some(actual_exp) = row.expires_at {
                            #[derive(FromRow)]
                            struct PaidHistoryRow {
                                serial_key: String,
                                started_at: DateTime<Utc>,
                            }
                            let history = sqlx::query_as::<_, PaidHistoryRow>(
                                "SELECT serial_key, started_at
                                 FROM system_activations
                                 WHERE machine_code = $1
                                   AND license_mode NOT IN ('trial', 'legacy')
                                 ORDER BY id ASC",
                            )
                            .bind(&fp.machine_code)
                            .fetch_all(pool)
                            .await?;

                            let mut seen_keys = HashSet::new();
                            let mut running_exp: Option<DateTime<Utc>> = earliest_trial_start
                                .map(|ts| ts.min(now_utc) + Duration::days(TRIAL_DURATION_DAYS));
                            for h in history {
                                if let Ok(hv) = verify_signed_license(
                                    &h.serial_key,
                                    &fp.machine_code,
                                    license_public_key,
                                ) {
                                    if hv.plan != LicensePlan::Lifetime
                                        && hv.plan != LicensePlan::ClockUnlockOnce
                                        && seen_keys.insert(hv.key_id)
                                    {
                                        let eff_start = h.started_at.min(now_utc);
                                        let base = match running_exp {
                                            Some(exp) if exp > eff_start => exp,
                                            _ => eff_start,
                                        };
                                        running_exp = Some(
                                            base + Duration::days(i64::from(
                                                hv.duration_days.max(1),
                                            )),
                                        );
                                    }
                                }
                            }
                            if let Some(max_exp) = running_exp {
                                if actual_exp > max_exp + Duration::hours(1) {
                                    tampered = true;
                                }
                            } else {
                                tampered = true;
                            }
                        }
                    }
                }

                if tampered {
                    sqlx::query("UPDATE system_activations SET is_activated = FALSE WHERE id = $1")
                        .bind(row.id)
                        .execute(pool)
                        .await?;
                    eval.activated = false;
                    eval.license_mode = "tampered".to_string();
                    eval.plan_code = row.plan_code;
                    let (ar, en) = plan_labels_from_code(&eval.plan_code);
                    eval.plan_label_ar = ar.to_string();
                    eval.plan_label_en = en.to_string();
                    eval.lock_reason = Some(
                        "تم رصد تلاعب في سجل الترخيص بقاعدة البيانات. يرجى إعادة إدخال مفتاح تفعيل رسمي موقّع."
                            .to_string(),
                    );
                    return Ok(eval);
                }
            }

            // For trial rows, always enforce the earliest trial start across DB + external anchors
            // and guard against future-dated trial starts written directly to DB.
            let effective_expires = if row.license_mode == "trial" {
                let clamped_earliest = if row.started_at > now_utc + Duration::minutes(10) {
                    earliest_trial_start.map(|t| t.min(now_utc))
                } else {
                    earliest_trial_start
                };
                if let Some(ts) = clamped_earliest {
                    let anchored_exp = ts + Duration::days(TRIAL_DURATION_DAYS);
                    Some(match row.expires_at {
                        Some(exp) => exp.min(anchored_exp),
                        None => anchored_exp,
                    })
                } else {
                    row.expires_at
                }
            } else {
                row.expires_at
            };

            eval.started_at = Some(row.started_at);
            eval.expires_at = effective_expires;
            eval.plan_code = row.plan_code;
            let (ar, en) = plan_labels_from_code(&eval.plan_code);
            eval.plan_label_ar = ar.to_string();
            eval.plan_label_en = en.to_string();

            if let Some(exp) = effective_expires {
                if now_utc > exp {
                    eval.activated = false;
                    eval.license_mode = "expired".to_string();
                    eval.days_remaining = Some(0);
                    eval.lock_reason = Some(if row.license_mode == "trial" {
                        "انتهت الفترة التجريبية المجانية (14 يوماً). يرجى إدخال مفتاح تفعيل مدفوع للمتابعة."
                            .to_string()
                    } else {
                        "انتهت صلاحية اشتراك النظام. يرجى إدخال مفتاح تجديد للاستمرار في العمل."
                            .to_string()
                    });
                    return Ok(eval);
                }
            }

            eval.activated = true;
            eval.license_mode = row.license_mode;
            eval.days_remaining = calc_days_remaining(effective_expires, now_utc);
            return Ok(eval);
        }
    }

    // No active row found in DB — check prior trial state / auto-provision 14-day trial in production
    if let Some(started) = earliest_trial_start {
        let expires = started + Duration::days(TRIAL_DURATION_DAYS);
        eval.started_at = Some(started);
        eval.expires_at = Some(expires);
        eval.plan_code = "trial_14d".to_string();
        eval.plan_label_ar = LicensePlan::Trial14d.label_ar().to_string();
        eval.plan_label_en = LicensePlan::Trial14d.label_en().to_string();
        eval.trial_used = true;
        eval.trial_started_unix = Some(started.timestamp());

        if now_utc <= expires && is_production {
            sqlx::query(
                "INSERT INTO license_trial_state (id, machine_code, trial_started_at, trial_expires_at, updated_at)
                 VALUES (1, $1, $2, $3, NOW())
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(&fp.machine_code)
            .bind(started)
            .bind(expires)
            .execute(pool)
            .await?;

            sqlx::query(
                "INSERT INTO system_activations
                 (serial_key, is_activated, activation_date, processor_id, hdd_id,
                  license_mode, plan_code, machine_code, install_volume_id, data_volume_id,
                  started_at, expires_at)
                 VALUES ('TRIAL-14D', TRUE, $1, $2, $3, 'trial', 'trial_14d', $4, $5, $6, $1, $7)",
            )
            .bind(started)
            .bind(&fp.processor_id)
            .bind(&fp.hdd_id)
            .bind(&fp.machine_code)
            .bind(&fp.install_volume_id)
            .bind(&fp.data_volume_id)
            .bind(expires)
            .execute(pool)
            .await?;

            eval.activated = true;
            eval.license_mode = "trial".to_string();
            eval.days_remaining = calc_days_remaining(Some(expires), now_utc);
        } else if now_utc > expires {
            eval.activated = false;
            eval.license_mode = "expired".to_string();
            eval.days_remaining = Some(0);
            eval.lock_reason = Some(
                "انتهت الفترة التجريبية المجانية (14 يوماً) على هذا الجهاز. يرجى إدخال مفتاح تفعيل مدفوع."
                    .to_string(),
            );
        }
        return Ok(eval);
    }

    if is_production {
        let expires = now_utc + Duration::days(TRIAL_DURATION_DAYS);
        let mut tx = pool.begin().await?;
        sqlx::query(
            "INSERT INTO license_trial_state (id, machine_code, trial_started_at, trial_expires_at, updated_at)
             VALUES (1, $1, $2, $3, NOW())
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&fp.machine_code)
        .bind(now_utc)
        .bind(expires)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO system_activations
             (serial_key, is_activated, activation_date, processor_id, hdd_id,
              license_mode, plan_code, machine_code, install_volume_id, data_volume_id,
              started_at, expires_at)
             VALUES ('TRIAL-14D', TRUE, $1, $2, $3, 'trial', 'trial_14d', $4, $5, $6, $1, $7)",
        )
        .bind(now_utc)
        .bind(&fp.processor_id)
        .bind(&fp.hdd_id)
        .bind(&fp.machine_code)
        .bind(&fp.install_volume_id)
        .bind(&fp.data_volume_id)
        .bind(expires)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        eval.activated = true;
        eval.license_mode = "trial".to_string();
        eval.plan_code = "trial_14d".to_string();
        eval.plan_label_ar = LicensePlan::Trial14d.label_ar().to_string();
        eval.plan_label_en = LicensePlan::Trial14d.label_en().to_string();
        eval.started_at = Some(now_utc);
        eval.expires_at = Some(expires);
        eval.days_remaining = Some(TRIAL_DURATION_DAYS);
        eval.trial_used = true;
        eval.trial_started_unix = Some(now_utc.timestamp());
    }

    Ok(eval)
}

pub async fn apply_signed_license(
    pool: &PgPool,
    fp: &HardwareFingerprint,
    verified: &VerifiedLicense,
    raw_serial: &str,
    external_anchor: Option<&LocalLicenseAnchor>,
    now_utc: DateTime<Utc>,
) -> Result<LicenseEvaluation, LicenseApplyError> {
    if verified.plan == LicensePlan::ClockUnlockOnce {
        return Err(LicenseApplyError::WrongKeyKind);
    }
    if verified.machine_code != fp.machine_code {
        return Err(LicenseApplyError::MachineMismatch);
    }
    if let Some(anchor) = external_anchor {
        if anchor.used_key_ids.contains(&verified.key_id) {
            return Err(LicenseApplyError::KeyAlreadyUsed);
        }
    }

    let mut tx = pool.begin().await?;

    let exists_key: Option<i64> =
        sqlx::query_scalar("SELECT id FROM used_license_keys WHERE key_id = $1 LIMIT 1")
            .bind(i64::from(verified.key_id))
            .fetch_optional(&mut *tx)
            .await?;
    if exists_key.is_some() {
        return Err(LicenseApplyError::KeyAlreadyUsed);
    }

    let current_exp: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
        "SELECT expires_at FROM system_activations
         WHERE is_activated = TRUE AND machine_code = $1
         ORDER BY id DESC
         LIMIT 1",
    )
    .bind(&fp.machine_code)
    .fetch_optional(&mut *tx)
    .await?;

    let new_expires = if verified.plan == LicensePlan::Lifetime {
        None
    } else {
        let base = match current_exp.flatten() {
            Some(exp) if exp > now_utc => exp,
            _ => now_utc,
        };
        Some(base + Duration::days(i64::from(verified.duration_days.max(1))))
    };

    let license_mode = if verified.plan == LicensePlan::Lifetime {
        "lifetime"
    } else {
        "paid"
    };
    let plan_code = verified.plan.plan_code();

    sqlx::query("UPDATE system_activations SET is_activated = FALSE WHERE is_activated = TRUE")
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO system_activations
         (serial_key, is_activated, activation_date, processor_id, hdd_id,
          license_mode, plan_code, machine_code, install_volume_id, data_volume_id,
          started_at, expires_at, key_id)
         VALUES ($1, TRUE, $2, $3, $4, $5, $6, $7, $8, $9, $2, $10, $11)",
    )
    .bind(raw_serial.trim())
    .bind(now_utc)
    .bind(&fp.processor_id)
    .bind(&fp.hdd_id)
    .bind(license_mode)
    .bind(plan_code)
    .bind(&fp.machine_code)
    .bind(&fp.install_volume_id)
    .bind(&fp.data_volume_id)
    .bind(new_expires)
    .bind(i64::from(verified.key_id))
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO used_license_keys (key_id, plan_code, machine_code)
         VALUES ($1, $2, $3)",
    )
    .bind(i64::from(verified.key_id))
    .bind(plan_code)
    .bind(&fp.machine_code)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO license_trial_state (id, machine_code, trial_started_at, trial_expires_at, updated_at)
         VALUES (1, $1, $2, $2, NOW())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&fp.machine_code)
    .bind(now_utc)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let mut eval = LicenseEvaluation::from_fp(fp);
    eval.activated = true;
    eval.license_mode = license_mode.to_string();
    eval.plan_code = plan_code.to_string();
    eval.plan_label_ar = verified.plan.label_ar().to_string();
    eval.plan_label_en = verified.plan.label_en().to_string();
    eval.started_at = Some(now_utc);
    eval.expires_at = new_expires;
    eval.days_remaining = calc_days_remaining(new_expires, now_utc);
    eval.trial_used = true;
    eval.trial_started_unix = external_anchor
        .and_then(|a| a.trial_started_unix)
        .or(Some(now_utc.timestamp()));
    eval.used_key_ids = load_used_key_ids(pool).await?;
    Ok(eval)
}

pub async fn apply_clock_unlock_key(
    pool: &PgPool,
    fp: &HardwareFingerprint,
    verified: &VerifiedLicense,
    now_unix: i64,
) -> Result<(), LicenseApplyError> {
    if verified.plan != LicensePlan::ClockUnlockOnce {
        return Err(LicenseApplyError::WrongKeyKind);
    }
    if verified.machine_code != fp.machine_code {
        return Err(LicenseApplyError::MachineMismatch);
    }
    let today = utc_to_day_index(unix_to_utc(now_unix));
    if today.abs_diff(verified.issued_day) > 3 {
        return Err(LicenseApplyError::ExpiredClockUnlockKey);
    }

    let mut tx = pool.begin().await?;
    let used: Option<i64> =
        sqlx::query_scalar("SELECT id FROM used_license_keys WHERE key_id = $1 LIMIT 1")
            .bind(i64::from(verified.key_id))
            .fetch_optional(&mut *tx)
            .await?;
    if used.is_some() {
        return Err(LicenseApplyError::KeyAlreadyUsed);
    }
    sqlx::query(
        "INSERT INTO used_license_keys (key_id, plan_code, machine_code)
         VALUES ($1, 'clock_unlock', $2)",
    )
    .bind(i64::from(verified.key_id))
    .bind(&fp.machine_code)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value, setting_description)
         VALUES ('last_valid_time', $1, 'آخر وقت صالح للنظام')
         ON CONFLICT (setting_key)
         DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
    )
    .bind(now_unix.to_string())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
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
