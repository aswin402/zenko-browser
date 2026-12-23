//! Zero-regex, zero-dependency Linux kernel memory-pressure (PSI + `/proc/meminfo`) and
//! power-supply (`/sys/class/power_supply`) telemetry + adaptive tab hibernation budget solver.

use crate::constants::{
    ZBROWSER_AUX_VIEW_IDLE_REAP_MAX_SAVER_SECS, ZBROWSER_BATTERY_LOW_PCT,
    ZBROWSER_BATTERY_MIN_TAB_IDLE_SECS, ZBROWSER_MEM_AVAIL_CRITICAL_PCT,
    ZBROWSER_MEM_AVAIL_ELEVATED_PCT, ZBROWSER_MEM_AVAIL_PSI_GUARD_PCT, ZBROWSER_PROC_MEMINFO_PATH,
    ZBROWSER_PROC_PSI_MEMORY_PATH, ZBROWSER_PSI_CRITICAL_FULL_AVG10,
    ZBROWSER_PSI_CRITICAL_SOME_AVG10, ZBROWSER_PSI_ELEVATED_SOME_AVG10,
    ZBROWSER_PSI_EMERGENCY_FULL_AVG10, ZBROWSER_PSI_MIN_TAB_IDLE_CRITICAL_SECS,
    ZBROWSER_PSI_MIN_TAB_IDLE_ELEVATED_SECS, ZBROWSER_SYS_POWER_SUPPLY_DIR,
};
use std::path::Path;

/// Parsed Linux kernel Pressure Stall Information (PSI) readings from `/proc/pressure/memory`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PsiMemoryReading {
    pub some_avg10: f64,
    pub some_avg60: f64,
    pub full_avg10: f64,
}

/// Parsed `/proc/meminfo` snapshot in KiB.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemInfoReading {
    pub total_kb: u64,
    pub available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

impl MemInfoReading {
    /// Percentage of total physical RAM currently available (`0.0..=100.0`).
    pub fn available_pct(&self) -> Option<f64> {
        match self.total_kb > 0 {
            true => Some((self.available_kb as f64 / self.total_kb as f64) * 100.0),
            false => None,
        }
    }

    pub fn available_mb(&self) -> u64 {
        self.available_kb / 1024
    }
}

/// Discrete OS memory pressure classification combining PSI stalls and `MemAvailable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemMemoryPressure {
    Normal,
    Elevated,
    Critical,
}

impl SystemMemoryPressure {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Elevated => "elevated",
            Self::Critical => "critical",
        }
    }
}

/// Host power state derived from Linux `/sys/class/power_supply/*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Ac,
    Battery { capacity_pct: Option<u8> },
    Unknown,
}

impl PowerState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ac => "ac",
            Self::Battery { .. } => "battery",
            Self::Unknown => "unknown",
        }
    }

    pub const fn is_battery(self) -> bool {
        matches!(self, Self::Battery { .. })
    }

    pub const fn is_low_battery(self) -> bool {
        matches!(self, Self::Battery { capacity_pct: Some(pct) } if pct <= ZBROWSER_BATTERY_LOW_PCT)
    }
}

/// Combined host telemetry snapshot sampled on the idle maintenance tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemHealthSnapshot {
    pub psi: Option<PsiMemoryReading>,
    pub mem: Option<MemInfoReading>,
    pub pressure: SystemMemoryPressure,
    pub power: PowerState,
}

/// Effective hibernation & reclamation budget computed for a single maintenance tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveMemoryBudget {
    /// Idle duration (seconds) after which a background non-audio tab becomes eligible (`0` = disabled).
    pub idle_hibernate_secs: u64,
    /// Minimum total tab count required before sleeping background tabs.
    pub idle_min_tabs: usize,
    /// Grace duration (seconds) before reaping closed auxiliary UI WebViews.
    pub aux_reap_grace_secs: u64,
    /// Cap on how many background tabs to sleep in a single maintenance tick.
    pub max_sleep_per_tick: usize,
    /// Immediately reap closed auxiliary WebViews (`devtools_view`, `palette_view`).
    pub force_reap_aux: bool,
    /// Flush WebKit memory caches + `malloc_trim(0)` even if zero tabs were newly slept.
    pub force_trim: bool,
}

fn parse_psi_metric(line: &str, key: &str) -> Option<f64> {
    for token in line.split_ascii_whitespace().skip(1) {
        if let Some(val) = token.strip_prefix(key)
            && let Ok(parsed) = val.parse::<f64>()
            && parsed.is_finite()
            && parsed >= 0.0
        {
            return Some(parsed);
        }
    }
    None
}

/// Deterministic zero-regex parser for Linux `/proc/pressure/memory`.
pub fn parse_psi_memory_text(raw: &str) -> Option<PsiMemoryReading> {
    let mut reading = PsiMemoryReading::default();
    let mut saw_any = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("some ") {
            if let Some(v) = parse_psi_metric(trimmed, "avg10=") {
                reading.some_avg10 = v;
                saw_any = true;
            }
            if let Some(v) = parse_psi_metric(trimmed, "avg60=") {
                reading.some_avg60 = v;
                saw_any = true;
            }
        } else if trimmed.starts_with("full ")
            && let Some(v) = parse_psi_metric(trimmed, "avg10=")
        {
            reading.full_avg10 = v;
            saw_any = true;
        }
    }
    saw_any.then_some(reading)
}

fn parse_meminfo_kb(line: &str, prefix: &str) -> Option<u64> {
    let rest = line.strip_prefix(prefix)?;
    rest.split_ascii_whitespace().next()?.parse::<u64>().ok()
}

/// Deterministic zero-regex parser for Linux `/proc/meminfo`.
pub fn parse_meminfo_text(raw: &str) -> Option<MemInfoReading> {
    let mut info = MemInfoReading::default();
    for line in raw.lines() {
        if let Some(v) = parse_meminfo_kb(line, "MemTotal:") {
            info.total_kb = v;
        } else if let Some(v) = parse_meminfo_kb(line, "MemAvailable:") {
            info.available_kb = v;
        } else if let Some(v) = parse_meminfo_kb(line, "SwapTotal:") {
            info.swap_total_kb = v;
        } else if let Some(v) = parse_meminfo_kb(line, "SwapFree:") {
            info.swap_free_kb = v;
        }
    }
    (info.total_kb > 0).then_some(info)
}

/// Classifies OS memory pressure from kernel PSI stalls and `MemAvailable / MemTotal`.
/// Combines PSI stalls with `MemAvailable` guard (`<= 25%`) so transient page-cache reclaim
/// on a machine with plenty of free RAM does not trigger false-positive critical hibernation.
pub fn classify_memory_pressure(
    psi: Option<PsiMemoryReading>,
    mem: Option<MemInfoReading>,
) -> SystemMemoryPressure {
    let avail_pct = mem.and_then(|m| m.available_pct());
    let ram_tight = avail_pct.is_none_or(|pct| pct <= ZBROWSER_MEM_AVAIL_PSI_GUARD_PCT);

    let psi_emergency = psi.is_some_and(|p| p.full_avg10 >= ZBROWSER_PSI_EMERGENCY_FULL_AVG10);
    let psi_critical = ram_tight
        && psi.is_some_and(|p| {
            p.full_avg10 >= ZBROWSER_PSI_CRITICAL_FULL_AVG10
                || p.some_avg10 >= ZBROWSER_PSI_CRITICAL_SOME_AVG10
        });
    let mem_critical = avail_pct.is_some_and(|pct| pct <= ZBROWSER_MEM_AVAIL_CRITICAL_PCT);
    if psi_emergency || psi_critical || mem_critical {
        return SystemMemoryPressure::Critical;
    }

    let psi_elevated =
        ram_tight && psi.is_some_and(|p| p.some_avg10 >= ZBROWSER_PSI_ELEVATED_SOME_AVG10);
    let mem_elevated = avail_pct.is_some_and(|pct| pct <= ZBROWSER_MEM_AVAIL_ELEVATED_PCT);
    match psi_elevated || mem_elevated {
        true => SystemMemoryPressure::Elevated,
        false => SystemMemoryPressure::Normal,
    }
}

/// Inspects a Linux `/sys/class/power_supply`-compatible directory without spawning subprocesses.
pub fn detect_power_source_from_dir(dir: &Path) -> PowerState {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return PowerState::Unknown;
    };
    let mut saw_ac_online = false;
    let mut saw_battery_discharging = false;
    let mut min_battery_pct: Option<u8> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        let kind = std::fs::read_to_string(path.join("type"))
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        match kind.as_str() {
            "mains" | "usb" => {
                let online = std::fs::read_to_string(path.join("online"))
                    .map(|s| s.trim() == "1")
                    .unwrap_or(false);
                if online {
                    saw_ac_online = true;
                }
            }
            "battery" => {
                let status = std::fs::read_to_string(path.join("status"))
                    .map(|s| s.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                let cap = std::fs::read_to_string(path.join("capacity"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .map(|v| v.min(100));
                if status == "discharging" {
                    saw_battery_discharging = true;
                    if let Some(c) = cap {
                        min_battery_pct = Some(min_battery_pct.map_or(c, |prev| prev.min(c)));
                    }
                }
            }
            _ => {}
        }
    }

    match (saw_ac_online, saw_battery_discharging) {
        (true, _) => PowerState::Ac,
        (false, true) => PowerState::Battery {
            capacity_pct: min_battery_pct,
        },
        (false, false) => PowerState::Unknown,
    }
}

/// Deterministic zero-regex parser for macOS `vm_stat` output combined with `hw.memsize` bytes.
pub fn parse_macos_vm_stat_text(raw: &str, total_bytes: u64) -> Option<MemInfoReading> {
    if total_bytes == 0 {
        return None;
    }
    let mut page_size: u64 = 4096;
    let mut free_pages: u64 = 0;
    let mut inactive_pages: u64 = 0;
    let mut speculative_pages: u64 = 0;
    let mut purgeable_pages: u64 = 0;

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Mach Virtual Memory Statistics:")
            && let Some(idx) = rest.find("page size of ")
        {
            let tail = &rest[idx + "page size of ".len()..];
            if let Some(ps) = tail
                .split_ascii_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                && ps >= 512
            {
                page_size = ps;
            }
            continue;
        }
        let Some((key, val_raw)) = trimmed.split_once(':') else {
            continue;
        };
        let count = val_raw
            .trim()
            .trim_end_matches('.')
            .parse::<u64>()
            .unwrap_or(0);
        match key.trim() {
            "Pages free" => free_pages = count,
            "Pages inactive" => inactive_pages = count,
            "Pages speculative" => speculative_pages = count,
            "Pages purgeable" => purgeable_pages = count,
            _ => {}
        }
    }

    let total_kb = total_bytes / 1024;
    let avail_bytes = free_pages
        .saturating_add(inactive_pages)
        .saturating_add(speculative_pages)
        .saturating_add(purgeable_pages)
        .saturating_mul(page_size)
        .min(total_bytes);
    Some(MemInfoReading {
        total_kb,
        available_kb: avail_bytes / 1024,
        swap_total_kb: 0,
        swap_free_kb: 0,
    })
}

/// Deterministic zero-regex parser for macOS `pmset -g batt` output.
pub fn parse_macos_pmset_batt_text(raw: &str) -> PowerState {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("ac power") {
        return PowerState::Ac;
    }
    if lower.contains("battery power") {
        let mut cap: Option<u8> = None;
        for token in raw.split(|c: char| c.is_ascii_whitespace() || c == ';') {
            if let Some(num) = token.strip_suffix('%')
                && let Ok(pct) = num.parse::<u8>()
            {
                cap = Some(pct.min(100));
                break;
            }
        }
        return PowerState::Battery { capacity_pct: cap };
    }
    PowerState::Unknown
}

#[cfg(target_os = "macos")]
fn sample_macos_health() -> SystemHealthSnapshot {
    let total_bytes = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let mem = std::process::Command::new("vm_stat")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|raw| parse_macos_vm_stat_text(&raw, total_bytes));
    let power = std::process::Command::new("pmset")
        .args(["-g", "batt"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|raw| parse_macos_pmset_batt_text(&raw))
        .unwrap_or(PowerState::Unknown);
    let pressure = classify_memory_pressure(None, mem);
    SystemHealthSnapshot {
        psi: None,
        mem,
        pressure,
        power,
    }
}

#[cfg(target_os = "windows")]
fn sample_windows_health() -> SystemHealthSnapshot {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
        fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
    }

    let mut ms = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    // SAFETY: `ms` is a stack-allocated repr(C) struct with `dw_length` set to its exact byte size.
    let mem = match unsafe { GlobalMemoryStatusEx(&mut ms) } != 0 && ms.ull_total_phys > 0 {
        true => Some(MemInfoReading {
            total_kb: ms.ull_total_phys / 1024,
            available_kb: ms.ull_avail_phys / 1024,
            swap_total_kb: ms.ull_total_page_file / 1024,
            swap_free_kb: ms.ull_avail_page_file / 1024,
        }),
        false => None,
    };

    let mut ps = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 0,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: u32::MAX,
        battery_full_life_time: u32::MAX,
    };
    // SAFETY: `ps` is a valid stack-allocated repr(C) Windows SYSTEM_POWER_STATUS buffer.
    let power = match unsafe { GetSystemPowerStatus(&mut ps) } != 0 {
        true => match ps.ac_line_status {
            1 => PowerState::Ac,
            0 => PowerState::Battery {
                capacity_pct: (ps.battery_life_percent <= 100).then_some(ps.battery_life_percent),
            },
            _ => PowerState::Unknown,
        },
        false => PowerState::Unknown,
    };
    let pressure = classify_memory_pressure(None, mem);
    SystemHealthSnapshot {
        psi: None,
        mem,
        pressure,
        power,
    }
}

/// Samples current host memory pressure and AC/battery status cleanly across Linux, macOS,
/// and Windows (returning graceful fallbacks on containers/VMs without telemetry).
pub fn sample_system_health() -> SystemHealthSnapshot {
    #[cfg(target_os = "macos")]
    {
        return sample_macos_health();
    }
    #[cfg(target_os = "windows")]
    {
        return sample_windows_health();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let psi = std::fs::read_to_string(ZBROWSER_PROC_PSI_MEMORY_PATH)
            .ok()
            .and_then(|s| parse_psi_memory_text(&s));
        let mem = std::fs::read_to_string(ZBROWSER_PROC_MEMINFO_PATH)
            .ok()
            .and_then(|s| parse_meminfo_text(&s));
        let pressure = classify_memory_pressure(psi, mem);
        let power = detect_power_source_from_dir(Path::new(ZBROWSER_SYS_POWER_SUPPLY_DIR));
        SystemHealthSnapshot {
            psi,
            mem,
            pressure,
            power,
        }
    }
}

/// Solves the effective idle-hibernation and auxiliary-view reclamation budget from the user's
/// `MemorySaverPreset` baseline, current OS memory pressure, and AC/battery power state.
pub fn compute_effective_memory_budget(
    base_idle_secs: u64,
    base_min_tabs: usize,
    base_aux_grace_secs: u64,
    pressure: SystemMemoryPressure,
    power: PowerState,
) -> EffectiveMemoryBudget {
    match pressure {
        SystemMemoryPressure::Critical => EffectiveMemoryBudget {
            idle_hibernate_secs: ZBROWSER_PSI_MIN_TAB_IDLE_CRITICAL_SECS,
            idle_min_tabs: 1,
            aux_reap_grace_secs: 0,
            max_sleep_per_tick: usize::MAX,
            force_reap_aux: true,
            force_trim: true,
        },
        SystemMemoryPressure::Elevated => {
            let idle_secs = match base_idle_secs {
                0 => 0,
                base => base
                    .min(ZBROWSER_PSI_MIN_TAB_IDLE_ELEVATED_SECS * 2)
                    .max(ZBROWSER_PSI_MIN_TAB_IDLE_ELEVATED_SECS),
            };
            EffectiveMemoryBudget {
                idle_hibernate_secs: idle_secs,
                idle_min_tabs: base_min_tabs.min(1),
                aux_reap_grace_secs: 0,
                max_sleep_per_tick: 2,
                force_reap_aux: true,
                force_trim: true,
            }
        }
        SystemMemoryPressure::Normal => match power {
            PowerState::Battery { .. } => {
                let scaled_idle = match base_idle_secs {
                    0 => 0,
                    base if power.is_low_battery() => {
                        (base / 3).max(ZBROWSER_BATTERY_MIN_TAB_IDLE_SECS)
                    }
                    base => (base / 2).max(ZBROWSER_BATTERY_MIN_TAB_IDLE_SECS),
                };
                let scaled_aux = (base_aux_grace_secs / 2)
                    .max(ZBROWSER_AUX_VIEW_IDLE_REAP_MAX_SAVER_SECS);
                EffectiveMemoryBudget {
                    idle_hibernate_secs: scaled_idle,
                    idle_min_tabs: base_min_tabs,
                    aux_reap_grace_secs: scaled_aux,
                    max_sleep_per_tick: 4,
                    force_reap_aux: false,
                    force_trim: false,
                }
            }
            PowerState::Ac | PowerState::Unknown => EffectiveMemoryBudget {
                idle_hibernate_secs: base_idle_secs,
                idle_min_tabs: base_min_tabs,
                aux_reap_grace_secs: base_aux_grace_secs,
                max_sleep_per_tick: 4,
                force_reap_aux: false,
                force_trim: false,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psi_and_meminfo_parsers_handle_real_linux_proc_formats() {
        let psi_raw = "some avg10=7.42 avg60=3.10 avg300=1.05 total=14273297\nfull avg10=0.50 avg60=0.10 avg300=0.00 total=13717480\n";
        let psi = parse_psi_memory_text(psi_raw).expect("valid psi");
        assert!((psi.some_avg10 - 7.42).abs() < 1e-6);
        assert!((psi.some_avg60 - 3.10).abs() < 1e-6);
        assert!((psi.full_avg10 - 0.50).abs() < 1e-6);

        let mem_raw = "MemTotal:       16000000 kB\nMemFree:         1000000 kB\nMemAvailable:    2000000 kB\nSwapTotal:       4194300 kB\nSwapFree:         122956 kB\n";
        let mem = parse_meminfo_text(mem_raw).expect("valid meminfo");
        assert_eq!(mem.total_kb, 16_000_000);
        assert_eq!(mem.available_kb, 2_000_000);
        assert!((mem.available_pct().expect("pct") - 12.5).abs() < 1e-6);
        assert_eq!(
            classify_memory_pressure(Some(psi), Some(mem)),
            SystemMemoryPressure::Elevated
        );

        let critical_psi = PsiMemoryReading {
            some_avg10: 35.0,
            some_avg60: 18.0,
            full_avg10: 16.5,
        };
        assert_eq!(
            classify_memory_pressure(Some(critical_psi), Some(mem)),
            SystemMemoryPressure::Critical
        );

        // Transient 3.7% full_avg10 reclaim with 24% RAM available stays Normal (no false panic).
        let transient_psi = PsiMemoryReading {
            some_avg10: 3.9,
            some_avg60: 3.6,
            full_avg10: 3.7,
        };
        let plenty_mem = MemInfoReading {
            total_kb: 16_000_000,
            available_kb: 4_800_000,
            swap_total_kb: 0,
            swap_free_kb: 0,
        };
        assert_eq!(
            classify_memory_pressure(Some(transient_psi), Some(plenty_mem)),
            SystemMemoryPressure::Normal
        );

        let calm_mem = MemInfoReading {
            total_kb: 16_000_000,
            available_kb: 8_000_000,
            swap_total_kb: 0,
            swap_free_kb: 0,
        };
        let calm_psi = PsiMemoryReading {
            some_avg10: 0.2,
            some_avg60: 0.1,
            full_avg10: 0.0,
        };
        assert_eq!(
            classify_memory_pressure(Some(calm_psi), Some(calm_mem)),
            SystemMemoryPressure::Normal
        );
    }

    #[test]
    fn power_supply_detector_distinguishes_ac_and_discharging_battery() {
        let dir = std::env::temp_dir().join(format!("zenko_power_{}", crate::new_id()));
        let ac = dir.join("ACAD");
        let bat = dir.join("BAT0");
        std::fs::create_dir_all(&ac).expect("create ac");
        std::fs::create_dir_all(&bat).expect("create bat");

        std::fs::write(ac.join("type"), "Mains\n").expect("write type");
        std::fs::write(ac.join("online"), "0\n").expect("write online");
        std::fs::write(bat.join("type"), "Battery\n").expect("write bat type");
        std::fs::write(bat.join("status"), "Discharging\n").expect("write status");
        std::fs::write(bat.join("capacity"), "22\n").expect("write cap");

        let p = detect_power_source_from_dir(&dir);
        assert_eq!(p, PowerState::Battery { capacity_pct: Some(22) });
        assert!(p.is_battery());
        assert!(p.is_low_battery());

        std::fs::write(ac.join("online"), "1\n").expect("write online 1");
        assert_eq!(detect_power_source_from_dir(&dir), PowerState::Ac);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn effective_memory_budget_scales_for_battery_and_escalates_on_psi_pressure() {
        let normal_ac =
            compute_effective_memory_budget(600, 2, 150, SystemMemoryPressure::Normal, PowerState::Ac);
        assert_eq!(normal_ac.idle_hibernate_secs, 600);
        assert_eq!(normal_ac.aux_reap_grace_secs, 150);
        assert!(!normal_ac.force_reap_aux);

        let normal_bat = compute_effective_memory_budget(
            600,
            2,
            150,
            SystemMemoryPressure::Normal,
            PowerState::Battery { capacity_pct: Some(60) },
        );
        assert_eq!(normal_bat.idle_hibernate_secs, 300);
        assert_eq!(normal_bat.aux_reap_grace_secs, 75);

        let low_bat = compute_effective_memory_budget(
            600,
            2,
            150,
            SystemMemoryPressure::Normal,
            PowerState::Battery { capacity_pct: Some(18) },
        );
        assert_eq!(low_bat.idle_hibernate_secs, 200);

        let elevated = compute_effective_memory_budget(
            600,
            2,
            150,
            SystemMemoryPressure::Elevated,
            PowerState::Ac,
        );
        assert!(elevated.force_reap_aux);
        assert!(elevated.force_trim);
        assert_eq!(elevated.max_sleep_per_tick, 2);
        assert!(elevated.idle_hibernate_secs <= 120);

        // Even when Memory Saver is Off (`base_idle_secs == 0`), Critical OS pressure protects against OOM.
        let critical_off = compute_effective_memory_budget(
            0,
            0,
            150,
            SystemMemoryPressure::Critical,
            PowerState::Ac,
        );
        assert_eq!(
            critical_off.idle_hibernate_secs,
            ZBROWSER_PSI_MIN_TAB_IDLE_CRITICAL_SECS
        );
        assert!(critical_off.force_reap_aux);
        assert!(critical_off.force_trim);
    }

    #[test]
    fn macos_vm_stat_and_pmset_parsers_handle_apple_silicon_16k_pages() {
        let vm = "\
Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                               16384.
Pages active:                            300000.
Pages inactive:                           32768.
Pages speculative:                         4096.
Pages purgeable:                           8192.
";
        let total_bytes: u64 = 16 * 1024 * 1024 * 1024;
        let mem = parse_macos_vm_stat_text(vm, total_bytes).expect("parsed macOS vm_stat");
        assert_eq!(mem.total_kb, 16 * 1024 * 1024);
        assert_eq!(mem.available_kb, (16384 + 32768 + 4096 + 8192) * 16);
        assert_eq!(
            classify_memory_pressure(None, Some(mem)),
            SystemMemoryPressure::Critical
        );

        let batt = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=12345)\t24%; discharging; 1:42 remaining present: true\n";
        assert_eq!(
            parse_macos_pmset_batt_text(batt),
            PowerState::Battery {
                capacity_pct: Some(24)
            }
        );
        let ac = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=12345)\t100%; charged; 0:00 remaining\n";
        assert_eq!(parse_macos_pmset_batt_text(ac), PowerState::Ac);
    }
}
