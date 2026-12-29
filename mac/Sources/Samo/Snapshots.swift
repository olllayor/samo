import AppKit
import SwiftUI

/// Draws the screens into PNG files: `Samo --snapshots FOLDER`.
@MainActor
enum Snapshots {
    static func write(to folder: URL) {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        for dark in [false, true] {
            let look = dark ? "dark" : "light"
            for page in MainView.Page.allCases {
                // tall enough for all the settings
                let height: CGFloat = page == .settings ? 1320 : 720
                save(main(page), height: height, dark: dark, to: folder, "\(page.rawValue.lowercased())-\(look)")
            }
            save(setup(ready: false), dark: dark, to: folder, "setup-\(look)")
        }
        save(setup(ready: true), dark: false, to: folder, "setup-ready")
        for (name, model) in panels() {
            let view = PanelView(model: model()).background(Color(white: 0.75))
            let window = Window(contentRect: NSRect(origin: .zero, size: PanelController.size), styleMask: .borderless, backing: .buffered, defer: false)
            window.contentView = NSHostingView(rootView: view)
            save(window, to: folder, "panel-\(name)")
        }
    }

    /// Far off the screen, and drawn as the active window is.
    private final class Window: NSWindow {
        override var isKeyWindow: Bool { true }
        override var isMainWindow: Bool { true }
        override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
    }

    private static func main(_ page: MainView.Page) -> AnyView {
        var s = Settings()
        s.setupDone = true
        s.languages = ["en", "ru"]
        s.languageOffer = "uz-Latn"
        s.vocabulary = ["Nilufar", "tinyasr", "Samarkand"]
        s.replacements = [Replacement(from: "my address", to: "12 Long Street, Tashkent")]
        let settings = SettingsStore(fixed: s)
        let history = HistoryStore(sample: sample)
        let controller = DictationController(settings: settings, history: history, ready: true)
        return AnyView(MainView(settings: settings, controller: controller, models: controller.models, history: history, page: page))
    }

    private static func setup(ready: Bool) -> AnyView {
        let settings = SettingsStore(fixed: Settings())
        let history = HistoryStore(sample: [])
        let controller = DictationController(settings: settings, history: history, ready: ready)
        return AnyView(MainView(settings: settings, controller: controller, models: controller.models, history: history))
    }

    private static let sample: [Dictation] = [
        ("Can we move the design review to Thursday? I'd like to show the new panel first.", 5.1, 0.14, "Slack", 300),
        ("Remember to ask about the invoice.", 2.4, 0.12, "Notes", 2_400),
        ("Thanks for the quick reply.\nI'll send the final numbers tonight and we can talk about the rest tomorrow morning.", 8.2, 0.17, "Mail", 90_000),
    ].map { text, seconds, wait, app, ago in
        Dictation(date: Date().addingTimeInterval(-Double(ago)), text: text, language: "en", seconds: seconds, wait: wait, app: app)
    }

    /// Made when it is their turn, because the meter shows the last second.
    private static func panels() -> [(String, () -> PanelModel)] {
        func model(_ mode: PanelModel.Mode, live: Bool = true, edit: Bool = false, text: String = "", unsure: Int = 0) -> PanelModel {
            let m = PanelModel()
            m.reset(edit: edit)
            m.mode = mode
            m.isLive = live
            m.show(text, unsure: unsure)
            if live {
                let voice = (0..<200).map { Float(abs(sin(Double($0) * 0.21) * sin(Double($0) * 0.047))) * 0.9 }
                m.add(voice, at: Date().timeIntervalSinceReferenceDate - 3)
            }
            return m
        }
        let long = "Can we move the design review to Thursday? I'd like to show the new panel first, and I still need a day for the settings, because the languages are not where people look for them. If that works for you, I'll tell the others"
        func handsFree() -> PanelModel {
            let m = model(.handsFree, text: "Can we move the design review to Thursday? I'd like to show", unsure: 5)
            m.language = "en"
            return m
        }
        return [
            ("starting", { model(.recording, live: false) }),
            ("listening", { model(.recording) }),
            ("text", { model(.recording, text: "Can we move the design review to Thursday", unsure: 11) }),
            ("long", { model(.recording, text: long, unsure: 6) }),
            ("side", {
                let m = model(.recording, text: long, unsure: 6)
                m.spot = PanelSpot(place: .right)
                return m
            }),
            ("handsfree", handsFree),
            ("finishing", { model(.finishing, text: "Can we move the design review to Thursday?") }),
            ("edit", { model(.recording, edit: true) }),
            ("cancelled", { model(.message("Cancelled", action: "Undo")) }),
            ("learned", { model(.message("Learned “Nilufar”", action: "Undo")) }),
            ("language", { model(.message("You also speak Uzbek (Latin)", action: "Add")) }),
            ("message", { model(.message("A password field is active. Copied instead.", action: nil)) }),
        ]
    }

    private static func save(_ view: AnyView, height: CGFloat = 720, dark: Bool, to folder: URL, _ name: String) {
        let window = Window()
        window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        AppDelegate.fill(window, with: view.environment(\.controlActiveState, .key), height: height)
        save(window, to: folder, name)
    }

    private static func save(_ window: NSWindow, to folder: URL, _ name: String) {
        window.isReleasedWhenClosed = false
        window.setFrameOrigin(NSPoint(x: -5000, y: -5000))
        window.orderFrontRegardless()
        RunLoop.main.run(until: Date().addingTimeInterval(0.4)) // layout and the first frames
        // the view around the content has the title bar and the background
        if let view = window.contentView?.superview ?? window.contentView,
           let image = view.bitmapImageRepForCachingDisplay(in: view.bounds) {
            view.cacheDisplay(in: view.bounds, to: image)
            try? image.representation(using: .png, properties: [:])?.write(to: folder.appendingPathComponent(name + ".png"))
        }
        window.close()
    }
}
