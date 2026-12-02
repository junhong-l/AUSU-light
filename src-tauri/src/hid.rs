//! Windows HID access. The protocol layer only talks to the traits in
//! [`crate::protocol`] so it can be unit-tested with a mock backend.

use crate::protocol::{DeviceEntry, Fault, HidBackend, HidHandle};
use std::ffi::CStr;

#[cfg(windows)]
pub fn platform_backend() -> Box<dyn HidBackend> {
    Box::new(WindowsHid)
}

#[cfg(not(windows))]
pub fn platform_backend() -> Box<dyn HidBackend> {
    Box::new(UnsupportedHid)
}

#[cfg(windows)]
struct WindowsHid;

#[cfg(windows)]
struct WindowsHandle {
    device: hidapi::HidDevice,
    // Keeps the hidapi context alive for the whole operation.
    _api: hidapi::HidApi,
}

#[cfg(windows)]
impl HidBackend for WindowsHid {
    fn devices(&self) -> Result<Vec<DeviceEntry>, Fault> {
        let api = hidapi::HidApi::new().map_err(backend_error)?;
        Ok(api
            .device_list()
            .map(|device| DeviceEntry {
                path: device.path().to_owned(),
                vendor_id: device.vendor_id(),
                product_id: device.product_id(),
                usage_page: device.usage_page(),
                usage: device.usage(),
            })
            .collect())
    }

    fn open(&self, path: &CStr) -> Result<Box<dyn HidHandle>, Fault> {
        let api = hidapi::HidApi::new().map_err(backend_error)?;
        let device = api.open_path(path).map_err(backend_error)?;
        Ok(Box::new(WindowsHandle { device, _api: api }))
    }
}

#[cfg(windows)]
impl HidHandle for WindowsHandle {
    fn send_feature(&mut self, report: &[u8]) -> Result<usize, Fault> {
        self.device
            .send_feature_report(report)
            .map_err(backend_error)?;
        Ok(report.len())
    }

    fn write(&mut self, report: &[u8]) -> Result<usize, Fault> {
        let written = self.device.write(report).map_err(backend_error)?;
        // A synchronous completion is reported as 0 bytes by hidapi; the
        // caller treats 0 as "full report accepted".
        Ok(written)
    }

    fn get_feature(&mut self, report_id: u8, len: usize) -> Result<Vec<u8>, Fault> {
        let mut buffer = vec![0u8; len];
        buffer[0] = report_id;
        let read = self
            .device
            .get_feature_report(&mut buffer)
            .map_err(backend_error)?;
        // A short read keeps the zero padding, mirroring the Node implementation's
        // fixed-size buffer; the protocol layer validates the payload itself.
        let _ = read;
        Ok(buffer)
    }
}

#[cfg(windows)]
fn backend_error(error: hidapi::HidError) -> Fault {
    Fault::Backend(format!("HID access failed: {error}"))
}

#[cfg(not(windows))]
struct UnsupportedHid;

#[cfg(not(windows))]
impl HidBackend for UnsupportedHid {
    fn devices(&self) -> Result<Vec<DeviceEntry>, Fault> {
        Err(Fault::Backend(
            "HID lighting control is only implemented on Windows".to_string(),
        ))
    }

    fn open(&self, _path: &CStr) -> Result<Box<dyn HidHandle>, Fault> {
        Err(Fault::Backend(
            "HID lighting control is only implemented on Windows".to_string(),
        ))
    }
}
