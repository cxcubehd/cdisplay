import AppKit
import AVFoundation

/// A window that shows one input with no border.
final class Viewer: NSWindow, NSWindowDelegate, NSMenuDelegate {
    let id: String
    private let capture: Capture
    private var videoSize = CGSize(width: 16, height: 9)
    private var idle: Timer?
    private let scalings: KeyValuePairs<String, AVLayerVideoGravity> = [
        "Fit": .resizeAspect, "Fill": .resizeAspectFill, "Stretch": .resize,
    ]

    init(device: AVCaptureDevice) {
        id = device.uniqueID
        capture = Capture(device: device)
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 960, height: 540),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        title = device.localizedName
        backgroundColor = .black
        collectionBehavior = .fullScreenPrimary
        isMovableByWindowBackground = true
        isReleasedWhenClosed = false
        delegate = self

        let view = NSView()
        view.layer = capture.layer
        view.wantsLayer = true
        view.menu = NSMenu()
        view.menu?.delegate = self
        view.addTrackingArea(NSTrackingArea(
            rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self))
        contentView = view

        center()
        setFrameAutosaveName(id) // Restores the input's last window position.
        if let scaling = UserDefaults.standard.string(forKey: "scaling." + id) {
            capture.layer.videoGravity = AVLayerVideoGravity(rawValue: scaling)
        }
        capture.onResize = { [weak self] in
            self?.videoSize = $0
            self?.fit()
        }
        makeKeyAndOrderFront(nil)
        wake()
        if UserDefaults.standard.bool(forKey: "fullscreen." + id) { toggleFullScreen(nil) }
    }

    override func close() {
        idle?.invalidate()
        capture.stop()
        super.close()
    }

    /// Fit locks the window to the video's aspect ratio, so the picture has no bars.
    /// Fill and Stretch let the window take any shape.
    private func fit() {
        guard capture.layer.videoGravity == .resizeAspect else {
            contentResizeIncrements = NSSize(width: 1, height: 1)
            return
        }
        contentAspectRatio = videoSize
        guard !styleMask.contains(.fullScreen), let width = contentView?.frame.width else { return }
        setContentSize(NSSize(width: width, height: width * videoSize.height / videoSize.width))
    }

    // MARK: Title bar and pointer

    private var titlebar: NSView? { standardWindowButton(.closeButton)?.superview?.superview }

    /// Shows the title bar, then hides it and the pointer after the pointer stops moving.
    private func wake() {
        titlebar?.animator().alphaValue = 1
        idle?.invalidate()
        idle = Timer.scheduledTimer(withTimeInterval: 2, repeats: false) { [weak self] _ in self?.rest() }
    }

    private func rest() {
        idle?.invalidate()
        let inside = NSWindow.windowNumber(at: NSEvent.mouseLocation, belowWindowWithWindowNumber: 0) == windowNumber
        // The title bar stays while the pointer is on it. In full screen the system shows and hides it.
        if inside, mouseLocationOutsideOfEventStream.y >= contentLayoutRect.maxY { return wake() }
        if !styleMask.contains(.fullScreen) { titlebar?.animator().alphaValue = 0 }
        if inside { NSCursor.setHiddenUntilMouseMoves(true) }
    }

    override func mouseEntered(with event: NSEvent) { wake() }
    override func mouseMoved(with event: NSEvent) { wake() }
    override func mouseExited(with event: NSEvent) { rest() }

    override func sendEvent(_ event: NSEvent) {
        let onVideo = event.locationInWindow.y < contentLayoutRect.maxY
        if event.type == .leftMouseDown, event.clickCount == 2, onVideo {
            toggleFullScreen(nil)
        } else {
            super.sendEvent(event)
        }
    }

    func windowDidEnterFullScreen(_ notification: Notification) {
        UserDefaults.standard.set(true, forKey: "fullscreen." + id)
    }

    func windowDidExitFullScreen(_ notification: Notification) {
        UserDefaults.standard.set(false, forKey: "fullscreen." + id)
    }

    // MARK: Menu

    /// Fills the View menu or the video's context menu.
    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()

        let formats = NSMenu()
        for format in capture.formats {
            let item = formats.addItem(
                withTitle: "\(format.resolution)  ·  \(format.fps) fps", action: #selector(pick), keyEquivalent: "")
            item.target = self
            item.representedObject = format
            item.state = format.resolution == capture.device.activeFormat.resolution ? .on : .off
        }
        menu.addItem(withTitle: "Resolution", action: nil, keyEquivalent: "").submenu = formats

        let scaling = NSMenu()
        for (title, gravity) in scalings {
            let item = scaling.addItem(withTitle: title, action: #selector(scale), keyEquivalent: "")
            item.target = self
            item.representedObject = gravity
            item.state = gravity == capture.layer.videoGravity ? .on : .off
        }
        menu.addItem(withTitle: "Scaling", action: nil, keyEquivalent: "").submenu = scaling
        menu.addItem(.separator())

        if capture.hasAudio {
            let item = menu.addItem(withTitle: "Mute", action: #selector(mute), keyEquivalent: "")
            item.target = self
            item.state = capture.muted ? .on : .off
        }
        let float = menu.addItem(withTitle: "Float on Top", action: #selector(float), keyEquivalent: "")
        float.target = self
        float.state = level == .floating ? .on : .off

        menu.addItem(.separator())
        let fullScreen = menu.addItem(
            withTitle: styleMask.contains(.fullScreen) ? "Exit Full Screen" : "Enter Full Screen",
            action: #selector(toggleFullScreen), keyEquivalent: "f")
        fullScreen.target = self
        fullScreen.keyEquivalentModifierMask = [.control, .command]
    }

    @objc private func pick(_ item: NSMenuItem) {
        capture.select(item.representedObject as! AVCaptureDevice.Format)
    }

    @objc private func scale(_ item: NSMenuItem) {
        capture.layer.videoGravity = item.representedObject as! AVLayerVideoGravity
        UserDefaults.standard.set(capture.layer.videoGravity.rawValue, forKey: "scaling." + id)
        fit()
    }

    @objc private func mute() { capture.muted.toggle() }
    @objc private func float() { level = level == .floating ? .normal : .floating }
}
