//! Full screen for a window: the same window without its frame, sized to cover its display.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// What a window goes back to when it leaves full screen.
pub struct Windowed {
    style: isize,
    placement: WINDOWPLACEMENT,
}

/// Makes a window full screen. Returns `None` if Windows can't say where the window is.
pub fn enter(window: isize) -> Option<Windowed> {
    let window = HWND(window as *mut c_void);
    let mut placement =
        WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut display = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        GetWindowPlacement(window, &mut placement).ok()?;
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut display).ok().ok()?;

        let style = GetWindowLongPtrW(window, GWL_STYLE);
        SetWindowLongPtrW(window, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
        let area = display.rcMonitor;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let flags = SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
        _ = SetWindowPos(window, Some(HWND_TOP), area.left, area.top, width, height, flags);
        Some(Windowed { style, placement })
    }
}

impl Windowed {
    /// Puts the window back where it was.
    pub fn restore(self, window: isize) {
        let window = HWND(window as *mut c_void);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
        unsafe {
            SetWindowLongPtrW(window, GWL_STYLE, self.style);
            _ = SetWindowPlacement(window, &self.placement);
            _ = SetWindowPos(window, None, 0, 0, 0, 0, flags);
        }
    }
}
