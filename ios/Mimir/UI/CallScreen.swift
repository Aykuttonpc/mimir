import ReplayKit
import SwiftUI
import WebRTC

/// Arama ekranı: katılmadan önce bekleme odası, katılınca kişiler ve büyük görüntü.
struct CallScreen: View {
    let target: GroupCalls.Target
    @ObservedObject private var calls = GroupCalls.shared

    private var here: GroupCalls.Active? {
        calls.active?.conversationId.lowercased() == target.id.lowercased() ? calls.active : nil
    }

    var body: some View {
        ZStack(alignment: .top) {
            WellBackdrop()
            if let here { InCall(active: here, call: calls.call, camera: here.camera) } else { Lobby(target: target) }
            Notice()
        }
        .onAppear { AppDelegate.turns = true }
        .onDisappear {
            AppDelegate.turns = false
            calls.show(.hidden, pinned: nil)
        }
    }
}

/// Kısa bilgi; ekran okuyucuya ayrıca duyurulur.
struct Notice: View {
    @ObservedObject private var calls = GroupCalls.shared

    var body: some View {
        if let text = calls.notice {
            Text(text)
                .font(.footnote)
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .foregroundStyle(Theme.text)
                .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.card))
                .shadow(color: .black.opacity(0.28), radius: 11, y: 6)
                .padding()
                .onTapGesture { calls.dismissNotice() }
                .accessibilityHidden(!calls.noticeStays)
                .accessibilityAddTraits(.isButton)
                .accessibilityHint("Kapatır")
                .allowsHitTesting(calls.noticeStays)
        }
    }
}

private struct Lobby: View {
    let target: GroupCalls.Target
    @ObservedObject private var calls = GroupCalls.shared

    var body: some View {
        let people = calls.participants(target.id), busy = calls.joining != nil
        VStack(spacing: 16) {
            HStack {
                CallButton(icon: "chevron.down", label: "Kapat") { calls.shown = nil }
                Spacer()
            }
            Spacer()
            AvatarView(name: target.title, size: 96, group: !target.direct)
            Text(target.title).font(.mimirTitle).foregroundStyle(Theme.text).multilineTextAlignment(.center)
            Text(status(people.count, busy)).foregroundStyle(Theme.quiet)
            if !target.direct, !people.isEmpty { Text(people.map(\.username).joined(separator: ", ")).multilineTextAlignment(.center) }
            Spacer()
            if let other = calls.active { Text("Katılırsan \"\(other.title)\" aramasından ayrılırsın.").font(.footnote) }
            Text("Katılınca mikrofonun açılır, kameran kapalı başlar.").font(.footnote).foregroundStyle(Theme.quiet)
            Button {
                Task { await calls.join(target.id, title: target.title, direct: target.direct) }
            } label: {
                Label(people.isEmpty ? (target.direct ? "Ara" : "Arama başlat") : "Aramaya katıl", systemImage: "phone.fill").frame(maxWidth: .infinity)
            }
            .buttonStyle(PrimaryButton())
            .disabled(busy)
        }
        .padding()
        .onAppear { calls.refresh(target.id) }
    }

    private func status(_ count: Int, _ busy: Bool) -> String {
        if busy { return "Bağlanılıyor…" }
        if target.direct { return count == 0 ? "Sesli ya da görüntülü konuş" : "Arama sürüyor" }
        return count == 0 ? "Şu anda aramada kimse yok." : "Aramada \(count) kişi var"
    }
}

/// Bir kişinin kutusu.
struct CallTile: Identifiable {
    let session: String
    let name: String
    var own = false
    var muted = false
    var speaking = false
    var sharing = false
    var status: String?
    var camera: RTCVideoTrack?
    var screen: RTCVideoTrack?
    var mirror = false
    /// Aranıyor, henüz açmadı.
    var absent = false

    var id: String { session }

    var description: String {
        [name, status, absent ? nil : muted ? "mikrofonu kapalı" : "mikrofonu açık", camera == nil ? nil : "kamerası açık",
         sharing ? "ekranını paylaşıyor" : nil, speaking ? "konuşuyor" : nil].compactMap { $0 }.joined(separator: ", ")
    }

    static func status(_ status: PeerStatus) -> String? {
        switch status {
        case .connected: nil
        case .connecting: "bağlanıyor…"
        case .reconnecting: "yeniden bağlanıyor…"
        case .needsApproval: "Güvenlik kodu değişti, önce sohbetten onayla"
        case .outdated: "Mimir'i güncellemesi gerekiyor"
        }
    }
}

private struct InCall: View {
    let active: GroupCalls.Active
    let call: GroupCallEngine.State
    @ObservedObject var camera: CameraFeed
    @ObservedObject private var calls = GroupCalls.shared
    @Environment(\.scenePhase) private var phase
    @State private var pinned: String?
    @State private var bare = false

    private var view: CallView { call.view ?? CallView() }

    private var ringing: Bool { active.direct && !call.joining && view.peers.isEmpty }

    private var tiles: [CallTile] {
        let me = CallTile(session: GroupCallEngine.me, name: "Sen", own: true, muted: call.muted || call.held,
                          speaking: call.speaking.contains(GroupCallEngine.me), sharing: view.screen,
                          status: call.joining ? "bağlanıyor…" : nil, camera: view.camera ? camera.track : nil, mirror: camera.front)
        if ringing { return [me, CallTile(session: "aranan", name: active.title, status: "aranıyor…", absent: true)] }
        return [me] + view.peers.map { peer in
            CallTile(session: peer.session, name: peer.username.isEmpty ? "Katılımcı" : peer.username, muted: peer.muted,
                     speaking: call.speaking.contains(peer.session), sharing: peer.screen, status: CallTile.status(peer.status),
                     camera: peer.camera ? call.videos[peer.session]?.camera : nil,
                     screen: peer.screen ? call.videos[peer.session]?.screen : nil)
        }
    }

    var body: some View {
        let tiles = self.tiles
        let stage = view.stage.flatMap { stage in tiles.first { $0.session == stage.session }.map { (tile: $0, source: stage.source) } }
        let others = stage?.source == .camera ? tiles.filter { $0.session != stage?.tile.session } : tiles
        GeometryReader { box in
            let wide = box.size.width > box.size.height
            VStack(spacing: 8) {
                if !bare {
                    header(tiles.count)
                    warnings
                }
                if wide, let stage {
                    HStack(spacing: 8) {
                        StageView(tile: stage.tile, source: stage.source, bare: $bare)
                        if !bare {
                            ScrollView { VStack(spacing: 8) { strip(others) } }.frame(width: 120)
                        }
                    }
                } else if let stage {
                    StageView(tile: stage.tile, source: stage.source, bare: $bare)
                    if !bare {
                        ScrollView(.horizontal) { HStack(spacing: 8) { strip(others) } }.frame(height: 90)
                    }
                } else {
                    grid(tiles)
                }
                if !bare { controls(stage: stage != nil) }
            }
            .padding(bare ? 0 : 8)
        }
        .statusBarHidden(bare)
        .onChange(of: view.stage == nil) { _, none in if none { bare = false } }
        .onChange(of: view.peers.map(\.session)) { _, sessions in
            if let now = pinned, !sessions.contains(now) { pinned = nil }
        }
        .onChange(of: pinned) { report() }
        .onChange(of: phase) { report() }
        .onAppear { report() }
    }

    private func report() { calls.show(phase == .background ? .hidden : .full, pinned: pinned) }

    private func header(_ count: Int) -> some View {
        HStack {
            CallButton(icon: "chevron.down", label: "Küçült") { calls.shown = nil }
            VStack(alignment: .leading) {
                Text(active.title).font(.mimirHeading).foregroundStyle(Theme.text).lineLimit(1)
                Text(call.joining ? "bağlanıyor…" : ringing ? "aranıyor…" : active.direct ? "görüşme sürüyor" : "\(count) kişi").font(.caption).foregroundStyle(Theme.quiet)
            }
            .accessibilityElement(children: .combine)
            Spacer()
        }
    }

    @ViewBuilder private var warnings: some View {
        if view.screen {
            Warning(text: "Ekranın paylaşılıyor", icon: "rectangle.on.rectangle", action: "Durdur") { calls.stopScreen() }
        }
        if call.held {
            Warning(text: "Telefon görüşmesi sürüyor; ses durduruldu", icon: "phone.down", action: "Devam et") {
                Task { await calls.resume() }
            }
        }
    }

    private func grid(_ tiles: [CallTile]) -> some View {
        GeometryReader { box in
            let columns = CallLayout.columns(tiles.count, box.size)
            let rows = (tiles.count + columns - 1) / columns
            VStack(spacing: 8) {
                ForEach(0..<rows, id: \.self) { row in
                    HStack(spacing: 8) {
                        ForEach(tiles[(row * columns)..<min((row + 1) * columns, tiles.count)]) { tile($0, small: false) }
                    }
                }
            }
        }
    }

    private func strip(_ tiles: [CallTile]) -> some View {
        ForEach(tiles) { tile($0, small: true).frame(width: 120, height: 90) }
    }

    @ViewBuilder private func tile(_ tile: CallTile, small: Bool) -> some View {
        if tile.own || tile.camera == nil {
            TileBox(tile: tile, small: small)
        } else {
            Button { pinned = tile.session } label: { TileBox(tile: tile, small: small) }
                .buttonStyle(.plain)
                .accessibilityLabel(tile.description)
                .accessibilityHint("Büyüt")
        }
    }

    private func controls(stage: Bool) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 12) {
                if stage, pinned != nil {
                    CallButton(icon: "arrow.down.right.and.arrow.up.left", label: "Eşit göster") { pinned = nil }
                }
                CallButton(icon: call.muted ? "mic.slash.fill" : "mic.fill", label: call.muted ? "Mikrofonu aç" : "Mikrofonu kapat",
                           tone: call.muted ? .alert : .plain) { calls.setMuted(!call.muted) }
                CallButton(icon: view.camera ? "video.fill" : "video.slash.fill",
                           label: view.cameraPending ? "Kamera açılıyor" : view.camera ? "Kamerayı kapat" : "Kamerayı aç",
                           tone: view.camera ? .on : .plain) { Task { await calls.setCamera(!view.camera) } }
                    .disabled(call.view == nil || view.cameraPending)
                if view.camera {
                    CallButton(icon: "arrow.triangle.2.circlepath.camera", label: "Kamerayı çevir") { calls.switchCamera() }
                }
                if view.screen {
                    CallButton(icon: "rectangle.on.rectangle.slash", label: "Paylaşımı durdur", tone: .on) { calls.stopScreen() }
                } else if ScreenSharing.available, call.view != nil {
                    // Yayını yalnızca sistemin kendi düğmesi başlatabilir; üstteki resim onu tanıtır.
                    CallButton(icon: "rectangle.on.rectangle", label: view.screenPending ? "Paylaşım başlıyor" : "Ekranı paylaş") {}
                        .accessibilityHidden(true)
                        .allowsHitTesting(false)
                        .overlay { BroadcastPicker() }
                }
                RouteMenu(audio: calls.audio)
                CallButton(icon: "phone.down.fill", label: "Aramadan ayrıl", tone: .leave) { calls.leave() }
            }
            .padding(.horizontal, 8)
        }
        .defaultScrollAnchor(.center)
    }
}

private struct Warning: View {
    let text: String
    let icon: String
    let action: String
    let run: () -> Void

    var body: some View {
        HStack {
            Label(text, systemImage: icon).font(.footnote)
            Spacer()
            Button(action, action: run).font(.footnote.bold())
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .foregroundStyle(Theme.warnText)
        .background(Theme.warnBg, in: RoundedRectangle(cornerRadius: Theme.card))
    }
}

private struct TileBox: View {
    let tile: CallTile
    let small: Bool

    var body: some View {
        ZStack(alignment: .bottomLeading) {
            Theme.raised
            if let track = tile.camera {
                VideoPane(track: track, mirror: tile.mirror)
            } else {
                VStack(spacing: 6) {
                    AvatarView(name: tile.name, size: small ? 36 : 72)
                    if !small, let status = tile.status {
                        Text(status).font(.caption).foregroundStyle(Theme.quiet).multilineTextAlignment(.center)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            NameTag(tile: tile).padding(6)
        }
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(Theme.ok, lineWidth: tile.speaking ? 3 : 0) }
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tile.description)
    }
}

private struct NameTag: View {
    let tile: CallTile

    var body: some View {
        HStack(spacing: 4) {
            if tile.muted { Image(systemName: "mic.slash.fill").foregroundStyle(Theme.error) }
            if tile.sharing { Image(systemName: "rectangle.on.rectangle") }
            Text(tile.name).lineLimit(1)
        }
        .font(.caption2)
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
        .foregroundStyle(Theme.text).background(Theme.panel.opacity(0.9), in: Capsule())
    }
}

/// Büyük görüntü: iki parmakla büyür, çift dokunuş yakınlaştırır, tek dokunuş düğmeleri gizler.
private struct StageView: View {
    let tile: CallTile
    let source: CallSource
    @Binding var bare: Bool
    @State private var video = CGSize.zero
    @State private var zoom = Zoom()
    @State private var base = Zoom()

    private var track: RTCVideoTrack? { source == .screen ? tile.screen : tile.camera }

    var body: some View {
        GeometryReader { geometry in
            let box = geometry.size, content = CallLayout.fit(video, in: box)
            ZStack(alignment: .bottomLeading) {
                Color.black
                if let track {
                    VideoPane(track: track, whole: true) { video = $0 }
                        .id(ObjectIdentifier(track))
                        .scaleEffect(zoom.scale)
                        .offset(x: zoom.x, y: zoom.y)
                } else {
                    ProgressView().tint(.white).frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                if !bare {
                    Text(source == .screen ? "\(tile.name) · ekran" : tile.name)
                        .font(.caption2)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .foregroundStyle(Theme.text).background(Theme.panel.opacity(0.9), in: Capsule())
                        .padding(8)
                }
            }
            .clipped()
            .contentShape(Rectangle())
            .gesture(tap(content, box))
            .simultaneousGesture(move(content, box))
            .onChange(of: box) { set(Zoom()) }
        }
        .clipShape(RoundedRectangle(cornerRadius: bare ? 0 : 14))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(source == .screen ? "\(tile.name) ekranını paylaşıyor" : "\(tile.name), büyük görüntü")
        .accessibilityHint("İki parmakla büyütebilirsin.")
        .accessibilityAction(named: zoom.scale > 1 ? "Uzaklaştır" : "Yakınlaştır") {
            set(zoom.scale > 1 ? Zoom() : Zoom(scale: Zoom.step))
        }
        .accessibilityAction(named: "Düğmeleri göster ya da gizle") { bare.toggle() }
        .onChange(of: tile.session) { set(Zoom()) }
        .onChange(of: source) { set(Zoom()) }
    }

    private func set(_ next: Zoom) {
        zoom = next
        base = next
    }

    private func tap(_ content: CGSize, _ box: CGSize) -> some Gesture {
        SpatialTapGesture(count: 2).onEnded { value in
            let center = CGPoint(x: value.location.x - box.width / 2, y: value.location.y - box.height / 2)
            withAnimation { set(zoom.scale > 1 ? Zoom() : zoom.by(Zoom.step, center: center, content: content, box: box)) }
        }
        .exclusively(before: TapGesture().onEnded { withAnimation { bare.toggle() } })
    }

    // İkisi tek adımda hesaplanır; ayrı ayrı uygulanırsa görüntü titrer.
    private func move(_ content: CGSize, _ box: CGSize) -> some Gesture {
        MagnifyGesture().simultaneously(with: DragGesture())
            .onChanged { value in
                let anchor = value.first?.startAnchor ?? .center
                let center = CGPoint(x: (anchor.x - 0.5) * box.width, y: (anchor.y - 0.5) * box.height)
                zoom = base.by(value.first?.magnification ?? 1, pan: value.second?.translation ?? .zero,
                               center: center, content: content, box: box)
            }
            .onEnded { _ in base = zoom }
    }
}

struct CallButton: View {
    enum Tone { case plain, on, alert, leave }

    let icon: String
    let label: String
    var tone = Tone.plain
    let action: () -> Void

    var body: some View {
        Button(action: action) { CallIcon(icon: icon, tone: tone) }
            .buttonStyle(.plain)
            .accessibilityLabel(label)
    }
}

private struct CallIcon: View {
    let icon: String
    var tone = CallButton.Tone.plain

    var body: some View {
        Image(systemName: icon)
            .font(.title3)
            .foregroundStyle(ink)
            .frame(width: 52, height: 52)
            .background(fill, in: Circle())
            .contentShape(Circle())
    }

    private var ink: Color {
        switch tone {
        case .plain: Theme.text
        case .on: Theme.onPrimary
        case .alert, .leave: Theme.onError
        }
    }

    private var fill: Color {
        switch tone {
        case .plain: Theme.raised
        case .on: Theme.primary
        case .alert, .leave: Theme.error
        }
    }
}

private struct RouteMenu: View {
    @ObservedObject var audio: CallAudio

    var body: some View {
        Menu {
            ForEach(audio.routes) { route in
                Button { audio.select(route) } label: {
                    Label(route.name, systemImage: route == audio.current ? "checkmark" : route.icon)
                }
                .accessibilityValue(route == audio.current ? "Seçili" : "")
            }
        } label: {
            CallIcon(icon: audio.current?.icon ?? "speaker.wave.2.fill")
        }
        .accessibilityLabel("Ses: \(audio.current?.name ?? "Hoparlör")")
    }
}

/// Sistemin yayın düğmesi; kendi resmi gizlenir, dokunuşu ve onayı sistem yönetir.
private struct BroadcastPicker: UIViewRepresentable {
    func makeUIView(context: Context) -> RPSystemBroadcastPickerView {
        let picker = RPSystemBroadcastPickerView(frame: CGRect(x: 0, y: 0, width: 52, height: 52))
        picker.preferredExtension = ScreenSharing.extensionId
        picker.showsMicrophoneButton = false
        for case let button as UIButton in picker.subviews {
            button.setImage(UIImage(), for: .normal)
            button.accessibilityLabel = "Ekranı paylaş"
        }
        return picker
    }

    func updateUIView(_ view: RPSystemBroadcastPickerView, context: Context) {}
}

/// Ekrandan çıkınca da aramada olduğu unutulmasın.
struct ActiveCallBar: View {
    @ObservedObject private var calls = GroupCalls.shared

    var body: some View {
        if let active = calls.active {
            let sharing = calls.call.view?.screen == true
            HStack(spacing: 14) {
                Label("\(sharing ? "Ekranın paylaşılıyor" : "Aramadasın"): \(active.title)",
                      systemImage: sharing ? "rectangle.on.rectangle" : "phone.fill")
                    .font(.footnote)
                    .lineLimit(1)
                Spacer()
                if sharing { Button("Durdur") { calls.stopScreen() }.font(.footnote.bold()) }
                Button { calls.setMuted(!calls.call.muted) } label: {
                    Image(systemName: calls.call.muted ? "mic.slash.fill" : "mic.fill").frame(minWidth: 32, minHeight: 32)
                }
                .accessibilityLabel(calls.call.muted ? "Mikrofonu aç" : "Mikrofonu kapat")
                Button("Aç") { calls.open(active.conversationId, title: active.title, direct: active.direct) }
                    .font(.footnote.bold())
                    .accessibilityLabel("Arama ekranını aç")
                Button("Ayrıl") { calls.leave() }
                    .font(.footnote.bold())
                    .accessibilityLabel("Aramadan ayrıl")
            }
            .padding(.horizontal)
            .padding(.vertical, 8)
            .foregroundStyle(sharing ? Theme.warnText : Theme.text)
            .background(sharing ? Theme.warnBg : Theme.raised)
        }
    }
}
