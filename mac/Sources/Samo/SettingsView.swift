import ServiceManagement
import SwiftUI

struct SettingsView: View {
    @ObservedObject var settings: SettingsStore
    @ObservedObject var controller: DictationController
    @ObservedObject var models: ModelStore
    @State private var opensAtLogin = SMAppService.mainApp.status == .enabled

    var body: some View {
        Form {
            if !controller.isSetUp { setup }
            dictation
            languages
            writing
        }
        .formStyle(.grouped)
        .frame(width: 500, height: 620)
    }

    private var setup: some View {
        Section("Setup") {
            step("Microphone", "To hear you while you hold the key.", done: controller.microphoneAllowed,
                 action: controller.askForMicrophone)
            step("Accessibility", "To notice the key in other apps and to paste the text.", done: controller.accessibilityAllowed,
                 action: controller.askForAccessibility)
            LabeledContent {
                if let progress = models.progress {
                    ProgressView(value: progress).frame(width: 120)
                } else if controller.engineReady {
                    checkmark
                } else if models.problem != nil {
                    Button("Try again", action: controller.configure)
                } else {
                    ProgressView().controlSize(.small)
                }
            } label: {
                Text("Language model")
                Text(models.problem ?? controller.problem ?? "Downloaded once, then samo works offline.")
            }
        }
    }

    private var dictation: some View {
        Section {
            Picker("Key", selection: $settings.value.key) {
                ForEach(HotKey.allCases) { Text($0.name).tag($0) }
            }
            Toggle("Show the text while speaking", isOn: $settings.value.preview)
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
            Text("Hold the key, speak, let go. Tap it twice to record hands-free, then once to stop. Escape cancels.")
        }
    }

    private var languages: some View {
        Section {
            ForEach(settings.value.languages, id: \.self) { code in
                LabeledContent(models.name(of: code)) {
                    Button("Remove") { settings.value.languages.removeAll { $0 == code } }
                        .disabled(settings.value.languages.count == 1)
                }
            }
            Menu("Add a language") {
                ForEach(models.languages.filter { !settings.value.languages.contains($0.code) }, id: \.self) { language in
                    Button(language.name) { settings.value.languages.append(language.code) }
                }
            }
        } header: {
            Text("Languages")
        } footer: {
            Text("With several languages, samo listens for which one you speak, once per dictation. Fewer is more reliable.")
        }
    }

    private var writing: some View {
        Section("Writing") {
            Toggle("Leave out “um” and “uh” (English)", isOn: $settings.value.removeFillers)
            Toggle("“New line” and “new paragraph” break the line (English)", isOn: $settings.value.spokenLineBreaks)
            TextField("Names and terms to listen for", text: $settings.value.vocabulary, prompt: Text("Kubernetes, tinyasr"), axis: .vertical)
                .lineLimit(1...4)
            ForEach($settings.value.replacements) { $replacement in
                HStack {
                    TextField("Heard", text: $replacement.from, prompt: Text("Heard"))
                    Image(systemName: "arrow.right").foregroundStyle(.secondary)
                    TextField("Written", text: $replacement.to, prompt: Text("Written"))
                    Button("Remove", systemImage: "minus.circle") {
                        settings.value.replacements.removeAll { $0.id == replacement.id }
                    }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.borderless)
                }
                .labelsHidden()
            }
            Button("Add a replacement") { settings.value.replacements.append(Replacement()) }
        }
    }

    private var checkmark: some View {
        Image(systemName: "checkmark.circle.fill").foregroundStyle(.green).accessibilityLabel("Done")
    }

    private func step(_ title: String, _ reason: String, done: Bool, action: @escaping () -> Void) -> some View {
        LabeledContent {
            if done { checkmark } else { Button("Allow…", action: action) }
        } label: {
            Text(title)
            Text(reason)
        }
    }
}
