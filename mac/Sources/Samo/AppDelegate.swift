import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate, NSWindowDelegate {
    private let settings = SettingsStore()
    private lazy var controller = DictationController(settings: settings)
    private var statusItem: NSStatusItem!
    private var window: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let alone = quitOtherCopies()
        NSApp.mainMenu = Self.mainMenu()
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        let menu = NSMenu()
        menu.delegate = self
        statusItem.menu = menu
        showIcon(.idle)
        controller.onPhase = { [weak self] in self?.showIcon($0) }
        controller.start(alone: alone)
        // the second: after an update from a version that shared nothing, the user has to hear about it
        if !settings.value.setupDone || (settings.value.shareUse == nil && Usage.url != nil) { openWindow() }
    }

    func applicationWillTerminate(_ notification: Notification) {
        controller.usage.close()
    }

    /// After an update or a move to Applications the old copy may still run. Both would react to the key.
    /// Returns whether there was none.
    private func quitOtherCopies() -> Bool {
        guard let id = Bundle.main.bundleIdentifier else { return true }
        let others = NSRunningApplication.runningApplications(withBundleIdentifier: id).filter { $0 != .current }
        others.forEach { $0.terminate() }
        return others.isEmpty
    }

    private func showIcon(_ phase: DictationController.Phase) {
        let name = switch phase {
        case .idle: "waveform"
        case .recording: "waveform.circle.fill"
        case .finishing: "ellipsis.circle"
        }
        statusItem.button?.image = NSImage(systemSymbolName: name, accessibilityDescription: "samo")
    }

    /// Opening the app again, from Spotlight or the Finder, shows its window.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        openWindow()
        return true
    }

    // MARK: Menu, rebuilt each time it opens

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        let status = NSMenuItem(title: controller.statusLine, action: nil, keyEquivalent: "")
        status.isEnabled = false
        menu.addItem(status)
        let recent = controller.history.items.prefix(5)
        if !recent.isEmpty {
            menu.addItem(.separator())
            let title = NSMenuItem(title: "Copy a recent dictation", action: nil, keyEquivalent: "")
            title.isEnabled = false
            menu.addItem(title)
            for dictation in recent {
                let line = dictation.text.replacingOccurrences(of: "\n", with: " ")
                let item = NSMenuItem(
                    title: line.count > 50 ? line.prefix(50) + "…" : line, action: #selector(copyRecent), keyEquivalent: "")
                item.target = self
                item.representedObject = dictation.text
                menu.addItem(item)
            }
        }
        menu.addItem(.separator())
        let open = NSMenuItem(title: "Open samo…", action: #selector(openWindow), keyEquivalent: ",")
        open.target = self
        menu.addItem(open)
        let about = NSMenuItem(title: "About samo", action: #selector(showAbout), keyEquivalent: "")
        about.target = self
        menu.addItem(about)
        menu.addItem(NSMenuItem(title: "Quit samo", action: #selector(NSApplication.terminate), keyEquivalent: "q"))
    }

    @objc private func copyRecent(_ item: NSMenuItem) {
        guard let text = item.representedObject as? String else { return }
        Inserter.copy(text)
    }

    @objc private func openWindow() {
        if window == nil {
            let view = MainView(
                settings: settings, controller: controller, models: controller.models, history: controller.history)
            let w = NSWindow()
            Self.fill(w, with: view)
            w.delegate = self
            w.center()
            w.setFrameAutosaveName("main")
            window = w
        }
        NSApp.setActivationPolicy(.regular) // in the Dock and the app switcher while the window is open
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }

    func windowWillClose(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)
    }

    @objc private func showAbout() {
        NSApp.activate(ignoringOtherApps: true)
        NSApp.orderFrontStandardAboutPanel(nil)
    }

    /// Snapshots use it too, so that they show the real window.
    static func fill(_ w: NSWindow, with view: some View, height: CGFloat = 720) {
        w.title = "samo" // before the content, which replaces it with the name of the page
        w.contentViewController = NSHostingController(rootView: view)
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        w.isReleasedWhenClosed = false
        w.setContentSize(NSSize(width: 820, height: height))
    }

    /// Shown while the window is open. The text fields need the Edit menu for copy, paste and undo.
    private static func mainMenu() -> NSMenu {
        let app = NSMenu(title: "samo")
        app.addItem(withTitle: "About samo", action: #selector(showAbout), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: "Hide samo", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(.separator())
        app.addItem(withTitle: "Quit samo", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
        edit.addItem(.separator())
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")

        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        window.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")

        let main = NSMenu()
        for menu in [app, edit, window] {
            let item = NSMenuItem()
            item.submenu = menu
            main.addItem(item)
        }
        return main
    }
}
