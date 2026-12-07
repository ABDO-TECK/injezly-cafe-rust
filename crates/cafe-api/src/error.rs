use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use cafe_db::pos_repo::PosRepoError;
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("system clock rollback detected")]
    ClockTampered,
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
    #[error("validation error: {0}")]
    Unprocessable(String),
    #[error("too many login attempts")]
    TooManyRequests(String),
    #[error("database not configured or unavailable")]
    DatabaseUnavailable,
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
        let (status, code, message) = match self {
            Self::ClockTampered => (
                StatusCode::BAD_REQUEST,
                "clock_tampered",
                "تم رصد تلاعب في ساعة النظام. يرجى ضبط الوقت الصحيح للمتابعة.".to_string(),
            ),
            Self::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, "unauthorized", msg),
            Self::Forbidden(msg) => (StatusCode::FORBIDDEN, "forbidden", msg),
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, "not_found", msg),
            Self::Conflict(msg) => (StatusCode::CONFLICT, "conflict", msg),
            Self::NotActivated => (
                StatusCode::FORBIDDEN,
                "system_not_activated",
                "النظام غير مفعّل. يرجى إدخال مفتاح التفعيل الصحيح.".to_string(),
            ),
            Self::Unprocessable(msg) => (StatusCode::UNPROCESSABLE_ENTITY, "validation_error", msg),
            Self::TooManyRequests(msg) => (StatusCode::TOO_MANY_REQUESTS, "too_many_requests", msg),
            Self::DatabaseUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "database_unavailable",
                "قاعدة البيانات غير متاحة حالياً.".to_string(),
            ),
            Self::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error", msg),
        };

        (
            status,
            Json(ErrorBody {
                error: code,
                message,
            }),
        )
            .into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        tracing::error!("database error: {err}");
        Self::Internal("خطأ في قاعدة البيانات".to_string())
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
