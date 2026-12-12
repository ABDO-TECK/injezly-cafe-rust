//! Smart Windows printer driver auto-detection and layout calibration profiles.

use serde::{Deserialize, Serialize};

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
                print_scale: 95,
                line_height_pct: 120,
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
                print_scale: 95,
                line_height_pct: 125,
            },
        }
    }

    pub fn for_paper_width(paper_width_mm: i32) -> Self {
        if paper_width_mm <= 58 {
            Self::for_kind("thermal_58")
        } else if paper_width_mm >= 200 {
            Self::for_kind("a4_office")
        } else {
            Self::for_kind("thermal_80")
        }
    }

    pub fn sanitized(&self) -> Self {
        let paper_width_mm = if self.paper_width_mm <= 58 {
            58
        } else if self.paper_width_mm >= 200 {
            210
        } else {
            80
        };
        let max_printable = paper_width_mm.clamp(40, 210);
        let printable_width_mm = self.printable_width_mm.clamp(40, max_printable);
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
}

fn contains_any(haystack: &str, tokens: &[&str]) -> bool {
    tokens.iter().any(|tok| haystack.contains(tok))
}

#[allow(clippy::too_many_arguments)]
pub fn classify_driver_profile(
    name: &str,
    driver_name: &str,
    port_name: &str,
    status: &str,
    driver_paper_size: &str,
    horizontal_dpi: Option<i32>,
    vertical_dpi: Option<i32>,
    is_os_default: bool,
) -> DetectedSystemPrinter {
    let combined = format!(
        "{} {} {}",
        name.to_ascii_lowercase(),
        driver_name.to_ascii_lowercase(),
        driver_paper_size.to_ascii_lowercase()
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

    let is_thermal_dpi = horizontal_dpi.is_some_and(|d| (170..=220).contains(&d))
        && !combined.contains("fax");

    let (
        printer_kind,
        detected_label_ar,
        detected_label_en,
        detection_reason_ar,
        detection_reason_en,
        recommended_auto_cut,
        recommended_open_drawer,
    ) = if contains_any(&combined, &virtual_tokens) {
        (
            "pdf_virtual",
            "طابعة PDF / معاينة رقمية",
            "Virtual PDF / XPS Printer",
            "تم التعرف عليها كطابعة ملفات PDF/XPS، وضُبطت تلقائياً بعرض 80 مم متوازن لملفات الفواتير الرقمية.",
            "Detected as a PDF/XPS virtual printer; auto-calibrated to balanced 80mm receipt geometry.",
            false,
            false,
        )
    } else if contains_any(&combined, &thermal_58_tokens) {
        (
            "thermal_58",
            "طابعة حرارية 58 مم",
            "58mm Thermal Printer",
            "رُصدت مواصفات رول 58 مم من الاسم أو التعريف، وضُبطت بعرض طباعة فعلي 48 مم وخط 10px وحدود دقيقة.",
            "Matched 58mm thermal roll profile; set to 48mm printable width, 10px font, and 0.75pt borders.",
            true,
            true,
        )
    } else if contains_any(&combined, &thermal_80_tokens) || is_thermal_dpi {
        let reason_ar = if is_thermal_dpi && !contains_any(&combined, &thermal_80_tokens) {
            "تم اكتشاف دقة طباعة حرارية (~203 DPI) من تعريف ويندوز، وضُبطت تلقائياً على مقاس 80 مم (72 مم فعلي)."
        } else {
            "رُصدت طابعة إيصالات حرارية 80 مم من التعريف، وضُبطت بعرض طباعة فعلي 72 مم وخط 11px بنسبة 95% لمنع التضخم."
        };
        let reason_en = if is_thermal_dpi && !contains_any(&combined, &thermal_80_tokens) {
            "Detected ~203 DPI thermal resolution from Windows driver; calibrated to 80mm roll (72mm printable)."
        } else {
            "Matched 80mm thermal driver; calibrated to 72mm printable width, 11px font, 600 weight, and 95% scale."
        };
        (
            "thermal_80",
            "طابعة حرارية 80 مم",
            "80mm Thermal Printer",
            reason_ar,
            reason_en,
            true,
            true,
        )
    } else {
        (
            "a4_office",
            "طابعة مكتبية / A4",
            "Office / A4 Printer",
            "لم يُرصد تعريف حراري 58/80 مم (ورق قياسي مثل A4)، فتم تفعيل وضع صفحة A4 بهوامش مريحة وإيصال متوسّط 76 مم.",
            "Detected standard office/A4 driver; configured for A4 sheet sizing with centered 76mm receipt width.",
            false,
            false,
        )
    };

    DetectedSystemPrinter {
        name: name.trim().to_string(),
        driver_name: driver_name.trim().to_string(),
        port_name: port_name.trim().to_string(),
        status: status.trim().to_string(),
        driver_paper_size: driver_paper_size.trim().to_string(),
        horizontal_dpi,
        vertical_dpi,
        is_os_default,
        printer_kind: printer_kind.to_string(),
        detected_label_ar: detected_label_ar.to_string(),
        detected_label_en: detected_label_en.to_string(),
        detection_reason_ar: detection_reason_ar.to_string(),
        detection_reason_en: detection_reason_en.to_string(),
        recommended_layout: PrinterLayoutSettings::for_kind(printer_kind),
        recommended_auto_cut,
        recommended_open_drawer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_drivers_accurately() {
        let xp80 = classify_driver_profile(
            "XP-80C",
            "XP-80C Driver",
            "USB001",
            "Normal",
            "Roll Paper 80 x 297 mm",
            Some(203),
            Some(203),
            true,
        );
        assert_eq!(xp80.printer_kind, "thermal_80");
        assert_eq!(xp80.recommended_layout.paper_width_mm, 80);
        assert_eq!(xp80.recommended_layout.printable_width_mm, 72);
        assert!(xp80.recommended_auto_cut);

        let pos58 = classify_driver_profile(
            "POS-58 Printer",
            "Generic / POS-58",
            "USB002",
            "Normal",
            "58mm",
            Some(203),
            Some(203),
            false,
        );
        assert_eq!(pos58.printer_kind, "thermal_58");
        assert_eq!(pos58.recommended_layout.paper_width_mm, 58);
        assert_eq!(pos58.recommended_layout.printable_width_mm, 48);

        let epson = classify_driver_profile(
            "Cashier Counter",
            "EPSON TM-T20III Receipt",
            "USB003",
            "Normal",
            "",
            Some(203),
            Some(203),
            false,
        );
        assert_eq!(epson.printer_kind, "thermal_80");

        let pdf = classify_driver_profile(
            "Microsoft Print to PDF",
            "Microsoft Print To PDF",
            "PORTPROMPT:",
            "Normal",
            "A4",
            Some(600),
            Some(600),
            false,
        );
        assert_eq!(pdf.printer_kind, "pdf_virtual");
        assert_eq!(pdf.recommended_layout.paper_width_mm, 80);
        assert!(!pdf.recommended_auto_cut);

        let laser = classify_driver_profile(
            "HP Office",
            "HP LaserJet Pro M404",
            "WSD-123",
            "Normal",
            "A4",
            Some(600),
            Some(600),
            false,
        );
        assert_eq!(laser.printer_kind, "a4_office");
        assert_eq!(laser.recommended_layout.paper_width_mm, 210);

        let dpi_only = classify_driver_profile(
            "Cashier Printer 1",
            "Generic USB Printer",
            "USB004",
            "Normal",
            "Custom",
            Some(203),
            Some(203),
            false,
        );
        assert_eq!(dpi_only.printer_kind, "thermal_80");
    }
}
