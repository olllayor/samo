import AVFoundation

/// The microphone as mono 16 kHz samples. The microphone is only on during a dictation.
final class Recorder {
    /// Called on an audio thread: the samples and how loud they are (0...1).
    var onAudio: (UnsafeBufferPointer<Float>, Float) -> Void = { _, _ in }

    private var engine: AVAudioEngine?
    private let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false)!

    func start() throws {
        stop()
        // a new engine each time picks up the input device that is the default now
        let engine = AVAudioEngine()
        let input = engine.inputNode
        let native = input.outputFormat(forBus: 0)
        guard native.sampleRate > 0, native.channelCount > 0, let converter = AVAudioConverter(from: native, to: format)
        else { throw Failure.noMicrophone }
        input.installTap(onBus: 0, bufferSize: 2048, format: native) { [weak self] buffer, _ in
            self?.convert(buffer, with: converter)
        }
        engine.prepare()
        do {
            try engine.start()
        } catch {
            input.removeTap(onBus: 0)
            throw error
        }
        self.engine = engine
    }

    func stop() {
        guard let engine else { return }
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        self.engine = nil
    }

    enum Failure: LocalizedError {
        case noMicrophone
        var errorDescription: String? { "No microphone was found." }
    }

    private func convert(_ buffer: AVAudioPCMBuffer, with converter: AVAudioConverter) {
        let ratio = format.sampleRate / buffer.format.sampleRate
        let capacity = AVAudioFrameCount(Double(buffer.frameLength) * ratio) + 64
        guard let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: capacity) else { return }
        var given = false
        var error: NSError?
        converter.convert(to: out, error: &error) { _, status in
            // one buffer per call; "no data now" keeps the resampler's state for the next one
            status.pointee = given ? .noDataNow : .haveData
            defer { given = true }
            return given ? nil : buffer
        }
        guard error == nil, out.frameLength > 0, let data = out.floatChannelData?[0] else { return }
        let samples = UnsafeBufferPointer(start: data, count: Int(out.frameLength))
        let power = samples.reduce(0) { $0 + $1 * $1 } / Float(samples.count)
        let decibels = 10 * log10(max(power, 1e-9))
        onAudio(samples, min(max((decibels + 55) / 45, 0), 1))
    }
}
