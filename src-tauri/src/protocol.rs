//! Verified ASUS HID protocol, ported from the original Node.js implementation.
//!
//! Only the interfaces that were confirmed on a GA403WP are opened:
//! keyboard `usage 0x76` and Aura/Slash `usage 0x79` on usage page `0xFF31`.

use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::fmt;

pub const VENDOR_ID: u16 = 0x0b05;
pub const PRODUCT_ID: u16 = 0x19b6;
pub const USAGE_PAGE: u16 = 0xff31;
pub const KEYBOARD_USAGE: u16 = 0x76;
pub const AURA_USAGE: u16 = 0x79;

/// Brightness feature report for the keyboard (report 0x5A).
pub const KEYBOARD_REPORT_LEN: usize = 63;
/// Aura/Slash output and feature reports (report 0x5D).
pub const AURA_REPORT_LEN: usize = 128;

const SIGNATURE: &[u8] = b"ASUS Tech.Inc.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    InterfaceMissing,
    ReportTooLong,
    Incomplete(usize, usize),
    SlashResponse,
    Invalid(String),
    Backend(String),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::InterfaceMissing => {
                f.write_str("Lighting interface not found. Check device connection.")
            }
            Fault::ReportTooLong => f.write_str("Report exceeds verified length"),
            Fault::Incomplete(written, expected) => {
                write!(f, "Incomplete HID report ({written}/{expected}); stopped")
            }
            Fault::SlashResponse => {
                f.write_str("Unrecognized Slash response; settings were not applied")
            }
            Fault::Invalid(message) => f.write_str(message),
            Fault::Backend(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Fault {}

fn invalid(message: &str) -> Fault {
    Fault::Invalid(message.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardMode {
    Static,
    Breathe,
    Cycle,
    Strobe,
}

impl KeyboardMode {
    pub fn code(self) -> u8 {
        match self {
            KeyboardMode::Static => 0,
            KeyboardMode::Breathe => 1,
            KeyboardMode::Cycle => 2,
            KeyboardMode::Strobe => 10,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlashMode {
    Static,
    Bounce,
    Slash,
    Loading,
    Flow,
    Flux,
    Spectrum,
}

impl SlashMode {
    pub fn code(self) -> u8 {
        match self {
            SlashMode::Static => 0x06,
            SlashMode::Bounce => 0x10,
            SlashMode::Slash => 0x12,
            SlashMode::Loading => 0x13,
            SlashMode::Flow => 0x19,
            SlashMode::Flux => 0x25,
            SlashMode::Spectrum => 0x26,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_one() -> u8 {
    1
}

fn default_color() -> String {
    "#800000".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyboardSettings {
    pub enabled: bool,
    pub brightness: u8,
    pub color: String,
    pub mode: KeyboardMode,
    pub speed: u8,
    #[serde(default = "default_true")]
    pub sleep_off: bool,
}

impl Default for KeyboardSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            brightness: default_one(),
            color: default_color(),
            mode: KeyboardMode::Static,
            speed: default_one(),
            sleep_off: true,
        }
    }
}

impl KeyboardSettings {
    /// Mirrors `validateSettings('keyboard', input)` from the Node implementation.
    pub fn validate(&self) -> Result<(), Fault> {
        if self.brightness < 1 || self.brightness > 3 {
            return Err(invalid("Brightness must be 1-3"));
        }
        if parse_color(&self.color).is_none() {
            return Err(invalid("Invalid RGB color"));
        }
        if self.speed > 2 {
            return Err(invalid("Speed must be 0-2"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlashSettings {
    pub enabled: bool,
    pub brightness: u8,
    pub mode: SlashMode,
    pub interval: u8,
}

impl Default for SlashSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            brightness: default_one(),
            mode: SlashMode::Static,
            interval: 0,
        }
    }
}

impl SlashSettings {
    pub fn validate(&self) -> Result<(), Fault> {
        if self.brightness < 1 || self.brightness > 3 {
            return Err(invalid("Brightness must be 1-3"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub keyboard: KeyboardSettings,
    pub slash: SlashSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keyboard: KeyboardSettings::default(),
            slash: SlashSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Keyboard,
    Slash,
}

impl Target {
    pub fn parse(value: &str) -> Result<Self, Fault> {
        match value {
            "keyboard" => Ok(Target::Keyboard),
            "slash" => Ok(Target::Slash),
            _ => Err(invalid("Unknown lighting target")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Target::Keyboard => "keyboard",
            Target::Slash => "slash",
        }
    }
}

fn parse_color(value: &str) -> Option<[u8; 3]> {
    let bytes = value.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return None;
    }
    let mut color = [0u8; 3];
    for (index, slot) in color.iter_mut().enumerate() {
        let high = (bytes[1 + index * 2] as char).to_digit(16)?;
        let low = (bytes[2 + index * 2] as char).to_digit(16)?;
        *slot = (high * 16 + low) as u8;
    }
    Some(color)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceEntry {
    pub path: CString,
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
}

pub trait HidHandle {
    fn send_feature(&mut self, report: &[u8]) -> Result<usize, Fault>;
    fn write(&mut self, report: &[u8]) -> Result<usize, Fault>;
    fn get_feature(&mut self, report_id: u8, len: usize) -> Result<Vec<u8>, Fault>;
}

pub trait HidBackend: Send + Sync {
    fn devices(&self) -> Result<Vec<DeviceEntry>, Fault>;
    fn open(&self, path: &CStr) -> Result<Box<dyn HidHandle>, Fault>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct DeviceStatus {
    pub keyboard: bool,
    pub slash: bool,
}

pub struct Controller<'a> {
    backend: &'a dyn HidBackend,
}

impl<'a> Controller<'a> {
    pub fn new(backend: &'a dyn HidBackend) -> Self {
        Self { backend }
    }

    fn interfaces(&self) -> Result<(Option<DeviceEntry>, Option<DeviceEntry>), Fault> {
        let devices = self.backend.devices()?;
        let keyboard = devices
            .iter()
            .find(|device| {
                device.vendor_id == VENDOR_ID
                    && device.product_id == PRODUCT_ID
                    && device.usage_page == USAGE_PAGE
                    && device.usage == KEYBOARD_USAGE
            })
            .cloned();
        let aura = devices
            .iter()
            .find(|device| {
                device.vendor_id == VENDOR_ID
                    && device.product_id == PRODUCT_ID
                    && device.usage_page == USAGE_PAGE
                    && device.usage == AURA_USAGE
            })
            .cloned();
        Ok((keyboard, aura))
    }

    /// Enumerates interfaces only; never opens or writes to hardware.
    pub fn inspect(&self) -> Result<DeviceStatus, Fault> {
        let (keyboard, aura) = self.interfaces()?;
        Ok(DeviceStatus {
            keyboard: keyboard.is_some() && aura.is_some(),
            slash: aura.is_some(),
        })
    }

    /// Port of `#keyboard()`: brightness feature reports on 0x76, then Aura
    /// output reports plus the power policy on 0x79.
    pub fn apply_keyboard(&self, settings: &KeyboardSettings) -> Result<(), Fault> {
        settings.validate()?;
        let (keyboard, aura) = self.interfaces()?;
        let keyboard = keyboard.ok_or(Fault::InterfaceMissing)?;
        let aura = aura.ok_or(Fault::InterfaceMissing)?;
        let color = parse_color(&settings.color).ok_or_else(|| invalid("Invalid RGB color"))?;

        {
            let mut handle = self.backend.open(&keyboard.path)?;
            let mut brightness = vec![0x5a];
            brightness.extend_from_slice(SIGNATURE);
            send(&mut *handle, &brightness, KEYBOARD_REPORT_LEN, true)?;

            send(
                &mut *handle,
                &[
                    0x5a,
                    0xba,
                    0xc5,
                    0xc4,
                    if settings.enabled {
                        settings.brightness
                    } else {
                        0
                    },
                ],
                KEYBOARD_REPORT_LEN,
                true,
            )?;
        }

        let speed = [0xe1, 0xeb, 0xf5][settings.speed as usize];
        let mut handle = self.backend.open(&aura.path)?;
        if settings.enabled {
            let mut signature = vec![0x5d];
            signature.extend_from_slice(SIGNATURE);
            send(&mut *handle, &[0x5d, 0xb9], AURA_REPORT_LEN, false)?;
            send(&mut *handle, &signature, AURA_REPORT_LEN, false)?;
            send(
                &mut *handle,
                &[
                    0x5d,
                    0xb3,
                    0,
                    settings.mode.code(),
                    color[0],
                    color[1],
                    color[2],
                    speed,
                    0,
                    if settings.mode == KeyboardMode::Breathe {
                        1
                    } else {
                        0
                    },
                    0,
                    0,
                    0,
                ],
                AURA_REPORT_LEN,
                false,
            )?;
            send(&mut *handle, &[0x5d, 0xb5, 0, 0, 0], AURA_REPORT_LEN, false)?;
            send(&mut *handle, &[0x5d, 0xb4], AURA_REPORT_LEN, false)?;
        }

        // The device applies this policy itself; nothing stays resident.
        let power = if settings.enabled {
            if settings.sleep_off {
                0x08
            } else {
                0x28
            }
        } else {
            0
        };
        send(
            &mut *handle,
            &[0x5d, 0xbd, 1, power, 0, 0, 0, 0xff],
            AURA_REPORT_LEN,
            false,
        )?;
        Ok(())
    }

    /// Port of `#slash()`: feature reports on 0x79, preserving the other mode
    /// slots read back from the device.
    pub fn apply_slash(&self, settings: &SlashSettings) -> Result<(), Fault> {
        settings.validate()?;
        let (_, aura) = self.interfaces()?;
        let aura = aura.ok_or(Fault::InterfaceMissing)?;
        let mut handle = self.backend.open(&aura.path)?;

        send(
            &mut *handle,
            &signature_5d(SIGNATURE),
            AURA_REPORT_LEN,
            true,
        )?;
        send(&mut *handle, &[0x5d, 0xc2], AURA_REPORT_LEN, true)?;
        send(&mut *handle, &[0x5d, 0xd1, 1, 0, 1], AURA_REPORT_LEN, true)?;
        if !settings.enabled {
            send(
                &mut *handle,
                &[0x5d, 0xd8, 2, 0, 1, 0x80],
                AURA_REPORT_LEN,
                true,
            )?;
            return Ok(());
        }

        send(
            &mut *handle,
            &[0x5d, 0xd2, 3, 0, 0x0c],
            AURA_REPORT_LEN,
            true,
        )?;
        let mut mode = handle.get_feature(0x5d, AURA_REPORT_LEN)?;
        if mode.len() < AURA_REPORT_LEN
            || mode[0] != 0x5d
            || mode[1] != 0xd2
            || mode[4] != 0x0c
            || mode[5] != 1
        {
            return Err(Fault::SlashResponse);
        }
        mode[1] = 0xd3;
        mode[2] = 4;
        mode[6] = settings.mode.code();

        send(
            &mut *handle,
            &[0x5d, 0xd8, 2, 0, 1, 0],
            AURA_REPORT_LEN,
            true,
        )?;
        send(
            &mut *handle,
            &[0x5d, 0xd7, 0, 0, 1, 0xac],
            AURA_REPORT_LEN,
            true,
        )?;
        send(
            &mut *handle,
            &[0x5d, 0xd2, 2, 1, 8, 0xab],
            AURA_REPORT_LEN,
            true,
        )?;
        send(&mut *handle, &mode, AURA_REPORT_LEN, true)?;
        send(
            &mut *handle,
            &[
                0x5d,
                0xd3,
                3,
                1,
                8,
                0xab,
                0xff,
                1,
                1,
                6,
                (settings.brightness as f32 * 85.333) as u8,
                0xff,
                settings.interval,
            ],
            AURA_REPORT_LEN,
            true,
        )?;
        send(
            &mut *handle,
            &[0x5d, 0xd4, 0, 0, 1, 0xab],
            AURA_REPORT_LEN,
            true,
        )?;
        Ok(())
    }
}

fn signature_5d(rest: &[u8]) -> Vec<u8> {
    let mut payload = vec![0x5d];
    payload.extend_from_slice(rest);
    payload
}

fn send(
    handle: &mut dyn HidHandle,
    payload: &[u8],
    length: usize,
    feature: bool,
) -> Result<(), Fault> {
    if payload.len() > length {
        return Err(Fault::ReportTooLong);
    }
    let mut report = vec![0u8; length];
    report[..payload.len()].copy_from_slice(payload);
    let written = if feature {
        handle.send_feature(&report)?
    } else {
        handle.write(&report)?
    };
    // hidapi reports 0 when a Windows output write completes synchronously.
    if written != length && written != 0 {
        return Err(Fault::Incomplete(written, length));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Open(&'static str),
        Close(&'static str),
        Feature(&'static str, Vec<u8>),
        Output(&'static str, Vec<u8>),
        Get(&'static str),
    }

    #[derive(Clone, Copy, Default)]
    struct Behaviour {
        short_write: bool,
        short_power_write: bool,
        bad_response: bool,
        missing: bool,
    }

    struct Backend {
        calls: Arc<Mutex<Vec<Call>>>,
        behaviour: Behaviour,
    }

    struct Handle {
        path: &'static str,
        calls: Arc<Mutex<Vec<Call>>>,
        behaviour: Behaviour,
    }

    fn devices() -> Vec<(&'static str, u16)> {
        vec![
            ("keyboard", KEYBOARD_USAGE),
            ("aura", AURA_USAGE),
            ("firmware", 0x00cf),
        ]
    }

    impl HidBackend for Backend {
        fn devices(&self) -> Result<Vec<DeviceEntry>, Fault> {
            if self.behaviour.missing {
                return Ok(Vec::new());
            }
            Ok(devices()
                .into_iter()
                .map(|(path, usage)| DeviceEntry {
                    path: CString::new(path).unwrap(),
                    vendor_id: VENDOR_ID,
                    product_id: PRODUCT_ID,
                    usage_page: if path == "firmware" {
                        0xff82
                    } else {
                        USAGE_PAGE
                    },
                    usage,
                })
                .collect())
        }

        fn open(&self, path: &CStr) -> Result<Box<dyn HidHandle>, Fault> {
            let path: &'static str = devices()
                .iter()
                .map(|(name, _)| *name)
                .find(|name| CString::new(*name).unwrap().as_c_str() == path)
                .ok_or_else(|| Fault::Backend("unknown path".into()))?;
            self.calls.lock().unwrap().push(Call::Open(path));
            Ok(Box::new(Handle {
                path,
                calls: Arc::clone(&self.calls),
                behaviour: self.behaviour,
            }))
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            self.calls.lock().unwrap().push(Call::Close(self.path));
        }
    }

    impl HidHandle for Handle {
        fn send_feature(&mut self, report: &[u8]) -> Result<usize, Fault> {
            self.calls
                .lock()
                .unwrap()
                .push(Call::Feature(self.path, report.to_vec()));
            if self.behaviour.short_write || (self.behaviour.short_power_write && report[1] == 0xbd)
            {
                return Ok(1);
            }
            Ok(report.len())
        }

        fn write(&mut self, report: &[u8]) -> Result<usize, Fault> {
            self.calls
                .lock()
                .unwrap()
                .push(Call::Output(self.path, report.to_vec()));
            if self.behaviour.short_write || (self.behaviour.short_power_write && report[1] == 0xbd)
            {
                return Ok(1);
            }
            Ok(report.len())
        }

        fn get_feature(&mut self, _report_id: u8, len: usize) -> Result<Vec<u8>, Fault> {
            self.calls.lock().unwrap().push(Call::Get(self.path));
            let mut report = vec![0u8; len];
            if !self.behaviour.bad_response {
                report[..11].copy_from_slice(&[0x5d, 0xd2, 3, 0, 0x0c, 1, 0x10, 2, 0x12, 3, 0x13]);
            }
            Ok(report)
        }
    }

    fn mock(behaviour: Behaviour) -> (Arc<Mutex<Vec<Call>>>, Backend) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        (Arc::clone(&calls), Backend { calls, behaviour })
    }

    fn reports(calls: &Arc<Mutex<Vec<Call>>>) -> Vec<(bool, &'static str, Vec<u8>)> {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter_map(|call| match call {
                Call::Feature(path, report) => Some((true, *path, report.clone())),
                Call::Output(path, report) => Some((false, *path, report.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn inspection_never_writes_or_opens_hardware() {
        let (calls, backend) = mock(Behaviour::default());
        let status = Controller::new(&backend).inspect().unwrap();
        assert!(status.keyboard);
        assert!(status.slash);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn keyboard_uses_verified_interfaces_and_exact_report_lengths() {
        let (calls, backend) = mock(Behaviour::default());
        Controller::new(&backend)
            .apply_keyboard(&KeyboardSettings::default())
            .unwrap();
        let sent = reports(&calls);
        assert_eq!(sent.len(), 8);
        for (feature, path, report) in &sent {
            let expected = if *path == "keyboard" {
                KEYBOARD_REPORT_LEN
            } else {
                AURA_REPORT_LEN
            };
            assert_eq!(report.len(), expected, "{path}");
            assert_eq!(*feature, *path == "keyboard");
        }
        assert_eq!(&sent[1].2[..5], &[0x5a, 0xba, 0xc5, 0xc4, 1]);
        assert_eq!(&sent[4].2[..8], &[0x5d, 0xb3, 0, 0, 128, 0, 0, 0xeb]);
        assert!(!calls.lock().unwrap().iter().any(|call| matches!(
            call,
            Call::Feature("firmware", _) | Call::Output("firmware", _)
        )));
    }

    #[test]
    fn keyboard_modes_encode_mode_speed_and_breathing_flag() {
        for (mode, code) in [
            (KeyboardMode::Breathe, 1u8),
            (KeyboardMode::Cycle, 2),
            (KeyboardMode::Strobe, 10),
        ] {
            let (calls, backend) = mock(Behaviour::default());
            let settings = KeyboardSettings {
                mode,
                speed: 2,
                ..KeyboardSettings::default()
            };
            Controller::new(&backend).apply_keyboard(&settings).unwrap();
            let report = reports(&calls)
                .into_iter()
                .find(|(_, _, report)| report[1] == 0xb3)
                .expect("aura colour report")
                .2;
            assert_eq!(report[3], code);
            assert_eq!(report[7], 0xf5);
            assert_eq!(report[9], if mode == KeyboardMode::Breathe { 1 } else { 0 });
            assert_eq!(&report[10..13], &[0, 0, 0]);
        }
    }

    #[test]
    fn keyboard_off_disables_all_power_states_without_rgb_or_slash_commands() {
        let (calls, backend) = mock(Behaviour::default());
        let settings = KeyboardSettings {
            enabled: false,
            ..KeyboardSettings::default()
        };
        Controller::new(&backend).apply_keyboard(&settings).unwrap();
        let sent = reports(&calls);
        assert_eq!(sent[1].2[4], 0);
        let aura: Vec<_> = sent.iter().filter(|(_, path, _)| *path == "aura").collect();
        assert_eq!(aura.len(), 1);
        assert!(!aura[0].0, "power policy must be an output report");
        assert_eq!(&aura[0].2[..8], &[0x5d, 0xbd, 1, 0, 0, 0, 0, 0xff]);
    }

    #[test]
    fn keyboard_power_policy_encodes_awake_and_sleep_states() {
        for sleep_off in [true, false] {
            let (calls, backend) = mock(Behaviour::default());
            let settings = KeyboardSettings {
                sleep_off,
                ..KeyboardSettings::default()
            };
            Controller::new(&backend).apply_keyboard(&settings).unwrap();
            let sent = reports(&calls);
            let power: Vec<_> = sent.iter().filter(|(_, _, r)| r[1] == 0xbd).collect();
            assert_eq!(power.len(), 1);
            assert_eq!(power[0].1, "aura");
            assert!(!power[0].0);
            assert_eq!(
                &power[0].2[..8],
                &[
                    0x5d,
                    0xbd,
                    1,
                    if sleep_off { 0x08 } else { 0x28 },
                    0,
                    0,
                    0,
                    0xff
                ]
            );
            assert_eq!(power[0].2.len(), AURA_REPORT_LEN);
            assert!(power[0].2[8..].iter().all(|byte| *byte == 0));
            assert_eq!(sent.last().unwrap().2[1], 0xbd);
        }
    }

    #[test]
    fn legacy_settings_default_to_sleep_off_and_reject_invalid_power_values() {
        let legacy: serde_json::Value = serde_json::json!({
            "enabled": true,
            "brightness": 1,
            "color": "#800000",
            "mode": "static",
            "speed": 1
        });
        let parsed: KeyboardSettings = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(parsed, KeyboardSettings::default());
        for bad in [
            serde_json::Value::Null,
            serde_json::json!(0),
            serde_json::json!(1),
            serde_json::json!("true"),
            serde_json::json!([]),
            serde_json::json!({}),
        ] {
            let mut input = legacy.clone();
            input["sleepOff"] = bad.clone();
            assert!(
                serde_json::from_value::<KeyboardSettings>(input).is_err(),
                "sleepOff {bad} should be rejected"
            );
        }
    }

    #[test]
    fn short_power_policy_writes_fail_and_close_the_aura_handle() {
        let (calls, backend) = mock(Behaviour {
            short_power_write: true,
            ..Behaviour::default()
        });
        let error = Controller::new(&backend)
            .apply_keyboard(&KeyboardSettings::default())
            .unwrap_err();
        assert!(error.to_string().contains("Incomplete HID"), "{error}");
        let log = calls.lock().unwrap();
        let last_report = log
            .iter()
            .rev()
            .find_map(|call| match call {
                Call::Feature(_, r) | Call::Output(_, r) => Some(r.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(last_report[1], 0xbd);
        assert_eq!(log.last(), Some(&Call::Close("aura")));
    }

    #[test]
    fn slash_preserves_other_mode_slots_and_uses_the_tested_sequence() {
        let (calls, backend) = mock(Behaviour::default());
        Controller::new(&backend)
            .apply_slash(&SlashSettings::default())
            .unwrap();
        let sent = reports(&calls);
        assert!(sent
            .iter()
            .all(|(feature, path, report)| *feature && *path == "aura" && report.len() == 128));
        let mode = sent
            .iter()
            .find(|(_, _, report)| report[1] == 0xd3 && report[2] == 4)
            .expect("mode write");
        assert_eq!(&mode.2[4..11], &[0x0c, 1, 6, 2, 0x12, 3, 0x13]);
        assert_eq!(sent[sent.len() - 2].2[10], 0x55);
        assert_eq!(&sent[sent.len() - 1].2[..6], &[0x5d, 0xd4, 0, 0, 1, 0xab]);
        assert!(!sent
            .iter()
            .any(|(_, _, report)| report[1] == 0xd8 && report[2] != 2));
    }

    #[test]
    fn bad_slash_response_stops_before_enable_or_configuration_writes() {
        let (calls, backend) = mock(Behaviour {
            bad_response: true,
            ..Behaviour::default()
        });
        let error = Controller::new(&backend)
            .apply_slash(&SlashSettings::default())
            .unwrap_err();
        assert_eq!(error, Fault::SlashResponse);
        let log = calls.lock().unwrap();
        assert!(!log.iter().any(|call| matches!(call,
            Call::Feature(_, r) | Call::Output(_, r) if r[1] == 0xd8 || r[1] == 0xd3)));
        assert!(matches!(log.last(), Some(Call::Close(_))));
    }

    #[test]
    fn short_writes_close_handles_and_stop_subsequent_commands() {
        let (calls, backend) = mock(Behaviour {
            short_write: true,
            ..Behaviour::default()
        });
        assert!(Controller::new(&backend)
            .apply_keyboard(&KeyboardSettings::default())
            .is_err());
        assert_eq!(reports(&calls).len(), 1);
        assert!(matches!(calls.lock().unwrap().last(), Some(Call::Close(_))));
    }

    #[test]
    fn missing_devices_fail_without_writes() {
        let (calls, backend) = mock(Behaviour {
            missing: true,
            ..Behaviour::default()
        });
        let error = Controller::new(&backend)
            .apply_keyboard(&KeyboardSettings::default())
            .unwrap_err();
        assert_eq!(error, Fault::InterfaceMissing);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn invalid_and_prototype_named_modes_are_rejected() {
        let base = serde_json::json!({
            "enabled": true,
            "brightness": 1,
            "color": "#800000",
            "mode": "static",
            "speed": 1,
            "sleepOff": true
        });
        for mode in ["constructor", "__proto__", "unsupported"] {
            let mut input = base.clone();
            input["mode"] = serde_json::json!(mode);
            assert!(serde_json::from_value::<KeyboardSettings>(input).is_err());
        }
        let mut zero = base.clone();
        zero["brightness"] = serde_json::json!(0);
        assert_eq!(
            serde_json::from_value::<KeyboardSettings>(zero)
                .unwrap()
                .validate()
                .unwrap_err(),
            Fault::Invalid("Brightness must be 1-3".into())
        );
        let mut color = base.clone();
        color["color"] = serde_json::json!("#oops");
        assert!(serde_json::from_value::<KeyboardSettings>(color)
            .unwrap()
            .validate()
            .is_err());
        let mut extra = base;
        extra["extra"] = serde_json::json!(1);
        assert!(serde_json::from_value::<KeyboardSettings>(extra).is_err());
        assert!(serde_json::from_value::<SlashSettings>(serde_json::json!({
            "enabled": true, "brightness": 1, "mode": "static", "interval": 256
        }))
        .is_err());
    }
}
