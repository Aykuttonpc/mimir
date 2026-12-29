'use strict';

/* Grubun ortak panosu, oturum defteri ve odak başındaki hedef sorusu. Kartları gruptaki herkes görür. */
class RoomBoard {
  static STATES = { Backlog: 'Bekleyen', Todo: 'Yapılacak', Doing: 'Yapılıyor', Done: 'Bitti' };
  static PRIORITIES = { 1: 'Önce bu', 2: 'Normal', 3: 'Acelesi yok' };
  static MAX_TAGS = 5;

  /** act: yanıtı oda durumu olan eylemler. */
  constructor(host, act) {
    this.host = host;
    this.act = act;
    this.node = el('div', { className: 'tools' }, el('button', { textContent: 'Kayıt defteri', on: { click: () => this.openLog() } }));
    this.due = el('button', { className: 'duenote', hidden: true, title: 'Yalnız benim işlerimi göster', on: { click: () => this.#filter('me') } });
    this.error = el('p', { className: 'error', role: 'alert' });
    this.note = el('p', { className: 'quiet' });
    this.filters = el('div', { className: 'filters' });
    this.columns = el('div', { className: 'columns' });
    this.panel = el('section', { className: 'planpage', ariaLabel: 'Planlama', hidden: true }, this.filters, this.error, this.columns);
    this.logBody = el('div', { className: 'logbook' });
    this.log = this.#dialog('logsheet', 'Kayıt defteri', this.logBody);
    this.form = el('dialog', { className: 'roomsheet' });
    this.ask = el('dialog', { className: 'roomsheet goalsheet' });
    this.dialogs = [this.log, this.form, this.ask];
  }

  render(id, state) {
    if (this.id !== id) this.close();
    this.id = id;
    this.state = state;
    // Eski sunucu bu alanı göndermez.
    this.node.hidden = state.dueCards === undefined;
    const due = state.dueCards ?? 0;
    this.host.due(due);
    this.due.hidden = !due;
    this.due.textContent = `${due} işinin zamanı geldi`;
    if (!this.panel.hidden) void this.#load();
    if (!state.askGoal) {
      this.asked = false;
      if (this.ask.open) this.ask.close();
    }
  }

  close() {
    for (const dialog of this.dialogs) if (dialog.open) dialog.close();
    this.id = this.board = this.tag = null;
    this.error.textContent = '';
    this.filters.replaceChildren();
    this.columns.replaceChildren();
    this.asked = false;
  }

  // ───── Pano ─────

  show(shown) {
    const opened = shown && this.panel.hidden;
    this.panel.hidden = !shown;
    if (opened && this.id) void this.#load();
  }

  async #load() {
    const { value, error } = await this.#call('board');
    this.error.textContent = error;
    if (value) this.#show(value);
  }

  async #call(action, value = null) {
    const id = this.id;
    try {
      const answer = await this.host.call('room', { conversationId: id, action, value });
      return { value: this.id === id ? answer : null, error: '' };
    } catch (e) {
      return { value: null, error: this.id === id ? message(e) : '' };
    }
  }

  /** Panoyu değiştirir; hata metni döner. */
  async #change(action, value) {
    const answer = await this.#call(action, value);
    if (answer.value) this.#show(answer.value);
    return answer.error;
  }

  async #move(card, state) {
    if (card.state !== state) this.error.textContent = await this.#change('moveCard', { cardId: card.id, state });
  }

  #filter(who) {
    this.who = who;
    if (this.board) this.#show(this.board);
  }

  #matches(card) {
    if (this.tag && !card.tags?.includes(this.tag)) return false;
    const who = this.who ?? 'all';
    return who === 'all' || (who === 'none' ? !card.assigneeId : card.assigneeId === (who === 'me' ? this.host.me.id : who));
  }

  #show(board) {
    this.board = board;
    const others = this.state.members.filter((m) => m.userId !== this.host.me.id);
    // Süzülen kişi gruptan ayrıldıysa pano boş kalmasın.
    if (this.who && !['all', 'me', 'none'].includes(this.who) && !others.some((m) => m.userId === this.who)) this.who = 'all';
    const who = this.who ?? 'all';
    const chip = (value, label) => el('button', { textContent: label, ariaPressed: String(who === value), on: { click: () => this.#filter(value) } });
    const pick = el('select', { ariaLabel: 'Kişiye göre süz', className: others.some((m) => m.userId === who) || who === 'none' ? 'on' : '', on: { change: () => this.#filter(pick.value) } },
      el('option', { value: 'all', textContent: 'Kişi seç' }), ...others.map((m) => el('option', { value: m.userId, textContent: m.username })), el('option', { value: 'none', textContent: 'Sahipsiz işler' }));
    pick.value = who === 'me' ? 'all' : who;
    const tags = byName(board.tags ?? []);
    if (this.tag && !tags.includes(this.tag)) this.tag = null;
    const label = el('select', { ariaLabel: 'Etikete göre süz', className: this.tag ? 'on' : '', hidden: !tags.length, on: { change: () => { this.tag = label.value || null; this.#show(this.board); } } },
      el('option', { value: '', textContent: 'Bütün etiketler' }), ...tags.map((t) => el('option', { value: t, textContent: t })));
    label.value = this.tag ?? '';
    const held = this.filters.contains(document.activeElement) && document.activeElement.tagName;
    const at = held && [...this.filters.children].indexOf(document.activeElement);
    this.filters.replaceChildren(chip('all', 'Herkes'), chip('me', 'Yalnız ben'), pick, label, this.due, this.note);
    if (held) this.filters.children[at]?.focus();
    this.note.textContent = `${board.cardMinutes} dk çalışıp bitirdiğin iş +${board.cardBonus} puan`;
    this.note.title = `Panoyu gruptaki herkes görür. Günde en çok ${board.cardsPerDay} iş puan getirir.`;

    const focused = this.columns.contains(document.activeElement) ? document.activeElement.dataset.key : null;
    const [left, top, tops] = [this.columns.scrollLeft, this.columns.scrollTop, [...this.columns.children].map((c) => c.lastChild.scrollTop)];
    this.columns.replaceChildren(...Object.entries(RoomBoard.STATES).map(([state, name]) => {
      const cards = board.cards.filter((c) => c.state === state && this.#matches(c));
      const count = state === 'Done' && who === 'all' && !this.tag ? board.doneCount : cards.length;
      const add = el('button', { textContent: '+', className: 'addcard', title: 'İş ekle', ariaLabel: `${name} bölümüne iş ekle`, on: { click: () => this.#edit(null, state) } });
      add.dataset.key = `ekle-${state}`;
      const column = el('section', { className: 'column', ariaLabel: name },
        el('header', {}, el('h3', { textContent: name }), el('span', { className: 'count', textContent: count }), state === 'Done' ? null : add),
        el('ul', {}, ...cards.map((c) => this.#card(c))));
      column.dataset.state = state;
      return column;
    }));
    Object.assign(this.columns, { scrollLeft: left, scrollTop: top });
    [...this.columns.children].forEach((c, i) => { c.lastChild.scrollTop = tops[i] ?? 0; });
    if (focused) [...this.columns.querySelectorAll('[data-key]')].find((n) => n.dataset.key === focused)?.focus({ preventScroll: true });
  }

  #card(card) {
    const due = card.dueOn && dueLabel(card.dueOn, card.state === 'Done');
    const title = el('button', { className: 'title', textContent: card.title, on: { click: () => this.#edit(card) } });
    title.dataset.key = `kart-${card.id}`;
    const facts = [
      due ? el('span', { className: `due ${due.kind}`, textContent: due.text }) : null,
      card.focusSeconds >= 60 ? el('span', { textContent: duration(card.focusSeconds), title: 'Çalışılan süre' }) : null,
    ].filter(Boolean);
    const tags = (card.tags ?? []).map((t) => tagged(el('span', { className: 'tag', textContent: t }), t));
    const node = el('li', { className: `card p${card.priority}` }, title,
      el('div', { className: 'foot' }, card.assignee ? avatar(card.assignee) : null, el('div', { className: 'about' }, ...facts, ...tags)));
    node.title = `${card.assignee ?? 'Sahipsiz'} · Öncelik: ${RoomBoard.PRIORITIES[card.priority]}`;
    node.addEventListener('pointerdown', (e) => this.#drag(e, node, card));
    return node;
  }

  /** Fareyle ya da basılı tutarak taşıma. Tarayıcının kendi sürüklemesi Windows penceresinde dosya bırakma sanılıyor. */
  #drag(start, node, card) {
    if (start.button !== 0) return;
    const mouse = start.pointerType === 'mouse';
    let ghost = null, over = null, at = start, frame = 0;
    const lift = () => {
      const box = node.getBoundingClientRect();
      ghost = node.cloneNode(true);
      ghost.classList.add('ghost');
      ghost.style.width = `${box.width}px`;
      ghost.offset = [start.clientX - box.left, start.clientY - box.top];
      node.classList.add('held');
      this.panel.append(ghost);
      this.columns.classList.add('dragging');
      follow();
    };
    // Sığmayan sütunlar, kart kenara gelince kendiliğinden kayar.
    const follow = () => {
      ghost.style.transform = `translate(${at.clientX - ghost.offset[0]}px, ${at.clientY - ghost.offset[1]}px)`;
      const box = this.columns.getBoundingClientRect();
      this.columns.scrollLeft += at.clientX > box.right - 36 ? 9 : at.clientX < box.left + 36 ? -9 : 0;
      over?.classList.remove('over');
      over = document.elementFromPoint(at.clientX, at.clientY)?.closest('.column') ?? null;
      over?.classList.add('over');
      frame = requestAnimationFrame(follow);
    };
    const hold = mouse ? 0 : setTimeout(lift, 300);
    const still = (e) => { if (ghost) e.preventDefault(); };
    const move = (e) => {
      if (e.pointerId !== start.pointerId) return;
      at = e;
      if (ghost) return e.preventDefault();
      if (Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) < 6) return;
      if (mouse) lift(); else end(e);
    };
    const end = (e) => {
      if (e.pointerId !== start.pointerId) return;
      clearTimeout(hold);
      // Hızlı bırakmada son yer henüz çizilmemiş olabilir.
      if (ghost && e.type === 'pointerup') { at = e; follow(); }
      cancelAnimationFrame(frame);
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', end);
      removeEventListener('pointercancel', end);
      removeEventListener('touchmove', still);
      removeEventListener('contextmenu', still);
      if (!ghost) return;
      ghost.remove();
      node.classList.remove('held');
      this.columns.classList.remove('dragging');
      over?.classList.remove('over');
      // Bırakınca gelen tıklama kartı açmasın.
      addEventListener('click', (c) => { c.stopPropagation(); c.preventDefault(); }, { capture: true, once: true, signal: AbortSignal.timeout(50) });
      if (over && e.type === 'pointerup') void this.#move(card, over.dataset.state);
    };
    addEventListener('pointermove', move);
    addEventListener('pointerup', end);
    addEventListener('pointercancel', end);
    addEventListener('touchmove', still, { passive: false });
    addEventListener('contextmenu', still);
  }

  #edit(card, state = 'Todo') {
    const me = this.host.me.id;
    const option = (value, textContent) => el('option', { value, textContent });
    const title = el('input', { value: card?.title ?? '', maxLength: 120, required: true, placeholder: 'Ör. Türev 20 soru' });
    const note = el('textarea', { value: card?.note ?? '', maxLength: 1000, rows: 3 });
    const column = el('select', {}, ...Object.entries(RoomBoard.STATES).map(([k, v]) => option(k, v)));
    column.value = card?.state ?? state;
    const priority = el('select', {}, ...Object.entries(RoomBoard.PRIORITIES).map(([k, v]) => option(k, v)));
    priority.value = card?.priority ?? 2;
    const owner = el('select', {}, option('', 'Sahipsiz'), ...this.state.members.map((m) => option(m.userId, m.userId === me ? `${m.username} (sen)` : m.username)));
    owner.value = card ? card.assigneeId ?? '' : this.state.members.some((m) => m.userId === this.who) ? this.who : this.who === 'none' ? '' : me;
    const due = el('input', { type: 'date', value: card?.dueOn ?? '', min: '2020-01-01', max: '2100-12-31' });
    const days = el('div', { className: 'days' }, ...[['Bugün', dayFrom(0)], ['Yarın', dayFrom(1)], ['3 gün', dayFrom(3)], ['Bir hafta', dayFrom(7)], ['Tarihsiz', '']].map(([label, value]) => {
      const pick = el('button', { type: 'button', textContent: label, on: { click: () => { due.value = value; mark(); } } });
      pick.value = value;
      return pick;
    }));
    const mark = () => { for (const pick of days.children) pick.ariaPressed = String(pick.value === due.value); };
    due.addEventListener('input', mark);
    mark();
    const field = (label, input) => el('label', { className: 'field' }, el('span', { textContent: label }), input);
    const tags = this.#tags(card?.tags ?? (this.tag ? [this.tag] : []));
    const remove = card?.canDelete ? el('button', { type: 'button', className: 'danger', textContent: 'Sil', on: { click: () => this.#remove(card) } }) : null;
    this.#fill(this.form, card ? 'İşi düzenle' : 'Yeni iş', [
      field('Ne yapılacak', title), field('Son tarih', due), days, field('Not', note),
      el('div', { className: 'pair' }, field('Kim yapacak', owner), field('Durum', column)),
      field('Öncelik', priority),
      tags.node,
      el('p', { className: 'quiet', textContent: 'Tarihi gelen iş bitmediyse sahibine uygulamada ve e-postayla hatırlatılır.' }),
    ], 'Kaydet', async () => {
      const value = { title: title.value.trim(), note: note.value.trim(), state: column.value, priority: Number(priority.value), assigneeId: owner.value || null, dueOn: due.value || null, tags: tags.read() };
      if (value.tags.length > RoomBoard.MAX_TAGS) return `En çok ${RoomBoard.MAX_TAGS} etiket seçebilirsin.`;
      return title.value.trim() ? this.#change(card ? 'editCard' : 'addCard', card ? { ...value, cardId: card.id } : value) : 'Ne yapılacağını yaz.';
    }, remove);
  }

  /** Etiket seçici: grubun kullandıkları ve elle yazılan. */
  #tags(chosen) {
    const picked = new Set(chosen);
    const known = new Set([...chosen, ...byName(this.board?.tags ?? [])]);
    const list = el('div', { className: 'tags' });
    const text = el('input', { maxLength: 24, placeholder: 'Kendi etiketini yaz', ariaLabel: 'Kendi etiketin', enterKeyHint: 'done' });
    const draw = () => {
      const full = picked.size >= RoomBoard.MAX_TAGS;
      list.replaceChildren(...[...known].map((t) => {
        const on = picked.has(t);
        return tagged(el('button', { type: 'button', className: 'tag', textContent: t, ariaPressed: String(on), disabled: full && !on, on: { click: () => {
          if (on) picked.delete(t); else picked.add(t);
          const at = [...known].indexOf(t);
          draw();
          list.children[at].focus({ preventScroll: true });
        } } }), t);
      }));
    };
    const add = () => {
      const name = text.value.replace(/\s+/g, ' ').replace(/^[# ]+/, '').trim();
      text.value = '';
      if (!name) return;
      const same = [...known].find((k) => sameTag(k, name)) ?? name;
      known.add(same);
      picked.add(same);
      draw();
    };
    // Enter formu göndermesin, etiketi eklesin.
    text.addEventListener('keydown', (e) => { if (e.key === 'Enter' && text.value.trim()) { e.preventDefault(); add(); } });
    draw();
    const node = el('div', { className: 'field', role: 'group', ariaLabel: 'Etiketler' }, el('span', { textContent: `Etiketler (en çok ${RoomBoard.MAX_TAGS})` }), list,
      el('div', { className: 'newtag' }, text, el('button', { type: 'button', textContent: 'Ekle', on: { click: () => { add(); text.focus(); } } })));
    return { node, read: () => { add(); return [...picked]; } };
  }

  #remove(card) {
    this.#fill(this.form, 'İş silinsin mi?', [el('p', { className: 'what', textContent: card.title }),
      el('p', { className: 'quiet', textContent: 'Kart herkesin panosundan kalkar. Çalışma süreleri ve kazanılmış puan değişmez.' })],
    'Sil', () => this.#change('deleteCard', { cardId: card.id }), null, 'danger');
  }

  // ───── Odak başındaki soru ─────

  /** Aynı odak için bir kez kendiliğinden açılır; kapatan kişi hedefini odadan yine yazabilir. */
  offer() {
    if (!this.state.askGoal || this.asked || this.dialogs.some((d) => d.open)) return;
    this.asked = true;
    void this.choose();
  }

  async choose() {
    const id = this.id;
    const { value, error } = await this.#call('board');
    if (this.id !== id || this.dialogs.some((d) => d.open)) return;
    const me = this.host.me.id;
    const order = { Doing: 0, Todo: 1, Backlog: 2 };
    const cards = (value?.cards ?? []).filter((c) => c.state !== 'Done' && (!c.assigneeId || c.assigneeId === me))
      .sort((a, b) => (a.assigneeId ? 0 : 1) - (b.assigneeId ? 0 : 1) || order[a.state] - order[b.state]);
    const problem = el('p', { className: 'error', role: 'alert', textContent: error });
    const send = async (goal) => {
      const failed = await this.act('goal', goal);
      problem.textContent = failed;
      if (!failed) this.ask.close();
    };
    const text = el('input', { maxLength: 120, placeholder: 'Yeni hedef yaz', ariaLabel: 'Yeni hedef' });
    const heading = el('h2', { textContent: 'Bu odakta hedefin ne?', id: 'hedef-baslik' });
    this.ask.setAttribute('aria-labelledby', heading.id);
    this.ask.replaceChildren(el('div', { className: 'choices' }, heading,
      cards.length ? el('ul', {}, ...cards.slice(0, 30).map((c) => {
        const due = c.dueOn && dueLabel(c.dueOn);
        return el('li', {}, el('button', { className: `choice p${c.priority}`, on: { click: () => send({ goal: null, cardId: c.id }) } },
          el('span', { textContent: c.title }), el('small', { className: due ? `due ${due.kind}` : '', textContent: due?.text ?? (c.assigneeId ? RoomBoard.STATES[c.state] : 'Sahipsiz') })));
      })) : null,
      el('form', { className: 'goal', on: { submit: (e) => {
        e.preventDefault();
        if (text.value.trim()) void send({ goal: text.value.trim(), addCard: true }); else text.focus();
      } } }, text, el('button', { className: 'primary', textContent: 'Başla' })),
      el('p', { className: 'quiet', textContent: 'Seçtiğin iş panoda "Yapılıyor"a geçer ve gruba görünür.' }), problem,
      el('div', { className: 'actions' }, el('button', { textContent: 'Hedefim yok', on: { click: () => send({ goal: null, none: true }) } }))));
    this.ask.showModal();
    // Telefonda klavye listeyi kapatmasın.
    if (!cards.length && !document.body.classList.contains('phone')) text.focus();
  }

  // ───── Kayıt defteri ─────

  async openLog(month = null) {
    if (!this.log.open) {
      this.logBody.replaceChildren(el('p', { className: 'quiet', textContent: 'Yükleniyor…' }));
      this.log.showModal();
    }
    const { value, error } = await this.#call('logbook', { month });
    if (!value) return this.logBody.replaceChildren(el('p', { className: 'error', role: 'alert', textContent: error }));
    const [year, at] = value.month.split('-').map(Number);
    const other = (step) => { const d = new Date(Date.UTC(year, at - 1 + step, 1)); return d.toISOString().slice(0, 7); };
    const name = new Date(year, at - 1, 1).toLocaleDateString('tr-TR', { month: 'long', year: 'numeric' });
    const totals = new Map();
    for (const p of value.sessions.flatMap((s) => s.people)) {
      const t = totals.get(p.userId) ?? { username: p.username, stay: 0, focus: 0 };
      totals.set(p.userId, { ...t, stay: t.stay + p.staySeconds, focus: t.focus + p.focusSeconds });
    }
    const people = [...totals.values()].sort((a, b) => b.stay - a.stay);
    this.logBody.replaceChildren(
      el('div', { className: 'months' },
        el('button', { textContent: 'Önceki ay', disabled: !value.earlier, on: { click: () => this.openLog(other(-1)) } }),
        el('strong', { textContent: name }),
        el('button', { textContent: 'Sonraki ay', disabled: !value.later, on: { click: () => this.openLog(other(1)) } })),
      el('p', { className: 'summary', hidden: !people.length, textContent: `${value.sessions.length} oturum. ${people.map((p) => `${p.username} ${duration(p.stay)}`).join(', ')}` }),
      ...(value.sessions.length ? value.sessions.map((s) => this.#session(s))
        : [el('p', { className: 'quiet', textContent: 'Bu ay kayıtlı oturum yok. Odada en az bir dakika kalan herkes buraya yazılır.' })]));
  }

  #session(session) {
    const time = (ms) => new Date(ms).toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' });
    const most = Math.max(1, ...session.people.map((p) => p.staySeconds));
    return el('section', { className: 'session' },
      el('header', {}, el('h3', { textContent: new Date(session.startMs).toLocaleDateString('tr-TR', { day: 'numeric', month: 'long', weekday: 'long' }) }),
        el('span', { className: 'quiet', textContent: `${time(session.startMs)} – ${session.live ? 'sürüyor' : time(session.endMs)}` })),
      el('ul', {}, ...session.people.map((p) => {
        const bar = el('div', { className: 'bar' });
        bar.style.setProperty('--at', p.staySeconds / most);
        return el('li', {}, avatar(p.username), el('div', {},
          el('div', { className: 'who' }, el('strong', { textContent: p.username }), el('span', { textContent: `${duration(p.staySeconds)} kaldı` })), bar,
          el('small', { textContent: p.focusSeconds >= 60 ? `${duration(p.focusSeconds)} odak` : 'Odak süresi yok' }),
          ...p.done.map((d) => el('small', { className: 'finishedcard', textContent: `Bitirdi: ${d}` }))));
      })));
  }

  // ───── Pencereler ─────

  #dialog(className, title, ...body) {
    const heading = el('h2', { textContent: title, id: `${className}-baslik` });
    const dialog = el('dialog', { className: `widesheet ${className}` });
    dialog.setAttribute('aria-labelledby', heading.id);
    dialog.append(el('header', {}, heading, el('button', { textContent: 'Kapat', on: { click: () => dialog.close() } })), ...body);
    return dialog;
  }

  #fill(dialog, title, body, label, save, extra = null, kind = 'primary') {
    const error = el('p', { className: 'error', role: 'alert' });
    const heading = el('h2', { textContent: title, id: 'pano-form-baslik' });
    dialog.setAttribute('aria-labelledby', heading.id);
    let busy = false;
    dialog.replaceChildren(el('form', { on: { submit: async (e) => {
      e.preventDefault();
      if (busy) return;
      busy = true;
      error.textContent = await save();
      busy = false;
      if (!error.textContent) dialog.close();
    } } }, heading, ...body, error, el('div', { className: 'actions' }, extra,
      el('button', { type: 'button', textContent: 'Vazgeç', on: { click: () => dialog.close() } }), el('button', { className: kind, textContent: label }))));
    if (!dialog.open) dialog.showModal();
  }
}

function byName(tags) { return [...tags].sort((a, b) => a.localeCompare(b, 'tr')); }

/** Sunucudaki karşılaştırmanın aynısı: büyük küçük harf ve ı/i farkı sayılmaz. */
function sameTag(a, b) {
  const fold = (t) => t.replace(/[İIı]/g, 'i').toLowerCase();
  return fold(a) === fold(b);
}

function tagged(node, tag) {
  let hue = 0;
  for (const c of tag) hue = (hue * 31 + c.codePointAt(0)) % 360;
  node.style.setProperty('--hue', hue);
  return node;
}

/** Sunucu günü Türkiye saatiyle sayar; başka saat dilimindeki cihaz da aynı günü göstermeli. */
function dayFrom(days) { return new Date(Date.now() + 3 * 36e5 + days * 864e5).toISOString().slice(0, 10); }

function dueLabel(day, done = false) {
  const date = new Date(`${day}T00:00:00Z`);
  const left = Math.round((date - new Date(`${dayFrom(0)}T00:00:00Z`)) / 864e5);
  const text = date.toLocaleDateString('tr-TR', { day: 'numeric', month: 'short', timeZone: 'UTC' });
  if (done) return { kind: '', text };
  if (left < 0) return { kind: 'late', text: `${-left} gün geçti` };
  if (left === 0) return { kind: 'late', text: 'Bugün bitmeli' };
  return left === 1 ? { kind: 'near', text: 'Yarın bitmeli' } : { kind: left < 4 ? 'near' : '', text };
}
