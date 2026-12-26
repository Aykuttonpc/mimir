import CoreMedia
import CoreVideo
import Foundation
import ReplayKit
import VideoToolbox

/// Uzantı tarafı: kareleri küçültüp uygulamaya geçirir. Uzantının 50 MB sınırı yüzünden
/// aynı anda tek kare tutulur, yetişmeyen kare atılır.
final class ScreenSender: @unchecked Sendable {
    /// Uygulama bağlantıyı kapattı; metin kullanıcıya gösterilecek nedendir.
    var onClosed: (String) -> Void = { _ in }

    private let queue = DispatchQueue(label: "mimir.yayin")
    private let lock = NSLock()
    private var socket: Int32 = -1
    private var busy = false
    private var last = -Double.infinity
    private var transfer: VTPixelTransferSession?
    private var pool: CVPixelBufferPool?
    private var poolSize = (width: 0, height: 0)

    func connect(_ path: String) -> Bool {
        guard let socket = ScreenWire.open(path, Darwin.connect) else { return false }
        self.socket = socket
        Thread.detachNewThread { [weak self] in
            let reason = String(decoding: ScreenWire.readAll(socket), as: UTF8.self)
            self?.closed(reason.isEmpty ? ScreenWire.stopped : reason)
        }
        return true
    }

    /// ReplayKit'in iş parçacığında çağrılır; hiç beklemez.
    func send(_ sample: CMSampleBuffer) {
        guard let picture = CMSampleBufferGetImageBuffer(sample) else { return }
        let orientation = CMGetAttachment(sample, key: RPVideoSampleOrientationKey as CFString, attachmentModeOut: nil) as? NSNumber
        send(picture, orientation: orientation?.intValue ?? 1, at: CMSampleBufferGetPresentationTimeStamp(sample).seconds)
    }

    func send(_ picture: CVPixelBuffer, orientation: Int, at time: Double) {
        lock.lock()
        // Küçük pay, sistemin düzensiz aralıklarında kare hızı yarıya düşmesin diye.
        let skip = busy || socket < 0 || time - last < 1 / ScreenWire.fps - 0.01
        if !skip {
            busy = true
            last = time
        }
        lock.unlock()
        guard !skip else { return }
        queue.async { [self] in
            // Yazılamadıysa uygulama kapatmıştır; nedenini okuyan iş parçacığı alır.
            autoreleasepool { write(picture, orientation) }
            lock.lock()
            busy = false
            lock.unlock()
        }
    }

    func stop() { hangUp() }

    private func write(_ picture: CVPixelBuffer, _ orientation: Int) {
        let size = ScreenWire.fit(CVPixelBufferGetWidth(picture), CVPixelBufferGetHeight(picture))
        // Tek karenin küçültülememesi yayını bitirmez.
        guard let small = shrink(picture, size) else { return }
        let head = ScreenWire.head(width: size.width, height: size.height, orientation: orientation)
        guard head.withUnsafeBytes({ ScreenWire.write(socket, $0) }) else { return }
        CVPixelBufferLockBaseAddress(small, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(small, .readOnly) }
        for (plane, rows) in [(0, size.height), (1, size.height / 2)] {
            guard let base = CVPixelBufferGetBaseAddressOfPlane(small, plane) else { return }
            let stride = CVPixelBufferGetBytesPerRowOfPlane(small, plane)
            if stride == size.width {
                guard ScreenWire.write(socket, UnsafeRawBufferPointer(start: base, count: rows * stride)) else { return }
                continue
            }
            for row in 0..<rows {
                guard ScreenWire.write(socket, UnsafeRawBufferPointer(start: base + row * stride, count: size.width)) else { return }
            }
        }
    }

    private func shrink(_ picture: CVPixelBuffer, _ size: (width: Int, height: Int)) -> CVPixelBuffer? {
        if transfer == nil {
            VTPixelTransferSessionCreate(allocator: nil, pixelTransferSessionOut: &transfer)
        }
        if pool == nil || poolSize != size {
            pool = nil
            let attributes: [CFString: Any] = [
                kCVPixelBufferPixelFormatTypeKey: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                kCVPixelBufferWidthKey: size.width,
                kCVPixelBufferHeightKey: size.height,
                kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary,
            ]
            CVPixelBufferPoolCreate(nil, nil, attributes as CFDictionary, &pool)
            poolSize = size
        }
        guard let transfer, let pool else { return nil }
        var small: CVPixelBuffer?
        CVPixelBufferPoolCreatePixelBuffer(nil, pool, &small)
        guard let small, VTPixelTransferSessionTransferImage(transfer, from: picture, to: small) == noErr else { return nil }
        return small
    }

    // Okuyan iş parçacığı uyanır ve soketi kapatır; tanımlayıcı iki kez kapatılmaz.
    private func hangUp() {
        lock.lock()
        if socket >= 0 { shutdown(socket, SHUT_RDWR) }
        lock.unlock()
    }

    private func closed(_ reason: String) {
        // Süren yazma bitsin; numarası başka dosyaya geçmiş bir sokete yazılmasın.
        hangUp()
        queue.sync {
            lock.lock()
            if socket >= 0 { Darwin.close(socket) }
            socket = -1
            lock.unlock()
        }
        onClosed(reason)
    }
}
