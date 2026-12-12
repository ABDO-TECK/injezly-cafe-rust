//! Smart Windows printer driver auto-detection and physical geometry calibration profiles.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DriverPaperMetrics {
    pub physical_width_mm: f64,
    pub physical_height_mm: f64,
    pub printable_width_mm: f64,
    pub printable_height_mm: f64,
    pub offset_x_mm: f64,
    pub offset_y_mm: f64,
    pub right_offset_mm: f64,
    pub dpi_x: i32,
    pub dpi_y: i32,
    pub is_roll_paper: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PrinterLayoutSettings {
    pub paper_width_mm: i32,
    pub printable_width_mm: i32,
    pub font_size_px: i32,
    pub font_weight: i32,
    pub border_width_pt: f64,
    pub margin_mm: i32,
    pub print_scale: i32,
    pub line_height_pct: i32,
}

impl Default for PrinterLayoutSettings {
    fn default() -> Self {
        Self::for_kind("thermal_80")
    }
}

impl PrinterLayoutSettings {
    pub fn for_kind(kind: &str) -> Self {
        match kind.trim() {
            "thermal_58" => Self {
                paper_width_mm: 58,
                printable_width_mm: 48,
                font_size_px: 10,
                font_weight: 600,
                border_width_pt: 0.75,
                margin_mm: 1,
                print_scale: 100,
                line_height_pct: 118,
            },
            "a4_office" => Self {
                paper_width_mm: 210,
                printable_width_mm: 76,
                font_size_px: 11,
                font_weight: 600,
                border_width_pt: 0.75,
                margin_mm: 6,
                print_scale: 100,
                line_height_pct: 125,
            },
            "pdf_virtual" => Self {
                paper_width_mm: 80,
                printable_width_mm: 74,
                font_size_px: 11,
                font_weight: 600,
                border_width_pt: 0.75,
                margin_mm: 2,
                print_scale: 100,
                line_height_pct: 125,
            },
            _ => Self {
                paper_width_mm: 80,
                printable_width_mm: 72,
                font_size_px: 11,
                font_weight: 600,
                border_width_pt: 1.0,
                margin_mm: 1,
                print_scale: 100,
                line_height_pct: 122,
            },
        }
    }

    pub fn for_paper_width(paper_width_mm: i32) -> Self {
        if paper_width_mm <= 64 {
            Self::for_kind("thermal_58")
        } else if paper_width_mm >= 140 {
            Self::for_kind("a4_office")
        } else {
            Self::for_kind("thermal_80")
        }
    }

    pub fn sanitized(&self) -> Self {
        let paper_width_mm = self.paper_width_mm.clamp(40, 250);
        let printable_width_mm = self.printable_width_mm.clamp(35, paper_width_mm);
        let font_size_px = self.font_size_px.clamp(7, 20);
        let rounded_weight = ((self.font_weight.clamp(400, 900) + 50) / 100) * 100;
        let font_weight = rounded_weight.clamp(400, 900);
        let border_width_pt = (self.border_width_pt * 4.0).round() / 4.0;
        let border_width_pt = border_width_pt.clamp(0.25, 3.0);
        let margin_mm = self.margin_mm.clamp(0, 15);
        let print_scale = self.print_scale.clamp(50, 150);
        let line_height_pct = self.line_height_pct.clamp(100, 180);

        Self {
            paper_width_mm,
            printable_width_mm,
            font_size_px,
            font_weight,
            border_width_pt,
            margin_mm,
            print_scale,
            line_height_pct,
        }
    }
}

/// Computes optimal HTML/print settings directly from physical Windows GDI driver capabilities.
pub fn layout_from_driver_metrics(
    metrics: &DriverPaperMetrics,
    printer_kind: &str,
) -> PrinterLayoutSettings {
    if metrics.is_roll_paper {
        let paper_width_mm = (metrics.physical_width_mm.round() as i32).clamp(40, 140);
        let safe_printable = (metrics.printable_width_mm - 2.0)
            .floor()
            .max(38.0)
            .min(metrics.printable_width_mm);
        let printable_width_mm = (safe_printable as i32).clamp(38, paper_width_mm);
        let font_size_px = if printable_width_mm <= 46 {
            8
        } else if printable_width_mm <= 54 {
            9
        } else if printable_width_mm <= 64 {
            10
        } else if printable_width_mm <= 76 {
            11
        } else {
            12
        };
        let margin_mm = if metrics.offset_x_mm >= 1.5 { 0 } else { 1 };
        let line_height_pct = if printable_width_mm <= 54 { 118 } else { 122 };
        PrinterLayoutSettings {
            paper_width_mm,
            printable_width_mm,
            font_size_px,
            font_weight: 600,
            border_width_pt: 0.75,
            margin_mm,
            print_scale: 100,
            line_height_pct,
        }
    } else {
        let paper_width_mm = (metrics.physical_width_mm.round() as i32).clamp(140, 250);
        let printable_width_mm = match printer_kind.trim() {
            "thermal_58" => 48,
            "thermal_80" => 72,
            _ => 76,
        };
        let font_size_px = if printable_width_mm <= 54 { 10 } else { 11 };
        PrinterLayoutSettings {
            paper_width_mm,
            printable_width_mm,
            font_size_px,
            font_weight: 600,
            border_width_pt: 0.75,
            margin_mm: 6,
            print_scale: 100,
            line_height_pct: 125,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedSystemPrinter {
    pub name: String,
    pub driver_name: String,
    pub port_name: String,
    pub status: String,
    pub driver_paper_size: String,
    pub horizontal_dpi: Option<i32>,
    pub vertical_dpi: Option<i32>,
    pub is_os_default: bool,
    pub printer_kind: String,
    pub detected_label_ar: String,
    pub detected_label_en: String,
    pub detection_reason_ar: String,
    pub detection_reason_en: String,
    pub recommended_layout: PrinterLayoutSettings,
    pub recommended_auto_cut: bool,
    pub recommended_open_drawer: bool,
    pub driver_metrics: Option<DriverPaperMetrics>,
    pub driver_warning_ar: Option<String>,
    pub driver_warning_en: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DriverProbeInput<'a> {
    pub name: &'a str,
    pub driver_name: &'a str,
    pub port_name: &'a str,
    pub status: &'a str,
    pub driver_paper_size: &'a str,
    pub horizontal_dpi: Option<i32>,
    pub vertical_dpi: Option<i32>,
    pub is_os_default: bool,
    pub driver_metrics: Option<DriverPaperMetrics>,
}

fn contains_any(haystack: &str, tokens: &[&str]) -> bool {
    tokens.iter().any(|tok| haystack.contains(tok))
}

pub fn classify_driver_profile(input: DriverProbeInput<'_>) -> DetectedSystemPrinter {
    let combined = format!(
        "{} {} {}",
        input.name.to_ascii_lowercase(),
        input.driver_name.to_ascii_lowercase(),
        input.driver_paper_size.to_ascii_lowercase()
    );

    let virtual_tokens = [
        "microsoft print to pdf",
        "microsoft xps",
        "xps document",
        "pdf",
        "onenote",
        "fax",
    ];
    let thermal_58_tokens = [
        "58mm", "58(", "48mm", "xp-58", "pos-58", "pos58", "rp58", "gp-58", "zj-58", "tp58",
        "pt-210", "mpt-2", "rpp02", "2 inch",
    ];
    let thermal_80_tokens = [
        "80mm", "80(", "72mm", "72.1", "xp-80", "xp-q", "xp-c", "xp-n", "xp-t", "pos-80", "pos80",
        "tm-t", "tm-m", "tm-u", "srp-", "tsp100", "tsp143", "tsp650", "rp80", "rp326", "rp327",
        "gp-80", "tp80", "ct-s", "xprinter", "epson tm", "bixolon", "rongta", "star tsp",
        "citizen", "sewoo", "hprt", "zywell", "sunmi", "receipt", "thermal", "pos", "roll",
    ];

    let effective_h_dpi = input
        .driver_metrics
        .as_ref()
        .map(|m| m.dpi_x)
        .or(input.horizontal_dpi);
    let effective_v_dpi = input
        .driver_metrics
        .as_ref()
        .map(|m| m.dpi_y)
        .or(input.vertical_dpi);

    let is_virtual = contains_any(&combined, &virtual_tokens);
    let has_58_token = contains_any(&combined, &thermal_58_tokens);
    let has_80_token = contains_any(&combined, &thermal_80_tokens);
    let is_thermal_dpi =
        effective_h_dpi.is_some_and(|d| (170..=220).contains(&d)) && !combined.contains("fax");

    let mut warning_ar: Option<String> = None;
    let mut warning_en: Option<String> = None;

    let (printer_kind, label_ar, label_en, recommended_auto_cut, recommended_open_drawer) =
        if is_virtual {
            (
                "pdf_virtual",
                "طابعة PDF / معاينة رقمية",
                "Virtual PDF / XPS Printer",
                false,
                false,
            )
        } else if let Some(ref m) = input.driver_metrics {
            if m.physical_width_mm <= 64.0 {
                (
                    "thermal_58",
                    "طابعة حرارية 58 مم",
                    "58mm Thermal Printer",
                    true,
                    true,
                )
            } else if m.physical_width_mm <= 120.0 {
                (
                    "thermal_80",
                    "طابعة حرارية 80 مم",
                    "80mm Thermal Printer",
                    true,
                    true,
                )
            } else if has_58_token || has_80_token || is_thermal_dpi {
                let kind = if has_58_token {
                    "thermal_58"
                } else {
                    "thermal_80"
                };
                warning_ar = Some(format!(
                    "تنبيه: الطابعة حرارية لكن مقاس الورق المضبوط حالياً في تعريف ويندوز هو ({:.0}×{:.0} مم - A4). تم حصر عرض الفاتورة ليتناسب مع الرول، ويُفضل ضبط الورق داخل تفضيلات الطابعة بويندوز.",
                    m.physical_width_mm, m.physical_height_mm
                ));
                warning_en = Some(format!(
                    "Warning: This looks like a thermal printer, but Windows driver paper is set to {:.0}x{:.0}mm (A4). Receipt width was constrained automatically; consider setting roll paper in Windows Printing Preferences.",
                    m.physical_width_mm, m.physical_height_mm
                ));
                (
                    kind,
                    if kind == "thermal_58" {
                        "طابعة حرارية 58 مم (تعريف A4)"
                    } else {
                        "طابعة حرارية 80 مم (تعريف A4)"
                    },
                    if kind == "thermal_58" {
                        "58mm Thermal (Driver set to A4)"
                    } else {
                        "80mm Thermal (Driver set to A4)"
                    },
                    true,
                    true,
                )
            } else {
                (
                    "a4_office",
                    "طابعة مكتبية / A4",
                    "Office / A4 Printer",
                    false,
                    false,
                )
            }
        } else if has_58_token {
            (
                "thermal_58",
                "طابعة حرارية 58 مم",
                "58mm Thermal Printer",
                true,
                true,
            )
        } else if has_80_token || is_thermal_dpi {
            (
                "thermal_80",
                "طابعة حرارية 80 مم",
                "80mm Thermal Printer",
                true,
                true,
            )
        } else {
            (
                "a4_office",
                "طابعة مكتبية / A4",
                "Office / A4 Printer",
                false,
                false,
            )
        };

    let recommended_layout = if let Some(ref m) = input.driver_metrics {
        layout_from_driver_metrics(m, printer_kind)
    } else {
        PrinterLayoutSettings::for_kind(printer_kind)
    };

    let (reason_ar, reason_en) = if let Some(ref m) = input.driver_metrics {
        (
            format!(
                "قراءة فعلية من تعريف ويندوز: عرض الورقة {:.1} مم · منطقة الطباعة {:.1} مم · هامش العتاد {:.1} مم · دقة {} DPI (تطبيق {} مم)",
                m.physical_width_mm,
                m.printable_width_mm,
                m.offset_x_mm,
                m.dpi_x,
                recommended_layout.printable_width_mm
            ),
            format!(
                "Measured directly from Windows GDI driver: paper {:.1}mm · printable {:.1}mm · hardware offset {:.1}mm · {} DPI (applying {}mm)",
                m.physical_width_mm,
                m.printable_width_mm,
                m.offset_x_mm,
                m.dpi_x,
                recommended_layout.printable_width_mm
            ),
        )
    } else {
        (
            format!(
                "تصنيف ذكي من اسم الطابعة والتعريف (عرض {} مم · خط {}px).",
                recommended_layout.paper_width_mm, recommended_layout.font_size_px
            ),
            format!(
                "Classified from printer name/driver ({}mm paper · {}px font).",
                recommended_layout.paper_width_mm, recommended_layout.font_size_px
            ),
        )
    };

    DetectedSystemPrinter {
        name: input.name.trim().to_string(),
        driver_name: input.driver_name.trim().to_string(),
        port_name: input.port_name.trim().to_string(),
        status: input.status.trim().to_string(),
        driver_paper_size: input.driver_paper_size.trim().to_string(),
        horizontal_dpi: effective_h_dpi,
        vertical_dpi: effective_v_dpi,
        is_os_default: input.is_os_default,
        printer_kind: printer_kind.to_string(),
        detected_label_ar: label_ar.to_string(),
        detected_label_en: label_en.to_string(),
        detection_reason_ar: reason_ar,
        detection_reason_en: reason_en,
        recommended_layout,
        recommended_auto_cut,
        recommended_open_drawer,
        driver_metrics: input.driver_metrics,
        driver_warning_ar: warning_ar,
        driver_warning_en: warning_en,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibrates_directly_from_real_gdi_driver_metrics() {
        let xp80_metrics = DriverPaperMetrics {
            physical_width_mm: 72.1,
            physical_height_mm: 297.0,
            printable_width_mm: 72.1,
            printable_height_mm: 297.0,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            right_offset_mm: 0.0,
            dpi_x: 203,
            dpi_y: 203,
            is_roll_paper: true,
        };
        let xp80 = classify_driver_profile(DriverProbeInput {
            name: "XP-80C",
            driver_name: "XP-80C",
            port_name: "USB001",
            status: "Normal",
            driver_paper_size: "80 x 297 mm",
            horizontal_dpi: Some(203),
            vertical_dpi: Some(203),
            is_os_default: true,
            driver_metrics: Some(xp80_metrics),
        });
        assert_eq!(xp80.printer_kind, "thermal_80");
        assert_eq!(xp80.recommended_layout.paper_width_mm, 72);
        assert_eq!(xp80.recommended_layout.printable_width_mm, 70);
        assert_eq!(xp80.recommended_layout.print_scale, 100);
        assert!(xp80.driver_warning_ar.is_none());

        let epson_offset_metrics = DriverPaperMetrics {
            physical_width_mm: 80.0,
            physical_height_mm: 297.0,
            printable_width_mm: 72.0,
            printable_height_mm: 290.0,
            offset_x_mm: 4.0,
            offset_y_mm: 2.0,
            right_offset_mm: 4.0,
            dpi_x: 180,
            dpi_y: 180,
            is_roll_paper: true,
        };
        let epson = classify_driver_profile(DriverProbeInput {
            name: "Cashier EPSON",
            driver_name: "EPSON TM-T20III Receipt",
            port_name: "USB002",
            status: "Normal",
            driver_paper_size: "Roll Paper 80mm",
            horizontal_dpi: Some(180),
            vertical_dpi: Some(180),
            is_os_default: false,
            driver_metrics: Some(epson_offset_metrics),
        });
        assert_eq!(epson.recommended_layout.paper_width_mm, 80);
        assert_eq!(epson.recommended_layout.printable_width_mm, 70);
        assert_eq!(epson.recommended_layout.margin_mm, 0);

        let pos58_metrics = DriverPaperMetrics {
            physical_width_mm: 58.0,
            physical_height_mm: 210.0,
            printable_width_mm: 48.0,
            printable_height_mm: 205.0,
            offset_x_mm: 5.0,
            offset_y_mm: 1.0,
            right_offset_mm: 5.0,
            dpi_x: 203,
            dpi_y: 203,
            is_roll_paper: true,
        };
        let pos58 = classify_driver_profile(DriverProbeInput {
            name: "Counter 2",
            driver_name: "Generic Roll",
            port_name: "USB003",
            status: "Normal",
            driver_paper_size: "",
            horizontal_dpi: None,
            vertical_dpi: None,
            is_os_default: false,
            driver_metrics: Some(pos58_metrics),
        });
        assert_eq!(pos58.printer_kind, "thermal_58");
        assert_eq!(pos58.recommended_layout.paper_width_mm, 58);
        assert_eq!(pos58.recommended_layout.printable_width_mm, 46);
        assert_eq!(pos58.recommended_layout.font_size_px, 8);

        let misconfigured_a4_thermal = DriverPaperMetrics {
            physical_width_mm: 210.0,
            physical_height_mm: 297.0,
            printable_width_mm: 210.0,
            printable_height_mm: 297.0,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            right_offset_mm: 0.0,
            dpi_x: 203,
            dpi_y: 203,
            is_roll_paper: false,
        };
        let warned = classify_driver_profile(DriverProbeInput {
            name: "XP-80C",
            driver_name: "Generic Driver",
            port_name: "USB004",
            status: "Normal",
            driver_paper_size: "A4",
            horizontal_dpi: Some(203),
            vertical_dpi: Some(203),
            is_os_default: false,
            driver_metrics: Some(misconfigured_a4_thermal),
        });
        assert_eq!(warned.printer_kind, "thermal_80");
        assert!(warned.driver_warning_ar.is_some());
        assert_eq!(warned.recommended_layout.printable_width_mm, 72);
    }
}
