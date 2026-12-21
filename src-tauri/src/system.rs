//! This computer, for the UI: the hardware report and the performance profile from `firevoice-core`, read natively so
//! they are there from the first second (before the Python runtime exists) and with the window hidden.

use std::time::Duration;

use firevoice_core::hardware::{self, HardwareReport};
use firevoice_core::profile::{self, CustomLimits, EngineSupport, Mode, Profile};
use serde::Serialize;
use ts_rs::TS;

use tauri::AppHandle;

use crate::error::CommandResult;
use crate::settings::Performance;

/// How long a report is reused. Free memory moves all the time, but nothing here decides on it to the second.
const FRESH: Duration = Duration::from_secs(20);

#[derive(Serialize, TS, Clone, Debug)]
#[ts(export)]
pub struct SystemOverview {
    hardware: HardwareReport,
    profile: Profile,
    /// The performance mode that is saved (what the engines get at their next start).
    saved: Performance,
}

/// The report every part of the shell shares (the runtime's torch build is chosen from it too).
pub fn report() -> HardwareReport {
    hardware::cached(FRESH)
}

/// Read the hardware once in the background at start, so the first screen that asks has it, and leave a line in the app
/// log that explains later behaviour ("why did it install the CPU build?").
pub fn warm() {
    let spawned = std::thread::Builder::new().name("firevoice-hardware".into()).spawn(|| {
        let hw = report();
        let p = profile::build(&hw, &EngineSupport::CURRENT, Mode::Auto, None);
        let gpus: Vec<String> = hw.gpus.iter().map(|g| format!("{} ({:?}, {})", g.name, g.kind, g.vram_total_bytes.map(profile::gb).unwrap_or_else(|| "memory unknown".into()))).collect();
        log::info!(
            "hardware: {} | {} cores | {} RAM | GPUs: [{}] | cuda {:?}, metal {:?}, vulkan {:?}, directml {:?} | profile {:?} on {:?}",
            hw.cpu.brand,
            hw.cpu.physical_cores.unwrap_or(hw.cpu.logical_cores),
            profile::gb(hw.memory.total_bytes),
            gpus.join(", "),
            hw.acceleration.cuda.state,
            hw.acceleration.metal.state,
            hw.acceleration.vulkan.state,
            hw.acceleration.directml.state,
            p.tier,
            p.device
        );
        for n in hw.notes.iter().chain(p.warnings.iter()) {
            log::warn!("hardware: {n}");
        }
    });
    if let Err(e) = spawned {
        log::warn!("could not read the hardware in the background: {e}");
    }
}

/// What this computer is and how FireVoice will use it. `refresh` reads the hardware again now (the free memory
/// figures). `mode` and `custom` preview another performance mode without saving it; left out, the saved one is used.
#[tauri::command]
pub async fn system_overview(app: AppHandle, refresh: Option<bool>, mode: Option<Mode>, custom: Option<CustomLimits>) -> CommandResult<SystemOverview> {
    let saved = crate::settings::get(&app).performance;
    let mode = mode.unwrap_or(saved.mode);
    let custom = custom.unwrap_or_else(|| saved.custom.clone());
    overview(refresh.unwrap_or(false), mode, custom, saved).await
}

/// Save the performance mode (and, for `custom`, the limits). The engines get it the next time the voice engine
/// starts: `BackendInfo.engine_limits` says what the running one has.
#[tauri::command]
pub async fn performance_set(app: AppHandle, mode: Mode, custom: Option<CustomLimits>) -> CommandResult<SystemOverview> {
    crate::settings::update(&app, |s| {
        s.performance.mode = mode;
        if let Some(c) = custom {
            s.performance.custom = c;
        }
    })?;
    let saved = crate::settings::get(&app).performance;
    log::info!("performance mode: {:?}", saved.mode);
    overview(false, saved.mode, saved.custom.clone(), saved).await
}

async fn overview(refresh: bool, mode: Mode, custom: CustomLimits, saved: Performance) -> CommandResult<SystemOverview> {
    tauri::async_runtime::spawn_blocking(move || {
        let hardware = if refresh { hardware::cached(Duration::ZERO) } else { report() };
        let profile = profile::build(&hardware, &EngineSupport::CURRENT, mode, Some(&custom));
        SystemOverview { hardware, profile, saved }
    })
    .await
    .map_err(|e| format!("FireVoice could not read this computer's hardware ({e}).").into())
}
