//! The shell's own settings, in `<app config>/shell.json`: versioned, validated and written atomically through
//! `firevoice_core::config`. The UI's own preferences stay in the window, and the API server keeps its settings in the
//! data folder. This file holds what the native side acts on before or without the window: starting with the
//! computer, and the performance mode the engines are started with.
//!
//! Version 1 is the first. It brings over `autostart.json` (FireVoice 2.0.x), which is left in place so an older
//! FireVoice still finds it.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use firevoice_core::config::{Settings, Store};
use firevoice_core::profile::{self, CustomLimits, EngineSupport, Mode, Profile};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

pub const FILE: &str = "shell.json";

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[ts(export)]
#[serde(default)]
pub struct ShellSettings {
    /// Start FireVoice in the tray when the user signs in.
    pub start_at_login: bool,
    pub performance: Performance,
}

impl Default for ShellSettings {
    fn default() -> Self {
        ShellSettings { start_at_login: true, performance: Performance::default() }
    }
}

/// How hard FireVoice may use this computer (see `firevoice_core::profile`).
#[derive(Serialize, Deserialize, TS, Clone, Debug, Default, PartialEq)]
#[ts(export)]
#[serde(default)]
pub struct Performance {
    pub mode: Mode,
    /// Used in `custom` mode only. Kept when another mode is chosen, so switching back finds them.
    pub custom: CustomLimits,
}

impl Settings for ShellSettings {
    const VERSION: u32 = 1;

    fn migrate(from: u32, mut doc: Map<String, Value>, dir: &Path) -> Map<String, Value> {
        if from == 0 {
            // FireVoice 2.0.x kept the startup choice alone, as {"enabled": bool} (no value: on)
            let old = std::fs::read_to_string(dir.join("autostart.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
            if let Some(on) = old.as_ref().and_then(|v| v.get("enabled")).and_then(Value::as_bool) {
                doc.insert("start_at_login".into(), Value::from(on));
            }
        }
        doc
    }

    fn validate(&mut self) -> Vec<String> {
        let mut fixed = vec![];
        let c = &mut self.performance.custom;
        // zero means nothing: back to the automatic value (the profile clamps the rest to the hardware)
        if c.cpu_threads == Some(0) {
            c.cpu_threads = None;
            fixed.push("custom processor threads was 0; the automatic value is used".into());
        }
        if c.parallel_workers == Some(0) {
            c.parallel_workers = None;
            fixed.push("custom engine copies was 0; the automatic value is used".into());
        }
        if c.vram_budget_bytes == Some(0) {
            c.vram_budget_bytes = None;
            fixed.push("custom graphics memory was 0; the automatic value is used".into());
        }
        fixed
    }
}

pub struct Shell(Mutex<Store<ShellSettings>>);

impl Shell {
    pub fn lock(&self) -> MutexGuard<'_, Store<ShellSettings>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Read the file (migrating or repairing it) and make it available to every command. Called first in setup, and by
/// the first reader if that comes sooner: the window is created before setup runs, and a page that loads fast (a warm
/// cache) can ask for these settings already.
pub fn load(app: &AppHandle) {
    static LOADING: Mutex<()> = Mutex::new(());
    let _one = LOADING.lock().unwrap_or_else(|e| e.into_inner());
    if app.try_state::<Shell>().is_some() {
        return;
    }
    let dir = app.path().app_config_dir().unwrap_or_else(|_| std::env::temp_dir().join("FireVoice"));
    let (store, report) = Store::<ShellSettings>::load(dir.join(FILE));
    for n in &report.notes {
        log::info!("settings: {n}");
    }
    app.manage(Shell(Mutex::new(store)));
}

fn shell(app: &AppHandle) -> tauri::State<'_, Shell> {
    if app.try_state::<Shell>().is_none() {
        load(app);
    }
    app.state::<Shell>()
}

pub fn get(app: &AppHandle) -> ShellSettings {
    shell(app).lock().get().clone()
}

/// Change the settings and write them. The error is for the log or the window: the value is changed for this run
/// either way.
pub fn update(app: &AppHandle, f: impl FnOnce(&mut ShellSettings)) -> Result<(), String> {
    let shell = shell(app);
    let mut store = shell.lock();
    let fixed = store.update(f).map_err(|e| format!("FireVoice could not save its settings to {} ({e}).", store.path().display()))?;
    for n in fixed {
        log::info!("settings: {n}");
    }
    Ok(())
}

/// The profile for the saved performance mode on this hardware (the report is the shared cached one).
pub fn profile(app: &AppHandle) -> Profile {
    let p = get(app).performance;
    profile::build(&crate::system::report(), &EngineSupport::CURRENT, p.mode, Some(&p.custom))
}

#[cfg(test)]
mod tests {
    use super::*;
    use firevoice_core::config::Store;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("fv-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_startup_choice_of_2_0_comes_over() {
        let d = dir("migrate");
        std::fs::write(d.join("autostart.json"), r#"{"enabled":false}"#).unwrap();
        let (s, r) = Store::<ShellSettings>::load(d.join(FILE));
        assert!(!s.get().start_at_login);
        assert_eq!(s.get().performance.mode, Mode::Auto);
        assert_eq!(r.found_version, 0);
        let written: Value = serde_json::from_str(&std::fs::read_to_string(d.join(FILE)).unwrap()).unwrap();
        assert_eq!(written["version"], 1);
        assert_eq!(written["start_at_login"], false);
        assert_eq!(written["performance"]["mode"], "auto");
    }

    #[test]
    fn a_first_start_without_any_file_is_on_and_automatic() {
        let d = dir("fresh");
        let (s, _) = Store::<ShellSettings>::load(d.join(FILE));
        assert_eq!(s.get(), &ShellSettings::default());
        assert!(s.get().start_at_login);
    }

    #[test]
    fn zero_limits_go_back_to_automatic() {
        let d = dir("zero");
        std::fs::write(d.join(FILE), r#"{"version":1,"performance":{"mode":"custom","custom":{"cpu_threads":0,"parallel_workers":2}}}"#).unwrap();
        let (s, r) = Store::<ShellSettings>::load(d.join(FILE));
        assert_eq!(s.get().performance.custom.cpu_threads, None);
        assert_eq!(s.get().performance.custom.parallel_workers, Some(2));
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn an_unknown_mode_keeps_the_rest() {
        let d = dir("unknown");
        std::fs::write(d.join(FILE), r#"{"version":1,"start_at_login":false,"performance":{"mode":"turbo"}}"#).unwrap();
        let (s, _) = Store::<ShellSettings>::load(d.join(FILE));
        assert!(!s.get().start_at_login);
        assert_eq!(s.get().performance.mode, Mode::Auto);
    }
}
