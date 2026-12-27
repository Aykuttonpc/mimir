'use strict';

/*
 * Grup aramasının penceresi. Bağlantı, ses, kamera ve ekran Rust tarafındadır (desktop/call);
 * burada yalnızca durum gösterilir ve kullanıcının isteği iletilir.
 */
const CAMERA = 'M3.5 7.5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2zM15.5 10.5l5-3v9l-5-3';
const SCREEN = 'M3 5.5a1.5 1.5 0 0 1 1.5-1.5h15a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5h-15a1.5 1.5 0 0 1-1.5-1.5zM8.5 20h7M12 16v4M12 13V7.2M9.3 9.6L12 7l2.7 2.6';
const TUNE = 'M4 7h9M17 7h3M4 17h3M11 17h9M13 7a2 2 0 1 0 4 0a2 2 0 1 0-4 0M7 17a2 2 0 1 0 4 0a2 2 0 1 0-4 0';
const EXPAND = 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5';
const SHRINK = 'M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5';
const CROSSED = 'M4 3l16 18';

/** Arama sürdükçe ekranda kalır: giderilmeden ses gelmez ya da gitmez. */
const AUDIO = {
  sound_missing: 'Ses aygıtı bulunamadı: kimseyi duyamazsın, sesin de gitmez. Kulaklığını ya da hoparlörünü tak; Linux’ta PipeWire ya da PulseAudio’nun çalıştığından emin ol. Sonra aramadan ayrılıp yeniden katıl.',
  microphone_missing: 'Mikrofon bulunamadı. Ötekileri duyarsın ama sesin gitmez. Mikrofonunu takıp aramaya yeniden katıl.',
  microphone_blocked: 'Mikrofon açılamadı, sesin gitmiyor. Sistem ayarlarından mikrofon iznini aç (Windows’ta Gizlilik ve güvenlik, Mikrofon), mikrofonu kullanan başka uygulama varsa kapat, sonra yeniden katıl.',
  speaker_missing: 'Hoparlör ya da kulaklık bulunamadı, kimseyi duyamazsın. Takıp aramaya yeniden katıl.',
};

const NOTICES = {
  camera_full: 'Aynı anda en fazla 4 kamera açılabilir.',
  screen_busy: 'Şu anda başka biri ekranını paylaşıyor.',
  camera_unavailable: 'Kamera açılamadı. Bağlı olduğundan ve başka bir uygulamanın kullanmadığından emin ol.',
  screen_unavailable: 'Ekran paylaşılamadı.',
  camera_lost: 'Kameranın bağlantısı koptu.',
  sound_unavailable: 'Ekranın paylaşılıyor ama bilgisayarının sesi alınamadı, karşıdakiler yalnızca görüntüyü alır.',
  screen_ended: 'Ekran paylaşımın bitti.',
  replaced: 'Aramaya başka bir cihazından girdin, burada kapandı.',
  ended: 'Aramadan düştün. İstersen yeniden katıl.',
};

const sharesSound = () => localStorage.getItem('arama-yayin-sesi') !== 'kapali';

function soundChoice() {
  const box = el('input', { type: 'checkbox', checked: sharesSound(), on: { change: () => localStorage.setItem('arama-yayin-sesi', box.checked ? 'acik' : 'kapali') } });
  return el('label', { className: 'pick' }, box, el('span', {}, 'Ekranla birlikte bilgisayarın sesini de gönder',
    el('small', { textContent: 'Müzik ve bildirimler dahil çalan her şey duyulur. Aramadakilerin kendi sesi geri gitmez.' })));
}

/** Yerinde değişen düğme: baştan çizilseydi klavye odağı her ses değişiminde kaybolurdu. */
function toggle(click, className = '') {
  const node = el('button', { on: { click } });
  let shown = '';
  node.set = (label, path, { off = false, on = false, busy = false, bare = false } = {}) => {
    const now = [label, path, off, on, busy].join();
    if (now === shown) return node;
    shown = now;
    node.className = `mic ${className}${off ? ' off' : ''}${on ? ' on' : ''}`;
    node.ariaBusy = String(busy);
    node.title = node.ariaLabel = label;
    node.replaceChildren(drawn('arama', off ? path + CROSSED : path), ...(bare ? [] : [el('span', { textContent: label })]));
    return node;
  };
  return node;
}

class VoiceCall {
  constructor(host, invoke, onChange) {
    Object.assign(this, { host, invoke, onChange, state: null, joining: null, pinned: null, warning: '', sound: '', pictures: new Map() });
    const act = (work) => async () => { try { await work(); } catch (e) { this.warn(message(e)); } };

    this.mic = [0, 1, 2].map(() => toggle(() => this.toggleMute()));
    this.camera = [0, 1].map((i) => toggle(act(() => this.toggleCamera()), i ? 'bare' : ''));
    this.share = toggle(act(() => this.toggleShare()));
    this.tune = toggle(act(() => this.settings()), 'bare').set('Mikrofon, hoparlör ve kamera seç', TUNE, { bare: true });
    this.exit = [0, 1].map(() => el('button', { className: 'danger', textContent: 'Ayrıl', title: 'Aramadan ayrıl', on: { click: () => this.leave() } }));
    this.enter = el('button', { className: 'primary', on: { click: act(() => this.join(this.at.id, this.at.title)) } });
    this.voices = el('div', { className: 'voices' });
    this.note = el('p', { className: 'error', role: 'alert' });
    this.bar = el('div', { className: 'callbar' }, this.voices,
      el('div', { className: 'callbuttons' }, this.enter, this.mic[0], this.camera[0], this.share, this.tune, this.exit[0]), this.note);

    this.cardTitle = el('strong');
    this.cardNote = el('p', { className: 'error', role: 'alert' });
    this.cardButtons = el('div', { className: 'pair' }, this.mic[1], this.camera[1], this.exit[1]);
    this.card = el('div', { className: 'callcard' }, this.cardTitle, this.cardButtons, this.cardNote);

    this.sharingText = el('span');
    this.sharing = el('div', { className: 'sharing' }, drawn('arama', SCREEN), this.sharingText,
      el('button', { textContent: 'Paylaşımı durdur', on: { click: () => this.voice('stopShare') } }));

    this.big = el('div', { className: 'main' });
    this.strip = el('div', { className: 'strip' });
    this.caption = el('span', { className: 'caption' });
    this.wide = toggle(() => this.fullscreen(!this.full));
    this.stage = el('section', { className: 'callstage', ariaLabel: 'Aramadaki görüntüler' }, this.big, this.strip,
      el('div', { className: 'stagebar' }, this.caption, this.mic[2], this.wide));
    this.stage.hidden = true;
    this.stage.addEventListener('mousemove', () => this.#wake());
    this.big.addEventListener('dblclick', () => this.fullscreen(!this.full));
    this.said = el('p', { className: 'unseen', role: 'status' });

    document.addEventListener('visibilitychange', () => this.look());
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && this.full) this.fullscreen(false); });
  }

  voice(command, args = {}) {
    return this.invoke('voice', { command, args });
  }

  get active() {
    const id = this.joining ?? (this.state?.status === 'on' ? this.state.conversationId : null);
    return id && { conversationId: id, title: this.host.title(id) };
  }

  get muted() { return Boolean(this.state?.muted); }

  speaking(userId) {
    if (this.state?.status !== 'on') return false;
    if (userId === this.host.me.id) return this.state.speaking && !this.muted;
    return this.state.peers.some((p) => p.userId === userId && p.speaking && !p.muted);
  }

  /** Pencere yenilendiyse arama Rust tarafında sürüyor olabilir. */
  async resume() {
    this.#take(await this.voice('state').catch(() => null));
  }

  async join(conversationId) {
    this.warn('');
    this.joining = conversationId;
    this.onChange();
    try {
      const saved = (name) => localStorage.getItem(`arama-${name}`) || null;
      this.#take(await this.voice('join', { conversationId, muted: false, microphone: saved('microphone'), speaker: saved('speaker') }));
    } finally {
      this.joining = null;
      this.onChange();
    }
  }

  async leave() {
    this.fullscreen(false);
    await this.voice('leave').catch(() => {});
  }

  toggleMute() { return this.voice('mute', { muted: !this.muted }); }

  toggleCamera() {
    const on = !(this.state.camera || this.state.cameraPending);
    return this.voice('camera', { on, device: localStorage.getItem('arama-camera') || null });
  }

  async toggleShare() {
    if (this.state.screen || this.state.screenPending) return this.voice('stopShare');
    if (this.state.peers.some((p) => p.screen)) throw new Error(NOTICES.screen_busy);
    const { system, sources } = await this.voice('sources');
    if (system) return this.voice('share', { sound: sharesSound() });
    const row = ({ id, title, kind }, i, all) => {
      const alone = all.filter((s) => s.kind === 'screen').length === 1;
      const name = kind === 'screen' ? (alone ? 'Bütün ekran' : `Ekran ${i + 1}`) : title;
      return el('button', { className: 'source', on: { click: () => { this.host.closeSheet(); this.voice('share', { source: id, sound: sharesSound() }); } } },
        drawn('arama', SCREEN), el('span', { textContent: name }));
    };
    const windows = sources.filter((s) => s.kind === 'window');
    this.host.sheet('Ekranını paylaş',
      el('p', { className: 'quiet', textContent: 'Seçtiğinde görünen her şeyi aramadakiler de görür.' }), soundChoice(),
      el('div', { className: 'sources' }, ...sources.filter((s) => s.kind === 'screen').map(row),
        windows.length ? el('h3', { textContent: 'Pencereler' }) : null, ...windows.map(row),
        sources.length ? null : el('p', { className: 'error', textContent: 'Paylaşılabilecek ekran bulunamadı.' })));
  }

  async settings() {
    const list = await this.voice('devices');
    const field = (label, name, devices, change) => {
      const saved = localStorage.getItem(`arama-${name}`) ?? '';
      const pick = el('select', { on: { change: () => { localStorage.setItem(`arama-${name}`, pick.value); change(pick.value || null); } } },
        el('option', { value: '', textContent: 'Sistemin seçtiği' }), ...devices.map((d) => el('option', { value: d.id, textContent: d.name })));
      pick.value = devices.some((d) => d.id === saved) ? saved : '';
      return el('label', { className: 'field' }, label, pick);
    };
    this.host.sheet('Ses ve kamera',
      field('Mikrofon', 'microphone', list.microphones, (id) => this.voice('microphone', { id })),
      field('Hoparlör', 'speaker', list.speakers, (id) => this.voice('speaker', { id })),
      field('Kamera', 'camera', list.cameras, (device) => this.state?.camera && this.voice('camera', { on: true, device })),
      soundChoice());
  }

  update(payload) {
    if (payload.type === 'voice') this.#take(payload.state);
  }

  /** `stays`: kullanıcı başında değilken olan şey, görülene dek yazılı kalır. */
  warn(text, stays = false) {
    this.warning = text;
    clearTimeout(this.fading);
    if (text && !stays) this.fading = setTimeout(() => this.warn(''), 10000);
    this.onChange();
  }

  #take(state) {
    const before = this.state;
    this.state = state;
    if (state?.status !== 'on' || state.session !== before?.session) this.sound = '';
    if (state?.status === 'on' && AUDIO[state.notice?.code]) this.sound = AUDIO[state.notice.code];
    if (['ended', 'replaced'].includes(state?.status)) this.warn(NOTICES[state.status]);
    if (state?.notice && state.notice.id !== (before?.session === state.session ? before.notice?.id : undefined) && !AUDIO[state.notice.code]) this.warn(NOTICES[state.notice.code] ?? '');
    this.#say(before, state);
    this.#wait(state);
    this.onChange();
  }

  /** Onaylanmamış yeni cihaza kimse yanıt veremez; kullanıcı sonsuza dek "bağlanıyor" görmesin. */
  #wait(state) {
    if (state?.status === 'on' && state.peers.length && state.peers.every((p) => p.status === 'connecting')) {
      this.waiting ??= setTimeout(() => { this.stuck = true; this.onChange(); }, 20000);
      return;
    }
    clearTimeout(this.waiting);
    this.waiting = null;
    this.stuck = false;
  }

  /** Görmeyen kullanıcı için: kim geldi, kim ekranını paylaşıyor. */
  #say(before, state) {
    if (before?.status !== 'on' || state?.status !== 'on') return;
    const said = [];
    const old = new Map(before.peers.map((p) => [p.session, p]));
    for (const p of state.peers) {
      if (!old.has(p.session)) said.push(`${p.username} aramaya katıldı.`);
      if (p.screen && !old.get(p.session)?.screen) said.push(`${p.username} ekranını paylaşıyor.`);
      if (!p.screen && old.get(p.session)?.screen) said.push(`${p.username} paylaşımı bitirdi.`);
      old.delete(p.session);
    }
    for (const p of old.values()) said.push(`${p.username} aramadan ayrıldı.`);
    if (state.screen && !before.screen) said.push('Ekranın paylaşılıyor.');
    if (state.camera && !before.camera) said.push('Kameran açık.');
    if (said.length) this.said.textContent = said.join(' ');
  }

  /** `here`: açık sohbet aramanın sohbeti mi. Görünmeyen görüntü karşıdan hiç istenmez. */
  render(here) {
    const on = this.state?.status === 'on' ? this.state : null;
    const mic = on?.muted ? 'Mikrofonu aç' : 'Mikrofonu kapat';
    for (const button of this.mic) { button.set(mic, MIC, { off: on?.muted }); button.disabled = !on; }
    const lit = on?.camera || on?.cameraPending;
    this.camera.forEach((button, i) => { button.set(lit ? 'Kamerayı kapat' : 'Kamerayı aç', CAMERA, { on: lit, busy: on?.cameraPending, bare: i > 0 }); button.disabled = !on; });
    this.camera[1].hidden = !lit;
    const shares = on?.screen || on?.screenPending;
    this.share.set(on?.screenPending && !on.screen ? 'Paylaşımdan vazgeç' : shares ? 'Paylaşımı durdur' : 'Ekran paylaş', SCREEN, { on: shares, busy: on?.screenPending });
    this.share.disabled = !on;
    this.cardTitle.textContent = this.active ? `Aramadasın: ${this.active.title}` : '';
    this.cardButtons.hidden = !this.active;
    // Arama çubuğu ekrandaysa uyarı orada yazar.
    const note = this.bar.checkVisibility() ? '' : this.warning || this.sound;
    if (this.cardNote.textContent !== note) this.cardNote.textContent = note;
    this.sharing.hidden = !on?.screen;
    this.sharingText.textContent = on?.screen ? `${on.sound ? 'Ekranını ve bilgisayarın sesini' : 'Ekranını'} paylaşıyorsun: ${this.active.title}` : '';
    this.here = Boolean(here && on);
    this.#tiles(this.here ? on : null);
    this.look();
  }

  look() {
    if (this.state?.status !== 'on') { this.told = null; return; }
    const showing = this.here && !document.hidden ? 'full' : 'hidden';
    const now = [this.state.session, showing, this.pinned].join();
    if (now === this.told) return;
    this.told = now;
    this.voice('show', { showing, pinned: this.pinned }).catch(() => {});
  }

  #tiles(on) {
    const tiles = [];
    for (const p of on?.peers ?? []) {
      if (p.screen) tiles.push({ session: p.session, kind: 'screen', name: `${p.username}, ekran`, person: p });
      if (p.camera) tiles.push({ session: p.session, kind: 'camera', name: p.username, person: p });
    }
    if (on?.camera) tiles.push({ session: 'self', kind: 'camera', name: 'Sen' });
    if (on?.screen) tiles.push({ session: 'self', kind: 'screen', name: 'Paylaştığın ekran' });
    const key = (t) => `${t.session}:${t.kind}`;
    const wanted = new Set(tiles.map(key));
    for (const [id, tile] of this.pictures) if (!wanted.has(id)) { tile.picture.stop(); tile.node.remove(); this.pictures.delete(id); }

    const stage = on?.stage && `${on.stage.session}:${on.stage.source}`;
    for (const t of tiles) {
      const tile = this.pictures.get(key(t)) ?? this.#tile(t);
      this.pictures.set(key(t), tile);
      const large = key(t) === stage;
      const place = large ? this.big : this.strip;
      if (tile.node.parentNode !== place) {
        const focused = document.activeElement === tile.node;
        place.append(tile.node);
        if (focused) tile.node.focus();
      }
      tile.name.textContent = t.name;
      tile.node.classList.toggle('speaking', Boolean(t.kind === 'camera' && (t.person ? t.person.speaking : on.speaking && !on.muted)));
      if (tile.node.tagName === 'BUTTON') {
        const pinned = large && this.pinned === t.session;
        tile.node.ariaPressed = String(pinned);
        tile.node.title = pinned ? 'Küçült' : 'Büyüt';
      }
    }
    this.stage.hidden = !tiles.length;
    this.stage.classList.toggle('staged', this.big.childElementCount > 0);
    this.stage.dataset.count = this.strip.childElementCount;
    const sharer = on?.peers.find((p) => p.screen);
    this.caption.textContent = sharer ? `${sharer.username} ekranını paylaşıyor` : '';
    this.wide.set(this.full ? 'Tam ekrandan çık' : 'Tam ekran', this.full ? SHRINK : EXPAND);
    if (this.full && !tiles.length) this.fullscreen(false);
    if (this.pinned && on && !on.peers.some((p) => p.session === this.pinned && p.camera)) this.pinned = null;
  }

  #tile({ session, kind }) {
    const picture = new Picture(session, kind, this.invoke);
    const name = el('span', { className: 'name' });
    const pin = kind === 'camera' && session !== 'self';
    const node = el(pin ? 'button' : 'div', { className: `tile ${kind}${session === 'self' ? ' self' : ''}`,
      on: pin ? { click: () => { this.pinned = this.pinned === session ? null : session; this.look(); } } : {} }, picture.canvas, name);
    return { picture, node, name };
  }

  /** Tam ekranda düğmeler fare durunca çekilir. */
  #wake() {
    clearTimeout(this.idle);
    this.stage.classList.remove('idle');
    if (this.full) this.idle = setTimeout(() => this.stage.classList.add('idle'), 2500);
  }

  async fullscreen(on) {
    if (Boolean(this.full) === on) return;
    this.full = on;
    this.stage.classList.toggle('full', on);
    this.#wake();
    // Klavye, örtünün altında kalan düğmelere geçmesin.
    for (let node = this.stage; node !== document.body; node = node.parentElement)
      for (const other of node.parentElement.children) if (other !== node && !other.matches('.unseen, .ring')) other.inert = on;
    this.wide.set(on ? 'Tam ekrandan çık' : 'Tam ekran', on ? SHRINK : EXPAND);
    this.wide.focus();
    await this.invoke('fullscreen', { on }).catch(() => {});
  }
}

const SETTLED = {
  declined: (name) => `${name} aramayı reddetti.`,
  missed: (name) => `${name} yanıt vermedi.`,
  ended: (name) => `${name} ile arama bitti.`,
};

/** Birebir aramanın çalma penceresi. Sunucu susana ya da kullanıcı seçene dek kalır. */
class CallRing {
  constructor(host, call, open) {
    Object.assign(this, { host, call, open, calls: [] });
    this.who = el('h2');
    this.note = el('p', { className: 'quiet' });
    this.node = el('dialog', { className: 'ring', on: { cancel: (e) => e.preventDefault() } },
      drawn('arama', MIC), this.who, this.note,
      el('div', { className: 'actions' },
        el('button', { className: 'danger', textContent: 'Reddet', on: { click: () => this.decline() } }),
        el('button', { className: 'primary', textContent: 'Aç', on: { click: () => this.accept() } })));
    document.body.append(this.node);
  }

  update(payload) {
    if (payload.type === 'ringing') this.#set(payload.calls);
    // Kopukken arama bitmiş olabilir; bağlanınca liste yeniden gelir.
    if (payload.type === 'offline') this.#set([]);
    if (payload.type === 'settled') this.#settle(payload);
  }

  #settle({ conversationId, reason }) {
    const rung = this.calls.find((c) => c.conversationId === conversationId);
    this.#set(this.calls.filter((c) => c !== rung));
    if (rung && ['missed', 'cancelled'].includes(reason)) this.call.warn(`Cevapsız arama: ${rung.callerUsername}`, true);
    else if (this.call.active?.conversationId === conversationId && SETTLED[reason]) this.call.warn(SETTLED[reason](this.host.title(conversationId)));
  }

  #set(calls) {
    this.calls = calls;
    const first = calls[0];
    if (!first) {
      clearInterval(this.tune);
      this.tune = null;
      if (this.node.open) this.node.close();
      return;
    }
    this.who.textContent = `${first.callerUsername} seni arıyor`;
    this.note.textContent = this.call.active ? 'Açarsan süren araman kapanır.' : '';
    if (!this.node.open) this.node.showModal();
    if (this.tune) return;
    void chimes(this.host, true);
    this.tune = setInterval(() => chimes(this.host, true), 4000);
  }

  async accept() {
    const { conversationId } = this.calls[0];
    this.#set(this.calls.slice(1));
    if (this.call.full) await this.call.fullscreen(false);
    this.open(conversationId);
    try { await this.call.join(conversationId); } catch (e) { this.call.warn(message(e)); }
  }

  decline() {
    const { conversationId } = this.calls[0];
    this.#set(this.calls.slice(1));
    this.host.call('declineCall', { conversationId }).catch(() => {});
  }
}

/** Aramadakiler ve düğmeler. Oda ile sohbet aynı çubuğu sırayla kullanır. */
function callBar(call, participants, conversationId, title, direct = false) {
  const here = call.active?.conversationId === conversationId;
  const busy = call.joining === conversationId;
  const peers = new Map((here && call.state?.peers || []).map((p) => [p.userId, p]));
  const people = participants.map((p) => {
    const peer = peers.get(p.userId);
    const muted = p.userId === call.host.me.id && here ? call.muted : peer?.muted ?? p.muted;
    const link = { connecting: 'bağlanıyor', reconnecting: 'yeniden bağlanıyor', needsApproval: 'onay bekliyor', outdated: 'uygulaması eski' }[peer?.status];
    return { name: p.username, muted, status: peer?.status, state: link ?? (muted ? 'sessizde' : call.speaking(p.userId) ? 'konuşuyor' : ''), link };
  });
  if (direct && here && people.length < 2) people.push({ name: `${title} aranıyor…`, muted: true, state: '' });
  const { voices, bar } = call;
  const now = JSON.stringify(people);
  if (voices.now !== now) {
    voices.now = now;
    voices.replaceChildren(...(people.length ? people.map((p) =>
      el('span', { className: `voice${p.state === 'konuşuyor' ? ' speaking' : p.muted ? ' muted' : ''}`, title: p.state }, micMark(p.muted), p.name, p.link ? ` (${p.link})` : null))
      : [el('span', { className: 'quiet', textContent: direct ? 'Görüntülü ya da sesli konuş' : 'Aramada kimse yok' })]));
  }
  const need = people.filter((p) => p.status === 'needsApproval').map((p) => `${p.name} cihaz değiştirmiş. Birebir sohbetinizde güvenlik kodunu onaylayınca sesi açılır.`);
  const old = people.filter((p) => p.status === 'outdated').map((p) => `${p.name} uygulamasını güncelleyince sesi gelir.`);
  const stuck = here && call.stuck ? ['Kimseye bağlanılamadı. Bu bilgisayarı yeni eklediysen eski cihazındaki cihaz listesinden onayla; bağlanması bir dakikayı bulabilir.'] : [];
  const note = call.warning || [here ? call.sound : '', ...need, ...old, ...stuck].filter(Boolean).join(' ');
  if (call.note.textContent !== note) call.note.textContent = note;
  call.at = { id: conversationId, title };
  bar.classList.toggle('live', here);
  const joined = here && !busy;
  call.enter.hidden = joined;
  call.enter.disabled = busy;
  call.enter.textContent = busy ? 'Bağlanılıyor…' : participants.length ? 'Aramaya katıl' : direct ? 'Ara' : 'Arama aç';
  for (const button of [call.mic[0], call.camera[0], call.share, call.tune, call.exit[0]]) button.hidden = !joined;
  return bar;
}
