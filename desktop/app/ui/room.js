'use strict';

/* Pomodoro odası. PC penceresi, Android ve iPhone aynı dosyayı kullanır. */
class PomodoroRoom {
  static CHEERS = { ates: 'Ateş', cekic: 'Mjölnir', kuzgun: 'Kuzgun', boynuz: 'Gjallarhorn', kuyu: 'Bilgelik kuyusu', gemi: 'Drakkar' };
  static PHASES = { Idle: 'Hazır', Focus: 'Odak', ShortBreak: 'Mola', LongBreak: 'Uzun mola' };

  constructor(root, host, call) {
    this.host = host;
    this.call = call;
    this.root = root;
    this.participants = [];
    this.#build();
    setInterval(() => this.#tick(), 250);
    setInterval(() => { if (!document.hidden && this.state?.seated) this.#load('seen'); }, 240000);
    document.addEventListener('visibilitychange', () => { if (!document.hidden && this.id) this.#load(this.state?.seated ? 'seen' : 'state'); });
  }

  async open(id, title) {
    if (this.id !== id) {
      this.state = null;
      this.title = title;
      this.participants = [];
      this.known = null;
      this.root.classList.remove('ready');
      this.goal.value = '';
      this.board.close();
    }
    this.id = id;
    this.#storyCard();
    this.#raise();
    await this.#load(this.state?.seated ? 'seen' : 'state');
    const call = await this.host.call('groupCall', { conversationId: id }).catch(() => null);
    if (call && this.id === id) { this.participants = call.participants; this.renderCall(); }
  }

  /** 'room' sayacı ve masaları, 'plan' panoyu gösterir. Oda ikisinde de açık kalır. */
  show(view) {
    const plan = view === 'plan';
    this.root.dataset.view = plan ? 'plan' : 'room';
    this.stage.hidden = this.side.hidden = plan;
    this.board.show(plan);
    (plan ? this.board.panel : this.stage).append(this.callSlot);
    if (plan) this.#lower(); else if (this.id) void this.#raise();
  }

  close() {
    this.id = null;
    this.finale.stop();
    this.story.close();
    this.board.close();
    this.#lower();
  }

  update(payload) {
    // Oda ekranı kapalıyken de duyulmalı; bu yüzden ses çizime değil habere bağlı.
    if (payload.type === 'notice' && ['focus', 'break', 'done'].includes(payload.kind)) this.#chime(payload.kind === 'focus');
    if (payload.type === 'room' && payload.conversationId === this.id) {
      clearTimeout(this.pending);
      this.pending = setTimeout(() => this.#load('state'), 120);
    }
    if (payload.type === 'cheer' && payload.cheer.conversationId === this.id) this.#float(payload.cheer.emoji, payload.cheer.username);
    if (payload.type === 'call' && payload.state.conversationId === this.id) { this.participants = payload.state.participants; this.renderCall(); }
    if (payload.type === 'online' && this.id) this.#load('state');
  }

  // ───── Veri ─────

  async #load(action) {
    const id = this.id;
    if (!id) return;
    try {
      const state = await this.host.call('room', { conversationId: id, action, value: null });
      if (this.id === id) this.#apply(state);
    } catch (e) { if (this.id === id) this.#say(message(e)); }
  }

  async #act(action, value = null) {
    const id = this.id;
    this.#say('');
    try {
      const state = await this.host.call('room', { conversationId: id, action, value });
      if (state && this.id === id) this.#apply(state);
      return true;
    } catch (e) {
      this.#say(message(e));
      return false;
    }
  }

  #say(text) { this.error.textContent = text; }

  #apply(state) {
    this.state = state;
    this.loadedAt = Date.now();
    this.asked = false;
    this.#render();
    this.finale.offer(this.id, state);
  }

  // ───── Kurulum ─────

  #build() {
    const button = (label, run, className = '') => el('button', { className, textContent: label, on: { click: run } });
    this.error = el('p', { className: 'error', role: 'alert' });
    this.phase = el('div', { className: 'phase' });
    this.clock = el('div', { className: 'clock', role: 'timer' });
    this.round = el('div', { className: 'round' });
    this.dial = el('div', { className: 'dial' }, runes('runes'), runes('runes lit'), el('div', { className: 'face' }, this.phase, this.clock, this.round));
    this.sky = el('div', { className: 'sky', ariaHidden: 'true' });
    this.controls = el('div', { className: 'controls' });
    this.seats = el('div', { className: 'seats' });
    this.goal = el('input', { maxLength: 120, placeholder: 'Bu turda ne bitireceksin?', ariaLabel: 'Bu turun hedefi' });
    this.goalForm = el('form', { className: 'goal', on: { submit: async (e) => {
      e.preventDefault();
      const goal = this.goal.value.trim();
      if (!goal) return this.goal.focus();
      this.goal.blur();
      if (await this.#act('goal', { goal, addCard: true })) this.goal.value = '';
    } } }, this.goal, el('button', { textContent: 'Yaz' }), button('Panodan seç', () => this.board.choose()));
    this.goalForm.lastChild.type = 'button';
    this.goalAsk = el('div', { className: 'goal ask' });
    this.cheers = el('div', { className: 'cheers' }, ...Object.entries(PomodoroRoom.CHEERS).map(([emoji, name]) =>
      el('button', { title: name, ariaLabel: `${name} gönder`, on: { click: () => this.#act('cheer', { emoji }) } }, icon(emoji))));
    this.callSlot = el('div', { className: 'callslot' });
    this.levels = new LevelPanel(this.host, async (minutes) => await this.#act('dailyGoal', { minutes }) ? '' : this.error.textContent);
    const quietly = async (action, value) => {
      const saved = await this.#act(action, value);
      const error = this.error.textContent;
      // Hata işlemin yapıldığı yerde yazar; sayacın altında ikinci kez görünmesin.
      this.#say('');
      return saved ? '' : error || 'Kaydedilemedi, yeniden dene.';
    };
    this.lessons = new LessonPanel(this.host, quietly);
    this.board = new RoomBoard(this.host, quietly, this.lessons.node);
    this.race = el('ol', { className: 'race' });
    this.goalBar = el('div', { className: 'groupgoal' });
    this.podium = this.#podium();
    this.trophy = el('div', { className: 'champion', hidden: true }, el('span', { className: 'prize' }, icon('goz'), el('canvas', { ariaHidden: 'true' })), el('p'));
    this.plan = el('div', { className: 'plan' });
    this.feed = el('ul', { className: 'feed' });
    this.tools = el('div', { className: 'tools' }, button('Oturum planla', () => this.#planForm()), button('Süreler ve hedef', () => this.#settingsForm()), button('Sayacı kim yönetsin', () => this.#managerForm()));
    this.bell = button('', () => {
      localStorage.setItem('oda-sessiz', PomodoroRoom.silent ? '0' : '1');
      this.#bell();
      this.host.bell?.(PomodoroRoom.silent);
      this.#chime(true);
    });
    this.#bell();
    this.dialog = el('dialog', { className: 'roomsheet' });
    this.story = new StoryPlayer(() => ({ id: this.host.me.id, level: this.state?.levels?.mine.level }));
    this.storySlot = el('div', { className: 'storyslot' });
    // İki sahne aynı anda ekran kartını yormasın; oda hikâye kapanınca geri kurulur.
    this.story.onopen = () => this.#lower();
    this.story.onleave = () => { this.#storyCard(); if (this.id) this.#raise(); };
    this.finale = new RoundEnd(this.root, this.story, () => (this.call.active ?? this.call).conversationId === this.id ? this.callSlot : null);
    this.root.classList.add('room');
    this.stage = el('section', { className: 'stage' }, this.sky, this.board.due, this.dial, this.controls, this.error, this.levels.news, this.seats, this.goalForm, this.goalAsk, this.cheers, this.callSlot);
    this.side = el('section', { className: 'side' }, this.lessons.node, this.levels.node, this.storySlot,
        el('h3', { textContent: 'Haftalık yarış' }), this.podium, this.race, this.goalBar, this.trophy,
        el('h3', { textContent: 'Sıradaki oturum' }), this.plan,
        el('h3', { textContent: 'Odada neler oldu' }), this.feed, this.tools, el('div', { className: 'tools' }, this.bell));
    this.root.replaceChildren(this.board.node, this.stage, this.side, this.board.panel,
      this.dialog, ...this.board.dialogs, this.finale.said);
  }

  #storyCard() { this.storySlot.replaceChildren(this.story.entry()); }

  // ───── Çizim ─────

  #left() {
    const s = this.state;
    return s.paused || s.phase === 'Idle' ? s.secondsLeft : Math.max(0, s.secondsLeft - (Date.now() - this.loadedAt) / 1000);
  }

  #running() { return this.state.phase === 'Focus' && !this.state.paused; }

  #tick() {
    const s = this.state;
    if (!s || !this.id) return;
    const left = s.phase === 'Idle' ? s.focusMinutes * 60 : Math.ceil(this.#left());
    const text = `${String(Math.floor(left / 60)).padStart(2, '0')}:${String(left % 60).padStart(2, '0')}`;
    if (this.clock.textContent !== text) this.clock.textContent = text;
    const done = s.phase === 'Idle' ? 0 : 1 - this.#left() / s.phaseSeconds;
    this.dial.style.setProperty('--done', `${Math.min(1, Math.max(0, done)) * 360}deg`);
    // Haber gelmediyse (bağlantı kopukken) süre dolunca durum yeniden sorulur.
    if (left === 0 && !s.paused && !this.asked) {
      this.asked = true;
      setTimeout(() => this.#load('state'), 1500);
    }
    if (this.#running() && s.seated && left <= 20) this.finale.warm(s.round % s.roundsPerSet === 0 || s.round === s.stopAfterRound);
    if (this.#running() && Date.now() - (this.raceAt ?? 0) > 15000) this.#renderRace();
  }

  #render() {
    const s = this.state;
    const button = (label, run, className = '') => el('button', { className, textContent: label, on: { click: run } });
    this.root.classList.add('ready');
    this.root.dataset.phase = s.phase;
    this.root.dataset.paused = s.paused;
    this.phase.textContent = s.paused ? 'Duraklatıldı' : PomodoroRoom.PHASES[s.phase];
    this.round.textContent = s.phase === 'Idle'
      ? (s.seats.length ? 'Başlatmaya hazır' : 'Oda açık, ilk gelen sen ol')
      : s.stopAfterRound ? `${s.round}. tur, toplam ${s.stopAfterRound}`
        : s.phase === 'Focus' ? `${s.round}. tur · uzun molaya ${s.roundsPerSet - ((s.round - 1) % s.roundsPerSet)} tur` : `${s.round}. tur bitti`;

    const controls = [];
    if (!s.seated) controls.push(button(s.phase === 'Focus' ? 'Gel, tura katıl' : 'Odaya gir', () => this.#act('join'), 'primary big'));
    else {
      if (s.phase === 'Idle') controls.push(button('Turu başlat', () => this.#act('start'), 'primary big'));
      else if (s.canManage) {
        controls.push(s.paused ? button('Devam et', () => this.#act('start'), 'primary') : button('Duraklat', () => this.#act('pause')));
        controls.push(button(s.phase === 'Focus' ? 'Molaya geç' : 'Molayı bitir', () => this.#act('skip')));
        controls.push(button('Durdur', () => this.#stopForm(), 'danger'));
      }
      controls.push(button('Odadan ayrıl', () => this.#act('leave')));
    }
    this.controls.replaceChildren(...controls);

    const mine = s.seats.find((p) => p.userId === this.host.me.id);
    const resting = s.phase === 'ShortBreak' || s.phase === 'LongBreak';
    // Hedef konmuşsa kutu yerine kendisi ve "Yaptım" görünür; tur bitmeden de işaretlenebilir.
    this.goalForm.hidden = !s.seated || resting || !!mine?.goal;
    this.goalAsk.hidden = !mine?.goal;
    this.goalAsk.replaceChildren(el('span', { textContent: `Hedefin: ${mine?.goal ?? ''}` }),
      ...(mine?.goalDone == null
        ? [button('Yaptım ✅', () => this.#act('goalResult', { done: true }), 'primary'),
          resting ? button('Bitmedi', () => this.#act('goalResult', { done: false })) : button('Değiştir', () => this.board.choose())]
        : [el('strong', { textContent: mine.goalDone ? 'Bitirdin. Kuyudan bir yudum hak ettin.' : 'Sonraki tura kaldı' }),
          resting ? null : button('Yeni hedef', () => this.board.choose())].filter(Boolean)));
    this.cheers.hidden = !s.seated;
    this.tools.hidden = !s.canManage;
    this.tools.lastChild.hidden = !s.isAdmin;

    this.board.render(this.id, s);
    // Yayını tam ekran izleyenin ya da hikâyedeki kişinin önüne soru çıkmasın.
    if (!this.call.full && !StoryPlayer.open && !this.dialog.open) this.board.offer();
    this.renderCall();
    this.#renderRace();
    this.#renderPlan();
    this.feed.replaceChildren(...(s.feed.length ? s.feed.map((f) => el('li', {},
      el('time', { textContent: new Date(f.atMs).toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' }) }), f.text))
      : [el('li', { className: 'quiet', textContent: 'Bugün henüz hareket yok.' })]));
    this.#tick();
  }

  /** Ses durumu saniyede birkaç kez değişir; yalnızca masalar ve arama çubuğu yenilenir. */
  renderCall() {
    const s = this.state;
    if (!s) return;
    const voices = new Map(this.participants.map((p) => [p.userId, p]));
    const known = this.known;
    this.known = new Set(s.seats.map((p) => p.userId));
    this.seats.replaceChildren(...s.seats.map((p) => {
      const voice = voices.get(p.userId);
      const speaking = voice && this.call.speaking(p.userId);
      return el('div', { className: `seat${speaking ? ' speaking' : ''}${known && !known.has(p.userId) ? ' new' : ''}` },
        avatar(p.username, s.phase === 'Focus' ? 'goz' : s.phase === 'Idle' ? null : 'boynuz'),
        el('strong', {}, p.username, voice ? micMark(voice.muted) : null),
        el('small', { textContent: `bugün ${duration(p.todaySeconds)}` }),
        p.goal ? el('span', { className: 'bubble', textContent: (p.goalDone ? '✅ ' : p.goalDone === false ? '⏳ ' : '') + p.goal }) : null);
    }));
    if (!s.seats.length) this.seats.append(el('p', { className: 'quiet', textContent: 'Şu an kimse yok. Girince arkadaşların seni burada görür.' }));
    mount(this.callSlot, callBar(this.call, this.participants, this.id, this.title));
  }

  #renderRace() {
    const s = this.state;
    this.raceAt = Date.now();
    const extra = this.#running() ? Math.floor((Date.now() - this.loadedAt) / 1000) : 0;
    this.levels.render(s, extra);
    this.lessons.render(s, extra);
    const rows = s.race.map((r) => ({ ...r, seconds: r.seconds + (r.seated ? extra : 0) })).sort((a, b) => b.seconds - a.seconds);
    const top = Math.max(1, rows[0]?.seconds ?? 1);
    this.race.replaceChildren(...rows.map((r, i) => {
      const lane = el('div', { className: 'lane' }, el('span', { className: r.seated && s.phase === 'Focus' ? 'runner sailing' : 'runner' }, icon('gemi')));
      lane.style.setProperty('--at', r.seconds / top);
      return el('li', { className: r.userId === this.host.me.id ? 'me' : '' },
        el('div', { className: 'racer' }, el('span', { className: `rank rank${i + 1}` }, r.seconds ? ['goz', 'kuzgun', 'boynuz'].map((name) => icon(name))[i] ?? `${i + 1}.` : '–'),
          el('strong', { textContent: r.username }),
          ...this.levels.mark(r),
          el('span', { className: 'total', textContent: duration(r.seconds) })), lane);
    }));
    this.#renderPodium(rows.filter((r) => r.seconds));
    const total = rows.reduce((sum, r) => sum + r.seconds, 0);
    const goal = s.weeklyGoalMinutes * 60;
    const bar = el('div', { className: 'bar' });
    bar.style.setProperty('--at', goal ? Math.min(1, total / goal) : 0);
    this.goalBar.replaceChildren(...[
      goal ? el('p', { textContent: total >= goal ? `Haftalık hedef tamam: ${duration(total)}` : `Grup hedefi: ${duration(total)} / ${duration(goal)}` })
        : el('p', { textContent: `Bu hafta birlikte ${duration(total)}` }),
      goal ? bar : null].filter(Boolean));
    this.trophy.hidden = !s.champion;
    if (s.champion) this.trophy.lastChild.replaceChildren('Geçen haftanın birincisi ', el('strong', { textContent: s.champion.username }), ` ${duration(s.champion.seconds)}`);
  }

  // ───── Ödüller ─────

  /** Resimli kürsü. 3B sahne açılırsa tuvali bunun üstüne oturur, açılamazsa bu kalır. */
  #podium() {
    this.places = [1, 0, 2].map((i) => el('div', { className: `place place${i + 1}` },
      el('div', { className: 'prize' }, icon(['goz', 'kuzgun', 'boynuz'][i]), el('b', { textContent: i + 1 })),
      el('strong'), el('small')));
    const node = el('div', { className: 'podium' }, ...this.places, el('canvas', { ariaHidden: 'true' }));
    node.setAttribute('role', 'img');
    return node;
  }

  #renderPodium(rows) {
    this.places.forEach((place, at) => {
      const row = rows[[1, 0, 2][at]];
      place.classList.toggle('empty', !row);
      place.querySelector('strong').textContent = row?.username ?? 'Boş';
      place.querySelector('small').textContent = row ? duration(row.seconds) : '';
    });
    const names = rows.slice(0, 3).map((r, i) => `${i + 1}. ${r.username}`).join(', ');
    this.podium.ariaLabel = names ? `Haftanın kürsüsü: ${names}` : 'Haftanın kürsüsü henüz boş';
    if (this.standing != null && this.standing !== names) this.scene?.hop();
    this.standing = names;
  }

  /** 3B sahne yalnızca oda açıkken yaşar; kurulamazsa hiçbir şey eksilmez, resimler görünür. */
  async #raise() {
    if (this.scene || this.raising || this.flat || this.root.dataset.view === 'plan' || StoryPlayer.open || document.body.classList.contains('phone')) return;
    this.raising = true;
    let scene;
    try {
      const { Stage } = await import('./sahne.js');
      if (!this.id) return;
      scene = this.scene = new Stage(this.root, () => { this.flat = this.raising; this.#lower(); });
      await scene.load(this.podium.lastChild, this.trophy.querySelector('canvas'));
      if (this.scene === scene) this.root.classList.add('solid');
    } catch (e) {
      console.warn('3B ödüller açılamadı, resimler gösteriliyor:', message(e));
      this.flat = true;
      this.#lower();
    } finally {
      this.raising = false;
      // Yüklenirken odadan çıkıp dönen kişi sahnesiz kalmasın.
      if (this.id && !this.scene) this.#raise();
    }
  }

  #lower() {
    this.root.classList.remove('solid');
    this.scene?.dispose();
    this.scene = null;
  }

  #renderPlan() {
    const s = this.state;
    if (!s.plan) return this.plan.replaceChildren(el('p', { className: 'quiet', textContent: 'Planlı oturum yok. Oda her zaman açık.' }));
    const at = new Date(s.plan.atMs).toLocaleString('tr-TR', { weekday: 'long', hour: '2-digit', minute: '2-digit' });
    this.plan.replaceChildren(
      el('strong', { textContent: `${at} · ${s.plan.rounds} tur` }),
      el('p', { textContent: s.plan.joining.length ? `Geliyor: ${s.plan.joining.join(', ')}` : 'Henüz katılan yok' }),
      el('div', { className: 'controls' },
        el('button', { className: s.plan.mine ? '' : 'primary', textContent: s.plan.mine ? 'Gelemiyorum' : 'Katılıyorum', on: { click: () => this.#act('vote', { joining: !s.plan.mine }) } }),
        s.canManage ? el('button', { className: 'danger', textContent: 'Planı iptal et', on: { click: () => this.#act('cancelPlan') } }) : null));
  }

  // ───── Canlılık ─────

  #float(emoji, name) {
    if (!Object.hasOwn(ICONS, emoji)) return;
    const node = el('span', { className: 'floating' }, icon(emoji), el('small', { textContent: name }));
    node.style.left = `${8 + Math.random() * 74}%`;
    node.addEventListener('animationend', () => node.remove());
    this.sky.append(node);
    const canvas = el('canvas');
    if (this.scene?.cheer(canvas, emoji)) node.firstChild.replaceWith(canvas);
  }

  static get silent() { return localStorage.getItem('oda-sessiz') === '1'; }

  /** Odak başlarken yükselen, mola başlarken alçalan üç nota; bakmadan ayırt edilir. */
  #chime(focus) {
    if (PomodoroRoom.silent) return;
    void chimes(this.host, focus);
  }

  #bell() {
    const bell = 'M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2h-15zM10 21h4';
    this.bell.replaceChildren(drawn('zil', PomodoroRoom.silent ? `${bell}M4 3l16 18` : bell), PomodoroRoom.silent ? 'Mola sesi kapalı' : 'Mola sesi açık');
  }

  // ───── Formlar ─────

  #form(title, fields, label, save) {
    const error = el('p', { className: 'error' });
    this.dialog.replaceChildren(el('form', {
      on: { submit: async (e) => { e.preventDefault(); if (await save()) this.dialog.close(); else error.textContent = this.error.textContent; } },
    }, el('h2', { textContent: title }), ...fields, error, el('div', { className: 'actions' },
      el('button', { type: 'button', textContent: 'Kapat', on: { click: () => this.dialog.close() } }),
      label ? el('button', { className: 'primary', textContent: label }) : null)));
    if (!this.dialog.open) this.dialog.showModal();
  }

  #stopForm() {
    this.#form('Sayaç durdurulsun mu?', [
      el('p', { className: 'quiet', textContent: 'Sayaç odadaki herkes için durur ve sonraki başlatma 1. turdan sayar. Şimdiye kadar çalıştığınız süre silinmez.' }),
    ], 'Durdur', () => this.#act('stop'));
  }

  #settingsForm() {
    const s = this.state;
    const number = (value, min, max) => el('input', { type: 'number', min, max, value, required: true, inputMode: 'numeric' });
    const inputs = { focusMinutes: number(s.focusMinutes, 1, 180), shortBreakMinutes: number(s.shortBreakMinutes, 1, 60), longBreakMinutes: number(s.longBreakMinutes, 1, 90), roundsPerSet: number(s.roundsPerSet, 2, 12) };
    const goal = number(Math.round(s.weeklyGoalMinutes / 60), 0, 1000);
    const preset = (label, focus, short, long) => el('button', { type: 'button', textContent: label, on: { click: () => { inputs.focusMinutes.value = focus; inputs.shortBreakMinutes.value = short; inputs.longBreakMinutes.value = long; } } });
    const row = (label, input) => el('label', { className: 'field' }, el('span', { textContent: label }), input);
    const restart = el('input', { type: 'checkbox' });
    const now = s.phase === 'Focus' ? 'Süren turu' : 'Süren molayı';
    this.#form('Süreler ve hedef', [
      el('div', { className: 'controls' }, preset('25 / 5', 25, 5, 15), preset('50 / 10', 50, 10, 20)),
      row('Odak (dakika)', inputs.focusMinutes), row('Kısa mola', inputs.shortBreakMinutes), row('Uzun mola', inputs.longBreakMinutes),
      row('Kaç turda bir uzun mola', inputs.roundsPerSet), row('Grubun haftalık hedefi (saat, 0 = yok)', goal),
      ...(s.phase === 'Idle' ? [] : [
        el('label', { className: 'field check' }, el('span', { textContent: `${now} yeni süreyle baştan başlat` }), restart),
        el('p', { className: 'quiet', textContent: 'İşaretlemezsen süren bölüm bozulmaz, yeni süreler bir sonrakinde başlar. Çalıştığınız süre iki durumda da sayılır.' }),
      ]),
    ], 'Kaydet', () => this.#act('settings', { ...Object.fromEntries(Object.entries(inputs).map(([k, v]) => [k, Number(v.value)])), weeklyGoalMinutes: Number(goal.value) * 60, restartPhase: restart.checked }));
  }

  #planForm() {
    const soon = new Date(Date.now() + 36e5);
    soon.setMinutes(0, 0, 0);
    const local = new Date(soon - soon.getTimezoneOffset() * 6e4).toISOString().slice(0, 16);
    const at = el('input', { type: 'datetime-local', value: local, required: true });
    const rounds = el('input', { type: 'number', min: 1, max: 24, value: 4, required: true, inputMode: 'numeric' });
    this.#form('Oturum planla', [
      el('label', { className: 'field' }, el('span', { textContent: 'Ne zaman' }), at),
      el('label', { className: 'field' }, el('span', { textContent: 'Kaç tur' }), rounds),
      el('p', { className: 'quiet', textContent: 'Gruptakilere sorulur. Saati gelince odada biri varsa sayaç kendiliğinden başlar.' }),
    ], 'Planla', () => this.#act('plan', { atMs: new Date(at.value).getTime(), rounds: Number(rounds.value) }));
  }

  #managerForm() {
    this.#form('Sayacı kim yönetsin', this.state.members.map((m) => el('label', { className: 'field check' },
      el('span', { textContent: m.username + (m.isAdmin ? ' (yönetici)' : '') }),
      el('input', {
        type: 'checkbox', checked: m.isAdmin || m.canRunTimer, disabled: m.isAdmin,
        on: { change: (e) => this.#act('manager', { userId: m.userId, canRunTimer: e.target.checked }) },
      }))), null, () => true);
  }
}

// Eski futhark, sırasıyla 24 harf; 10×16 kutuya çizildi, çünkü run yazı tipi her sistemde yok.
const RUNES = ['M3 0V16M3 5L9 1M3 10L9 6', 'M2 16V1L8 5V16', 'M3 0V16M3 4L8 8L3 12', 'M3 16V0L9 4M3 5L9 9', 'M2 16V0L8 4L2 8L8 16', 'M8 2L2 8L8 14',
  'M1 1L9 15M9 1L1 15', 'M3 16V0L8 4L3 8', 'M2 0V16M8 0V16M2 6L8 10', 'M5 0V16M2 6L8 10', 'M5 0V16', 'M5 2L1 6L5 10M5 6L9 10L5 14',
  'M2 12L5 16V0L8 4', 'M2 0V16M2 0L5 4L8 1M2 16L5 12L8 15', 'M5 0V16M1 1L5 7L9 1', 'M8 0L2 5L8 10L2 16', 'M5 0V16M1 5L5 0L9 5', 'M2 0V16M2 0L7 4L2 8L7 12L2 16',
  'M2 16V0L5 5L8 0V16', 'M2 16V0L8 7M8 16V0L2 7', 'M3 16V0L8 5', 'M5 3L9 8L5 13L1 8Z', 'M1 1V15L9 1V15Z', 'M2 16L8 7L5 2L2 7L8 16'];

/** Sayacın taş halkası. İki kez çizilir: sönük olanın üstünde yanan, geçen süre kadar açılır. */
function runes(className) {
  const make = (tag, props) => {
    const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const [name, value] of Object.entries(props)) node.setAttribute(name, value);
    return node;
  };
  const svg = make('svg', { class: className, viewBox: '0 0 320 320', 'aria-hidden': 'true' });
  svg.append(...RUNES.map((d, i) => make('path', { d, transform: `rotate(${(i + 0.5) * 15} 160 160) translate(155 12)` })));
  return svg;
}

function duration(seconds) {
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? `${minutes} dk` : `${Math.floor(minutes / 60)} sa ${minutes % 60} dk`;
}

/** Kullanıcı adından base64 JPEG'e; yalnızca kendimizin, arkadaşların ve ortak grup üyelerinin fotoğrafı bulunur. */
const photos = new Map();
function showPhotos(avatars) {
  photos.clear();
  for (const a of avatars) photos.set(a.username, a.jpeg);
}

function avatar(name, badge, photo = photos.get(name)) {
  let hue = 0;
  for (const c of name) hue = (hue * 31 + c.codePointAt(0)) % 360;
  const node = el('div', { className: 'avatar', textContent: photo ? '' : name.slice(0, 1).toLocaleUpperCase('tr') },
    photo ? el('img', { className: 'photo', src: `data:image/jpeg;base64,${photo}`, alt: '', draggable: false }) : null, badge && el('span', {}, icon(badge)));
  node.style.setProperty('--hue', hue);
  return node;
}
