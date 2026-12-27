'use strict';

/* Mimir'in Hikâyesi: bölüm listesi ve oynatıcı. Sahneyi hikaye-sahne.js çizer; burası zamanı, yazıyı ve denetimleri tutar. */
class StoryPlayer {
  /** who(): { id, level }; seviye bilinmiyorsa boş bırakılır. */
  constructor(who) {
    this.who = who;
    this.calm = matchMedia('(prefers-reduced-motion: reduce)');
    document.addEventListener('visibilitychange', () => { if (document.hidden) this.#save(); });
  }

  /** Aynı kişinin bu cihazdaki son seviyesi; oda bunu her yenilemede yazar. */
  static level(userId) {
    try { return JSON.parse(localStorage.getItem(`seviye-${userId}`))?.level ?? 1; } catch { return 1; }
  }

  static get open() { return !!document.querySelector('dialog.story[open]'); }

  unlocked(id) { return STORY.find((c) => c.id === id).level <= this.#level; }

  /** Hikâyeye giriş kartı; kaldığı yeri de söyler. */
  entry() {
    const { id, done } = this.#place, at = STORY.findIndex((c) => c.id === id);
    const chapter = STORY[Math.max(0, at)];
    return el('button', { type: 'button', className: 'storycard', on: { click: () => this.open() } },
      el('img', { src: `odul/hikaye-${chapter.id}.webp`, alt: '', draggable: false, on: { error: (e) => e.target.remove() } }),
      el('span', {}, el('strong', { textContent: 'Mimir’in Hikâyesi' }),
        el('small', { textContent: at < 0 ? 'On bölümlük üç boyutlu bir anlatı' : done.length === STORY.length ? 'Bütün bölümleri okudun' : `${at + 1}. bölümde kaldın: ${chapter.title}` })));
  }

  /** Bölüm verilirse onu baştan, verilmezse listeyi açar. */
  open(id) {
    if (!this.dialog) this.#build();
    if (!this.dialog.isConnected) document.body.append(this.dialog);
    if (!this.dialog.open) { this.onopen?.(); this.dialog.showModal(); }
    if (id && this.unlocked(id)) this.#start(id, 0); else this.#list();
  }

  close() { this.dialog?.close(); }

  /** Seviye liste açıldıktan sonra öğrenilirse kilitler yerinde güncellenir. */
  refresh() {
    if (!this.dialog?.open || this.chapter || this.shown === this.#level) return;
    const top = this.list.scrollTop;
    this.#list();
    this.list.scrollTop = top;
  }

  // ───── Kayıt ─────

  get #level() {
    const { id, level } = this.who();
    return level ?? StoryPlayer.level(id);
  }

  get #key() { return `hikaye-${this.who().id}`; }

  get #place() {
    let saved = null;
    try { saved = JSON.parse(localStorage.getItem(this.#key)); } catch { /* Bozuk kayıt yeni baştan tutulur. */ }
    return { id: null, step: 0, done: [], ...saved };
  }

  #save(finished) {
    if (!this.chapter) return;
    const { done } = this.#place;
    if (finished && !done.includes(finished)) done.push(finished);
    localStorage.setItem(this.#key, JSON.stringify({ id: this.chapter.id, step: this.step, done }));
  }

  // ───── Kurulum ─────

  #build() {
    const button = (label, run, props = {}) => el('button', { type: 'button', textContent: label, ...props, on: { click: run } });
    const sign = (label, line, run) => el('button', { type: 'button', className: 'sign', ariaLabel: label, title: label, on: { click: run } }, drawn('hikaye', line));
    this.heading = el('h2');
    this.poster = el('img', { alt: '', draggable: false });
    this.marks = el('div', { className: 'marks' });
    this.surface = el('div', { className: 'surface', tabIndex: 0 }, this.poster, this.marks);
    this.surface.setAttribute('role', 'group');
    this.hint = el('p', { className: 'hint', hidden: true, textContent: 'Sürükleyip çevir, yakınlaştır. Parlayan noktalara dokun.' });
    this.text = el('p', { className: 'tale' });
    this.text.setAttribute('aria-live', 'polite');
    this.bars = el('div', { className: 'steps' });
    this.bars.setAttribute('role', 'progressbar');
    this.toggle = el('button', { type: 'button', className: 'sign main', on: { click: () => this.#play(!this.playing) } });
    this.home = button('Kamerayı sıfırla', () => { this.scene?.reset(); this.dirty = true; }, { className: 'home' });
    this.card = el('div', { className: 'factcard', hidden: true });
    this.card.setAttribute('role', 'region');
    this.list = el('div', { className: 'chapters' });
    this.stage = el('div', { className: 'playing' }, this.surface,
      el('header', {}, button('Bölümler', () => this.#list()), this.heading, sign('Kapat', 'M6 6l12 12M18 6L6 18', () => this.close())),
      this.hint, this.card,
      el('footer', {}, this.text, this.bars, el('div', { className: 'keys' },
        el('div', { className: 'side' }, this.home),
        sign('Önceki adım', 'M15 5l-7 7 7 7', () => this.#move(-1)), this.toggle, sign('Sonraki adım', 'M9 5l7 7-7 7', () => this.#move(1)),
        el('div', { className: 'side' }, this.skip = button('', () => this.#pass())))));
    this.dialog = el('dialog', { className: 'story', ariaLabel: 'Mimir’in Hikâyesi', on: {
      close: () => this.#leave(),
      cancel: (e) => { e.preventDefault(); this.back(); },
      keydown: (e) => this.#press(e),
    } }, this.stage, this.list);
    this.#handle();
  }

  /** Esc ve Android'in geri tuşu önce bilgi kartını, sonra bölümü, en son hikâyeyi kapatır. */
  back() {
    if (!this.card.hidden) return this.#fact(null);
    if (this.chapter) return this.#list();
    this.close();
  }

  #leave() {
    // Kapanış haberi geç gelir; arada yeniden açılmış olabilir.
    if (this.dialog.open) return;
    this.#stop();
    this.#fact(null);
    this.dialog.remove();
    this.onleave?.();
  }

  /** Bölümden çıkınca çizim durur ve ekran kartındaki her şey bırakılır. */
  #stop() {
    this.#save();
    cancelAnimationFrame(this.frame);
    this.scene?.dispose();
    this.scene = this.chapter = null;
    this.turn = Symbol('kapalı');
    this.canvas?.remove();
    this.canvas = null;
  }

  // ───── Liste ─────

  #list() {
    this.#stop();
    this.#fact(null);
    const place = this.#place, level = this.shown = this.#level;
    const cards = STORY.map((chapter, i) => {
      const open = chapter.level <= level, here = chapter.id === place.id, read = place.done.includes(chapter.id);
      const state = !open ? `${chapter.level}. seviyede açılır` : here && place.step ? `Kaldığın yer: ${place.step + 1}. adım` : read ? 'Okundu' : '';
      return el('li', {}, el('button', { type: 'button', className: open ? '' : 'locked', disabled: !open, autofocus: here, on: { click: () => this.#start(chapter.id, here ? place.step : 0) } },
        el('img', { src: `odul/hikaye-${chapter.id}.webp`, alt: '', loading: 'lazy', draggable: false, on: { error: (e) => e.target.classList.add('none') } }),
        el('strong', { textContent: `${i + 1}. ${chapter.title}` }), el('span', { textContent: chapter.line }), state ? el('small', { textContent: state }) : null));
    });
    const locked = STORY.some((c) => c.level > level);
    this.list.replaceChildren(
      el('header', {}, el('div', {}, el('h2', { textContent: 'Mimir’in Hikâyesi' }), el('p', { textContent: 'Bilgeliğin bekçisi, bir yudumun bedeli ve bu uygulamanın adı.' })),
        el('button', { type: 'button', textContent: 'Kapat', on: { click: () => this.close() } })),
      el('ol', {}, ...cards),
      locked ? el('p', { className: 'note', textContent: `Seviyen ${level}. Pomodoro odasında odaklandıkça yükselir, yeni bölümler açılır.` }) : null);
    this.stage.hidden = true;
    this.list.hidden = false;
    (this.list.querySelector('[autofocus]:enabled') ?? this.list.querySelector('li button')).focus();
    this.list.scrollTop = 0;
  }

  // ───── Bölüm ─────

  async #start(id, step) {
    this.#fact(null);
    const from = this.chapter;
    const chapter = this.chapter = STORY.find((c) => c.id === id), index = STORY.indexOf(chapter);
    const turn = this.turn = Symbol(id);
    // Rahat okuma hızı: saniyede iki buçuk kelimeden az.
    this.lengths = chapter.steps.map((s) => s.split(/\s+/).length / 2.3 + 2);
    let sum = 0;
    this.starts = this.lengths.map((l) => (sum += l) - l);
    this.step = Math.min(step, chapter.steps.length - 1);
    this.at = 0;
    this.now ??= 0;
    this.list.hidden = true;
    this.stage.hidden = false;
    this.stage.classList.remove('ready');
    this.heading.textContent = `${index + 1}. ${chapter.title}`;
    this.surface.setAttribute('aria-label', `${chapter.title} sahnesi. Ok tuşları döndürür, artı ve eksi yakınlaştırır.`);
    this.poster.src = `odul/hikaye-${id}.webp`;
    this.skip.textContent = index < STORY.length - 1 ? 'Sonraki bölüm' : 'Bölümler';
    this.bars.replaceChildren(...chapter.steps.map(() => el('i')));
    this.marks.replaceChildren();
    this.marked = null;
    this.#say();
    this.#play(!this.calm.matches);
    if (!from) this.surface.focus({ preventScroll: true });
    this.last = null;
    cancelAnimationFrame(this.frame);
    this.frame = requestAnimationFrame((t) => this.#tick(t));
    try {
      const { StoryScene } = await import('./hikaye-sahne.js');
      if (this.turn !== turn) return;
      if (!this.scene) {
        this.canvas = el('canvas');
        this.surface.insertBefore(this.canvas, this.marks);
        const flat = () => { this.scene = null; this.stage.classList.remove('ready'); this.marks.replaceChildren(); };
        this.scene = new StoryScene(this.canvas, { calm: this.calm.matches, onLost: flat });
      }
      this.warm = (name) => StoryScene.warm(name);
      if (!await this.scene.show(id) || this.turn !== turn) return;
      this.#spots();
      this.dirty = true;
      this.stage.classList.add('ready');
      this.#teach();
    } catch (e) {
      // Resim ve yazı zaten ekranda; hikâye üç boyutsuz da okunur.
      console.warn('Hikâye sahnesi açılamadı, resim gösteriliyor:', message(e));
      if (this.turn === turn) { this.scene?.dispose(); this.scene = null; this.canvas?.remove(); this.canvas = null; }
    }
  }

  #tick(t) {
    if (!this.chapter) return;
    this.frame = requestAnimationFrame((next) => this.#tick(next));
    const dt = Math.min(0.1, (t - (this.last ?? t)) / 1000);
    this.last = t;
    this.now += dt;
    // Model inerken hikâye akmaz; ilk cümle sahnesiz geçerdi.
    const running = this.playing && this.card.hidden && (!this.scene || this.stage.classList.contains('ready'));
    if (running && (this.at += dt) >= this.lengths[this.step]) return this.#advance();
    this.#progress();
    if (!this.scene || !this.stage.classList.contains('ready')) return;
    if (this.calm.matches && !this.dirty && !this.scene.controlled && !this.scene.dirty) return;
    this.dirty = this.scene.dirty = false;
    this.scene.draw({ step: this.step, at: this.calm.matches ? this.lengths[this.step] : this.at, starts: this.starts, lengths: this.lengths, running }, this.now, dt);
    this.#place2d();
  }

  /** Adım kendiliğinden biter: sıradaki adıma, bölüm sonunda sıradaki bölüme geçer. */
  #advance() {
    if (this.step < this.chapter.steps.length - 1) {
      this.step++;
      this.at = 0;
      if (this.step === 4) this.#ahead();
      return this.#say();
    }
    this.#pass(true);
  }

  #ahead() {
    const next = STORY[STORY.indexOf(this.chapter) + 1];
    if (next && this.scene && this.unlocked(next.id)) this.warm(next.id);
  }

  /** Sıradaki bölüm; kilitliyse ya da hikâye bittiyse liste. */
  #pass(finished = false) {
    if (finished || this.step === this.chapter.steps.length - 1) this.#save(this.chapter.id);
    const next = STORY[STORY.indexOf(this.chapter) + 1];
    if (next && this.unlocked(next.id)) return this.#start(next.id, 0);
    // Biten bölümün kaldığı yer sonu değil başıdır.
    if (finished) this.step = 0;
    this.#list();
  }

  #move(by) {
    this.#fact(null);
    const to = this.step + by, index = STORY.indexOf(this.chapter);
    if (to >= this.chapter.steps.length) return this.#pass(true);
    if (to < 0 && this.at < 3 && index) return this.#start(STORY[index - 1].id, STORY[index - 1].steps.length - 1);
    this.step = Math.max(0, to);
    this.at = 0;
    this.#blink();
    this.#say();
  }

  /** Olaylar sıçrarken sahne bir an kararır; heykeller yer değiştirirken görünmez. */
  #blink() {
    if (this.calm.matches || !this.canvas) return;
    this.canvas.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 650, easing: 'ease-out' });
  }

  #say() {
    this.text.replaceChildren(el('span', { textContent: this.chapter.steps[this.step] }));
    this.bars.setAttribute('aria-label', `${this.step + 1}. adım, toplam ${this.chapter.steps.length}`);
    this.dirty = true;
    this.#save();
    this.#progress();
  }

  #progress() {
    [...this.bars.children].forEach((bar, i) => {
      const at = i < this.step ? 1 : i > this.step ? 0 : this.calm.matches ? 1 : this.at / this.lengths[i];
      if (bar.at !== at) bar.style.setProperty('--at', bar.at = at);
    });
  }

  #play(on) {
    this.playing = on;
    const label = on ? 'Duraklat' : 'Oynat';
    this.toggle.replaceChildren(drawn('hikaye', on ? 'M9 5v14M15 5v14' : 'M8 5l11 7-11 7z'));
    this.toggle.title = this.toggle.ariaLabel = label;
  }

  /** Denetim bir kez öğretilir; sonra ekranı kaplamaz. */
  #teach() {
    if (localStorage.getItem('hikaye-ipucu')) return;
    localStorage.setItem('hikaye-ipucu', '1');
    this.hint.hidden = false;
    setTimeout(() => { this.hint.hidden = true; }, 7000);
  }

  // ───── Dokunulabilir nesneler ─────

  #spots() {
    this.marked = Object.fromEntries(Object.entries(this.chapter.spots).filter(([name]) => this.scene.spots[name]).map(([name, [title]]) => [name,
      el('button', { type: 'button', className: 'mark3d', ariaLabel: `${title}: bilgi`, on: {
        click: () => this.#fact(name),
        // Klavyeyle gezilen nesne ekran dışındaysa kamera ona döner.
        focus: (e) => { if (e.target.matches(':focus-visible')) { this.scene?.focus(name); this.dirty = true; } },
      } }, el('span', { textContent: title }))]));
    this.marks.replaceChildren(...Object.values(this.marked));
  }

  #place2d() {
    if (!this.marked) return;
    for (const { name, x, y, seen, here } of this.scene.project()) {
      const mark = this.marked[name];
      if (!mark) continue;
      mark.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
      mark.classList.toggle('away', !seen);
      if (mark.hidden === here) mark.hidden = !here;
    }
  }

  #fact(name) {
    const open = !!name, back = this.shown;
    this.shown = name;
    if (this.card.hidden === !open && !open) return;
    this.card.hidden = !open;
    this.dirty = true;
    if (this.scene) this.scene.pinned = open;
    this.stage.classList.toggle('reading', open);
    if (!open) return this.marked?.[back]?.focus({ preventScroll: true, focusVisible: false });
    const [title, text] = this.chapter.spots[name];
    const close = el('button', { type: 'button', textContent: 'Kapat', on: { click: () => this.#fact(null) } });
    this.card.setAttribute('aria-label', title);
    this.card.replaceChildren(el('h3', { textContent: title }), el('p', { textContent: text }), close);
    this.scene?.focus(name);
    close.focus({ preventScroll: true, focusVisible: false });
  }

  // ───── Fare, parmak, klavye ─────

  #handle() {
    const { surface } = this, fingers = new Map();
    let dragging = false, spread = 0;
    const gap = () => { const [a, b] = [...fingers.values()]; return Math.hypot(a.x - b.x, a.y - b.y); };
    surface.addEventListener('pointerdown', (e) => {
      if (e.button) return;
      fingers.set(e.pointerId, { x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY });
      if (fingers.size === 2) spread = gap();
    });
    surface.addEventListener('pointermove', (e) => {
      // Düğme sahnenin dışında bırakıldıysa parmak burada takılı kalmasın.
      if (e.pointerType === 'mouse' && !e.buttons) drop(e);
      const f = fingers.get(e.pointerId), box = surface.getBoundingClientRect();
      if (!f) {
        if (e.pointerType === 'mouse') this.scene?.lean((e.clientX - box.left) / box.width * 2 - 1, (e.clientY - box.top) / box.height * 2 - 1);
        return;
      }
      const dx = e.clientX - f.x, dy = e.clientY - f.y;
      if (!dragging) {
        // Küçük kıpırtı dokunuştur; eşik aşılınca kamera tutulur ve tıklama düşer.
        if (fingers.size < 2 && Math.hypot(e.clientX - f.x0, e.clientY - f.y0) < 6) return;
        dragging = true;
        surface.setPointerCapture(e.pointerId);
        surface.classList.add('held');
        this.scene?.grab();
      }
      f.x = e.clientX;
      f.y = e.clientY;
      if (fingers.size === 2) {
        const wide = gap();
        this.scene?.zoom(spread / Math.max(20, wide));
        spread = wide;
      } else {
        const speed = 3.4 / Math.min(box.width, box.height);
        this.scene?.turn(dx * speed, dy * speed);
      }
      this.dirty = true;
    });
    const drop = (e) => {
      if (!fingers.delete(e.pointerId) || fingers.size) return;
      if (dragging) this.scene?.letGo();
      dragging = false;
      surface.classList.remove('held');
    };
    surface.addEventListener('pointerup', drop);
    surface.addEventListener('pointercancel', drop);
    surface.addEventListener('pointerleave', () => this.scene?.lean(0, 0));
    surface.addEventListener('wheel', (e) => {
      e.preventDefault();
      this.scene?.zoom(Math.exp(Math.max(-60, Math.min(60, e.deltaMode ? e.deltaY * 20 : e.deltaY)) * 0.0022));
      this.dirty = true;
    }, { passive: false });
  }

  #press(e) {
    const { key } = e;
    if (key === 'Escape') { e.preventDefault(); e.stopPropagation(); return this.back(); }
    if (!this.chapter || e.ctrlKey || e.metaKey || e.altKey) return;
    const turn = { ArrowLeft: [-0.16, 0], ArrowRight: [0.16, 0], ArrowUp: [0, 0.1], ArrowDown: [0, -0.1] }[key];
    if (turn) this.scene?.turn(...turn);
    else if (key === '+' || key === '=') this.scene?.zoom(0.88);
    else if (key === '-') this.scene?.zoom(1.14);
    else if (key === '0') this.scene?.reset();
    else if (key === 'PageDown') this.#move(1);
    else if (key === 'PageUp') this.#move(-1);
    else if (key === ' ' && e.target.tagName !== 'BUTTON') this.#play(!this.playing);
    else return;
    e.preventDefault();
    this.dirty = true;
  }
}
