//! Native thermal printer transports (TCP/9100, Windows Print Spooler RAW, raw device, preview)
//! and OS printer + LAN IPv4 discovery helpers.

#[cfg(windows)]
use crate::driver_profile::{classify_driver_profile, DriverProbeInput};
use crate::driver_profile::{DetectedSystemPrinter, DriverPaperMetrics};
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
    pub driver_metrics: Option<DriverPaperMetrics>,
}

pub type HtmlPrintFuture =
    Pin<Box<dyn Future<Output = Result<DispatchOutcome, PrinterError>> + Send>>;

pub type PdfPreviewFuture = Pin<Box<dyn Future<Output = Result<Vec<u8>, PrinterError>> + Send>>;

/// Platform-provided silent HTML printer engine (embedded WebView2 on Windows desktop).
pub trait HtmlPrintBackend: Send + Sync {
    fn print_html(&self, request: HtmlPrintRequest) -> HtmlPrintFuture;
    fn backend_name(&self) -> &'static str;

    fn render_pdf_preview(&self, _request: HtmlPrintRequest) -> PdfPreviewFuture {
        Box::pin(async {
            Err(PrinterError::UnsupportedPlatform(
                "معاينة PDF المطابقة لمحرك الطباعة متاحة داخل تطبيق سطح المكتب فقط".to_string(),
            ))
        })
    }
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

const METADATA_HOSTS: &[&str] = &[
    "169.254.169.254",
    "169.254.170.2",
    "metadata.google.internal",
    "metadata.goog",
    "fd00:ec2::254",
    "0.0.0.0",
];

fn is_forbidden_metadata_host(host: &str) -> bool {
    let clean = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    METADATA_HOSTS.contains(&clean.as_str())
}

fn is_allowed_raw_device_path(path: &str) -> bool {
    if path.contains("..") || path.contains('\0') || path.chars().any(char::is_control) {
        return false;
    }
    let lower = path.to_ascii_lowercase();

    // Windows extended device paths: \\.\LPT1, \\.\COM3, \\.\USB001, \\?\USB#...
    if let Some(rest) = lower
        .strip_prefix(r"\\.\")
        .or_else(|| lower.strip_prefix(r"\\?\"))
    {
        return (rest.starts_with("lpt")
            && rest.len() > 3
            && rest[3..].chars().all(|c| c.is_ascii_digit()))
            || (rest.starts_with("com")
                && rest.len() > 3
                && rest[3..].chars().all(|c| c.is_ascii_digit()))
            || rest.starts_with("usb");
    }

    // Windows short DOS port names: LPT1..LPT9, COM1..COM99
    if let Some(digits) = lower.strip_prefix("lpt") {
        if !digits.is_empty() && digits.len() <= 1 && digits.chars().all(|c| c.is_ascii_digit()) {
            return digits != "0";
        }
    }
    if let Some(digits) = lower.strip_prefix("com") {
        if !digits.is_empty() && digits.len() <= 2 && digits.chars().all(|c| c.is_ascii_digit()) {
            return digits != "0" && digits != "00";
        }
    }

    // Windows UNC printer share: \\server\share (exactly 2 non-empty segments)
    if let Some(rest) = path.strip_prefix(r"\\") {
        let parts: Vec<&str> = rest.split('\\').collect();
        if parts.len() == 2
            && !parts[0].is_empty()
            && !parts[1].is_empty()
            && !parts[0].contains('/')
            && !parts[1].contains('/')
            && !is_forbidden_metadata_host(parts[0])
        {
            return true;
        }
        return false;
    }

    // Unix printer/serial device nodes
    for prefix in [
        "/dev/usb/lp",
        "/dev/lp",
        "/dev/ttyusb",
        "/dev/ttyacm",
        "/dev/ttys",
    ] {
        if let Some(suffix) = lower.strip_prefix(prefix) {
            if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
                return true;
            }
        }
    }

    false
}

/// Validates printer transport target strings to prevent arbitrary file overwrites, SSRF, and malformed targets.
pub fn validate_printer_target(
    conn_type: PrinterConnectionType,
    target: &str,
) -> Result<(), PrinterError> {
    let trimmed = target.trim();
    match conn_type {
        PrinterConnectionType::PreviewOnly => Ok(()),
        PrinterConnectionType::WindowsSpooler => {
            if trimmed.is_empty()
                || trimmed.contains('\0')
                || trimmed.chars().any(char::is_control)
            {
                return Err(PrinterError::InvalidTarget(
                    "اسم طابعة ويندوز (Windows Spooler) غير صالح".to_string(),
                ));
            }
            Ok(())
        }
        PrinterConnectionType::NetworkTcp => {
            if trimmed.is_empty()
                || trimmed.contains("://")
                || trimmed
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(PrinterError::InvalidTarget(
                    "عنوان الطابعة الشبكية (IP:Port) غير صالح".to_string(),
                ));
            }
            let (host, port_opt) = if let Some(rest) = trimmed.strip_prefix('[') {
                let Some(end_bracket) = rest.find(']') else {
                    return Err(PrinterError::InvalidTarget(
                        "صيغة عنوان IPv6 للطابعة غير صالحة".to_string(),
                    ));
                };
                let h = &rest[..end_bracket];
                let after = &rest[end_bracket + 1..];
                if after.is_empty() {
                    (h, None)
                } else if let Some(p) = after.strip_prefix(':') {
                    (h, Some(p))
                } else {
                    return Err(PrinterError::InvalidTarget(
                        "صيغة منفذ الطابعة الشبكية غير صالحة".to_string(),
                    ));
                }
            } else if let Some((h, p)) = trimmed.rsplit_once(':') {
                (h, Some(p))
            } else {
                (trimmed, None)
            };

            if host.is_empty() || is_forbidden_metadata_host(host) {
                return Err(PrinterError::InvalidTarget(
                    "عنوان الطابعة الشبكية مرفوض لأسباب أمنية".to_string(),
                ));
            }
            if let Some(port_str) = port_opt {
                let Ok(port) = port_str.parse::<u16>() else {
                    return Err(PrinterError::InvalidTarget(
                        "رقم منفذ الطابعة الشبكية غير صالح".to_string(),
                    ));
                };
                if port == 0 {
                    return Err(PrinterError::InvalidTarget(
                        "رقم منفذ الطابعة الشبكية يجب أن يكون أكبر من 0".to_string(),
                    ));
                }
            }
            Ok(())
        }
        PrinterConnectionType::RawDevice => {
            if !is_allowed_raw_device_path(trimmed) {
                return Err(PrinterError::InvalidTarget(
                    "مسار جهاز الطابعة غير مسموح — يُقبل فقط منفذ طابعة فعلي مثل LPT1 أو COM1 أو \\\\.\\USB001 أو /dev/usb/lp0".to_string(),
                ));
            }
            Ok(())
        }
    }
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

pub(crate) async fn write_raw_device_bytes(
    path: &str,
    bytes: &[u8],
    copies: u8,
) -> Result<DispatchOutcome, PrinterError> {
    let payload = expand_copies(bytes, copies);
    let total_bytes = payload.len();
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

/// Dispatches rendered ESC/POS bytes to the configured printer transport.
pub async fn dispatch_escpos(
    conn_type: PrinterConnectionType,
    target: &str,
    bytes: &[u8],
    copies: u8,
) -> Result<DispatchOutcome, PrinterError> {
    validate_printer_target(conn_type, target)?;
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
            write_raw_device_bytes(path, bytes, copies).await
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
    const HORZRES: i32 = 8;
    const VERTRES: i32 = 10;
    const LOGPIXELSX: i32 = 88;
    const LOGPIXELSY: i32 = 90;
    const PHYSICALWIDTH: i32 = 110;
    const PHYSICALHEIGHT: i32 = 111;
    const PHYSICALOFFSETX: i32 = 112;
    const PHYSICALOFFSETY: i32 = 113;

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateDCW(
            pwsz_driver: *const u16,
            pwsz_device: *const u16,
            psz_port: *const u16,
            pdm: *const c_void,
        ) -> *mut c_void;
        fn GetDeviceCaps(hdc: *mut c_void, index: i32) -> i32;
        fn DeleteDC(hdc: *mut c_void) -> i32;
    }

    struct DcGuard(*mut c_void);

    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DeleteDC(self.0);
                }
            }
        }
    }

    pub fn probe_driver_metrics(printer_name: &str) -> Option<super::DriverPaperMetrics> {
        let trimmed = printer_name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let driver = to_wide_null("WINSPOOL");
        let device = to_wide_null(trimmed);
        let hdc = unsafe {
            CreateDCW(
                driver.as_ptr(),
                device.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if hdc.is_null() {
            return None;
        }
        let _guard = DcGuard(hdc);

        let dpi_x = unsafe { GetDeviceCaps(hdc, LOGPIXELSX) };
        let dpi_y = unsafe { GetDeviceCaps(hdc, LOGPIXELSY) };
        let horz_res = unsafe { GetDeviceCaps(hdc, HORZRES) };
        let vert_res = unsafe { GetDeviceCaps(hdc, VERTRES) };
        let phys_w = unsafe { GetDeviceCaps(hdc, PHYSICALWIDTH) };
        let phys_h = unsafe { GetDeviceCaps(hdc, PHYSICALHEIGHT) };
        let off_x = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETX) };
        let off_y = unsafe { GetDeviceCaps(hdc, PHYSICALOFFSETY) };

        if dpi_x <= 0 || dpi_y <= 0 || phys_w <= 0 || phys_h <= 0 || horz_res <= 0 {
            return None;
        }

        let fx = f64::from(dpi_x);
        let fy = f64::from(dpi_y);
        let physical_width_mm = (f64::from(phys_w) * 25.4 / fx * 100.0).round() / 100.0;
        let physical_height_mm = (f64::from(phys_h) * 25.4 / fy * 100.0).round() / 100.0;
        let printable_width_mm = (f64::from(horz_res) * 25.4 / fx * 100.0).round() / 100.0;
        let printable_height_mm = (f64::from(vert_res.max(1)) * 25.4 / fy * 100.0).round() / 100.0;
        let offset_x_mm = (f64::from(off_x.max(0)) * 25.4 / fx * 100.0).round() / 100.0;
        let offset_y_mm = (f64::from(off_y.max(0)) * 25.4 / fy * 100.0).round() / 100.0;
        let right_offset_mm =
            ((physical_width_mm - printable_width_mm - offset_x_mm).max(0.0) * 100.0).round()
                / 100.0;

        Some(super::DriverPaperMetrics {
            physical_width_mm,
            physical_height_mm,
            printable_width_mm,
            printable_height_mm,
            offset_x_mm,
            offset_y_mm,
            right_offset_mm,
            dpi_x,
            dpi_y,
            is_roll_paper: physical_width_mm < 140.0,
        })
    }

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
                            let driver_metrics = probe_driver_metrics(name);
                            list.push(super::classify_driver_profile(super::DriverProbeInput {
                                name,
                                driver_name: driver,
                                port_name: port,
                                status,
                                driver_paper_size: paper_size,
                                horizontal_dpi: h_dpi,
                                vertical_dpi: v_dpi,
                                is_os_default: is_default,
                                driver_metrics,
                            }));
                        }
                    }
                }
            }
        }

        if list.is_empty() {
            for name in discover_printers() {
                let driver_metrics = probe_driver_metrics(&name);
                list.push(super::classify_driver_profile(super::DriverProbeInput {
                    name: &name,
                    driver_name: "",
                    port_name: "",
                    status: "Normal",
                    driver_paper_size: "",
                    horizontal_dpi: None,
                    vertical_dpi: None,
                    is_os_default: false,
                    driver_metrics,
                }));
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

/// Probes native Windows GDI `CreateDCW` + `GetDeviceCaps` physical paper dimensions for a printer.
pub fn probe_system_printer_driver_metrics(printer_name: &str) -> Option<DriverPaperMetrics> {
    #[cfg(windows)]
    {
        win_spooler::probe_driver_metrics(printer_name)
    }
    #[cfg(not(windows))]
    {
        let _ = printer_name;
        None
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

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn validates_printer_targets_against_file_overwrite_and_ssrf() {
        assert!(
            validate_printer_target(PrinterConnectionType::RawDevice, r"C:\Windows\win.ini")
                .is_err()
        );
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, "/etc/passwd").is_err());
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, "/tmp/evil.bin").is_err());
        assert!(
            validate_printer_target(PrinterConnectionType::RawDevice, r"\\.\C:\evil").is_err()
        );
        assert!(validate_printer_target(
            PrinterConnectionType::RawDevice,
            r"\\169.254.169.254\share"
        )
        .is_err());

        assert!(validate_printer_target(PrinterConnectionType::RawDevice, r"\\.\LPT1").is_ok());
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, r"\\.\COM3").is_ok());
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, r"\\.\USB001").is_ok());
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, "LPT1").is_ok());
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, "COM4").is_ok());
        assert!(validate_printer_target(
            PrinterConnectionType::RawDevice,
            r"\\pos-pc\Thermal80"
        )
        .is_ok());
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, "/dev/usb/lp0").is_ok());
        assert!(validate_printer_target(PrinterConnectionType::RawDevice, "/dev/ttyUSB0").is_ok());

        assert!(validate_printer_target(
            PrinterConnectionType::NetworkTcp,
            "169.254.169.254:80"
        )
        .is_err());
        assert!(validate_printer_target(
            PrinterConnectionType::NetworkTcp,
            "metadata.google.internal"
        )
        .is_err());
        assert!(validate_printer_target(
            PrinterConnectionType::NetworkTcp,
            "http://192.168.1.50:9100"
        )
        .is_err());
        assert!(
            validate_printer_target(PrinterConnectionType::NetworkTcp, "192.168.1.50:0").is_err()
        );
        assert!(
            validate_printer_target(PrinterConnectionType::NetworkTcp, "192.168.1.50:9100").is_ok()
        );
        assert!(validate_printer_target(PrinterConnectionType::NetworkTcp, "192.168.1.50").is_ok());
    }
}
