'use strict';

/* Odanın ortak müziği. Sunucu yalnızca hangi videonun nerede olduğunu bilir; herkes videoyu kendi cihazında açar. */
class RoomMusic {
  static COMMANDS = { 'çal': 'play', cal: 'play', dur: 'pause', devam: 'resume', kapat: 'stop' };

  static isCommand(text) { return /^\/(çal|cal|dur|devam|kapat)(\s|$)/iu.test(text); }

  /** YouTube bağlantısından video ve başlangıç saniyesi; bağlantı değilse null. */
  static link(text) {
    let url;
    try { url = new URL(/^https?:/i.test(text) ? text : `https://${text}`); } catch { return null; }
    const site = url.hostname.replace(/^(www|m|music)\./, '');
    const [first, second] = url.pathname.split('/').filter(Boolean);
    const videoId = site === 'youtu.be' ? first
      : site === 'youtube.com' ? (['shorts', 'live', 'embed'].includes(first) ? second : url.searchParams.get('v')) : null;
    if (!/^[\w-]{11}$/.test(videoId ?? '')) return null;
    const [, h = 0, m = 0, s = 0] = /^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s?)?$/.exec(url.searchParams.get('t') ?? '') ?? [];
    return { videoId, seconds: Math.min(360000, h * 3600 + m * 60 + +s) };
  }

  constructor(host) {
    this.host = host;
    // Telefon sayfasında oynatıcı yoktur; orada video YouTube uygulamasında açılır.
    this.player = document.querySelector('meta[name="player"]')?.content;
    this.tracks = new Map();
    this.joined = null;
    this.label = el('p');
    this.buttons = el('div', { className: 'musicbuttons' });
    this.error = el('p', { className: 'error', role: 'alert' });
    this.screen = el('div', { className: 'musicscreen', hidden: true });
    this.dock = el('aside', { className: 'musicdock', ariaLabel: 'Ortak müzik', hidden: true }, this.screen, this.label, this.buttons, this.error);
    this.dialog = el('dialog', { className: 'roomsheet' });
    addEventListener('message', (e) => { if (this.frame && e.source === this.frame.contentWindow) this.#heard(e.data); });
  }

  /** Ekrandaki oda; dinlenen oda ekrandan gitse de çalmayı sürdürür. */
  watch(id) {
    if (this.watched === id) return;
    this.watched = id;
    if (id) void this.#load(id);
    this.#draw();
  }

  update(payload, open) {
    if (payload.type === 'online') { this.#later(this.watched); this.#later(this.joined); }
    // Açık odanın durumunu odanın kendisi okur.
    if (payload.type === 'room' && payload.conversationId !== open) this.#later(payload.conversationId);
  }

  set(id, music) {
    if (music) this.tracks.set(id, { ...music, readAt: Date.now() }); else this.tracks.delete(id);
    if (!music && this.joined === id) this.#leave();
    this.#follow();
    this.#draw();
  }

  /** Sohbete yazılan komut; hata metni döner. */
  command(id, text) {
    const [word, ...rest] = text.slice(1).split(/\s+/);
    const action = RoomMusic.COMMANDS[word.toLocaleLowerCase('tr')];
    return action === 'play' ? this.#play(id, rest.join(' ')) : this.#send(id, { action });
  }

  ask() {
    const id = this.watched;
    const link = el('input', { type: 'text', placeholder: 'https://youtu.be/…', required: true, autocomplete: 'off', inputMode: 'url' });
    const error = el('p', { className: 'error', role: 'alert' });
    this.dialog.replaceChildren(el('form', { on: { submit: async (e) => {
      e.preventDefault();
      error.textContent = await this.#play(id, link.value.trim());
      if (!error.textContent) this.dialog.close();
    } } }, el('h2', { textContent: 'Müzik aç' }), el('label', { className: 'field' }, el('span', { textContent: 'YouTube bağlantısı' }), link),
    el('p', { className: 'quiet', textContent: 'Odadaki herkes aynı yerden dinleyebilir. Bilgisayarda sohbete de yazabilirsin: /çal bağlantı, /dur, /devam, /kapat' }), error,
    el('div', { className: 'actions' }, el('button', { type: 'button', textContent: 'Vazgeç', on: { click: () => this.dialog.close() } }), el('button', { className: 'primary', textContent: 'Aç' }))));
    this.dialog.showModal();
  }

  async #play(id, text) {
    const link = RoomMusic.link(text);
    if (!link) return 'YouTube video bağlantısı yapıştır. Örnek: /çal https://youtu.be/…';
    const error = await this.#send(id, { action: 'play', ...link });
    if (!error && this.player) this.#join(id);
    return error;
  }

  async #send(id, value) {
    try {
      const { music } = await this.host.call('room', { conversationId: id, action: 'music', value });
      this.set(id, music);
      return '';
    } catch (e) { return message(e); }
  }

  #later(id) {
    if (!id || (id !== this.watched && id !== this.joined)) return;
    clearTimeout(this.pending?.[id]);
    this.pending = { ...this.pending, [id]: setTimeout(() => this.#load(id), 150) };
  }

  async #load(id) {
    const state = await this.host.call('room', { conversationId: id, action: 'state', value: null }).catch(() => null);
    if (state) this.set(id, state.music);
  }

  #seconds(track) { return (track.positionMs + (track.paused ? 0 : Date.now() - track.readAt)) / 1000; }

  #join(id) {
    this.joined = id;
    this.problem = this.heading = '';
    if (!this.frame) {
      this.frame = el('iframe', { src: this.player, title: 'YouTube oynatıcısı', allow: 'autoplay; encrypted-media' });
      this.frame.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-presentation');
      this.screen.replaceChildren(this.frame);
      this.stuck = setTimeout(() => { this.problem = 'Oynatıcı açılamadı.'; this.#draw(); }, 12000);
    }
    this.#follow();
    this.#draw();
  }

  #leave() {
    clearTimeout(this.stuck);
    this.joined = this.frame = null;
    this.problem = this.heading = '';
    this.screen.replaceChildren();
    this.#draw();
  }

  #follow() {
    const track = this.tracks.get(this.joined);
    if (!track || !this.ready || this.ready !== this.frame) return;
    if (this.shown !== track.videoId) { this.shown = track.videoId; this.problem = this.heading = ''; }
    this.frame.contentWindow.postMessage({ video: track.videoId, at: this.#seconds(track), paused: track.paused }, new URL(this.player).origin);
  }

  #heard(said) {
    if (said?.ready) { clearTimeout(this.stuck); this.problem = ''; this.ready = this.frame; this.#follow(); }
    if (typeof said?.title === 'string' && said.title) this.heading = said.title;
    // YouTube, sahibin yasağı ile VPN adresine çıkan bot doğrulamasını aynı kodla bildiriyor.
    if (said?.error) this.problem = [101, 150].includes(said.error) ? 'YouTube bu videoyu burada çalmadı. VPN açıksa ya da sahibi izin vermiyorsa böyle olur.' : 'Video burada çalınamadı.';
    this.#draw();
  }

  #draw() {
    const id = this.joined ?? this.watched;
    const track = this.tracks.get(id);
    this.dock.hidden = !track;
    if (!track) return;
    const joined = this.joined === id;
    this.screen.hidden = !joined;
    this.label.textContent = joined && this.heading ? this.heading : `${track.by} müzik açtı${track.paused ? ' (duraklatıldı)' : ''}`;
    const button = (textContent, run, className = '') => el('button', { textContent, className, on: { click: run } });
    const act = (action) => async () => { this.problem = await this.#send(id, { action }); this.#draw(); };
    this.buttons.replaceChildren(...[
      !this.player || this.problem ? button("YouTube'da aç", () => this.host.youtube(track.videoId, Math.floor(this.#seconds(track))), 'primary') : null,
      !this.player ? null : joined ? button('Ayrıl', () => this.#leave()) : button('Katıl', () => this.#join(id), 'primary'),
      track.paused ? button('Devam', act('resume')) : button('Duraklat', act('pause')),
      button('Kapat', act('stop'), 'danger'),
    ].filter(Boolean));
    this.error.textContent = this.problem || (joined || !this.player ? '' : 'Katılınca video YouTube\'dan gelir.');
    this.error.className = this.problem ? 'error' : 'quiet';
  }
}
