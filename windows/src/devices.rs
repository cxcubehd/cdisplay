//! Finds capture devices and reports when one connects or disconnects.

use std::cell::RefCell;
use std::ffi::c_void;
use std::thread;

use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::Collections::IIterable;
use windows::Foundation::IReference;
use windows::Media::Devices::MediaDevice;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Media::KernelStreaming::KSCATEGORY_VIDEO_CAMERA;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HSTRING, Interface, Result, w};

/// The property that names the hardware a device is part of.
const CONTAINER: &str = "System.Devices.ContainerId";

#[derive(Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    container: Option<GUID>,
}

impl Device {
    fn new(device: &DeviceInformation) -> Result<Self> {
        let container = device
            .Properties()?
            .Lookup(&HSTRING::from(CONTAINER))
            .and_then(|value| value.cast::<IReference<GUID>>()?.Value());
        Ok(Self {
            id: device.Id()?.to_string_lossy(),
            name: device.Name()?.to_string_lossy(),
            container: container.ok(),
        })
    }

    /// Whether both devices are the same piece of hardware.
    /// Devices that don't name their hardware are matched by name.
    fn is_part_of(&self, other: &Device) -> bool {
        match (self.container, other.container) {
            (Some(container), Some(other)) => container == other,
            _ => self.name.contains(&other.name),
        }
    }
}

/// The connected capture devices. Cameras built into the PC are left out.
pub fn video() -> Vec<Device> {
    fn list() -> Result<Vec<Device>> {
        let built_in = |device: &DeviceInformation| device.EnclosureLocation().is_ok();
        let devices = find(&MediaDevice::GetVideoCaptureSelector()?)?;
        devices.iter().filter(|device| !built_in(device)).map(Device::new).collect()
    }
    // The UI thread may not wait for the system's answer, so another thread asks.
    let listed = thread::spawn(list).join();
    listed.ok().and_then(Result::ok).unwrap_or_default()
}

/// The audio input of a capture device, if it is connected.
pub fn audio_of(video: &Device) -> Result<Option<DeviceInformation>> {
    for input in find(&MediaDevice::GetAudioCaptureSelector()?)? {
        if Device::new(&input)?.is_part_of(video) {
            return Ok(Some(input));
        }
    }
    Ok(None)
}

fn find(selector: &HSTRING) -> Result<Vec<DeviceInformation>> {
    let properties = IIterable::from(vec![HSTRING::from(CONTAINER)]);
    let devices =
        DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(selector, &properties)?;
    Ok(devices.join()?.into_iter().collect())
}

thread_local! {
    static CHANGED: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Calls `changed` on this thread when a capture device connects or disconnects.
/// Windows reports that to a window, so this makes one that is never shown.
pub fn watch(changed: impl Fn() + 'static) -> Result<()> {
    CHANGED.set(Some(Box::new(changed)));
    let class = WNDCLASSW {
        lpfnWndProc: Some(notify),
        lpszClassName: w!("cdisplay.devices"),
        ..Default::default()
    };
    let cameras = DEV_BROADCAST_DEVICEINTERFACE_W {
        dbcc_size: size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
        dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
        dbcc_classguid: KSCATEGORY_VIDEO_CAMERA,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?;
        let filter = &raw const cameras as *const c_void;
        RegisterDeviceNotificationW(HANDLE(window.0), filter, DEVICE_NOTIFY_WINDOW_HANDLE)?;
    }
    Ok(())
}

unsafe extern "system" fn notify(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let event = wparam.0 as u32;
    if message == WM_DEVICECHANGE && matches!(event, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) {
        CHANGED.with_borrow(|changed| changed.iter().for_each(|changed| changed()));
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
