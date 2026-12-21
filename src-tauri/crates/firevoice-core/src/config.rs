//! Settings files that survive crashes, upgrades and downgrades.
//!
//! A settings file is one JSON object with a `version` field next to the settings themselves. Loading it:
//!
//! * a missing file gives the defaults (and whatever [`Settings::migrate`] can bring over from older files);
//! * an older version is migrated step by step, then written back;
//! * a newer version (a later FireVoice wrote it, then an older one was installed) is read as far as this version
//!   understands it and never written, so going back to the newer FireVoice finds its settings intact;
//! * a file that is not valid JSON is moved aside as `<name>.broken-<unix time>` and the defaults are used, so one bad
//!   write cannot keep the app from starting and nothing is silently lost;
//! * every value is then checked by [`Settings::validate`], which repairs what is out of range.
//!
//! Writes are atomic: the new content goes to a temporary file in the same folder, is flushed to the disk, and then
//! replaces the old file in one rename. A crash at any moment leaves either the old file or the new one.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

/// A kind of settings file.
pub trait Settings: Serialize + DeserializeOwned + Default {
    /// The version this build writes. Raise it, and add a step to `migrate`, when a field changes meaning or moves.
    const VERSION: u32;

    /// Bring `doc` from `from` to `from + 1`. `from == 0` means there was no file yet: the place to read the files
    /// older versions of FireVoice kept (`doc` is then an empty object). The default changes nothing.
    fn migrate(_from: u32, doc: Map<String, Value>, _dir: &Path) -> Map<String, Value> {
        doc
    }

    /// Repair values that are out of range; returns a sentence for each repair (for the log).
    fn validate(&mut self) -> Vec<String> {
        vec![]
    }
}

/// What loading found, besides the settings.
#[derive(Debug, Default, PartialEq)]
pub struct LoadReport {
    /// A newer FireVoice wrote the file: it is read, never written.
    pub read_only: bool,
    /// The version found on disk (0: there was no file).
    pub found_version: u32,
    /// Changes worth a line in the log: migrations, repairs, a damaged file moved aside.
    pub notes: Vec<String>,
}

/// A settings file and its current value.
#[derive(Debug)]
pub struct Store<T: Settings> {
    path: PathBuf,
    value: T,
    read_only: bool,
}

impl<T: Settings> Store<T> {
    /// Read `path` (see the module documentation for every case). Writes back only when something changed and the
    /// file is not from a newer version.
    pub fn load(path: impl Into<PathBuf>) -> (Self, LoadReport) {
        let path = path.into();
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut report = LoadReport::default();

        let mut doc = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(m)) => Some(m),
                Ok(_) | Err(_) => {
                    let aside = path.with_file_name(format!("{}.broken-{}", file_name(&path), unix_now()));
                    match fs::rename(&path, &aside) {
                        Ok(()) => report.notes.push(format!("{} could not be read; it was kept as {} and the defaults are used", file_name(&path), file_name(&aside))),
                        Err(e) => report.notes.push(format!("{} could not be read, nor moved aside ({e}); the defaults are used", file_name(&path))),
                    }
                    None
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                // unreadable for another reason (permissions): use the defaults, and do not overwrite what is there
                report.notes.push(format!("{} could not be opened ({e}); the defaults are used for now", file_name(&path)));
                report.read_only = true;
                None
            }
        };

        let mut changed = false;
        let mut found = 0;
        if let Some(m) = doc.as_mut() {
            found = m.get("version").and_then(Value::as_u64).map(|v| v.min(u32::MAX as u64) as u32).unwrap_or(1);
        }
        report.found_version = found;
        if found > T::VERSION {
            report.read_only = true;
            report.notes.push(format!("{} was written by a newer FireVoice (settings version {found}); it is read, and left as it is", file_name(&path)));
        }
        let mut m = doc.unwrap_or_default();
        let mut v = found;
        while v < T::VERSION {
            m = T::migrate(v, m, &dir);
            v += 1;
            changed = true;
        }
        if found > 0 && found < T::VERSION {
            report.notes.push(format!("{} moved from settings version {found} to {}", file_name(&path), T::VERSION));
        }
        m.remove("version");

        let mut value: T = match serde_json::from_value(Value::Object(m.clone())) {
            Ok(t) => t,
            Err(e) => {
                // a field this version cannot read (a wrong type): keep every other field rather than lose them all
                report.notes.push(format!("{}: {e}; the fields that could not be read use their defaults", file_name(&path)));
                changed = true;
                field_by_field(m)
            }
        };
        let repairs = value.validate();
        if !repairs.is_empty() {
            changed = true;
            report.notes.extend(repairs);
        }

        let store = Store { path, value, read_only: report.read_only };
        if changed && !store.read_only {
            if let Err(e) = store.write() {
                report.notes.push(format!("{} could not be written ({e})", file_name(&store.path)));
            }
        }
        (store, report)
    }

    pub fn get(&self) -> &T {
        &self.value
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A newer FireVoice's file: changes stay in memory for this run.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// Change the settings, check them, and write the file (unless it belongs to a newer FireVoice).
    pub fn update(&mut self, f: impl FnOnce(&mut T)) -> io::Result<Vec<String>> {
        f(&mut self.value);
        let repairs = self.value.validate();
        if !self.read_only {
            self.write()?;
        }
        Ok(repairs)
    }

    fn write(&self) -> io::Result<()> {
        let mut doc = match serde_json::to_value(&self.value).map_err(io::Error::other)? {
            Value::Object(m) => m,
            _ => return Err(io::Error::other("settings must be a JSON object")),
        };
        let mut out = Map::new();
        out.insert("version".into(), Value::from(T::VERSION));
        out.append(&mut doc);
        let text = serde_json::to_string_pretty(&Value::Object(out)).map_err(io::Error::other)?;
        write_atomic(&self.path, text.as_bytes())
    }
}

/// When a whole document does not deserialize, take each field that does on its own over the default value.
fn field_by_field<T: Settings>(m: Map<String, Value>) -> T {
    let mut base = match serde_json::to_value(T::default()) {
        Ok(Value::Object(b)) => b,
        _ => return T::default(),
    };
    for (k, v) in m {
        if !base.contains_key(&k) {
            continue;
        }
        let mut trial = base.clone();
        trial.insert(k.clone(), v.clone());
        if serde_json::from_value::<T>(Value::Object(trial)).is_ok() {
            base.insert(k, v);
        }
    }
    serde_json::from_value(Value::Object(base)).unwrap_or_default()
}

/// Replace `path` with `bytes` so that a crash leaves the old content or the new, never a mix.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_as(path, bytes, false)
}

/// [`write_atomic`] for a file holding a secret: on Unix it is readable by this user only (mode 600) from the moment it
/// exists. On Windows the file lives in the user's own profile folders, which other users cannot read.
pub fn write_atomic_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_as(path, bytes, true)
}

fn write_atomic_as(path: &Path, bytes: &[u8], private: bool) -> io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.{}.tmp", file_name(path), std::process::id()));
    let result = (|| {
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(if private { 0o600 } else { 0o644 });
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        // the rename itself reaches the disk once the folder is flushed (not possible, nor needed, on Windows)
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
    #[serde(default)]
    struct Prefs {
        start_at_login: bool,
        threads: u32,
        name: String,
    }

    impl Default for Prefs {
        fn default() -> Self {
            Prefs { start_at_login: true, threads: 4, name: "x".into() }
        }
    }

    impl Settings for Prefs {
        const VERSION: u32 = 2;
        fn migrate(from: u32, mut doc: Map<String, Value>, dir: &Path) -> Map<String, Value> {
            match from {
                // before this file: the choice lived in legacy.json as {"enabled": bool}
                0 => {
                    if let Some(on) = fs::read_to_string(dir.join("legacy.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["enabled"].as_bool()) {
                        doc.insert("start_at_login".into(), Value::from(on));
                    }
                }
                // version 1 called it "autostart"
                1 => {
                    if let Some(v) = doc.remove("autostart") {
                        doc.insert("start_at_login".into(), v);
                    }
                }
                _ => {}
            }
            doc
        }
        fn validate(&mut self) -> Vec<String> {
            if self.threads == 0 || self.threads > 256 {
                self.threads = 4;
                return vec!["threads was out of range and is back to 4".into()];
            }
            vec![]
        }
    }

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("fv-config-{}-{}", std::process::id(), unix_now_nanos()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn unix_now_nanos() -> u128 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    }

    fn read(p: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn a_missing_file_gives_defaults_and_is_written_with_its_version() {
        let d = dir();
        let p = d.join("settings.json");
        let (s, r) = Store::<Prefs>::load(&p);
        assert_eq!(s.get(), &Prefs::default());
        assert_eq!(r.found_version, 0);
        assert_eq!(read(&p)["version"], 2);
    }

    #[test]
    fn a_first_run_brings_over_the_old_file() {
        let d = dir();
        fs::write(d.join("legacy.json"), r#"{"enabled": false}"#).unwrap();
        let (s, _) = Store::<Prefs>::load(d.join("settings.json"));
        assert!(!s.get().start_at_login);
        // the old file is left where it was: an older FireVoice still finds it
        assert!(d.join("legacy.json").exists());
    }

    #[test]
    fn an_older_version_is_migrated_and_written_back() {
        let d = dir();
        let p = d.join("settings.json");
        fs::write(&p, r#"{"version": 1, "autostart": false, "threads": 6}"#).unwrap();
        let (s, r) = Store::<Prefs>::load(&p);
        assert_eq!(s.get(), &Prefs { start_at_login: false, threads: 6, name: "x".into() });
        assert!(r.notes.iter().any(|n| n.contains("from settings version 1 to 2")));
        let v = read(&p);
        assert_eq!(v["version"], 2);
        assert_eq!(v["start_at_login"], false);
        assert!(v.get("autostart").is_none());
    }

    #[test]
    fn a_newer_version_is_read_but_never_written() {
        let d = dir();
        let p = d.join("settings.json");
        let newer = r#"{"version": 9, "threads": 8, "from_the_future": [1, 2]}"#;
        fs::write(&p, newer).unwrap();
        let (mut s, r) = Store::<Prefs>::load(&p);
        assert!(r.read_only && s.read_only());
        assert_eq!(s.get().threads, 8);
        s.update(|p| p.threads = 3).unwrap();
        assert_eq!(s.get().threads, 3);
        assert_eq!(fs::read_to_string(&p).unwrap(), newer);
    }

    #[test]
    fn a_damaged_file_is_kept_aside_and_the_defaults_are_used() {
        let d = dir();
        let p = d.join("settings.json");
        fs::write(&p, "{\"version\": 2, \"threads\": 6,").unwrap();
        let (s, r) = Store::<Prefs>::load(&p);
        assert_eq!(s.get(), &Prefs::default());
        assert!(r.notes[0].contains("kept as settings.json.broken-"));
        let aside: Vec<_> = fs::read_dir(&d).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("settings.json.broken-")).collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(fs::read_to_string(aside[0].path()).unwrap(), "{\"version\": 2, \"threads\": 6,");
        assert_eq!(read(&p)["version"], 2);
    }

    #[test]
    fn one_unreadable_field_does_not_cost_the_others() {
        let d = dir();
        let p = d.join("settings.json");
        fs::write(&p, r#"{"version": 2, "start_at_login": false, "threads": "lots", "name": "kept"}"#).unwrap();
        let (s, _) = Store::<Prefs>::load(&p);
        assert_eq!(s.get(), &Prefs { start_at_login: false, threads: 4, name: "kept".into() });
    }

    #[test]
    fn values_out_of_range_are_repaired() {
        let d = dir();
        let p = d.join("settings.json");
        fs::write(&p, r#"{"version": 2, "threads": 0}"#).unwrap();
        let (mut s, r) = Store::<Prefs>::load(&p);
        assert_eq!(s.get().threads, 4);
        assert!(r.notes.iter().any(|n| n.contains("out of range")));
        let fixed = s.update(|p| p.threads = 1000).unwrap();
        assert_eq!(fixed.len(), 1);
        assert_eq!(read(&p)["threads"], 4);
    }

    #[test]
    fn updates_replace_the_file_and_leave_no_temporary_files() {
        let d = dir();
        let p = d.join("settings.json");
        let (mut s, _) = Store::<Prefs>::load(&p);
        for i in 1..=20 {
            s.update(|p| p.threads = i).unwrap();
        }
        assert_eq!(read(&p)["threads"], 20);
        let names: Vec<String> = fs::read_dir(&d).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["settings.json".to_string()]);
    }

    #[test]
    fn a_private_file_replaces_the_old_one() {
        let d = dir();
        let p = d.join("secret.json");
        fs::write(&p, "old").unwrap();
        write_atomic_private(&p, b"new").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_crash_before_the_rename_leaves_the_old_file() {
        // what a crash between writing the temporary file and renaming it leaves: the old file, and a stray temporary
        let d = dir();
        let p = d.join("settings.json");
        fs::write(&p, r#"{"version": 2, "threads": 6}"#).unwrap();
        fs::write(d.join(".settings.json.1234.tmp"), r#"{"version": 2, "thr"#).unwrap();
        let (s, _) = Store::<Prefs>::load(&p);
        assert_eq!(s.get().threads, 6);
    }
}
