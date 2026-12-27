import * as THREE from './three/three.module.min.js';
import { ease, mix, read } from './tur-sahne.js';
import { CHAPTERS } from './hikaye-bolumler.js';

/* Mimir'in Hikâyesi'nin sahnesi. Olaylar yalnızca hikâye saatinden hesaplanır; adım atlamak kareyi bozmaz. */

const files = new Map();
const REST = 3, BACK = 2.6, BLEND = 2.4, VEIL = 0.55;
const clamp = THREE.MathUtils.clamp;

function load(name) {
  if (!files.has(name)) {
    files.set(name, fetch(new URL(`odul/${name}.glb`, import.meta.url)).then((r) => { if (!r.ok) throw new Error(`${name}: ${r.status}`); return r.arrayBuffer(); })
      .catch((e) => { files.delete(name); throw e; }));
  }
  return files.get(name);
}

export class StoryScene {
  #gone = false;
  #chapter = null;
  #mine = null;
  #aim = null;
  #hold = 0;
  #idle = 0;
  #weight = 0;
  #release = 0;
  #sway = new THREE.Vector2();
  #lean = new THREE.Vector2();
  #slow = 0;
  #frame = 0;
  #homing = false;
  #places = [];
  #place = null;
  #ray = new THREE.Raycaster();

  /** calm: kamera kendiliğinden oynamaz. onLost: WebGL bağlamı gitti. */
  constructor(canvas, { calm, onLost }) {
    this.canvas = canvas;
    this.calm = calm;
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, failIfMajorPerformanceCaveat: true, powerPreference: 'high-performance' });
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.15;
    this.renderer.shadowMap.enabled = true;
    this.ratio = Math.min(1.75, devicePixelRatio);
    this.camera = new THREE.PerspectiveCamera(40, 1, 0.05, 200);
    canvas.addEventListener('webglcontextlost', () => { if (!this.#gone) onLost?.(); }, { once: true });
    this.resized = new ResizeObserver(() => this.#fit());
    this.resized.observe(canvas);
  }

  /** Bölümün dosyaları ancak bölüm açılınca iner; bir öncekinin belleği hemen bırakılır. */
  async show(id) {
    const chapter = CHAPTERS[id], parts = {};
    const wanted = this.wanted = Symbol(id);
    const data = await Promise.all(chapter.models.map(load));
    if (this.#gone || this.wanted !== wanted) return false;
    this.#clear();
    chapter.models.forEach((name, i) => { parts[name.replace(/^(hikaye|tur)-/, '')] = read(data[i]); });
    this.place();
    this.#chapter = { limits: { near: 1.2, far: 8, low: -0.1, high: 1.35 }, ...chapter.build(this, parts) };
    this.#free();
    this.#frame = 0;
    // Bütün yerlerin gölgelendiricileri baştan derlenir; kesmede kare takılmaz.
    for (const place of this.#places) this.renderer.compile(place.scene, this.camera);
    this.#enter(this.#places[0]);
    return true;
  }

  /** Bölümün bir yeri: kendi sahnesi, ışığı ve katıları olur. steps verilmezse bölümün tamamıdır. */
  place(steps = [0, 1, 2, 3, 4, 5]) {
    if (steps.length < 6 && this.#places[0]?.empty) this.#places = [];
    const place = { steps, empty: steps.length === 6, scene: new THREE.Scene(), view: { fov: 40, wide: 1, rise: 0.1 }, solids: [], grounds: [] };
    this.#places.push(place);
    this.#enter(place);
    return place;
  }

  #enter(place) {
    this.#place = place;
    ({ scene: this.scene, view: this.view, solids: this.solids, grounds: this.grounds } = place);
    this.#fit();
  }

  #placeOf(step) { return this.#places.find((p) => p.steps.includes(step)); }

  /** Sonraki bölümün dosyaları beklemeden önceden iner. */
  static warm(id) { return Promise.all(CHAPTERS[id].models.map(load)).catch(() => {}); }

  get spots() { return this.#chapter?.spots ?? {}; }
  get controlled() { return this.#weight > 0.02; }

  /** story: { step, at, starts, lengths, running }; now: hiç durmayan saat; dt: son kareden beri. */
  draw(story, now, dt) {
    if (!this.#chapter) return;
    // Zorlanan telefonda önce çözünürlük, sonra canlı gölge düşer.
    this.#slow = this.#slow * 0.92 + Math.min(dt, 0.1) * 80;
    if (this.#slow > 30 && this.ratio > 1) { this.ratio = 1; this.#slow = 0; this.#fit(); } else if (this.#slow > 34) this.renderer.shadowMap.autoUpdate = false;
    // Gölge haritası ilk karede kurulmazsa ışıklı yüzeylerin hiçbiri çizilmez; sonra üç karede bir yeter.
    if (!this.renderer.shadowMap.autoUpdate && !(this.#frame++ % 3)) this.renderer.shadowMap.needsUpdate = true;
    const place = this.#placeOf(story.step);
    this.step = story.step;
    if (place !== this.#place) {
      this.#enter(place);
      this.#free();
      this.#frame = 1;
      this.renderer.shadowMap.needsUpdate = true;
      if (!this.calm) this.canvas.animate([{ opacity: 0 }, { opacity: 1 }], VEIL * 1000);
    } else if (!this.calm && story.running) {
      // Başka bir yere geçmeden önce görüntü kararır.
      const next = this.#placeOf(story.step + 1), left = story.lengths[story.step] - story.at;
      if (next && next !== place && left < VEIL && left > 0) this.canvas.animate([{ opacity: left / VEIL }, { opacity: left / VEIL }], 80);
    }
    const time = this.time = story.starts[story.step] + story.at;
    const since = (step) => time - story.starts[step];
    this.#chapter.pose(since, this.calm ? 40 : now, story);
    this.#move(story, time, dt);
    this.renderer.render(this.scene, this.camera);
  }

  // ───── Kamera ─────

  #storyView(story, time) {
    const { shots } = this.#chapter;
    const at = (step) => {
      const [from, to = from] = shots[step], x = clamp((time - story.starts[step]) / story.lengths[step], 0, 1.15);
      const go = this.calm ? 1 : x * x * (3 - 2 * Math.min(1, x)) * 0.5 + Math.min(1, x) * 0.5;
      return from.map((v, i) => mix(v, to[i], go));
    };
    const here = at(story.step), blend = this.calm ? 1 : ease(story.at, 0, BLEND);
    if (blend >= 1 || !story.step || this.#placeOf(story.step - 1) !== this.#place) return here;
    const last = at(story.step - 1);
    return here.map((v, i) => mix(last[i], v, blend));
  }

  #move(story, time, dt) {
    const tale = this.#storyView(story, time);
    const { near, far, low, high } = this.#chapter.limits;
    if (this.#mine) {
      this.#aim[4] = clamp(this.#aim[4], low, high);
      this.#aim[5] = clamp(this.#aim[5], near, far);
      // Sur önünde kamera yalnızca ön yayda döner; duvarın arkasında görülecek sahne yok.
      if (this.view.turn) this.#aim[3] = clamp(this.#aim[3], -this.view.turn, this.view.turn);
      const chase = 1 - Math.exp(-dt * 11);
      this.#mine = this.#mine.map((v, i) => mix(v, this.#aim[i], chase));
      // Durdurulmuşken kamera gezende kalır; yalnızca sıfırlama düğmesi geri getirir.
      if (this.#hold || !this.#homing && (this.pinned || !story.running)) {
        this.#idle = 0;
        this.#release = 0;
        this.#weight = 1;
      } else if ((this.#idle += dt) > REST && !this.calm) {
        if (!this.#release) {
          // Kısa yoldan dönsün; turlayıp geri gelmesin.
          const turn = 2 * Math.PI * Math.round((this.#mine[3] - tale[3]) / (2 * Math.PI));
          this.#mine[3] -= turn;
          this.#aim[3] -= turn;
        }
        this.#release += dt;
        this.#weight = 1 - ease(this.#release, 0, BACK);
        if (this.#weight <= 0) this.#free();
      }
    }
    const view = this.#mine ? tale.map((v, i) => mix(v, this.#mine[i], this.#weight)) : tale;
    this.shown = view.slice();
    this.#sway.lerp(this.#lean, 1 - Math.exp(-dt * 3));
    const drift = this.calm ? 0 : 1;
    this.#look(view[0], view[1], view[2], view[3] + this.#sway.x * 0.05 * drift, clamp(view[4] + this.#sway.y * 0.03 * drift, low - 0.05, high + 0.02), view[5]);
  }

  #look(x, y, z, yaw, up, far) {
    const { camera } = this, eye = camera.position;
    eye.set(x + Math.sin(yaw) * Math.cos(up) * far, y + Math.sin(up) * far, z + Math.cos(yaw) * Math.cos(up) * far);
    // Kamera taşın, heykelin ya da toprağın içine giremez; en yakın yüzeye itilir.
    for (const { at, r, tall = 0 } of this.solids) {
      const py = clamp(eye.y, at[1], at[1] + tall), dx = eye.x - at[0], dy = eye.y - py, dz = eye.z - at[2], d = Math.hypot(dx, dy, dz);
      if (d < r) {
        const k = d > 1e-4 ? r / d : 0;
        eye.set(at[0] + (k ? dx * k : r), py + dy * k, at[2] + dz * k);
      }
    }
    const floor = this.floor(eye.x, eye.z);
    if (floor != null) eye.y = Math.max(eye.y, floor + 0.28);
    camera.lookAt(x, y, z);
  }

  /** Verilen noktadaki toprağın yüksekliği. */
  floor(x, z) {
    if (!this.grounds.length) return null;
    for (const ground of this.grounds) ground.updateWorldMatrix(true, false);
    this.#ray.set(new THREE.Vector3(x, 12, z), new THREE.Vector3(0, -1, 0));
    return this.#ray.intersectObjects(this.grounds, false)[0]?.point.y ?? null;
  }

  #take() {
    this.#homing = false;
    if (this.#mine) {
      this.#mine = this.shown.slice();
      this.#aim = this.#release ? this.#mine.slice() : this.#aim;
    } else {
      this.#mine = this.shown?.slice() ?? null;
      this.#aim = this.#mine?.slice() ?? null;
    }
    this.#weight = 1;
    this.#idle = this.#release = 0;
    return !!this.#aim;
  }

  #free() { this.#homing = false; this.#mine = this.#aim = null; this.#weight = this.#idle = this.#release = 0; }

  grab() { this.#hold += this.#take() ? 1 : 0; }
  letGo() { this.#hold = Math.max(0, this.#hold - 1); }

  turn(dx, dy) {
    if (!this.#take()) return;
    this.#aim[3] -= dx;
    this.#aim[4] += dy;
  }

  zoom(times) {
    if (!this.#take()) return;
    this.#aim[5] *= times;
  }

  /** Kamerayı bir nesneye çevirir; bilgi kartı açık kaldıkça orada durur. */
  focus(name) {
    const spot = this.spots[name];
    if (!spot || !(spot.steps?.includes(this.step) ?? true) || !this.#take()) return;
    const [x, y, z] = this.#where(spot);
    this.#aim = [x, y, z, spot.yaw ?? this.#aim[3], spot.up ?? clamp(this.#aim[4], 0.1, 0.6), spot.far ?? 2.6];
    const turn = 2 * Math.PI * Math.round((this.#mine[3] - this.#aim[3]) / (2 * Math.PI));
    this.#aim[3] += turn;
  }

  /** Hikâyenin kamerasına beklemeden döner. */
  reset() {
    this.pinned = false;
    if (!this.#mine) return;
    if (this.calm) return this.#free();
    this.#homing = true;
    this.#idle = REST;
  }

  lean(x, y) { this.#lean.set(x, y); }

  #where({ at, on }) {
    if (!on) return at;
    return on.localToWorld(new THREE.Vector3(...at)).toArray();
  }

  /** Nesnelerin ekrandaki yeri; düğmeler bunların üstüne konur. */
  project() {
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
    return Object.entries(this.spots).map(([name, spot]) => {
      const p = new THREE.Vector3(...this.#where(spot)), away = p.distanceTo(this.camera.position);
      p.project(this.camera);
      const here = spot.steps?.includes(this.step) ?? true;
      return { name, here, x: (p.x + 1) / 2 * w, y: (1 - p.y) / 2 * h, away, seen: p.z < 1 && Math.abs(p.x) < 0.97 && Math.abs(p.y) < 0.97 && here };
    });
  }

  #fit() {
    const width = this.canvas.clientWidth, height = this.canvas.clientHeight;
    if (!width || !height || !this.view) return;
    const { camera, view } = this;
    this.renderer.setPixelRatio(this.ratio);
    this.renderer.setSize(width, height, false);
    camera.aspect = width / height;
    const half = Math.tan(view.fov * Math.PI / 360) * Math.max(1, view.wide / camera.aspect);
    camera.fov = Math.atan(half) * 360 / Math.PI;
    camera.setViewOffset(width, height, 0, height * (width < 700 ? view.rise + 0.06 : view.rise), width, height);
    this.dirty = true;
  }

  #clear() {
    for (const { scene } of this.#places) {
      scene.traverse((node) => {
        node.geometry?.dispose();
        node.material?.dispose();
        node.shadow?.dispose?.();
        node.skeleton?.dispose();
      });
    }
    this.#places = [];
    this.renderer.renderLists.dispose();
    this.scene = this.#chapter = this.#place = null;
  }

  dispose() {
    if (this.#gone) return;
    this.#gone = true;
    this.resized.disconnect();
    this.#clear();
    files.clear();
    this.renderer.dispose();
    this.renderer.forceContextLoss();
  }
}
