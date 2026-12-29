'use strict';

/* Odak sonu: odağın karşılığı olarak kısa bir sahne ve bir söz. */

// Sözler özgündür, bir kaynaktan alıntı değildir; mitolojinin olaylarına dayanır.
const SAYINGS = {
  damla: [
    'Kuyu bir yudumda dolmaz. Bugün bir damla daha ekledin.',
    'Mimir her sabah aynı kuyudan içer. Ustalık da tekrar ister.',
    'Su durulunca dip görünür. Şimdi bırak, durulsun.',
    'Derin kuyular sessizdir. Az önce sen de öyle çalıştın.',
    'Damla kaybolur, halkası büyür. Az önceki emek de öyle.',
    'Run taşa bir vuruşta kazınmaz. Sen bir çizgi daha attın.',
    'Kuyunun başına gelen çok, eğilip içen azdır. Sen içtin.',
    'Bilgelik kuyuda bekler, eğilene görünür. Bugün eğildin.',
    'Odağın kova gibi indi, dolu çıktı. Şimdi soluklan.',
  ],
  goz: [
    'Odin bir yudum için gözünü verdi. Sen dikkatini verdin, boşa gitmedi.',
    'Bilgeliğin bedeli dikkattir. Az önce bedelini ödedin.',
    'Odin’in gözü hâlâ kuyunun dibinde. Derine bakan boş dönmez.',
    'Her yere bakan az görür. Sen tek bir yere baktın.',
    'Odin tek gözle de uzağı gördü. Önemli olan nereye baktığın.',
    'Kuyu hep aynı şeyi sorar: Ne verirsin? Sen dikkatini verdin.',
    'Dikkatini bir yere bıraktın, oradan ışık geldi.',
    'Odin bilgiyi hazır bulmadı, bedelini ödeyip içti. Sen de öyle kazandın.',
    'Göz kuyuda kaldı, bilgelik Odin’le gitti. Öğrendiğin de seninle gelir.',
  ],
  kuzgunlar: [
    'Huginn düşünceyi, Muninn hafızayı taşır. İkisi de senden dolu döndü.',
    'Kuzgunlar her gün uçar, her gün döner. Sen de yine gel.',
    'Muninn bu çalışmayı unutmayacak.',
    'Huginn uçtu, işini gördü, döndü. Şimdi kanat dinlendirme vakti.',
    'Odin kuzgunları dönmez diye kaygılanırdı. Senin aklın hep buradaydı.',
    'Uzağa giden kuzgun da tek bir kanat çırpışıyla başlar.',
    'Düşünce kuzgun gibi uzaklaşır. Çağırdın, geri geldi.',
    'İki kuzgun dünyayı dolaşıp haber getirdi: Burada biri işinin başındaydı.',
    'Öğrendiğini şimdi Muninn’e bırak. Hafıza molada güçlenir.',
  ],
  agac: [
    'Yggdrasil dokuz dünyayı görünmeyen kökleriyle taşır. Bugün kök saldın.',
    'Gjallarhorn’un sesi dokuz dünyada duyulur. Bugünkü emeğin de duyulsun.',
    'Mimir, kuyusundan Gjallarhorn’la içer. Şimdi sen de kana kana iç.',
    'Dünya ağacı bir gecede büyümedi. Bugün ona bir dal ekledin.',
    'Odin runlara dokuz gece sabredip ulaştı. Sen de sonuna kadar dayandın.',
    'Nornlar ağacı her gün sular. Sen de bugün emeğini suladın.',
    'Kök derindeyse rüzgâr yalnızca yaprağa dokunur. Bugün derine indin.',
    'Işık kökten en üst dala vardı. Şimdi uzun uzun dinlen.',
    'Mimir olsa sözü kısa tutardı: İyi iş, şimdi dinlen.',
  ],
};

class RoundEnd {
  static SCENES = ['damla', 'goz', 'kuzgunlar', 'agac'];

  static CHAPTERS = { damla: 'kuyu', goz: 'bedel', kuzgunlar: 'kuzgunlar', agac: 'dunyalar' };

  /** `keep` örtülmemesi gereken parçayı verir (süren aramanın çubuğu); yoksa boş döner. */
  constructor(root, story, keep) {
    this.root = root;
    this.story = story;
    this.keep = keep;
    this.said = el('p', { className: 'unseen', role: 'status' });
    document.addEventListener('visibilitychange', () => { if (document.hidden) this.stop(); });
  }

  /** Odadaki durumdan yeni biten odağı bulur. Erken geçilen odak "bitti" satırı bırakmaz, sahne de açmaz. */
  static ended(state) {
    if (!state.seated || state.phase === 'Focus') return null;
    const line = state.feed.find((f) => f.text.startsWith('Odak bitti,'));
    if (!line) return null;
    const age = Date.now() - line.atMs, resting = state.phase !== 'Idle';
    // Molada tazeliği geçen süre söyler; telefonun saati şaşmış olabilir.
    if (resting ? state.phaseSeconds - state.secondsLeft > 75 || Math.abs(age) > 600000 : Math.abs(age) > 75000) return null;
    return line;
  }

  /** Bitime az kala dosyalar iner; sahne odak biter bitmez başlar. */
  warm() {
    if (this.next) return;
    this.next = { name: RoundEnd.#pick(RoundEnd.SCENES, 'tur-sahne', 2) };
    if (this.#still()) new Image().src = `odul/tur-${this.next.name}.webp`;
    else import('./tur-sahne.js').then((m) => m.fetchModels(this.next?.name ?? 'damla')).catch(() => {});
  }

  /** Aynı odak ikinci kez oynamaz: durum sık yenilenir, sayfa da yeniden açılabilir. */
  offer(id, state) {
    const end = RoundEnd.ended(state);
    if (!end || document.hidden || StoryPlayer.open) return;
    const key = `${id}:${end.atMs}`;
    if (this.last === key || localStorage.getItem('tur-son') === key) return;
    this.last = key;
    localStorage.setItem('tur-son', key);
    this.play().catch(() => this.stop());
  }

  async play() {
    this.stop();
    this.warm();
    const label = 'Odak bitti';
    const { name } = this.next;
    this.next = null;
    const saying = RoundEnd.#pick(SAYINGS[name], `tur-soz-${name}`, 5);
    const chapter = RoundEnd.CHAPTERS[name];
    const link = this.story.unlocked(chapter) ? el('button', { type: 'button', className: 'more', textContent: 'Hikâyesini aç', on: { click: (e) => { e.stopPropagation(); this.stop(); this.story.open(chapter); } } }) : null;
    // Söz zaten duyuruluyor; ekran okuyucuya yalnızca bağlantı kalsın.
    const canvas = el('canvas', { ariaHidden: 'true' }), node = this.node = el('div', { className: 'roundend', on: { click: () => this.stop() } },
      canvas, el('div', { className: 'words' }, el('span', { ariaHidden: 'true', textContent: label }), el('p', { ariaHidden: 'true' }, ...saying.split(/(?<=[.?]) /).flatMap((s) => [el('b', { textContent: s }), ' '])), link));
    this.said.textContent = `${label}. ${saying}`;
    this.onKey = (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); this.stop(); } };
    this.onMove = () => this.#place();
    document.addEventListener('keydown', this.onKey, true);
    addEventListener('scroll', this.onMove, { capture: true, passive: true });
    addEventListener('resize', this.onMove);
    this.#place();
    this.root.append(node);
    this.timer = setTimeout(() => this.stop(), 6500);
    link?.addEventListener('focus', () => clearTimeout(this.timer));

    const flat = () => {
      if (this.node !== node || node.classList.contains('flat')) return;
      this.scene?.dispose();
      this.scene = null;
      node.classList.add('flat', 'on');
      canvas.replaceWith(el('img', { src: `odul/tur-${name}.webp`, alt: '', draggable: false }));
    };
    if (this.#still()) return flat();
    // Model gecikirse söz boş zeminde kalmasın; resim hemen yerini alır.
    const late = setTimeout(flat, 1500);
    try {
      const { RoundScene } = await import('./tur-sahne.js');
      const scene = await RoundScene.open(canvas, name, flat);
      if (this.node !== node || node.classList.contains('flat')) return scene.dispose();
      this.scene = scene;
      scene.play();
      node.classList.add('on');
    } catch (e) {
      console.warn('Tur sahnesi açılamadı, resim gösteriliyor:', message(e));
      flat();
    } finally { clearTimeout(late); }
  }

  stop() {
    const { node, scene } = this;
    if (!node) return;
    this.node = this.scene = null;
    clearTimeout(this.timer);
    document.removeEventListener('keydown', this.onKey, true);
    removeEventListener('scroll', this.onMove, { capture: true });
    removeEventListener('resize', this.onMove);
    this.said.textContent = '';
    node.classList.add('leaving');
    setTimeout(() => { scene?.dispose(); node.remove(); }, document.hidden ? 0 : 320);
  }

  #still() { return matchMedia('(prefers-reduced-motion: reduce)').matches; }

  /** Odanın görünen bölümünü kaplar; süren aramanın düğmeleri hep açıkta kalır. */
  #place() {
    const room = this.root.getBoundingClientRect(), bar = this.keep()?.getBoundingClientRect();
    let top = Math.max(0, room.top), bottom = Math.min(innerHeight, room.bottom);
    if (bar?.height && bar.bottom > top && bar.top < bottom) {
      if (bar.top - top >= bottom - bar.bottom) bottom = bar.top - 8; else top = bar.bottom + 8;
    }
    Object.assign(this.node.style, { top: `${top}px`, height: `${Math.max(0, bottom - top)}px`, left: `${room.left}px`, width: `${this.root.clientWidth}px` });
  }

  /** Son kullanılanlar dışında rastgele seçer; oda kapanıp açılsa da aynısı üst üste gelmez. */
  static #pick(list, key, rest) {
    let used = [];
    try { used = JSON.parse(localStorage.getItem(key)) ?? []; } catch { /* Bozuk kayıt yeni baştan tutulur. */ }
    const free = list.map((_, i) => i).filter((i) => !used.includes(i));
    const i = free[Math.floor(Math.random() * free.length)];
    localStorage.setItem(key, JSON.stringify([i, ...used].slice(0, rest)));
    return list[i];
  }
}
