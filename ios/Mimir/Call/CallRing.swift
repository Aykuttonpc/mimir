import AudioToolbox
import Foundation

struct RingingCall: Decodable, Equatable, Identifiable {
    let conversationId: String
    let callerUsername: String
    let atMs: Int64

    var id: String { "\(conversationId)-\(atMs)" }
}

/// Şu anda çalan birebir aramalar. Sunucu susana ya da kullanıcı seçene dek çalar.
@MainActor
final class CallRing: ObservableObject {
    struct Pace {
        var tune = Duration.seconds(4)
        /// Sunucu 45 saniyede keser; haberi gelmezse telefon sonsuza dek çalmasın.
        var limit = Duration.seconds(50)
    }

    @Published private(set) var calls: [RingingCall] = []
    /// Her değişiklikte artar: yoldaki eski liste yenisinin üstüne yazılmasın.
    private(set) var version = 0

    var onMissed: (RingingCall) -> Void = { _ in }

    private let pace: Pace
    private let play: () -> Void
    private let hush: () -> Void
    private var since: [String: ContinuousClock.Instant] = [:]
    private var tune: Task<Void, Never>?

    init(pace: Pace = Pace(), play: @escaping () -> Void, hush: @escaping () -> Void) {
        self.pace = pace
        self.play = play
        self.hush = hush
    }

    func show(_ list: [RingingCall]) {
        version += 1
        let now = ContinuousClock.now
        since = Dictionary(list.map { ($0.id, since[$0.id] ?? now) }) { first, _ in first }
        calls = list
        if list.isEmpty {
            tune?.cancel()
            tune = nil
            hush()
        } else if tune == nil {
            tune = Task { [weak self, pace] in
                while !Task.isCancelled, let self {
                    self.play()
                    try? await Task.sleep(for: pace.tune)
                    if !Task.isCancelled { self.expire() }
                }
            }
        }
    }

    /// Kullanıcı seçti; sunucunun haberi beklenmez.
    func drop(_ conversationId: String) {
        show(calls.filter { !Self.same($0.conversationId, conversationId) })
    }

    /// Bu cihazda çalan arama kapandıysa onu döndürür.
    @discardableResult
    func settle(_ conversationId: String, _ reason: String) -> RingingCall? {
        guard let rung = calls.first(where: { Self.same($0.conversationId, conversationId) }) else {
            version += 1
            return nil
        }
        drop(conversationId)
        if ["missed", "cancelled"].contains(reason) { onMissed(rung) }
        return rung
    }

    private func expire() {
        let late = calls.filter { call in since[call.id].map { $0.duration(to: .now) >= pace.limit } ?? true }
        guard !late.isEmpty else { return }
        show(calls.filter { !late.contains($0) })
        late.forEach(onMissed)
    }

    private static func same(_ a: String, _ b: String) -> Bool { a.lowercased() == b.lowercased() }
}

/// Zil sesi. Sistem sesi olarak çalınır: sessiz anahtarına uyar, süren aramanın ses oturumuna dokunmaz.
@MainActor
final class RingTone {
    private var sound: SystemSoundID?

    func play() {
        if sound == nil { sound = Self.load() }
        AudioServicesPlayAlertSound(sound ?? kSystemSoundID_Vibrate)
    }

    func stop() {
        if let sound { AudioServicesDisposeSystemSoundID(sound) }
        sound = nil
    }

    private static func load() -> SystemSoundID? {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("zil.wav")
        guard (try? wave().write(to: file)) != nil else { return nil }
        var id: SystemSoundID = 0
        return AudioServicesCreateSystemSoundID(file as CFURL, &id) == kAudioServicesNoError ? id : nil
    }

    /// Bilgisayardaki zille aynı ezgi.
    static func wave() -> Data {
        let rate = 22_050
        var mix = [Double](repeating: 0, count: rate * 19 / 10)
        for (index, hertz) in [523.0, 659, 784, 523, 659, 784].enumerated() {
            let start = Int((Double(index) * 0.2 + (index > 2 ? 0.4 : 0)) * Double(rate))
            for step in 0..<min(rate / 2, mix.count - start) {
                let time = Double(step) / Double(rate)
                mix[start + step] += 0.3 * exp(-11 * time) * sin(2 * .pi * hertz * time)
            }
        }
        var data = Data()
        func add<T: FixedWidthInteger>(_ value: T) { withUnsafeBytes(of: value.littleEndian) { data.append(contentsOf: $0) } }
        let size = UInt32(mix.count * 2)
        data.append(contentsOf: Array("RIFF".utf8))
        add(36 + size)
        data.append(contentsOf: Array("WAVEfmt ".utf8))
        add(UInt32(16))
        add(UInt16(1))
        add(UInt16(1))
        add(UInt32(rate))
        add(UInt32(rate * 2))
        add(UInt16(2))
        add(UInt16(16))
        data.append(contentsOf: Array("data".utf8))
        add(size)
        for value in mix { add(Int16(max(-1, min(1, value)) * 32_000)) }
        return data
    }
}
