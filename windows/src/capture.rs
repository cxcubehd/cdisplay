//! Shows a capture device in a surface.
//!
//! One thread reads frames and draws each as soon as the driver delivers it.
//! Nothing is queued. Another thread plays the card's audio.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};
use windows::core::{Error, Result};

use crate::audio;
use crate::devices::Device;
use crate::render::{Renderer, Scaling};
use crate::source::{Format, Source};
use crate::surface::Surface;

/// How long to wait before opening a device again after it failed.
const RETRY: Duration = Duration::from_secs(1);

const NO_ACCESS: &str = "Windows treats a capture card as a camera. \
                         Allow camera access in Settings, under Privacy & security.";

pub enum Event {
    /// The device opened. Holds its formats and the resolution it runs at.
    Opened { formats: Vec<Format>, resolution: String },
    /// The device could not be opened, or it stopped. Holds the reason.
    Failed(String),
    /// The card's audio is playing.
    AudioStarted,
}

enum Change {
    Resolution(String),
    Scaling(Scaling),
}

/// A device that shows in a surface until this is dropped.
pub struct Capture {
    changes: Sender<Change>,
    muting: Sender<bool>,
}

impl Capture {
    /// Starts showing a device. `resolution` picks its format, if the device has one that size.
    /// `report` is called from other threads.
    pub fn start(
        device: &Device,
        surface: Surface,
        resolution: Option<String>,
        scaling: Scaling,
        muted: bool,
        report: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        let report = Arc::new(report);
        let (changes, changed) = channel();
        let (muting, muted_changed) = channel();

        let video = Video {
            device: device.id.clone(),
            surface,
            resolution,
            scaling,
            changes: changed,
            report: report.clone(),
        };
        thread::spawn(move || video.run());

        let device = device.clone();
        thread::spawn(move || {
            _ = audio::play(&device, muted, &muted_changed, || report(Event::AudioStarted))
        });
        Self { changes, muting }
    }

    /// Switches the device to the format with this resolution.
    pub fn set_resolution(&self, resolution: String) {
        _ = self.changes.send(Change::Resolution(resolution));
    }

    pub fn set_scaling(&self, scaling: Scaling) {
        _ = self.changes.send(Change::Scaling(scaling));
    }

    pub fn set_muted(&self, muted: bool) {
        _ = self.muting.send(muted);
    }
}

/// What the video thread does after it looked at the changes.
enum Next {
    Draw,
    /// The format changed. A device changes format only while it is closed.
    Reopen,
    /// The capture was dropped.
    Stop,
}

/// The state of the thread that reads and draws frames.
struct Video {
    device: String,
    surface: Surface,
    resolution: Option<String>,
    scaling: Scaling,
    changes: Receiver<Change>,
    report: Arc<dyn Fn(Event) + Send + Sync>,
}

impl Video {
    fn run(mut self) {
        unsafe {
            _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
            // Keeps the display awake for as long as this thread lives.
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED);
        }
        // Another app may be using the device, so a failure is followed by another try.
        while let Err(error) = self.show() {
            (self.report)(Event::Failed(explain(&error)));
            if !self.wait_to_retry() {
                return;
            }
        }
    }

    /// Reads and draws frames. Returns once the capture is dropped.
    fn show(&mut self) -> Result<()> {
        let mut renderer = Renderer::new(self.surface)?;
        loop {
            let mut source = Source::open(&self.device, self.resolution.as_deref(), &renderer.gpu)?;
            (self.report)(Event::Opened {
                formats: source.formats.clone(),
                resolution: source.format.resolution(),
            });
            loop {
                match self.apply_changes() {
                    Next::Draw => {}
                    Next::Reopen => break,
                    Next::Stop => return Ok(()),
                }
                if let Some(frame) = source.read()? {
                    renderer.draw(&frame, self.scaling)?;
                }
            }
        }
    }

    /// Takes in the changes made since the last frame.
    fn apply_changes(&mut self) -> Next {
        loop {
            match self.changes.try_recv() {
                Ok(Change::Scaling(scaling)) => self.scaling = scaling,
                Ok(Change::Resolution(resolution)) => {
                    self.resolution = Some(resolution);
                    return Next::Reopen;
                }
                Err(TryRecvError::Empty) => return Next::Draw,
                Err(TryRecvError::Disconnected) => return Next::Stop,
            }
        }
    }

    /// Returns false if the capture was dropped while waiting.
    fn wait_to_retry(&mut self) -> bool {
        match self.changes.recv_timeout(RETRY) {
            Ok(Change::Scaling(scaling)) => self.scaling = scaling,
            Ok(Change::Resolution(resolution)) => self.resolution = Some(resolution),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return false,
        }
        true
    }
}

/// Says why a device can't be shown, in words for the user.
fn explain(error: &Error) -> String {
    match error.code() {
        E_ACCESSDENIED => NO_ACCESS.to_owned(),
        _ => error.message(),
    }
}
