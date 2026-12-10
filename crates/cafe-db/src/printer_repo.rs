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
    if !matches!(input.paper_width_mm, 58 | 80) {
        return Err(PosRepoError::Validation(
            "عرض الورق يجب أن يكون 58 أو 80 مم".to_string(),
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
                is_default, is_active, codepage, created_at, updated_at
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
                is_default, is_active, codepage, created_at, updated_at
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
                is_default, is_active, codepage, created_at, updated_at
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
            is_default, is_active, codepage
         )
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING id, branch_id, name, role, connection_type, print_mode, target,
                   paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
                   is_default, is_active, codepage, created_at, updated_at",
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
             updated_at = NOW()
         WHERE id = $14 AND branch_id = $15
         RETURNING id, branch_id, name, role, connection_type, print_mode, target,
                   paper_width_mm, copies, auto_cut, open_cash_drawer, auto_print,
                   is_default, is_active, codepage, created_at, updated_at",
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
    Ok(val.unwrap_or_default())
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
