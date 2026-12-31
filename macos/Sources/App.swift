import AppKit
import AVFoundation

@main
final class App: NSObject, NSApplicationDelegate, NSMenuDelegate {
    static func main() {
        let app = App()
        NSApplication.shared.delegate = app
        NSApplication.shared.run()
    }

    private let discovery = AVCaptureDevice.DiscoverySession(
        deviceTypes: [.external], mediaType: .video, position: .unspecified)
    private let status = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private let viewMenu = NSMenuItem(title: "View", action: nil, keyEquivalent: "")
    private var viewers: [String: Viewer] = [:] {
        didSet { viewMenu.isHidden = viewers.isEmpty }
    }

    /// The inputs to show, saved across launches. Until the user chooses, this is every connected device.
    private var inputs: [String] {
        get { UserDefaults.standard.stringArray(forKey: "inputs") ?? discovery.devices.map(\.uniqueID) }
        set { UserDefaults.standard.set(newValue, forKey: "inputs") }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSWindow.allowsAutomaticWindowTabbing = false
        NSApp.mainMenu = mainMenu()
        status.button?.image = NSImage(systemSymbolName: "play.display", accessibilityDescription: "cdisplay")
        status.menu = NSMenu()
        status.menu?.delegate = self

        let center = NotificationCenter.default
        for name in [AVCaptureDevice.wasConnectedNotification, AVCaptureDevice.wasDisconnectedNotification] {
            center.addObserver(forName: name, object: nil, queue: .main) { _ in self.sync() }
        }
        center.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { self.closed($0) }

        AVCaptureDevice.requestAccess(for: .video) { granted in
            AVCaptureDevice.requestAccess(for: .audio) { _ in
                DispatchQueue.main.async { granted ? self.sync() : self.explainAccess() }
            }
        }
    }

    /// Opens the chosen inputs that are connected and closes the rest.
    private func sync() {
        let wanted = discovery.devices.filter { inputs.contains($0.uniqueID) }
        for (id, viewer) in viewers where !wanted.contains(where: { $0.uniqueID == id }) {
            viewers[id] = nil
            viewer.close()
        }
        for device in wanted where viewers[device.uniqueID] == nil {
            viewers[device.uniqueID] = Viewer(device: device)
        }
    }

    /// Closing a window by hand deselects its input.
    private func closed(_ notification: Notification) {
        guard let viewer = notification.object as? Viewer, viewers[viewer.id] === viewer else { return }
        viewers[viewer.id] = nil
        inputs.removeAll { $0 == viewer.id }
    }

    @objc private func toggle(_ item: NSMenuItem) {
        let id = item.representedObject as! String
        inputs = inputs.contains(id) ? inputs.filter { $0 != id } : inputs + [id]
        sync()
    }

    private func explainAccess() {
        let alert = NSAlert()
        alert.messageText = "cdisplay needs camera access"
        alert.informativeText = "macOS treats capture devices as cameras. Allow cdisplay in the Camera section of Privacy & Security, then open it again."
        alert.addButton(withTitle: "Open System Settings")
        alert.addButton(withTitle: "Quit")
        if alert.runModal() == .alertFirstButtonReturn {
            NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera")!)
        }
        NSApp.terminate(nil)
    }

    // MARK: Menus

    /// Fills the Inputs menu and the menu bar extra with the connected devices,
    /// and the View menu with the front viewer's controls.
    func menuNeedsUpdate(_ menu: NSMenu) {
        if menu == viewMenu.submenu {
            NSApp.orderedWindows.lazy.compactMap { $0 as? Viewer }.first?.menuNeedsUpdate(menu)
            return
        }
        menu.removeAllItems()
        for (index, device) in discovery.devices.enumerated() {
            let item = menu.addItem(
                withTitle: device.localizedName, action: #selector(toggle), keyEquivalent: index < 9 ? "\(index + 1)" : "")
            item.representedObject = device.uniqueID
            item.state = viewers[device.uniqueID] == nil ? .off : .on
        }
        if menu.items.isEmpty {
            menu.addItem(withTitle: "No Inputs Connected", action: nil, keyEquivalent: "")
        }
    }

    private func mainMenu() -> NSMenu {
        let app = NSMenu()
        app.addItem(withTitle: "About cdisplay", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: "Hide cdisplay", action: #selector(NSApplication.hide), keyEquivalent: "h")
        app.addItem(withTitle: "Hide Others", action: #selector(NSApplication.hideOtherApplications), keyEquivalent: "h")
            .keyEquivalentModifierMask = [.command, .option]
        app.addItem(withTitle: "Show All", action: #selector(NSApplication.unhideAllApplications), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: "Quit cdisplay", action: #selector(NSApplication.terminate), keyEquivalent: "q")

        let inputs = NSMenu(title: "Inputs")
        inputs.delegate = self
        viewMenu.submenu = NSMenu(title: "View")
        viewMenu.submenu?.delegate = self
        viewMenu.isHidden = true

        // macOS adds its tiling and Move to Display items to the Window menu itself.
        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize), keyEquivalent: "m")
        window.addItem(withTitle: "Zoom", action: #selector(NSWindow.performZoom), keyEquivalent: "")
        window.addItem(withTitle: "Close", action: #selector(NSWindow.performClose), keyEquivalent: "w")
        NSApp.windowsMenu = window

        let main = NSMenu()
        main.addItem(withTitle: "", action: nil, keyEquivalent: "").submenu = app
        main.addItem(withTitle: "", action: nil, keyEquivalent: "").submenu = inputs
        main.addItem(viewMenu)
        main.addItem(withTitle: "", action: nil, keyEquivalent: "").submenu = window
        return main
    }
}
