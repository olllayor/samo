import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private let settings = SettingsStore()
    private lazy var controller = DictationController(settings: settings)
    private var statusItem: NSStatusItem!
    private var window: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.mainMenu = Self.mainMenu()
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        let menu = NSMenu()
        menu.delegate = self
        statusItem.menu = menu
        showIcon(.idle)
        controller.onPhase = { [weak self] in self?.showIcon($0) }
        controller.start()
        if !settings.value.setupDone { openWindow() }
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
            w.center()
            w.setFrameAutosaveName("main")
            window = w
        }
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }

    /// Snapshots use it too, so that they show the real window.
    static func fill(_ w: NSWindow, with view: some View, height: CGFloat = 620) {
        w.title = "samo" // before the content, which replaces it with the name of the page
        w.contentViewController = NSHostingController(rootView: view)
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        w.isReleasedWhenClosed = false
        w.setContentSize(NSSize(width: 820, height: height))
    }

    /// Never visible for a menu bar app, but the settings text fields need it for copy, paste and undo.
    private static func mainMenu() -> NSMenu {
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        edit.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        let item = NSMenuItem()
        item.submenu = edit
        let main = NSMenu()
        main.addItem(item)
        return main
    }
}
