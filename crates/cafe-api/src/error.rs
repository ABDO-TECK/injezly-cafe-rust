use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use cafe_db::pos_repo::PosRepoError;
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct TechnicalErrorDetail {
    pub source: &'static str,
    pub code: &'static str,
    pub detail: String,
}

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("system clock rollback detected")]
    ClockTampered,
    #[error("{0}")]
    ClockTamperedDetail(String),
    #[error("invalid credentials")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("system is not activated")]
    NotActivated,
    #[error("{0}")]
    LicenseLocked(String),
    #[error("validation error: {0}")]
    Unprocessable(String),
    #[error("too many login attempts")]
    TooManyRequests(String),
    #[error("database not configured or unavailable")]
    DatabaseUnavailable,
    #[error("database error: {detail}")]
    Database {
        user_message: String,
        detail: String,
    },
    #[error("internal error: {0}")]
    Internal(String),
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut tech_detail: Option<TechnicalErrorDetail> = None;
        let (status, code, message) = match self {
            Self::ClockTampered => (
                StatusCode::BAD_REQUEST,
                "clock_tampered",
                "تم رصد تلاعب في ساعة النظام. يرجى ضبط الوقت الصحيح للمتابعة.".to_string(),
            ),
            Self::ClockTamperedDetail(msg) => (StatusCode::BAD_REQUEST, "clock_tampered", msg),
            Self::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, "unauthorized", msg),
            Self::Forbidden(msg) => (StatusCode::FORBIDDEN, "forbidden", msg),
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, "not_found", msg),
            Self::Conflict(msg) => (StatusCode::CONFLICT, "conflict", msg),
            Self::NotActivated => (
                StatusCode::FORBIDDEN,
                "system_not_activated",
                "النظام غير مفعّل. يرجى إدخال مفتاح التفعيل الصحيح.".to_string(),
            ),
            Self::LicenseLocked(msg) => (StatusCode::FORBIDDEN, "system_not_activated", msg),
            Self::Unprocessable(msg) => (StatusCode::UNPROCESSABLE_ENTITY, "validation_error", msg),
            Self::TooManyRequests(msg) => (StatusCode::TOO_MANY_REQUESTS, "too_many_requests", msg),
            Self::DatabaseUnavailable => {
                tech_detail = Some(TechnicalErrorDetail {
                    source: "database",
                    code: "database_unavailable",
                    detail: "Database pool is unavailable".to_string(),
                });
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "database_unavailable",
                    "قاعدة البيانات غير متاحة حالياً.".to_string(),
                )
            }
            Self::Database {
                user_message,
                detail,
            } => {
                tech_detail = Some(TechnicalErrorDetail {
                    source: "database",
                    code: "database_error",
                    detail,
                });
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "database_error",
                    user_message,
                )
            }
            Self::Internal(msg) => {
                tech_detail = Some(TechnicalErrorDetail {
                    source: "backend",
                    code: "internal_error",
                    detail: msg.clone(),
                });
                (StatusCode::INTERNAL_SERVER_ERROR, "internal_error", msg)
            }
        };

        let mut resp = (
            status,
            Json(ErrorBody {
                error: code,
                message,
            }),
        )
            .into_response();
        if let Some(detail) = tech_detail {
            resp.extensions_mut().insert(detail);
        }
        resp
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        let detail = err.to_string();
        tracing::error!("database error: {detail}");
        Self::Database {
            user_message: "خطأ في قاعدة البيانات".to_string(),
            detail,
        }
    }
}

impl From<PosRepoError> for ApiError {
    fn from(err: PosRepoError) -> Self {
        match err {
            PosRepoError::Validation(msg) | PosRepoError::InvalidTransition(msg) => {
                Self::Unprocessable(msg)
            }
            stock @ PosRepoError::InsufficientStock { .. } => {
                Self::Unprocessable(stock.to_string())
            }
            PosRepoError::Forbidden(msg) => Self::Forbidden(msg),
            PosRepoError::NotFound(msg) => Self::NotFound(msg),
            PosRepoError::Conflict(msg) => Self::Conflict(msg),
            PosRepoError::Database(e) => Self::from(e),
        }
    }
}
