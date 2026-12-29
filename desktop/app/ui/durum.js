'use strict';

/** Sohbetin iki yönlü "yazıyor" haberi. */
class TypingState {
  // Karşı taraf koparsa "durdu" haberi hiç gelmez; süren yazma ise arada yenilenir.
  static LASTS = 30000;
  static REPEATS = 10000;
  static PAUSE = 2500;
  #theirs = new Map();
  #sent = null;

  constructor(call, onchange) {
    this.call = call;
    this.onchange = onchange;
  }

  /** Taslak değişince çağrılır. */
  typed(conversationId, text) {
    clearTimeout(this.pause);
    if (!text.trim()) return this.stop();
    if (this.#sent?.id !== conversationId) this.stop();
    if (!this.#sent || Date.now() - this.#sent.at > TypingState.REPEATS) this.#tell(conversationId, true);
    this.pause = setTimeout(() => this.stop(), TypingState.PAUSE);
  }

  stop() {
    clearTimeout(this.pause);
    if (this.#sent) this.#tell(this.#sent.id, false);
  }

  #tell(id, typing) {
    this.#sent = typing ? { id, at: Date.now() } : null;
    this.call('typing', { conversationId: id, typing }).catch(() => {});
  }

  heard({ conversationId, userId, typing }) {
    const key = `${conversationId} ${userId}`;
    clearTimeout(this.#theirs.get(key)?.timer);
    this.#theirs.delete(key);
    if (typing) {
      const timer = setTimeout(() => { this.#theirs.delete(key); this.onchange(); }, TypingState.LASTS);
      this.#theirs.set(key, { conversationId, userId, timer });
    }
    this.onchange();
  }

  forget() {
    for (const { timer } of this.#theirs.values()) clearTimeout(timer);
    this.#theirs.clear();
    this.onchange();
  }

  /** O sohbette şu anda yazanlar. */
  in(conversationId) {
    return [...this.#theirs.values()].filter((t) => t.conversationId === conversationId).map((t) => t.userId);
  }
}

/** "şimdi", "5 dk önce", "2 saat önce", "Dün 14:32", "12 Mar 09:21" */
function ago(ms) {
  const date = new Date(ms), minutes = Math.floor((Date.now() - ms) / 60000);
  if (minutes < 1) return 'şimdi';
  if (minutes < 60) return `${minutes} dk önce`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)} saat önce`;
  const clock = date.toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' });
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(ms).setHours(0, 0, 0, 0)) / 864e5);
  return days === 1 ? `Dün ${clock}` : `${date.toLocaleDateString('tr-TR', { day: 'numeric', month: 'short' })} ${clock}`;
}

/** Son görülmesini paylaşmayan kişi için hiçbir şey yazılmaz. */
const presence = (friend) => friend?.isOnline ? 'çevrimiçi' : friend?.lastSeenAtMs ? `son görülme: ${ago(friend.lastSeenAtMs)}` : '';

const THEMES = { system: 'Sistem', light: 'Açık', dark: 'Koyu' };
const savedTheme = () => localStorage.getItem('tema') ?? 'system';
const applyTheme = () => paintTheme({ light: false, dark: true }[savedTheme()] ?? null);

function themePicker() {
  const buttons = Object.entries(THEMES).map(([theme, label]) => el('button', {
    type: 'button', textContent: label, ariaPressed: String(savedTheme() === theme),
    on: { click: (event) => {
      localStorage.setItem('tema', theme);
      applyTheme();
      for (const b of buttons) b.ariaPressed = String(b === event.currentTarget);
    } },
  }));
  return el('div', { className: 'themes', role: 'group', ariaLabel: 'Görünüm' }, ...buttons);
}

/** QR her temada beyaz zeminde siyahtır; yoksa telefonlar okuyamaz. */
function qrPicture(rows) {
  const quiet = 4, side = rows.length + 2 * quiet, scale = Math.max(4, Math.floor(280 / side));
  const canvas = el('canvas', { className: 'qr', width: side * scale, height: side * scale });
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Arkadaşlık QR kodu');
  const paint = canvas.getContext('2d', { willReadFrequently: true });
  paint.fillStyle = '#fff';
  paint.fillRect(0, 0, canvas.width, canvas.height);
  paint.fillStyle = '#000';
  rows.forEach((row, y) => [...row].forEach((cell, x) => {
    if (cell === '1') paint.fillRect((x + quiet) * scale, (y + quiet) * scale, scale, scale);
  }));
  return canvas;
}

applyTheme();
