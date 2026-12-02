use cafe_domain::UserRole;
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, FromRow)]
pub struct UserRecord {
    pub id: i64,
    pub username: String,
    pub password: String,
    pub role: String,
    pub branch_id: Option<i64>,
    pub branch_name: Option<String>,
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthUser {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub email: String,
    pub role: UserRole,
    pub branch_id: Option<i64>,
    pub branch_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BranchSummary {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub phone: Option<String>,
}

pub fn parse_role(role: &str) -> Option<UserRole> {
    match role {
        "owner" => Some(UserRole::Owner),
        "branch_manager" => Some(UserRole::BranchManager),
        "employee" => Some(UserRole::Employee),
        "cashier" => Some(UserRole::Cashier),
        "waiter" => Some(UserRole::Waiter),
        _ => None,
    }
}

impl UserRecord {
    pub fn into_auth_user(self) -> Option<AuthUser> {
        let role = parse_role(&self.role)?;
        Some(AuthUser {
            id: self.id,
            username: self.username,
            name: self.name,
            email: self.email,
            role,
            branch_id: self.branch_id,
            branch_name: self.branch_name,
        })
    }
}

pub async fn find_active_user_by_username(
    pool: &PgPool,
    username: &str,
) -> Result<Option<UserRecord>, sqlx::Error> {
    sqlx::query_as::<_, UserRecord>(
        "SELECT u.id, u.username, u.password, u.role, u.branch_id, b.name AS branch_name, u.name, u.email
         FROM users u
         LEFT JOIN branches b ON b.id = u.branch_id
         WHERE u.username = $1 AND u.deleted_at IS NULL
         LIMIT 1",
    )
    .bind(username)
    .fetch_optional(pool)
    .await
}

pub async fn update_user_password(
    pool: &PgPool,
    user_id: i64,
    new_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET password = $1, updated_at = NOW() WHERE id = $2")
        .bind(new_hash)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn create_session(
    pool: &PgPool,
    user_id: i64,
    token_hash: &str,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
    ttl_hours: i64,
) -> Result<DateTime<Utc>, sqlx::Error> {
    let expires_at = Utc::now() + Duration::hours(ttl_hours);
    sqlx::query(
        "INSERT INTO user_sessions (user_id, token_hash, ip_address, user_agent, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id)
    .bind(token_hash)
    .bind(ip_address)
    .bind(user_agent)
    .bind(expires_at)
    .execute(pool)
    .await?;
    Ok(expires_at)
}

#[derive(Debug, FromRow)]
struct SessionUserRow {
    id: i64,
    username: String,
    role: String,
    branch_id: Option<i64>,
    branch_name: Option<String>,
    name: String,
    email: String,
}

pub async fn find_session_user(
    pool: &PgPool,
    token_hash: &str,
) -> Result<Option<AuthUser>, sqlx::Error> {
    let row = sqlx::query_as::<_, SessionUserRow>(
        "SELECT u.id, u.username, u.role, u.branch_id, b.name AS branch_name, u.name, u.email
         FROM user_sessions s
         INNER JOIN users u ON u.id = s.user_id
         LEFT JOIN branches b ON b.id = u.branch_id
         WHERE s.token_hash = $1
           AND s.expires_at > NOW()
           AND u.deleted_at IS NULL
         LIMIT 1",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await?;

    if row.is_some() {
        sqlx::query("UPDATE user_sessions SET last_activity = NOW() WHERE token_hash = $1")
            .bind(token_hash)
            .execute(pool)
            .await?;
    }

    Ok(row.and_then(|r| {
        parse_role(&r.role).map(|role| AuthUser {
            id: r.id,
            username: r.username,
            name: r.name,
            email: r.email,
            role,
            branch_id: r.branch_id,
            branch_name: r.branch_name,
        })
    }))
}

pub async fn list_branches_for_user(
    pool: &PgPool,
    role: UserRole,
    branch_id: Option<i64>,
) -> Result<Vec<BranchSummary>, sqlx::Error> {
    if role == UserRole::Owner {
        sqlx::query_as::<_, BranchSummary>(
            "SELECT id, name, address, phone FROM branches ORDER BY id ASC",
        )
        .fetch_all(pool)
        .await
    } else if let Some(bid) = branch_id {
        sqlx::query_as::<_, BranchSummary>(
            "SELECT id, name, address, phone FROM branches WHERE id = $1 ORDER BY id ASC",
        )
        .bind(bid)
        .fetch_all(pool)
        .await
    } else {
        Ok(Vec::new())
    }
}

pub async fn delete_session(pool: &PgPool, token_hash: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM user_sessions WHERE token_hash = $1")
        .bind(token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn delete_all_user_sessions(pool: &PgPool, user_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM user_sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn log_activity(
    pool: &PgPool,
    user_id: i64,
    action: &str,
    details: Option<&str>,
    ip_address: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO activity_log (user_id, action, details, ip_address)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(action)
    .bind(details)
    .bind(ip_address)
    .execute(pool)
    .await?;
    Ok(())
}
