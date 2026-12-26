import CoreGraphics

enum CallLayout {
    /// Kutuların en büyük kaldığı sütun sayısı.
    static func columns(_ count: Int, _ size: CGSize) -> Int {
        guard count > 1, size.width > 0, size.height > 0 else { return 1 }
        var best = 1, largest: CGFloat = 0
        for columns in 1...count {
            let rows = (count + columns - 1) / columns
            let side = min(size.width / CGFloat(columns), size.height / CGFloat(rows))
            if side > largest { (best, largest) = (columns, side) }
        }
        return best
    }

    /// Görüntü kutuyu doldurabilir mi; dik görüntü yatık kutuda yüzü keseceği için sığdırılır.
    static func fills(_ video: CGSize, _ box: CGSize) -> Bool {
        guard video.width > 0, video.height > 0, box.width > 0, box.height > 0 else { return true }
        let a = video.width / video.height, b = box.width / box.height
        return min(a, b) / max(a, b) >= 0.7
    }

    static func fit(_ video: CGSize, in box: CGSize) -> CGSize {
        guard video.width > 0, video.height > 0 else { return box }
        let scale = min(box.width / video.width, box.height / video.height)
        return CGSize(width: video.width * scale, height: video.height * scale)
    }
}

/// Paylaşılan ekranda yakınlaştırma. Kaydırma kutunun ortasına göredir.
struct Zoom: Equatable {
    static let most: CGFloat = 6, step: CGFloat = 2.5

    var scale: CGFloat = 1
    var x: CGFloat = 0
    var y: CGFloat = 0

    /// Parmakların altındaki nokta yerinde kalır, görüntü kutudan kaçmaz.
    func by(_ factor: CGFloat, pan: CGSize = .zero, center: CGPoint = .zero, content: CGSize, box: CGSize) -> Zoom {
        let next = min(max(scale * factor, 1), Self.most), ratio = next / scale
        func place(_ old: CGFloat, _ center: CGFloat, _ pan: CGFloat, _ content: CGFloat, _ box: CGFloat) -> CGFloat {
            let room = max(0, (content * next - box) / 2)
            return min(max(center - (center - old) * ratio + pan, -room), room)
        }
        return Zoom(scale: next, x: place(x, center.x, pan.width, content.width, box.width),
                    y: place(y, center.y, pan.height, content.height, box.height))
    }
}
