//! ASUS Light — local keyboard and Slash Lighting control for the GA403WP.
//!
//! The Node.js original ran a localhost HTTP server in front of `node-hid`.
//! This build keeps the same protocol and UI but exposes it as a Tauri desktop
//! app: the webview calls two commands, `read_state` and `apply`.

pub mod protocol;

mod hid;

use protocol::{Controller, Fault, HidBackend, KeyboardSettings, Settings, SlashSettings, Target};
use serde::Serialize;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::Manager;

const EVENT_LIMIT: usize = 20;
const LOAD_WARNING: &str =
    "Saved settings could not be read; defaults loaded without applying to hardware.";
const SAVE_WARNING: &str = "Lighting applied, but settings could not be saved to disk.";
const SESSION_TOKEN: &str = "desktop";

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub target: String,
    pub status: String,
    pub message: String,
    pub time: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedAt {
    pub keyboard: Option<String>,
    pub slash: Option<String>,
}

impl AppliedAt {
    fn set(&mut self, target: Target, time: String) {
        match target {
            Target::Keyboard => self.keyboard = Some(time),
            Target::Slash => self.slash = Some(time),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDto {
    pub keyboard: bool,
    pub slash: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateDto {
    pub settings: Settings,
    pub device: DeviceDto,
    pub applied_at: AppliedAt,
    pub events: Vec<Event>,
    pub warning: Option<String>,
    pub token: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyDto {
    pub settings: serde_json::Value,
    pub applied_at: String,
    pub warning: Option<String>,
}

struct Inner {
    settings: Settings,
    warning: Option<String>,
    applied_at: AppliedAt,
    events: VecDeque<Event>,
}

impl Inner {
    fn record(&mut self, target: Target, status: &str, message: &str) {
        self.events.push_front(Event {
            target: target.as_str().to_string(),
            status: status.to_string(),
            message: message.to_string(),
            time: now(),
        });
        self.events.truncate(EVENT_LIMIT);
    }
}

pub struct AppState {
    data_dir: PathBuf,
    backend: Box<dyn HidBackend>,
    /// One lock for hardware operations and settings, so every HID command is
    /// serialized exactly like the original single-threaded queue.
    inner: Mutex<Inner>,
}

impl AppState {
    pub fn new(data_dir: PathBuf, backend: Box<dyn HidBackend>) -> Self {
        let (settings, warning) = load_settings(&data_dir);
        Self {
            data_dir,
            backend,
            inner: Mutex::new(Inner {
                settings,
                warning,
                applied_at: AppliedAt::default(),
                events: VecDeque::new(),
            }),
        }
    }

    /// Current settings, interface availability and the last 20 operations.
    /// Enumeration does not open or write to the hardware.
    pub fn snapshot(&self) -> StateDto {
        let inner = self.lock();
        let device = match Controller::new(&*self.backend).inspect() {
            Ok(status) => DeviceDto {
                keyboard: status.keyboard,
                slash: status.slash,
                error: None,
            },
            Err(fault) => DeviceDto {
                keyboard: false,
                slash: false,
                error: Some(fault.to_string()),
            },
        };
        StateDto {
            settings: inner.settings.clone(),
            device,
            applied_at: inner.applied_at.clone(),
            events: inner.events.iter().cloned().collect(),
            warning: inner.warning.clone(),
            token: SESSION_TOKEN.to_string(),
        }
    }

    /// Validates the request, then applies it while holding the device lock.
    /// The validated settings are only persisted after the device accepted
    /// every report.
    pub fn apply(&self, target: &str, input: serde_json::Value) -> Result<ApplyDto, Fault> {
        let target = Target::parse(target)?;
        enum Parsed {
            Keyboard(KeyboardSettings),
            Slash(SlashSettings),
        }
        let parsed = match target {
            Target::Keyboard => {
                let settings: KeyboardSettings = serde_json::from_value(input)
                    .map_err(|error| Fault::Invalid(error.to_string()))?;
                settings.validate()?;
                Parsed::Keyboard(settings)
            }
            Target::Slash => {
                let settings: SlashSettings = serde_json::from_value(input)
                    .map_err(|error| Fault::Invalid(error.to_string()))?;
                settings.validate()?;
                Parsed::Slash(settings)
            }
        };

        let mut inner = self.lock();
        let controller = Controller::new(&*self.backend);
        let outcome = match &parsed {
            Parsed::Keyboard(settings) => controller.apply_keyboard(settings),
            Parsed::Slash(settings) => controller.apply_slash(settings),
        };
        if let Err(fault) = outcome {
            inner.record(target, "error", &fault.to_string());
            return Err(fault);
        }

        let time = now();
        match parsed {
            Parsed::Keyboard(settings) => inner.settings.keyboard = settings,
            Parsed::Slash(settings) => inner.settings.slash = settings,
        }
        inner.applied_at.set(target, time.clone());
        inner.record(target, "success", "Applied");

        let warning = match save_settings(&self.data_dir, &inner.settings) {
            Ok(()) => {
                inner.warning = None;
                None
            }
            Err(_) => {
                inner.warning = Some(SAVE_WARNING.to_string());
                Some(SAVE_WARNING.to_string())
            }
        };
        let settings = serde_json::to_value(&inner.settings).unwrap_or(serde_json::Value::Null);
        Ok(ApplyDto {
            settings,
            applied_at: time,
            warning,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A poisoned lock only means an earlier panic; the state itself is
        // still consistent enough to keep serving requests.
        self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }
}

fn load_settings(data_dir: &Path) -> (Settings, Option<String>) {
    let path = data_dir.join("settings.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (Settings::default(), None)
        }
        Err(_) => return (Settings::default(), Some(LOAD_WARNING.to_string())),
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(settings)
            if settings.keyboard.validate().is_ok() && settings.slash.validate().is_ok() =>
        {
            (settings, None)
        }
        _ => (Settings::default(), Some(LOAD_WARNING.to_string())),
    }
}

fn save_settings(data_dir: &Path, settings: &Settings) -> std::io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let temporary = data_dir.join("settings.json.tmp");
    let mut body = serde_json::to_string_pretty(settings).unwrap_or_else(|_| "{}".to_string());
    body.push('\n');
    fs::write(&temporary, body)?;
    fs::rename(&temporary, data_dir.join("settings.json"))
}

#[tauri::command]
async fn read_state(app: tauri::AppHandle) -> Result<StateDto, String> {
    let state = app.state::<Arc<AppState>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.snapshot())
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn apply(
    app: tauri::AppHandle,
    target: String,
    settings: serde_json::Value,
) -> Result<ApplyDto, String> {
    let state = app.state::<Arc<AppState>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.apply(&target, settings))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|fault| fault.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            app.manage(Arc::new(AppState::new(data_dir, hid::platform_backend())));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![read_state, apply])
        .run(tauri::generate_context!())
        .expect("error while running ASUS Light");
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{DeviceEntry, HidHandle};
    use std::ffi::CStr;

    struct NoDevices;

    impl HidBackend for NoDevices {
        fn devices(&self) -> Result<Vec<DeviceEntry>, Fault> {
            Ok(Vec::new())
        }

        fn open(&self, _path: &CStr) -> Result<Box<dyn HidHandle>, Fault> {
            Err(Fault::InterfaceMissing)
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("asus-light-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn state(name: &str) -> (AppState, PathBuf) {
        let dir = temp_dir(name);
        (AppState::new(dir.clone(), Box::new(NoDevices)), dir)
    }

    #[test]
    fn fresh_state_uses_defaults_without_warning() {
        let (state, _dir) = state("defaults");
        let snapshot = state.snapshot();
        assert_eq!(snapshot.settings, Settings::default());
        assert!(snapshot.warning.is_none());
        assert!(!snapshot.device.keyboard);
        assert!(!snapshot.token.is_empty());
        assert!(snapshot.events.is_empty());
    }

    #[test]
    fn corrupt_settings_fall_back_to_defaults_with_a_warning() {
        let dir = temp_dir("corrupt");
        fs::write(dir.join("settings.json"), "{not json").unwrap();
        let state = AppState::new(dir, Box::new(NoDevices));
        let snapshot = state.snapshot();
        assert_eq!(snapshot.settings, Settings::default());
        assert_eq!(snapshot.warning.as_deref(), Some(LOAD_WARNING));
    }

    #[test]
    fn saved_settings_are_loaded_again_without_applying_to_hardware() {
        let dir = temp_dir("roundtrip");
        let settings = Settings {
            keyboard: KeyboardSettings {
                color: "#37d895".to_string(),
                sleep_off: false,
                ..KeyboardSettings::default()
            },
            slash: SlashSettings {
                mode: protocol::SlashMode::Flow,
                interval: 7,
                ..SlashSettings::default()
            },
        };
        save_settings(&dir, &settings).unwrap();

        let state = AppState::new(dir, Box::new(NoDevices));
        let snapshot = state.snapshot();
        assert_eq!(snapshot.settings, settings);
        assert!(snapshot.applied_at.keyboard.is_none());
        assert!(snapshot.events.is_empty());
    }

    #[test]
    fn failed_apply_records_an_error_and_keeps_saved_settings() {
        let (state, dir) = state("failure");
        let error = state
            .apply(
                "keyboard",
                serde_json::json!({
                    "enabled": true,
                    "brightness": 2,
                    "color": "#ff4040",
                    "mode": "breathe",
                    "speed": 1,
                    "sleepOff": true
                }),
            )
            .unwrap_err();
        assert_eq!(error, Fault::InterfaceMissing);
        let snapshot = state.snapshot();
        assert_eq!(snapshot.events.len(), 1);
        assert_eq!(snapshot.events[0].status, "error");
        assert_eq!(snapshot.settings, Settings::default());
        assert!(snapshot.applied_at.keyboard.is_none());
        assert!(!dir.join("settings.json").exists());
    }

    #[test]
    fn invalid_input_is_rejected_before_touching_the_device() {
        let (state, _dir) = state("invalid");
        assert!(state
            .apply("keyboard", serde_json::json!({ "enabled": true }))
            .is_err());
        assert!(state.apply("monitor", serde_json::json!({})).is_err());
        assert!(state.snapshot().events.is_empty());
    }

    #[test]
    fn state_payload_matches_the_frontend_contract() {
        let (state, _dir) = state("contract");
        let value = serde_json::to_value(state.snapshot()).unwrap();
        for key in [
            "enabled",
            "brightness",
            "color",
            "mode",
            "speed",
            "sleepOff",
        ] {
            assert!(value["settings"]["keyboard"].get(key).is_some(), "{key}");
        }
        for key in ["enabled", "brightness", "mode", "interval"] {
            assert!(value["settings"]["slash"].get(key).is_some(), "{key}");
        }
        assert_eq!(value["settings"]["keyboard"]["sleepOff"], true);
        assert_eq!(value["settings"]["keyboard"]["color"], "#800000");
        assert_eq!(value["device"]["keyboard"], false);
        assert_eq!(value["device"]["slash"], false);
        assert!(value["appliedAt"]["keyboard"].is_null());
        assert!(value["appliedAt"]["slash"].is_null());
        assert!(value["events"].is_array());
        assert!(value["warning"].is_null());
        assert!(value["token"].is_string());
    }

    #[test]
    fn event_log_keeps_only_the_twenty_newest_entries() {
        let (state, _dir) = state("events");
        {
            let mut inner = state.lock();
            for index in 0..25 {
                inner.record(Target::Keyboard, "success", &format!("entry {index}"));
            }
        }
        let events = state.snapshot().events;
        assert_eq!(events.len(), EVENT_LIMIT);
        assert_eq!(events[0].message, "entry 24");
        assert_eq!(events[EVENT_LIMIT - 1].message, "entry 5");
    }
}
