import ServiceManagement
import SwiftUI

struct SettingsView: View {
    @ObservedObject var settings: SettingsStore
    @ObservedObject var controller: DictationController
    @ObservedObject var models: ModelStore
    @ObservedObject var history: HistoryStore
    @State private var opensAtLogin = SMAppService.mainApp.status == .enabled
    @State private var microphones = AudioInput.all()
    @State private var asksToDelete = false

    var body: some View {
        Form {
            Section {
                Picker("Key", selection: $settings.value.key) {
                    ForEach(HotKey.allCases) { Text($0 == .fn ? $0.name : "\($0.name) \($0.symbol)").tag($0) }
                }
                if settings.value.key == .fn {
                    Text("In System Settings, Keyboard, set “Press 🌐 key to” to “Do Nothing”, or macOS reacts to it too.")
                        .font(.callout).foregroundStyle(.secondary)
                }
                Picker("Microphone", selection: $settings.value.microphone) {
                    Text("Automatic").tag(String?.none)
                    ForEach(microphones, id: \.id) { Text($0.name).tag(String?.some($0.id)) }
                }
                Toggle("Sounds when listening starts and stops", isOn: $settings.value.sounds)
                Toggle("Open samo at login", isOn: $opensAtLogin)
                    .onChange(of: opensAtLogin) { _, on in
                        do {
                            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
                        } catch {
                            opensAtLogin = SMAppService.mainApp.status == .enabled
                        }
                    }
            } header: {
                Text("Dictation")
            } footer: {
                Footnote("Automatic is the Mac's input device, but its built-in microphone instead of a Bluetooth headset, which starts slower and drops to phone quality.")
            }

            Section {
                LanguagePicker(settings: settings, models: models)
                if let progress = models.progress { ProgressView("Downloading…", value: progress) }
                if let problem = models.problem ?? controller.problem {
                    LabeledContent(problem) { Button("Try again", action: controller.configure) }
                }
            } header: {
                Text("Languages")
            } footer: {
                Footnote("With several, samo hears which one you speak, once for each dictation. Fewer is more reliable.")
            }

            Section {
                Toggle("Show the text while speaking", isOn: $settings.value.preview)
                Picker("Position", selection: Binding(
                    get: { settings.value.place }, set: { settings.value.spot = PanelSpot(place: $0) }
                )) {
                    Text("Bottom of the screen").tag(PanelPlace.bottom)
                    Text("Top of the screen").tag(PanelPlace.top)
                    Text("Left edge").tag(PanelPlace.left)
                    Text("Right edge").tag(PanelPlace.right)
                }
            } header: {
                Text("Panel")
            } footer: {
                Footnote("You can also drag the panel to any edge while you dictate. It stays where you leave it.")
            }

            Section {
                Toggle("Leave out “um” and doubled words", isOn: $settings.value.removeFillers)
                Toggle("“New line”, “new paragraph” and “scratch that” are commands", isOn: $settings.value.spokenCommands)
                Toggle(isOn: $settings.value.polish) {
                    Text("Repair grammar and false starts")
                    if case .unavailable(let reason) = Polisher.availability {
                        Text(reason)
                    } else {
                        Text("Uses the language model in macOS, on this Mac. Makes you wait a little longer.")
                    }
                }
                .disabled(Polisher.availability != .ready && !settings.value.polish)
                Toggle("Leave out the last full stop in chat apps", isOn: $settings.value.casualChat)
            } header: {
                Text("Writing")
            } footer: {
                Footnote("The first two are for English. To change text you already have, select it, hold Shift and the key, and say how.")
            }

            Section {
                Toggle("Listen for names in the window in front", isOn: $settings.value.screenNames)
                Toggle("Learn names when I correct them", isOn: $settings.value.learnCorrections)
            } header: {
                Text("Names")
            } footer: {
                Footnote("Both happen on this Mac. What is in the window is used for one dictation and never saved. Learned names are under Words, where you can remove them.")
            }

            Section {
                Picker("Keep dictations", selection: $settings.value.historyDays) {
                    Text("Not at all").tag(0)
                    Text("For 1 day").tag(1)
                    Text("For 30 days").tag(30)
                    Text("For a year").tag(365)
                }
                LabeledContent("\(history.items.count) kept") {
                    Button("Delete all…", role: .destructive) { asksToDelete = true }.disabled(history.items.isEmpty)
                }
            } header: {
                Text("History")
            } footer: {
                Footnote("Only the text, in a file on this Mac. Your voice is never saved.")
            }

            if Usage.url != nil {
                Section {
                    Toggle("Help make samo better", isOn: Binding(
                        get: { settings.value.countUse == true }, set: { settings.value.countUse = $0 }
                    ))
                } header: {
                    Text("Usage")
                } footer: {
                    Footnote("Shares how much samo is used, how far the setup got, and when it fails or freezes, with a random number, the region of this Mac, and the versions of samo and macOS. Never what you say or write, or in which apps.")
                }
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Settings")
        .onAppear { microphones = AudioInput.all() }
        .confirmationDialog("Delete all dictations?", isPresented: $asksToDelete) {
            Button("Delete", role: .destructive, action: history.removeAll)
        } message: {
            Text("This can't be undone.")
        }
    }
}
