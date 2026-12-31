import AVFoundation
import CoreMediaIO

/// Shows one capture device in a display layer.
///
/// Each frame reaches the compositor as the IOSurface the driver delivered.
/// Capture never copies, converts or queues a frame.
///
/// macOS lets several apps read one capture device, and they all share its
/// format. Capture changes the format only when no other app is using the
/// device or when the user picks one.
final class Capture: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    let device: AVCaptureDevice
    let layer = AVSampleBufferDisplayLayer()
    /// The fastest format the device offers at each resolution, largest first.
    let formats: [AVCaptureDevice.Format]
    var hasAudio: Bool { !audio.connections.isEmpty }
    /// Called on the main queue when the size of the incoming video changes.
    var onResize: ((CGSize) -> Void)?

    var muted: Bool {
        didSet {
            UserDefaults.standard.set(muted, forKey: "muted." + device.uniqueID)
            audio.volume = muted ? 0 : 1
        }
    }

    private let session = AVCaptureSession()
    private let output = AVCaptureVideoDataOutput()
    private let audio = AVCaptureAudioPreviewOutput()
    private let queue = DispatchQueue(label: "capture", qos: .userInteractive)
    private var size = CGSize.zero
    /// Keeps the display awake and timers precise while video is showing.
    private let activity = ProcessInfo.processInfo.beginActivity(
        options: [.idleDisplaySleepDisabled, .latencyCritical, .userInitiated], reason: "Showing live video")

    init(device: AVCaptureDevice) {
        self.device = device
        formats = Dictionary(grouping: device.formats, by: \.resolution).values
            .compactMap { $0.max { ($0.fps, $0.isRaw ? 1 : 0) < ($1.fps, $1.isRaw ? 1 : 0) } }
            .sorted { $0.pixels > $1.pixels }
        muted = UserDefaults.standard.bool(forKey: "muted." + device.uniqueID)

        if let input = try? AVCaptureDeviceInput(device: device), session.canAddInput(input) {
            session.addInput(input)
        }
        session.addOutput(output)
        session.addOutput(audio)
        audio.volume = muted ? 0 : 1

        super.init()
        output.setSampleBufferDelegate(self, queue: queue)
        attachAudio()
        NotificationCenter.default.addObserver(
            self, selector: #selector(attachAudio), name: AVCaptureDevice.wasConnectedNotification, object: nil)

        // Prefer the user's last pick, then the largest format that runs at 60 fps or more.
        let saved = UserDefaults.standard.string(forKey: "format." + device.uniqueID)
        let preferred = formats.first { $0.resolution == saved }
            ?? formats.max { (min($0.fps, 60), $0.pixels, $0.fps) < (min($1.fps, 60), $1.pixels, $1.fps) }
        start(device.isRunning ? nil : preferred)
    }

    /// Adds the card's audio to the session. The audio is a separate device whose ID
    /// contains the card's name, and it can connect after the video does.
    @objc private func attachAudio() {
        let microphones = AVCaptureDevice.DiscoverySession(
            deviceTypes: [.microphone], mediaType: .audio, position: .unspecified).devices
        if !hasAudio, let source = microphones.first(where: { $0.uniqueID.contains(device.localizedName) }),
           let input = try? AVCaptureDeviceInput(device: source), session.canAddInput(input) {
            session.addInput(input)
        }
    }

    func select(_ format: AVCaptureDevice.Format) {
        UserDefaults.standard.set(format.resolution, forKey: "format." + device.uniqueID)
        start(format)
    }

    func stop() {
        queue.async { [session] in session.stopRunning() }
        ProcessInfo.processInfo.endActivity(activity)
    }

    /// Starts the session. Switches the device to `format`, or keeps its current format when `format` is nil.
    private func start(_ format: AVCaptureDevice.Format?) {
        queue.async { [self] in
            // Starting while locked keeps the session from picking a format of its own.
            let locked = (try? device.lockForConfiguration()) != nil
            if locked, let format, let range = format.videoSupportedFrameRateRanges.max(by: { $0.maxFrameRate < $1.maxFrameRate }) {
                device.activeFormat = format
                device.activeVideoMinFrameDuration = range.minFrameDuration
                device.activeVideoMaxFrameDuration = range.minFrameDuration
            }
            // Raw formats pass through unchanged. The system decodes compressed ones.
            output.videoSettings = device.activeFormat.isRaw ? [:] : nil
            session.startRunning()
            if locked { device.unlockForConfiguration() }
        }
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput buffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        // Show the frame now rather than at its timestamp.
        buffer.sampleAttachments[0][.displayImmediately] = true
        let renderer = layer.sampleBufferRenderer
        if renderer.status == .failed {
            renderer.flush()
            self.output.videoSettings = nil // The layer can't show this format, so the system converts it.
        }
        renderer.enqueue(buffer)

        if let dimensions = buffer.formatDescription?.dimensions,
           case let size = CGSize(width: Int(dimensions.width), height: Int(dimensions.height)), size != self.size {
            self.size = size
            DispatchQueue.main.async { self.onResize?(size) }
        }
    }
}

extension AVCaptureDevice.Format {
    var pixels: Int { Int(formatDescription.dimensions.width) * Int(formatDescription.dimensions.height) }
    var resolution: String { "\(formatDescription.dimensions.width) × \(formatDescription.dimensions.height)" }
    var fps: Int { Int((videoSupportedFrameRateRanges.map(\.maxFrameRate).max() ?? 0).rounded()) }
    /// Whether the format is uncompressed and needs no decoding.
    var isRaw: Bool { CVPixelFormatDescriptionCreateWithPixelFormatType(nil, formatDescription.mediaSubType.rawValue) != nil }
}

extension AVCaptureDevice {
    /// Whether an app is capturing from the device. AVFoundation's
    /// `isInUseByAnotherApplication` stays false for capture cards, so this asks CoreMediaIO.
    var isRunning: Bool {
        func read<T>(_ selector: Int, of object: CMIOObjectID, as value: T) -> [T] {
            var address = CMIOObjectPropertyAddress(
                mSelector: CMIOObjectPropertySelector(selector),
                mScope: CMIOObjectPropertyScope(kCMIOObjectPropertyScopeGlobal),
                mElement: CMIOObjectPropertyElement(kCMIOObjectPropertyElementMain))
            var size: UInt32 = 0, used: UInt32 = 0
            CMIOObjectGetPropertyDataSize(object, &address, 0, nil, &size)
            var values = [T](repeating: value, count: Int(size) / MemoryLayout<T>.stride)
            CMIOObjectGetPropertyData(object, &address, 0, nil, size, &used, &values)
            return values
        }
        return read(kCMIOHardwarePropertyDevices, of: CMIOObjectID(kCMIOObjectSystemObject), as: CMIOObjectID(0)).contains {
            read(kCMIODevicePropertyDeviceUID, of: $0, as: "" as CFString).first as String? == uniqueID
                && read(kCMIODevicePropertyDeviceIsRunningSomewhere, of: $0, as: UInt32(0)).first == 1
        }
    }
}
