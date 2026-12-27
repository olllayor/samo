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
        if !controller.isSetUp { openSettings() }
    }

    private func showIcon(_ phase: DictationController.Phase) {
        let name = switch phase {
        case .idle: "waveform"
        case .recording: "waveform.circle.fill"
        case .finishing: "ellipsis.circle"
        }
        statusItem.button?.image = NSImage(systemSymbolName: name, accessibilityDescription: "samo")
    }

    // MARK: Menu, rebuilt each time it opens

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        let status = NSMenuItem(title: controller.statusLine, action: nil, keyEquivalent: "")
        status.isEnabled = false
        menu.addItem(status)
        if !controller.recent.isEmpty {
            menu.addItem(.separator())
            let title = NSMenuItem(title: "Copy recent dictation", action: nil, keyEquivalent: "")
            let recent = NSMenu()
            for text in controller.recent {
                let short = text.replacingOccurrences(of: "\n", with: " ").prefix(60)
                let item = NSMenuItem(title: String(short), action: #selector(copyRecent), keyEquivalent: "")
                item.target = self
                item.representedObject = text
                recent.addItem(item)
            }
            title.submenu = recent
            menu.addItem(title)
        }
        menu.addItem(.separator())
        let open = NSMenuItem(title: "Settings…", action: #selector(openSettings), keyEquivalent: ",")
        open.target = self
        menu.addItem(open)
        menu.addItem(NSMenuItem(title: "Quit samo", action: #selector(NSApplication.terminate), keyEquivalent: "q"))
    }

    @objc private func copyRecent(_ item: NSMenuItem) {
        guard let text = item.representedObject as? String else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    @objc private func openSettings() {
        if window == nil {
            let view = SettingsView(settings: settings, controller: controller, models: controller.models)
            let w = NSWindow(contentViewController: NSHostingController(rootView: view))
            w.title = "samo"
            w.styleMask = [.titled, .closable, .miniaturizable]
            w.isReleasedWhenClosed = false
            w.center()
            window = w
        }
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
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
