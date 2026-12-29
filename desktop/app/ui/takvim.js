'use strict';

/* Grubun oturum takvimi. Saati gelen oturum yalnızca hatırlatılır; sayacı yönetici başlatır. */
class RoomCalendar {
  constructor(host) {
    this.host = host;
    this.title = el('h3');
    const turn = (label, step) => el('button', { textContent: step < 0 ? '‹' : '›', ariaLabel: label, on: { click: () => { this.month = new Date(this.month.getFullYear(), this.month.getMonth() + step, 1); this.#draw(); } } });
    this.grid = el('div', { className: 'month' });
    this.heading = el('h3');
    this.list = el('ul', { className: 'meetings' });
    this.add = el('button', { className: 'primary', textContent: 'Oturum ekle', on: { click: () => this.#form() } });
    this.error = el('p', { className: 'error', role: 'alert' });
    this.panel = el('section', { className: 'page calendar', ariaLabel: 'Takvim', hidden: true },
      el('header', { className: 'months' }, turn('Önceki ay', -1), this.title, turn('Sonraki ay', 1)), this.grid,
      el('header', { className: 'months' }, this.heading, this.add), this.error, this.list);
    this.dialog = el('dialog', { className: 'roomsheet' });
    this.sessions = [];
    this.#today();
  }

  render(id, state) {
    if (this.id !== id) this.close();
    this.id = id;
    this.state = state;
    if (!this.panel.hidden) void this.#load();
  }

  close() {
    if (this.dialog.open) this.dialog.close();
    this.id = null;
    this.sessions = [];
    this.#today();
  }

  show(shown) {
    const opened = shown && this.panel.hidden;
    this.panel.hidden = !shown;
    if (opened && this.id) void this.#load();
  }

  #today() {
    const now = new Date();
    this.month = new Date(now.getFullYear(), now.getMonth(), 1);
    this.day = null;
  }

  async #load() { this.error.textContent = await this.#send('calendar'); }

  /** Hata metni döner. */
  async #send(action, value = null) {
    const id = this.id;
    try {
      const { sessions } = await this.host.call('room', { conversationId: id, action, value });
      if (this.id === id) { this.sessions = sessions; this.#draw(); }
      return '';
    } catch (e) {
      return this.id === id ? message(e) : '';
    }
  }

  #draw() {
    const { month } = this, now = new Date();
    const key = (d) => new Date(d).toDateString();
    const clock = (ms) => new Date(ms).toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' });
    this.title.textContent = month.toLocaleDateString('tr-TR', { month: 'long', year: 'numeric' });
    // Hafta pazartesi başlar.
    const lead = (month.getDay() + 6) % 7;
    const length = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
    const held = this.grid.contains(document.activeElement) ? [...this.grid.children].indexOf(document.activeElement) : -1;
    this.grid.replaceChildren(...['Pzt', 'Sal', 'Çar', 'Per', 'Cum', 'Cmt', 'Paz'].map((d) => el('small', { textContent: d })),
      ...Array.from({ length: Math.ceil((lead + length) / 7) * 7 }, (_, i) => {
        const date = new Date(month.getFullYear(), month.getMonth(), i - lead + 1);
        const mine = this.sessions.filter((s) => key(s.atMs) === key(date));
        const picked = this.day === key(date);
        return el('button', {
          className: `day${date.getMonth() === month.getMonth() ? '' : ' out'}${key(date) === key(now) ? ' today' : ''}`, ariaPressed: String(picked),
          ariaLabel: `${date.toLocaleDateString('tr-TR', { day: 'numeric', month: 'long' })}, ${mine.length ? `${mine.length} oturum` : 'boş'}`,
          on: { click: () => { this.day = picked ? null : key(date); this.#draw(); } },
        }, String(date.getDate()), ...mine.map((s) => el('span', { className: s.mine ? 'mine' : '', textContent: `${clock(s.atMs)}–${clock(s.untilMs)}` })));
      }));
    this.grid.children[held]?.focus({ preventScroll: true });

    const manage = this.state?.canManage;
    const past = this.day && new Date(this.day) < new Date(now.getFullYear(), now.getMonth(), now.getDate());
    this.add.hidden = !manage || !!past;
    this.heading.textContent = this.day ? new Date(this.day).toLocaleDateString('tr-TR', { weekday: 'long', day: 'numeric', month: 'long' }) : 'Sıradaki oturumlar';
    const over = (s) => s.untilMs < now;
    const shown = this.sessions.filter((s) => this.day ? key(s.atMs) === this.day : !over(s)).slice(0, 20);
    const button = (textContent, className, action, value) => el('button', { textContent, className, on: { click: async () => { this.error.textContent = await this.#send(action, value); } } });
    this.list.replaceChildren(...(shown.length ? shown.map((s) => {
      const target = { sessionId: s.id };
      const at = new Date(s.atMs).toLocaleString('tr-TR', { weekday: 'long', day: 'numeric', month: 'long' });
      return el('li', {}, el('div', {}, el('strong', { textContent: `${this.day ? '' : `${at}, `}${clock(s.atMs)}–${clock(s.untilMs)}` }),
        el('p', { textContent: s.joining.length ? `Geliyor: ${s.joining.join(', ')}` : 'Henüz katılan yok' })),
      ...(over(s) ? [] : [button(s.mine ? 'Gelemiyorum' : 'Katılıyorum', s.mine ? '' : 'primary', 'voteSession', { ...target, joining: !s.mine })]),
      !manage ? null : over(s) ? button('Sil', 'danger', 'deleteSession', target)
        : el('button', { textContent: 'İptal et', className: 'danger', on: { click: () => this.#cancel(target, `${at}, ${clock(s.atMs)}–${clock(s.untilMs)}`) } }));
    }) : [el('li', { className: 'quiet', textContent: manage && !past ? 'Oturum yok. "Oturum ekle" ile takvime koyabilirsin.' : 'Oturum yok.' })]));
  }

  #cancel(target, when) {
    const error = el('p', { className: 'error', role: 'alert' });
    this.dialog.replaceChildren(el('form', { on: { submit: async (e) => {
      e.preventDefault();
      error.textContent = await this.#send('deleteSession', target);
      if (!error.textContent) this.dialog.close();
    } } }, el('h2', { textContent: 'Oturum iptal edilsin mi?' }), el('p', { textContent: `${when}. Gruptakilere bildirim ve e-posta gider.` }), error,
    el('div', { className: 'actions' }, el('button', { type: 'button', textContent: 'Vazgeç', on: { click: () => this.dialog.close() } }), el('button', { className: 'danger', textContent: 'İptal et' }))));
    this.dialog.showModal();
  }

  #form() {
    const at = this.day ? new Date(this.day) : new Date();
    if (this.day && this.day !== new Date().toDateString()) at.setHours(20, 0, 0, 0); else at.setHours(new Date().getHours() + 1, 0, 0, 0);
    const local = (d) => new Date(d - d.getTimezoneOffset() * 6e4).toISOString();
    const day = el('input', { type: 'date', value: local(at).slice(0, 10), required: true });
    const time = (d) => el('input', { type: 'time', value: local(d).slice(11, 16), required: true });
    const start = time(at), end = time(new Date(at.getTime() + 72e5));
    const error = el('p', { className: 'error', role: 'alert' });
    const field = (label, input) => el('label', { className: 'field' }, el('span', { textContent: label }), input);
    this.dialog.replaceChildren(el('form', { on: { submit: async (e) => {
      e.preventDefault();
      const from = new Date(`${day.value}T${start.value}`), until = new Date(`${day.value}T${end.value}`);
      // Gece yarısını geçen oturum ertesi gün biter.
      if (until <= from) until.setDate(until.getDate() + 1);
      error.textContent = await this.#send('addSession', { atMs: from.getTime(), untilMs: until.getTime() });
      if (!error.textContent) this.dialog.close();
    } } }, el('h2', { textContent: 'Takvime oturum ekle' }), field('Gün', day), el('div', { className: 'pair' }, field('Başlangıç', start), field('Bitiş', end)),
    el('p', { className: 'quiet', textContent: 'Gruptakilere bildirim ve e-posta gider, saati gelince katılanlara hatırlatılır.' }), error,
    el('div', { className: 'actions' }, el('button', { type: 'button', textContent: 'Kapat', on: { click: () => this.dialog.close() } }), el('button', { className: 'primary', textContent: 'Ekle' }))));
    this.dialog.showModal();
  }
}
