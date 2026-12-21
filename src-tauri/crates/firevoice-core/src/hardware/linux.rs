//! Graphics adapters on Linux, from the kernel's own list (`/sys/class/drm`), which needs no tool installed. Names come
//! from `lspci` when it is there; the amdgpu driver also says how much memory the card has and how much is in use.
//! NVIDIA's figures are added afterwards from `nvidia-smi` (see `super::merge_nvidia`).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::{Gpu, GpuVendor, classify, vendor_from_pci_id};

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

/// `lspci -mm -D`: slot -> "Vendor Device", for display adapters.
/// `0000:01:00.0 "VGA compatible controller" "NVIDIA Corporation" "GA106 [GeForce RTX 3060]" -ra1 "ASUS" "Device 87f3"`
pub fn parse_lspci(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let Some((slot, rest)) = line.split_once(' ') else { continue };
        let quoted: Vec<&str> = rest.split('"').skip(1).step_by(2).collect();
        if quoted.len() < 3 || !["VGA compatible controller", "3D controller", "Display controller"].contains(&quoted[0]) {
            continue;
        }
        out.insert(slot.to_string(), pretty_name(quoted[1], quoted[2]));
    }
    out
}

/// "NVIDIA Corporation" + "GA106 [GeForce RTX 3060]" -> "NVIDIA GeForce RTX 3060"
fn pretty_name(vendor: &str, device: &str) -> String {
    let v = vendor.to_lowercase();
    let brand = if v.contains("nvidia") {
        "NVIDIA"
    } else if v.contains("advanced micro devices") || v.contains("amd") || v.contains("ati technologies") {
        "AMD"
    } else if v.contains("intel") {
        "Intel"
    } else {
        vendor.trim()
    };
    // the marketing name is in square brackets when the database has one
    let model = match (device.rfind('['), device.rfind(']')) {
        (Some(a), Some(b)) if a < b => &device[a + 1..b],
        _ => device,
    };
    let model = model.trim();
    if model.to_lowercase().starts_with(&brand.to_lowercase()) { model.to_string() } else { format!("{brand} {model}") }
}

fn vendor_label(v: GpuVendor) -> &'static str {
    match v {
        GpuVendor::Nvidia => "NVIDIA",
        GpuVendor::Amd => "AMD",
        GpuVendor::Intel => "Intel",
        GpuVendor::Apple => "Apple",
        GpuVendor::Microsoft => "Microsoft",
        GpuVendor::Other => "Unknown",
    }
}

/// The adapters under `drm` (normally `/sys/class/drm`), named from `names` (slot -> name) where it has them.
pub fn from_sysfs(drm: &Path, names: &HashMap<String, String>) -> Vec<Gpu> {
    let mut cards: Vec<_> = fs::read_dir(drm)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            // "card0", not its outputs ("card0-HDMI-A-1") nor "renderD128"
            let n = e.file_name().to_string_lossy().to_string();
            n.strip_prefix("card").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|e| e.path())
        .collect();
    cards.sort();
    let mut out: Vec<Gpu> = vec![];
    let mut seen: Vec<String> = vec![];
    for card in cards {
        let dev = card.join("device");
        let Some(vendor_id) = read(&dev.join("vendor")).and_then(|s| hex(&s)) else { continue };
        let device_id = read(&dev.join("device")).and_then(|s| hex(&s)).unwrap_or(0);
        let uevent = read(&dev.join("uevent")).unwrap_or_default();
        let field = |key: &str| uevent.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('='))).map(str::to_string);
        let slot = field("PCI_SLOT_NAME").unwrap_or_else(|| card.display().to_string());
        if seen.contains(&slot) {
            continue;
        }
        seen.push(slot.clone());
        let vendor = vendor_from_pci_id(vendor_id);
        let name = names.get(&slot).cloned().unwrap_or_else(|| format!("{} graphics ({vendor_id:04x}:{device_id:04x})", vendor_label(vendor)));
        let total = read(&dev.join("mem_info_vram_total")).and_then(|s| s.parse::<u64>().ok()).filter(|&b| b > 0);
        let used = read(&dev.join("mem_info_vram_used")).and_then(|s| s.parse::<u64>().ok());
        let mut sources = vec!["sysfs".to_string()];
        if names.contains_key(&slot) {
            sources.push("lspci".into());
        }
        out.push(Gpu {
            kind: classify(vendor, &name, total),
            name,
            vendor,
            vram_total_bytes: total,
            vram_free_bytes: total.zip(used).map(|(t, u)| t.saturating_sub(u)),
            shared_bytes: None,
            driver_version: field("DRIVER"),
            d3d12: None,
            sources,
        });
    }
    out
}

#[cfg(target_os = "linux")]
pub fn gpus(notes: &mut Vec<String>) -> Vec<Gpu> {
    let names = super::command::output("lspci", &["-mm", "-D"], std::time::Duration::from_secs(4)).map(|t| parse_lspci(&t)).unwrap_or_default();
    let found = from_sysfs(Path::new("/sys/class/drm"), &names);
    if found.is_empty() {
        notes.push("No graphics adapter was listed by the system (/sys/class/drm is empty).".into());
    }
    found
}

/// Whether a shared library can be found the way the loader would find it (`libvulkan.so.1`).
#[cfg(target_os = "linux")]
pub fn shared_library(name: &str) -> bool {
    if let Some(cache) = super::command::output("ldconfig", &["-p"], std::time::Duration::from_secs(4)) {
        if cache.lines().any(|l| l.trim_start().starts_with(name)) {
            return true;
        }
    }
    ["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/lib/x86_64-linux-gnu", "/usr/local/lib"].iter().any(|d| Path::new(d).join(name).exists())
}

#[cfg(test)]
mod tests {
    use super::super::GpuKind;
    use super::*;

    const LSPCI: &str = r#"0000:00:00.0 "Host bridge" "Intel Corporation" "Device a700" -r01 "ASUS" "Device 8694"
0000:00:02.0 "VGA compatible controller" "Intel Corporation" "Raptor Lake-S GT1 [UHD Graphics 770]" -r04 "ASUS" "Device 8694"
0000:01:00.0 "VGA compatible controller" "NVIDIA Corporation" "GA106 [GeForce RTX 3060 Lite Hash Rate]" -ra1 "ASUS" "Device 87f3"
0000:03:00.0 "Display controller" "Advanced Micro Devices, Inc. [AMD/ATI]" "Navi 32 [Radeon RX 7700 XT / 7800 XT]" -rc8 "Sapphire" "Device e471"
0000:04:00.0 "3D controller" "NVIDIA Corporation" "Device 2684" -ra1 "NVIDIA" "Device 16f3"
"#;

    #[test]
    fn display_adapters_are_named_from_lspci() {
        let n = parse_lspci(LSPCI);
        assert_eq!(n.len(), 4);
        assert_eq!(n["0000:00:02.0"], "Intel UHD Graphics 770");
        assert_eq!(n["0000:01:00.0"], "NVIDIA GeForce RTX 3060 Lite Hash Rate");
        assert_eq!(n["0000:03:00.0"], "AMD Radeon RX 7700 XT / 7800 XT");
        assert_eq!(n["0000:04:00.0"], "NVIDIA Device 2684");
    }

    fn card(root: &Path, n: &str, vendor: &str, device: &str, slot: &str, driver: &str, vram: Option<(u64, u64)>) {
        let dev = root.join(n).join("device");
        fs::create_dir_all(&dev).unwrap();
        fs::write(dev.join("vendor"), format!("{vendor}\n")).unwrap();
        fs::write(dev.join("device"), format!("{device}\n")).unwrap();
        fs::write(dev.join("uevent"), format!("DRIVER={driver}\nPCI_CLASS=30000\nPCI_SLOT_NAME={slot}\n")).unwrap();
        if let Some((total, used)) = vram {
            fs::write(dev.join("mem_info_vram_total"), format!("{total}\n")).unwrap();
            fs::write(dev.join("mem_info_vram_used"), format!("{used}\n")).unwrap();
        }
    }

    #[test]
    fn adapters_are_read_from_the_kernels_list() {
        let root = std::env::temp_dir().join(format!("firevoice-drm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        card(&root, "card0", "0x8086", "0xa780", "0000:00:02.0", "i915", None);
        card(&root, "card1", "0x1002", "0x747e", "0000:03:00.0", "amdgpu", Some((16 << 30, 2 << 30)));
        card(&root, "card2", "0x10de", "0x2504", "0000:01:00.0", "nvidia", None);
        // outputs and render nodes are not adapters
        fs::create_dir_all(root.join("card1-HDMI-A-1")).unwrap();
        fs::create_dir_all(root.join("renderD128")).unwrap();
        let g = from_sysfs(&root, &parse_lspci(LSPCI));
        let _ = fs::remove_dir_all(&root);

        assert_eq!(g.len(), 3);
        assert_eq!((g[0].name.as_str(), g[0].vendor, g[0].kind), ("Intel UHD Graphics 770", GpuVendor::Intel, GpuKind::Integrated));
        assert_eq!(g[0].vram_total_bytes, None);
        assert_eq!((g[1].vendor, g[1].kind), (GpuVendor::Amd, GpuKind::Discrete));
        assert_eq!(g[1].vram_total_bytes, Some(16 << 30));
        assert_eq!(g[1].vram_free_bytes, Some(14 << 30));
        assert_eq!(g[1].driver_version.as_deref(), Some("amdgpu"));
        assert_eq!((g[2].vendor, g[2].kind), (GpuVendor::Nvidia, GpuKind::Discrete));
        assert!(g[2].sources.contains(&"lspci".to_string()));
    }

    #[test]
    fn an_adapter_is_still_listed_without_lspci() {
        let root = std::env::temp_dir().join(format!("firevoice-drm-bare-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        card(&root, "card0", "0x1002", "0x15bf", "0000:c4:00.0", "amdgpu", Some((512 << 20, 100 << 20)));
        let g = from_sysfs(&root, &HashMap::new());
        let _ = fs::remove_dir_all(&root);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "AMD graphics (1002:15bf)");
        assert_eq!(g[0].kind, GpuKind::Integrated);
    }

    #[test]
    fn a_missing_folder_is_no_adapters() {
        assert!(from_sysfs(Path::new("/firevoice/no/such/folder"), &HashMap::new()).is_empty());
    }
}
