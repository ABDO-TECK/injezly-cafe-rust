use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Serialize, Serializer};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct UnitDefinition {
    pub code: &'static str,
    pub label_ar: &'static str,
    pub label_en: &'static str,
    pub symbol_ar: &'static str,
    pub symbol_en: &'static str,
    pub family: &'static str,
    pub base_factor: &'static str,
}

pub const MEASUREMENT_UNITS: [UnitDefinition; 17] = [
    UnitDefinition {
        code: "piece",
        label_ar: "قطعة / وحدة",
        label_en: "Piece / Unit",
        symbol_ar: "قطعة",
        symbol_en: "pc",
        family: "count",
        base_factor: "1",
    },
    UnitDefinition {
        code: "cup",
        label_ar: "كوب",
        label_en: "Cup",
        symbol_ar: "كوب",
        symbol_en: "cup",
        family: "cup",
        base_factor: "1",
    },
    UnitDefinition {
        code: "pack",
        label_ar: "باكو / عبوة",
        label_en: "Pack",
        symbol_ar: "باكو",
        symbol_en: "pack",
        family: "pack",
        base_factor: "1",
    },
    UnitDefinition {
        code: "box",
        label_ar: "علبة / كرتونة",
        label_en: "Box / Carton",
        symbol_ar: "علبة",
        symbol_en: "box",
        family: "box",
        base_factor: "1",
    },
    UnitDefinition {
        code: "bottle",
        label_ar: "زجاجة",
        label_en: "Bottle",
        symbol_ar: "زجاجة",
        symbol_en: "btl",
        family: "bottle",
        base_factor: "1",
    },
    UnitDefinition {
        code: "can",
        label_ar: "كانز / علبة مشروب",
        label_en: "Can",
        symbol_ar: "كانز",
        symbol_en: "can",
        family: "can",
        base_factor: "1",
    },
    UnitDefinition {
        code: "bag",
        label_ar: "كيس",
        label_en: "Bag",
        symbol_ar: "كيس",
        symbol_en: "bag",
        family: "bag",
        base_factor: "1",
    },
    UnitDefinition {
        code: "scoop",
        label_ar: "سكوب / ملعقة",
        label_en: "Scoop / Spoon",
        symbol_ar: "سكوب",
        symbol_en: "scoop",
        family: "scoop",
        base_factor: "1",
    },
    UnitDefinition {
        code: "portion",
        label_ar: "حصة / وجبة",
        label_en: "Portion / Serving",
        symbol_ar: "حصة",
        symbol_en: "srv",
        family: "portion",
        base_factor: "1",
    },
    UnitDefinition {
        code: "dozen",
        label_ar: "دستة (12 قطعة)",
        label_en: "Dozen (12 pcs)",
        symbol_ar: "دستة",
        symbol_en: "dz",
        family: "count",
        base_factor: "12",
    },
    UnitDefinition {
        code: "mg",
        label_ar: "ملليجرام",
        label_en: "Milligram",
        symbol_ar: "مجم",
        symbol_en: "mg",
        family: "weight",
        base_factor: "0.001",
    },
    UnitDefinition {
        code: "g",
        label_ar: "جرام",
        label_en: "Gram",
        symbol_ar: "جم",
        symbol_en: "g",
        family: "weight",
        base_factor: "1",
    },
    UnitDefinition {
        code: "kg",
        label_ar: "كيلوجرام",
        label_en: "Kilogram",
        symbol_ar: "كجم",
        symbol_en: "kg",
        family: "weight",
        base_factor: "1000",
    },
    UnitDefinition {
        code: "ml",
        label_ar: "ملليلتر",
        label_en: "Milliliter",
        symbol_ar: "مل",
        symbol_en: "ml",
        family: "volume",
        base_factor: "1",
    },
    UnitDefinition {
        code: "l",
        label_ar: "لتر",
        label_en: "Liter",
        symbol_ar: "لتر",
        symbol_en: "L",
        family: "volume",
        base_factor: "1000",
    },
    UnitDefinition {
        code: "cm",
        label_ar: "سنتيمتر",
        label_en: "Centimeter",
        symbol_ar: "سم",
        symbol_en: "cm",
        family: "length",
        base_factor: "1",
    },
    UnitDefinition {
        code: "m",
        label_ar: "متر",
        label_en: "Meter",
        symbol_ar: "م",
        symbol_en: "m",
        family: "length",
        base_factor: "100",
    },
];

pub fn find_unit(code: &str) -> Option<&'static UnitDefinition> {
    let lower = code.trim().to_ascii_lowercase();
    let canonical = match lower.as_str() {
        "liter" | "litre" | "ltr" => "l",
        "gram" | "gm" | "gr" => "g",
        "kilogram" | "kilo" => "kg",
        "pcs" | "pc" | "unit" => "piece",
        other => other,
    };
    MEASUREMENT_UNITS.iter().find(|u| u.code == canonical)
}

pub fn is_valid_unit(code: &str) -> bool {
    find_unit(code).is_some()
}

pub fn normalize_unit(code: &str) -> &'static str {
    find_unit(code).map(|u| u.code).unwrap_or("piece")
}

pub fn unit_label_ar(code: &str) -> &'static str {
    find_unit(code).map(|u| u.symbol_ar).unwrap_or("قطعة")
}

pub fn units_compatible(from: &str, to: &str) -> bool {
    let Some(a) = find_unit(from) else {
        return false;
    };
    let Some(b) = find_unit(to) else {
        return false;
    };
    a.code == b.code || a.family == b.family
}

pub fn convert_unit_quantity(qty: Decimal, from: &str, to: &str) -> Result<Decimal, String> {
    let a = find_unit(from).ok_or_else(|| format!("وحدة القياس '{from}' غير معروفة"))?;
    let b = find_unit(to).ok_or_else(|| format!("وحدة القياس '{to}' غير معروفة"))?;

    if a.code == b.code {
        return Ok(qty.round_dp(3));
    }
    if a.family != b.family {
        return Err(format!(
            "لا يمكن التحويل تلقائياً بين الوحدة '{}' والوحدة '{}'",
            a.code, b.code
        ));
    }

    let from_factor = Decimal::from_str(a.base_factor)
        .map_err(|_| "عامل تحويل وحدة المصدر غير صالح".to_string())?;
    let to_factor = Decimal::from_str(b.base_factor)
        .map_err(|_| "عامل تحويل وحدة الهدف غير صالح".to_string())?;
    if to_factor.is_zero() {
        return Err("عامل تحويل وحدة الهدف يساوي صفراً".to_string());
    }

    Ok(((qty * from_factor) / to_factor).round_dp(3))
}

pub fn format_qty_clean(val: Decimal) -> String {
    let norm = val.round_dp(3).normalize();
    norm.to_string()
}

pub fn serialize_qty_number<S>(val: &Decimal, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let norm = val.round_dp(3).normalize();
    if norm.fract().is_zero() {
        if let Some(i) = norm.to_i64() {
            return serializer.serialize_i64(i);
        }
    }
    serializer.serialize_f64(norm.to_f64().unwrap_or(0.0))
}

pub fn serialize_opt_qty_number<S>(val: &Option<Decimal>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match val {
        Some(v) => serialize_qty_number(v, serializer),
        None => serializer.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn converts_compatible_weight_volume_length_and_dozen() {
        assert_eq!(
            convert_unit_quantity(dec!(500), "g", "kg").unwrap(),
            dec!(0.5)
        );
        assert_eq!(
            convert_unit_quantity(dec!(1.25), "kg", "g").unwrap(),
            dec!(1250)
        );
        assert_eq!(
            convert_unit_quantity(dec!(250), "ml", "l").unwrap(),
            dec!(0.25)
        );
        assert_eq!(
            convert_unit_quantity(dec!(2), "l", "ml").unwrap(),
            dec!(2000)
        );
        assert_eq!(
            convert_unit_quantity(dec!(2), "dozen", "piece").unwrap(),
            dec!(24)
        );
        assert_eq!(
            convert_unit_quantity(dec!(150), "cm", "m").unwrap(),
            dec!(1.5)
        );
    }

    #[test]
    fn rejects_incompatible_unit_conversions() {
        assert!(!units_compatible("g", "piece"));
        assert!(!units_compatible("ml", "g"));
        assert!(convert_unit_quantity(dec!(10), "g", "piece").is_err());
        assert!(convert_unit_quantity(dec!(10), "ml", "kg").is_err());
    }

    #[test]
    fn formats_clean_quantities() {
        assert_eq!(format_qty_clean(dec!(2.000)), "2");
        assert_eq!(format_qty_clean(dec!(0.250)), "0.25");
        assert_eq!(format_qty_clean(dec!(15.500)), "15.5");
    }
}
