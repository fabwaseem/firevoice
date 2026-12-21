//! Graphics on macOS, from `system_profiler SPDisplaysDataType -json` (part of every macOS).
//!
//! On Apple Silicon the graphics share the system's memory, so there is no separate figure: the adapter is reported as
//! `unified` with no memory of its own, and the system memory is the pool. If the profiler says nothing (it can take
//! several seconds on a busy Mac and is given a deadline), an Apple Silicon Mac still gets its adapter, named after
//! its chip, because every one of them has it.
//!
//! The JSON reader is tested on recorded output; the live call has not been run on a Mac from this repository yet
//! (see docs/modernization/03-roadmap.md, "Risks").

use serde_json::Value;

use super::{Gpu, GpuKind, GpuVendor, classify, vendor_from_name};

/// "8 GB" / "1536 MB" -> bytes
fn parse_size(s: &str) -> Option<u64> {
    let mut parts = s.split_whitespace();
    let n: f64 = parts.next()?.replace(',', ".").parse().ok()?;
    let unit = match parts.next()?.to_ascii_uppercase().as_str() {
        "GB" => 1u64 << 30,
        "MB" => 1 << 20,
        "KB" => 1 << 10,
        _ => return None,
    };
    Some((n * unit as f64) as u64)
}

fn vendor_of(entry: &Value, name: &str) -> GpuVendor {
    // "sppci_vendor_Apple", "sppci_vendor_amd", "Intel", "NVIDIA (0x10de)"
    let v = entry["spdisplays_vendor"].as_str().unwrap_or_default().to_lowercase();
    for (key, vendor) in [("apple", GpuVendor::Apple), ("amd", GpuVendor::Amd), ("ati", GpuVendor::Amd), ("intel", GpuVendor::Intel), ("nvidia", GpuVendor::Nvidia)] {
        if v.contains(key) {
            return vendor;
        }
    }
    vendor_from_name(name)
}

pub fn parse_system_profiler(json: &str) -> Vec<Gpu> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return vec![] };
    let mut out = vec![];
    for e in v["SPDisplaysDataType"].as_array().into_iter().flatten() {
        let Some(name) = e["sppci_model"].as_str().or_else(|| e["_name"].as_str()).map(str::trim).filter(|n| !n.is_empty()) else { continue };
        let vendor = vendor_of(e, name);
        let own = e["spdisplays_vram"].as_str().and_then(parse_size);
        let shared = e["spdisplays_vram_shared"].as_str().and_then(parse_size);
        let kind = if vendor == GpuVendor::Apple { GpuKind::Unified } else { classify(vendor, name, own.or(shared.map(|_| 0))) };
        out.push(Gpu {
            name: name.to_string(),
            vendor,
            kind,
            vram_total_bytes: own,
            vram_free_bytes: None,
            shared_bytes: shared,
            driver_version: None,
            d3d12: None,
            sources: vec!["system_profiler".into()],
        });
    }
    out
}

#[cfg(target_os = "macos")]
pub fn gpus(cpu: &super::Cpu, notes: &mut Vec<String>) -> Vec<Gpu> {
    let mut found = super::command::output("system_profiler", &["SPDisplaysDataType", "-json"], std::time::Duration::from_secs(10)).map(|t| parse_system_profiler(&t)).unwrap_or_default();
    if found.is_empty() {
        if cpu.arch == "aarch64" {
            // every Apple Silicon Mac has its graphics in the chip
            found.push(Gpu {
                name: if cpu.brand.to_lowercase().contains("apple") { cpu.brand.clone() } else { "Apple Silicon".into() },
                vendor: GpuVendor::Apple,
                kind: GpuKind::Unified,
                vram_total_bytes: None,
                vram_free_bytes: None,
                shared_bytes: None,
                driver_version: None,
                d3d12: None,
                sources: vec!["cpu".into()],
            });
        } else {
            notes.push("macOS did not list the graphics adapters (system_profiler gave no answer).".into());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apple_silicon_mac() {
        let json = r#"{"SPDisplaysDataType":[{"_name":"Apple M2 Pro","spdisplays_mtlgpufamilysupport":"spdisplays_metal3",
            "spdisplays_vendor":"sppci_vendor_Apple","sppci_bus":"spdisplays_builtin","sppci_cores":"19",
            "sppci_device_type":"spdisplays_gpu","sppci_model":"Apple M2 Pro","spdisplays_ndrvs":[]}]}"#;
        let g = parse_system_profiler(json);
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].name.as_str(), g[0].vendor, g[0].kind), ("Apple M2 Pro", GpuVendor::Apple, GpuKind::Unified));
        assert_eq!(g[0].vram_total_bytes, None);
    }

    #[test]
    fn an_intel_mac_with_two_adapters() {
        let json = r#"{"SPDisplaysDataType":[
            {"_name":"Intel UHD Graphics 630","spdisplays_vendor":"Intel","spdisplays_vram_shared":"1536 MB","sppci_model":"Intel UHD Graphics 630"},
            {"_name":"AMD Radeon Pro 5500M","spdisplays_vendor":"sppci_vendor_amd","spdisplays_vram":"8 GB","sppci_model":"AMD Radeon Pro 5500M"}]}"#;
        let g = parse_system_profiler(json);
        assert_eq!(g.len(), 2);
        assert_eq!((g[0].vendor, g[0].kind), (GpuVendor::Intel, GpuKind::Integrated));
        assert_eq!(g[0].shared_bytes, Some(1536 << 20));
        assert_eq!((g[1].vendor, g[1].kind), (GpuVendor::Amd, GpuKind::Discrete));
        assert_eq!(g[1].vram_total_bytes, Some(8 << 30));
    }

    #[test]
    fn anything_else_is_no_adapters() {
        assert!(parse_system_profiler("").is_empty());
        assert!(parse_system_profiler("{}").is_empty());
        assert!(parse_system_profiler(r#"{"SPDisplaysDataType":[{"x":1}]}"#).is_empty());
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("8 GB"), Some(8 << 30));
        assert_eq!(parse_size("1536 MB"), Some(1536 << 20));
        assert_eq!(parse_size("lots"), None);
    }
}
