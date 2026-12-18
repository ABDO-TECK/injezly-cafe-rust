use crate::error::ApiError;
use crate::AppState;
use axum::http::{HeaderMap, HeaderValue, Method};
use cafe_db::owner_repo::{get_remote_access_settings, RemoteAccessSettingsPayload};
use cafe_domain::UserRole;
use qrcode::render::svg::Color as QrSvgColor;
use qrcode::QrCode;
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr};
use std::process::Command;
use std::time::{Duration, Instant};

const POLICY_CACHE_TTL: Duration = Duration::from_secs(2);
const MAX_CUSTOM_CIDRS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessOrigin {
    Local,
    RemoteVpn,
    RemoteOther,
}

impl AccessOrigin {
    pub fn is_remote(self) -> bool {
        !matches!(self, Self::Local)
    }

    pub fn as_str(self) -> &'static str {
        if self.is_remote() {
            "remote"
        } else {
            "local"
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpCidr {
    V4 { network: u32, mask: u32 },
    V6 { network: u128, mask: u128 },
}

impl IpCidr {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let (addr_str, prefix_str) = trimmed.split_once('/').ok_or_else(|| {
            format!(
                "نطاق الشبكة \"{trimmed}\" غير صالح: يجب أن يكون بصيغة CIDR مثل 10.147.20.0/24"
            )
        })?;
        let ip: IpAddr = addr_str
            .trim()
            .parse()
            .map_err(|_| format!("عنوان IP في النطاق \"{trimmed}\" غير صالح"))?;
        let prefix: u32 = prefix_str
            .trim()
            .parse()
            .map_err(|_| format!("قناع الشبكة في \"{trimmed}\" غير صالح"))?;

        match canonical_ip(ip) {
            IpAddr::V4(v4) => {
                if prefix == 0 || prefix > 32 {
                    return Err(format!(
                        "بادئة IPv4 في \"{trimmed}\" يجب أن تكون بين 1 و 32"
                    ));
                }
                let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or(0);
                let network = u32::from(v4) & mask;
                Ok(Self::V4 { network, mask })
            }
            IpAddr::V6(v6) => {
                if prefix == 0 || prefix > 128 {
                    return Err(format!(
                        "بادئة IPv6 في \"{trimmed}\" يجب أن تكون بين 1 و 128"
                    ));
                }
                let mask = u128::MAX.checked_shl(128 - prefix).unwrap_or(0);
                let network = u128::from(v6) & mask;
                Ok(Self::V6 { network, mask })
            }
        }
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self, canonical_ip(ip)) {
            (Self::V4 { network, mask }, IpAddr::V4(v4)) => (u32::from(v4) & *mask) == *network,
            (Self::V6 { network, mask }, IpAddr::V6(v6)) => (u128::from(v6) & *mask) == *network,
            _ => false,
        }
    }
}

pub fn parse_cidr_list(raw: &str) -> Result<Vec<IpCidr>, String> {
    let mut out = Vec::new();
    for part in raw.split([',', '\n', ';']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if out.len() >= MAX_CUSTOM_CIDRS {
            return Err(format!(
                "الحد الأقصى لنطاقات VPN المخصصة هو {MAX_CUSTOM_CIDRS} نطاقات"
            ));
        }
        out.push(IpCidr::parse(trimmed)?);
    }
    Ok(out)
}

pub fn canonical_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => IpAddr::V4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                IpAddr::V4(v4)
            } else {
                IpAddr::V6(v6)
            }
        }
    }
}

fn is_tailscale_ip(ip: IpAddr) -> bool {
    match canonical_ip(ip) {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            // Tailscale assigns addresses from RFC 6598 CGNAT range 100.64.0.0/10
            octets[0] == 100 && (octets[1] & 0xC0) == 64
        }
        IpAddr::V6(v6) => {
            let segs = v6.segments();
            // Tailscale IPv6 ULA prefix: fd7a:115c:a1e0::/48
            segs[0] == 0xfd7a && segs[1] == 0x115c && segs[2] == 0xa1e0
        }
    }
}

fn is_lan_ip(ip: IpAddr) -> bool {
    match canonical_ip(ip) {
        IpAddr::V4(v4) => {
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
        }
        IpAddr::V6(v6) => {
            let segs = v6.segments();
            let is_ula = (segs[0] & 0xfe00) == 0xfc00;
            let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
            v6.is_loopback() || is_ula || is_link_local || v6.is_unspecified()
        }
    }
}

pub fn classify_client_ip(ip: IpAddr, custom_cidrs: &[IpCidr]) -> AccessOrigin {
    let ip = canonical_ip(ip);
    if ip.is_loopback() {
        return AccessOrigin::Local;
    }
    // Check explicit custom VPN CIDRs (e.g. ZeroTier 10.147.x.0/24) before generic RFC1918 LAN
    if custom_cidrs.iter().any(|cidr| cidr.contains(ip)) {
        return AccessOrigin::RemoteVpn;
    }
    if is_tailscale_ip(ip) {
        return AccessOrigin::RemoteVpn;
    }
    if is_lan_ip(ip) {
        return AccessOrigin::Local;
    }
    AccessOrigin::RemoteOther
}

fn parse_forwarded_ip(headers: &HeaderMap) -> Option<IpAddr> {
    let raw = headers
        .get("cf-connecting-ip")
        .or_else(|| headers.get("x-forwarded-for"))
        .and_then(|v| v.to_str().ok())?;
    let first = raw.split(',').next()?.trim();
    if first.is_empty() {
        return None;
    }
    first.parse::<IpAddr>().ok().map(canonical_ip)
}

/// Resolves real client IP. Forwarded headers are ignored when peer is not loopback, preventing
/// rate-limit or remote-access policy spoofing over direct TCP connections.
pub fn extract_client_ip(peer_ip: Option<IpAddr>, headers: &HeaderMap) -> IpAddr {
    if let Some(peer) = peer_ip.map(canonical_ip) {
        if !peer.is_loopback() {
            return peer;
        }
        return parse_forwarded_ip(headers).unwrap_or(peer);
    }
    parse_forwarded_ip(headers).unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

#[derive(Debug, Clone)]
pub struct CachedRemotePolicy {
    pub settings: RemoteAccessSettingsPayload,
    pub custom_cidrs: Vec<IpCidr>,
}

pub async fn load_remote_policy(state: &AppState) -> Result<CachedRemotePolicy, ApiError> {
    let now = Instant::now();
    {
        let guard = state.remote_policy_cache.read().await;
        if let Some((cached_at, ref policy)) = *guard {
            if now.duration_since(cached_at) < POLICY_CACHE_TTL {
                return Ok(policy.clone());
            }
        }
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let settings = get_remote_access_settings(pool).await?;
    let custom_cidrs = parse_cidr_list(&settings.remote_custom_cidrs).unwrap_or_default();
    let policy = CachedRemotePolicy {
        settings,
        custom_cidrs,
    };

    let mut guard = state.remote_policy_cache.write().await;
    *guard = Some((Instant::now(), policy.clone()));
    Ok(policy)
}

pub async fn invalidate_remote_policy_cache(state: &AppState) {
    let mut guard = state.remote_policy_cache.write().await;
    *guard = None;
}

pub fn enforce_remote_access_for_role(
    origin: AccessOrigin,
    policy: &CachedRemotePolicy,
    role: UserRole,
    method: &Method,
    path: &str,
) -> Result<(), ApiError> {
    if !origin.is_remote() {
        return Ok(());
    }

    if !policy.settings.remote_access_enabled {
        return Err(ApiError::Forbidden(
            "الوصول عن بُعد غير مُفعّل من إعدادات المالك".to_string(),
        ));
    }

    match role {
        UserRole::Owner => {}
        UserRole::BranchManager => {
            if !policy.settings.remote_allow_branch_manager {
                return Err(ApiError::Forbidden(
                    "الوصول عن بُعد مقتصر على المالك فقط حسب الإعدادات الحالية".to_string(),
                ));
            }
        }
        UserRole::Cashier | UserRole::Waiter | UserRole::Employee => {
            return Err(ApiError::Forbidden(
                "هذا الحساب مخصص للعمل من داخل الشبكة المحلية للمكان فقط".to_string(),
            ));
        }
    }

    if policy.settings.remote_read_only {
        let is_safe_method = matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
        let is_always_allowed_path = path.starts_with("/ws/")
            || path == "/api/v1/auth/login"
            || path == "/api/v1/auth/logout";
        if !is_safe_method && !is_always_allowed_path {
            return Err(ApiError::Forbidden(
                "وضع المراقبة فقط (قراءة فقط) مُفعّل للوصول عن بُعد".to_string(),
            ));
        }
    }

    Ok(())
}

fn extract_origin_host(origin_str: &str) -> Option<&str> {
    let rest = origin_str
        .strip_prefix("http://")
        .or_else(|| origin_str.strip_prefix("https://"))
        .or_else(|| origin_str.strip_prefix("tauri://"))?;
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() {
        return None;
    }

    if let Some(after_open) = authority.strip_prefix('[') {
        let (host, remainder) = after_open.split_once(']')?;
        if !remainder.is_empty() {
            let port_str = remainder.strip_prefix(':')?;
            if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
        return Some(host);
    }

    if let Some((host, port_str)) = authority.rsplit_once(':') {
        if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        return Some(host);
    }

    Some(authority)
}

pub fn is_allowed_cors_origin(origin: &HeaderValue) -> bool {
    let Ok(raw) = origin.to_str() else {
        return false;
    };
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("null") {
        return false;
    }

    let Some(host) = extract_origin_host(trimmed) else {
        return false;
    };
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }

    if let Ok(ip) = lower.parse::<IpAddr>() {
        return is_lan_ip(ip) || is_tailscale_ip(ip);
    }

    if lower == "localhost"
        || lower == "tauri.localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".lan")
        || lower.ends_with(".home.arpa")
        || lower.ends_with(".ts.net")
        || !lower.contains('.')
    {
        return true;
    }

    false
}

#[derive(Debug, Clone, Serialize)]
pub struct TailscaleStatusPayload {
    pub installed: bool,
    pub connected: bool,
    pub backend_state: String,
    pub tailscale_ipv4: Option<String>,
    pub dns_name: Option<String>,
    pub host_name: Option<String>,
    pub primary_url: Option<String>,
    pub remote_urls: Vec<String>,
    pub qr_svg: Option<String>,
}

impl TailscaleStatusPayload {
    fn not_installed() -> Self {
        Self {
            installed: false,
            connected: false,
            backend_state: "not_installed".to_string(),
            tailscale_ipv4: None,
            dns_name: None,
            host_name: None,
            primary_url: None,
            remote_urls: Vec::new(),
            qr_svg: None,
        }
    }
}

fn generate_qr_svg(url: &str) -> Option<String> {
    QrCode::new(url.as_bytes()).ok().map(|code| {
        code.render::<QrSvgColor<'_>>()
            .min_dimensions(180, 180)
            .dark_color(QrSvgColor("#111111"))
            .light_color(QrSvgColor("#ffffff"))
            .build()
    })
}

fn tailscale_binary_candidates() -> Vec<&'static str> {
    #[cfg(windows)]
    {
        vec![
            "tailscale",
            r"C:\Program Files\Tailscale\tailscale.exe",
            r"C:\Program Files (x86)\Tailscale\tailscale.exe",
        ]
    }
    #[cfg(not(windows))]
    {
        vec!["tailscale"]
    }
}

fn run_tailscale_status_sync(active_port: u16) -> TailscaleStatusPayload {
    for bin in tailscale_binary_candidates() {
        let mut cmd = Command::new(bin);
        cmd.args(["status", "--json"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let Ok(output) = cmd.output() else {
            continue;
        };

        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
            return TailscaleStatusPayload {
                installed: true,
                connected: false,
                backend_state: if output.status.success() {
                    "Unknown".to_string()
                } else {
                    "Stopped".to_string()
                },
                tailscale_ipv4: None,
                dns_name: None,
                host_name: None,
                primary_url: None,
                remote_urls: Vec::new(),
                qr_svg: None,
            };
        };

        let backend_state = json
            .get("BackendState")
            .and_then(|v| v.as_str())
            .unwrap_or("Stopped")
            .to_string();
        let self_node = json.get("Self");
        let self_online = self_node
            .and_then(|n| n.get("Online"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let ips: Vec<String> = self_node
            .and_then(|n| n.get("TailscaleIPs"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();

        let tailscale_ipv4 = ips.iter().find(|s| s.parse::<Ipv4Addr>().is_ok()).cloned();

        let dns_name = self_node
            .and_then(|n| n.get("DNSName"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim_end_matches('.').trim().to_string())
            .filter(|s| !s.is_empty());

        let host_name = self_node
            .and_then(|n| n.get("HostName"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let connected = backend_state.eq_ignore_ascii_case("Running")
            && (self_online || tailscale_ipv4.is_some());

        let mut remote_urls = Vec::new();
        if let Some(ref ip4) = tailscale_ipv4 {
            remote_urls.push(format!("http://{ip4}:{active_port}"));
        }
        if let Some(ref dns) = dns_name {
            let dns_url = format!("http://{dns}:{active_port}");
            if !remote_urls.contains(&dns_url) {
                remote_urls.push(dns_url);
            }
        }

        let primary_url = if connected {
            remote_urls.first().cloned()
        } else {
            None
        };
        let qr_svg = primary_url.as_deref().and_then(generate_qr_svg);

        return TailscaleStatusPayload {
            installed: true,
            connected,
            backend_state,
            tailscale_ipv4,
            dns_name,
            host_name,
            primary_url,
            remote_urls,
            qr_svg,
        };
    }

    TailscaleStatusPayload::not_installed()
}

pub async fn probe_tailscale_status(active_port: u16) -> TailscaleStatusPayload {
    let task = tokio::task::spawn_blocking(move || run_tailscale_status_sync(active_port));
    match tokio::time::timeout(Duration::from_secs(2), task).await {
        Ok(Ok(payload)) => payload,
        _ => TailscaleStatusPayload::not_installed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_classification_handles_local_tailscale_custom_and_public() {
        let custom = parse_cidr_list("10.147.20.0/24").expect("valid cidr");
        assert_eq!(
            classify_client_ip("127.0.0.1".parse().unwrap(), &custom),
            AccessOrigin::Local
        );
        assert_eq!(
            classify_client_ip("192.168.1.44".parse().unwrap(), &custom),
            AccessOrigin::Local
        );
        assert_eq!(
            classify_client_ip("100.64.12.9".parse().unwrap(), &custom),
            AccessOrigin::RemoteVpn
        );
        assert_eq!(
            classify_client_ip("100.127.255.10".parse().unwrap(), &custom),
            AccessOrigin::RemoteVpn
        );
        assert_eq!(
            classify_client_ip("fd7a:115c:a1e0::1234".parse().unwrap(), &custom),
            AccessOrigin::RemoteVpn
        );
        // ZeroTier inside 10.0.0.0/8 must match custom VPN CIDR before generic LAN fallback
        assert_eq!(
            classify_client_ip("10.147.20.88".parse().unwrap(), &custom),
            AccessOrigin::RemoteVpn
        );
        assert_eq!(
            classify_client_ip("10.0.0.22".parse().unwrap(), &custom),
            AccessOrigin::Local
        );
        assert_eq!(
            classify_client_ip("8.8.8.8".parse().unwrap(), &custom),
            AccessOrigin::RemoteOther
        );
    }

    #[test]
    fn parse_cidr_list_validates_inputs() {
        assert!(parse_cidr_list("").unwrap().is_empty());
        assert_eq!(
            parse_cidr_list("10.147.20.0/24, 192.168.192.0/24")
                .unwrap()
                .len(),
            2
        );
        assert!(parse_cidr_list("0.0.0.0/0").is_err());
        assert!(parse_cidr_list("not-a-cidr").is_err());
        assert!(parse_cidr_list("10.147.20.0/33").is_err());
    }

    #[test]
    fn cors_predicate_allows_local_and_tailscale_and_rejects_public_domains() {
        for allowed in [
            "http://localhost:5173",
            "https://tauri.localhost",
            "http://tauri.localhost",
            "http://192.168.1.10:8080",
            "http://100.88.12.34:8080",
            "https://cafe-main.tail1234.ts.net",
            "http://cafe-main:8080",
            "http://[fd7a:115c:a1e0::1]:8080",
        ] {
            let val = HeaderValue::from_static(allowed);
            assert!(is_allowed_cors_origin(&val), "expected allow for {allowed}");
        }

        for rejected in [
            "https://evil.example.com",
            "http://attacker.com:8080",
            "https://phishing.evil.net",
            "null",
        ] {
            let val = HeaderValue::from_static(rejected);
            assert!(
                !is_allowed_cors_origin(&val),
                "expected reject for {rejected}"
            );
        }
    }

    #[test]
    fn extract_client_ip_ignores_spoofed_forwarded_for_from_non_loopback_peer() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_static("127.0.0.1"));
        let remote_peer: IpAddr = "100.64.5.10".parse().unwrap();
        assert_eq!(extract_client_ip(Some(remote_peer), &headers), remote_peer);

        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(
            extract_client_ip(Some(loopback), &headers),
            "127.0.0.1".parse::<IpAddr>().unwrap()
        );
    }
}
