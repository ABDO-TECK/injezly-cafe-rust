//! Embedded Silent HTML Print Engine & Driver-Exact WYSIWYG PDF Previewer
//! powered by Tauri v2's built-in Microsoft Edge WebView2 COM printing APIs.

use cafe_printer::{
    DispatchOutcome, HtmlPrintBackend, HtmlPrintFuture, HtmlPrintRequest, PdfPreviewFuture,
    PrinterError,
};
use tokio::sync::{mpsc, oneshot};

pub const PRINT_WORKER_LABEL: &str = "injezly-print-worker";

pub enum SilentWorkerCommand {
    Print {
        request: HtmlPrintRequest,
        reply_tx: oneshot::Sender<Result<DispatchOutcome, PrinterError>>,
    },
    RenderPdf {
        request: HtmlPrintRequest,
        reply_tx: oneshot::Sender<Result<Vec<u8>, PrinterError>>,
    },
}

#[derive(Clone)]
pub struct DesktopSilentPrintBackend {
    tx: mpsc::UnboundedSender<SilentWorkerCommand>,
}

impl DesktopSilentPrintBackend {
    pub fn new() -> (Self, mpsc::UnboundedReceiver<SilentWorkerCommand>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self { tx }, rx)
    }
}

impl HtmlPrintBackend for DesktopSilentPrintBackend {
    fn print_html(&self, request: HtmlPrintRequest) -> HtmlPrintFuture {
        let tx = self.tx.clone();
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            tx.send(SilentWorkerCommand::Print { request, reply_tx })
                .map_err(|_| PrinterError::Io("محرك الطباعة المدمج غير متاح حالياً".to_string()))?;
            reply_rx.await.map_err(|_| {
                PrinterError::Io("انقطع اتصال محرك الطباعة المدمج قبل اكتمال المهمة".to_string())
            })?
        })
    }

    fn render_pdf_preview(&self, request: HtmlPrintRequest) -> PdfPreviewFuture {
        let tx = self.tx.clone();
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            tx.send(SilentWorkerCommand::RenderPdf { request, reply_tx })
                .map_err(|_| PrinterError::Io("محرك المعاينة المدمج غير متاح حالياً".to_string()))?;
            reply_rx.await.map_err(|_| {
                PrinterError::Io("انقطع اتصال محرك المعاينة قبل توليد ملف PDF".to_string())
            })?
        })
    }

    fn backend_name(&self) -> &'static str {
        if cfg!(windows) {
            "embedded-webview2"
        } else {
            "unsupported"
        }
    }
}

pub fn start_silent_print_worker(
    app_handle: tauri::AppHandle,
    mut rx: mpsc::UnboundedReceiver<SilentWorkerCommand>,
) {
    tauri::async_runtime::spawn(async move {
        while let Some(cmd) = rx.recv().await {
            match cmd {
                SilentWorkerCommand::Print { request, reply_tx } => {
                    let res = execute_print_job(&app_handle, request).await;
                    let _ = reply_tx.send(res);
                }
                SilentWorkerCommand::RenderPdf { request, reply_tx } => {
                    let res = execute_pdf_preview(&app_handle, request).await;
                    let _ = reply_tx.send(res);
                }
            }
        }
    });
}

#[cfg(windows)]
mod win_engine {
    use cafe_printer::{
        probe_system_printer_driver_metrics, DriverPaperMetrics, HtmlPrintRequest, PrinterError,
    };
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tauri::Manager;
    use tokio::sync::oneshot;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment6, ICoreWebView2PrintSettings2, ICoreWebView2_16, ICoreWebView2_7,
        COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT, COREWEBVIEW2_PRINT_STATUS_PRINTER_UNAVAILABLE,
        COREWEBVIEW2_PRINT_STATUS_SUCCEEDED,
    };
    use webview2_com::{
        ExecuteScriptCompletedHandler, NavigationCompletedEventHandler, PrintCompletedHandler,
        PrintToPdfCompletedHandler,
    };
    use windows_core::{Interface, PCWSTR};

    use super::PRINT_WORKER_LABEL;

    static PREVIEW_PDF_SEQ: AtomicU64 = AtomicU64::new(1);

    pub enum WorkerOutputTarget {
        HardwarePrinter { printer_name: String, copies: i32 },
        PdfFile { path: PathBuf },
    }

    struct ResolvedPrintGeometry {
        page_width_mm: f64,
        hardware_left_mm: f64,
        hardware_right_mm: f64,
        hardware_top_mm: f64,
        fixed_sheet_height_mm: Option<f64>,
        scale_factor: f64,
        layout_width_px: f64,
    }

    fn resolve_print_geometry(
        req: &HtmlPrintRequest,
        driver_metrics: Option<&DriverPaperMetrics>,
    ) -> ResolvedPrintGeometry {
        let scale_factor = f64::from(req.print_scale.clamp(50, 150)) / 100.0;
        let (
            page_width_mm,
            hardware_left_mm,
            hardware_right_mm,
            hardware_top_mm,
            fixed_sheet_height_mm,
        ) = if let Some(m) = driver_metrics {
            let sheet_h = if !m.is_roll_paper {
                Some(m.physical_height_mm.clamp(80.0, 420.0))
            } else {
                None
            };
            (
                m.physical_width_mm.clamp(40.0, 300.0),
                m.offset_x_mm.clamp(0.0, 25.0),
                m.right_offset_mm.clamp(0.0, 25.0),
                m.offset_y_mm.clamp(0.0, 25.0),
                sheet_h,
            )
        } else {
            let sheet_h = if req.paper_width_mm >= 140 {
                Some(297.0)
            } else {
                None
            };
            (
                f64::from(req.paper_width_mm.clamp(40, 250)),
                0.0,
                0.0,
                0.0,
                sheet_h,
            )
        };

        let viewport_mm = (page_width_mm - hardware_left_mm - hardware_right_mm).max(32.0);
        let layout_width_px = ((viewport_mm / scale_factor) * 96.0 / 25.4)
            .round()
            .clamp(140.0, 1600.0);

        ResolvedPrintGeometry {
            page_width_mm,
            hardware_left_mm,
            hardware_right_mm,
            hardware_top_mm,
            fixed_sheet_height_mm,
            scale_factor,
            layout_width_px,
        }
    }

    pub fn next_temp_pdf_path() -> PathBuf {
        let seq = PREVIEW_PDF_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "injezly_preview_{}_{}.pdf",
            std::process::id(),
            seq
        ))
    }

    pub async fn run_webview_print_pipeline(
        app_handle: &tauri::AppHandle,
        req: &HtmlPrintRequest,
        target: WorkerOutputTarget,
    ) -> Result<(), PrinterError> {
        let probed_metrics = if req.driver_metrics.is_some() {
            req.driver_metrics.clone()
        } else if !req.printer_name.trim().is_empty() {
            let name = req.printer_name.trim().to_string();
            tokio::task::spawn_blocking(move || probe_system_printer_driver_metrics(&name))
                .await
                .ok()
                .flatten()
        } else {
            None
        };

        let geom = resolve_print_geometry(req, probed_metrics.as_ref());

        let worker = if let Some(existing) = app_handle.get_webview_window(PRINT_WORKER_LABEL) {
            let _ = existing.set_size(tauri::LogicalSize::new(geom.layout_width_px, 600.0));
            existing
        } else {
            let url: tauri::Url = "about:blank".parse().expect("valid about:blank url");
            tauri::WebviewWindowBuilder::new(
                app_handle,
                PRINT_WORKER_LABEL,
                tauri::WebviewUrl::External(url),
            )
            .title("Injezly Silent Print Engine")
            .visible(false)
            .decorations(false)
            .skip_taskbar(true)
            .inner_size(geom.layout_width_px, 600.0)
            .build()
            .map_err(|e| PrinterError::Io(format!("تعذر تهيئة نافذة الطباعة الصامتة: {e}")))?
        };

        // 1. Load HTML into the hidden WebView2 worker and await NavigationCompleted
        let (nav_tx, nav_rx) = oneshot::channel::<()>();
        let nav_tx_slot = Arc::new(Mutex::new(Some(nav_tx)));
        let token_slot = Arc::new(Mutex::new(None::<i64>));
        let html_to_load = req.html.clone();
        let token_slot_for_nav = token_slot.clone();

        let (reg_tx, reg_rx) = oneshot::channel::<Result<(), PrinterError>>();
        worker
            .with_webview(move |webview| {
                let res = unsafe {
                    let controller = webview.controller();
                    match controller.CoreWebView2() {
                        Ok(core) => {
                            let mut token: i64 = 0;
                            let nav_slot = nav_tx_slot.clone();
                            let handler = NavigationCompletedEventHandler::create(Box::new(
                                move |_sender, _args| {
                                    if let Ok(mut guard) = nav_slot.lock() {
                                        if let Some(tx) = guard.take() {
                                            let _ = tx.send(());
                                        }
                                    }
                                    Ok(())
                                },
                            ));
                            if let Err(e) = core.add_NavigationCompleted(&handler, &mut token) {
                                Err(PrinterError::Io(format!(
                                    "تعذر ربط حدث تحميل مستند الطباعة: {e}"
                                )))
                            } else {
                                if let Ok(mut t_guard) = token_slot_for_nav.lock() {
                                    *t_guard = Some(token);
                                }
                                let wide_html: Vec<u16> = html_to_load
                                    .encode_utf16()
                                    .chain(std::iter::once(0))
                                    .collect();
                                core.NavigateToString(PCWSTR(wide_html.as_ptr()))
                                    .map_err(|e| {
                                        PrinterError::Io(format!("تعذر تحميل HTML للطباعة: {e}"))
                                    })
                            }
                        }
                        Err(e) => Err(PrinterError::Io(format!(
                            "تعذر الوصول إلى CoreWebView2: {e}"
                        ))),
                    }
                };
                let _ = reg_tx.send(res);
            })
            .map_err(|e| PrinterError::Io(format!("تعذر جدولة مهمة WebView2: {e}")))?;

        reg_rx
            .await
            .map_err(|_| PrinterError::Io("تعذر بدء تحميل مستند الطباعة".to_string()))??;

        let _ = tokio::time::timeout(Duration::from_secs(10), nav_rx).await;

        let token_to_remove = token_slot.lock().ok().and_then(|mut g| g.take());
        if let Some(tok) = token_to_remove {
            let _ = worker.with_webview(move |webview| unsafe {
                if let Ok(core) = webview.controller().CoreWebView2() {
                    let _ = core.remove_NavigationCompleted(tok);
                }
            });
        }

        tokio::time::sleep(Duration::from_millis(60)).await;

        // 2. Measure exact rendered container height in CSS pixels
        let (h_tx, h_rx) = oneshot::channel::<f64>();
        let _ = worker.with_webview(move |webview| unsafe {
            if let Ok(core) = webview.controller().CoreWebView2() {
                let script = "String(Math.ceil((document.querySelector('.invoice-container') ? document.querySelector('.invoice-container').getBoundingClientRect().height : 0) || (document.body ? document.body.scrollHeight : 0)))";
                let wide_script: Vec<u16> =
                    script.encode_utf16().chain(std::iter::once(0)).collect();
                let handler =
                    ExecuteScriptCompletedHandler::create(Box::new(move |_hr, json_res| {
                        let trimmed = json_res.trim().trim_matches('"');
                        let px = trimmed.parse::<f64>().unwrap_or(720.0);
                        let _ = h_tx.send(px);
                        Ok(())
                    }));
                let _ = core.ExecuteScript(PCWSTR(wide_script.as_ptr()), &handler);
            }
        });

        let measured_px = tokio::time::timeout(Duration::from_secs(3), h_rx)
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(720.0);

        let page_width_in = geom.page_width_mm / 25.4;
        let page_height_in = match geom.fixed_sheet_height_mm {
            Some(fixed_mm) => fixed_mm / 25.4,
            None => {
                let h_mm = ((measured_px * geom.scale_factor * 25.4 / 96.0).ceil()
                    + geom.hardware_top_mm
                    + 10.0)
                    .clamp(45.0, 2000.0);
                h_mm / 25.4
            }
        };

        // 3. Configure identical ICoreWebView2PrintSettings for both hardware Print & WYSIWYG PDF Preview
        let (done_tx, done_rx) = oneshot::channel::<Result<(), PrinterError>>();
        let done_tx_slot = Arc::new(Mutex::new(Some(done_tx)));
        let done_tx_for_com = done_tx_slot.clone();

        worker
            .with_webview(move |webview| {
                let start_res: Result<(), PrinterError> = (|| unsafe {
                    let controller = webview.controller();
                    let core = controller
                        .CoreWebView2()
                        .map_err(|e| PrinterError::Io(format!("تعذر الوصول إلى CoreWebView2: {e}")))?;
                    let env6: ICoreWebView2Environment6 =
                        webview.environment().cast().map_err(|e| {
                            PrinterError::Io(format!("تعذر تهيئة بيئة إعدادات الطباعة: {e}"))
                        })?;
                    let settings = env6
                        .CreatePrintSettings()
                        .map_err(|e| PrinterError::Io(format!("تعذر إنشاء إعدادات الطباعة: {e}")))?;

                    let _ = settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT);
                    let _ = settings.SetScaleFactor(geom.scale_factor);
                    let _ = settings.SetPageWidth(page_width_in);
                    let _ = settings.SetPageHeight(page_height_in);
                    let _ = settings.SetMarginTop(geom.hardware_top_mm / 25.4);
                    let _ = settings.SetMarginBottom(0.0);
                    let _ = settings.SetMarginLeft(geom.hardware_left_mm / 25.4);
                    let _ = settings.SetMarginRight(geom.hardware_right_mm / 25.4);
                    let _ = settings.SetShouldPrintBackgrounds(true);
                    let _ = settings.SetShouldPrintHeaderAndFooter(false);
                    let _ = settings.SetShouldPrintSelectionOnly(false);

                    match target {
                        WorkerOutputTarget::HardwarePrinter { printer_name, copies } => {
                            let webview16: ICoreWebView2_16 = core.cast().map_err(|_| {
                                PrinterError::Io(
                                    "إصدار WebView2 Runtime لا يدعم الطباعة الصامتة (يتطلب >= 1.0.1518.46)"
                                        .to_string(),
                                )
                            })?;
                            let settings2: ICoreWebView2PrintSettings2 = settings.cast().map_err(|_| {
                                PrinterError::Io(
                                    "إصدار WebView2 Runtime لا يدعم تحديد الطابعة الصامتة".to_string(),
                                )
                            })?;
                            let wide_printer: Vec<u16> = printer_name
                                .encode_utf16()
                                .chain(std::iter::once(0))
                                .collect();
                            settings2
                                .SetPrinterName(PCWSTR(wide_printer.as_ptr()))
                                .map_err(|e| PrinterError::Io(format!("تعذر تحديد اسم الطابعة: {e}")))?;
                            let _ = settings2.SetCopies(copies);

                            let tx_for_cb = done_tx_for_com.clone();
                            let target_label = printer_name.clone();
                            let handler = PrintCompletedHandler::create(Box::new(move |hr, status| {
                                let outcome = match hr {
                                    Err(e) => Err(PrinterError::Io(format!(
                                        "فشل إرسال أمر الطباعة إلى '{target_label}': {e}"
                                    ))),
                                    Ok(()) if status == COREWEBVIEW2_PRINT_STATUS_SUCCEEDED => Ok(()),
                                    Ok(()) if status == COREWEBVIEW2_PRINT_STATUS_PRINTER_UNAVAILABLE => {
                                        Err(PrinterError::Io(format!(
                                            "الطابعة '{target_label}' غير متاحة أو غير متصلة"
                                        )))
                                    }
                                    Ok(()) => Err(PrinterError::Io(format!(
                                        "تعذر إتمام الطباعة على '{target_label}' (status={})",
                                        status.0
                                    ))),
                                };
                                if let Ok(mut guard) = tx_for_cb.lock() {
                                    if let Some(tx) = guard.take() {
                                        let _ = tx.send(outcome);
                                    }
                                }
                                Ok(())
                            }));

                            webview16
                                .Print(&settings, &handler)
                                .map_err(|e| PrinterError::Io(format!("فشل تشغيل الطباعة الصامتة: {e}")))
                        }
                        WorkerOutputTarget::PdfFile { path } => {
                            let webview7: ICoreWebView2_7 = core.cast().map_err(|_| {
                                PrinterError::Io(
                                    "إصدار WebView2 Runtime لا يدعم معاينة PrintToPdf".to_string(),
                                )
                            })?;
                            let path_str = path.to_string_lossy().to_string();
                            let wide_path: Vec<u16> = path_str
                                .encode_utf16()
                                .chain(std::iter::once(0))
                                .collect();

                            let tx_for_cb = done_tx_for_com.clone();
                            let handler = PrintToPdfCompletedHandler::create(Box::new(
                                move |hr, is_successful| {
                                    let outcome = match hr {
                                        Err(e) => Err(PrinterError::Io(format!(
                                            "فشل توليد معاينة PDF: {e}"
                                        ))),
                                        Ok(()) if is_successful => Ok(()),
                                        Ok(()) => Err(PrinterError::Io(
                                            "لم يتمكن WebView2 من حفظ معاينة PDF".to_string(),
                                        )),
                                    };
                                    if let Ok(mut guard) = tx_for_cb.lock() {
                                        if let Some(tx) = guard.take() {
                                            let _ = tx.send(outcome);
                                        }
                                    }
                                    Ok(())
                                },
                            ));

                            webview7
                                .PrintToPdf(PCWSTR(wide_path.as_ptr()), &settings, &handler)
                                .map_err(|e| PrinterError::Io(format!("فشل تشغيل PrintToPdf: {e}")))
                        }
                    }
                })();

                if let Err(e) = start_res {
                    tracing::error!("silent print/pdf setup failed: {e}");
                    if let Ok(mut guard) = done_tx_for_com.lock() {
                        if let Some(tx) = guard.take() {
                            let _ = tx.send(Err(e));
                        }
                    }
                }
            })
            .map_err(|e| PrinterError::Io(format!("تعذر تنفيذ المهمة في WebView2: {e}")))?;

        tokio::time::timeout(Duration::from_secs(20), done_rx)
            .await
            .map_err(|_| {
                PrinterError::ConnectionTimeout(
                    "انتهت مهلة انتظار استجابة محرك WebView2".to_string(),
                )
            })?
            .map_err(|_| PrinterError::Io("تعذر استلام نتيجة محرك الطباعة المدمج".to_string()))?
    }
}

#[cfg(windows)]
async fn execute_print_job(
    app_handle: &tauri::AppHandle,
    req: HtmlPrintRequest,
) -> Result<DispatchOutcome, PrinterError> {
    let printer_name = req.printer_name.trim().to_string();
    if printer_name.is_empty() {
        return Err(PrinterError::InvalidTarget(
            "اسم طابعة ويندوز مطلوب للطباعة الصامتة".to_string(),
        ));
    }
    let copies = i32::from(req.copies.clamp(1, 5));
    let bytes_len = req.html.len();

    win_engine::run_webview_print_pipeline(
        app_handle,
        &req,
        win_engine::WorkerOutputTarget::HardwarePrinter {
            printer_name,
            copies,
        },
    )
    .await?;

    Ok(DispatchOutcome {
        dispatched_hardware: true,
        bytes_sent: bytes_len * usize::try_from(copies).unwrap_or(1),
    })
}

#[cfg(windows)]
async fn execute_pdf_preview(
    app_handle: &tauri::AppHandle,
    req: HtmlPrintRequest,
) -> Result<Vec<u8>, PrinterError> {
    let pdf_path = win_engine::next_temp_pdf_path();
    let res = win_engine::run_webview_print_pipeline(
        app_handle,
        &req,
        win_engine::WorkerOutputTarget::PdfFile {
            path: pdf_path.clone(),
        },
    )
    .await;

    if let Err(err) = res {
        let _ = tokio::fs::remove_file(&pdf_path).await;
        return Err(err);
    }

    let bytes = tokio::fs::read(&pdf_path)
        .await
        .map_err(|e| PrinterError::Io(format!("تعذر قراءة ملف معاينة PDF: {e}")));
    let _ = tokio::fs::remove_file(&pdf_path).await;
    bytes
}

#[cfg(not(windows))]
async fn execute_print_job(
    _app_handle: &tauri::AppHandle,
    _req: HtmlPrintRequest,
) -> Result<DispatchOutcome, PrinterError> {
    Err(PrinterError::UnsupportedPlatform(
        "محرك الطباعة الصامت WebView2 متاح على نظام ويندوز فقط".to_string(),
    ))
}

#[cfg(not(windows))]
async fn execute_pdf_preview(
    _app_handle: &tauri::AppHandle,
    _req: HtmlPrintRequest,
) -> Result<Vec<u8>, PrinterError> {
    Err(PrinterError::UnsupportedPlatform(
        "معاينة PDF المطابقة متاحة على نظام ويندوز فقط".to_string(),
    ))
}
