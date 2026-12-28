// Paketlenmiş uygulamayı iki kullanıcıyla açar, şifreli sunucuya bağlar ve birbirini aratır.
// Yalnızca CI içindir; desktop/e2e.sh --paket <AppRun> çağırır.
import { spawn } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import tls from 'node:tls';

const [app, out] = process.argv.slice(2).map((p) => path.resolve(p));
const { MIMIR_TEST_URL, MIMIR_TEST_PASSWORD, XDG_RUNTIME_DIR } = process.env;
const PORT = 5443;
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
mkdirSync(out, { recursive: true });

async function until(what, check, seconds = 40) {
  let last;
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(300)) {
    try { if (await check()) return console.log(`tamam: ${what}`); } catch (e) { last = e; }
  }
  throw new Error(`olmadı: ${what}${last ? ` (${last.message})` : ''}`);
}

// ───── Şifreli kapı ─────

const inner = Number(new URL(MIMIR_TEST_URL).port);
const open = new Set();
const gate = tls.createServer({ cert: readFileSync(`${out}/sunucu.pem`), key: readFileSync(`${out}/sunucu.key`) }, (outside) => {
  const inside = net.connect(inner, '127.0.0.1');
  open.add(outside).add(inside);
  for (const [a, b] of [[outside, inside], [inside, outside]]) {
    a.pipe(b);
    a.on('error', () => b.destroy());
    a.on('close', () => { open.delete(a); b.destroy(); });
  }
});
const listen = () => new Promise((done, fail) => gate.once('error', fail).listen(PORT, 'localhost', done));

// ───── Pencere ─────

class Window {
  constructor(name, port) {
    const home = `${out}/${name}`;
    mkdirSync(`${home}/run`, { recursive: true, mode: 0o700 });
    Object.assign(this, { name, home, base: `http://127.0.0.1:${port}`, log: '' });
    this.driver = spawn('/usr/bin/dbus-run-session', ['--', 'bash', '-c',
      `echo | gnome-keyring-daemon --unlock --components=secrets >/dev/null && exec WebKitWebDriver --host=127.0.0.1 --port=${port}`], {
      detached: true,
      env: { ...process.env, HOME: home, XDG_DATA_HOME: `${home}/data`, XDG_CONFIG_HOME: `${home}/config`, XDG_CACHE_HOME: `${home}/cache`,
        XDG_RUNTIME_DIR: `${home}/run`, PULSE_SERVER: `unix:${XDG_RUNTIME_DIR}/pulse/native`,
        MIMIR_SERVER: `https://localhost:${PORT}/`, MIMIR_TEST_ROOT: `${out}/kok.pem`, TAURI_WEBVIEW_AUTOMATION: 'true', RUST_BACKTRACE: '1' },
    });
    for (const stream of [this.driver.stdout, this.driver.stderr]) stream.on('data', (text) => { this.log += text; appendFileSync(`${out}/${name}.log`, text); });
  }

  async send(method, where, body) {
    const reply = await fetch(this.base + where, { method, body: body && JSON.stringify(body), signal: AbortSignal.timeout(60000) });
    const { value } = await reply.json();
    if (!reply.ok) throw new Error(`${this.name}: ${value?.error} ${value?.message}`);
    return value;
  }

  async start() {
    await until(`${this.name}: sürücü hazır`, () => this.send('GET', '/status'));
    const { sessionId } = await this.send('POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: app, args: [] } } } });
    this.at = `/session/${sessionId}`;
  }

  js(script, ...args) { return this.send('POST', `${this.at}/execute/sync`, { script, args }); }

  /** Kullanıcının göremediği düğmeye basılamaz. */
  click(selector, text = '') {
    return this.js(`const [node] = [...document.querySelectorAll(arguments[0])].filter((n) => n.checkVisibility() && !n.disabled && n.textContent.includes(arguments[1]));
      node?.click(); return Boolean(node);`, selector, text);
  }

  text(selector) { return this.js('return document.querySelector(arguments[0]).textContent', selector); }
  shows(selector) { return this.js('return Boolean(document.querySelector(arguments[0])?.checkVisibility())', selector); }

  invoke(command, args) {
    return this.send('POST', `${this.at}/execute/async`, {
      script: 'const done = arguments[2]; window.__TAURI__.core.invoke(arguments[0], arguments[1]).then(done, (e) => done({ failed: JSON.stringify(e) }))', args: [command, args] });
  }

  async login() {
    await until(`${this.name}: giriş ekranı`, () => this.shows('#login-form'));
    await this.js(`document.getElementById('login-user').value = arguments[0]; document.getElementById('login-pass').value = arguments[1];`, this.name, MIMIR_TEST_PASSWORD);
    await this.click('#login-go');
    await until(`${this.name}: giriş yaptı`, () => this.shows('#app'));
  }

  online() {
    return until(`${this.name}: anlık bağlantı açık`, async () => await this.invoke('call', { command: 'online', args: {} }) === true && await this.text('#net') === '');
  }

  talking(other) {
    return until(`${this.name}: ${other} ile ses bağlandı`, async () => {
      const state = await this.invoke('voice', { command: 'state', args: {} });
      this.seen = state;
      return state?.status === 'on' && state.peers.length === 1 && state.peers[0].status === 'connected';
    }, 60);
  }

  hears(other) {
    return until(`${this.name}: ${other} duyuluyor`, async () => {
      this.seen = await this.invoke('voice', { command: 'state', args: {} });
      return this.seen.peers[0].speaking;
    });
  }

  async stop() {
    if (this.at) {
      await this.send('GET', `${this.at}/screenshot`).then((png) => writeFileSync(`${out}/${this.name}.png`, png, 'base64')).catch(() => {});
      await this.send('DELETE', this.at).catch(() => {});
    }
    try { process.kill(-this.driver.pid); } catch { /* zaten kapanmış */ }
  }
}

const ayse = new Window('ayse', 4501), burak = new Window('burak', 4502);
const both = [ayse, burak];
const each = (work) => Promise.all(both.map((w) => work(w)));
let failed = null;
try {
  await listen();
  await each((w) => w.start());
  await each((w) => w.login());
  await each((w) => w.online());

  await until('ayse: sohbeti açtı', () => ayse.click('#list .friend', 'burak'));
  await until('ayse: arıyor', () => ayse.click('#call-slot button.primary'));
  await until('burak: telefon çaldı, açtı', () => burak.click('dialog.ring[open] button.primary'));
  await Promise.all([ayse.talking('burak'), burak.talking('ayse')]);
  await Promise.all([ayse.hears('burak'), burak.hears('ayse')]);
  await until('ayse: kapattı', () => ayse.click('#call-slot button.danger'));
  await until('burak: arama bitti', async () => (await burak.invoke('voice', { command: 'state', args: {} }))?.status !== 'on');

  gate.close();
  for (const socket of open) socket.destroy();
  await each((w) => until(`${w.name}: kopunca ekranda yazdı`, async () => (await w.text('#net')).startsWith('Bağlantı yok')));
  await listen();
  await each((w) => w.online());
} catch (e) {
  failed = e;
}
for (const w of both) if (/panicked at/.test(w.log)) failed ??= new Error(`${w.name}: uygulamanın içinde bir iş çöktü`);
await each((w) => w.stop());
gate.close();
for (const socket of open) socket.destroy();
if (failed) {
  for (const w of both) console.error(`── ${w.name}\n${w.log.slice(-4000)}\narama: ${JSON.stringify(w.seen)}`);
  console.error(failed.message);
}
process.exit(failed ? 1 : 0);
