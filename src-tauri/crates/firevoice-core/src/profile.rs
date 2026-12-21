//! How hard FireVoice should work this computer: a tier (low, mid, high) worked out from the hardware report, the
//! limits that follow from it, and the reasons in words a person can check against their own machine.
//!
//! The tier is not a label for the hardware: it is what the engines can actually use of it. A fast AMD card that no
//! engine can run on yet does not make a computer "high"; it is listed under `unused` with the reason, and the
//! profile is built from what does the work (the processor). [`EngineSupport`] records which devices the engines can
//! use, and is the one place to change when an engine gains a new one.
//!
//! The person can override the automatic choice: `LowResource` keeps FireVoice out of the way, `Balanced` never goes
//! above mid, `Performance` uses everything the hardware has, `Custom` sets the limits by hand (clamped to what the
//! hardware has, with a note when a value was clamped).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::hardware::{Gpu, GpuKind, GpuVendor, HardwareReport, OsFamily};

const GB: u64 = 1 << 30;

/// Which compute devices FireVoice's engines can run on. A device is turned on here only once an engine has been run
/// on it and measured.
#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct EngineSupport {
    /// NVIDIA cards through CUDA.
    pub cuda: bool,
    /// Apple Silicon graphics through PyTorch's "mps" device.
    pub mps: bool,
}

impl EngineSupport {
    /// What ships today: every adapter picks `cuda` when it is there and the processor otherwise.
    pub const CURRENT: EngineSupport = EngineSupport { cuda: true, mps: false };
}

#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[ts(export, rename = "ProfileMode")]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Auto,
    LowResource,
    Balanced,
    Performance,
    Custom,
}

#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Low,
    Mid,
    High,
}

#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    Cuda,
    Mps,
    Cpu,
}

/// Which build of PyTorch the runtime installs.
#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum TorchBuild {
    /// The CUDA build (several GB).
    Cuda,
    /// The small processor-only build.
    Cpu,
    /// The platform's standard build (macOS: it includes Metal support).
    Standard,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Limits {
    /// Threads an engine may use on the processor.
    pub cpu_threads: u32,
    /// Graphics memory engines may fill, after headroom for the system. None on the processor.
    pub vram_budget_bytes: Option<u64>,
    /// System memory FireVoice plans within.
    pub ram_budget_bytes: u64,
    /// Copies of an engine that may run side by side (the engine pool still fits them to the memory that is free).
    pub parallel_workers: u32,
    /// Prefer smaller, quantized models where an engine offers them.
    pub prefer_quantized: bool,
    pub torch_build: TorchBuild,
}

/// The limits a person set by hand (`Mode::Custom`). Anything left out keeps its automatic value.
#[derive(Serialize, TS, Deserialize, Clone, Debug, Default, PartialEq)]
#[ts(export)]
pub struct CustomLimits {
    pub device: Option<Device>,
    pub cpu_threads: Option<u32>,
    pub vram_budget_bytes: Option<u64>,
    pub parallel_workers: Option<u32>,
    pub prefer_quantized: Option<bool>,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Profile {
    pub mode: Mode,
    /// The tier FireVoice works at (after the mode).
    pub tier: Tier,
    /// The tier this hardware supports, whatever the mode.
    pub hardware_tier: Tier,
    pub device: Device,
    /// The adapter the engines run on, when they run on one.
    pub gpu: Option<String>,
    pub limits: Limits,
    /// Why this tier and these limits.
    pub reasons: Vec<String>,
    /// Hardware that was found and is not used, with why.
    pub unused: Vec<String>,
    /// Things that will hold this computer back.
    pub warnings: Vec<String>,
}

pub fn gb(bytes: u64) -> String {
    let g = bytes as f64 / GB as f64;
    // cards and memory are sold in whole numbers a little under which they report ("16 GB" reads 15.9)
    if (g - g.round()).abs() < 0.15 { format!("{:.0} GB", g.round()) } else { format!("{g:.1} GB") }
}

fn physical_cores(hw: &HardwareReport) -> u32 {
    hw.cpu.physical_cores.unwrap_or((hw.cpu.logical_cores / 2).max(1)).max(1)
}

/// The share of unified memory planned for models on Apple Silicon: the rest stays for macOS and other programs.
/// This is FireVoice's own budget, not a limit macOS sets.
fn unified_budget(total_ram: u64) -> u64 {
    total_ram / 3 * 2
}

struct Compute<'a> {
    device: Device,
    gpu: Option<&'a Gpu>,
    /// Memory models can use on that device (the card's own, or the unified share).
    memory: Option<u64>,
}

fn compute<'a>(hw: &'a HardwareReport, support: &EngineSupport, want: Option<Device>) -> Compute<'a> {
    let cuda = if support.cuda { hw.cuda_gpu() } else { None };
    let mps = if support.mps && hw.is_apple_silicon() && hw.acceleration.metal.is_available() { hw.gpus.iter().find(|g| g.vendor == GpuVendor::Apple) } else { None };
    let on_cuda = |g: &'a Gpu| Compute { device: Device::Cuda, gpu: Some(g), memory: g.vram_total_bytes };
    let on_mps = |g: &'a Gpu| Compute { device: Device::Mps, gpu: Some(g), memory: Some(unified_budget(hw.memory.total_bytes)) };
    let cpu = Compute { device: Device::Cpu, gpu: None, memory: None };
    match want {
        Some(Device::Cpu) => cpu,
        Some(Device::Cuda) => cuda.map(on_cuda).unwrap_or(cpu),
        Some(Device::Mps) => mps.map(on_mps).unwrap_or(cpu),
        None => cuda.map(on_cuda).or(mps.map(on_mps)).unwrap_or(cpu),
    }
}

fn hardware_tier(hw: &HardwareReport, c: &Compute, reasons: &mut Vec<String>) -> Tier {
    let ram = hw.memory.total_bytes;
    let (Some(gpu), Some(mem)) = (c.gpu, c.memory) else {
        reasons.push(format!(
            "Engines run on the processor ({}, {} cores, {} of memory), where only the small engines keep up with real time.",
            hw.cpu.brand,
            physical_cores(hw),
            gb(ram)
        ));
        return Tier::Low;
    };
    let what = if c.device == Device::Mps {
        format!("{} with {} of memory shared with its graphics ({} planned for models)", gpu.name, gb(ram), gb(mem))
    } else {
        format!("{} with {} of graphics memory and {} of system memory", gpu.name, gb(mem), gb(ram))
    };
    // a little under the round numbers: a "12 GB" card reports about 11.9, "16 GB" of memory about 15.7
    let tier = if mem >= 11 * GB && ram >= 15 * GB {
        Tier::High
    } else if mem >= 11 * GB / 2 && ram >= 15 * GB / 2 {
        Tier::Mid
    } else {
        Tier::Low
    };
    reasons.push(match tier {
        Tier::High => format!("{what}: room for the largest engines."),
        Tier::Mid if mem >= 11 * GB => format!("{what}: the graphics memory would fit the largest engines, but they also need about 16 GB of system memory."),
        Tier::Mid => format!("{what}: room for the mid-sized engines."),
        Tier::Low if mem >= 11 * GB / 2 => format!("{what}: the engines that would fit its graphics memory need about 8 GB of system memory."),
        Tier::Low => format!("{what}: room for the small engines."),
    });
    tier
}

fn unused(hw: &HardwareReport, c: &Compute, support: &EngineSupport) -> Vec<String> {
    let mut out = vec![];
    for g in hw.gpus.iter().filter(|g| matches!(g.kind, GpuKind::Discrete | GpuKind::Unified | GpuKind::Unknown)) {
        if c.gpu.is_some_and(|used| std::ptr::eq(used, g)) {
            continue;
        }
        out.push(match g.vendor {
            GpuVendor::Nvidia if !hw.acceleration.cuda.is_available() => format!("{} is not used: {}", g.name, hw.acceleration.cuda.detail),
            GpuVendor::Nvidia if c.device == Device::Cuda => format!("{} is not used: engines run on one graphics card, {}.", g.name, c.gpu.map(|u| u.name.as_str()).unwrap_or("the first")),
            GpuVendor::Nvidia => format!("{} is not used in this mode.", g.name),
            GpuVendor::Apple if !support.mps => format!("The graphics of the {} are not used yet: engines run on its processor.", g.name),
            GpuVendor::Apple => format!("{} is not used in this mode.", g.name),
            GpuVendor::Amd => format!("{} is not used: FireVoice's engines run on NVIDIA cards or the processor for now.", g.name),
            GpuVendor::Intel => format!("{} is not used: FireVoice's engines run on NVIDIA cards or the processor for now.", g.name),
            _ => format!("{} is not used: FireVoice's engines cannot run on it.", g.name),
        });
    }
    out
}

fn warnings(hw: &HardwareReport, c: &Compute) -> Vec<String> {
    let mut out = vec![];
    if hw.memory.total_bytes > 0 && hw.memory.total_bytes < 15 * GB / 2 {
        out.push(format!("This computer has {} of memory. Most engines need 8 GB or more, so only the smallest will run.", gb(hw.memory.total_bytes)));
    }
    if let (Device::Cuda, Some(g)) = (c.device, c.gpu) {
        if let (Some(total), Some(free)) = (g.vram_total_bytes, g.vram_free_bytes) {
            if total > 0 && free < total / 2 {
                out.push(format!("Only {} of the {}'s {} is free right now. Engines that are already loaded and other programs hold the rest; a new engine can only use what is free.", gb(free), g.name, gb(total)));
            }
        }
    }
    if c.device == Device::Cpu && hw.cpu.arch == "x86_64" && !hw.cpu.features.is_empty() && !hw.cpu.features.iter().any(|f| f == "avx2") {
        out.push("This processor has no AVX2, which the speech libraries rely on for speed: expect slow speech.".into());
    }
    out
}

/// The profile for this hardware in this mode. `custom` is read only in `Mode::Custom`.
pub fn build(hw: &HardwareReport, support: &EngineSupport, mode: Mode, custom: Option<&CustomLimits>) -> Profile {
    let custom = if mode == Mode::Custom { custom } else { None };
    let mut reasons = vec![];
    let c = compute(hw, support, custom.and_then(|k| k.device));
    if let Some(Device::Cuda | Device::Mps) = custom.and_then(|k| k.device) {
        if c.device == Device::Cpu {
            reasons.push("The device you chose is not available on this computer, so the processor is used.".into());
        }
    }
    let hardware = hardware_tier(hw, &c, &mut reasons);
    let tier = match mode {
        Mode::Auto | Mode::Performance | Mode::Custom => hardware,
        Mode::Balanced => hardware.min(Tier::Mid),
        Mode::LowResource => Tier::Low,
    };
    match mode {
        Mode::LowResource if hardware > Tier::Low => reasons.push("Low resource mode: FireVoice keeps to the small engines and half the processor, and leaves the rest of the computer alone.".into()),
        Mode::LowResource => reasons.push("Low resource mode: half the processor, one engine at a time.".into()),
        Mode::Balanced if hardware > Tier::Mid => reasons.push("Balanced mode: FireVoice stays with the mid-sized engines although this computer could run larger ones.".into()),
        Mode::Performance if hardware == Tier::Low => reasons.push("Performance mode uses everything this computer has, but cannot take it past the small engines.".into()),
        Mode::Performance => reasons.push("Performance mode: every core, the least memory held back.".into()),
        _ => {}
    }

    let p = physical_cores(hw);
    let mut cpu_threads = match mode {
        Mode::LowResource => p.div_ceil(2),
        Mode::Performance => p,
        // one core stays free for the app and the rest of the computer, when there are cores to spare
        _ => if p <= 2 { p } else { p - 1 },
    };
    let headroom = if mode == Mode::Performance { GB / 2 } else { GB };
    let mut vram_budget = c.memory.map(|m| {
        // unified memory already had its share held back
        let b = if c.device == Device::Mps { m } else { m.saturating_sub(headroom) };
        match (mode, tier) {
            (Mode::LowResource, _) => b.min(m / 2),
            (Mode::Balanced, Tier::Mid) if hardware > Tier::Mid => b.min(10 * GB),
            _ => b,
        }
    });
    let ram = hw.memory.total_bytes;
    let ram_budget = match mode {
        Mode::LowResource => ram / 5 * 2,
        _ => ram.saturating_sub((ram / 4).max(2 * GB).min(ram / 2)),
    };
    let cap = match (c.device, tier) {
        (Device::Cpu, _) | (_, Tier::Low) => 1,
        (_, Tier::Mid) => 2,
        (_, Tier::High) => 4,
    };
    let mut parallel_workers = vram_budget.map(|b| ((b / (5 * GB)) as u32).clamp(1, cap)).unwrap_or(1);
    let mut prefer_quantized = tier == Tier::Low;

    if let Some(k) = custom {
        if let Some(t) = k.cpu_threads {
            let max = hw.cpu.logical_cores.max(1);
            cpu_threads = t.clamp(1, max);
            if t > max {
                reasons.push(format!("{t} threads were asked for; this processor has {max}."));
            }
        }
        if let (Some(want), Some(have)) = (k.vram_budget_bytes, c.memory) {
            vram_budget = Some(want.min(have));
            if want > have {
                reasons.push(format!("{} of graphics memory was asked for; there is {}.", gb(want), gb(have)));
            }
        }
        if let Some(w) = k.parallel_workers {
            parallel_workers = if c.device == Device::Cpu { 1 } else { w.clamp(1, 8) };
            if c.device == Device::Cpu && w > 1 {
                reasons.push("On the processor one copy of an engine runs at a time: more would only slow each other down.".into());
            }
        }
        if let Some(q) = k.prefer_quantized {
            prefer_quantized = q;
        }
    }

    let torch_build = match (c.device, hw.os.family) {
        (Device::Cuda, _) => TorchBuild::Cuda,
        (_, OsFamily::Macos) => TorchBuild::Standard,
        _ => TorchBuild::Cpu,
    };
    Profile {
        mode,
        tier,
        hardware_tier: hardware,
        device: c.device,
        gpu: c.gpu.map(|g| g.name.clone()),
        limits: Limits { cpu_threads: cpu_threads.max(1), vram_budget_bytes: vram_budget, ram_budget_bytes: ram_budget, parallel_workers, prefer_quantized, torch_build },
        reasons,
        unused: unused(hw, &c, support),
        warnings: warnings(hw, &c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::testing::{gpu, report};

    const ALL: EngineSupport = EngineSupport { cuda: true, mps: true };
    const NOW: EngineSupport = EngineSupport::CURRENT;

    fn nvidia(name: &str, vram: f64) -> Gpu {
        gpu(name, GpuVendor::Nvidia, GpuKind::Discrete, Some(vram))
    }

    #[test]
    fn a_big_nvidia_card_with_enough_memory_is_high() {
        let hw = report(OsFamily::Windows, "x86_64", 8, 63.9, vec![nvidia("NVIDIA GeForce RTX 5080", 15.92)]);
        let p = build(&hw, &NOW, Mode::Auto, None);
        assert_eq!((p.tier, p.device, p.limits.torch_build), (Tier::High, Device::Cuda, TorchBuild::Cuda));
        assert_eq!(p.gpu.as_deref(), Some("NVIDIA GeForce RTX 5080"));
        assert_eq!(p.limits.cpu_threads, 7);
        assert_eq!(p.limits.parallel_workers, 2); // 14.9 GB of budget, about 5 GB a copy
        assert!(!p.limits.prefer_quantized);
        assert!(p.reasons[0].contains("16 GB of graphics memory"), "{:?}", p.reasons);
        assert!(p.unused.is_empty() && p.warnings.is_empty());
    }

    #[test]
    fn a_big_card_in_a_computer_short_of_memory_is_held_back_and_says_why() {
        let hw = report(OsFamily::Windows, "x86_64", 6, 7.9, vec![nvidia("NVIDIA GeForce RTX 3060", 11.9)]);
        let p = build(&hw, &NOW, Mode::Auto, None);
        assert_eq!(p.tier, Tier::Mid);
        assert!(p.reasons[0].contains("16 GB of system memory"), "{:?}", p.reasons);
    }

    #[test]
    fn an_eight_gb_card_is_mid_and_a_four_gb_card_is_low() {
        let mid = build(&report(OsFamily::Linux, "x86_64", 6, 15.6, vec![nvidia("NVIDIA GeForce RTX 4060", 7.99)]), &NOW, Mode::Auto, None);
        assert_eq!((mid.tier, mid.limits.parallel_workers), (Tier::Mid, 1));
        let low = build(&report(OsFamily::Windows, "x86_64", 4, 15.6, vec![nvidia("NVIDIA GeForce GTX 1650", 4.0)]), &NOW, Mode::Auto, None);
        assert_eq!((low.tier, low.device), (Tier::Low, Device::Cuda));
        assert!(low.limits.prefer_quantized);
    }

    #[test]
    fn no_usable_card_means_the_processor_and_the_small_cpu_build() {
        let hw = report(OsFamily::Windows, "x86_64", 4, 7.8, vec![gpu("Intel(R) UHD Graphics 620", GpuVendor::Intel, GpuKind::Integrated, Some(0.1))]);
        let p = build(&hw, &NOW, Mode::Auto, None);
        assert_eq!((p.tier, p.device, p.limits.torch_build), (Tier::Low, Device::Cpu, TorchBuild::Cpu));
        assert_eq!(p.limits.vram_budget_bytes, None);
        assert_eq!((p.limits.cpu_threads, p.limits.parallel_workers), (3, 1));
        assert!(p.limits.prefer_quantized);
        // an integrated adapter is nothing to explain away
        assert!(p.unused.is_empty(), "{:?}", p.unused);
        assert!(p.reasons[0].contains("run on the processor"));
    }

    #[test]
    fn a_two_core_computer_keeps_both_cores_and_half_in_low_resource_mode() {
        let hw = report(OsFamily::Windows, "x86_64", 2, 3.9, vec![]);
        let p = build(&hw, &NOW, Mode::Auto, None);
        assert_eq!(p.limits.cpu_threads, 2);
        assert!(p.warnings[0].contains("Most engines need 8 GB"), "{:?}", p.warnings);
        assert_eq!(build(&hw, &NOW, Mode::LowResource, None).limits.cpu_threads, 1);
    }

    #[test]
    fn an_amd_card_is_named_as_unused_instead_of_raising_the_tier() {
        let hw = report(OsFamily::Windows, "x86_64", 8, 31.9, vec![gpu("AMD Radeon RX 7900 XTX", GpuVendor::Amd, GpuKind::Discrete, Some(24.0))]);
        let p = build(&hw, &NOW, Mode::Auto, None);
        assert_eq!((p.tier, p.device), (Tier::Low, Device::Cpu));
        assert_eq!(p.unused.len(), 1);
        assert!(p.unused[0].starts_with("AMD Radeon RX 7900 XTX is not used"));
    }

    #[test]
    fn an_nvidia_card_without_a_working_driver_says_so() {
        let mut hw = report(OsFamily::Windows, "x86_64", 8, 31.9, vec![nvidia("NVIDIA GeForce RTX 3070", 8.0)]);
        hw.acceleration.cuda = crate::hardware::Backend { state: crate::hardware::Availability::Unavailable, version: None, detail: "its driver did not answer.".into() };
        let p = build(&hw, &NOW, Mode::Auto, None);
        assert_eq!(p.device, Device::Cpu);
        assert!(p.unused[0].contains("driver did not answer"), "{:?}", p.unused);
    }

    #[test]
    fn apple_silicon_runs_on_the_processor_until_an_engine_supports_its_graphics() {
        let hw = report(OsFamily::Macos, "aarch64", 10, 16.0, vec![gpu("Apple M2 Pro", GpuVendor::Apple, GpuKind::Unified, None)]);
        let today = build(&hw, &NOW, Mode::Auto, None);
        assert_eq!((today.tier, today.device, today.limits.torch_build), (Tier::Low, Device::Cpu, TorchBuild::Standard));
        assert!(today.unused[0].contains("Apple M2 Pro are not used yet"), "{:?}", today.unused);

        let later = build(&hw, &ALL, Mode::Auto, None);
        assert_eq!((later.tier, later.device), (Tier::Mid, Device::Mps));
        // two thirds of 16 GB planned for models
        assert_eq!(later.limits.vram_budget_bytes, Some(16 * GB / 3 * 2));
        assert!(later.unused.is_empty());
        assert!(later.reasons[0].contains("shared with its graphics"), "{:?}", later.reasons);
    }

    #[test]
    fn a_small_and_a_large_mac_land_in_different_tiers() {
        let mac = |ram: f64| build(&report(OsFamily::Macos, "aarch64", 8, ram, vec![gpu("Apple M3", GpuVendor::Apple, GpuKind::Unified, None)]), &ALL, Mode::Auto, None);
        assert_eq!(mac(8.0).tier, Tier::Low);
        assert_eq!(mac(16.0).tier, Tier::Mid);
        assert_eq!(mac(36.0).tier, Tier::High);
    }

    #[test]
    fn the_modes_move_the_tier_and_the_limits() {
        let hw = report(OsFamily::Windows, "x86_64", 16, 63.9, vec![nvidia("NVIDIA GeForce RTX 4090", 23.99)]);
        let auto = build(&hw, &NOW, Mode::Auto, None);
        let low = build(&hw, &NOW, Mode::LowResource, None);
        let bal = build(&hw, &NOW, Mode::Balanced, None);
        let perf = build(&hw, &NOW, Mode::Performance, None);
        assert_eq!((auto.tier, low.tier, bal.tier, perf.tier), (Tier::High, Tier::Low, Tier::Mid, Tier::High));
        assert!([&auto, &low, &bal, &perf].iter().all(|p| p.hardware_tier == Tier::High));
        assert_eq!((auto.limits.cpu_threads, low.limits.cpu_threads, perf.limits.cpu_threads), (15, 8, 16));
        assert_eq!((auto.limits.parallel_workers, low.limits.parallel_workers, bal.limits.parallel_workers), (4, 1, 2));
        assert!(low.limits.vram_budget_bytes.unwrap() <= 12 * GB);
        assert!(perf.limits.vram_budget_bytes.unwrap() > auto.limits.vram_budget_bytes.unwrap());
        assert!(low.limits.ram_budget_bytes < auto.limits.ram_budget_bytes);
        assert!(low.limits.prefer_quantized && !bal.limits.prefer_quantized);
        assert!(bal.reasons.iter().any(|r| r.starts_with("Balanced mode")));
    }

    #[test]
    fn performance_mode_cannot_outrun_the_hardware() {
        let hw = report(OsFamily::Linux, "x86_64", 4, 7.7, vec![]);
        let p = build(&hw, &NOW, Mode::Performance, None);
        assert_eq!(p.tier, Tier::Low);
        assert_eq!(p.limits.cpu_threads, 4);
        assert!(p.reasons.iter().any(|r| r.contains("cannot take it past the small engines")));
    }

    #[test]
    fn custom_limits_are_kept_within_what_the_hardware_has() {
        let hw = report(OsFamily::Windows, "x86_64", 8, 31.9, vec![nvidia("NVIDIA GeForce RTX 4070", 11.99)]);
        let k = CustomLimits { cpu_threads: Some(64), vram_budget_bytes: Some(48 * GB), parallel_workers: Some(3), prefer_quantized: Some(true), device: None };
        let p = build(&hw, &NOW, Mode::Custom, Some(&k));
        assert_eq!(p.limits.cpu_threads, 16);
        assert_eq!(p.limits.vram_budget_bytes, hw.gpus[0].vram_total_bytes);
        assert_eq!(p.limits.parallel_workers, 3);
        assert!(p.limits.prefer_quantized);
        assert!(p.reasons.iter().any(|r| r.contains("64 threads were asked for")));
        // the same limits are ignored outside custom mode
        assert_eq!(build(&hw, &NOW, Mode::Auto, Some(&k)).limits.cpu_threads, 7);
    }

    #[test]
    fn the_processor_can_be_chosen_over_a_card_and_a_missing_device_falls_back() {
        let hw = report(OsFamily::Windows, "x86_64", 8, 31.9, vec![nvidia("NVIDIA GeForce RTX 4070", 11.99)]);
        let cpu = build(&hw, &NOW, Mode::Custom, Some(&CustomLimits { device: Some(Device::Cpu), ..Default::default() }));
        assert_eq!((cpu.device, cpu.tier, cpu.limits.torch_build), (Device::Cpu, Tier::Low, TorchBuild::Cpu));
        assert!(cpu.unused[0].contains("not used in this mode"), "{:?}", cpu.unused);
        let mps = build(&hw, &NOW, Mode::Custom, Some(&CustomLimits { device: Some(Device::Mps), ..Default::default() }));
        assert_eq!(mps.device, Device::Cpu);
        assert!(mps.reasons[0].contains("not available on this computer"));
    }

    #[test]
    fn a_card_other_programs_have_filled_is_warned_about() {
        let mut hw = report(OsFamily::Windows, "x86_64", 8, 63.9, vec![nvidia("NVIDIA GeForce RTX 5080", 15.92)]);
        hw.gpus[0].vram_free_bytes = Some(617 << 20);
        let p = build(&hw, &NOW, Mode::Auto, None);
        assert!(p.warnings[0].starts_with("Only 0.6 GB of the NVIDIA GeForce RTX 5080's 16 GB is free"), "{:?}", p.warnings);
    }

    #[test]
    fn sizes_read_the_way_they_are_sold() {
        assert_eq!(gb(16_303 * (1 << 20)), "16 GB");
        assert_eq!(gb(8 * GB), "8 GB");
        assert_eq!(gb(617 << 20), "0.6 GB");
        assert_eq!(gb(GB * 11 / 2), "5.5 GB");
    }
}
