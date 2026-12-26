'use strict';

/*
 * Grup araması. Herkes herkese doğrudan bağlanır: ses sunucuda çözülmez, karıştırılmaz.
 * Aramaya giren, içeridekilerin hepsine teklif gönderir; teklifler uçtan uca şifreli taşınır.
 */
class GroupCall {
  constructor(host, onChange) {
    this.host = host;
    this.onChange = onChange;
    this.peers = new Map();
    this.others = [];
    this.warnings = new Map();
    this.levels = new Map();
    this.active = null;
    this.muted = false;
  }

  static get supported() {
    return Boolean(window.RTCPeerConnection && navigator.mediaDevices?.getUserMedia);
  }

  async join(conversationId, title) {
    if (this.active) await this.leave();
    if (!GroupCall.supported) throw new Error('Bu cihazın pencere motoru sesli aramayı desteklemiyor. Telefonundan katılabilirsin.');
    const active = { conversationId, title, session: crypto.randomUUID() };
    this.active = active;
    this.muted = false;
    this.onChange();
    try {
      active.stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } })
        .catch(() => { throw new Error('Mikrofona izin verilmedi ya da mikrofon bulunamadı.'); });
      const turn = await this.host.call('turnCredentials');
      const urls = turn.urls.filter(Boolean);
      active.ice = urls.length ? [{ urls, username: turn.username, credential: turn.credential }] : [];
      const { participants } = await this.host.call('joinCall', { conversationId, session: active.session });
      if (this.active !== active) return this.#close(active);
      this.others = participants.filter((p) => p.sessionId !== active.session);
      for (const p of this.others) this.#offer(p);
      active.beat = setInterval(() => this.#beat(), 15000);
      active.meter = setInterval(() => this.#measure(), 400);
    } catch (e) {
      if (this.active === active) this.active = null;
      this.#close(active);
      this.onChange();
      throw e;
    }
    this.onChange();
  }

  async leave() {
    const active = this.active;
    if (!active) return;
    this.active = null;
    this.#close(active);
    this.onChange();
    await this.host.call('leaveCall', { conversationId: active.conversationId, session: active.session }).catch(() => {});
  }

  toggleMute() {
    if (!this.active?.stream) return;
    this.muted = !this.muted;
    for (const track of this.active.stream.getTracks()) track.enabled = !this.muted;
    this.onChange();
    this.#beat();
  }

  speaking(userId) {
    return (this.levels.get(userId) ?? 0) > 0.02;
  }

  /** Karşı taraftan ses gelene kadar "bağlanıyor" görünür. */
  connected(sessionId) {
    return sessionId === this.active?.session || this.peers.get(sessionId)?.pc.connectionState === 'connected';
  }

  update(payload) {
    if (!this.active) return;
    if (payload.type === 'call' && payload.state.conversationId === this.active.conversationId) this.#reconcile(payload.state.participants);
    if (payload.type === 'signal' && payload.signal.conversationId === this.active.conversationId) this.#signal(payload.signal);
  }

  #close(active) {
    clearInterval(active.beat);
    clearInterval(active.meter);
    active.stream?.getTracks().forEach((track) => track.stop());
    for (const session of [...this.peers.keys()]) this.#drop(session);
    this.others = [];
    this.warnings.clear();
    this.levels.clear();
  }

  #drop(session) {
    const peer = this.peers.get(session);
    if (!peer) return;
    this.peers.delete(session);
    clearTimeout(peer.timer);
    peer.pc.onconnectionstatechange = null;
    peer.pc.close();
    peer.audio.remove();
  }

  async #beat() {
    const active = this.active;
    if (!active) return;
    try {
      const { participants } = await this.host.call('beatCall', { conversationId: active.conversationId, session: active.session, muted: this.muted });
      if (this.active === active) this.#reconcile(participants);
      active.lost = 0;
    } catch {
      // Uzun kopmada sunucu bizi düşürür; bağlantı gelince yeni oturumla girilir.
      if (this.active !== active || (active.lost = (active.lost ?? 0) + 1) < 3) return;
      const { conversationId, title } = active;
      const muted = this.muted;
      await this.leave();
      await this.join(conversationId, title).catch(() => {});
      if (muted && !this.muted) this.toggleMute();
    }
  }

  #reconcile(participants) {
    // Haber, katılma yanıtından önce de gelebilir; listede biz yoksak eskidir.
    if (!participants.some((p) => p.sessionId === this.active.session)) return;
    this.others = participants.filter((p) => p.sessionId !== this.active.session);
    const present = new Set(this.others.map((p) => p.sessionId));
    for (const session of [...this.peers.keys()]) if (!present.has(session)) this.#drop(session);
    for (const p of this.others) {
      if (this.peers.has(p.sessionId)) continue;
      // Yeni giren bize teklif gönderir; gelmezse sıradaki yoklamada biz göndeririz.
      p.waited = (this.active.waiting?.get(p.sessionId) ?? 0) + 1;
      (this.active.waiting ??= new Map()).set(p.sessionId, p.waited);
      if (p.waited > 3) this.#offer(p);
    }
    this.onChange();
  }

  #connect(person) {
    this.#drop(person.sessionId);
    const pc = new RTCPeerConnection({ iceServers: this.active.ice });
    const audio = document.createElement('audio');
    audio.autoplay = true;
    audio.setAttribute('playsinline', '');
    document.body.append(audio);
    for (const track of this.active.stream.getTracks()) pc.addTrack(track, this.active.stream);
    pc.ontrack = (event) => {
      audio.srcObject = event.streams[0] ?? new MediaStream([event.track]);
      audio.play().catch(() => {});
    };
    const peer = { pc, audio, person };
    this.peers.set(person.sessionId, peer);
    pc.onconnectionstatechange = () => {
      this.onChange();
      if (pc.connectionState === 'connected') clearTimeout(peer.timer);
      if (pc.connectionState === 'failed' && peer.offered) this.#retry(person, 500);
    };
    return peer;
  }

  #retry(person, wait) {
    const peer = this.peers.get(person.sessionId);
    if (!peer) return;
    clearTimeout(peer.timer);
    peer.timer = setTimeout(() => {
      if (this.active && this.peers.get(person.sessionId) === peer && peer.pc.connectionState !== 'connected') this.#offer(person);
    }, wait);
  }

  async #offer(person) {
    const active = this.active;
    const peer = this.#connect(person);
    peer.offered = crypto.randomUUID();
    try {
      await peer.pc.setLocalDescription(await peer.pc.createOffer());
      await gathered(peer.pc);
      if (this.active !== active || this.peers.get(person.sessionId) !== peer) return;
      await this.#send(person, { type: 'offer', sdp: peer.pc.localDescription.sdp, n: peer.offered });
      this.warnings.delete(person.userId);
      this.#retry(person, 15000);
    } catch (e) {
      if (this.active !== active) return;
      if (e?.code === 'needsApproval') this.warnings.set(person.userId, `${person.username} cihaz değiştirmiş. Birebir sohbetinizde güvenlik kodunu onaylayınca sesi açılır.`);
      this.#retry(person, 8000);
      this.onChange();
    }
  }

  async #signal({ fromUserId, fromSession, signal }) {
    const active = this.active;
    let peer = this.peers.get(fromSession);
    if (signal.type === 'answer') {
      if (peer?.offered !== signal.n || peer.pc.signalingState !== 'have-local-offer') return;
      await peer.pc.setRemoteDescription({ type: 'answer', sdp: signal.sdp }).catch(() => {});
      return;
    }
    // İki taraf aynı anda teklif ettiyse küçük oturum numarasınınki geçerlidir.
    if (peer?.offered && peer.pc.signalingState === 'have-local-offer' && active.session < fromSession) return;
    if (!active.ice || !active.stream) return;
    const person = this.others.find((p) => p.sessionId === fromSession) ?? { userId: fromUserId, sessionId: fromSession, username: '' };
    peer = this.#connect(person);
    try {
      await peer.pc.setRemoteDescription({ type: 'offer', sdp: signal.sdp });
      await peer.pc.setLocalDescription(await peer.pc.createAnswer());
      await gathered(peer.pc);
      if (this.active === active && this.peers.get(fromSession) === peer) {
        await this.#send(person, { type: 'answer', sdp: peer.pc.localDescription.sdp, n: signal.n });
      }
    } catch { /* Teklif eden yanıt alamayınca yeniden dener. */ }
  }

  #send(person, signal) {
    const { conversationId, session } = this.active;
    return this.host.call('signalCall', { conversationId, session, toUser: person.userId, toSession: person.sessionId, signal });
  }

  async #measure() {
    const levels = new Map();
    for (const { pc, person } of this.peers.values()) {
      for (const s of (await pc.getStats().catch(() => new Map())).values()) {
        if (s.type === 'inbound-rtp' && s.kind === 'audio') levels.set(person.userId, s.audioLevel ?? 0);
        if (s.type === 'media-source' && s.kind === 'audio' && !this.muted) levels.set(this.host.me.id, s.audioLevel ?? 0);
      }
    }
    const spoke = (map) => [...map].filter(([, v]) => v > 0.02).map(([id]) => id).join();
    const changed = spoke(levels) !== spoke(this.levels);
    this.levels = levels;
    if (changed && this.active) this.onChange();
  }
}

/** Adaylar tek mesajda gider; ulaşılamayan bir adres bekletmesin diye süre sınırlıdır. */
function gathered(pc) {
  return new Promise((done) => {
    if (pc.iceGatheringState === 'complete') return done();
    const timer = setTimeout(done, 2500);
    pc.addEventListener('icegatheringstatechange', () => {
      if (pc.iceGatheringState !== 'complete') return;
      clearTimeout(timer);
      done();
    });
  });
}

/** Aramadakiler, sessize alma ve ayrılma düğmeleri. */
function callBar(call, participants, conversationId, title, onError) {
  const here = call.active?.conversationId === conversationId;
  const attempt = (work) => async () => { try { await work(); } catch (e) { onError(message(e)); } };
  const people = participants.map((p) => {
    const state = p.muted ? 'sessizde' : call.speaking(p.userId) ? 'konuşuyor' : here && !call.connected(p.sessionId) ? 'bağlanıyor' : '';
    return el('span', { className: `voice${state === 'konuşuyor' ? ' speaking' : ''}`, title: state },
      el('span', { textContent: p.muted ? '🔇' : '🎙' }), p.username, state === 'bağlanıyor' ? '…' : null);
  });
  const buttons = here
    ? [el('button', { textContent: call.muted ? 'Sesi aç' : 'Sessize al', ariaPressed: String(call.muted), on: { click: () => call.toggleMute() } }),
      el('button', { className: 'danger', textContent: 'Aramadan ayrıl', on: { click: () => call.leave() } })]
    : [el('button', { className: 'primary', textContent: participants.length ? 'Aramaya katıl' : 'Sesli arama aç', on: { click: attempt(() => call.join(conversationId, title)) } })];
  return el('div', { className: 'callbar' },
    el('div', { className: 'voices' }, ...(people.length ? people : [el('span', { className: 'quiet', textContent: 'Aramada kimse yok' })])),
    el('div', { className: 'callbuttons' }, ...buttons),
    ...(here ? [...call.warnings.values()].map((w) => el('p', { className: 'error', textContent: w })) : []));
}
