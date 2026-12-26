use crate::pos_repo::PosRepoError;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PrinterRow {
    pub id: i64,
    pub branch_id: i64,
    pub name: String,
    pub role: String,
    pub connection_type: String,
    pub print_mode: String,
    pub target: String,
    pub paper_width_mm: i32,
    pub copies: i32,
    pub auto_cut: bool,
    pub open_cash_drawer: bool,
    pub auto_print: bool,
    pub is_default: bool,
    pub is_active: bool,
    pub codepage: i32,
    pub driver_name: String,
    pub printer_kind: String,
    pub auto_layout: bool,
    pub printable_width_mm: i32,
    pub font_size_px: i32,
    pub font_weight: i32,
    pub border_width_pt: f64,
    pub margin_mm: i32,
    pub print_scale: i32,
    pub line_height_pct: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PrintJobRow {
    pub id: i64,
    pub branch_id: i64,
    pub printer_id: Option<i64>,
    pub printer_name: String,
    pub job_type: String,
    pub reference_id: Option<i64>,
    pub status: String,
    pub bytes_count: i32,
    pub error_message: Option<String>,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct UpsertPrinterInput {
    pub name: String,
    pub role: String,
    pub connection_type: String,
    pub print_mode: String,
    pub target: String,
    pub paper_width_mm: i32,
    pub copies: i32,
    pub auto_cut: bool,
    pub open_cash_drawer: bool,
    pub auto_print: bool,
    pub is_default: bool,
    pub is_active: bool,
    pub codepage: i32,
    pub driver_name: String,
    pub printer_kind: String,
    pub auto_layout: bool,
    pub printable_width_mm: i32,
    pub font_size_px: i32,
    pub font_weight: i32,
    pub border_width_pt: f64,
    pub margin_mm: i32,
    pub print_scale: i32,
    pub line_height_pct: i32,
}

#[derive(Debug, Clone)]
pub struct RecordPrintJobInput {
    pub branch_id: i64,
    pub printer_id: Option<i64>,
    pub printer_name: String,
    pub job_type: String,
    pub reference_id: Option<i64>,
    pub status: String,
    pub bytes_count: i32,
    pub error_message: Option<String>,
    pub created_by: Option<i64>,
}

fn validate_printer_input(input: &UpsertPrinterInput) -> Result<String, PosRepoError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الطابعة مطلوب".to_string()));
    }
    if !matches!(input.role.trim(), "receipt" | "kitchen" | "bar" | "both") {
        return Err(PosRepoError::Validation(
            "دور الطابعة يجب أن يكون receipt أو kitchen أو bar أو both".to_string(),
        ));
    }
    if !matches!(
        input.connection_type.trim(),
        "network_tcp" | "windows_spooler" | "raw_device" | "preview_only"
    ) {
        return Err(PosRepoError::Validation("نوع الاتصال غير مدعوم".to_string()));
    }
    if !matches!(input.print_mode.trim(), "html_silent" | "escpos_raw") {
        return Err(PosRepoError::Validation(
            "وضع الطباعة يجب أن يكون html_silent أو escpos_raw".to_string(),
        ));
    }
    if input.connection_type.trim() != "preview_only" && input.target.trim().is_empty() {
        return Err(PosRepoError::Validation(
            "هدف الاتصال (IP/Port أو اسم طابعة ويندوز أو مسار الجهاز) مطلوب".to_string(),
        ));
    }
    if !(40..=250).contains(&input.paper_width_mm) {
        return Err(PosRepoError::Validation(
            "عرض الورق يجب أن يكون بين 40 و250 مم".to_string(),
        ));
    }
    if !matches!(
        input.printer_kind.trim(),
        "thermal_80" | "thermal_58" | "a4_office" | "pdf_virtual"
    ) {
        return Err(PosRepoError::Validation(
            "تصنيف الطابعة غير مدعوم".to_string(),
        ));
    }
    if !(35..=250).contains(&input.printable_width_mm) {
        return Err(PosRepoError::Validation(
            "عرض منطقة الطباعة الفعلي يجب أن يكون بين 35 و250 مم".to_string(),
        ));
    }
    if !(7..=20).contains(&input.font_size_px) {
        return Err(PosRepoError::Validation(
            "حجم الخط يجب أن يكون بين 7 و20 بكسل".to_string(),
        ));
    }
    if !matches!(input.font_weight, 400 | 500 | 600 | 700 | 800 | 900) {
        return Err(PosRepoError::Validation(
            "سمك الخط يجب أن يكون بين 400 و900".to_string(),
        ));
    }
    if !(0.25..=3.0).contains(&input.border_width_pt) {
        return Err(PosRepoError::Validation(
            "سمك الحدود يجب أن يكون بين 0.25 و3.0 نقطة".to_string(),
        ));
    }
    if !(0..=15).contains(&input.margin_mm) {
        return Err(PosRepoError::Validation(
            "الهوامش يجب أن تكون بين 0 و15 مم".to_string(),
        ));
    }
    if !(50..=150).contains(&input.print_scale) {
        return Err(PosRepoError::Validation(
            "نسبة حجم الطباعة يجب أن تكون بين 50% و150%".to_string(),
        ));
    }
    if !(100..=180).contains(&input.line_height_pct) {
        return Err(PosRepoError::Validation(
            "تباعد الأسطر يجب أن يكون بين 100% و180%".to_string(),
        ));
    }
    if !(1..=5).contains(&input.copies) {
        return Err(PosRepoError::Validation(
            "عدد النسخ يجب أن يكون بين 1 و5".to_string(),
        ));
    }
    if !(0..=255).contains(&input.codepage) {
        return Err(PosRepoError::Validation(
            "ترميز الحروف Codepage يجب أن يكون بين 0 و255".to_string(),
        ));
    }
    Ok(name)
}

pub async fn list_branch_printers(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<PrinterRow>, PosRepoError> {
    let rows = sqlx::query_as::<_, PrinterRow>(
        "SELECT id, branch_id, name, role, connection_type, print_mode, target,
                paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
                is_default, is_active, codepage, driver_name, printer_kind, auto_layout,
                printable_width_mm, font_size_px, font_weight, border_width_pt,
                margin_mm, print_scale, line_height_pct, created_at, updated_at
         FROM printers
         WHERE branch_id = $1
         ORDER BY is_default DESC, id ASC",
    )
    .bind(branch_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_branch_printer(
    pool: &PgPool,
    branch_id: i64,
    printer_id: i64,
) -> Result<PrinterRow, PosRepoError> {
    sqlx::query_as::<_, PrinterRow>(
        "SELECT id, branch_id, name, role, connection_type, print_mode, target,
                paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
                is_default, is_active, codepage, driver_name, printer_kind, auto_layout,
                printable_width_mm, font_size_px, font_weight, border_width_pt,
                margin_mm, print_scale, line_height_pct, created_at, updated_at
         FROM printers
         WHERE id = $1 AND branch_id = $2
         LIMIT 1",
    )
    .bind(printer_id)
    .bind(branch_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطابعة غير موجودة في هذا الفرع".to_string()))
}

pub async fn resolve_default_printer(
    pool: &PgPool,
    branch_id: i64,
    desired_role: &str,
) -> Result<Option<PrinterRow>, PosRepoError> {
    let row = sqlx::query_as::<_, PrinterRow>(
        "SELECT id, branch_id, name, role, connection_type, print_mode, target,
                paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
                is_default, is_active, codepage, driver_name, printer_kind, auto_layout,
                printable_width_mm, font_size_px, font_weight, border_width_pt,
                margin_mm, print_scale, line_height_pct, created_at, updated_at
         FROM printers
         WHERE branch_id = $1
           AND is_active = TRUE
           AND (role = $2 OR role = 'both')
         ORDER BY is_default DESC, CASE WHEN role = $2 THEN 0 ELSE 1 END ASC, id ASC
         LIMIT 1",
    )
    .bind(branch_id)
    .bind(desired_role)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn create_branch_printer(
    pool: &PgPool,
    branch_id: i64,
    input: UpsertPrinterInput,
) -> Result<PrinterRow, PosRepoError> {
    let name = validate_printer_input(&input)?;
    let role = input.role.trim();
    let conn_type = input.connection_type.trim();
    let print_mode = input.print_mode.trim();
    let target = input.target.trim();
    let driver_name = input.driver_name.trim();
    let printer_kind = input.printer_kind.trim();

    let mut tx = pool.begin().await?;

    if input.is_default {
        sqlx::query(
            "UPDATE printers
             SET is_default = FALSE, updated_at = NOW()
             WHERE branch_id = $1 AND (role = $2 OR $2 = 'both' OR role = 'both')",
        )
        .bind(branch_id)
        .bind(role)
        .execute(&mut *tx)
        .await?;
    }

    let inserted = sqlx::query_as::<_, PrinterRow>(
        "INSERT INTO printers (
            branch_id, name, role, connection_type, print_mode, target,
            paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
            is_default, is_active, codepage, driver_name, printer_kind, auto_layout,
            printable_width_mm, font_size_px, font_weight, border_width_pt,
            margin_mm, print_scale, line_height_pct
         )
         VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8, $9, $10, $11,
            $12, $13, $14, $15, $16, $17,
            $18, $19, $20, $21,
            $22, $23, $24
         )
         RETURNING id, branch_id, name, role, connection_type, print_mode, target,
                   paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
                   is_default, is_active, codepage, driver_name, printer_kind, auto_layout,
                   printable_width_mm, font_size_px, font_weight, border_width_pt,
                   margin_mm, print_scale, line_height_pct, created_at, updated_at",
    )
    .bind(branch_id)
    .bind(&name)
    .bind(role)
    .bind(conn_type)
    .bind(print_mode)
    .bind(target)
    .bind(input.paper_width_mm)
    .bind(input.copies)
    .bind(input.auto_cut)
    .bind(input.open_cash_drawer)
    .bind(input.auto_print)
    .bind(input.is_default)
    .bind(input.is_active)
    .bind(input.codepage)
    .bind(driver_name)
    .bind(printer_kind)
    .bind(input.auto_layout)
    .bind(input.printable_width_mm)
    .bind(input.font_size_px)
    .bind(input.font_weight)
    .bind(input.border_width_pt)
    .bind(input.margin_mm)
    .bind(input.print_scale)
    .bind(input.line_height_pct)
    .fetch_one(&mut *tx)
    .await;

    let row = match inserted {
        Ok(r) => r,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(PosRepoError::Conflict(
                "يوجد طابعة أخرى بنفس الاسم في هذا الفرع".to_string(),
            ));
        }
        Err(err) => return Err(PosRepoError::Database(err)),
    };

    tx.commit().await?;
    Ok(row)
}

pub async fn update_branch_printer(
    pool: &PgPool,
    branch_id: i64,
    printer_id: i64,
    input: UpsertPrinterInput,
) -> Result<PrinterRow, PosRepoError> {
    let name = validate_printer_input(&input)?;
    let role = input.role.trim();
    let conn_type = input.connection_type.trim();
    let print_mode = input.print_mode.trim();
    let target = input.target.trim();
    let driver_name = input.driver_name.trim();
    let printer_kind = input.printer_kind.trim();

    let mut tx = pool.begin().await?;

    let exists: Option<i64> =
        sqlx::query_scalar("SELECT id FROM printers WHERE id = $1 AND branch_id = $2 LIMIT 1")
            .bind(printer_id)
            .bind(branch_id)
            .fetch_optional(&mut *tx)
            .await?;

    if exists.is_none() {
        return Err(PosRepoError::NotFound(
            "الطابعة غير موجودة في هذا الفرع".to_string(),
        ));
    }

    if input.is_default {
        sqlx::query(
            "UPDATE printers
             SET is_default = FALSE, updated_at = NOW()
             WHERE branch_id = $1 AND id <> $2 AND (role = $3 OR $3 = 'both' OR role = 'both')",
        )
        .bind(branch_id)
        .bind(printer_id)
        .bind(role)
        .execute(&mut *tx)
        .await?;
    }

    let updated = sqlx::query_as::<_, PrinterRow>(
        "UPDATE printers
         SET name = $1,
             role = $2,
             connection_type = $3,
             print_mode = $4,
             target = $5,
             paper_width_mm = $6,
             copies = $7,
             auto_cut = $8,
             open_cash_drawer = $9,
             auto_print = $10,
             is_default = $11,
             is_active = $12,
             codepage = $13,
             driver_name = $14,
             printer_kind = $15,
             auto_layout = $16,
             printable_width_mm = $17,
             font_size_px = $18,
             font_weight = $19,
             border_width_pt = $20,
             margin_mm = $21,
             print_scale = $22,
             line_height_pct = $23,
             updated_at = NOW()
         WHERE id = $24 AND branch_id = $25
         RETURNING id, branch_id, name, role, connection_type, print_mode, target,
                   paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
                   is_default, is_active, codepage, driver_name, printer_kind, auto_layout,
                   printable_width_mm, font_size_px, font_weight, border_width_pt,
                   margin_mm, print_scale, line_height_pct, created_at, updated_at",
    )
    .bind(&name)
    .bind(role)
    .bind(conn_type)
    .bind(print_mode)
    .bind(target)
    .bind(input.paper_width_mm)
    .bind(input.copies)
    .bind(input.auto_cut)
    .bind(input.open_cash_drawer)
    .bind(input.auto_print)
    .bind(input.is_default)
    .bind(input.is_active)
    .bind(input.codepage)
    .bind(driver_name)
    .bind(printer_kind)
    .bind(input.auto_layout)
    .bind(input.printable_width_mm)
    .bind(input.font_size_px)
    .bind(input.font_weight)
    .bind(input.border_width_pt)
    .bind(input.margin_mm)
    .bind(input.print_scale)
    .bind(input.line_height_pct)
    .bind(printer_id)
    .bind(branch_id)
    .fetch_one(&mut *tx)
    .await;

    let row = match updated {
        Ok(r) => r,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(PosRepoError::Conflict(
                "يوجد طابعة أخرى بنفس الاسم في هذا الفرع".to_string(),
            ));
        }
        Err(err) => return Err(PosRepoError::Database(err)),
    };

    tx.commit().await?;
    Ok(row)
}

pub async fn delete_branch_printer(
    pool: &PgPool,
    branch_id: i64,
    printer_id: i64,
) -> Result<String, PosRepoError> {
    let deleted_name: Option<String> =
        sqlx::query_scalar("DELETE FROM printers WHERE id = $1 AND branch_id = $2 RETURNING name")
            .bind(printer_id)
            .bind(branch_id)
            .fetch_optional(pool)
            .await?;

    deleted_name
        .ok_or_else(|| PosRepoError::NotFound("الطابعة غير موجودة في هذا الفرع".to_string()))
}

pub async fn record_print_job(
    pool: &PgPool,
    input: RecordPrintJobInput,
) -> Result<PrintJobRow, PosRepoError> {
    let row = sqlx::query_as::<_, PrintJobRow>(
        "INSERT INTO print_jobs (
            branch_id, printer_id, printer_name, job_type, reference_id,
            status, bytes_count, error_message, created_by
         )
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING id, branch_id, printer_id, printer_name, job_type, reference_id,
                   status, bytes_count, error_message, created_by, created_at",
    )
    .bind(input.branch_id)
    .bind(input.printer_id)
    .bind(&input.printer_name)
    .bind(&input.job_type)
    .bind(input.reference_id)
    .bind(&input.status)
    .bind(input.bytes_count)
    .bind(input.error_message.as_deref())
    .bind(input.created_by)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn list_branch_print_jobs(
    pool: &PgPool,
    branch_id: i64,
    limit: i64,
) -> Result<Vec<PrintJobRow>, PosRepoError> {
    let capped = limit.clamp(1, 200);
    let rows = sqlx::query_as::<_, PrintJobRow>(
        "SELECT id, branch_id, printer_id, printer_name, job_type, reference_id,
                status, bytes_count, error_message, created_by, created_at
         FROM print_jobs
         WHERE branch_id = $1
         ORDER BY created_at DESC, id DESC
         LIMIT $2",
    )
    .bind(branch_id)
    .bind(capped)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_qr_code_url(pool: &PgPool) -> Result<String, PosRepoError> {
    let val: Option<String> = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'qr_code_url' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .flatten();
    Ok(val
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://injezly.com/".to_string()))
}

pub async fn get_branch_name(pool: &PgPool, branch_id: i64) -> Result<String, PosRepoError> {
    let name: Option<String> =
        sqlx::query_scalar("SELECT name FROM branches WHERE id = $1 LIMIT 1")
            .bind(branch_id)
            .fetch_optional(pool)
            .await?;
    name.ok_or_else(|| PosRepoError::NotFound("الفرع غير موجود".to_string()))
}

pub async fn get_branch_contact_info(
    pool: &PgPool,
    branch_id: i64,
) -> Result<(String, String, Option<String>), PosRepoError> {
    let info: Option<(String, String, Option<String>)> =
        sqlx::query_as("SELECT name, address, phone FROM branches WHERE id = $1 LIMIT 1")
            .bind(branch_id)
            .fetch_optional(pool)
            .await?;
    info.ok_or_else(|| PosRepoError::NotFound("الفرع غير موجود".to_string()))
}
