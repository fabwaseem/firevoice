//! What this computer is, read natively: no Python, no PowerShell, nothing to install first.
//!
//! [`detect`] never fails. Every part is read on its own, and a part that cannot be read is left empty with a line in
//! `notes` saying so, so a broken driver or a missing tool costs one field instead of the whole report.
//!
//! What is read, and how:
//!
//! | | Windows | Linux | macOS |
//! |---|---|---|---|
//! | processor, memory, disks | `sysinfo` | `sysinfo` | `sysinfo` |
//! | graphics adapters | DXGI (real 64-bit memory figures, any vendor) | `/sys/class/drm` + `lspci` for names | `system_profiler` |
//! | NVIDIA memory in use, driver, CUDA | `nvidia-smi` | `nvidia-smi` | n/a |
//! | free graphics memory, other vendors | DXGI budget | `mem_info_vram_used` (amdgpu) | n/a (unified memory) |
//!
//! An acceleration backend is reported with the evidence it was judged on (`detail`). "available" means the runtime
//! was found on this computer; whether a given engine can use it is the engine's own business (see `crate::profile`).

mod accel;
mod command;
#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(any(target_os = "macos", test))]
mod macos;
mod nvidia;
#[cfg(windows)]
mod windows;

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Bumped when a field changes meaning or goes away (new optional fields do not bump it).
pub const SCHEMA: u32 = 1;

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct HardwareReport {
    pub schema: u32,
    pub os: Os,
    pub cpu: Cpu,
    pub memory: Memory,
    /// Every graphics adapter found, the most capable first. Software and remote-display adapters are kept (kind
    /// `virtual`) so a message can name them, and sorted last.
    pub gpus: Vec<Gpu>,
    pub acceleration: Acceleration,
    pub volumes: Vec<Volume>,
    /// What could not be read, and anything a person should know (a card whose driver does not answer).
    pub notes: Vec<String>,
}

#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum OsFamily {
    Windows,
    Linux,
    Macos,
    Other,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Os {
    pub family: OsFamily,
    /// "Windows 11 Pro", "Ubuntu 24.04.1 LTS", "macOS 15.2"
    pub name: String,
    pub version: Option<String>,
    pub kernel: Option<String>,
    /// The architecture this program was built for: "x86_64" or "aarch64".
    pub arch: String,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Cpu {
    pub brand: String,
    pub vendor: String,
    pub arch: String,
    pub physical_cores: Option<u32>,
    pub logical_cores: u32,
    /// Instruction sets the speech runtimes care about: "avx", "avx2", "fma", "f16c", "avx512f", "neon".
    pub features: Vec<String>,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Microsoft,
    Other,
}

#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum GpuKind {
    /// Its own memory.
    Discrete,
    /// Shares the system's memory and has little or none of its own.
    Integrated,
    /// Apple Silicon: one pool of memory for the processor and the graphics.
    Unified,
    /// A software renderer or a remote-display adapter: nothing runs on it.
    Virtual,
    Unknown,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Gpu {
    pub name: String,
    pub vendor: GpuVendor,
    pub kind: GpuKind,
    /// The adapter's own memory. None when the system does not say (Linux without a vendor driver that reports it) and
    /// for unified memory, where the system memory is the pool.
    pub vram_total_bytes: Option<u64>,
    /// Free right now, device-wide where the source can say so (`nvidia-smi`, amdgpu). On Windows for other vendors it
    /// is what the system would let this program use (the DXGI budget), which shrinks as other programs use the card.
    pub vram_free_bytes: Option<u64>,
    /// System memory the adapter may borrow (Windows).
    pub shared_bytes: Option<u64>,
    pub driver_version: Option<String>,
    /// Direct3D 12 works on it (Windows; what DirectML needs).
    pub d3d12: Option<bool>,
    /// Where the figures came from: "dxgi", "nvidia-smi", "sysfs", "lspci", "system_profiler".
    pub sources: Vec<String>,
}

#[derive(Serialize, TS, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum Availability {
    Available,
    Unavailable,
    /// Could not be checked on this system.
    Unknown,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export, rename = "AccelBackend")]
pub struct Backend {
    pub state: Availability,
    pub version: Option<String>,
    /// What was found, or what is missing, in words a person can check.
    pub detail: String,
}

impl Backend {
    pub fn is_available(&self) -> bool {
        self.state == Availability::Available
    }
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Acceleration {
    /// An NVIDIA card whose driver answers. `version` is the newest CUDA the driver supports.
    pub cuda: Backend,
    /// AMD's compute stack (Linux).
    pub rocm: Backend,
    /// Apple's graphics API; on Apple Silicon also what PyTorch's "mps" device and MLX run on.
    pub metal: Backend,
    /// The Vulkan loader is installed (llama.cpp and whisper.cpp builds use it on any vendor's card).
    pub vulkan: Backend,
    /// DirectML's library is present and an adapter runs Direct3D 12 (Windows).
    pub directml: Backend,
}

#[derive(Serialize, TS, Deserialize, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Volume {
    pub mount: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    /// "ssd", "hdd" or "unknown"
    pub kind: String,
    pub removable: bool,
}

impl HardwareReport {
    /// The adapter engines would run on: the first that is not virtual (the list is sorted most capable first).
    pub fn primary_gpu(&self) -> Option<&Gpu> {
        self.gpus.iter().find(|g| g.kind != GpuKind::Virtual)
    }

    /// The first NVIDIA adapter, when its driver answers.
    pub fn cuda_gpu(&self) -> Option<&Gpu> {
        self.acceleration.cuda.is_available().then(|| self.gpus.iter().find(|g| g.vendor == GpuVendor::Nvidia)).flatten()
    }

    pub fn is_apple_silicon(&self) -> bool {
        self.os.family == OsFamily::Macos && self.cpu.arch == "aarch64"
    }

    /// Free space on the volume that holds `path` (which need not exist yet).
    pub fn free_space(&self, path: &Path) -> Option<u64> {
        volume_for(&self.volumes, path).map(|v| v.available_bytes)
    }
}

/// The volume whose mount point is the longest prefix of `path`.
pub fn volume_for<'a>(volumes: &'a [Volume], path: &Path) -> Option<&'a Volume> {
    let norm = |s: &str| {
        let s = s.replace('\\', "/");
        let s = if cfg!(windows) { s.to_lowercase() } else { s };
        if s.len() > 1 { s.trim_end_matches('/').to_string() } else { s }
    };
    let p = norm(&path.to_string_lossy());
    volumes
        .iter()
        .filter(|v| {
            let m = norm(&v.mount);
            p == m || p.starts_with(&format!("{}/", m.trim_end_matches('/')))
        })
        .max_by_key(|v| norm(&v.mount).len())
}

pub fn vendor_from_pci_id(id: u32) -> GpuVendor {
    match id {
        0x10de => GpuVendor::Nvidia,
        0x1002 | 0x1022 => GpuVendor::Amd,
        0x8086 => GpuVendor::Intel,
        0x106b => GpuVendor::Apple,
        0x1414 => GpuVendor::Microsoft,
        _ => GpuVendor::Other,
    }
}

pub fn vendor_from_name(name: &str) -> GpuVendor {
    let n = name.to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| n.contains(k));
    if has(&["nvidia", "geforce", "quadro", "rtx ", "gtx ", "tesla"]) {
        GpuVendor::Nvidia
    } else if has(&["amd", "radeon", "firepro"]) || n.starts_with("ati ") {
        GpuVendor::Amd
    } else if has(&["intel", "iris", "uhd graphics"]) {
        GpuVendor::Intel
    } else if has(&["apple"]) {
        GpuVendor::Apple
    } else if has(&["microsoft"]) {
        GpuVendor::Microsoft
    } else {
        GpuVendor::Other
    }
}

/// A software renderer or a remote/virtual display adapter, by its name.
pub fn is_virtual_name(name: &str) -> bool {
    let n = name.to_lowercase();
    ["microsoft basic", "remote display", "virtual", "vmware", "parallels", "qxl", "virtio", "llvmpipe", "hyper-v", "citrix", "idd"]
        .iter()
        .any(|k| n.contains(k))
}

const GB: u64 = 1 << 30;

/// Discrete or integrated, from what the adapter says about itself. A guess where the system does not say: Intel is
/// integrated unless it is an Arc card with its own memory, AMD is integrated when it has under 2 GB of its own.
pub fn classify(vendor: GpuVendor, name: &str, dedicated: Option<u64>) -> GpuKind {
    if is_virtual_name(name) || vendor == GpuVendor::Microsoft {
        return GpuKind::Virtual;
    }
    let n = name.to_lowercase();
    let own = dedicated.unwrap_or(0);
    match vendor {
        GpuVendor::Nvidia => GpuKind::Discrete,
        GpuVendor::Apple => GpuKind::Unified,
        GpuVendor::Intel => {
            if n.contains("arc") && (dedicated.is_none() || own >= 2 * GB) {
                GpuKind::Discrete
            } else {
                GpuKind::Integrated
            }
        }
        GpuVendor::Amd => match dedicated {
            Some(b) if b >= 2 * GB => GpuKind::Discrete,
            Some(_) => GpuKind::Integrated,
            // "Radeon Graphics", "Radeon Vega 8", "Radeon 780M": the names AMD gives the graphics inside a processor
            None if n.ends_with("radeon graphics") || n.contains("vega") || n.contains("radeon(tm) graphics") => GpuKind::Integrated,
            None => GpuKind::Unknown,
        },
        _ => GpuKind::Unknown,
    }
}

fn rank(g: &Gpu) -> (u8, u64) {
    let kind = match g.kind {
        GpuKind::Discrete => 4,
        GpuKind::Unified => 3,
        GpuKind::Unknown => 2,
        GpuKind::Integrated => 1,
        GpuKind::Virtual => 0,
    };
    (kind, g.vram_total_bytes.unwrap_or(0))
}

fn cpu_features() -> Vec<String> {
    #[allow(unused_mut)]
    let mut f: Vec<&str> = vec![];
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        for (name, on) in [
            ("sse4.2", std::arch::is_x86_feature_detected!("sse4.2")),
            ("avx", std::arch::is_x86_feature_detected!("avx")),
            ("avx2", std::arch::is_x86_feature_detected!("avx2")),
            ("fma", std::arch::is_x86_feature_detected!("fma")),
            ("f16c", std::arch::is_x86_feature_detected!("f16c")),
            ("avx512f", std::arch::is_x86_feature_detected!("avx512f")),
        ] {
            if on {
                f.push(name);
            }
        }
    }
    #[cfg(target_arch = "aarch64")]
    f.push("neon");
    f.into_iter().map(String::from).collect()
}

fn os_family() -> OsFamily {
    if cfg!(windows) {
        OsFamily::Windows
    } else if cfg!(target_os = "macos") {
        OsFamily::Macos
    } else if cfg!(target_os = "linux") {
        OsFamily::Linux
    } else {
        OsFamily::Other
    }
}

fn read_system(notes: &mut Vec<String>) -> (Os, Cpu, Memory) {
    use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
    let arch = std::env::consts::ARCH.to_string();
    let logical = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1);
    let os = Os {
        family: os_family(),
        name: System::long_os_version().or_else(|_| System::name()).unwrap_or_else(|_| std::env::consts::OS.to_string()),
        version: System::os_version().ok(),
        kernel: System::kernel_version().ok(),
        arch: arch.clone(),
    };
    let mut cpu = Cpu { brand: String::new(), vendor: String::new(), arch, physical_cores: System::physical_core_count().ok().map(|n| n as u32), logical_cores: logical, features: cpu_features() };
    let mut memory = Memory { total_bytes: 0, available_bytes: 0 };
    match System::new_with_specifics(RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing()).with_memory(MemoryRefreshKind::nothing().with_ram())) {
        Ok(sys) => {
            if let Some(c) = sys.cpus().first() {
                cpu.brand = c.brand().trim().to_string();
                cpu.vendor = c.vendor_id().trim().to_string();
            }
            if !sys.cpus().is_empty() {
                cpu.logical_cores = sys.cpus().len() as u32;
            }
            memory = Memory { total_bytes: sys.total_memory(), available_bytes: sys.available_memory() };
        }
        Err(e) => notes.push(format!("The processor and memory could not be read ({e}).")),
    }
    if cpu.brand.is_empty() {
        cpu.brand = "Unknown processor".into();
    }
    (os, cpu, memory)
}

fn read_volumes(notes: &mut Vec<String>) -> Vec<Volume> {
    use sysinfo::{DiskKind, Disks};
    let disks = match Disks::new_with_refreshed_list() {
        Ok(d) => d,
        Err(e) => {
            notes.push(format!("The disks could not be read ({e})."));
            return vec![];
        }
    };
    let mut out: Vec<Volume> = vec![];
    for d in disks.iter() {
        let mount = d.mount_point().to_string_lossy().to_string();
        if d.total_space() == 0 || out.iter().any(|v| v.mount == mount) {
            continue;
        }
        out.push(Volume {
            mount,
            total_bytes: d.total_space(),
            available_bytes: d.available_space(),
            kind: match d.kind() {
                DiskKind::SSD => "ssd",
                DiskKind::HDD => "hdd",
                _ => "unknown",
            }
            .into(),
            removable: d.is_removable(),
        });
    }
    out
}

/// Fold what `nvidia-smi` says into the adapters the system listed: its memory figures are device-wide and exact.
fn merge_nvidia(gpus: &mut Vec<Gpu>, smi: &[nvidia::SmiGpu]) {
    let mut free: Vec<usize> = gpus.iter().enumerate().filter(|(_, g)| g.vendor == GpuVendor::Nvidia).map(|(i, _)| i).collect();
    for s in smi {
        // the same card by name first (two different cards in one computer), else the next NVIDIA adapter
        let at = free.iter().position(|&i| gpus[i].name.eq_ignore_ascii_case(&s.name)).or(if free.is_empty() { None } else { Some(0) });
        match at {
            Some(k) => {
                let g = &mut gpus[free.remove(k)];
                g.name = s.name.clone();
                g.vram_total_bytes = Some(s.total_bytes);
                g.vram_free_bytes = Some(s.free_bytes);
                g.driver_version = Some(s.driver.clone());
                g.kind = GpuKind::Discrete;
                g.sources.push("nvidia-smi".into());
            }
            None => gpus.push(Gpu {
                name: s.name.clone(),
                vendor: GpuVendor::Nvidia,
                kind: GpuKind::Discrete,
                vram_total_bytes: Some(s.total_bytes),
                vram_free_bytes: Some(s.free_bytes),
                shared_bytes: None,
                driver_version: Some(s.driver.clone()),
                d3d12: None,
                sources: vec!["nvidia-smi".into()],
            }),
        }
    }
}

fn os_gpus(cpu: &Cpu, notes: &mut Vec<String>) -> Vec<Gpu> {
    let _ = cpu;
    #[cfg(windows)]
    {
        match windows::gpus() {
            Ok(g) => g,
            Err(e) => {
                notes.push(format!("Windows did not list the graphics adapters ({e})."));
                vec![]
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        linux::gpus(notes)
    }
    #[cfg(target_os = "macos")]
    {
        macos::gpus(cpu, notes)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        notes.push("Graphics adapters are not read on this system.".into());
        vec![]
    }
}

/// Read everything now (a few tenths of a second: `nvidia-smi` and opening Direct3D are the slow parts).
pub fn detect() -> HardwareReport {
    let mut notes = vec![];
    // the driver's tool is the slow part: it runs while everything else is read
    let smi = std::thread::spawn(|| if cfg!(target_os = "macos") { nvidia::Smi::default() } else { nvidia::query() });
    let (os, cpu, memory) = read_system(&mut notes);
    let mut gpus = os_gpus(&cpu, &mut notes);
    let forced_cpu = std::env::var("FIREVOICE_ACCELERATOR").is_ok_and(|v| v.eq_ignore_ascii_case("cpu"));
    let smi = smi.join().unwrap_or_default();
    merge_nvidia(&mut gpus, &smi.gpus);
    gpus.sort_by(|a, b| rank(b).cmp(&rank(a)));
    let mut acceleration = accel::acceleration(&os, &cpu, &gpus, &smi);
    if forced_cpu {
        acceleration.cuda = Backend { state: Availability::Unavailable, version: None, detail: "Turned off with FIREVOICE_ACCELERATOR=cpu.".into() };
        notes.push("FIREVOICE_ACCELERATOR=cpu is set: the graphics card is not used.".into());
    } else if std::env::var("FIREVOICE_ACCELERATOR").is_ok_and(|v| v.eq_ignore_ascii_case("cuda")) && !acceleration.cuda.is_available() {
        acceleration.cuda = Backend { state: Availability::Available, version: None, detail: "Forced on with FIREVOICE_ACCELERATOR=cuda.".into() };
    }
    if !acceleration.cuda.is_available() && !forced_cpu {
        if let Some(g) = gpus.iter().find(|g| g.vendor == GpuVendor::Nvidia) {
            notes.push(format!("{} was found, but its driver did not answer. Install the latest NVIDIA driver and restart the computer.", g.name));
        }
    }
    HardwareReport { schema: SCHEMA, os, cpu, memory, gpus, acceleration, volumes: read_volumes(&mut notes), notes }
}

/// The report, read at most once every `max_age` (status views ask often; a full read costs about 0.2 s).
pub fn cached(max_age: Duration) -> HardwareReport {
    static CACHE: OnceLock<Mutex<Option<(Instant, HardwareReport)>>> = OnceLock::new();
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, r)) = guard.as_ref() {
        if at.elapsed() < max_age {
            return r.clone();
        }
    }
    let r = detect();
    *guard = Some((Instant::now(), r.clone()));
    r
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn gpu(name: &str, vendor: GpuVendor, kind: GpuKind, total_gb: Option<f64>) -> Gpu {
        Gpu {
            name: name.into(),
            vendor,
            kind,
            vram_total_bytes: total_gb.map(|g| (g * GB as f64) as u64),
            vram_free_bytes: total_gb.map(|g| (g * GB as f64) as u64),
            shared_bytes: None,
            driver_version: None,
            d3d12: None,
            sources: vec![],
        }
    }

    pub fn backend(on: bool) -> Backend {
        Backend { state: if on { Availability::Available } else { Availability::Unavailable }, version: None, detail: String::new() }
    }

    /// A report for a made-up computer: tests of the profile and the recommendations start from this.
    pub fn report(family: OsFamily, arch: &str, cores: u32, ram_gb: f64, gpus: Vec<Gpu>) -> HardwareReport {
        let cuda = gpus.iter().any(|g| g.vendor == GpuVendor::Nvidia);
        HardwareReport {
            schema: SCHEMA,
            os: Os { family, name: "Test OS".into(), version: None, kernel: None, arch: arch.into() },
            cpu: Cpu { brand: "Test CPU".into(), vendor: String::new(), arch: arch.into(), physical_cores: Some(cores), logical_cores: cores * 2, features: vec![] },
            memory: Memory { total_bytes: (ram_gb * GB as f64) as u64, available_bytes: (ram_gb * 0.6 * GB as f64) as u64 },
            gpus,
            acceleration: Acceleration { cuda: backend(cuda), rocm: backend(false), metal: backend(family == OsFamily::Macos), vulkan: backend(false), directml: backend(false) },
            volumes: vec![],
            notes: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendors_are_told_apart_by_id_and_by_name() {
        assert_eq!(vendor_from_pci_id(0x10de), GpuVendor::Nvidia);
        assert_eq!(vendor_from_pci_id(0x1002), GpuVendor::Amd);
        assert_eq!(vendor_from_pci_id(0x8086), GpuVendor::Intel);
        assert_eq!(vendor_from_name("NVIDIA GeForce RTX 4060 Laptop GPU"), GpuVendor::Nvidia);
        assert_eq!(vendor_from_name("AMD Radeon RX 7800 XT"), GpuVendor::Amd);
        assert_eq!(vendor_from_name("Intel(R) Arc(TM) A770 Graphics"), GpuVendor::Intel);
        assert_eq!(vendor_from_name("Apple M2 Pro"), GpuVendor::Apple);
        assert_eq!(vendor_from_name("Matrox G200"), GpuVendor::Other);
    }

    #[test]
    fn integrated_and_discrete_are_told_apart() {
        assert_eq!(classify(GpuVendor::Nvidia, "NVIDIA GeForce GTX 1650", Some(4 * GB)), GpuKind::Discrete);
        assert_eq!(classify(GpuVendor::Intel, "Intel(R) UHD Graphics 770", Some(128 << 20)), GpuKind::Integrated);
        assert_eq!(classify(GpuVendor::Intel, "Intel(R) Arc(TM) A770 Graphics", Some(16 * GB)), GpuKind::Discrete);
        // the Arc graphics inside a Core Ultra processor has no memory of its own
        assert_eq!(classify(GpuVendor::Intel, "Intel(R) Arc(TM) Graphics", Some(128 << 20)), GpuKind::Integrated);
        assert_eq!(classify(GpuVendor::Amd, "AMD Radeon RX 7800 XT", Some(16 * GB)), GpuKind::Discrete);
        assert_eq!(classify(GpuVendor::Amd, "AMD Radeon(TM) Graphics", Some(512 << 20)), GpuKind::Integrated);
        assert_eq!(classify(GpuVendor::Amd, "AMD Radeon Graphics", None), GpuKind::Integrated);
        assert_eq!(classify(GpuVendor::Amd, "AMD Radeon RX 6600", None), GpuKind::Unknown);
        assert_eq!(classify(GpuVendor::Microsoft, "Microsoft Basic Render Driver", Some(0)), GpuKind::Virtual);
        assert_eq!(classify(GpuVendor::Other, "VMware SVGA 3D", Some(GB)), GpuKind::Virtual);
        assert_eq!(classify(GpuVendor::Apple, "Apple M3", None), GpuKind::Unified);
    }

    #[test]
    fn nvidia_smi_figures_replace_the_systems_own() {
        let mut gpus = vec![
            testing::gpu("Intel(R) UHD Graphics", GpuVendor::Intel, GpuKind::Integrated, Some(0.1)),
            testing::gpu("NVIDIA GeForce RTX 4060", GpuVendor::Nvidia, GpuKind::Discrete, Some(7.8)),
        ];
        let smi = [nvidia::SmiGpu { index: 0, name: "NVIDIA GeForce RTX 4060".into(), driver: "560.94".into(), total_bytes: 8188 << 20, free_bytes: 7000 << 20 }];
        merge_nvidia(&mut gpus, &smi);
        assert_eq!(gpus.len(), 2);
        assert_eq!(gpus[1].vram_total_bytes, Some(8188 << 20));
        assert_eq!(gpus[1].vram_free_bytes, Some(7000 << 20));
        assert_eq!(gpus[1].driver_version.as_deref(), Some("560.94"));
        assert!(gpus[1].sources.contains(&"nvidia-smi".to_string()));
    }

    #[test]
    fn a_card_only_nvidia_smi_knows_is_added() {
        let mut gpus = vec![];
        let smi = [nvidia::SmiGpu { index: 0, name: "Tesla T4".into(), driver: "550.54".into(), total_bytes: 15360 << 20, free_bytes: 15000 << 20 }];
        merge_nvidia(&mut gpus, &smi);
        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].vendor, GpuVendor::Nvidia);
    }

    #[test]
    fn the_most_capable_adapter_comes_first() {
        let mut gpus = vec![
            testing::gpu("Microsoft Basic Render Driver", GpuVendor::Microsoft, GpuKind::Virtual, Some(0.0)),
            testing::gpu("Intel UHD", GpuVendor::Intel, GpuKind::Integrated, Some(0.1)),
            testing::gpu("RTX 3060", GpuVendor::Nvidia, GpuKind::Discrete, Some(12.0)),
            testing::gpu("RTX 4090", GpuVendor::Nvidia, GpuKind::Discrete, Some(24.0)),
        ];
        gpus.sort_by(|a, b| rank(b).cmp(&rank(a)));
        let names: Vec<&str> = gpus.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["RTX 4090", "RTX 3060", "Intel UHD", "Microsoft Basic Render Driver"]);
    }

    #[test]
    fn free_space_is_read_from_the_volume_that_holds_the_path() {
        let v = |m: &str, free: u64| Volume { mount: m.into(), total_bytes: 100, available_bytes: free, kind: "ssd".into(), removable: false };
        if cfg!(windows) {
            let vols = [v("C:\\", 1), v("D:\\", 2)];
            assert_eq!(volume_for(&vols, Path::new("d:\\models\\x")).map(|v| v.available_bytes), Some(2));
            assert_eq!(volume_for(&vols, Path::new("C:\\Users\\me")).map(|v| v.available_bytes), Some(1));
            assert!(volume_for(&vols, Path::new("E:\\x")).is_none());
        } else {
            let vols = [v("/", 1), v("/home", 2), v("/home/me/big", 3)];
            assert_eq!(volume_for(&vols, Path::new("/home/me/big/models")).map(|v| v.available_bytes), Some(3));
            assert_eq!(volume_for(&vols, Path::new("/home/you")).map(|v| v.available_bytes), Some(2));
            assert_eq!(volume_for(&vols, Path::new("/var/lib")).map(|v| v.available_bytes), Some(1));
            // "/homework" is not inside "/home"
            assert_eq!(volume_for(&vols, Path::new("/homework")).map(|v| v.available_bytes), Some(1));
        }
    }

    #[test]
    fn detection_never_fails_and_describes_this_computer() {
        let r = detect();
        assert_eq!(r.schema, SCHEMA);
        assert!(r.cpu.logical_cores >= 1);
        assert!(r.memory.total_bytes > 0, "{r:?}");
        assert!(r.memory.available_bytes <= r.memory.total_bytes);
        // it survives a round trip to the UI and back
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<HardwareReport>(&json).unwrap(), r);
    }
}
