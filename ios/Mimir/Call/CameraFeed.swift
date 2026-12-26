import AVFoundation
import WebRTC

/// Telefonun kamerası; ön ve arka arasında kanal değişmeden geçer.
@MainActor
final class CameraFeed: ObservableObject, VideoFeed {
    private static let width: Int32 = 640, height: Int32 = 360, fps = 20

    @Published private(set) var track: RTCVideoTrack?
    @Published private(set) var front = true

    /// Kamera kendiliğinden kapandı (sistem ya da başka uygulama aldı).
    var onLost: () -> Void = {}

    private let factory: RTCPeerConnectionFactory
    private var capturer: RTCCameraVideoCapturer?
    private var watching: [NSObjectProtocol] = []
    private var switching = false

    init(factory: RTCPeerConnectionFactory) { self.factory = factory }

    func start() async -> Bool {
        if capturer != nil { return true }
        guard AVCaptureDevice.authorizationStatus(for: .video) == .authorized else { return false }
        let source = factory.videoSource()
        source.adaptOutputFormat(toWidth: Self.width, height: Self.height, fps: Int32(Self.fps))
        let capturer = RTCCameraVideoCapturer(delegate: source)
        self.capturer = capturer
        guard await capture(with: capturer), self.capturer === capturer else {
            // Açılırken kapatıldıysa sahip çıkan kalmaz; kamera açık bırakılmaz.
            capturer.stopCapture(completionHandler: nil)
            if self.capturer === capturer { stop() }
            return false
        }
        watch(capturer.captureSession)
        track = factory.videoTrack(with: source, trackId: "kamera")
        return true
    }

    func stop() {
        watching.forEach(NotificationCenter.default.removeObserver)
        watching = []
        capturer?.stopCapture(completionHandler: nil)
        capturer = nil
        track = nil
        front = true
    }

    func switchCamera() async {
        guard let capturer, track != nil, !switching else { return }
        switching = true
        defer { switching = false }
        front.toggle()
        if await capture(with: capturer) { return }
        guard self.capturer === capturer else { return }
        front.toggle()
        if await !capture(with: capturer), self.capturer === capturer { onLost() }
    }

    private func capture(with capturer: RTCCameraVideoCapturer) async -> Bool {
        let devices = RTCCameraVideoCapturer.captureDevices()
        guard let device = devices.first(where: { $0.position == (front ? .front : .back) }),
              let format = Self.format(for: device) else { return false }
        let highest = format.videoSupportedFrameRateRanges.map(\.maxFrameRate).max() ?? 0
        return await withCheckedContinuation { done in
            capturer.startCapture(with: device, format: format, fps: min(Self.fps, Int(highest))) { error in
                done.resume(returning: error == nil)
            }
        }
    }

    /// Yeten en küçük biçim: büyüğünü yakalayıp küçültmek pili boşuna harcar.
    private static func format(for device: AVCaptureDevice) -> AVCaptureDevice.Format? {
        let sized = RTCCameraVideoCapturer.supportedFormats(for: device).map { format in
            (format: format, size: CMVideoFormatDescriptionGetDimensions(format.formatDescription))
        }
        let enough = sized.filter { $0.size.width >= width && $0.size.height >= height }
        return (enough.min { pixels($0.size) < pixels($1.size) } ?? sized.max { pixels($0.size) < pixels($1.size) })?.format
    }

    private static func pixels(_ size: CMVideoDimensions) -> Int { Int(size.width) * Int(size.height) }

    private func watch(_ session: AVCaptureSession) {
        for name in [AVCaptureSession.wasInterruptedNotification, AVCaptureSession.runtimeErrorNotification] {
            watching.append(NotificationCenter.default.addObserver(forName: name, object: session, queue: .main) { [weak self] _ in
                Task { @MainActor in
                    guard let self, self.track != nil else { return }
                    self.onLost()
                }
            })
        }
    }
}
