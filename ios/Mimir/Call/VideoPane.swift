import SwiftUI
import WebRTC

/// Tek görüntü kanalı. Kutusuna yakın oranlıysa doldurur, değilse tamamını gösterir.
struct VideoPane: UIViewRepresentable {
    let track: RTCVideoTrack
    var mirror = false
    var whole = false
    var onSize: (CGSize) -> Void = { _ in }

    func makeUIView(context: Context) -> VideoBox { VideoBox() }

    func updateUIView(_ view: VideoBox, context: Context) {
        view.whole = whole
        view.onSize = onSize
        view.mirror = mirror
        view.show(track)
        view.setNeedsLayout()
    }

    static func dismantleUIView(_ view: VideoBox, coordinator: ()) { view.show(nil) }
}

final class VideoBox: UIView, RTCVideoViewDelegate {
    var whole = false
    var onSize: (CGSize) -> Void = { _ in }
    var mirror = false { didSet { video.transform = mirror ? CGAffineTransform(scaleX: -1, y: 1) : .identity } }

    private let video = RTCMTLVideoView()
    private var track: RTCVideoTrack?
    private var size = CGSize.zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        clipsToBounds = true
        isAccessibilityElement = false
        video.delegate = self
        addSubview(video)
    }

    required init?(coder: NSCoder) { nil }

    func show(_ next: RTCVideoTrack?) {
        guard track !== next else { return }
        track?.remove(video)
        track = next
        next?.add(video)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        video.bounds = bounds
        video.center = CGPoint(x: bounds.midX, y: bounds.midY)
        video.videoContentMode = !whole && CallLayout.fills(size, bounds.size) ? .scaleAspectFill : .scaleAspectFit
    }

    func videoView(_ videoView: any RTCVideoRenderer, didChangeVideoSize size: CGSize) {
        DispatchQueue.main.async { [self] in
            self.size = size
            setNeedsLayout()
            onSize(size)
        }
    }
}
