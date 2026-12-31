//! Plays a capture card's audio on the default output.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use windows::Devices::Enumeration::DeviceInformation;
use windows::Media::Audio::{
    AudioDeviceInputNode, AudioGraph, AudioGraphSettings, QuantumSizeSelectionMode,
};
use windows::Media::Capture::MediaCategory;
use windows::Media::Render::AudioRenderCategory;
use windows::core::Result;

use crate::devices::{self, Device};

/// How long to look for the card's audio after its video connects.
const SEARCH: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(1);

/// Plays the audio of a capture card until `muting` closes. Each value sent to `muting` mutes or unmutes it.
/// Calls `started` once the audio plays.
pub fn play(
    video: &Device,
    mut muted: bool,
    muting: &Receiver<bool>,
    started: impl FnOnce(),
) -> Result<()> {
    let Some(input) = find_input(video, &mut muted, muting)? else {
        return Ok(());
    };
    let (graph, input) = connect(&input)?;
    let gain = |muted| if muted { 0.0 } else { 1.0 };
    input.SetOutgoingGain(gain(muted))?;
    graph.Start()?;
    started();
    for muted in muting {
        input.SetOutgoingGain(gain(muted))?;
    }
    graph.Stop()
}

/// Waits for the card's audio input, which is a device of its own and can connect after the video.
/// Returns `None` if the card has no audio or `muting` closes first.
fn find_input(
    video: &Device,
    muted: &mut bool,
    muting: &Receiver<bool>,
) -> Result<Option<DeviceInformation>> {
    for _ in 0..SEARCH.as_secs() {
        if let Some(input) = devices::audio_of(video)? {
            return Ok(Some(input));
        }
        match muting.recv_timeout(RETRY) {
            Ok(value) => *muted = value,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(None)
}

/// Connects an input to the default output with the smallest buffers the system allows.
fn connect(input: &DeviceInformation) -> Result<(AudioGraph, AudioDeviceInputNode)> {
    let settings = AudioGraphSettings::Create(AudioRenderCategory::Media)?;
    settings.SetQuantumSizeSelectionMode(QuantumSizeSelectionMode::LowestLatency)?;
    let graph = AudioGraph::CreateAsync(&settings)?.join()?.Graph()?;
    let output = graph.CreateDeviceOutputNodeAsync()?.join()?.DeviceOutputNode()?;
    let format = graph.EncodingProperties()?;
    let input = graph
        .CreateDeviceInputNodeWithFormatOnDeviceAsync(MediaCategory::Other, &format, input)?
        .join()?
        .DeviceInputNode()?;
    input.AddOutgoingConnection(&output)?;
    Ok((graph, input))
}
