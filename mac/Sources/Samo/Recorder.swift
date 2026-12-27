import AVFoundation
import CoreAudio

/// The microphone as mono 16 kHz samples. It is only on during a dictation.
///
/// Turning a microphone on takes a moment, so all of that happens on a queue of its own and the app never waits for
/// it. Every callback comes on that queue, in order.
final class Recorder {
    struct Callbacks {
        /// The microphone delivers: from here on nothing is missed.
        var onLive: () -> Void
        /// Samples, and how loud they are (0...1) in short steps, for the meter.
        var onAudio: (_ samples: UnsafeBufferPointer<Float>, _ levels: [Float]) -> Void
        /// The recording is complete. Only after `finish`.
        var onDone: () -> Void
        var onFailure: (Error) -> Void
    }

    enum Failure: LocalizedError {
        case noMicrophone
        var errorDescription: String? { "No microphone was found." }
    }

    /// Words often end a little after the key comes up.
    private static let tail: TimeInterval = 0.08

    let queue = DispatchQueue(label: "samo.recorder", qos: .userInteractive)
    private let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false)!

    // All below: only on `queue`.
    private var engine: AVAudioEngine?
    private var observer: NSObjectProtocol?
    private var callbacks: Callbacks?
    private var microphone: String?
    private var session = 0
    private var live = false
    private var restarts = 0
    private var end: TimeInterval?

    /// `before` runs on the queue just ahead of the recording.
    func start(microphone: String?, before: @escaping () -> Void, callbacks: Callbacks) {
        queue.async { [self] in
            close()
            session += 1
            self.callbacks = callbacks
            self.microphone = microphone
            live = false
            restarts = 0
            end = nil
            before()
            open()
        }
    }

    /// The key came up at `time` (system uptime). The microphone hands over audio in pieces of up to 100 ms, so this waits
    /// for the piece that has the moment of the release, and no longer.
    func finish(at time: TimeInterval) {
        queue.async { [self] in
            guard callbacks != nil else { return }
            end = time + Self.tail
            let mine = session
            queue.asyncAfter(deadline: .now() + 0.4) { [self] in // the microphone stopped answering
                if session == mine { complete() }
            }
        }
    }

    /// Ends without `onDone`. `after` runs on the queue once no more audio can come.
    func cancel(after: @escaping () -> Void) {
        queue.async { [self] in
            close()
            after()
        }
    }

    private func complete() {
        guard let done = callbacks?.onDone else { return }
        close()
        done()
    }

    private func close() {
        stopEngine()
        callbacks = nil
        session += 1
    }

    private func stopEngine() {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        observer = nil
        engine?.inputNode.removeTap(onBus: 0)
        engine?.stop()
        engine = nil
    }

    private func open() {
        do {
            // a new engine each time, so that it uses the devices there are now
            let engine = AVAudioEngine()
            let input = engine.inputNode
            // when this fails, the default microphone records, as it does when the chosen one is not plugged in
            if var device = AudioInput.device(for: microphone), let unit = input.audioUnit {
                AudioUnitSetProperty(unit, kAudioOutputUnitProperty_CurrentDevice, kAudioUnitScope_Global, 0,
                                     &device, UInt32(MemoryLayout<AudioDeviceID>.size))
            }
            let native = input.outputFormat(forBus: 0)
            guard native.sampleRate > 0, native.channelCount > 0, let converter = AVAudioConverter(from: native, to: format)
            else { throw Failure.noMicrophone }
            let mine = session
            input.installTap(onBus: 0, bufferSize: 1024, format: native) { [weak self] buffer, time in
                guard let self, let samples = self.convert(buffer, with: converter) else { return }
                let length = Double(buffer.frameLength) / buffer.format.sampleRate
                let heardUntil = time.isHostTimeValid
                    ? AVAudioTime.seconds(forHostTime: time.hostTime) + length : ProcessInfo.processInfo.systemUptime
                self.queue.async { self.deliver(samples, until: heardUntil, session: mine) }
            }
            engine.prepare()
            try engine.start()
            self.engine = engine
            // unplugged, or switched to another sample rate
            observer = NotificationCenter.default.addObserver(
                forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil
            ) { [weak self] _ in
                guard let self else { return }
                self.queue.async { self.reopen(session: mine) }
            }
        } catch {
            let failed = callbacks?.onFailure
            close()
            failed?(error)
        }
    }

    private func reopen(session mine: Int) {
        guard session == mine, engine?.isRunning != true, restarts < 3 else { return }
        restarts += 1
        stopEngine()
        open()
    }

    private func deliver(_ samples: [Float], until time: TimeInterval, session mine: Int) {
        guard session == mine, let callbacks else { return }
        if !live {
            live = true
            callbacks.onLive()
        }
        samples.withUnsafeBufferPointer { callbacks.onAudio($0, Self.levels($0)) }
        if let end, time >= end { complete() }
    }

    /// Loudness of each 20 ms.
    private static func levels(_ samples: UnsafeBufferPointer<Float>) -> [Float] {
        stride(from: 0, to: samples.count, by: 320).map { start in
            let part = samples[start..<min(start + 320, samples.count)]
            let power = part.reduce(0) { $0 + $1 * $1 } / Float(part.count)
            return min(max((10 * log10(max(power, 1e-9)) + 55) / 42, 0), 1)
        }
    }

    private func convert(_ buffer: AVAudioPCMBuffer, with converter: AVAudioConverter) -> [Float]? {
        let ratio = format.sampleRate / buffer.format.sampleRate
        let capacity = AVAudioFrameCount(Double(buffer.frameLength) * ratio) + 64
        guard let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: capacity) else { return nil }
        var given = false
        var error: NSError?
        converter.convert(to: out, error: &error) { _, status in
            // one buffer per call; "no data now" keeps the resampler's state for the next one
            status.pointee = given ? .noDataNow : .haveData
            defer { given = true }
            return given ? nil : buffer
        }
        guard error == nil, out.frameLength > 0, let data = out.floatChannelData?[0] else { return nil }
        return Array(UnsafeBufferPointer(start: data, count: Int(out.frameLength)))
    }
}

/// Which microphone to use.
enum AudioInput {
    static func all() -> [(id: String, name: String)] {
        AVCaptureDevice.DiscoverySession(deviceTypes: [.microphone], mediaType: .audio, position: .unspecified)
            .devices.map { ($0.uniqueID, $0.localizedName) }
    }

    /// The device to switch to. Nil: the system's default is right.
    ///
    /// Without a choice by the user that is the default, unless it is a Bluetooth headset and the Mac has a microphone of
    /// its own. A headset takes long to start listening and drops its music to phone quality while it does.
    static func device(for id: String?) -> AudioDeviceID? {
        if let id, let device = find(id) { return device }
        guard let current = defaultInput(), isBluetooth(current) else { return nil }
        return all().lazy.compactMap { find($0.id) }.first { transport($0) == kAudioDeviceTransportTypeBuiltIn }
    }

    private static func isBluetooth(_ device: AudioDeviceID) -> Bool {
        [kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE].contains(transport(device))
    }

    private static func address(_ selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress(
            mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    }

    private static func defaultInput() -> AudioDeviceID? {
        var address = address(kAudioHardwarePropertyDefaultInputDevice)
        var device = AudioDeviceID(0)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        let status = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device)
        return status == noErr && device != 0 ? device : nil
    }

    private static func find(_ id: String) -> AudioDeviceID? {
        var address = address(kAudioHardwarePropertyTranslateUIDToDevice)
        var uid = id as CFString
        var device = AudioDeviceID(0)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        let status = withUnsafeMutablePointer(to: &uid) {
            AudioObjectGetPropertyData(
                AudioObjectID(kAudioObjectSystemObject), &address, UInt32(MemoryLayout<CFString>.size), $0, &size, &device)
        }
        return status == noErr && device != 0 ? device : nil
    }

    private static func transport(_ device: AudioDeviceID) -> UInt32 {
        var address = address(kAudioDevicePropertyTransportType)
        var type: UInt32 = 0
        var size = UInt32(MemoryLayout<UInt32>.size)
        AudioObjectGetPropertyData(device, &address, 0, nil, &size, &type)
        return type
    }
}
