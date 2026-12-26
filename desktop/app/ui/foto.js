'use strict';

const PHOTO_SIDE = 2048;
const PHOTO_BYTES = 2 * 1024 * 1024;
const PHOTO_SOURCE = 60 * 1024 * 1024;
const PHOTO_PIXELS = 120e6;
const PHOTO_TYPES = ['image/jpeg', 'image/png', 'image/webp', 'image/gif', 'image/bmp', 'image/avif'];
const PHOTO_ICON = 'M4.5 7.5h3L9 5h6l1.5 2.5h3a1.5 1.5 0 0 1 1.5 1.5v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5V9a1.5 1.5 0 0 1 1.5-1.5zM8.6 13a3.4 3.4 0 1 0 6.8 0a3.4 3.4 0 1 0-6.8 0';

const loadImage = (url) => new Promise((done, fail) => {
  const img = new Image();
  img.onload = () => done(img);
  img.onerror = () => fail(new Error('Bu dosya fotoğraf olarak açılamadı.'));
  img.src = url;
});

/** Seçilen dosyayı küçültüp JPEG olarak yeniden kodlar; konum ve öteki bilgiler tuvalden geçmez. */
async function shrinkPhoto(file) {
  if (!PHOTO_TYPES.includes(file.type)) throw new Error('Yalnızca fotoğraf gönderebilirsin (JPEG, PNG, WebP).');
  if (file.size > PHOTO_SOURCE) throw new Error('Bu dosya çok büyük. En fazla 60 MB olabilir.');
  const url = URL.createObjectURL(file);
  try {
    const img = await loadImage(url);
    const { naturalWidth: w, naturalHeight: h } = img;
    if (!w || !h || w * h > PHOTO_PIXELS) throw new Error('Bu fotoğraf çok büyük.');
    for (let side = PHOTO_SIDE; side >= 512; side /= 2) {
      const scale = Math.min(1, side / Math.max(w, h));
      const canvas = el('canvas', { width: Math.max(1, Math.round(w * scale)), height: Math.max(1, Math.round(h * scale)) });
      const pen = canvas.getContext('2d');
      pen.fillStyle = '#fff';
      pen.fillRect(0, 0, canvas.width, canvas.height);
      pen.imageSmoothingQuality = 'high';
      pen.drawImage(img, 0, 0, canvas.width, canvas.height);
      for (const quality of [0.85, 0.72, 0.58]) {
        const blob = await new Promise((done) => canvas.toBlob(done, 'image/jpeg', quality));
        if (blob?.type === 'image/jpeg' && blob.size <= PHOTO_BYTES) return blob;
      }
    }
    throw new Error('Bu fotoğraf yeterince küçültülemedi.');
  } finally { URL.revokeObjectURL(url); }
}

const toBase64 = (blob) => new Promise((done, fail) => {
  const reader = new FileReader();
  reader.onload = () => done(reader.result.slice(reader.result.indexOf(',') + 1));
  reader.onerror = () => fail(new Error('Fotoğraf okunamadı.'));
  reader.readAsDataURL(blob);
});

/** Sohbetteki fotoğraflar: seçme, önizleme, balon ve tam ekran. */
class ChatPhotos {
  /** `target` açık sohbeti, `send` kaydedilmiş fotoğrafın yüklenmesini verir. */
  constructor(host, { target, send }) {
    Object.assign(this, { host, target, send, shown: new Map() });
    this.input = el('input', { type: 'file', accept: PHOTO_TYPES.join(','), hidden: true,
      on: { change: () => { const files = [...this.input.files]; this.input.value = ''; this.offer(files); } } });
    this.button = el('button', { type: 'button', className: 'icon photo-pick', title: 'Fotoğraf gönder', ariaLabel: 'Fotoğraf gönder',
      on: { click: () => this.input.click() } }, drawn('foto', PHOTO_ICON));
    this.big = el('img', { alt: '' });
    this.viewer = el('dialog', { className: 'viewer', ariaLabel: 'Fotoğraf', on: { click: () => this.viewer.close() } }, this.big,
      el('button', { textContent: 'Kapat' }));
    this.watcher = new IntersectionObserver((entries) => {
      for (const { isIntersecting, target: node } of entries) if (isIntersecting) { this.watcher.unobserve(node); this.load(node); }
    }, { rootMargin: '400px' });
    document.body.append(this.input, this.viewer);
    this.listen();
  }

  listen() {
    const carries = (event) => event.dataTransfer?.types.includes('Files');
    const mark = (on) => document.body.classList.toggle('dropping', on);
    // Pencereye bırakılan dosya engellenmezse uygulamanın yerine açılır.
    window.addEventListener('dragover', (event) => {
      if (!carries(event)) return;
      event.preventDefault();
      const ready = this.target() && !document.querySelector('dialog[open]');
      event.dataTransfer.dropEffect = ready ? 'copy' : 'none';
      mark(Boolean(ready));
    });
    window.addEventListener('dragleave', (event) => { if (!event.relatedTarget) mark(false); });
    window.addEventListener('drop', (event) => {
      if (!carries(event)) return;
      event.preventDefault();
      mark(false);
      this.offer([...event.dataTransfer.files]);
    });
    window.addEventListener('paste', (event) => {
      const files = [...(event.clipboardData?.files ?? [])];
      // Yazı işlemcileri metnin yanına resmini de koyar; o zaman metin yapıştırılır.
      if (!files.length || event.clipboardData.types.includes('text/plain')) return;
      event.preventDefault();
      this.offer(files);
    });
  }

  async offer(files) {
    const chat = this.target();
    if (!chat || !files.length || document.querySelector('dialog[open]')) return;
    const title = 'Fotoğraf gönder';
    const close = () => el('div', { className: 'actions' }, el('button', { textContent: 'Kapat', on: { click: () => this.host.closeSheet() } }));
    const waiting = el('p', { className: 'quiet', textContent: 'Fotoğraf hazırlanıyor…' });
    this.host.sheet(title, waiting, close());
    let blob;
    try {
      blob = await shrinkPhoto(files.find((f) => PHOTO_TYPES.includes(f.type)) ?? files[0]);
    } catch (e) {
      if (waiting.isConnected) waiting.replaceWith(el('p', { className: 'error', role: 'alert', textContent: message(e) }));
      return;
    }
    // Hazırlanırken pencere kapatıldıysa vazgeçilmiştir.
    if (!waiting.isConnected || !document.querySelector('#sheet[open]')) return;
    const url = URL.createObjectURL(blob);
    const error = el('p', { className: 'error', role: 'alert' });
    const go = el('button', { className: 'primary', textContent: 'Gönder', on: { click: async () => {
      go.disabled = true;
      error.textContent = '';
      try {
        const id = await this.host.call('addPhoto', { conversationId: chat.id, data: await toBase64(blob) });
        this.host.closeSheet();
        this.send(chat, id);
      } catch (e) {
        error.textContent = message(e);
        go.disabled = false;
      }
    } } });
    const buttons = close();
    buttons.append(go);
    const note = files.length > 1 ? `${chat.title} · Fotoğraflar birer birer gönderilir; bu ilki.` : chat.title;
    this.host.sheet(title, el('img', { className: 'photo-preview', src: url, alt: 'Göndereceğin fotoğraf' }),
      el('p', { className: 'quiet', textContent: note }), error, buttons);
    document.getElementById('sheet').addEventListener('close', () => URL.revokeObjectURL(url), { once: true });
    go.focus();
  }

  /** Düğüm yeniden çizimlerde aynı kalır: fotoğraf her haberde baştan açılmaz. */
  node(m, name) {
    let node = this.shown.get(m.id);
    if (!node) {
      const { width, height } = m.photo;
      const scale = Math.min(1, 320 / width, 320 / height);
      node = el('button', { type: 'button', className: 'chat-photo', on: { click: () => this.open(node) } });
      node.style.width = `${Math.max(72, Math.round(width * scale))}px`;
      node.style.aspectRatio = `${width} / ${height}`;
      node.dataset.id = m.id;
      this.shown.set(m.id, node);
      this.watcher.observe(node);
    }
    node.dataset.name = m.mine ? 'Gönderdiğin fotoğraf' : `${name} gönderdi, fotoğraf`;
    if (!node.dataset.state) this.label(node, '');
    else if (node.dataset.state === 'ready') node.ariaLabel = `${node.dataset.name}. Büyüt`;
    return node;
  }

  label(node, text) {
    node.replaceChildren(el('span', { textContent: text || 'Fotoğraf yükleniyor…' }));
    node.ariaLabel = `${node.dataset.name}. ${text || 'Yükleniyor'}`;
  }

  async load(node) {
    node.dataset.state = 'loading';
    this.label(node, '');
    try {
      const text = atob(await this.host.call('photo', { id: node.dataset.id }));
      const url = URL.createObjectURL(new Blob([Uint8Array.from(text, (c) => c.charCodeAt(0))], { type: 'image/jpeg' }));
      if (this.shown.get(node.dataset.id) !== node) return URL.revokeObjectURL(url);
      node.dataset.url = url;
      const img = await loadImage(url);
      img.alt = '';
      img.draggable = false;
      node.replaceChildren(img);
      node.dataset.state = 'ready';
      node.ariaLabel = `${node.dataset.name}. Büyüt`;
    } catch (e) {
      const gone = e?.code === 'gone' || Boolean(node.dataset.url);
      node.dataset.state = gone ? 'gone' : 'failed';
      node.disabled = gone;
      this.label(node, gone ? 'Fotoğraf artık açılamıyor.' : 'Fotoğraf inmedi. Yeniden dene');
    }
  }

  open(node) {
    if (node.dataset.state === 'failed') return this.load(node);
    if (node.dataset.state !== 'ready') return;
    this.big.src = node.dataset.url;
    this.big.alt = node.dataset.name;
    this.viewer.showModal();
  }

  /** Ekranda kalmayan fotoğrafların belleğini bırakır. */
  keep(messages) {
    const ids = new Set(messages.map((m) => m.id));
    for (const [id, node] of this.shown) {
      if (ids.has(id)) continue;
      this.watcher.unobserve(node);
      if (node.dataset.url) URL.revokeObjectURL(node.dataset.url);
      this.shown.delete(id);
    }
  }
}
