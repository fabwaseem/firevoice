//! Graphics adapters on Windows, from DXGI: the same list Direct3D programs see, with 64-bit memory figures for every
//! vendor (WMI's `Win32_VideoController.AdapterRAM` is a 32-bit number and stops at 4 GB).

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter1, IDXGIAdapter3, IDXGIDevice, IDXGIFactory1,
};
use windows::core::Interface;

use super::{Gpu, GpuKind, classify, vendor_from_name, vendor_from_pci_id, GpuVendor};

/// "32.0.15.7140" from the four 16-bit parts DXGI packs into one number.
fn driver_version(v: i64) -> String {
    let v = v as u64;
    format!("{}.{}.{}.{}", (v >> 48) & 0xffff, (v >> 32) & 0xffff, (v >> 16) & 0xffff, v & 0xffff)
}

fn d3d12_works(adapter: &IDXGIAdapter1) -> bool {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: a valid adapter and an out pointer that lives for the call; the device is released when it drops.
    unsafe { D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_ok() && device.is_some()
}

pub fn gpus() -> Result<Vec<Gpu>, String> {
    let mut out: Vec<Gpu> = vec![];
    let mut seen: Vec<(u32, i32)> = vec![];
    // SAFETY: plain COM calls on interfaces this function owns; every out value is checked before use.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(|e| e.message())?;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(desc) = adapter.GetDesc1() else { continue };
            let luid = (desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart);
            if seen.contains(&luid) {
                continue;
            }
            seen.push(luid);
            let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..end]).trim().to_string();
            let software = desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
            let mut vendor = vendor_from_pci_id(desc.VendorId);
            if vendor == GpuVendor::Other {
                vendor = vendor_from_name(&name);
            }
            let dedicated = desc.DedicatedVideoMemory as u64;
            let kind = if software { GpuKind::Virtual } else { classify(vendor, &name, Some(dedicated)) };
            // what the system would let this program use of the adapter's own memory right now
            let budget = adapter.cast::<IDXGIAdapter3>().ok().and_then(|a3| {
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info).ok().map(|_| info.Budget.saturating_sub(info.CurrentUsage))
            });
            let real = kind != GpuKind::Virtual;
            out.push(Gpu {
                name,
                vendor,
                kind,
                vram_total_bytes: Some(dedicated),
                vram_free_bytes: if real && kind == GpuKind::Discrete { budget.map(|b| b.min(dedicated)) } else { None },
                shared_bytes: Some(desc.SharedSystemMemory as u64),
                driver_version: adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok().map(driver_version),
                d3d12: Some(real && d3d12_works(&adapter)),
                sources: vec!["dxgi".into()],
            });
        }
    }
    Ok(out)
}

/// Whether a system library is installed (`vulkan-1.dll`, `DirectML.dll`): looked for in the System32 folder.
pub fn system_dll(name: &str) -> bool {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    std::path::Path::new(&root).join("System32").join(name).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_driver_version_is_unpacked() {
        let v = (32i64 << 48) | (0 << 32) | (15 << 16) | 7140;
        assert_eq!(driver_version(v), "32.0.15.7140");
    }

    #[test]
    fn dxgi_lists_adapters_without_failing() {
        let g = gpus().expect("DXGI answers on every supported Windows");
        for a in &g {
            assert!(!a.name.is_empty());
            assert!(a.sources.contains(&"dxgi".to_string()));
        }
    }
}
