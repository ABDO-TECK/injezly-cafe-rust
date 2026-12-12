//! Native thermal printer transports (TCP/9100, Windows Print Spooler RAW, raw device, preview)
//! and OS printer + LAN IPv4 discovery helpers.

#[cfg(windows)]
use crate::driver_profile::classify_driver_profile;
use crate::driver_profile::DetectedSystemPrinter;
use std::future::Future;
use std::net::UdpSocket;
use std::pin::Pin;
use std::str::FromStr;
use std::time::Duration;
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterPrintMode {
    HtmlSilent,
    EscPosRaw,
}

impl PrinterPrintMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::HtmlSilent => "html_silent",
            Self::EscPosRaw => "escpos_raw",
        }
    }
}

impl FromStr for PrinterPrintMode {
    type Err = PrinterError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "html_silent" => Ok(Self::HtmlSilent),
            "escpos_raw" => Ok(Self::EscPosRaw),
            other => Err(PrinterError::InvalidTarget(format!(
                "وضع الطباعة غير معروف: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HtmlPrintRequest {
    pub printer_name: String,
    pub html: String,
    pub paper_width_mm: i32,
    pub printable_width_mm: i32,
    pub print_scale: i32,
    pub copies: u8,
    pub document_title: String,
}

pub type HtmlPrintFuture =
    Pin<Box<dyn Future<Output = Result<DispatchOutcome, PrinterError>> + Send>>;

/// Platform-provided silent HTML printer engine (embedded WebView2 on Windows desktop).
pub trait HtmlPrintBackend: Send + Sync {
    fn print_html(&self, request: HtmlPrintRequest) -> HtmlPrintFuture;
    fn backend_name(&self) -> &'static str;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterConnectionType {
    NetworkTcp,
    WindowsSpooler,
    RawDevice,
    PreviewOnly,
}

impl PrinterConnectionType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NetworkTcp => "network_tcp",
            Self::WindowsSpooler => "windows_spooler",
            Self::RawDevice => "raw_device",
            Self::PreviewOnly => "preview_only",
        }
    }
}

impl FromStr for PrinterConnectionType {
    type Err = PrinterError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "network_tcp" => Ok(Self::NetworkTcp),
            "windows_spooler" => Ok(Self::WindowsSpooler),
            "raw_device" => Ok(Self::RawDevice),
            "preview_only" => Ok(Self::PreviewOnly),
            other => Err(PrinterError::InvalidTarget(format!(
                "نوع اتصال الطابعة غير معروف: {other}"
            ))),
        }
    }
}

#[derive(Debug, Error)]
pub enum PrinterError {
    #[error("{0}")]
    InvalidTarget(String),
    #[error("انتهت مهلة الاتصال بالطابعة ({0})")]
    ConnectionTimeout(String),
    #[error("فشل إرسال البيانات إلى الطابعة: {0}")]
    Io(String),
    #[error("{0}")]
    UnsupportedPlatform(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchOutcome {
    pub dispatched_hardware: bool,
    pub bytes_sent: usize,
}

fn normalize_tcp_target(raw: &str) -> Result<String, PrinterError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PrinterError::InvalidTarget(
            "عنوان الطابعة الشبكية (IP:Port) مطلوب".to_string(),
        ));
    }
    if trimmed.contains(':') {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("{trimmed}:9100"))
    }
}

fn expand_copies(bytes: &[u8], copies: u8) -> Vec<u8> {
    let count = usize::from(copies.clamp(1, 5));
    let mut payload = Vec::with_capacity(bytes.len() * count);
    for _ in 0..count {
        payload.extend_from_slice(bytes);
    }
    payload
}

/// Dispatches rendered ESC/POS bytes to the configured printer transport.
pub async fn dispatch_escpos(
    conn_type: PrinterConnectionType,
    target: &str,
    bytes: &[u8],
    copies: u8,
) -> Result<DispatchOutcome, PrinterError> {
    let payload = expand_copies(bytes, copies);
    let total_bytes = payload.len();

    match conn_type {
        PrinterConnectionType::PreviewOnly => Ok(DispatchOutcome {
            dispatched_hardware: false,
            bytes_sent: total_bytes,
        }),
        PrinterConnectionType::NetworkTcp => {
            let addr = normalize_tcp_target(target)?;
            let mut stream = timeout(Duration::from_secs(4), TcpStream::connect(&addr))
                .await
                .map_err(|_| PrinterError::ConnectionTimeout(addr.clone()))?
                .map_err(|e| PrinterError::Io(format!("{addr}: {e}")))?;
            stream
                .write_all(&payload)
                .await
                .map_err(|e| PrinterError::Io(e.to_string()))?;
            stream
                .flush()
                .await
                .map_err(|e| PrinterError::Io(e.to_string()))?;
            let _ = stream.shutdown().await;
            Ok(DispatchOutcome {
                dispatched_hardware: true,
                bytes_sent: total_bytes,
            })
        }
        PrinterConnectionType::RawDevice => {
            let path = target.trim();
            if path.is_empty() {
                return Err(PrinterError::InvalidTarget(
                    "مسار جهاز الطابعة (Device Path) مطلوب".to_string(),
                ));
            }
            let mut file = tokio::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .await
                .map_err(|e| PrinterError::Io(format!("{path}: {e}")))?;
            file.write_all(&payload)
                .await
                .map_err(|e| PrinterError::Io(e.to_string()))?;
            file.flush()
                .await
                .map_err(|e| PrinterError::Io(e.to_string()))?;
            Ok(DispatchOutcome {
                dispatched_hardware: true,
                bytes_sent: total_bytes,
            })
        }
        PrinterConnectionType::WindowsSpooler => dispatch_windows_spooler(target, payload).await,
    }
}

#[cfg(windows)]
mod win_spooler {
    use super::{DispatchOutcome, PrinterError};
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[repr(C)]
    struct DocInfo1W {
        p_doc_name: *const u16,
        p_output_file: *const u16,
        p_datatype: *const u16,
    }

    #[link(name = "winspool")]
    extern "system" {
        fn OpenPrinterW(
            p_printer_name: *const u16,
            ph_printer: *mut *mut c_void,
            p_default: *const c_void,
        ) -> i32;
        fn StartDocPrinterW(
            h_printer: *mut c_void,
            level: u32,
            p_doc_info: *const DocInfo1W,
        ) -> u32;
        fn StartPagePrinter(h_printer: *mut c_void) -> i32;
        fn WritePrinter(
            h_printer: *mut c_void,
            p_buf: *const c_void,
            cb_buf: u32,
            pc_written: *mut u32,
        ) -> i32;
        fn EndPagePrinter(h_printer: *mut c_void) -> i32;
        fn EndDocPrinter(h_printer: *mut c_void) -> i32;
        fn ClosePrinter(h_printer: *mut c_void) -> i32;
    }

    struct PrinterGuard(*mut c_void);

    impl Drop for PrinterGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    ClosePrinter(self.0);
                }
            }
        }
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub async fn dispatch(target: &str, payload: Vec<u8>) -> Result<DispatchOutcome, PrinterError> {
        let printer_name = target.trim().to_string();
        if printer_name.is_empty() {
            return Err(PrinterError::InvalidTarget(
                "اسم طابعة ويندوز (Windows Spooler) مطلوب".to_string(),
            ));
        }

        let total = payload.len();
        tokio::task::spawn_blocking(move || -> Result<(), PrinterError> {
            let wide_name = to_wide_null(&printer_name);
            let doc_name = to_wide_null("Injezly Cafe ESC/POS");
            let datatype = to_wide_null("RAW");

            let mut handle: *mut c_void = std::ptr::null_mut();
            let opened = unsafe { OpenPrinterW(wide_name.as_ptr(), &mut handle, std::ptr::null()) };
            if opened == 0 || handle.is_null() {
                return Err(PrinterError::Io(format!(
                    "تعذر فتح طابعة ويندوز '{printer_name}': {}",
                    std::io::Error::last_os_error()
                )));
            }
            let _guard = PrinterGuard(handle);

            let doc_info = DocInfo1W {
                p_doc_name: doc_name.as_ptr(),
                p_output_file: std::ptr::null(),
                p_datatype: datatype.as_ptr(),
            };

            let job_id = unsafe { StartDocPrinterW(handle, 1, &doc_info) };
            if job_id == 0 {
                return Err(PrinterError::Io(format!(
                    "فشل StartDocPrinterW: {}",
                    std::io::Error::last_os_error()
                )));
            }

            if unsafe { StartPagePrinter(handle) } == 0 {
                unsafe {
                    EndDocPrinter(handle);
                }
                return Err(PrinterError::Io(format!(
                    "فشل StartPagePrinter: {}",
                    std::io::Error::last_os_error()
                )));
            }

            let mut written: u32 = 0;
            let write_ok = unsafe {
                WritePrinter(
                    handle,
                    payload.as_ptr().cast::<c_void>(),
                    payload.len() as u32,
                    &mut written,
                )
            };

            unsafe {
                EndPagePrinter(handle);
                EndDocPrinter(handle);
            }

            if write_ok == 0 || (written as usize) != payload.len() {
                return Err(PrinterError::Io(format!(
                    "فشل كتابة البيانات الخام للطابعة: {}",
                    std::io::Error::last_os_error()
                )));
            }

            Ok(())
        })
        .await
        .map_err(|e| PrinterError::Io(e.to_string()))??;

        Ok(DispatchOutcome {
            dispatched_hardware: true,
            bytes_sent: total,
        })
    }

    pub fn discover_printers() -> Vec<String> {
        let output = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Get-Printer | Select-Object -ExpandProperty Name",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        let Ok(out) = output else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let mut names: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn discover_printers_detailed() -> Vec<super::DetectedSystemPrinter> {
        let script = r#"$ErrorActionPreference='SilentlyContinue'; $printers = Get-Printer; $wmiAll = Get-CimInstance Win32_Printer; $result = foreach ($p in $printers) { $cfg = Get-PrintConfiguration -PrinterName $p.Name; $wmi = $wmiAll | Where-Object { $_.Name -eq $p.Name } | Select-Object -First 1; [PSCustomObject]@{ name = [string]$p.Name; driver = [string]$p.DriverName; port = [string]$p.PortName; status = [string]$p.PrinterStatus; paper_size = [string]$cfg.PaperSize; horizontal_dpi = if ($wmi -and $wmi.HorizontalResolution) { [int]$wmi.HorizontalResolution } else { $null }; vertical_dpi = if ($wmi -and $wmi.VerticalResolution) { [int]$wmi.VerticalResolution } else { $null }; is_default = if ($wmi) { [bool]$wmi.Default } else { $false } } }; @($result) | ConvertTo-Json -Depth 3 -Compress"#;

        let output = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        let mut list: Vec<super::DetectedSystemPrinter> = Vec::new();
        if let Ok(out) = output {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !raw.is_empty() {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let items: Vec<serde_json::Value> = match val {
                            serde_json::Value::Array(arr) => arr,
                            obj @ serde_json::Value::Object(_) => vec![obj],
                            _ => Vec::new(),
                        };
                        for item in items {
                            let name = item["name"].as_str().unwrap_or("").trim();
                            if name.is_empty() {
                                continue;
                            }
                            let driver = item["driver"].as_str().unwrap_or("");
                            let port = item["port"].as_str().unwrap_or("");
                            let status = item["status"].as_str().unwrap_or("Normal");
                            let paper_size = item["paper_size"].as_str().unwrap_or("");
                            let h_dpi = item["horizontal_dpi"].as_i64().map(|v| v as i32);
                            let v_dpi = item["vertical_dpi"].as_i64().map(|v| v as i32);
                            let is_default = item["is_default"].as_bool().unwrap_or(false);
                            list.push(super::classify_driver_profile(
                                name, driver, port, status, paper_size, h_dpi, v_dpi, is_default,
                            ));
                        }
                    }
                }
            }
        }

        if list.is_empty() {
            for name in discover_printers() {
                list.push(super::classify_driver_profile(
                    &name, "", "", "Normal", "", None, None, false,
                ));
            }
        }

        list.sort_by(|a, b| {
            let a_rank = if a.printer_kind.starts_with("thermal") {
                0
            } else if a.printer_kind == "a4_office" {
                1
            } else {
                2
            };
            let b_rank = if b.printer_kind.starts_with("thermal") {
                0
            } else if b.printer_kind == "a4_office" {
                1
            } else {
                2
            };
            a_rank
                .cmp(&b_rank)
                .then_with(|| b.is_os_default.cmp(&a.is_os_default))
                .then_with(|| a.name.cmp(&b.name))
        });

        list
    }
}

#[cfg(windows)]
async fn dispatch_windows_spooler(
    target: &str,
    payload: Vec<u8>,
) -> Result<DispatchOutcome, PrinterError> {
    win_spooler::dispatch(target, payload).await
}

#[cfg(not(windows))]
async fn dispatch_windows_spooler(
    _target: &str,
    _payload: Vec<u8>,
) -> Result<DispatchOutcome, PrinterError> {
    Err(PrinterError::UnsupportedPlatform(
        "طباعة Windows Spooler متاحة على نظام ويندوز فقط".to_string(),
    ))
}

/// Lists installed OS printer queue names (Windows Print Spooler when running on Windows).
pub fn discover_system_printers() -> Vec<String> {
    #[cfg(windows)]
    {
        win_spooler::discover_printers()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Lists installed OS printers with driver metadata and auto-detected layout calibration profiles.
pub fn discover_system_printers_detailed() -> Vec<DetectedSystemPrinter> {
    #[cfg(windows)]
    {
        win_spooler::discover_printers_detailed()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Detects active outbound non-loopback IPv4 addresses for LAN client configuration.
pub fn detect_lan_ipv4_addresses() -> Vec<String> {
    let mut found = Vec::new();
    for probe in ["8.8.8.8:80", "1.1.1.1:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(local) = sock.local_addr() {
                    let ip = local.ip();
                    if ip.is_ipv4() && !ip.is_loopback() {
                        let s = ip.to_string();
                        if !found.contains(&s) {
                            found.push(s);
                        }
                    }
                }
            }
        }
    }
    found
}
