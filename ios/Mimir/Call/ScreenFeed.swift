import Foundation
import WebRTC

/// Yayın uzantısından gelen ekran görüntüsünü kanala verir.
@MainActor
final class ScreenFeed: VideoFeed {
    private(set) var track: RTCVideoTrack?

    private let factory: RTCPeerConnectionFactory
    private let receiver: ScreenReceiver
    private var feeder: ScreenFeeder?

    init(factory: RTCPeerConnectionFactory, receiver: ScreenReceiver) {
        self.factory = factory
        self.receiver = receiver
    }

    /// Yayını kullanıcı sistem penceresinden başlatır; burada yalnızca gelen görüntü kabul edilir.
    func start() async -> Bool {
        if track != nil { return true }
        guard receiver.connected else { return false }
        let source = factory.videoSource(forScreenCast: true)
        let feeder = ScreenFeeder(source)
        self.feeder = feeder
        receiver.setOnFrame { feeder.push($0) }
        track = factory.videoTrack(with: source, trackId: "ekran")
        return true
    }

    func stop() {
        guard track != nil else { return }
        receiver.setOnFrame(nil)
        feeder?.stop()
        feeder = nil
        track = nil
        receiver.drop(ScreenWire.stopped)
    }
}

/// Durağan ekranda yeni kare gelmez; sonradan katılan da görsün diye son kare yinelenir.
private final class ScreenFeeder: @unchecked Sendable {
    private let source: RTCVideoSource
    private let capturer: RTCVideoCapturer
    private let queue = DispatchQueue(label: "mimir.ekran")
    private let timer: DispatchSourceTimer
    private var last: (buffer: RTCI420Buffer, rotation: RTCVideoRotation)?
    private var fresh = false

    init(_ source: RTCVideoSource) {
        self.source = source
        capturer = RTCVideoCapturer(delegate: source)
        timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 1, repeating: 1)
        timer.setEventHandler { [weak self] in
            guard let self else { return }
            if !self.fresh { self.emit() }
            self.fresh = false
        }
        timer.resume()
    }

    func push(_ frame: ScreenFrame) {
        queue.sync {
            guard let buffer = Self.i420(frame) else { return }
            last = (buffer, Self.rotation(frame.orientation))
            fresh = true
            emit()
        }
    }

    func stop() {
        queue.sync {
            timer.cancel()
            last = nil
        }
    }

    private func emit() {
        guard let last else { return }
        let now = Int64(DispatchTime.now().uptimeNanoseconds)
        source.capturer(capturer, didCapture: RTCVideoFrame(buffer: last.buffer, rotation: last.rotation, timeStampNs: now))
    }

    /// CGImagePropertyOrientation değerleri: telefon yan tutulunca ReplayKit kareyi çevirmez, yönünü bildirir.
    private static func rotation(_ orientation: Int) -> RTCVideoRotation {
        switch orientation {
        case 3: ._180
        case 6: ._90
        case 8: ._270
        default: ._0
        }
    }

    private static func i420(_ frame: ScreenFrame) -> RTCI420Buffer? {
        let width = frame.width, height = frame.height
        guard frame.pixels.count == ScreenWire.size(width, height) else { return nil }
        let made = RTCMutableI420Buffer(width: Int32(width), height: Int32(height))
        frame.pixels.withUnsafeBytes { raw in
            let bytes = raw.bindMemory(to: UInt8.self).baseAddress!
            for row in 0..<height {
                memcpy(made.mutableDataY + row * Int(made.strideY), bytes + row * width, width)
            }
            let chroma = bytes + width * height
            for row in 0..<height / 2 {
                let line = chroma + row * width
                let u = made.mutableDataU + row * Int(made.strideU), v = made.mutableDataV + row * Int(made.strideV)
                for column in 0..<width / 2 {
                    u[column] = line[column * 2]
                    v[column] = line[column * 2 + 1]
                }
            }
        }
        return made
    }
}
