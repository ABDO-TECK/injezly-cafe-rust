use serde::Serialize;

/// Allowed backwards drift (seconds) before treating the clock as rolled back.
pub const CLOCK_ROLLBACK_TOLERANCE_SECS: i64 = 300;
/// Allowed drift (seconds) between OS wall clock and monotonic `Instant` while running.
pub const LIVE_MONOTONIC_DRIFT_TOLERANCE_SECS: i64 = 300;
/// Allowed drift (seconds) between OS wall clock and trusted network UTC (NTP/HTTPS).
pub const NTP_DRIFT_TOLERANCE_SECS: i64 = 900;
/// Maximum allowed offline forward jump (14 days) between restarts without network verification.
pub const OFFLINE_FORWARD_JUMP_MAX_SECS: i64 = 14 * 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ClockVerdict {
    Valid,
    RolledBack {
        last_valid_unix: i64,
        current_unix: i64,
        diff_secs: i64,
    },
    ForwardJumped {
        last_valid_unix: i64,
        current_unix: i64,
        diff_secs: i64,
    },
    LiveDrift {
        drift_secs: i64,
        forward: bool,
    },
    NtpMismatch {
        network_utc: i64,
        local_utc: i64,
        diff_secs: i64,
        forward: bool,
    },
}

fn human_diff_ar(secs: i64) -> String {
    let abs = secs.unsigned_abs();
    if abs >= 86_400 {
        format!("{} يوم", abs / 86_400)
    } else if abs >= 3_600 {
        format!("{} ساعة", abs / 3_600)
    } else {
        format!("{} دقيقة", (abs / 60).max(1))
    }
}

impl ClockVerdict {
    pub fn is_valid(&self) -> bool {
        matches!(self, Self::Valid)
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::RolledBack { .. } => "rolled_back",
            Self::ForwardJumped { .. } => "forward_jumped",
            Self::LiveDrift { .. } => "live_drift",
            Self::NtpMismatch { .. } => "ntp_mismatch",
        }
    }

    pub fn diff_secs(&self) -> i64 {
        match self {
            Self::Valid => 0,
            Self::RolledBack { diff_secs, .. }
            | Self::ForwardJumped { diff_secs, .. }
            | Self::NtpMismatch { diff_secs, .. } => *diff_secs,
            Self::LiveDrift { drift_secs, .. } => *drift_secs,
        }
    }

    pub fn message_ar(&self) -> String {
        match self {
            Self::Valid => "وقت النظام سليم".to_string(),
            Self::RolledBack { diff_secs, .. } => format!(
                "تم رصد تأخير ساعة النظام للخلف بمقدار {}. يرجى ضبط التاريخ والوقت الصحيحين ثم إعادة الفحص.",
                human_diff_ar(*diff_secs)
            ),
            Self::ForwardJumped { diff_secs, .. } => format!(
                "تم رصد تقديم ساعة النظام للأمام بشكل غير طبيعي بمقدار {}. يرجى ضبط التاريخ والوقت الصحيحين أو الاتصال بالإنترنت للتحقق.",
                human_diff_ar(*diff_secs)
            ),
            Self::LiveDrift {
                drift_secs,
                forward,
            } => format!(
                "تم تغيير ساعة الجهاز أثناء تشغيل النظام ({} بمقدار {}). يرجى إعادة ضبط الوقت الصحيح.",
                if *forward { "تقديم للأمام" } else { "تأخير للخلف" },
                human_diff_ar(*drift_secs)
            ),
            Self::NtpMismatch {
                diff_secs, forward, ..
            } => format!(
                "ساعة الجهاز لا تطابق التوقيت العالمي ({} بمقدار {}). يرجى تفعيل ضبط الوقت التلقائي ثم إعادة الفحص.",
                if *forward { "متقدمة" } else { "متأخرة" },
                human_diff_ar(*diff_secs)
            ),
        }
    }
}

pub fn evaluate_clock(
    now_unix: i64,
    last_valid_unix: i64,
    max_invoice_unix: i64,
    live_drift_secs: i64,
    ntp_utc_opt: Option<i64>,
    forward_limit_secs: i64,
) -> ClockVerdict {
    if live_drift_secs.abs() > LIVE_MONOTONIC_DRIFT_TOLERANCE_SECS {
        return ClockVerdict::LiveDrift {
            drift_secs: live_drift_secs,
            forward: live_drift_secs > 0,
        };
    }

    if let Some(network_utc) = ntp_utc_opt {
        let diff = now_unix.saturating_sub(network_utc);
        if diff.abs() > NTP_DRIFT_TOLERANCE_SECS {
            return ClockVerdict::NtpMismatch {
                network_utc,
                local_utc: now_unix,
                diff_secs: diff,
                forward: diff > 0,
            };
        }
    }

    let floor_unix = last_valid_unix.max(max_invoice_unix);
    if floor_unix > 0 && now_unix.saturating_add(CLOCK_ROLLBACK_TOLERANCE_SECS) < floor_unix {
        return ClockVerdict::RolledBack {
            last_valid_unix: floor_unix,
            current_unix: now_unix,
            diff_secs: now_unix.saturating_sub(floor_unix),
        };
    }

    if ntp_utc_opt.is_none() && last_valid_unix > 0 && forward_limit_secs > 0 {
        let forward_diff = now_unix.saturating_sub(last_valid_unix);
        if forward_diff > forward_limit_secs {
            return ClockVerdict::ForwardJumped {
                last_valid_unix,
                current_unix: now_unix,
                diff_secs: forward_diff,
            };
        }
    }

    ClockVerdict::Valid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_all_five_clock_verdicts() {
        let base = 1_750_000_000i64;
        assert_eq!(
            evaluate_clock(base + 100, base, 0, 0, None, OFFLINE_FORWARD_JUMP_MAX_SECS),
            ClockVerdict::Valid
        );
        assert!(matches!(
            evaluate_clock(base - 600, base, 0, 0, None, OFFLINE_FORWARD_JUMP_MAX_SECS),
            ClockVerdict::RolledBack { .. }
        ));
        assert!(matches!(
            evaluate_clock(
                base + 20 * 86_400,
                base,
                0,
                0,
                None,
                OFFLINE_FORWARD_JUMP_MAX_SECS
            ),
            ClockVerdict::ForwardJumped { .. }
        ));
        assert!(matches!(
            evaluate_clock(
                base + 600,
                base,
                0,
                600,
                None,
                OFFLINE_FORWARD_JUMP_MAX_SECS
            ),
            ClockVerdict::LiveDrift { forward: true, .. }
        ));
        assert!(matches!(
            evaluate_clock(
                base + 3600,
                base,
                0,
                0,
                Some(base),
                OFFLINE_FORWARD_JUMP_MAX_SECS
            ),
            ClockVerdict::NtpMismatch { forward: true, .. }
        ));
        // Offline shutdown for 10 days (< 14 days) stays Valid
        assert_eq!(
            evaluate_clock(
                base + 10 * 86_400,
                base,
                0,
                0,
                None,
                OFFLINE_FORWARD_JUMP_MAX_SECS
            ),
            ClockVerdict::Valid
        );
    }
}
