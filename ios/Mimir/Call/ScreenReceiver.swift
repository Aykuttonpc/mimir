import Foundation

/// Uygulama tarafı: arama sürerken yayın uzantısını bekler. Aynı anda tek yayın kabul edilir.
final class ScreenReceiver: @unchecked Sendable {
    /// Yayın başladı ya da bitti; ana iş parçacığında çağrılır.
    var onChange: @MainActor (Bool) -> Void = { _ in }

    private let lock = NSLock()
    private var listener: Int32 = -1
    private var client: Int32 = -1
    private var onFrame: ((ScreenFrame) -> Void)?
    private var path = ""

    var connected: Bool { lock.withLock { client >= 0 } }

    func setOnFrame(_ handler: ((ScreenFrame) -> Void)?) { lock.withLock { onFrame = handler } }

    @discardableResult
    func listen(_ path: String) -> Bool {
        unlink(path)
        guard let socket = ScreenWire.open(path, Darwin.bind) else { return false }
        guard Darwin.listen(socket, 1) == 0 else {
            Darwin.close(socket)
            return false
        }
        self.path = path
        lock.withLock { listener = socket }
        Thread.detachNewThread { [self] in accept(on: socket) }
        return true
    }

    /// Uzantı nedeni sistem uyarısında gösterir ve yayını bitirir.
    func drop(_ reason: String) {
        lock.withLock {
            guard client >= 0 else { return }
            _ = Array(reason.utf8).withUnsafeBytes { ScreenWire.write(client, $0) }
            shutdown(client, SHUT_RDWR)
        }
    }

    func stop() {
        drop(ScreenWire.stopped)
        lock.withLock {
            guard listener >= 0 else { return }
            listener = -1
            onFrame = nil
        }
        // Dinleyen iş parçacığı kendi soketini kapatsın diye uyandırılır.
        if !path.isEmpty, let wake = ScreenWire.open(path, Darwin.connect) { Darwin.close(wake) }
        unlink(path)
    }

    private func accept(on socket: Int32) {
        defer { Darwin.close(socket) }
        while true {
            let next = Darwin.accept(socket, nil, nil)
            if next < 0, errno == EINTR { continue }
            let open = lock.withLock { () -> Bool in
                guard next >= 0, listener == socket else { return false }
                client = next
                return true
            }
            guard open else {
                if next >= 0 { Darwin.close(next) }
                return
            }
            ScreenWire.quiet(next)
            tell(true)
            receive(from: next)
            lock.withLock {
                client = -1
                Darwin.close(next)
            }
            tell(false)
        }
    }

    private func receive(from socket: Int32) {
        while true {
            let whole = autoreleasepool { () -> Bool in
                guard let head = ScreenWire.read(socket, ScreenWire.header), let size = ScreenWire.parse(head),
                      let pixels = ScreenWire.read(socket, ScreenWire.size(size.width, size.height)) else { return false }
                // Paylaşım onaylanmadan gelen kareler okunup atılır.
                let handler = lock.withLock { onFrame }
                handler?(ScreenFrame(width: size.width, height: size.height, orientation: size.orientation, pixels: pixels))
                return true
            }
            if !whole { return }
        }
    }

    private func tell(_ open: Bool) {
        Task { @MainActor in onChange(open) }
    }
}
