import * as THREE from './three/three.module.min.js';
import { GLTFLoader } from './three/addons/loaders/GLTFLoader.js';

/* Odanın 3B ödülleri. Tek WebGL bağlamı vardır; her görünüm kendi 2B tuvaline kopyalanır. */

const METALS = [0xe0ab3a, 0xc3ccd6, 0xb9723f];
// Açık temada madenin kendi rengi açık taşın üstünde okunmaz.
const INKS = [0x7a4f00, 0x46525f, 0x7a3d14];
const STEPS = [{ x: 0, height: 0.95, size: 0.8 }, { x: -1.9, height: 0.58, size: 0.68 }, { x: 1.9, height: 0.36, size: 0.62 }];
const PRIZES = ['goz', 'kuzgun', 'boynuz'];
const CHEERS = ['ates', 'cekic', 'gemi', 'kuyu'];
// Oda saatlerce açık kalır; kimse dokunmuyorsa ödüller yerine oturur ve çizim durur.
const RESTLESS_MS = 20000;

const system = matchMedia('(prefers-color-scheme: dark)');
// Uygulamada seçilen tema sisteminkini ezer.
const isDark = () => (document.documentElement.style.colorScheme || (system.matches ? 'dark' : 'light')) === 'dark';
const still = matchMedia('(prefers-reduced-motion: reduce)');

export class Stage {
  #views = new Set();
  #models = new Map();
  #leaving = new AbortController();
  #frame = 0;
  #last = 0;
  #awakeUntil = 0;

  /** WebGL yoksa ya da yalnızca yazılımla çiziliyorsa hata verir; oda WebP resimlerle kalır. */
  constructor(room, onLost) {
    const canvas = document.createElement('canvas');
    this.renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true, failIfMajorPerformanceCaveat: true });
    this.renderer.toneMapping = THREE.NeutralToneMapping;
    this.renderer.setPixelRatio(1);
    this.renderer.setSize(1, 1, false);
    this.light = lightRoom(this.renderer);
    const signal = this.#leaving.signal;
    canvas.addEventListener('webglcontextlost', onLost, { signal });
    for (const type of ['pointermove', 'pointerdown', 'keydown']) room.addEventListener(type, () => this.wake(), { signal, passive: true });
    const repaint = () => { this.#paint(); this.wake(); };
    for (const query of [system, still]) query.addEventListener('change', repaint, { signal });
    document.documentElement.addEventListener('themechange', repaint, { signal });
    this.seen = new IntersectionObserver((entries) => {
      for (const e of entries) for (const view of this.#views) if (view.canvas === e.target) view.visible = e.isIntersecting;
      this.wake();
    });
    this.resized = new ResizeObserver(() => { for (const view of this.#views) view.stale = true; this.#run(); });
  }

  async load(podium, champion) {
    await Promise.all(PRIZES.map((name) => this.#load(name)));
    if (this.#leaving.signal.aborted) return;
    this.podium = this.#add(new Podium(podium, this.light.texture, PRIZES.map((name) => this.#models.get(name))));
    this.#add(new Trophy(champion, this.light.texture, this.#models.get('goz')));
    this.#paint();
    this.wake();
    // Tezahürat modeli yüklenemezse o tezahürat resim olarak uçar.
    for (const name of CHEERS) this.#load(name).catch(() => {});
  }

  /** Uçan tezahüratı 3B çizer; model hazır değilse false döner ve resim kalır. */
  cheer(canvas, name) {
    const model = this.#models.get(name);
    if (!model || still.matches || this.#views.size > 18) return false;
    this.#add(new Cheer(canvas, this.light.texture, model));
    this.#paint();
    this.#run();
    return true;
  }

  /** Sıralama değişince ödüller yerinde sıçrar. */
  hop() { this.podium?.hop(); this.wake(); }

  wake() {
    this.#awakeUntil = performance.now() + RESTLESS_MS;
    this.#run();
  }

  dispose() {
    if (this.#leaving.signal.aborted) return;
    this.#leaving.abort();
    cancelAnimationFrame(this.#frame);
    this.seen.disconnect();
    this.resized.disconnect();
    for (const view of this.#views) { view.leave?.(); clean(view.scene); }
    for (const model of this.#models.values()) clean(model);
    this.light.dispose();
    this.renderer.dispose();
    // Bağlam çöp toplayıcıyı beklerse odaya her girişte bir yenisi birikir.
    this.renderer.forceContextLoss();
    this.#views.clear();
    this.#models.clear();
  }

  async #load(name) {
    const { scene } = await new GLTFLoader().register(innerImages).loadAsync(new URL(`odul/${name}.glb`, import.meta.url).href);
    if (this.#leaving.signal.aborted) return clean(scene);
    this.#models.set(name, scene);
  }

  #add(view) {
    this.#views.add(view);
    if (!view.passing) this.seen.observe(view.canvas);
    this.resized.observe(view.canvas);
    return view;
  }

  #paint() {
    for (const view of this.#views) {
      view.scene.environmentIntensity = isDark() ? 1 : 1.25;
      view.paint?.(isDark());
      view.stale = true;
    }
  }

  #run() {
    if (!this.#frame && !this.#leaving.signal.aborted) this.#frame = requestAnimationFrame((now) => this.#tick(now));
  }

  #tick(now) {
    this.#frame = 0;
    const flying = [...this.#views].some((v) => v.passing);
    // Yavaş dönüşe saniyede 30 kare yeter.
    if (!flying && now - this.#last < 30) return this.#run();
    const step = Math.min(0.05, (now - this.#last) / 1000);
    this.#last = now;
    const awake = !still.matches && now < this.#awakeUntil;
    let moving = false;
    for (const view of this.#views) {
      if (view.passing && !view.canvas.isConnected) { this.#views.delete(view); this.resized.unobserve(view.canvas); continue; }
      if (!view.visible) continue;
      const moved = view.move(step, awake, still.matches);
      if (moved || view.stale) this.#draw(view);
      moving ||= moved;
    }
    if (moving) this.#run();
  }

  #draw(view) {
    const { canvas } = view, ratio = Math.min(2, devicePixelRatio);
    const width = Math.round(canvas.clientWidth * ratio), height = Math.round(canvas.clientHeight * ratio);
    if (!width || !height) return;
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    const own = this.renderer.domElement;
    if (own.width < width || own.height < height) this.renderer.setSize(Math.max(own.width, width), Math.max(own.height, height), false);
    this.renderer.setViewport(0, 0, width, height);
    this.renderer.setScissor(0, 0, width, height);
    this.renderer.setScissorTest(true);
    view.camera.aspect = width / height;
    view.camera.updateProjectionMatrix();
    this.renderer.render(view.scene, view.camera);
    view.pen.clearRect(0, 0, width, height);
    view.pen.drawImage(own, 0, own.height - height, width, height, 0, 0, width, height);
    view.stale = false;
  }
}

class View {
  visible = false;
  stale = true;

  constructor(canvas, environment, fov, eye, target) {
    this.canvas = canvas;
    // WebKitGTK ekran kartındaki tuval karesini başka iş parçacığında siler ve pencere çökebilir; kare bellekte durmalı.
    this.pen = canvas.getContext('2d', { willReadFrequently: true });
    this.scene = new THREE.Scene();
    this.scene.environment = environment;
    this.camera = new THREE.PerspectiveCamera(fov, 1, 0.1, 60);
    this.camera.position.set(...eye);
    this.camera.lookAt(...target);
    const key = new THREE.DirectionalLight(0xffe6bd, 1.6);
    key.position.set(-3, 5, 4);
    this.scene.add(key);
  }
}

/** Haftanın ilk üçü. İmleç üstünden geçtiği ödülü döndürür, kürsü imlece hafifçe yönelir. */
class Podium extends View {
  constructor(canvas, environment, models) {
    super(canvas, environment, 20, [0, 2.3, 9.2], [0, 1.24, 0]);
    this.group = new THREE.Group();
    this.scene.add(this.group);
    this.stone = new THREE.MeshStandardMaterial({ roughness: 0.62, metalness: 0.1 });
    this.places = STEPS.map((step, i) => {
      const metal = new THREE.MeshStandardMaterial({ color: METALS[i], metalness: 1, roughness: 0.28 });
      const block = new THREE.Mesh(slab(1.84, step.height, 1.5), this.stone);
      block.position.set(step.x, 0, 0);
      const trim = new THREE.Mesh(slab(1.86, 0.07, 1.52), metal);
      trim.position.set(step.x, step.height, 0);
      const plate = new THREE.Mesh(new THREE.CylinderGeometry(0.44, 0.5, 0.07, 48), metal);
      plate.position.set(step.x, step.height + 0.1, 0);
      const figure = numeral(i + 1, METALS[i]);
      figure.position.set(step.x, step.height / 2, 0.775);
      const prize = stand(models[i], step.size);
      prize.position.set(step.x, step.height + 0.13, 0);
      this.group.add(block, trim, plate, figure, prize);
      return { prize, figure, base: prize.position.y, size: 1, spin: 0, phase: i * 2.1 };
    });
    this.sway = 0;
    this.jump = 0;
    this.clock = 0;
    this.pointer = null;
    const gone = new AbortController();
    this.leave = () => gone.abort();
    canvas.addEventListener('pointermove', (e) => {
      const box = canvas.getBoundingClientRect();
      this.pointer = { x: (e.clientX - box.left) / box.width * 2 - 1, y: (e.clientY - box.top) / box.height * 2 - 1 };
    }, { signal: gone.signal });
    canvas.addEventListener('pointerleave', () => { this.pointer = null; }, { signal: gone.signal });
  }

  hop() { this.jump = 1; }

  paint(isDark) {
    this.stone.color.set(isDark ? 0x36414f : 0xcbbd9f);
    this.places.forEach((p, i) => p.figure.material.color.set((isDark ? METALS : INKS)[i]));
  }

  move(step, awake, frozen) {
    if (frozen) { this.group.rotation.set(0, 0, 0); this.jump = 0; this.pointer = null; }
    this.clock += step;
    this.sway = toward(this.sway, awake ? 1 : 0, step * 1.5);
    const aim = this.pointer ?? { x: 0, y: 0 };
    const turnY = toward(this.group.rotation.y, aim.x * 0.2, step * 6), turnX = toward(this.group.rotation.x, aim.y * 0.07, step * 6);
    let moving = this.sway > 0 || turnY !== this.group.rotation.y || turnX !== this.group.rotation.x || this.jump > 0;
    this.group.rotation.set(turnX, turnY, 0);
    this.jump = Math.max(0, this.jump - step * 0.8);
    const over = this.pointer && awake ? [1, 0, 2][Math.min(2, Math.max(0, Math.floor((this.pointer.x + 1) * 1.5)))] : -1;
    this.places.forEach((p, i) => {
      const size = toward(p.size, i === over ? 1.14 : 1, step * 8);
      // İmleç çekilince ödül turunu tamamlayıp yüzünü öne döner.
      const spin = i === over ? p.spin + step * 2.6 : toward(p.spin, Math.ceil(p.spin / (Math.PI * 2) - 0.02) * Math.PI * 2, step * 4);
      moving ||= size !== p.size || spin !== p.spin;
      p.size = size;
      p.spin = spin;
      p.prize.scale.setScalar(size);
      p.prize.rotation.y = p.spin + Math.sin(this.clock * 0.7 + p.phase) * 0.6 * this.sway;
      p.prize.position.y = p.base + Math.abs(Math.sin(this.jump * 9 + i * 0.5)) * this.jump * 0.3;
    });
    return moving;
  }
}

/** Geçen haftanın kupası: altın ayak üstünde Odin'in gözü. */
class Trophy extends View {
  constructor(canvas, environment, model) {
    super(canvas, environment, 24, [0, 1.9, 6.6], [0, 1.16, 0]);
    const gold = new THREE.MeshStandardMaterial({ color: METALS[0], metalness: 1, roughness: 0.25 });
    this.stone = new THREE.MeshStandardMaterial({ roughness: 0.5, metalness: 0.15 });
    const foot = new THREE.Mesh(new THREE.CylinderGeometry(0.62, 0.7, 0.3, 48), this.stone);
    foot.position.y = 0.15;
    const profile = [[0.6, 0.3], [0.6, 0.37], [0.3, 0.46], [0.13, 0.62], [0.13, 0.7], [0.2, 0.76], [0.13, 0.82], [0.2, 0.92], [0.44, 1.02], [0.44, 1.08], [0, 1.08]];
    const stem = new THREE.Mesh(new THREE.LatheGeometry(profile.map(([x, y]) => new THREE.Vector2(x, y)), 48), gold);
    this.prize = stand(model, 0.68);
    this.prize.position.y = 1.08;
    this.scene.add(foot, stem, this.prize);
    this.sway = 0;
    this.clock = 0;
  }

  paint(isDark) { this.stone.color.set(isDark ? 0x36414f : 0x7a6a4c); }

  move(step, awake) {
    this.clock += step;
    this.sway = toward(this.sway, awake ? 1 : 0, step * 1.5);
    this.prize.rotation.y = Math.sin(this.clock * 0.6) * 0.7 * this.sway;
    return this.sway > 0;
  }
}

/** Yolunu CSS çizer; burada yalnızca havada döner. */
class Cheer extends View {
  passing = true;
  visible = true;

  constructor(canvas, environment, model) {
    super(canvas, environment, 24, [0, 0.5, 6.4], [0, 0, 0]);
    this.prize = model.clone();
    this.scene.add(this.prize);
    this.turn = Math.random() < 0.5 ? -1 : 1;
    this.age = 0;
  }

  move(step) {
    this.age += step;
    this.prize.rotation.set(Math.sin(this.age * 2.2) * 0.2, this.turn * (this.age * 2.4 - 1.1), Math.sin(this.age * 3) * 0.16);
    return true;
  }
}

/** Dosyaya gömülü dokuları blob: adresi açmadan çözer; yoksa CSP'ye blob: eklemek gerekirdi. */
function innerImages(parser) {
  return {
    name: 'gomulu-doku',
    async loadTexture(index) {
      const image = parser.json.images[parser.json.textures[index].source];
      const bytes = await parser.getDependency('bufferView', image.bufferView);
      const bitmap = await createImageBitmap(new Blob([bytes], { type: image.mimeType }), { colorSpaceConversion: 'none' });
      const texture = new THREE.Texture(bitmap);
      texture.flipY = false;
      texture.wrapS = texture.wrapT = THREE.RepeatWrapping;
      texture.needsUpdate = true;
      texture.addEventListener('dispose', () => bitmap.close());
      parser.associations.set(texture, { textures: index });
      return texture;
    },
  };
}

/** Hedefe yumuşakça yaklaşır, çok yaklaşınca oturur; böylece çizim gerçekten durabilir. */
function toward(value, target, amount) {
  const next = value + (target - value) * Math.min(1, amount);
  return Math.abs(target - next) < 0.002 ? target : next;
}

/** Modelin tabanını sıfıra oturtur. */
function stand(model, size) {
  const inner = model.clone(), holder = new THREE.Group();
  inner.scale.multiplyScalar(size);
  const box = new THREE.Box3().setFromObject(inner);
  inner.position.y -= box.min.y;
  holder.add(inner);
  return holder;
}

/** Kenarları pahlı taş: düz kutu ışığı kırmaz, plastik durur. */
function slab(width, height, depth) {
  const bevel = Math.min(0.035, height / 3), w = width / 2 - bevel, d = depth / 2 - bevel;
  const shape = new THREE.Shape([[-w, -d], [w, -d], [w, d], [-w, d]].map(([x, y]) => new THREE.Vector2(x, y)));
  const geometry = new THREE.ExtrudeGeometry(shape, { depth: height - bevel * 2, bevelSize: bevel, bevelThickness: bevel, bevelSegments: 3 });
  return geometry.rotateX(-Math.PI / 2).translate(0, bevel, 0);
}

function numeral(value, color) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 128;
  const pen = canvas.getContext('2d');
  pen.font = '600 112px Georgia, "Noto Serif", serif';
  pen.textAlign = 'center';
  pen.textBaseline = 'middle';
  pen.fillStyle = '#fff';
  pen.fillText(value, 64, 68);
  const map = new THREE.CanvasTexture(canvas);
  map.colorSpace = THREE.SRGBColorSpace;
  const size = [0.62, 0.42, 0.3][value - 1];
  return new THREE.Mesh(new THREE.PlaneGeometry(size, size), new THREE.MeshStandardMaterial({ map, color, transparent: true, metalness: 0.35, roughness: 0.4 }));
}

/** HDR dosyası yerine küçük bir ışık odası: üstte sıcak pencere, yanlarda soğuk şeritler. */
function lightRoom(renderer) {
  const scene = new THREE.Scene();
  const panel = (color, power, size, position) => {
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(...size), new THREE.MeshBasicMaterial({ color: new THREE.Color(color).multiplyScalar(power) }));
    mesh.position.set(...position);
    scene.add(mesh);
  };
  scene.add(new THREE.Mesh(new THREE.BoxGeometry(20, 12, 20), new THREE.MeshBasicMaterial({ color: 0x39404a, side: THREE.BackSide })));
  panel(0xfff0d8, 9, [8, 0.2, 6], [-1, 5.6, 2]);
  panel(0xffd9a0, 5, [0.2, 5, 4], [-9.5, 1.5, 3]);
  panel(0x9fc4ff, 5, [0.2, 6, 3], [9.5, 1, -1]);
  panel(0xffffff, 3, [5, 2.4, 0.2], [2, 2.5, 9.5]);
  panel(0x8a6a44, 1, [18, 0.2, 18], [0, -5.6, 0]);
  const maker = new THREE.PMREMGenerator(renderer);
  const target = maker.fromScene(scene, 0.03);
  maker.dispose();
  clean(scene);
  return target;
}

function clean(root) {
  root.traverse((node) => {
    node.geometry?.dispose();
    for (const material of [node.material].flat().filter(Boolean)) {
      for (const value of Object.values(material)) if (value?.isTexture) value.dispose();
      material.dispose();
    }
  });
}
