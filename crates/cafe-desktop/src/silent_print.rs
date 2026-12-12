//! Embedded Silent HTML Print Engine (replaces external QZ Tray process)
//! powered by Tauri v2's built-in Microsoft Edge WebView2 COM printing APIs.

use cafe_printer::{
    DispatchOutcome, HtmlPrintBackend, HtmlPrintFuture, HtmlPrintRequest, PrinterError,
};
use tokio::sync::{mpsc, oneshot};

pub const PRINT_WORKER_LABEL: &str = "injezly-print-worker";

pub struct SilentPrintJob {
    request: HtmlPrintRequest,
    reply_tx: oneshot::Sender<Result<DispatchOutcome, PrinterError>>,
}

#[derive(Clone)]
pub struct DesktopSilentPrintBackend {
    tx: mpsc::UnboundedSender<SilentPrintJob>,
}

impl DesktopSilentPrintBackend {
    pub fn new() -> (Self, mpsc::UnboundedReceiver<SilentPrintJob>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self { tx }, rx)
    }
}

impl HtmlPrintBackend for DesktopSilentPrintBackend {
    fn print_html(&self, request: HtmlPrintRequest) -> HtmlPrintFuture {
        let tx = self.tx.clone();
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            tx.send(SilentPrintJob { request, reply_tx })
                .map_err(|_| PrinterError::Io("محرك الطباعة المدمج غير متاح حالياً".to_string()))?;
            reply_rx.await.map_err(|_| {
                PrinterError::Io("انقطع اتصال محرك الطباعة المدمج قبل اكتمال المهمة".to_string())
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
    mut rx: mpsc::UnboundedReceiver<SilentPrintJob>,
) {
    tauri::async_runtime::spawn(async move {
        while let Some(job) = rx.recv().await {
            let res = execute_print_job(&app_handle, job.request).await;
            let _ = job.reply_tx.send(res);
        }
    });
}

#[cfg(windows)]
async fn execute_print_job(
    app_handle: &tauri::AppHandle,
    req: HtmlPrintRequest,
) -> Result<DispatchOutcome, PrinterError> {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tauri::Manager;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment6, ICoreWebView2PrintSettings2, ICoreWebView2_16,
        COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT, COREWEBVIEW2_PRINT_STATUS_PRINTER_UNAVAILABLE,
        COREWEBVIEW2_PRINT_STATUS_SUCCEEDED,
    };
    use webview2_com::{
        ExecuteScriptCompletedHandler, NavigationCompletedEventHandler, PrintCompletedHandler,
    };
    use windows_core::{Interface, PCWSTR};

    let printer_name = req.printer_name.trim().to_string();
    if printer_name.is_empty() {
        return Err(PrinterError::InvalidTarget(
            "اسم طابعة ويندوز مطلوب للطباعة الصامتة".to_string(),
        ));
    }

    let scale_factor = (f64::from(req.print_scale.clamp(50, 150))) / 100.0;
    let roll_width_px = (f64::from(req.paper_width_mm.clamp(48, 210)) * 96.0 / 25.4).round();

    let worker = if let Some(existing) = app_handle.get_webview_window(PRINT_WORKER_LABEL) {
        let _ = existing.set_size(tauri::LogicalSize::new(roll_width_px, 600.0));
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
        .inner_size(roll_width_px, 600.0)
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

    // Unregister navigation listener cleanly
    let token_to_remove = token_slot.lock().ok().and_then(|mut g| g.take());
    if let Some(tok) = token_to_remove {
        let _ = worker.with_webview(move |webview| unsafe {
            if let Ok(core) = webview.controller().CoreWebView2() {
                let _ = core.remove_NavigationCompleted(tok);
            }
        });
    }

    // Small settle delay for inline SVG/image layout before measuring height
    tokio::time::sleep(Duration::from_millis(60)).await;

    // 2. Measure exact rendered receipt/ticket container height in CSS pixels
    let (h_tx, h_rx) = oneshot::channel::<f64>();
    let _ = worker.with_webview(move |webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let script = "String(Math.ceil((document.querySelector('.invoice-container') ? document.querySelector('.invoice-container').getBoundingClientRect().height : 0) || (document.body ? document.body.scrollHeight : 0)))";
            let wide_script: Vec<u16> =
                script.encode_utf16().chain(std::iter::once(0)).collect();
            let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_hr, json_res| {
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

    let (page_width_in, page_height_in) = if req.paper_width_mm >= 200 {
        // A4 portrait (210mm x 297mm)
        (8.27, 11.69)
    } else {
        let w_in = (f64::from(req.paper_width_mm.clamp(48, 120))) / 25.4;
        let h_mm = ((measured_px * scale_factor * 25.4 / 96.0).ceil() + 10.0).clamp(45.0, 2000.0);
        (w_in, h_mm / 25.4)
    };
    let copies = i32::from(req.copies.clamp(1, 5));
    let bytes_len = req.html.len();

    // 3. Configure WebView2 silent print settings and call ICoreWebView2_16::Print
    let (print_tx, print_rx) = oneshot::channel::<Result<(), PrinterError>>();
    let print_tx_slot = Arc::new(Mutex::new(Some(print_tx)));
    let print_tx_for_com = print_tx_slot.clone();
    let printer_for_com = printer_name.clone();

    worker
        .with_webview(move |webview| {
            let start_res: Result<(), PrinterError> = (|| unsafe {
                let controller = webview.controller();
                let core = controller
                    .CoreWebView2()
                    .map_err(|e| PrinterError::Io(format!("تعذر الوصول إلى CoreWebView2: {e}")))?;
                let webview16: ICoreWebView2_16 = core.cast().map_err(|_| {
                    PrinterError::Io(
                        "إصدار WebView2 Runtime لا يدعم الطباعة الصامتة (يتطلب >= 1.0.1518.46)"
                            .to_string(),
                    )
                })?;
                let env6: ICoreWebView2Environment6 =
                    webview.environment().cast().map_err(|e| {
                        PrinterError::Io(format!("تعذر تهيئة بيئة إعدادات الطباعة: {e}"))
                    })?;
                let settings = env6
                    .CreatePrintSettings()
                    .map_err(|e| PrinterError::Io(format!("تعذر إنشاء إعدادات الطباعة: {e}")))?;

                let _ = settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT);
                let _ = settings.SetScaleFactor(scale_factor);
                let _ = settings.SetPageWidth(page_width_in);
                let _ = settings.SetPageHeight(page_height_in);
                let _ = settings.SetMarginTop(0.0);
                let _ = settings.SetMarginBottom(0.0);
                let _ = settings.SetMarginLeft(0.0);
                let _ = settings.SetMarginRight(0.0);
                let _ = settings.SetShouldPrintBackgrounds(true);
                let _ = settings.SetShouldPrintHeaderAndFooter(false);
                let _ = settings.SetShouldPrintSelectionOnly(false);

                let settings2: ICoreWebView2PrintSettings2 = settings.cast().map_err(|_| {
                    PrinterError::Io(
                        "إصدار WebView2 Runtime لا يدعم تحديد الطابعة الصامتة".to_string(),
                    )
                })?;
                let wide_printer: Vec<u16> = printer_for_com
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                settings2
                    .SetPrinterName(PCWSTR(wide_printer.as_ptr()))
                    .map_err(|e| PrinterError::Io(format!("تعذر تحديد اسم الطابعة: {e}")))?;
                let _ = settings2.SetCopies(copies);

                let tx_for_cb = print_tx_for_com.clone();
                let target_label = printer_for_com.clone();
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
            })();

            if let Err(e) = start_res {
                tracing::error!("silent print setup failed: {e}");
                if let Ok(mut guard) = print_tx_for_com.lock() {
                    if let Some(tx) = guard.take() {
                        let _ = tx.send(Err(e));
                    }
                }
            }
        })
        .map_err(|e| PrinterError::Io(format!("تعذر تنفيذ الطباعة الصامتة في WebView2: {e}")))?;

    let print_outcome = tokio::time::timeout(Duration::from_secs(20), print_rx)
        .await
        .map_err(|_| {
            PrinterError::ConnectionTimeout(format!(
                "انتهت مهلة انتظار استجابة الطابعة '{printer_name}'"
            ))
        })?
        .map_err(|_| PrinterError::Io("تعذر استلام نتيجة الطباعة الصامتة".to_string()))?;

    print_outcome?;

    Ok(DispatchOutcome {
        dispatched_hardware: true,
        bytes_sent: bytes_len * usize::try_from(copies).unwrap_or(1),
    })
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
