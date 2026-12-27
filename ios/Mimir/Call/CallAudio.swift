import AVFoundation
import UIKit
import WebRTC

struct AudioRoute: Equatable, Identifiable {
    enum Kind { case speaker, earpiece, headset, bluetooth }

    let kind: Kind
    /// Bluetooth aygıtının adı; ötekilerde boştur.
    var device = ""
    var port = ""

    var id: String { "\(kind)-\(port)" }

    var name: String {
        switch kind {
        case .speaker: "Hoparlör"
        case .earpiece: "Ahize"
        case .headset: "Kulaklık"
        case .bluetooth: device.isEmpty ? "Bluetooth" : device
        }
    }

    var icon: String {
        switch kind {
        case .speaker: "speaker.wave.2.fill"
        case .earpiece: "iphone"
        case .headset: "headphones"
        case .bluetooth: "wave.3.right"
        }
    }

    struct Port: Equatable {
        let type: AVAudioSession.Port
        let id: String
        let name: String
    }

    private static let wireless: Set<AVAudioSession.Port> = [.bluetoothHFP, .bluetoothLE, .bluetoothA2DP, .carAudio]
    private static let wired: Set<AVAudioSession.Port> = [.headsetMic, .headphones, .usbAudio, .lineIn, .lineOut]

    /// Takılı kulaklık varken sistem ahizeye geçirmez; o seçenek gösterilmez.
    static func options(inputs: [Port]) -> [AudioRoute] {
        var routes = [AudioRoute(kind: .speaker)]
        if let headset = inputs.first(where: { wired.contains($0.type) }) {
            routes.append(AudioRoute(kind: .headset, port: headset.id))
        } else {
            routes.append(AudioRoute(kind: .earpiece))
        }
        return routes + inputs.filter { wireless.contains($0.type) }.map { AudioRoute(kind: .bluetooth, device: $0.name, port: $0.id) }
    }

    static func current(output: Port?, options: [AudioRoute]) -> AudioRoute? {
        guard let output else { return nil }
        let kind: Kind = switch output.type {
        case .builtInSpeaker: .speaker
        case .builtInReceiver: .earpiece
        case let type where wireless.contains(type): .bluetooth
        default: .headset
        }
        return options.first { $0.kind == kind && ($0.port == output.id || $0.device == output.name) }
            ?? options.first { $0.kind == kind }
    }
}

/// Aramanın ses oturumu: yön, kesinti ve arka plan.
@MainActor
final class CallAudio: NSObject, ObservableObject {
    @Published private(set) var routes: [AudioRoute] = []
    @Published private(set) var current: AudioRoute?

    /// Telefon görüşmesi gibi bir kesinti başladı ya da bitti.
    var onHeld: (Bool) -> Void = { _ in }

    // Oturum değişiklikleri yüzlerce milisaniye sürebilir; ekran beklemesin, sıra da bozulmasın.
    private let queue = DispatchQueue(label: "mimir.ses")
    private let session = RTCAudioSession.sharedInstance()
    private var running = false
    private var activated = false
    private var wantsSpeaker = true

    override init() {
        super.init()
        session.useManualAudio = true
        session.add(self)
    }

    func start() async -> Bool {
        running = true
        wantsSpeaker = true
        // Oturum etkinleştirmeleri sayılır; ikinci kez etkinleşen oturum tek kapatışla susmaz.
        let first = !activated
        let ready = await change { session in
            let configuration = RTCAudioSessionConfiguration.webRTC()
            configuration.category = AVAudioSession.Category.playAndRecord.rawValue
            configuration.categoryOptions = [.allowBluetooth]
            configuration.mode = AVAudioSession.Mode.voiceChat.rawValue
            RTCAudioSessionConfiguration.setWebRTC(configuration)
            if first {
                try session.setConfiguration(configuration, active: true)
            } else {
                try session.setConfiguration(configuration)
                try session.session.setActive(true)
            }
            session.isAudioEnabled = true
        }
        if ready { activated = true }
        refresh()
        preferSpeaker()
        return ready
    }

    func stop() async {
        guard running else { return }
        running = false
        routes = []
        current = nil
        UIDevice.current.isProximityMonitoringEnabled = false
        let active = activated
        activated = false
        _ = await change { session in
            session.isAudioEnabled = false
            if active { try session.setActive(false) }
        }
    }

    /// Kesintiden sonra sesi yeniden açar. Görüşme sürüyorsa sistem izin vermez.
    func resume() async -> Bool {
        guard running else { return false }
        let ready = await change { session in
            session.isAudioEnabled = false
            // Sayaç bozulmadan etkinleşsin diye sistem oturumu doğrudan açılır.
            try session.session.setActive(true)
            session.isAudioEnabled = true
        }
        if ready {
            refresh()
            preferSpeaker()
        }
        return ready
    }

    func select(_ route: AudioRoute) {
        wantsSpeaker = route.kind == .speaker
        current = route
        Task {
            _ = await change { session in
                let inputs = session.session.availableInputs ?? []
                let input = route.kind == .earpiece ? inputs.first { $0.portType == .builtInMic } : inputs.first { $0.uid == route.port }
                try session.overrideOutputAudioPort(route.kind == .speaker ? .speaker : .none)
                if let input { try session.setPreferredInput(input) }
            }
            refresh()
        }
    }

    // Kulaklık çıkarılınca ses birden kulağa değil, seçildiği gibi hoparlöre dönsün.
    private func preferSpeaker() {
        guard running, wantsSpeaker, session.currentRoute.outputs.first?.portType == .builtInReceiver else { return }
        Task { _ = await change { try $0.overrideOutputAudioPort(.speaker) } }
    }

    private func refresh() {
        guard running else { return }
        let port = { (p: AVAudioSessionPortDescription) in AudioRoute.Port(type: p.portType, id: p.uid, name: p.portName) }
        routes = AudioRoute.options(inputs: (session.session.availableInputs ?? []).map(port))
        current = AudioRoute.current(output: session.currentRoute.outputs.first.map(port), options: routes)
        // Kulağa tutulan telefonun ekranı yüzle basılmasın.
        UIDevice.current.isProximityMonitoringEnabled = current?.kind == .earpiece
    }

    private func change(_ body: @escaping (RTCAudioSession) throws -> Void) async -> Bool {
        let session = self.session
        return await withCheckedContinuation { done in
            queue.async {
                session.lockForConfiguration()
                defer { session.unlockForConfiguration() }
                do {
                    try body(session)
                    done.resume(returning: true)
                } catch {
                    NSLog("Arama sesi ayarlanamadı: %@", error.localizedDescription)
                    done.resume(returning: false)
                }
            }
        }
    }

    fileprivate func routeChanged() {
        refresh()
        preferSpeaker()
    }

    fileprivate func interrupted() {
        if running { onHeld(true) }
    }

    fileprivate func interruptionEnded() async {
        if await resume() { onHeld(false) }
    }

    fileprivate func reset() async {
        guard running else { return }
        if await start() { onHeld(false) } else { onHeld(true) }
    }
}

extension CallAudio: RTCAudioSessionDelegate {
    nonisolated func audioSessionDidBeginInterruption(_ session: RTCAudioSession) {
        Task { @MainActor in interrupted() }
    }

    nonisolated func audioSessionDidEndInterruption(_ session: RTCAudioSession, shouldResumeSession: Bool) {
        Task { @MainActor in await interruptionEnded() }
    }

    nonisolated func audioSessionDidChangeRoute(_ session: RTCAudioSession, reason: AVAudioSession.RouteChangeReason,
                                                previousRoute: AVAudioSessionRouteDescription) {
        Task { @MainActor in routeChanged() }
    }

    nonisolated func audioSessionMediaServerReset(_ session: RTCAudioSession) {
        Task { @MainActor in await reset() }
    }
}
