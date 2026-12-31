//! Opens a capture device and reads its frames.
//!
//! The device runs in one of its own formats. Media Foundation turns every
//! frame into an RGB texture on the renderer's GPU device, whatever that
//! format is.

use std::cmp::Reverse;

use windows::Win32::Media::MediaFoundation::*;
use windows::core::{HSTRING, Result};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;

/// One resolution of a device, at the highest frame rate the device offers for it.
#[derive(Clone, PartialEq)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Whether frames need decoding, which takes time and loses detail.
    compressed: bool,
}

impl Format {
    fn of(stream: &IMFMediaType) -> Result<Self> {
        unsafe {
            let (width, height) = halves(stream.GetUINT64(&MF_MT_FRAME_SIZE)?);
            let (frames, seconds) = halves(stream.GetUINT64(&MF_MT_FRAME_RATE)?);
            Ok(Self {
                width,
                height,
                fps: (frames as f64 / seconds.max(1) as f64).round() as u32,
                compressed: stream.IsCompressedFormat()?.as_bool(),
            })
        }
    }

    pub fn resolution(&self) -> String {
        format!("{} × {}", self.width, self.height)
    }

    fn pixels(&self) -> u32 {
        self.width * self.height
    }
}

/// Media Foundation packs a size, or a fraction, into one number.
fn halves(packed: u64) -> (u32, u32) {
    ((packed >> 32) as u32, packed as u32)
}

/// An open device. Dropping it releases the device.
pub struct Source {
    reader: IMFSourceReader,
    /// The device's formats, largest first.
    pub formats: Vec<Format>,
    /// The format that the device runs in.
    pub format: Format,
    _device: OpenDevice,
}

impl Source {
    /// Opens a device in the format with this resolution.
    /// Without one, it picks the largest format that runs at 60 fps or more.
    /// Frames arrive as textures of the device behind `gpu`.
    pub fn open(
        device: &str,
        resolution: Option<&str>,
        gpu: &IMFDXGIDeviceManager,
    ) -> Result<Self> {
        let device = OpenDevice::new(device)?;
        let streams = video_streams(&device.0)?;
        let choices = formats(&streams)?;
        let saved =
            choices.iter().find(|(format, _)| Some(format.resolution().as_str()) == resolution);
        let best = choices
            .iter()
            .max_by_key(|(format, _)| (format.fps.min(60), format.pixels(), format.fps));
        let (format, stream) = saved.or(best).ok_or(MF_E_INVALIDMEDIATYPE)?;
        unsafe { streams.SetCurrentMediaType(stream)? };

        Ok(Self {
            reader: create_reader(&device.0, gpu)?,
            format: format.clone(),
            formats: choices.into_iter().map(|(format, _)| format).collect(),
            _device: device,
        })
    }

    /// Waits for the next frame. Returns `None` when the device had no frame to give.
    pub fn read(&mut self) -> Result<Option<IMFSample>> {
        let (mut flags, mut frame) = (0, None);
        unsafe {
            self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut frame))?;
        }
        let stopped = (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32;
        match flags & stopped {
            0 => Ok(frame),
            _ => Err(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED.into()),
        }
    }
}

/// A device that is shut down when dropped. Windows keeps it busy until then.
struct OpenDevice(IMFMediaSource);

impl OpenDevice {
    fn new(id: &str) -> Result<Self> {
        let kind = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE;
        let id_key = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK;
        unsafe {
            let attributes = create_attributes()?;
            attributes.SetGUID(kind, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
            attributes.SetString(id_key, &HSTRING::from(id))?;
            Ok(Self(MFCreateDeviceSource(&attributes)?))
        }
    }
}

impl Drop for OpenDevice {
    fn drop(&mut self) {
        unsafe { _ = self.0.Shutdown() };
    }
}

fn create_attributes() -> Result<IMFAttributes> {
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, 4)? };
    Ok(attributes.unwrap())
}

/// The media types of the device's first video stream. The device runs in the one set as current.
fn video_streams(device: &IMFMediaSource) -> Result<IMFMediaTypeHandler> {
    unsafe {
        let streams = device.CreatePresentationDescriptor()?;
        for index in 0..streams.GetStreamDescriptorCount()? {
            let (mut selected, mut stream) = (false.into(), None);
            streams.GetStreamDescriptorByIndex(index, &mut selected, &mut stream)?;
            let types = stream.unwrap().GetMediaTypeHandler()?;
            if types.GetMajorType()? == MFMediaType_Video {
                return Ok(types);
            }
        }
    }
    Err(MF_E_INVALIDMEDIATYPE.into())
}

/// The device's formats with the media type of each, largest first.
fn formats(streams: &IMFMediaTypeHandler) -> Result<Vec<(Format, IMFMediaType)>> {
    let mut formats: Vec<(Format, IMFMediaType)> = Vec::new();
    for index in 0..unsafe { streams.GetMediaTypeCount()? } {
        let stream = unsafe { streams.GetMediaTypeByIndex(index)? };
        let Ok(format) = Format::of(&stream) else {
            continue;
        };
        // Of the types with one resolution, the fastest wins.
        // Between two as fast, an uncompressed one wins.
        let speed = |format: &Format| (format.fps, !format.compressed);
        let same_size = |(other, _): &&mut (Format, _)| other.resolution() == format.resolution();
        match formats.iter_mut().find(same_size) {
            None => formats.push((format, stream)),
            Some(known) if speed(&format) > speed(&known.0) => *known = (format, stream),
            Some(_) => {}
        }
    }
    formats.sort_by_key(|(format, _)| Reverse(format.pixels()));
    Ok(formats)
}

/// Makes a reader that turns the device's frames into RGB textures.
fn create_reader(device: &IMFMediaSource, gpu: &IMFDXGIDeviceManager) -> Result<IMFSourceReader> {
    unsafe {
        let attributes = create_attributes()?;
        attributes.SetUINT32(&MF_LOW_LATENCY, 1)?;
        attributes.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, gpu)?;
        // Lets the reader convert on the GPU, and decode there if the GPU can.
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        let reader = MFCreateSourceReaderFromMediaSource(device, &attributes)?;
        // A stream that is selected but never read would pile up frames.
        reader.SetStreamSelection(ALL_STREAMS, false)?;
        reader.SetStreamSelection(VIDEO, true)?;

        let rgb = MFCreateMediaType()?;
        rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_ARGB32)?;
        reader.SetCurrentMediaType(VIDEO, None, &rgb)?;
        Ok(reader)
    }
}
