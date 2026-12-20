use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareFingerprint {
    pub processor_id: String,
    pub hdd_id: String,
    pub install_volume_id: String,
    pub data_volume_id: String,
    pub hw_digest: [u8; 32],
    pub machine_code: String,
}

pub fn format_machine_code(digest: &[u8; 32]) -> String {
    // Encode first 10 bytes (80 bits) into 16 Crockford Base32 chars: MC-XXXX-XXXX-XXXX-XXXX
    let encoded = crockford_encode_bits(&digest[..10]);
    let s = &encoded[..16];
    format!("MC-{}-{}-{}-{}", &s[0..4], &s[4..8], &s[8..12], &s[12..16])
}

fn crockford_encode_bits(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 8).div_ceil(5));
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    for &byte in data {
        buffer = (buffer << 8) | u32::from(byte);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1F) as usize;
            out.push(CROCKFORD_ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1F) as usize;
        out.push(CROCKFORD_ALPHABET[idx] as char);
    }
    out
}

pub fn default_install_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(pd) = std::env::var("PROGRAMDATA") {
            let trimmed = pd.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("InjezlyCafe");
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let trimmed = local.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("InjezlyCafe");
            }
        }
        default_install_dir()
    }
    #[cfg(not(windows))]
    {
        std::env::temp_dir().join("injezly_cafe_data")
    }
}

pub fn read_cpu_id() -> String {
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::__cpuid;
        let leaf1 = unsafe { __cpuid(0x0000_0001) };
        let base_id = format!("{:08X}{:08X}", leaf1.edx, leaf1.eax);

        let max_ext = unsafe { __cpuid(0x8000_0000) }.eax;
        let mut brand_bytes = Vec::with_capacity(48);
        if max_ext >= 0x8000_0004 {
            for leaf in 0x8000_0002..=0x8000_0004 {
                let r = unsafe { __cpuid(leaf) };
                brand_bytes.extend_from_slice(&r.eax.to_le_bytes());
                brand_bytes.extend_from_slice(&r.ebx.to_le_bytes());
                brand_bytes.extend_from_slice(&r.ecx.to_le_bytes());
                brand_bytes.extend_from_slice(&r.edx.to_le_bytes());
            }
        }
        let brand_trimmed = brand_bytes
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .collect::<Vec<u8>>();
        if brand_trimmed.is_empty() {
            base_id
        } else {
            let mut hasher = Sha256::new();
            hasher.update(b"INJEZLY-CPU-BRAND|");
            hasher.update(&brand_trimmed);
            let hash = hasher.finalize();
            let brand_tag = hex::encode_upper(&hash[..4]);
            format!("{base_id}-{brand_tag}")
        }
    }
    #[cfg(target_arch = "x86")]
    {
        use core::arch::x86::__cpuid;
        let leaf1 = unsafe { __cpuid(0x0000_0001) };
        format!("{:08X}{:08X}", leaf1.edx, leaf1.eax)
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "x86")))]
    {
        format!("{}-CPU", std::env::consts::ARCH)
    }
}

#[cfg(windows)]
fn resolve_windows_root(path: &Path) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let bytes = stripped.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = (bytes[0] as char).to_ascii_uppercase();
        format!(r"{drive}:\")
    } else if stripped.starts_with(r"\\") {
        let mut parts = stripped.trim_start_matches('\\').split('\\');
        match (parts.next(), parts.next()) {
            (Some(server), Some(share)) if !server.is_empty() && !share.is_empty() => {
                format!(r"\\{server}\{share}\")
            }
            _ => r"C:\".to_string(),
        }
    } else {
        r"C:\".to_string()
    }
}

#[cfg(windows)]
pub fn read_volume_identity(path: &Path) -> String {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use windows_sys::Win32::Storage::FileSystem::{
        GetVolumeInformationW, GetVolumeNameForVolumeMountPointW,
    };

    let root = resolve_windows_root(path);
    let root_wide: Vec<u16> = OsStr::new(&root)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut serial: u32 = 0;
    let info_ok = unsafe {
        GetVolumeInformationW(
            root_wide.as_ptr(),
            ptr::null_mut(),
            0,
            &mut serial,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        )
    };

    let mut guid_buf = [0u16; 128];
    let guid_ok = unsafe {
        GetVolumeNameForVolumeMountPointW(
            root_wide.as_ptr(),
            guid_buf.as_mut_ptr(),
            guid_buf.len() as u32,
        )
    };

    let guid_str = if guid_ok != 0 {
        let end = guid_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(guid_buf.len());
        String::from_utf16_lossy(&guid_buf[..end])
            .trim()
            .to_ascii_uppercase()
    } else {
        "NO-GUID".to_string()
    };

    if info_ok != 0 {
        format!("{serial:08X}:{guid_str}")
    } else {
        format!("UNKNOWN:{}:{guid_str}", root.trim_end_matches('\\'))
    }
}

#[cfg(not(windows))]
pub fn read_volume_identity(path: &Path) -> String {
    use std::os::unix::fs::MetadataExt;
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            probe = PathBuf::from("/");
            break;
        }
    }
    let dev = std::fs::metadata(&probe).map(|m| m.dev()).unwrap_or(0);
    let canon = std::fs::canonicalize(&probe).unwrap_or(probe);
    let mut hasher = Sha256::new();
    hasher.update(b"INJEZLY-UNIX-VOL|");
    hasher.update(dev.to_be_bytes());
    hasher.update(canon.to_string_lossy().as_bytes());
    let h = hasher.finalize();
    format!("{dev:016X}:UNIX-{}", hex::encode_upper(&h[..6]))
}

pub fn build_hardware_fingerprint(
    processor_id: String,
    install_volume_id: String,
    data_volume_id: String,
) -> HardwareFingerprint {
    let cpu = processor_id.trim().to_string();
    let inst = install_volume_id.trim().to_string();
    let data = data_volume_id.trim().to_string();

    let mut hasher = Sha256::new();
    hasher.update(b"INJEZLY-HW-V2|");
    hasher.update(cpu.as_bytes());
    hasher.update(b"|");
    hasher.update(inst.as_bytes());
    hasher.update(b"|");
    hasher.update(data.as_bytes());
    let digest_arr = hasher.finalize();
    let mut hw_digest = [0u8; 32];
    hw_digest.copy_from_slice(&digest_arr);

    let machine_code = format_machine_code(&hw_digest);
    let hdd_id = format!("{inst}|{data}");

    HardwareFingerprint {
        processor_id: cpu,
        hdd_id,
        install_volume_id: inst,
        data_volume_id: data,
        hw_digest,
        machine_code,
    }
}

pub fn read_hardware_fingerprint_for_paths(
    install_dir: &Path,
    data_dir: &Path,
) -> HardwareFingerprint {
    #[cfg(any(test, debug_assertions))]
    {
        let env_cpu = std::env::var("INJEZLY_HW_CPU")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let env_hdd = std::env::var("INJEZLY_HW_HDD")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if env_cpu.is_some() || env_hdd.is_some() {
            let cpu = env_cpu.unwrap_or_else(read_cpu_id);
            let hdd_raw = env_hdd.unwrap_or_else(|| {
                let i = read_volume_identity(install_dir);
                let d = read_volume_identity(data_dir);
                format!("{i}|{d}")
            });
            let (inst, data) = if let Some((a, b)) = hdd_raw.split_once('|') {
                (a.trim().to_string(), b.trim().to_string())
            } else {
                (hdd_raw.clone(), hdd_raw)
            };
            return build_hardware_fingerprint(cpu, inst, data);
        }
    }

    let cpu = read_cpu_id();
    let inst = read_volume_identity(install_dir);
    let data = read_volume_identity(data_dir);
    build_hardware_fingerprint(cpu, inst, data)
}

pub fn read_hardware_fingerprint() -> HardwareFingerprint {
    let install_dir = default_install_dir();
    let data_dir = default_data_dir();
    read_hardware_fingerprint_for_paths(&install_dir, &data_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_code_changes_when_cpu_or_either_partition_changes() {
        let base = build_hardware_fingerprint(
            "BFEBFBFF000906EA".to_string(),
            "A1B2C3D4:VOL1".to_string(),
            "E5F60718:VOL2".to_string(),
        );
        let diff_cpu = build_hardware_fingerprint(
            "BFEBFBFF000906EB".to_string(),
            "A1B2C3D4:VOL1".to_string(),
            "E5F60718:VOL2".to_string(),
        );
        let diff_install = build_hardware_fingerprint(
            "BFEBFBFF000906EA".to_string(),
            "99999999:VOLX".to_string(),
            "E5F60718:VOL2".to_string(),
        );
        let diff_data = build_hardware_fingerprint(
            "BFEBFBFF000906EA".to_string(),
            "A1B2C3D4:VOL1".to_string(),
            "88888888:VOLY".to_string(),
        );

        assert!(base.machine_code.starts_with("MC-"));
        assert_eq!(base.machine_code.len(), 22);
        assert_ne!(base.machine_code, diff_cpu.machine_code);
        assert_ne!(base.machine_code, diff_install.machine_code);
        assert_ne!(base.machine_code, diff_data.machine_code);
    }
}
