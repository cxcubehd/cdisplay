//! Draws frames into the surface.
//!
//! A frame arrives as a texture. The GPU's video processor scales it into the
//! swap chain's back buffer, which is as large as the window, and the swap
//! chain hands the result to Windows for the display's next refresh.

use std::ffi::c_void;
use std::mem::transmute_copy;

use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::{
    IMFDXGIBuffer, IMFDXGIDeviceManager, IMFSample, MFCreateDXGIDeviceManager,
};
use windows::core::{Interface, Result};

use crate::surface::Surface;

type Size = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scaling {
    /// Shows the whole picture.
    Fit,
    /// Crops the picture to cover the window.
    Fill,
    /// Distorts the picture to cover the window.
    Stretch,
}

impl Scaling {
    pub const ALL: [Scaling; 3] = [Scaling::Fit, Scaling::Fill, Scaling::Stretch];

    pub fn name(self) -> &'static str {
        match self {
            Scaling::Fit => "Fit",
            Scaling::Fill => "Fill",
            Scaling::Stretch => "Stretch",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scaling| scaling.name() == name)
    }

    /// The part of the picture that is drawn, and the part of the window it is drawn into.
    fn areas(self, picture: Size, window: Size) -> (RECT, RECT) {
        match self {
            Scaling::Fit => (whole(picture), centered(picture, window)),
            Scaling::Fill => (centered(window, picture), whole(window)),
            Scaling::Stretch => (whole(picture), whole(window)),
        }
    }
}

fn whole((width, height): Size) -> RECT {
    RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }
}

/// The largest area with the proportions of `shape` in the middle of `space`.
fn centered(shape: Size, space: Size) -> RECT {
    let shape_is_wider = shape.0 * space.1 > space.0 * shape.1;
    let (width, height) = match shape_is_wider {
        true => (space.0, (space.0 * shape.1 / shape.0).max(1)),
        false => ((space.1 * shape.0 / shape.1).max(1), space.1),
    };
    let (left, top) = ((space.0 - width) / 2, (space.1 - height) / 2);
    RECT {
        left: left as i32,
        top: top as i32,
        right: (left + width) as i32,
        bottom: (top + height) as i32,
    }
}

pub struct Renderer {
    surface: Surface,
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    swap_chain: IDXGISwapChain1,
    /// Gives Media Foundation the renderer's GPU device, so that frames arrive as its textures.
    pub gpu: IMFDXGIDeviceManager,
    scaler: Option<Scaler>,
    shown: bool,
}

impl Renderer {
    pub fn new(surface: Surface) -> Result<Self> {
        let (device, context) = create_device()?;
        Ok(Self {
            surface,
            swap_chain: create_swap_chain(&device, surface)?,
            gpu: share(&device)?,
            device: device.cast()?,
            context: context.cast()?,
            scaler: None,
            shown: false,
        })
    }

    /// Draws a frame and presents it at the display's next refresh.
    pub fn draw(&mut self, frame: &IMFSample, scaling: Scaling) -> Result<()> {
        let (texture, place) = texture_of(frame)?;
        let picture = size_of(&texture);
        let window = self.surface.size()?;
        if window.0 == 0 || window.1 == 0 {
            return Ok(());
        }
        let (from, to) = scaling.areas(picture, window);
        self.scaler(picture, window)?.draw(&texture, place, from, to)?;
        // An interval of 0 never waits. A newer frame replaces one that still waits for the refresh.
        unsafe { self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()? };
        if !self.shown {
            self.surface.show();
            self.shown = true;
        }
        Ok(())
    }

    /// The scaler for these sizes. Makes a new one, and resizes the back buffer, when they change.
    fn scaler(&mut self, picture: Size, window: Size) -> Result<&Scaler> {
        let fits = |scaler: &Scaler| scaler.picture == picture && scaler.window == window;
        if !self.scaler.as_ref().is_some_and(fits) {
            // The back buffer can only change size while nothing refers to it.
            self.scaler = None;
            let keep = (DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0));
            unsafe { self.swap_chain.ResizeBuffers(0, window.0, window.1, keep.0, keep.1)? };
            self.scaler = Some(Scaler::new(self, picture, window)?);
        }
        Ok(self.scaler.as_ref().unwrap())
    }
}

impl Drop for Renderer {
    /// Uncovers the app's window, which says why there is no picture.
    fn drop(&mut self) {
        self.surface.hide();
    }
}

/// Scales pictures of one size into a back buffer of one size.
struct Scaler {
    picture: Size,
    window: Size,
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    formats: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    /// The back buffer.
    output: ID3D11VideoProcessorOutputView,
}

impl Scaler {
    fn new(renderer: &Renderer, picture: Size, window: Size) -> Result<Self> {
        let (device, context) = (renderer.device.clone(), renderer.context.clone());
        let sizes = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputWidth: picture.0,
            InputHeight: picture.1,
            OutputWidth: window.0,
            OutputHeight: window.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            ..Default::default()
        };
        let view = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let mut output = None;
        unsafe {
            let formats = device.CreateVideoProcessorEnumerator(&sizes)?;
            let processor = device.CreateVideoProcessor(&formats, 0)?;
            // Stops the driver from adding effects of its own, which can hold frames back.
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            let buffer: ID3D11Texture2D = renderer.swap_chain.GetBuffer(0)?;
            device.CreateVideoProcessorOutputView(&buffer, &formats, &view, Some(&mut output))?;
            let output = output.unwrap();
            Ok(Self { picture, window, device, context, formats, processor, output })
        }
    }

    /// Draws the area `from` of a frame into the area `to` of the back buffer.
    /// `place` is where the frame is in its texture.
    fn draw(&self, texture: &ID3D11Texture2D, place: u32, from: RECT, to: RECT) -> Result<()> {
        let view = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: place },
            },
            ..Default::default()
        };
        let mut input = None;
        unsafe {
            self.device.CreateVideoProcessorInputView(
                texture,
                &self.formats,
                &view,
                Some(&mut input),
            )?;
            let stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                // Lends the view to the stream, which doesn't release it.
                pInputSurface: transmute_copy(&input),
                ..Default::default()
            };
            let (context, processor) = (&self.context, &self.processor);
            context.VideoProcessorSetStreamSourceRect(processor, 0, true, Some(&from));
            context.VideoProcessorSetStreamDestRect(processor, 0, true, Some(&to));
            context.VideoProcessorBlt(processor, &self.output, 0, &[stream])
        }
    }
}

/// The texture that holds a frame, and where the frame is in it.
fn texture_of(frame: &IMFSample) -> Result<(ID3D11Texture2D, u32)> {
    let mut texture: Option<ID3D11Texture2D> = None;
    unsafe {
        let buffer: IMFDXGIBuffer = frame.GetBufferByIndex(0)?.cast()?;
        buffer.GetResource(&ID3D11Texture2D::IID, &raw mut texture as *mut *mut c_void)?;
        Ok((texture.unwrap(), buffer.GetSubresourceIndex()?))
    }
}

fn size_of(texture: &ID3D11Texture2D) -> Size {
    let mut description = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut description) };
    (description.Width, description.Height)
}

fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            flags,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    Ok((device.unwrap(), context.unwrap()))
}

/// Lets Media Foundation use the device from its own threads.
fn share(device: &ID3D11Device) -> Result<IMFDXGIDeviceManager> {
    let (mut token, mut manager) = (0, None);
    unsafe {
        _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.unwrap();
        manager.ResetDevice(device, token)?;
        Ok(manager)
    }
}

fn create_swap_chain(device: &ID3D11Device, surface: Surface) -> Result<IDXGISwapChain1> {
    let (width, height) = surface.size()?;
    let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: width.max(1),
        Height: height.max(1),
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        // A flip swap chain hands its buffer to Windows without a copy.
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };
    unsafe {
        let device: IDXGIDevice1 = device.cast()?;
        // Without this, Windows may queue up to three frames before the display shows one.
        device.SetMaximumFrameLatency(1)?;
        let factory: IDXGIFactory2 = device.GetAdapter()?.GetParent()?;
        let window = surface.window();
        let swap_chain =
            factory.CreateSwapChainForHwnd(&device, window, &description, None, None)?;
        factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER)?;
        Ok(swap_chain)
    }
}
