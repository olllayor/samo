import AVFoundation

/// Two short, quiet tones: rising when samo starts to listen, falling when it stops.
final class Sounds {
    private let start = Sounds.tone(from: 520, to: 780)
    private let stop = Sounds.tone(from: 700, to: 470)

    func playStart() { play(start) }
    func playStop() { play(stop) }

    private func play(_ player: AVAudioPlayer?) {
        player?.currentTime = 0
        player?.play()
    }

    private static func tone(from: Double, to: Double) -> AVAudioPlayer? {
        let rate = 44_100.0
        let count = Int(rate * 0.09)
        var phase = 0.0
        var samples = Data(capacity: count * 2)
        for i in 0..<count {
            let t = Double(i) / Double(count)
            phase += 2 * .pi * (from + (to - from) * t) / rate
            let envelope = sin(.pi * pow(t, 0.6)) // no click at either end
            let value = Int16(sin(phase) * envelope * 0.16 * 32_767)
            withUnsafeBytes(of: value.littleEndian) { samples.append(contentsOf: $0) }
        }
        let player = try? AVAudioPlayer(data: wav(samples, rate: UInt32(rate)))
        player?.prepareToPlay()
        return player
    }

    /// 16-bit mono samples with the header of a WAV file.
    private static func wav(_ samples: Data, rate: UInt32) -> Data {
        var data = Data()
        func text(_ s: String) { data.append(contentsOf: s.utf8) }
        func number<T: FixedWidthInteger>(_ n: T) { withUnsafeBytes(of: n.littleEndian) { data.append(contentsOf: $0) } }
        text("RIFF"); number(UInt32(36 + samples.count)); text("WAVE")
        text("fmt "); number(UInt32(16)); number(UInt16(1)); number(UInt16(1))
        number(rate); number(rate * 2); number(UInt16(2)); number(UInt16(16))
        text("data"); number(UInt32(samples.count))
        return data + samples
    }
}
