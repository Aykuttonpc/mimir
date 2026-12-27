import Foundation
import WebRTC

enum LinkError: Error { case closed, badDescription, failed }

/// Yakalanan bir görüntü. Kanal kapalıyken `track` boştur.
@MainActor
protocol VideoFeed: AnyObject {
    var track: RTCVideoTrack? { get }
    func start() async -> Bool
    func stop()
}

/// Bağlantı olayları WebRTC'nin kendi iş parçacığında gelir.
private final class LinkEvents: NSObject, RTCPeerConnectionDelegate {
    private let onState: @Sendable (LinkState) -> Void

    init(onState: @escaping @Sendable (LinkState) -> Void) { self.onState = onState }

    func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCPeerConnectionState) {
        switch newState {
        case .connected: onState(.connected)
        case .disconnected: onState(.disconnected)
        case .failed: onState(.failed)
        default: break
        }
    }

    func peerConnection(_ peerConnection: RTCPeerConnection, didChange stateChanged: RTCSignalingState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didAdd stream: RTCMediaStream) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didRemove stream: RTCMediaStream) {}
    func peerConnectionShouldNegotiate(_ peerConnection: RTCPeerConnection) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceConnectionState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceGatheringState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didGenerate candidate: RTCIceCandidate) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didRemove candidates: [RTCIceCandidate]) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didOpen dataChannel: RTCDataChannel) {}
}

/// Tek kişiyle bağlantı. Hatlar hep aynı sıradadır: ses, kamera, ekran, ekranın sesi; aç kapa yalnızca kanalı değiştirir.
@MainActor
final class GroupLink: MediaLink {
    // Aynı akıştaki ses, geciken görüntüyü bekler; hat sırasıyla ayrı akışlar sesi serbest bırakır.
    private static let streams = ["voice", "camera", "screen", "sound"]
    private static let kinds: [RTCRtpMediaType] = [.audio, .video, .video, .audio]
    private static let camera = 1, screen = 2
    private static let none = RTCMediaConstraints(mandatoryConstraints: nil, optionalConstraints: nil)

    private let factory: RTCPeerConnectionFactory
    private let servers: () async -> [RTCIceServer]
    private let microphone: RTCAudioTrack
    private let cameraTrack: () -> RTCVideoTrack?
    private let screenTrack: () -> RTCVideoTrack?
    private let onClose: (GroupLink) -> Void
    private let events: LinkEvents
    private var pc: RTCPeerConnection?
    private var closed = false
    private var deaf: Bool
    private var sending: [Int: RTCVideoTrack] = [:]
    private(set) var video: LinkVideo?

    init(factory: RTCPeerConnectionFactory, servers: @escaping () async -> [RTCIceServer], microphone: RTCAudioTrack,
         deaf: Bool, camera: @escaping () -> RTCVideoTrack?, screen: @escaping () -> RTCVideoTrack?,
         onClose: @escaping (GroupLink) -> Void, onState: @escaping @MainActor (LinkState) -> Void) {
        self.factory = factory
        self.servers = servers
        self.microphone = microphone
        self.deaf = deaf
        cameraTrack = camera
        screenTrack = screen
        self.onClose = onClose
        events = LinkEvents { state in Task { @MainActor in onState(state) } }
    }

    func offer() async throws -> String {
        let pc = try await open()
        for (kind, media) in Self.kinds.enumerated() {
            let line = RTCRtpTransceiverInit()
            line.direction = .sendRecv
            line.streamIds = [Self.streams[kind]]
            let added = kind == 0 ? pc.addTransceiver(with: microphone, init: line) : pc.addTransceiver(of: media, init: line)
            guard added != nil else { throw LinkError.failed }
        }
        try restrict(pc)
        return try await publish(pc, try await describe { pc.offer(for: Self.none, completionHandler: $0) })
    }

    func answer(_ sdp: String) async throws -> String {
        let pc = try await open()
        try await apply { pc.setRemoteDescription(RTCSessionDescription(type: .offer, sdp: sdp), completionHandler: $0) }
        let lines = pc.transceivers
        guard lines.map(\.mediaType) == Self.kinds else { throw LinkError.badDescription }
        for (kind, line) in lines.enumerated() {
            var failure: NSError?
            line.setDirection(.sendRecv, error: &failure)
            if let failure { throw failure }
            line.sender.streamIds = [Self.streams[kind]]
        }
        lines[0].sender.track = microphone
        try restrict(pc)
        let own = try await publish(pc, try await describe { pc.answer(for: Self.none, completionHandler: $0) })
        receive(pc)
        return own
    }

    func accept(_ sdp: String) async throws {
        guard let pc, !closed else { throw LinkError.closed }
        try await apply { pc.setRemoteDescription(RTCSessionDescription(type: .answer, sdp: sdp), completionHandler: $0) }
        receive(pc)
    }

    func send(_ plan: SendPlan) {
        guard let pc, !closed, pc.transceivers.count == Self.kinds.count else { return }
        send(pc, Self.camera, cameraTrack(), plan.camera, .maintainFramerate)
        send(pc, Self.screen, screenTrack(), plan.screen, .maintainResolution)
    }

    func setDeaf(_ deaf: Bool) {
        self.deaf = deaf
        if let pc { hear(pc) }
    }

    private func hear(_ pc: RTCPeerConnection) {
        for line in pc.transceivers where line.mediaType == .audio { line.receiver.track?.isEnabled = !deaf }
    }

    func level() async -> Double {
        guard let pc, !closed, let receiver = pc.transceivers.first?.receiver else { return 0 }
        return await withCheckedContinuation { done in
            pc.statistics(for: receiver) { done.resume(returning: Self.level($0, "inbound-rtp")) }
        }
    }

    func ownLevel() async -> Double {
        guard let pc, !closed, let sender = pc.transceivers.first?.sender else { return 0 }
        return await withCheckedContinuation { done in
            pc.statistics(for: sender) { done.resume(returning: Self.level($0, "media-source")) }
        }
    }

    func close() {
        guard !closed else { return }
        closed = true
        video = nil
        sending = [:]
        pc?.close()
        pc = nil
        onClose(self)
    }

    private nonisolated static func level(_ report: RTCStatisticsReport, _ type: String) -> Double {
        report.statistics.values.first { $0.type == type && $0.values["audioLevel"] != nil }
            .flatMap { ($0.values["audioLevel"] as? NSNumber)?.doubleValue } ?? 0
    }

    private func open() async throws -> RTCPeerConnection {
        let config = RTCConfiguration()
        config.iceServers = await servers()
        config.sdpSemantics = .unifiedPlan
        config.bundlePolicy = .maxBundle
        config.rtcpMuxPolicy = .require
        config.tcpCandidatePolicy = .disabled
        guard !closed else { throw LinkError.closed }
        guard let made = factory.peerConnection(with: config, constraints: Self.none, delegate: events) else { throw LinkError.failed }
        pc = made
        return made
    }

    // Donanım çözücüsü her telefonda aynı olmayan H264 pazarlığa hiç girmez.
    private func restrict(_ pc: RTCPeerConnection) throws {
        for line in pc.transceivers {
            let audio = line.mediaType == .audio
            let wanted: Set<String> = audio ? ["opus"] : ["vp8", "rtx"]
            let codecs = factory.rtpReceiverCapabilities(forKind: audio ? "audio" : "video").codecs
                .filter { wanted.contains($0.name.lowercased()) }
            // Başarısız atama sessiz kalır; liste boşsa kısıt uygulanmamıştır.
            line.codecPreferences = codecs
            guard !line.codecPreferences.isEmpty else { throw LinkError.failed }
        }
    }

    // Adaylar ayrı gönderilmez; toplanınca hepsi tek açıklamada gider.
    private func publish(_ pc: RTCPeerConnection, _ own: RTCSessionDescription) async throws -> String {
        try await apply { pc.setLocalDescription(own, completionHandler: $0) }
        if let sender = pc.transceivers.first?.sender {
            let parameters = sender.parameters
            parameters.encodings.forEach { $0.maxBitrateBps = 32_000 }
            sender.parameters = parameters
        }
        for _ in 0..<50 where !closed && pc.iceGatheringState != .complete {
            try await Task.sleep(for: .milliseconds(50))
        }
        guard !closed, let sdp = pc.localDescription?.sdp else { throw LinkError.closed }
        return sdp
    }

    private func receive(_ pc: RTCPeerConnection) {
        let lines = pc.transceivers
        guard lines.count == Self.kinds.count else { return }
        hear(pc)
        video = LinkVideo(camera: lines[Self.camera].receiver.track as? RTCVideoTrack,
                          screen: lines[Self.screen].receiver.track as? RTCVideoTrack)
    }

    private func send(_ pc: RTCPeerConnection, _ line: Int, _ track: RTCVideoTrack?, _ plan: VideoEncoding?,
                      _ preference: RTCDegradationPreference) {
        let sender = pc.transceivers[line].sender
        let wanted = plan == nil ? nil : track
        if sending[line] !== wanted {
            sender.track = wanted
            sending[line] = wanted
        }
        let parameters = sender.parameters
        guard !parameters.encodings.isEmpty else { return }
        for encoding in parameters.encodings {
            encoding.isActive = wanted != nil
            guard let plan else { continue }
            encoding.scaleResolutionDownBy = NSNumber(value: plan.scaleDown)
            encoding.maxFramerate = NSNumber(value: plan.fps)
            encoding.minBitrateBps = NSNumber(value: plan.minKbps * 1000)
            encoding.maxBitrateBps = NSNumber(value: plan.maxKbps * 1000)
        }
        parameters.degradationPreference = NSNumber(value: preference.rawValue)
        sender.parameters = parameters
    }

    private func describe(_ make: (@escaping (RTCSessionDescription?, Error?) -> Void) -> Void) async throws -> RTCSessionDescription {
        let made: RTCSessionDescription = try await withCheckedThrowingContinuation { done in
            make { sdp, error in
                if let sdp { done.resume(returning: sdp) } else { done.resume(throwing: error ?? LinkError.failed) }
            }
        }
        guard !closed else { throw LinkError.closed }
        return made
    }

    private func apply(_ change: (@escaping (Error?) -> Void) -> Void) async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
            change { error in
                if let error { done.resume(throwing: error) } else { done.resume() }
            }
        }
        guard !closed else { throw LinkError.closed }
    }
}

/// Mikrofon ile bağlantıların ortak sahibi; kamera ve ekran kendi kaynaklarından gelir.
@MainActor
final class PeerMedia: CallMedia {
    static let factory: RTCPeerConnectionFactory = {
        RTCInitializeSSL()
        // Ses birimi yalnızca aramada açılsın; oturumu CallAudio yönetir.
        RTCAudioSession.sharedInstance().useManualAudio = true
        return RTCPeerConnectionFactory(encoderFactory: RTCDefaultVideoEncoderFactory(), decoderFactory: RTCDefaultVideoDecoderFactory())
    }()

    private let factory: RTCPeerConnectionFactory
    private let servers: () async -> [RTCIceServer]
    private let camera: VideoFeed
    private let screen: VideoFeed
    /// Tek başına beklerken de kayıt sürer; yoksa arka plana geçince sistem aramayı uyutur.
    private let holdsMicrophone: Bool
    private let source: RTCAudioSource
    private let microphone: RTCAudioTrack
    private var links: [GroupLink] = []
    private var deaf = false
    private var closed = false

    init(factory: RTCPeerConnectionFactory, servers: @escaping () async -> [RTCIceServer],
         camera: VideoFeed, screen: VideoFeed, holdsMicrophone: Bool = true) {
        self.factory = factory
        self.servers = servers
        self.camera = camera
        self.screen = screen
        self.holdsMicrophone = holdsMicrophone
        let on = ["googEchoCancellation", "googAutoGainControl", "googHighpassFilter", "googNoiseSuppression"]
        source = factory.audioSource(with: RTCMediaConstraints(
            mandatoryConstraints: nil, optionalConstraints: Dictionary(uniqueKeysWithValues: on.map { ($0, "true") })))
        microphone = factory.audioTrack(with: source, trackId: "ses")
        keepMicrophone()
    }

    func link(onState: @escaping @MainActor (LinkState) -> Void) -> MediaLink {
        let link = GroupLink(factory: factory, servers: servers, microphone: microphone, deaf: deaf,
                             camera: { [weak self] in self?.camera.track }, screen: { [weak self] in self?.screen.track },
                             onClose: { [weak self] link in
                                 self?.links.removeAll { $0 === link }
                                 self?.keepMicrophone()
                             }, onState: onState)
        links.append(link)
        return link
    }

    func start(_ source: CallSource) async -> Bool {
        await feed(source).start()
    }

    func stop(_ source: CallSource) { feed(source).stop() }
    func setMuted(_ muted: Bool) { microphone.isEnabled = !muted }

    func setDeaf(_ deaf: Bool) {
        self.deaf = deaf
        links.forEach { $0.setDeaf(deaf) }
    }

    func ownLevel() async -> Double { await links.first?.ownLevel() ?? 0 }

    func close() {
        guard !closed else { return }
        closed = true
        links.forEach { $0.close() }
        links = []
        camera.stop()
        screen.stop()
        microphone.isEnabled = false
        if holdsMicrophone { _ = factory.audioDeviceModule.stopRecording() }
    }

    /// Son bağlantı kapanınca WebRTC kaydı kendisi durdurur.
    private func keepMicrophone() {
        guard holdsMicrophone, !closed, !factory.audioDeviceModule.isRecording else { return }
        _ = factory.audioDeviceModule.initAndStartRecording()
    }

    private func feed(_ source: CallSource) -> VideoFeed { source == .camera ? camera : screen }
}
