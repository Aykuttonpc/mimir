import Foundation

/// Bir ekran karesi: sıkı dizilmiş NV12 (parlaklık, ardından yarı boy renk).
struct ScreenFrame {
    let width: Int
    let height: Int
    /// CGImagePropertyOrientation değeri.
    let orientation: Int
    let pixels: Data
}

/// Yayın uzantısı ile uygulama arasındaki tel. İkisi ayrı süreçtir; ortak App Group klasöründeki
/// yerel sokette konuşurlar ve görüntü telefondan dışarı şifresiz çıkmaz.
enum ScreenWire {
    static let group = "group.com.aykutcincik.mimir"
    static let stopped = "Ekran paylaşımı Mimir'den durduruldu."
    static let noCall = "Önce Mimir'de bir aramaya katıl, sonra paylaşımı başlat."

    static let header = 16
    static let longSide = 1280
    static let fps = 10.0
    private static let magic: UInt32 = 0x4D45_4B52

    static func size(_ width: Int, _ height: Int) -> Int { width * height * 3 / 2 }

    /// Oran korunur; NV12 çift sayılı kenar ister.
    static func fit(_ width: Int, _ height: Int) -> (width: Int, height: Int) {
        let scale = min(1, Double(longSide) / Double(max(width, height, 1)))
        func even(_ side: Int) -> Int { max(2, Int((Double(side) * scale / 2).rounded()) * 2) }
        return (even(width), even(height))
    }

    static func head(width: Int, height: Int, orientation: Int) -> Data {
        var data = Data(capacity: header)
        for value in [magic, UInt32(width), UInt32(height), UInt32(orientation)] {
            withUnsafeBytes(of: value.littleEndian) { data.append(contentsOf: $0) }
        }
        return data
    }

    static func parse(_ data: Data) -> (width: Int, height: Int, orientation: Int)? {
        guard data.count == header else { return nil }
        let values = data.withUnsafeBytes { raw in
            (0..<4).map { UInt32(littleEndian: raw.loadUnaligned(fromByteOffset: $0 * 4, as: UInt32.self)) }
        }
        let width = Int(values[1]), height = Int(values[2])
        guard values[0] == magic, (2...longSide).contains(width), (2...longSide).contains(height),
              width % 2 == 0, height % 2 == 0 else { return nil }
        return (width, height, Int(values[3]))
    }

    static func socketPath() -> String? {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?.appendingPathComponent("ekran").path
    }

    // MARK: Soket

    static func open(_ path: String, _ use: (Int32, UnsafePointer<sockaddr>, socklen_t) -> Int32) -> Int32? {
        var address = sockaddr_un()
        let bytes = Array(path.utf8)
        guard bytes.count < MemoryLayout.size(ofValue: address.sun_path) else { return nil }
        address.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: bytes) }
        let socket = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard socket >= 0 else { return nil }
        quiet(socket)
        let result = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { use(socket, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
        }
        guard result == 0 else {
            Darwin.close(socket)
            return nil
        }
        return socket
    }

    /// Karşı uç kapanınca yazmak süreci öldürmesin.
    static func quiet(_ socket: Int32) {
        var on: Int32 = 1
        setsockopt(socket, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
    }

    static func write(_ socket: Int32, _ bytes: UnsafeRawBufferPointer) -> Bool {
        var sent = 0
        while sent < bytes.count {
            let count = Darwin.write(socket, bytes.baseAddress! + sent, bytes.count - sent)
            if count < 0, errno == EINTR { continue }
            guard count > 0 else { return false }
            sent += count
        }
        return true
    }

    static func read(_ socket: Int32, _ count: Int) -> Data? {
        var data = Data(count: count)
        let whole = data.withUnsafeMutableBytes { bytes in
            var got = 0
            while got < count {
                let part = Darwin.read(socket, bytes.baseAddress! + got, count - got)
                if part < 0, errno == EINTR { continue }
                guard part > 0 else { return false }
                got += part
            }
            return true
        }
        return whole ? data : nil
    }

    /// Soket kapanana kadar gelen her şey; kapanış nedeni böyle taşınır.
    static func readAll(_ socket: Int32) -> Data {
        var all = Data()
        while all.count < 1024, let byte = read(socket, 1) { all.append(byte) }
        return all
    }
}
