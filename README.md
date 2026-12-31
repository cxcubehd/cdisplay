<p align="center">
  <img src="assets/icon.svg" width="128" alt="cdisplay icon">
</p>

<h1 align="center">cdisplay</h1>

<p align="center">A low-latency viewer for capture cards on macOS and Windows.</p>

<p align="center">
  <a href="https://github.com/cxcubehd/cdisplay/actions/workflows/ci.yml"><img src="https://github.com/cxcubehd/cdisplay/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/cxcubehd/cdisplay/releases/latest"><img src="https://img.shields.io/github/v/release/cxcubehd/cdisplay" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/cxcubehd/cdisplay" alt="License"></a>
</p>

<p align="center">
  <img src="assets/preview.jpg" width="800" alt="A cdisplay window on a macOS desktop">
</p>

cdisplay shows each input in its own window. You can put a window on any display and make it full screen.

## Install

### macOS

Download the zip from the [latest release](https://github.com/cxcubehd/cdisplay/releases/latest), unzip it, and move cdisplay.app to Applications. The app is built for Apple silicon and is not notarized, so run this once before you open it:

    xattr -dr com.apple.quarantine /Applications/cdisplay.app

macOS asks for camera and microphone access on first launch, because it treats a capture card as a camera and its audio as a microphone.

### Windows

Download the msix and cdisplay.cer from the [latest release](https://github.com/cxcubehd/cdisplay/releases/latest). The package is built for 64-bit Intel and AMD PCs. Windows doesn't know the certificate it is signed with, so add the certificate once, in a PowerShell window that runs as administrator:

    Import-Certificate cdisplay.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople

Then open the msix. If Windows says that a framework is missing, install the [Windows App Runtime](https://aka.ms/windowsappsdk/2.6/2.6.4/windowsappruntimeinstall-x64.exe) and open the msix again.

Windows treats a capture card as a camera and its audio as a microphone, so cdisplay needs camera and microphone access in Settings, under Privacy & security.

To build cdisplay yourself, see [BUILD.md](BUILD.md).

## Use

On macOS, tick an input in the Inputs menu or in the menu bar icon to open it. On Windows, tick it in the menu of the cdisplay icon in the notification area. Close the window to stop.

Double-click the video to make it full screen. On Windows, F11 does the same and Esc leaves full screen. Right-click the video for these options. On macOS they are also in the View menu.

- Resolution sets the capture resolution. cdisplay starts with the largest one that runs at 60 fps or more.
- Scaling is Fit, Fill, or Stretch. Fit shows the whole picture, Fill crops it to cover the window, and Stretch distorts it to cover the window.
- Mute turns off the card's audio.
- Float on Top keeps the window above other windows.

cdisplay saves these options and the window position for each input.

## Recording at the same time

macOS lets several apps read one capture device, so you can record in an app like OBS while you watch in cdisplay. All apps share the device's resolution. If another app is already using the device, cdisplay keeps the resolution that app set.

Windows gives a capture device to one app at a time. While another app uses the device, cdisplay waits for it.

## How it works

On macOS, cdisplay opens the device in one of the device's own formats, so macOS converts nothing. Each frame arrives as an IOSurface. cdisplay marks the frame for immediate display and passes it to an AVSampleBufferDisplayLayer, which gives the same IOSurface to the compositor. cdisplay never copies or queues a frame.

In a test at 1080p and 120 fps, frames reached cdisplay about 13 ms after capture.

On Windows, Media Foundation delivers each frame as a texture on the GPU. The GPU's video processor scales the frame to the size of the window, and a swap chain presents it at the display's next refresh without tearing. A newer frame replaces one that still waits, so cdisplay never queues a frame. The video has a swap chain of its own, apart from the rest of the window, which lets Windows send it to the display without composing the desktop first when the hardware allows it.

## Troubleshooting

If the Resolution menu lists only low resolutions or low frame rates, the card is connected at USB 2 speed. Use a USB 3 cable and plug it into the computer directly.

If the picture has a black border, the source is sending it. Set the screen size in the source's display settings to 100%.

## Limitations

- cdisplay has been tested with one capture card.
- The Windows version is new and has not been tested yet.
- On macOS, two cards of the same model both play the first card's audio.
- A card that is moved to another USB port can lose its saved options.

## License

[Apache License 2.0](LICENSE)
