use axum::body::Body;
use axum::http::{HeaderName, HeaderValue, Method, Request};
use axum::Router;
use http_body_util::BodyExt;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tower::ServiceExt;

struct BridgeTarget {
    router: Router,
    rt_handle: tokio::runtime::Handle,
}

#[derive(Clone, Default)]
pub struct EmbeddedRouterBridge {
    inner: Arc<RwLock<Option<BridgeTarget>>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopApiResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body_base64: String,
}

impl EmbeddedRouterBridge {
    pub fn set(&self, router: Router, rt_handle: tokio::runtime::Handle) {
        if let Ok(mut guard) = self.inner.write() {
            *guard = Some(BridgeTarget { router, rt_handle });
        }
    }

    #[cfg(test)]
    pub fn is_ready(&self) -> bool {
        self.inner
            .read()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    pub async fn dispatch(
        &self,
        method: &str,
        path_and_query: &str,
        headers: HashMap<String, String>,
        body_base64: Option<&str>,
    ) -> Result<DesktopApiResponse, String> {
        let (router, rt_handle) = {
            let guard = self
                .inner
                .read()
                .map_err(|_| "IPC bridge lock poisoned".to_string())?;
            guard
                .as_ref()
                .map(|target| (target.router.clone(), target.rt_handle.clone()))
                .ok_or_else(|| "Embedded router bridge is not ready yet".to_string())?
        };

        let normalized_path = normalize_api_path(path_and_query)?;
        let parsed_method = Method::from_bytes(method.trim().to_ascii_uppercase().as_bytes())
            .map_err(|err| format!("Invalid HTTP method '{method}': {err}"))?;

        let raw_body = match body_base64 {
            Some(encoded) if !encoded.is_empty() => decode_base64(encoded)?,
            _ => Vec::new(),
        };

        let mut builder = Request::builder()
            .method(parsed_method)
            .uri(normalized_path);
        for (name, value) in headers {
            let Ok(header_name) = HeaderName::from_bytes(name.trim().as_bytes()) else {
                continue;
            };
            let Ok(header_value) = HeaderValue::from_str(&value) else {
                continue;
            };
            builder = builder.header(header_name, header_value);
        }

        let request = builder
            .body(Body::from(raw_body))
            .map_err(|err| format!("Failed to construct IPC request: {err}"))?;

        rt_handle
            .spawn(async move {
                let response = router
                    .oneshot(request)
                    .await
                    .map_err(|err| format!("Embedded router dispatch failed: {err}"))?;

                let status = response.status().as_u16();
                let mut response_headers = HashMap::new();
                for (name, value) in response.headers() {
                    if let Ok(text) = value.to_str() {
                        response_headers
                            .insert(name.as_str().to_ascii_lowercase(), text.to_string());
                    }
                }

                let bytes = response
                    .into_body()
                    .collect()
                    .await
                    .map_err(|err| format!("Failed reading IPC response body: {err}"))?
                    .to_bytes();

                Ok(DesktopApiResponse {
                    status,
                    headers: response_headers,
                    body_base64: encode_base64(&bytes),
                })
            })
            .await
            .map_err(|err| format!("Embedded router task panicked: {err}"))?
    }
}

fn normalize_api_path(path_and_query: &str) -> Result<String, String> {
    let trimmed = path_and_query.trim();
    if trimmed.is_empty() {
        return Err("IPC path cannot be empty".to_string());
    }
    if trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains('#')
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("IPC path contains forbidden characters".to_string());
    }
    let with_slash = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    };
    if with_slash == "/api/v1"
        || with_slash.starts_with("/api/v1/")
        || with_slash.starts_with("/api/v1?")
    {
        Ok(with_slash)
    } else if with_slash == "/api" || with_slash.starts_with("/api?") {
        Ok(format!("/api/v1{}", &with_slash[4..]))
    } else {
        Ok(format!("/api/v1{with_slash}"))
    }
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_base64(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_TABLE[(triple >> 18) & 0x3f] as char);
        out.push(B64_TABLE[(triple >> 12) & 0x3f] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[(triple >> 6) & 0x3f] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[triple & 0x3f] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let cleaned: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    if (cleaned.len() & 3) != 0 {
        return Err("Invalid base64 length".to_string());
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    for chunk in cleaned.chunks_exact(4) {
        let mut vals = [0u8; 4];
        let mut pad = 0usize;
        for (idx, &byte) in chunk.iter().enumerate() {
            if byte == b'=' {
                if idx < 2 {
                    return Err("Invalid base64 padding".to_string());
                }
                pad += 1;
                vals[idx] = 0;
            } else if pad > 0 {
                return Err("Non-trailing base64 padding".to_string());
            } else {
                vals[idx] = match byte {
                    b'A'..=b'Z' => byte - b'A',
                    b'a'..=b'z' => byte - b'a' + 26,
                    b'0'..=b'9' => byte - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    _ => return Err(format!("Invalid base64 byte: {byte}")),
                };
            }
        }

        let triple = ((vals[0] as u32) << 18)
            | ((vals[1] as u32) << 12)
            | ((vals[2] as u32) << 6)
            | (vals[3] as u32);

        out.push(((triple >> 16) & 0xff) as u8);
        if pad < 2 {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if pad == 0 {
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cafe_api::{build_router, AppState};

    #[test]
    fn base64_roundtrip_handles_arabic_utf8_and_binary() {
        let samples: &[&[u8]] = &[
            b"",
            b"f",
            b"fo",
            b"foo",
            "مرحباً بكم في إنجزلي كافيه 2026".as_bytes(),
            &[0, 1, 2, 127, 128, 254, 255],
        ];
        for sample in samples {
            let encoded = encode_base64(sample);
            let decoded = decode_base64(&encoded).expect("decode");
            assert_eq!(&decoded, sample);
        }
    }

    #[test]
    fn ipc_bridge_dispatches_health_without_tcp() {
        let rt_server = tokio::runtime::Runtime::new().expect("server tokio runtime");
        let rt_caller = tokio::runtime::Runtime::new().expect("caller tokio runtime");
        let state = AppState::new(None, "0.2.0-beta.26", "TEST_SALT".to_string(), false);
        let expected_id = state.instance_id.clone();
        let router = build_router(state, None);

        let bridge = EmbeddedRouterBridge::default();
        assert!(!bridge.is_ready());
        bridge.set(router, rt_server.handle().clone());
        assert!(bridge.is_ready());

        let resp = rt_caller
            .block_on(bridge.dispatch("GET", "/api/v1/health", HashMap::new(), None))
            .expect("ipc dispatch");
        assert_eq!(resp.status, 200);
        assert_eq!(
            resp.headers
                .get("x-injezly-instance-id")
                .map(String::as_str),
            Some(expected_id.as_str())
        );
        let raw = decode_base64(&resp.body_base64).expect("decode body");
        let parsed: serde_json::Value = serde_json::from_slice(&raw).expect("valid json");
        assert_eq!(parsed["status"], "ok");
    }

    #[test]
    fn normalize_api_path_rejects_traversal_and_control_chars() {
        assert_eq!(normalize_api_path("/health").unwrap(), "/api/v1/health");
        assert_eq!(
            normalize_api_path("/api/v1/pos/config?branch_id=1").unwrap(),
            "/api/v1/pos/config?branch_id=1"
        );
        assert!(normalize_api_path("../etc/passwd").is_err());
        assert!(normalize_api_path("/api/v1/a/../b").is_err());
        assert!(normalize_api_path("/api/v1/test\\path").is_err());
        assert!(normalize_api_path("/api/v1/test#frag").is_err());
        assert!(normalize_api_path("/api/v1/test\0null").is_err());
        assert!(normalize_api_path("/api/v1/with space").is_err());
    }
}
