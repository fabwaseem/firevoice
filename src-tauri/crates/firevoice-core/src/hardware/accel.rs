//! Which acceleration runtimes are on this computer, each with the evidence it was judged on.

use super::nvidia::Smi;
use super::{Acceleration, Availability, Backend, Cpu, Gpu, GpuKind, GpuVendor, Os, OsFamily};

fn yes(version: Option<String>, detail: impl Into<String>) -> Backend {
    Backend { state: Availability::Available, version, detail: detail.into() }
}

fn no(detail: impl Into<String>) -> Backend {
    Backend { state: Availability::Unavailable, version: None, detail: detail.into() }
}

fn unknown(detail: impl Into<String>) -> Backend {
    Backend { state: Availability::Unknown, version: None, detail: detail.into() }
}

fn cuda(gpus: &[Gpu], smi: &Smi) -> Backend {
    if let Some(g) = smi.gpus.first() {
        return yes(smi.cuda.clone(), format!("{} with driver {}.", g.name, g.driver));
    }
    match gpus.iter().find(|g| g.vendor == GpuVendor::Nvidia) {
        Some(g) => no(format!("{} was found, but its driver did not answer (nvidia-smi).", g.name)),
        None => no("No NVIDIA graphics card."),
    }
}

fn rocm(os: &Os, gpus: &[Gpu]) -> Backend {
    let amd = gpus.iter().find(|g| g.vendor == GpuVendor::Amd && g.kind != GpuKind::Virtual);
    match (os.family, amd) {
        (_, None) => no("No AMD graphics card."),
        (OsFamily::Linux, Some(g)) => {
            let version = std::fs::read_to_string("/opt/rocm/.info/version").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            if version.is_some() || std::path::Path::new("/opt/rocm").exists() {
                yes(version, format!("ROCm is installed in /opt/rocm, for {}.", g.name))
            } else {
                no(format!("{} was found, but ROCm is not installed (/opt/rocm).", g.name))
            }
        }
        (_, Some(g)) => no(format!("{} was found; ROCm is only looked for on Linux.", g.name)),
    }
}

fn metal(os: &Os, cpu: &Cpu) -> Backend {
    match os.family {
        OsFamily::Macos if cpu.arch == "aarch64" => yes(None, "Apple Silicon: Metal, with the processor and the graphics sharing one pool of memory."),
        OsFamily::Macos => yes(None, "Metal on an Intel Mac."),
        _ => no("Only on macOS."),
    }
}

fn vulkan(os: &Os) -> Backend {
    match os.family {
        #[cfg(windows)]
        OsFamily::Windows => {
            if super::windows::system_dll("vulkan-1.dll") {
                yes(None, "The Vulkan loader is installed (vulkan-1.dll).")
            } else {
                no("The Vulkan loader is not installed (vulkan-1.dll comes with a graphics driver).")
            }
        }
        #[cfg(target_os = "linux")]
        OsFamily::Linux => {
            if super::linux::shared_library("libvulkan.so.1") {
                yes(None, "The Vulkan loader is installed (libvulkan.so.1).")
            } else {
                no("The Vulkan loader is not installed (libvulkan.so.1).")
            }
        }
        OsFamily::Macos => no("macOS has no Vulkan of its own; Metal is used instead."),
        _ => unknown("Not checked on this system."),
    }
}

fn directml(os: &Os, gpus: &[Gpu]) -> Backend {
    if os.family != OsFamily::Windows {
        return no("Only on Windows.");
    }
    #[cfg(windows)]
    {
        let Some(g) = gpus.iter().find(|g| g.d3d12 == Some(true)) else {
            return no("No graphics adapter here runs Direct3D 12.");
        };
        if super::windows::system_dll("DirectML.dll") { yes(None, format!("DirectML.dll is present and {} runs Direct3D 12.", g.name)) } else { no("DirectML.dll is not in this Windows (it needs Windows 10 version 1903 or newer).") }
    }
    #[cfg(not(windows))]
    {
        let _ = gpus;
        unknown("Not checked on this system.")
    }
}

pub fn acceleration(os: &Os, cpu: &Cpu, gpus: &[Gpu], smi: &Smi) -> Acceleration {
    Acceleration { cuda: cuda(gpus, smi), rocm: rocm(os, gpus), metal: metal(os, cpu), vulkan: vulkan(os), directml: directml(os, gpus) }
}

#[cfg(test)]
mod tests {
    use super::super::nvidia::SmiGpu;
    use super::super::testing::gpu;
    use super::*;

    fn os(family: OsFamily, arch: &str) -> (Os, Cpu) {
        (
            Os { family, name: String::new(), version: None, kernel: None, arch: arch.into() },
            Cpu { brand: String::new(), vendor: String::new(), arch: arch.into(), physical_cores: Some(8), logical_cores: 8, features: vec![] },
        )
    }

    #[test]
    fn cuda_needs_a_driver_that_answers() {
        let card = gpu("NVIDIA GeForce RTX 3060", GpuVendor::Nvidia, GpuKind::Discrete, Some(12.0));
        let smi = Smi { gpus: vec![SmiGpu { index: 0, name: card.name.clone(), driver: "560.94".into(), total_bytes: 0, free_bytes: 0 }], cuda: Some("12.6".into()) };
        let on = cuda(&[card.clone()], &smi);
        assert!(on.is_available());
        assert_eq!(on.version.as_deref(), Some("12.6"));
        let off = cuda(&[card], &Smi::default());
        assert!(!off.is_available());
        assert!(off.detail.contains("driver did not answer"), "{}", off.detail);
        assert_eq!(cuda(&[], &Smi::default()).detail, "No NVIDIA graphics card.");
    }

    #[test]
    fn metal_is_for_macs() {
        let (o, c) = os(OsFamily::Macos, "aarch64");
        assert!(metal(&o, &c).is_available());
        let (o, c) = os(OsFamily::Windows, "x86_64");
        assert!(!metal(&o, &c).is_available());
    }

    #[test]
    fn rocm_and_directml_say_why_not() {
        let (o, _) = os(OsFamily::Windows, "x86_64");
        let amd = gpu("AMD Radeon RX 7800 XT", GpuVendor::Amd, GpuKind::Discrete, Some(16.0));
        assert!(rocm(&o, &[amd]).detail.contains("only looked for on Linux"));
        assert_eq!(rocm(&o, &[]).detail, "No AMD graphics card.");
        let (o, _) = os(OsFamily::Linux, "x86_64");
        assert_eq!(directml(&o, &[]).detail, "Only on Windows.");
    }
}
