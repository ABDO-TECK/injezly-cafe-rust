use crate::auth::extract_token_from_headers;
use crate::error::ApiError;
use crate::pos::resolve_branch_scope_user;
use crate::remote_access::{
    classify_client_ip, enforce_remote_access_for_role, extract_client_ip, load_remote_policy,
};
use crate::AppState;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, FromRequestParts, Query, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::request::Parts;
use axum::http::{Method, Request};
use axum::response::Response;
use axum::Router;
use cafe_db::auth_repo::{find_session_user, AuthUser};
use cafe_db::system_repo::{is_system_activated, validate_and_update_monotonic_clock, ClockStatus};
use cafe_domain::UserRole;
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::tokens::hash_session_token;
use chrono::{DateTime, Utc};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use tokio::sync::{broadcast, mpsc, RwLock};
use tower::ServiceExt;

const MAX_WS_RPC_BODY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct RealtimeEvent {
    pub event: String,
    pub branch_id: i64,
    pub entity_id: i64,
    pub status: Option<String>,
    pub timestamp: DateTime<Utc>,
}

pub struct RealtimeHub {
    channels: RwLock<HashMap<i64, broadcast::Sender<RealtimeEvent>>>,
    global_tx: broadcast::Sender<RealtimeEvent>,
    all_branches_tx: broadcast::Sender<RealtimeEvent>,
}

impl RealtimeHub {
    pub fn new() -> Self {
        let (global_tx, _) = broadcast::channel(256);
        let (all_branches_tx, _) = broadcast::channel(512);
        Self {
            channels: RwLock::new(HashMap::new()),
            global_tx,
            all_branches_tx,
        }
    }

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

    pub fn subscribe_global(&self) -> broadcast::Receiver<RealtimeEvent> {
        self.global_tx.subscribe()
    }

    pub fn subscribe_all_branches(&self) -> broadcast::Receiver<RealtimeEvent> {
        self.all_branches_tx.subscribe()
    }

    pub async fn publish(&self, branch_id: i64, event: &str, entity_id: i64, status: Option<&str>) {
        let payload = RealtimeEvent {
            event: event.to_string(),
            branch_id,
            entity_id,
            status: status.map(ToString::to_string),
            timestamp: Utc::now(),
        };

        let tx_opt = {
            let guard = self.channels.read().await;
            guard.get(&branch_id).cloned()
        };

        if let Some(tx) = tx_opt {
            let _ = tx.send(payload.clone());
        }
        let _ = self.all_branches_tx.send(payload);
    }

    pub async fn publish_global(&self, event: &str, entity_id: i64, status: Option<&str>) {
        let payload = RealtimeEvent {
            event: event.to_string(),
            branch_id: 0,
            entity_id,
            status: status.map(ToString::to_string),
            timestamp: Utc::now(),
        };

        let _ = self.global_tx.send(payload.clone());

        // Forward global updates to legacy /ws/branch subscribers as well.
        let branch_senders: Vec<broadcast::Sender<RealtimeEvent>> = {
            let guard = self.channels.read().await;
            guard.values().cloned().collect()
        };
        for tx in branch_senders {
            let _ = tx.send(payload.clone());
        }
    }
}

impl Default for RealtimeHub {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Deserialize)]
pub struct WsBranchQuery {
    pub branch_id: Option<i64>,
    pub token: Option<String>,
}

async fn authenticate_ws_parts(
    parts: &mut Parts,
    state: &AppState,
) -> Result<(WsBranchQuery, String, AuthUser, IpAddr), ApiError> {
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
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| extract_token_from_headers(&parts.headers))
        .ok_or_else(|| ApiError::Unauthorized("يجب تسجيل الدخول أولاً".to_string()))?;

    let token_hash = hash_session_token(&raw_token);
    let user = find_session_user(pool, &token_hash)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("انتهت صلاحية الجلسة أو غير صالحة".to_string()))?;

    let peer_ip = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let client_ip = extract_client_ip(peer_ip, &parts.headers);
    let policy = load_remote_policy(state).await?;
    let origin = classify_client_ip(client_ip, &policy.custom_cidrs);
    enforce_remote_access_for_role(
        origin,
        &policy,
        user.role,
        &parts.method,
        parts.uri.path(),
    )?;

    Ok((query, raw_token, user, client_ip))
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
        let (query, _raw_token, user, _client_ip) = authenticate_ws_parts(parts, state).await?;
        let branch_id = resolve_branch_scope_user(&user, query.branch_id)?;
        Ok(Self {
            user_id: user.id,
            role: user.role.as_str().to_string(),
            branch_id,
        })
    }
}

pub struct WsAppAuth {
    pub user_id: i64,
    pub role: String,
    pub is_owner: bool,
    pub initial_branch_id: Option<i64>,
    pub raw_token: String,
    pub client_ip: IpAddr,
}

impl FromRequestParts<AppState> for WsAppAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let (query, raw_token, user, client_ip) = authenticate_ws_parts(parts, state).await?;
        let is_owner = user.role == UserRole::Owner;
        let initial_branch_id = if is_owner {
            query.branch_id
        } else {
            Some(resolve_branch_scope_user(&user, query.branch_id)?)
        };

        Ok(Self {
            user_id: user.id,
            role: user.role.as_str().to_string(),
            is_owner,
            initial_branch_id,
            raw_token,
            client_ip,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct WsRpcRequest {
    pub id: String,
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub body: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WsRpcResponse {
    pub id: String,
    pub status: u16,
    pub body: Value,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WsClientFrame {
    RpcReq {
        id: String,
        method: String,
        path: String,
        #[serde(default)]
        body: Option<Value>,
    },
    Subscribe {
        branch_id: Option<i64>,
    },
    Ping,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WsServerFrame {
    Connected {
        user_id: i64,
        role: String,
        branch_id: Option<i64>,
        timestamp: DateTime<Utc>,
    },
    Subscribed {
        branch_id: Option<i64>,
    },
    Pong {
        timestamp: DateTime<Utc>,
    },
    Event {
        event: String,
        branch_id: i64,
        entity_id: i64,
        status: Option<String>,
        timestamp: DateTime<Utc>,
    },
    RpcRes {
        id: String,
        status: u16,
        body: Value,
    },
}

fn rpc_error(id: String, status: u16, code: &str, message: &str) -> WsRpcResponse {
    WsRpcResponse {
        id,
        status,
        body: json!({
            "error": code,
            "message": message,
        }),
    }
}

pub async fn execute_ws_rpc(
    api_router: Router,
    raw_token: &str,
    req: WsRpcRequest,
) -> WsRpcResponse {
    execute_ws_rpc_with_ip(api_router, raw_token, req, None).await
}

pub async fn execute_ws_rpc_with_ip(
    api_router: Router,
    raw_token: &str,
    req: WsRpcRequest,
    client_ip: Option<IpAddr>,
) -> WsRpcResponse {
    let path = req.path.trim();
    if !path.starts_with("/api/v1/")
        || path.contains('\r')
        || path.contains('\n')
        || path.split('?').next().is_some_and(|p| p.contains(' '))
    {
        return rpc_error(
            req.id,
            400,
            "invalid_ws_rpc",
            "مسار الطلب عبر WebSocket غير صالح",
        );
    }

    let method = match req.method.trim().to_ascii_uppercase().as_str() {
        "GET" => Method::GET,
        "POST" => Method::POST,
        "PUT" => Method::PUT,
        "PATCH" => Method::PATCH,
        "DELETE" => Method::DELETE,
        _ => {
            return rpc_error(
                req.id,
                400,
                "invalid_ws_rpc",
                "طريقة الطلب عبر WebSocket غير مدعومة",
            );
        }
    };

    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(AUTHORIZATION, format!("Bearer {raw_token}"));

    let http_body = match req.body {
        Some(val) if !val.is_null() => {
            let bytes = match serde_json::to_vec(&val) {
                Ok(b) => b,
                Err(_) => {
                    return rpc_error(
                        req.id,
                        400,
                        "invalid_ws_rpc_body",
                        "تعذر ترميز بيانات الطلب عبر WebSocket",
                    );
                }
            };
            if bytes.len() > MAX_WS_RPC_BODY_BYTES {
                return rpc_error(
                    req.id,
                    413,
                    "payload_too_large",
                    "حجم الطلب يتجاوز الحد الأقصى المسموح به عبر WebSocket",
                );
            }
            builder = builder.header(CONTENT_TYPE, "application/json");
            Body::from(bytes)
        }
        _ => Body::empty(),
    };

    let mut http_req = match builder.body(http_body) {
        Ok(r) => r,
        Err(_) => {
            return rpc_error(
                req.id,
                400,
                "invalid_ws_rpc",
                "تعذر إنشاء طلب داخلي من إطار WebSocket",
            );
        }
    };
    if let Some(ip) = client_ip {
        http_req
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(ip, 0)));
    }

    let response = match api_router.oneshot(http_req).await {
        Ok(res) => res,
        Err(_) => {
            return rpc_error(
                req.id,
                500,
                "ws_rpc_dispatch_error",
                "حدث خطأ داخلي أثناء تنفيذ الطلب عبر WebSocket",
            );
        }
    };

    let status = response.status().as_u16();
    let collected = match response.into_body().collect().await {
        Ok(c) => c.to_bytes(),
        Err(_) => {
            return rpc_error(
                req.id,
                500,
                "ws_rpc_read_error",
                "تعذر قراءة استجابة الخادم عبر WebSocket",
            );
        }
    };

    let body = if collected.is_empty() {
        Value::Null
    } else if let Ok(parsed) = serde_json::from_slice::<Value>(&collected) {
        parsed
    } else {
        json!({ "raw": String::from_utf8_lossy(&collected) })
    };

    WsRpcResponse {
        id: req.id,
        status,
        body,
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

pub async fn ws_app_handler(
    State(state): State<AppState>,
    auth: WsAppAuth,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| async move {
        handle_app_socket(socket, state, auth).await;
    })
}

async fn subscribe_scope(
    hub: &RealtimeHub,
    branch_id: Option<i64>,
) -> broadcast::Receiver<RealtimeEvent> {
    match branch_id {
        Some(bid) => hub.subscribe(bid).await,
        None => hub.subscribe_all_branches(),
    }
}

async fn handle_app_socket(mut socket: WebSocket, state: AppState, auth: WsAppAuth) {
    let api_router = crate::build_api_router(state.clone());
    let mut active_branch_id = auth.initial_branch_id;
    let mut global_rx = state.realtime.subscribe_global();
    let mut scope_rx = subscribe_scope(&state.realtime, active_branch_id).await;
    let (out_tx, mut out_rx) = mpsc::channel::<String>(256);

    let connected = WsServerFrame::Connected {
        user_id: auth.user_id,
        role: auth.role,
        branch_id: active_branch_id,
        timestamp: Utc::now(),
    };
    if let Ok(json) = serde_json::to_string(&connected) {
        if socket.send(Message::Text(json.into())).await.is_err() {
            return;
        }
    }

    let mut ping_interval = tokio::time::interval(std::time::Duration::from_secs(30));
    ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping_interval.tick().await;

    loop {
        tokio::select! {
            _ = ping_interval.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
            outbound = out_rx.recv() => {
                match outbound {
                    Some(text) => {
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
            recv = global_rx.recv() => {
                match recv {
                    Ok(ev) => {
                        let frame = WsServerFrame::Event {
                            event: ev.event,
                            branch_id: ev.branch_id,
                            entity_id: ev.entity_id,
                            status: ev.status,
                            timestamp: ev.timestamp,
                        };
                        if let Ok(json) = serde_json::to_string(&frame) {
                            if socket.send(Message::Text(json.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            recv = scope_rx.recv() => {
                match recv {
                    Ok(ev) => {
                        // Global events (branch_id == 0) are delivered on global_rx without duplicates.
                        if ev.branch_id == 0 {
                            continue;
                        }
                        let frame = WsServerFrame::Event {
                            event: ev.event,
                            branch_id: ev.branch_id,
                            entity_id: ev.entity_id,
                            status: ev.status,
                            timestamp: ev.timestamp,
                        };
                        if let Ok(json) = serde_json::to_string(&frame) {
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
                    Some(Ok(Message::Text(txt))) => {
                        let Ok(frame) = serde_json::from_str::<WsClientFrame>(txt.as_str()) else {
                            continue;
                        };
                        match frame {
                            WsClientFrame::Ping => {
                                let pong = WsServerFrame::Pong { timestamp: Utc::now() };
                                if let Ok(json) = serde_json::to_string(&pong) {
                                    if socket.send(Message::Text(json.into())).await.is_err() {
                                        break;
                                    }
                                }
                            }
                            WsClientFrame::Subscribe { branch_id } => {
                                if auth.is_owner {
                                    active_branch_id = branch_id;
                                    scope_rx = subscribe_scope(&state.realtime, active_branch_id).await;
                                }
                                let ack = WsServerFrame::Subscribed { branch_id: active_branch_id };
                                if let Ok(json) = serde_json::to_string(&ack) {
                                    if socket.send(Message::Text(json.into())).await.is_err() {
                                        break;
                                    }
                                }
                            }
                            WsClientFrame::RpcReq { id, method, path, body } => {
                                let router = api_router.clone();
                                let token = auth.raw_token.clone();
                                let client_ip = auth.client_ip;
                                let tx = out_tx.clone();
                                tokio::spawn(async move {
                                    let res = execute_ws_rpc_with_ip(
                                        router,
                                        &token,
                                        WsRpcRequest { id, method, path, body },
                                        Some(client_ip),
                                    )
                                    .await;
                                    let frame = WsServerFrame::RpcRes {
                                        id: res.id,
                                        status: res.status,
                                        body: res.body,
                                    };
                                    if let Ok(json) = serde_json::to_string(&frame) {
                                        let _ = tx.send(json).await;
                                    }
                                });
                            }
                        }
                    }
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
