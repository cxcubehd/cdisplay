//! The window that the video is drawn into.
//!
//! The surface is a plain window on top of the app's window, with a swap chain
//! of its own. Windows presents it like the swap chain of any Win32 app. When
//! the picture covers the display, or the display has a spare overlay plane,
//! Windows scans it out without composing it first.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

/// A handle to the surface, which any thread can hold.
#[derive(Clone, Copy)]
pub struct Surface(isize);

impl Surface {
    /// Creates the surface over `parent`. It stays hidden until `show`.
    pub fn create(parent: isize) -> Result<Self> {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("cdisplay.surface"),
            ..Default::default()
        };
        let parent = HWND(parent as *mut c_void);
        let (width, height) = client_size(parent)?;
        unsafe {
            // Registering fails for every surface after the first, which is fine.
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_NOPARENTNOTIFY,
                class.lpszClassName,
                None,
                WS_CHILD,
                0,
                0,
                width,
                height,
                Some(parent),
                None,
                None,
                None,
            )?;
            Ok(Self(window.0 as isize))
        }
    }

    pub fn window(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    /// The size of the surface in pixels.
    pub fn size(self) -> Result<(u32, u32)> {
        let (width, height) = client_size(self.window())?;
        Ok((width as u32, height as u32))
    }

    /// Resizes the surface to cover its parent.
    pub fn cover_parent(self) -> Result<()> {
        unsafe {
            let (width, height) = client_size(GetParent(self.window())?)?;
            SetWindowPos(self.window(), None, 0, 0, width, height, SWP_NOZORDER | SWP_NOACTIVATE)
        }
    }

    pub fn show(self) {
        unsafe { _ = ShowWindowAsync(self.window(), SW_SHOWNA) };
    }

    pub fn hide(self) {
        unsafe { _ = ShowWindowAsync(self.window(), SW_HIDE) };
    }
}

fn client_size(window: HWND) -> Result<(i32, i32)> {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client)? };
    Ok((client.right, client.bottom))
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // Sends the pointer to the window underneath, which opens the menu.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // The renderer fills the surface, so nothing needs erasing.
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
