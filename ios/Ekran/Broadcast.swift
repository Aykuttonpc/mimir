import ReplayKit

/// Yayın uzantısı: kullanıcı sistem penceresinden başlatınca ekranı, süren aramaya aktarır.
final class Broadcast: RPBroadcastSampleHandler {
    private let sender = ScreenSender()
    private let lock = NSLock()
    private var finished = false

    override func broadcastStarted(withSetupInfo setupInfo: [String: NSObject]?) {
        sender.onClosed = { [weak self] reason in self?.finish(reason) }
        guard let path = ScreenWire.socketPath(), sender.connect(path) else { return finish(ScreenWire.noCall) }
    }

    override func broadcastFinished() {
        lock.withLock { finished = true }
        sender.stop()
    }

    // Arama kendi mikrofonunu kullanır; uygulama sesi gönderilmez.
    override func processSampleBuffer(_ sampleBuffer: CMSampleBuffer, with sampleBufferType: RPSampleBufferType) {
        if sampleBufferType == .video { sender.send(sampleBuffer) }
    }

    private func finish(_ reason: String) {
        let first = lock.withLock { () -> Bool in
            defer { finished = true }
            return !finished
        }
        guard first else { return }
        finishBroadcastWithError(NSError(domain: "Mimir", code: 1, userInfo: [NSLocalizedFailureReasonErrorKey: reason]))
    }
}
