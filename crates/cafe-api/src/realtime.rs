use crate::auth::extract_token_from_headers;
use crate::error::ApiError;
use crate::pos::resolve_branch_scope_user;
use crate::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Query, State};
use axum::http::request::Parts;
use axum::response::Response;
use cafe_db::auth_repo::find_session_user;
use cafe_db::system_repo::{
    is_system_activated, validate_and_update_monotonic_clock, ClockStatus,
};
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::tokens::hash_session_token;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::sync::{broadcast, RwLock};

#[derive(Debug, Clone, Serialize)]
pub struct RealtimeEvent {
    pub event: String,
    pub branch_id: i64,
    pub entity_id: i64,
    pub status: Option<String>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Default)]
pub struct RealtimeHub {
    channels: RwLock<HashMap<i64, broadcast::Sender<RealtimeEvent>>>,
}

impl RealtimeHub {
    pub async fn subscribe(&self, branch_id: i64) -> broadcast::Receiver<RealtimeEvent> {
        {
            let guard = self.channels.read().await;
            if let Some(tx) = guard.get(&branch_id) {
                return tx.subscribe();
            }
        }

        let mut guard = self.channels.write().await;
        let tx = guard
            .entry(branch_id)
            .or_insert_with(|| broadcast::channel(128).0);
        tx.subscribe()
    }

    pub async fn publish(
        &self,
        branch_id: i64,
        event: &str,
        entity_id: i64,
        status: Option<&str>,
    ) {
        let tx_opt = {
            let guard = self.channels.read().await;
            guard.get(&branch_id).cloned()
        };

        if let Some(tx) = tx_opt {
            let payload = RealtimeEvent {
                event: event.to_string(),
                branch_id,
                entity_id,
                status: status.map(ToString::to_string),
                timestamp: Utc::now(),
            };
            let _ = tx.send(payload);
        }
    }
}

#[derive(Deserialize)]
pub struct WsBranchQuery {
    pub branch_id: Option<i64>,
    pub token: Option<String>,
}

pub struct WsBranchAuth {
    pub user_id: i64,
    pub role: String,
    pub branch_id: i64,
}

impl FromRequestParts<AppState> for WsBranchAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

        let fp = read_hardware_fingerprint();
        let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
        let activated = is_system_activated(
            pool,
            &expected_serial,
            &fp.processor_id,
            &fp.hdd_id,
            verify_serial_constant_time,
        )
        .await?;
        if !activated {
            return Err(ApiError::NotActivated);
        }

        let clock = validate_and_update_monotonic_clock(pool, Utc::now().timestamp()).await?;
        if matches!(clock, ClockStatus::RolledBack { .. }) {
            return Err(ApiError::ClockTampered);
        }

        let Query(query) = Query::<WsBranchQuery>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::Unprocessable("معاملات اتصال WebSocket غير صالحة".to_string()))?;

        let raw_token = query
            .token
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| extract_token_from_headers(&parts.headers))
            .ok_or_else(|| ApiError::Unauthorized("يجب تسجيل الدخول أولاً".to_string()))?;

        let token_hash = hash_session_token(&raw_token);
        let user = find_session_user(pool, &token_hash)
            .await?
            .ok_or_else(|| {
                ApiError::Unauthorized("انتهت صلاحية الجلسة أو غير صالحة".to_string())
            })?;

        let branch_id = resolve_branch_scope_user(&user, query.branch_id)?;
        Ok(Self {
            user_id: user.id,
            role: user.role.as_str().to_string(),
            branch_id,
        })
    }
}

pub async fn ws_branch_handler(
    State(state): State<AppState>,
    auth: WsBranchAuth,
    ws: WebSocketUpgrade,
) -> Response {
    let rx = state.realtime.subscribe(auth.branch_id).await;
    ws.on_upgrade(move |socket| async move {
        handle_branch_socket(socket, rx, auth.branch_id, auth.user_id, auth.role).await;
    })
}

async fn handle_branch_socket(
    mut socket: WebSocket,
    mut rx: broadcast::Receiver<RealtimeEvent>,
    branch_id: i64,
    user_id: i64,
    role: String,
) {
    let connected = RealtimeEvent {
        event: "connected".to_string(),
        branch_id,
        entity_id: user_id,
        status: Some(role),
        timestamp: Utc::now(),
    };
    if let Ok(json) = serde_json::to_string(&connected) {
        if socket.send(Message::Text(json.into())).await.is_err() {
            return;
        }
    }

    loop {
        tokio::select! {
            recv = rx.recv() => {
                match recv {
                    Ok(ev) => {
                        if let Ok(json) = serde_json::to_string(&ev) {
                            if socket.send(Message::Text(json.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Ping(payload))) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    _ => {}
                }
            }
        }
    }
}
