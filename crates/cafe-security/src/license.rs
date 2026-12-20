use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub const LICENSE_FORMAT_VERSION: u8 = 2;
pub const PAYLOAD_LEN: usize = 18;
pub const SIGNATURE_LEN: usize = 64;
pub const TOTAL_BLOB_LEN: usize = PAYLOAD_LEN + SIGNATURE_LEN;

/// Default Ed25519 **public** key (32 bytes, verify-only) used when
/// `INJEZLY_LICENSE_PUBLIC_KEY_HEX` is not supplied at build time.
/// Replace via `INJEZLY_LICENSE_PUBLIC_KEY_HEX` build secret before Stable `v1.0.0`.
pub const DEFAULT_BETA_PUBLIC_KEY_HEX: &str =
    "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";

pub fn default_public_key_bytes() -> [u8; 32] {
    let hex_str = option_env!("INJEZLY_LICENSE_PUBLIC_KEY_HEX")
        .map(str::trim)
        .filter(|s| s.len() == 64)
        .unwrap_or(DEFAULT_BETA_PUBLIC_KEY_HEX);
    parse_key_hex(hex_str).expect("valid 32-byte Ed25519 public key hex")
}

pub fn parse_key_hex(raw: &str) -> Result<[u8; 32], LicenseError> {
    let bytes = hex::decode(raw.trim()).map_err(|_| LicenseError::InvalidKeyMaterial)?;
    if bytes.len() != 32 {
        return Err(LicenseError::InvalidKeyMaterial);
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    Ok(arr)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum LicensePlan {
    Trial14d = 0,
    Month1 = 1,
    Month3 = 2,
    Month6 = 3,
    Year1 = 4,
    Year2 = 5,
    Lifetime = 9,
    CustomDays = 10,
    ClockUnlockOnce = 99,
}

impl LicensePlan {
    pub fn from_u8(val: u8) -> Option<Self> {
        match val {
            0 => Some(Self::Trial14d),
            1 => Some(Self::Month1),
            2 => Some(Self::Month3),
            3 => Some(Self::Month6),
            4 => Some(Self::Year1),
            5 => Some(Self::Year2),
            9 => Some(Self::Lifetime),
            10 => Some(Self::CustomDays),
            99 => Some(Self::ClockUnlockOnce),
            _ => None,
        }
    }

    pub fn from_code(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "trial" | "trial_14d" => Some(Self::Trial14d),
            "1m" | "month1" | "monthly" => Some(Self::Month1),
            "3m" | "month3" | "quarterly" => Some(Self::Month3),
            "6m" | "month6" | "semiannual" => Some(Self::Month6),
            "1y" | "year1" | "yearly" | "annual" => Some(Self::Year1),
            "2y" | "year2" => Some(Self::Year2),
            "lt" | "lifetime" => Some(Self::Lifetime),
            "custom" | "custom_days" => Some(Self::CustomDays),
            "clock_unlock" | "clock_unlock_once" => Some(Self::ClockUnlockOnce),
            _ => None,
        }
    }

    pub fn plan_code(self) -> &'static str {
        match self {
            Self::Trial14d => "trial_14d",
            Self::Month1 => "1m",
            Self::Month3 => "3m",
            Self::Month6 => "6m",
            Self::Year1 => "1y",
            Self::Year2 => "2y",
            Self::Lifetime => "lifetime",
            Self::CustomDays => "custom",
            Self::ClockUnlockOnce => "clock_unlock",
        }
    }

    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Trial14d => "تجريبي (14 يوماً)",
            Self::Month1 => "اشتراك شهر واحد",
            Self::Month3 => "اشتراك 3 أشهر",
            Self::Month6 => "اشتراك 6 أشهر",
            Self::Year1 => "اشتراك سنة كاملة",
            Self::Year2 => "اشتراك سنتين",
            Self::Lifetime => "ترخيص مدى الحياة",
            Self::CustomDays => "اشتراك مخصص",
            Self::ClockUnlockOnce => "كود فك قفل الوقت لمرة واحدة",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::Trial14d => "14-Day Free Trial",
            Self::Month1 => "1 Month Plan",
            Self::Month3 => "3 Months Plan",
            Self::Month6 => "6 Months Plan",
            Self::Year1 => "1 Year Plan",
            Self::Year2 => "2 Years Plan",
            Self::Lifetime => "Lifetime License",
            Self::CustomDays => "Custom Duration",
            Self::ClockUnlockOnce => "One-Time Clock Unlock",
        }
    }

    pub fn default_days(self) -> u16 {
        match self {
            Self::Trial14d => 14,
            Self::Month1 => 30,
            Self::Month3 => 90,
            Self::Month6 => 180,
            Self::Year1 => 365,
            Self::Year2 => 730,
            Self::Lifetime => 0,
            Self::CustomDays => 30,
            Self::ClockUnlockOnce => 0,
        }
    }
}

pub fn plan_labels_from_code(code: &str) -> (&'static str, &'static str) {
    if let Some(p) = LicensePlan::from_code(code) {
        (p.label_ar(), p.label_en())
    } else if code == "legacy" {
        ("ترخيص دائم (سابق)", "Legacy Activated")
    } else {
        ("غير مفعّل", "Not Activated")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedLicense {
    pub version: u8,
    pub plan: LicensePlan,
    pub duration_days: u16,
    pub issued_day: u16,
    pub key_id: u32,
    pub machine_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseFileEnvelope {
    pub format: String,
    pub version: u8,
    pub machine_code: String,
    pub plan_code: String,
    pub duration_days: u16,
    pub key_id: u32,
    pub issued_at: String,
    #[serde(default)]
    pub customer_name: Option<String>,
    pub serial_key: String,
}

#[derive(Debug, Error)]
pub enum LicenseError {
    #[error("صيغة مفتاح التفعيل غير صالحة")]
    InvalidFormat,
    #[error("إصدار مفتاح التفعيل غير مدعوم")]
    UnsupportedVersion,
    #[error("نوع الباقة في مفتاح التفعيل غير معروف")]
    UnknownPlan,
    #[error("مفتاح التفعيل مخصص لجهاز أو بارتشن مختلف")]
    MachineMismatch,
    #[error("التوقيع الرقمي لمفتاح التفعيل غير صالح")]
    InvalidSignature,
    #[error("مادة المفتاح التشفيري غير صالحة")]
    InvalidKeyMaterial,
}

fn license_epoch() -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(2025, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
}

pub fn utc_to_day_index(dt: DateTime<Utc>) -> u16 {
    let diff = (dt - license_epoch()).num_days();
    diff.clamp(0, i64::from(u16::MAX)) as u16
}

pub fn day_index_to_utc(day: u16) -> DateTime<Utc> {
    license_epoch() + chrono::Duration::days(i64::from(day))
}

pub fn unix_to_utc(ts: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(ts, 0)
        .single()
        .unwrap_or_else(license_epoch)
}

pub fn normalize_machine_code(raw: &str) -> String {
    raw.trim()
        .to_ascii_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

fn compute_mc_tag(norm_mc: &str) -> [u8; 8] {
    let mut hasher = Sha256::new();
    hasher.update(b"INJEZLY-MC-V2|");
    hasher.update(norm_mc.as_bytes());
    let h = hasher.finalize();
    let mut tag = [0u8; 8];
    tag.copy_from_slice(&h[..8]);
    tag
}

fn encode_base32_grouped(prefix: &str, data: &[u8]) -> String {
    let mut raw = String::with_capacity((data.len() * 8).div_ceil(5));
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    for &byte in data {
        buffer = (buffer << 8) | u32::from(byte);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1F) as usize;
            raw.push(CROCKFORD_ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1F) as usize;
        raw.push(CROCKFORD_ALPHABET[idx] as char);
    }

    let mut out = String::with_capacity(prefix.len() + 1 + raw.len() + raw.len() / 4);
    out.push_str(prefix);
    out.push('-');
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        out.push(ch);
    }
    out
}

fn decode_crockford_base32(input: &str) -> Result<Vec<u8>, LicenseError> {
    let mut bytes = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;

    for ch in input.chars() {
        if ch == '-' || ch.is_whitespace() {
            continue;
        }
        let val: u32 = match ch.to_ascii_uppercase() {
            '0' | 'O' => 0,
            '1' | 'I' | 'L' => 1,
            '2' => 2,
            '3' => 3,
            '4' => 4,
            '5' => 5,
            '6' => 6,
            '7' => 7,
            '8' => 8,
            '9' => 9,
            'A' => 10,
            'B' => 11,
            'C' => 12,
            'D' => 13,
            'E' => 14,
            'F' => 15,
            'G' => 16,
            'H' => 17,
            'J' => 18,
            'K' => 19,
            'M' => 20,
            'N' => 21,
            'P' => 22,
            'Q' => 23,
            'R' => 24,
            'S' => 25,
            'T' => 26,
            'V' => 27,
            'W' => 28,
            'X' => 29,
            'Y' => 30,
            'Z' => 31,
            _ => return Err(LicenseError::InvalidFormat),
        };
        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            bytes.push(((buffer >> bits_left) & 0xFF) as u8);
        }
    }
    Ok(bytes)
}

pub fn extract_serial_from_input(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    if trimmed.starts_with('{') {
        if let Ok(env) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(serial) = env.get("serial_key").and_then(|v| v.as_str()) {
                return serial.trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

pub fn is_v2_serial_prefix(input: &str) -> bool {
    let s = extract_serial_from_input(input).to_ascii_uppercase();
    s.starts_with("INJ2-") || s.starts_with("CLK2-")
}

pub fn sign_license_payload(
    signing_key_bytes: &[u8; 32],
    machine_code: &str,
    plan: LicensePlan,
    duration_days: u16,
    issued_day: u16,
    key_id: u32,
) -> String {
    let norm_mc = normalize_machine_code(machine_code);
    let mc_tag = compute_mc_tag(&norm_mc);

    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = LICENSE_FORMAT_VERSION;
    payload[1] = plan as u8;
    payload[2..4].copy_from_slice(&duration_days.to_be_bytes());
    payload[4..6].copy_from_slice(&issued_day.to_be_bytes());
    payload[6..10].copy_from_slice(&key_id.to_be_bytes());
    payload[10..18].copy_from_slice(&mc_tag);

    let mut sign_msg = Vec::with_capacity(14 + PAYLOAD_LEN + norm_mc.len());
    sign_msg.extend_from_slice(b"INJEZLY-LIC-V2");
    sign_msg.extend_from_slice(&payload);
    sign_msg.extend_from_slice(norm_mc.as_bytes());

    let signing_key = SigningKey::from_bytes(signing_key_bytes);
    let sig = signing_key.sign(&sign_msg);

    let mut blob = [0u8; TOTAL_BLOB_LEN];
    blob[..PAYLOAD_LEN].copy_from_slice(&payload);
    blob[PAYLOAD_LEN..].copy_from_slice(&sig.to_bytes());

    let prefix = if plan == LicensePlan::ClockUnlockOnce {
        "CLK2"
    } else {
        "INJ2"
    };
    encode_base32_grouped(prefix, &blob)
}

pub fn verify_signed_license(
    input: &str,
    machine_code: &str,
    public_key_bytes: &[u8; 32],
) -> Result<VerifiedLicense, LicenseError> {
    let serial = extract_serial_from_input(input);
    let upper = serial.trim().to_ascii_uppercase();
    let (is_clock_unlock, body) = if let Some(rest) = upper.strip_prefix("INJ2-") {
        (false, rest)
    } else if let Some(rest) = upper.strip_prefix("CLK2-") {
        (true, rest)
    } else {
        return Err(LicenseError::InvalidFormat);
    };

    let decoded = decode_crockford_base32(body)?;
    if decoded.len() < TOTAL_BLOB_LEN {
        return Err(LicenseError::InvalidFormat);
    }
    let blob = &decoded[..TOTAL_BLOB_LEN];
    let payload = &blob[..PAYLOAD_LEN];
    let sig_bytes: [u8; SIGNATURE_LEN] = blob[PAYLOAD_LEN..]
        .try_into()
        .map_err(|_| LicenseError::InvalidFormat)?;

    if payload[0] != LICENSE_FORMAT_VERSION {
        return Err(LicenseError::UnsupportedVersion);
    }
    let plan = LicensePlan::from_u8(payload[1]).ok_or(LicenseError::UnknownPlan)?;
    if is_clock_unlock != (plan == LicensePlan::ClockUnlockOnce) {
        return Err(LicenseError::InvalidFormat);
    }
    let duration_days = u16::from_be_bytes([payload[2], payload[3]]);
    let issued_day = u16::from_be_bytes([payload[4], payload[5]]);
    let key_id = u32::from_be_bytes([payload[6], payload[7], payload[8], payload[9]]);
    let stored_tag: [u8; 8] = payload[10..18]
        .try_into()
        .map_err(|_| LicenseError::InvalidFormat)?;

    let norm_mc = normalize_machine_code(machine_code);
    let expected_tag = compute_mc_tag(&norm_mc);
    if stored_tag != expected_tag {
        return Err(LicenseError::MachineMismatch);
    }

    let verifying_key =
        VerifyingKey::from_bytes(public_key_bytes).map_err(|_| LicenseError::InvalidKeyMaterial)?;
    let signature = Signature::from_bytes(&sig_bytes);

    let mut sign_msg = Vec::with_capacity(14 + PAYLOAD_LEN + norm_mc.len());
    sign_msg.extend_from_slice(b"INJEZLY-LIC-V2");
    sign_msg.extend_from_slice(payload);
    sign_msg.extend_from_slice(norm_mc.as_bytes());

    verifying_key
        .verify_strict(&sign_msg, &signature)
        .map_err(|_| LicenseError::InvalidSignature)?;

    Ok(VerifiedLicense {
        version: payload[0],
        plan,
        duration_days,
        issued_day,
        key_id,
        machine_code: norm_mc,
    })
}

pub fn generate_ed25519_keypair() -> ([u8; 32], [u8; 32]) {
    let mut rng = rand_core::OsRng;
    let signing = SigningKey::generate(&mut rng);
    let verifying = signing.verifying_key();
    (signing.to_bytes(), verifying.to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ed25519_sign_verify_and_reject_tamper_or_wrong_machine() {
        let (sk, pk) = generate_ed25519_keypair();
        let mc = "MC-7K9P-4M2X-8V3Q-5N1R";
        let serial = sign_license_payload(&sk, mc, LicensePlan::Month3, 90, 700, 123456);
        assert!(serial.starts_with("INJ2-"));

        let verified = verify_signed_license(&serial, mc, &pk).expect("valid license");
        assert_eq!(verified.plan, LicensePlan::Month3);
        assert_eq!(verified.duration_days, 90);
        assert_eq!(verified.issued_day, 700);
        assert_eq!(verified.key_id, 123456);

        // JSON .injzlic envelope extraction
        let env = serde_json::json!({ "serial_key": serial }).to_string();
        assert!(verify_signed_license(&env, mc, &pk).is_ok());

        // Wrong machine rejected
        assert!(matches!(
            verify_signed_license(&serial, "MC-AAAA-BBBB-CCCC-DDDD", &pk),
            Err(LicenseError::MachineMismatch)
        ));

        // Tampered character rejected (mutate a non-padding character)
        let idx = serial
            .char_indices()
            .filter(|&(_, c)| c != '-')
            .nth_back(1)
            .unwrap()
            .0;
        let mut tampered = serial.clone();
        let orig = tampered.as_bytes()[idx] as char;
        tampered.replace_range(idx..=idx, if orig == 'A' { "B" } else { "A" });
        assert!(verify_signed_license(&tampered, mc, &pk).is_err());

        // Clock unlock key prefix check
        let clk = sign_license_payload(&sk, mc, LicensePlan::ClockUnlockOnce, 0, 700, 999);
        assert!(clk.starts_with("CLK2-"));
        let clk_v = verify_signed_license(&clk, mc, &pk).expect("valid clock unlock");
        assert_eq!(clk_v.plan, LicensePlan::ClockUnlockOnce);
    }
}
