use hmac::{Hmac, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareFingerprint {
    pub processor_id: String,
    pub hdd_id: String,
}

pub fn read_hardware_fingerprint() -> HardwareFingerprint {
    let env_cpu = std::env::var("INJEZLY_HW_CPU")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let env_hdd = std::env::var("INJEZLY_HW_HDD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "injezly-host".to_string());

    let processor_id =
        env_cpu.unwrap_or_else(|| format!("{}-{}-CPU", std::env::consts::ARCH, host));
    let hdd_id = env_hdd.unwrap_or_else(|| format!("{}-{}-DISK", std::env::consts::OS, host));

    HardwareFingerprint {
        processor_id,
        hdd_id,
    }
}

pub fn generate_serial(cpu: &str, hdd: &str, salt: &str) -> String {
    let mut mac =
        HmacSha256::new_from_slice(salt.as_bytes()).expect("HMAC accepts keys of any size");
    mac.update(format!("{}:{}", cpu.trim(), hdd.trim()).as_bytes());
    let bytes = mac.finalize().into_bytes();
    let hex_upper = hex::encode_upper(&bytes[..8]);
    format!(
        "{}-{}-{}-{}",
        &hex_upper[0..4],
        &hex_upper[4..8],
        &hex_upper[8..12],
        &hex_upper[12..16]
    )
}

pub fn verify_serial_constant_time(provided: &str, expected: &str) -> bool {
    let norm_a = provided.trim().to_ascii_uppercase();
    let norm_b = expected.trim().to_ascii_uppercase();
    if norm_a.len() != norm_b.len() {
        return false;
    }
    norm_a.as_bytes().ct_eq(norm_b.as_bytes()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_and_verifies_serial_in_constant_time() {
        let serial = generate_serial("CPU-123", "HDD-456", "INJEZLY_CAFE_2024");
        assert_eq!(serial.len(), 19);
        assert!(verify_serial_constant_time(&serial.to_lowercase(), &serial));
        assert!(!verify_serial_constant_time("0000-0000-0000-0000", &serial));
    }
}
