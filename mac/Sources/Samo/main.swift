import AppKit

let app = NSApplication.shared
if let i = CommandLine.arguments.firstIndex(of: "--snapshots"), CommandLine.arguments.count > i + 1 {
    // for looking at the design: draws every screen into PNG files, with made-up content, and quits
    MainActor.assumeIsolated { Snapshots.write(to: URL(fileURLWithPath: CommandLine.arguments[i + 1])) }
    exit(0)
}
if let i = CommandLine.arguments.firstIndex(of: "--polish"), CommandLine.arguments.count > i + 1 {
    // for trying the language model on a text
    Task {
        let start = Date()
        let text = await Polisher.polish(CommandLine.arguments[i + 1])
        print(Polisher.availability, String(format: "%.2f s", Date().timeIntervalSince(start)))
        print(text)
        exit(0)
    }
    RunLoop.main.run()
}
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory) // menu bar only, no Dock icon
app.run()
