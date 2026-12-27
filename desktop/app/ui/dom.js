'use strict';

/** Zamanı gelmiş iş sayısı Planlama sekmesinde yazar. */
function dueBadge(tab, count) {
  tab.querySelector('.count')?.remove();
  if (count) tab.append(el('b', { className: 'count', textContent: count, title: `${count} işin zamanı geldi` }));
}

// Bütün metin textContent ile yazılır; karşı taraftan gelen hiçbir şey HTML olarak yorumlanmaz.
function el(tag, props = {}, ...children) {
  const { on, ...rest } = props;
  const node = Object.assign(document.createElement(tag), rest);
  for (const [name, handler] of Object.entries(on ?? {})) node.addEventListener(name, handler);
  node.append(...children.filter((c) => c != null));
  return node;
}

// Simgeler Mimir'in hikâyesinden: bilgelik kuyusu, Odin'in kuyuya bıraktığı göz, kuzgunları, Gjallarhorn…
const ICONS = {
  kuyu: 'M12 2.5c2 2.6 3 4 3 5.3a3 3 0 0 1-6 0c0-1.3 1-2.7 3-5.3zM4 14.5a8 2.8 0 0 1 16 0a8 2.8 0 0 1-16 0zM4 14.5v4c0 1.6 3.6 2.8 8 2.8s8-1.2 8-2.8v-4M9 17.2v4M15 17.2v4',
  goz: 'M2 13s3.6-5.5 10-5.5S22 13 22 13s-3.6 5.5-10 5.5S2 13 2 13zM9 13a3 3 0 0 1 6 0a3 3 0 0 1-6 0zM12 2.5v2M5.6 4.4l1.1 1.7M18.4 4.4l-1.1 1.7',
  kuzgun: 'M2.5 8.5L7 6.6C8 4.6 9.8 3.9 11.6 4.4c2.6.7 3.2 3 4.3 5.1l5.6 8.7-5.4-1.4c-5 1.2-8.6-1.6-8.6-6V9zM10.4 7.6v.1M11 10.5c.6 2.6 2.3 4.2 5 5M11 17.1v3.6M14 17.2v3.5',
  boynuz: 'M3.5 4.5h7.5c0 6 3 10.5 10 14.5C11 20.5 3.5 14.5 3.5 4.5zM3.9 8.5h7.5M6 14.2l6.6-2.4',
  gemi: 'M3 15c2 3.6 5 5 9 5s7-1.4 9-5zM3 15c-.6-3 .1-5 2.2-6.5M21 15c.6-3-.1-5-2.2-6.5M12 15V3.5M7.5 5h9v6.5h-9z',
  ates: 'M12 2.5c.8 4 6 6 6 11.7a6 6 0 0 1-12 0c0-2.5 1.2-4.2 2.5-5.2.3 1.8 1 2.7 2 3.2C10 8.5 10.5 5 12 2.5z',
  cekic: 'M5 4h14v6l-2.5 2h-9L5 10zM10.5 12h3v6.5h-3zM10.5 20.2a1.5 1.5 0 0 1 3 0a1.5 1.5 0 0 1-3 0z',
};

function icon(name) {
  // Resmi sunmayan bir kabukta (eski telefon sürümü) çizgi simge yerini tutar.
  return el('img', { className: `icon-${name} glyph`, src: `odul/${name}.webp`, alt: '', draggable: false, decoding: 'sync',
    on: { error: (e) => e.target.replaceWith(drawn(name, ICONS[name])) } });
}

function drawn(name, line) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('class', `icon-${name} glyph`);
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', line);
  svg.append(path);
  return svg;
}

const MIC = 'M9 5.5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0zM5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3.5M8.5 21.5h7';

/** Aramadaki mikrofon düğmesi: kapalıyken üstü çizili ve uyarı renginde. */
function micButton(call) {
  const label = call.muted ? 'Mikrofonu aç' : 'Mikrofonu kapat';
  return el('button', { className: call.muted ? 'mic off' : 'mic', ariaPressed: String(call.muted), on: { click: () => call.toggleMute() } },
    drawn('mikrofon', call.muted ? `${MIC}M4 3l16 18` : MIC), label);
}

/** Kişinin aramadaki mikrofonu; durumu yanında yazmadığı için adını kendi taşır. */
function micMark(muted) {
  const svg = drawn('mikrofon', muted ? `${MIC}M4 3l16 18` : MIC);
  svg.removeAttribute('aria-hidden');
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', muted ? 'sessizde' : 'aramada');
  return svg;
}

/** Uygulamada seçilen tema sisteminkinden farklı olabilir; `null` sisteme uyar. */
function paintTheme(dark) {
  const root = document.documentElement;
  root.style.colorScheme = dark === null ? '' : dark ? 'dark' : 'light';
  for (const sheet of document.styleSheets)
    for (const rule of sheet.cssRules)
      if (rule instanceof CSSMediaRule && (rule.themed ??= rule.conditionText.includes('prefers-color-scheme') && rule.conditionText))
        rule.media.mediaText = dark === null ? rule.themed : dark ? 'all' : 'not all';
  root.dispatchEvent(new Event('themechange'));
}

/** Aynı düğüm yerinde kalır; yeniden eklenseydi klavye odağı kaybolurdu. */
function mount(slot, node) {
  if (slot.firstChild !== node || slot.childNodes.length > 1) slot.replaceChildren(node);
}

const message = (e) => e?.message ?? String(e);

/** Üç nota, iki kez: odak sesi yükselir, mola sesi alçalır. */
async function chimes(host, focus) {
  // Linux paketindeki pencere motoru ses çalamaz; orada sesi uygulamanın kendisi çalar.
  if (await host.chime?.(focus).catch(() => false)) return;
  try {
    const audio = chimes.audio ??= new AudioContext();
    audio.resume();
    const notes = focus ? [523, 659, 784] : [784, 659, 523];
    [...notes, ...notes].forEach((hz, i) => {
      const tone = audio.createOscillator(), gain = audio.createGain(), at = audio.currentTime + i * 0.2 + (i > 2 ? 0.4 : 0);
      tone.frequency.value = hz;
      gain.gain.setValueAtTime(0.25, at);
      gain.gain.exponentialRampToValueAtTime(0.001, at + 0.5);
      tone.connect(gain).connect(audio.destination);
      tone.start(at);
      tone.stop(at + 0.5);
    });
  } catch { /* Ses çalınamazsa ekran ve bildirim yeter. */ }
}
