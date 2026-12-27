import * as THREE from './three/three.module.min.js';

/* Tur sonu sahneleri. Her kare yalnızca geçen süreden hesaplanır; durağan resimler de aynı koddan çıkar. */

const MODELS = { damla: ['kuyu'], goz: ['kuyu'], kuzgunlar: ['kuzgun'], agac: ['agac', 'kuzgun'] };
const GOLD = 0xffc65c, WATER = 0x58c8ff;
const files = new Map();

export const ease = (t, from, to) => { const x = Math.min(1, Math.max(0, (t - from) / (to - from))); return x * x * (3 - 2 * x); };
export const mix = (a, b, x) => a + (b - a) * x;

/** Tur bitmeden modelleri indirir; sahne ilk anda hazır olur. */
export function fetchModels(name) {
  return Promise.all(MODELS[name].map((model) => {
    if (!files.has(model)) {
      files.set(model, fetch(new URL(`odul/tur-${model}.glb`, import.meta.url)).then((r) => r.arrayBuffer()).catch((e) => { files.delete(model); throw e; }));
    }
    return files.get(model);
  }));
}

export class RoundScene {
  #frame = 0;
  #start = 0;
  #slow = 0;
  #gone = false;

  /** WebGL yoksa ya da yazılımla çiziliyorsa hata verir; çağıran durağan resme döner. */
  static async open(canvas, name, onLost) {
    const models = new Map((await fetchModels(name)).map((data, i) => [MODELS[name][i], read(data)]));
    return new RoundScene(canvas, name, models, onLost);
  }

  constructor(canvas, name, models, onLost) {
    this.canvas = canvas;
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, failIfMajorPerformanceCaveat: true, powerPreference: 'high-performance' });
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.15;
    this.ratio = Math.min(1.75, devicePixelRatio);
    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(40, 1, 0.1, 200);
    this.view = { fov: 40, wide: 1, rise: 0.1 };
    this.pose = SCENES[name](this, models);
    canvas.addEventListener('webglcontextlost', () => { if (!this.#gone) onLost?.(); }, { once: true });
    this.resized = new ResizeObserver(() => this.#fit());
    this.resized.observe(canvas);
    this.#fit();
  }

  play() {
    this.#start = performance.now();
    let last = this.#start;
    const tick = (now) => {
      // Zorlanan telefonda çözünürlük bir kez düşer; kare atlamaktan iyidir.
      this.#slow = this.#slow * 0.9 + (now - last) * 0.1;
      last = now;
      if (this.#slow > 26 && this.ratio > 1) { this.ratio = 1; this.#slow = 0; this.#fit(); }
      this.draw((now - this.#start) / 1000);
      this.#frame = requestAnimationFrame(tick);
    };
    this.#frame = requestAnimationFrame(tick);
  }

  draw(t) {
    this.time = t;
    this.pose(t);
    this.renderer.render(this.scene, this.camera);
  }

  dispose() {
    if (this.#gone) return;
    this.#gone = true;
    cancelAnimationFrame(this.#frame);
    this.resized.disconnect();
    this.scene.traverse((node) => { node.geometry?.dispose(); node.material?.dispose(); });
    this.renderer.dispose();
    // Bağlam çöp toplayıcıyı beklerse her turda bir yenisi birikir.
    this.renderer.forceContextLoss();
  }

  #fit() {
    const width = this.canvas.clientWidth, height = this.canvas.clientHeight;
    if (!width || !height) return;
    const { camera, view } = this;
    this.renderer.setPixelRatio(this.ratio);
    this.renderer.setSize(width, height, false);
    camera.aspect = width / height;
    // Dar telefonda konu yanlardan kesilmesin diye bakış açısı genişler.
    const half = Math.tan(view.fov * Math.PI / 360) * Math.max(1, view.wide / camera.aspect);
    camera.fov = Math.atan(half) * 360 / Math.PI;
    // Söz altta durur; konu onun üstünde kalsın.
    camera.setViewOffset(width, height, 0, height * view.rise, width, height);
    if (this.time != null) this.draw(this.time);
  }
}

// ───── Sahneler ─────

const SCENES = {
  /** Kuyuya düşen ışık damlası halkalar açar, bilezikteki runlar sırayla yanar. */
  damla(stage, models) {
    const well = wellScene(stage, models.get('kuyu'), WATER);
    const drop = glow([[0, 0, 0]], 0xbfeaff, 0.34), tail = glow(Array.from({ length: 48 }, (_, i) => [0, i * 0.022, 0]), 0x6fcaff, 0.13);
    stage.scene.add(drop, tail);
    return (t) => {
      const fall = Math.min(1, Math.max(0, (t - 0.15) / 1.05)), y = 3.6 * (1 - fall * fall);
      drop.position.y = y;
      tail.position.y = y;
      tail.scale.y = 0.2 + fall * 2.2;
      drop.material.uniforms.power.value = fall < 1 ? 1 : 0;
      tail.material.uniforms.power.value = fall < 1 ? fall * 0.35 : 0;
      const lit = ease(t, 1.2, 3.1);
      well.pose(t, { hit: t - 1.2, glow: mix(0.16, 0.85, lit) + 0.6 * Math.exp(-Math.max(0, t - 1.2) * 2.4) * (t > 1.2), runes: ease(t, 1.3, 3.2) * 1.1, motes: ease(t, 1.4, 2.6) });
      const go = ease(t, -0.6, 4.6), turn = mix(-0.5, 0.22, go), far = mix(6.6, 4.7, go);
      look(stage.camera, [Math.sin(turn) * far, mix(2.5, 3.35, go), Math.cos(turn) * far], [0, mix(1.5, 0.1, ease(t, 0.1, 1.5)), 0]);
    };
  },

  /** Odin'in kuyuya bıraktığı göz suyun dibinde açılır ve sana bakar. */
  goz(stage, models) {
    const well = wellScene(stage, models.get('kuyu'), GOLD, 0x3d8fc4);
    const spark = glow([[0, 0, 0]], 0xffdf9a, 0.4);
    stage.scene.add(spark);
    return (t) => {
      const sink = Math.min(1, Math.max(0, (t - 0.1) / 0.9));
      spark.position.y = 2.6 * (1 - sink * sink);
      spark.material.uniforms.power.value = sink < 1 ? 1 : 0;
      const open = ease(t, 1.25, 2.5) * (1 - 0.9 * ease(t, 3.62, 3.74) * (1 - ease(t, 3.76, 3.98)));
      well.pose(t, { hit: t - 1, glow: mix(0.3, 0.42, ease(t, 1, 2.6)), runes: ease(t, 1.6, 3.2) * 1.1, motes: ease(t, 2, 3) * 0.3, open, gaze: Math.sin(t * 1.1) * 0.06 * ease(t, 2.4, 3) });
      const go = ease(t, -0.8, 3.6), far = mix(4.6, 2.5, go), turn = mix(0.5, 0, go);
      look(stage.camera, [Math.sin(turn) * far, mix(3.4, 4.6, go), Math.cos(turn) * far], [0, 0, mix(0, 0.05, go)]);
    };
  },

  /** Huginn ile Muninn ayın önünden geçip haberi getirir. */
  kuzgunlar(stage, models) {
    Object.assign(stage.view, { fov: 38, wide: 1.05, rise: 0.12 });
    const moon = new THREE.Vector3(0.02, 0.27, -1).normalize();
    const sky = skyDome(moon, 0.17);
    const sea = fjord(moon, 0.17, -1.3);
    stage.scene.add(sky, ridges(9), sea);
    const light = nightLights(stage.scene, moon.clone().multiplyScalar(-1).setY(0.6), 0.9);
    const rim = new THREE.DirectionalLight(0xbcd8ff, 3.6);
    rim.position.copy(moon).setY(0.75);
    stage.scene.add(rim);
    light.intensity = 1.1;
    const birds = [raven(models.get('kuzgun')), raven(models.get('kuzgun'))];
    birds.forEach((bird) => stage.scene.add(bird.node));
    // Biri soldan öteki sağdan gelir, ayın önünde kesişir, sonra izleyicinin yanından geçerler.
    const paths = [
      [[-11, 0.4, -17], [-6.5, 1.7, -16], [-0.4, 3.9, -14.5], [3.9, 4.4, -12], [2.9, 3.6, -9.2], [0.6, 3.2, -8.2], [-3.2, 4.3, -10.5], [-3.4, 5.6, -14], [2, 6.4, -17]],
      [[12, 2.4, -20], [7, 3.4, -18], [1.2, 5.3, -16], [-3.3, 5.0, -13], [-3.2, 3.7, -10], [-1.0, 2.7, -8.8], [2.2, 3.1, -10], [3.6, 4.8, -13], [0, 6.6, -18]],
    ].map((points) => new THREE.CatmullRomCurve3(points.map((p) => new THREE.Vector3(...p)), false, 'centripetal'));
    return (t) => {
      sky.material.uniforms.time.value = sea.material.uniforms.time.value = t;
      birds.forEach((bird, i) => bird.follow(paths[i], Math.min(1, Math.max(0, (t + 0.5 - i * 0.12) / 7.6)), t + i * 0.37, i ? 7.6 : 7.1));
      look(stage.camera, [mix(-0.5, 0.5, ease(t, 0, 5.6)), 0.9, 1.6], [0, 3.5, -12]);
    };
  },

  /** Setin sonu: ışık Yggdrasil'in köklerindeki kuyudan dallara yürür, yapraklar yanar. */
  agac(stage, models) {
    Object.assign(stage.view, { fov: 40, wide: 1.0, rise: 0.09 });
    const { scene, camera } = stage, parts = models.get('agac');
    const moon = new THREE.Vector3(-0.42, 0.42, -1).normalize();
    const sky = skyDome(moon, 0.05);
    const sea = fjord(moon, 0.05, -1.6);
    scene.add(sky, ridges(8), sea);
    scene.fog = new THREE.Fog(0x050b10, 9, 17);
    nightLights(scene, new THREE.Vector3(-3, 5, 4), 1.25);
    const rise = { value: -1 }, clock = { value: 0 };
    const wood = rough([5, 1.7, 5], 9, { rise, clock }, `
      // Işık gövdede damar damar yürür; düz bir şerit boya gibi dururdu.
      float turn = atan(at.z, at.x), away = length(at.xz);
      float ground = smoothstep(.9, 1.5, away) * smoothstep(1.3, .5, at.y), path = at.y - max(0., away - 1.1) * .5 * smoothstep(1.3, .5, at.y);
      float vein = pow(1. - abs(noise(vec2(turn * 5. + at.y * 2.4 + grit(at * 2.2).x * 1.3, at.y * 1.1)) * 2. - 1.), 9.);
      float front = smoothstep(rise + .1, rise - .5, path) * smoothstep(-.55, -.1, at.y);
      float edge = exp(-pow((path - rise) * 2.4, 2.));
      totalEmissiveRadiance += (vec3(1., .55, .16) * vein * front * (.55 + .2 * sin(clock * 2. + at.y * 3.)) + vec3(.35, .8, 1.) * edge * (.035 + vein * 1.3)) * mix(1., .3, ground) * smoothstep(3.6, 2.2, away);`);
    const tree = mesh(parts.agac, wood);
    const leaves = leafCloud(parts.yaprak, rise, clock);
    const pool = new THREE.Mesh(new THREE.CircleGeometry(0.21, 40).rotateX(-Math.PI / 2), waterMaterial(moon, WATER));
    pool.position.set(0.95, -0.02, 1.32);
    const spring = new THREE.PointLight(WATER, 0, 5, 1.6), crown = new THREE.PointLight(0xffb650, 0, 9, 1.3);
    spring.position.set(0.95, 0.5, 1.32);
    crown.position.set(0, 3.1, 0.6);
    const motes = moteCloud(70, 2.6, 4.2, 0xffd88a);
    scene.add(tree, leaves, pool, spring, crown, motes);
    const birds = [raven(models.get('kuzgun')), raven(models.get('kuzgun'))];
    birds.forEach((bird) => { bird.node.scale.setScalar(0.5); scene.add(bird.node); });
    const paths = [
      [[-8, 1.6, 1], [-3.6, 2.4, 1.9], [0.4, 2.0, 2.5], [3.4, 3.2, 1.2], [2.6, 4.7, -2.6], [-1.6, 5.1, -2.8], [-4.4, 5.3, 0]],
      [[8, 3.4, -3], [4.0, 3.0, 1.0], [0.8, 1.7, 2.7], [-3.2, 2.6, 1.4], [-3.9, 3.8, -1.8], [0, 4.7, -3.4], [4.2, 5.2, -1]],
    ].map((points) => new THREE.CatmullRomCurve3(points.map((p) => new THREE.Vector3(...p)), false, 'centripetal'));
    return (t) => {
      const up = ease(t, 0.6, 3.9);
      rise.value = mix(-0.9, 6.3, up);
      clock.value = t;
      const u = pool.material.uniforms;
      u.time.value = t;
      u.hit.value = t - 0.45;
      u.glow.value = mix(0.25, 1.5, ease(t, 0.3, 0.9));
      spring.intensity = 6 * ease(t, 0.3, 0.9) * (1 - 0.5 * up);
      crown.intensity = 15 * ease(t, 2.2, 3.8);
      for (const { material } of [sky, sea]) {
        material.uniforms.time.value = t;
        material.uniforms.aurora.value = ease(t, 2.0, 4.6);
      }
      motes.material.uniforms.time.value = t;
      motes.material.uniforms.power.value = ease(t, 2.4, 4);
      birds.forEach((bird, i) => bird.follow(paths[i], Math.min(1, Math.max(0, (t - 1.1 - i * 0.25) / 6.6)), t + i * 0.4, 7.4));
      const go = ease(t, -0.4, 5.6), turn = mix(0.62, -0.1, go), far = mix(4.3, 9.9, ease(t, 0.5, 4.6));
      look(camera, [Math.sin(turn) * far, mix(0.95, 1.7, go), Math.cos(turn) * far], [mix(0.5, 0, go), mix(0.35, 2.3, ease(t, 0.4, 3.8)), mix(0.7, 0, go)]);
    };
  },
};

/** Yüzeyin ince pürüzü gölgelendiricide üretilir; doku dosyası taşımadan taş taş, kabuk kabuk görünür. */
export function rough(grain, reach, extra = {}, glowing = '') {
  const material = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.9 });
  // three programı işlevin metninden tanır; ışıması farklı iki malzeme yoksa aynı programı paylaşırdı.
  material.customProgramCacheKey = () => `rough${glowing}`;
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, { grain: { value: new THREE.Vector3(...grain) }, reach: { value: reach } }, extra);
    shader.vertexShader = shader.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 at;')
      .replace('#include <project_vertex>', '#include <project_vertex>\nat = (modelMatrix * vec4(transformed, 1.)).xyz;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>\nvarying vec3 at; uniform vec3 grain; uniform float reach, rise, clock; \n${NOISE}`)
      .replace('#include <color_fragment>', `#include <color_fragment>
        vec3 g = at * grain;
        vec4 big = grit(g), fine = grit(g * 2.7 + 5.);
        float dent = big.x * .62 + fine.x * .38;
        vec3 bend = big.yzw * .62 + fine.yzw * .7;
        diffuseColor.rgb *= (.55 + .8 * dent) * mix(.10, 1., smoothstep(reach, reach * .28, length(at.xz)));`)
      .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
        vec3 push = mat3(viewMatrix) * bend * .34 * smoothstep(16., 3., length(vViewPosition));
        normal = normalize(normal - (push - normal * dot(push, normal)));`)
      .replace('#include <emissivemap_fragment>', `#include <emissivemap_fragment>\n${glowing}`);
  };
  return material;
}

export function look(camera, from, to) {
  camera.position.set(...from);
  camera.lookAt(...to);
}

/** Kuyu, çevresindeki kökler ve su; iki sahne aynı kuyuyu başka ışıkla kullanır. */
export function wellScene(stage, parts, color, water0 = color) {
  Object.assign(stage.view, { fov: 40, wide: 0.92, rise: 0.11 });
  const { scene } = stage;
  const moon = new THREE.Vector3(-0.5, 0.75, -0.75).normalize();
  const sky = skyDome(moon, 0.04);
  scene.fog = new THREE.Fog(0x050b10, 5, 10);
  nightLights(scene, new THREE.Vector3(-3.5, 3.6, -4), 1.7);
  const stones = mesh(parts.tas, rough([7, 7, 7], 6.5));
  const lit = { value: 0 }, clock = { value: 0 };
  const runes = mesh(parts.run, new THREE.ShaderMaterial({
    uniforms: { lit, clock, tint: { value: new THREE.Color(color) } },
    vertexShader: 'attribute vec3 color; varying float order; void main() { order = color.r; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `uniform float lit, clock; uniform vec3 tint; varying float order;
      void main() {
        float on = smoothstep(order - .02, order + .07, lit);
        float flash = on * exp(-max(0., lit - order) * 9.);
        gl_FragColor = vec4(mix(vec3(.035, .05, .065), tint * tint * (1.05 + .15 * sin(clock * 2.2 + order * 25.)), on) + flash * tint * .7, 1.);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  }));
  const water = new THREE.Mesh(new THREE.CircleGeometry(1.13, 72).rotateX(-Math.PI / 2), waterMaterial(moon, water0));
  water.position.y = 0.02;
  const inner = new THREE.PointLight(color, 0, 6, 1.5);
  inner.position.y = 0.42;
  const cold = new THREE.Color(water0), warm = new THREE.Color(color);
  const motes = moteCloud(46, 0.85, 2.3, color);
  const halos = Array.from({ length: 12 }, (_, i) => {
    const a = i * Math.PI / 6 - Math.PI / 2, halo = glow([[Math.cos(a) * 1.27, 0.43, -Math.sin(a) * 1.27]], color, 0.95);
    scene.add(halo);
    return halo.material.uniforms.power;
  });
  scene.add(sky, ridges(7), stones, runes, water, inner, motes);
  return {
    pose(t, { hit, glow: power, runes: level, motes: rising, open = 0, gaze = 0 }) {
      sky.material.uniforms.time.value = clock.value = t;
      lit.value = level;
      halos.forEach((halo, i) => { halo.value = 0.17 * ease(level, (i + 0.4) / 12, (i + 1.6) / 12); });
      const u = water.material.uniforms;
      u.time.value = t;
      u.hit.value = hit;
      u.glow.value = power;
      u.open.value = open;
      u.gaze.value = gaze;
      inner.intensity = power * 5;
      inner.color.lerpColors(cold, warm, water0 === color ? 1 : open);
      motes.material.uniforms.time.value = t;
      motes.material.uniforms.power.value = rising;
    },
  };
}

export function nightLights(scene, from, power) {
  scene.add(new THREE.HemisphereLight(0x5f86b5, 0x0c0a08, 0.5));
  const moonlight = new THREE.DirectionalLight(0xb9d3f5, power * 1.6);
  moonlight.position.copy(from);
  scene.add(moonlight);
  return moonlight;
}

// ───── Gök, su, yaprak ─────

export const NOISE = `
  float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
  float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
    return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y); }
  float hash(vec3 p) { p = fract(p * vec3(.1031, .1030, .0973) + .13); p += dot(p, p.yzx + 33.33); return fract((p.x + p.y) * p.z); }
  // Değerle birlikte eğimi de döner; ekran türevi taşta kare kare iz bırakıyordu.
  vec4 grit(vec3 p) {
    vec3 i = floor(p), f = p - i, u = f * f * (3. - 2. * f), du = 6. * f * (1. - f); vec2 o = vec2(0, 1);
    float a = hash(i), b = hash(i + o.yxx), c = hash(i + o.xyx), d = hash(i + o.yyx), e = hash(i + o.xxy), g = hash(i + o.yxy), h = hash(i + o.xyy), k = hash(i + o.yyy);
    float xy = a - b - c + d, yz = a - c - e + h, zx = a - b - e + g, all = -a + b + c - d + e - g - h + k;
    return vec4(a + (b - a) * u.x + (c - a) * u.y + (e - a) * u.z + xy * u.x * u.y + yz * u.y * u.z + zx * u.z * u.x + all * u.x * u.y * u.z,
      du * (vec3(b - a, c - a, e - a) + u.yzx * vec3(xy, yz, zx) + u.zxy * vec3(zx, xy, yz) + all * u.yzx * u.zxy));
  }
  const mat2 SPIN = mat2(.8, .6, -.6, .8);
  float cloud(vec2 p) { return noise(p) * .5 + noise(SPIN * p * 2.1 + 7.) * .3 + noise(SPIN * SPIN * p * 4.3 + 3.) * .2; }`;

export const SKY = `${NOISE}
  uniform vec3 moon; uniform float moonSize, time, aurora;
  vec3 heaven(vec3 d) {
    float up = max(d.y, 0.);
    vec3 c = mix(vec3(.018, .046, .078), vec3(.003, .008, .020), smoothstep(0., .5, up));
    vec2 flat2 = d.xz / (up + .32);
    c += vec3(.010, .020, .034) * smoothstep(.45, .95, cloud(flat2 * 1.6 + 4.));
    vec3 g = d * 46., cell = floor(g);
    float seed = hash(cell), near = length(g - cell - .3 - .4 * vec3(hash(cell + 3.), hash(cell + 7.), hash(cell + 11.)));
    c += vec3(.8, .9, 1.) * step(.80, seed) * smoothstep(.13, .0, near) * (seed - .74) * 5. * (.75 + .25 * sin(time * 2.6 + seed * 90.)) * smoothstep(.02, .22, up);
    float gap = acos(clamp(dot(d, moon), -1., 1.));
    vec3 side = normalize(cross(moon, vec3(0, 1, 0)));
    vec2 face = vec2(dot(d, side), dot(d, cross(side, moon))) / moonSize;
    float disc = smoothstep(moonSize, moonSize * .975, gap);
    vec3 surface = vec3(.93, .92, .86) * (.80 - .30 * smoothstep(.42, .68, cloud(face * 1.7 + 11.)) - .10 * cloud(face * 6.));
    c = mix(c, surface * .92, disc);
    c += vec3(.35, .52, .72) * (exp(-max(0., gap - moonSize) * 7.) * .15 + exp(-max(0., gap - moonSize) * 26.) * .22) * (1. - disc);
    if (aurora > 0.) {
      float wave = d.x * 2.3 + cloud(vec2(d.x * 2.2 + time * .10, 2.)) * 1.5;
      float foot = .16 + .10 * sin(wave * 1.7) + .05 * sin(wave * 4.1 + time * .3);
      float curtain = smoothstep(foot - .02, foot + .05, d.y) * exp(-max(0., d.y - foot) * 4.6);
      float ray = .55 + .45 * noise(vec2(wave * 9. + time * .25, 1.));
      c += mix(vec3(.10, .62, .46), vec3(.22, .30, .75), smoothstep(foot, foot + .42, d.y)) * curtain * ray * aurora * .62;
    }
    return mix(vec3(.0035, .008, .013), c, smoothstep(-.12, .02, d.y));
  }`;

export const skyUniforms = (moon, moonSize) => ({ moon: { value: moon }, moonSize: { value: moonSize }, time: { value: 0 }, aurora: { value: 0 } });

export function skyDome(moon, moonSize) {
  return new THREE.Mesh(new THREE.SphereGeometry(90, 32, 20), new THREE.ShaderMaterial({
    side: THREE.BackSide, depthWrite: false, uniforms: skyUniforms(moon, moonSize),
    vertexShader: 'varying vec3 dir; void main() { dir = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `varying vec3 dir; ${SKY}
      void main() {
        gl_FragColor = vec4(heaven(normalize(dir)), 1.);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  }));
}

/** Ufuktaki sıradağlar ve aralarındaki sis; tek düzlemde üç katman. */
export function ridges(tall) {
  const node = new THREE.Mesh(new THREE.CylinderGeometry(60, 60, 34, 48, 1, true), new THREE.ShaderMaterial({
    side: THREE.BackSide, transparent: true, depthWrite: false, uniforms: { tall: { value: tall } },
    vertexShader: 'varying vec3 at; void main() { at = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `varying vec3 at; uniform float tall; ${NOISE}
      float ridge(float x, float k) { return cloud(vec2(x * k, k)) * .75 + (1. - abs(noise(vec2(x * k * 2.3, 9.)) * 2. - 1.)) * .25; }
      void main() {
        float a = atan(at.x, -at.z) * 6.; float y = at.y;
        vec4 c = vec4(0.);
        for (int i = 0; i < 3; i++) {
          float f = float(i);
          // Arkada iki uç aynı eğriye kavuşur; çevresi dolanılınca ek yeri görünmez.
          float k = .9 + f * .5, high = mix(ridge(a + f * 31., k), ridge(abs(a) + 57., k), smoothstep(13., 18., abs(a)));
          float top = tall * (.10 - f * .34 + high * (1.05 - f * .22));
          float body = smoothstep(top + .10, top - .10, y);
          vec3 tone = mix(vec3(.013, .032, .052), vec3(.0035, .008, .013), f * .5);
          tone += vec3(.016, .034, .050) * (1. - f * .5) * smoothstep(top, top - tall * .55, y);
          c = mix(c, vec4(tone, 1.), body);
        }
        c.rgb = mix(c.rgb, vec3(.0035, .008, .013), smoothstep(0., -tall * .5, y));
        gl_FragColor = c;
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  }));
  node.renderOrder = 1;
  return node;
}

/** Dağların önündeki durgun fiyort; göğü ve ayı kırık kırık yansıtır. */
export function fjord(moon, moonSize, y) {
  const node = new THREE.Mesh(new THREE.CircleGeometry(58, 48).rotateX(-Math.PI / 2), new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, uniforms: skyUniforms(moon, moonSize),
    vertexShader: 'varying vec3 at; void main() { vec4 w = modelMatrix * vec4(position, 1.); at = w.xyz; gl_Position = projectionMatrix * viewMatrix * w; }',
    fragmentShader: `varying vec3 at; ${SKY}
      void main() {
        vec3 v = normalize(at - cameraPosition);
        vec2 p = at.xz * vec2(.9, 2.2);
        float a = noise(p + time * .5) + noise(SPIN * p * 2.3 - time * .6) * .6 - .8;
        vec3 r = normalize(reflect(v, normalize(vec3(a * .02, 1., a * .16))));
        r.y = abs(r.y);
        // Kıyıya yakın su dağın gölgesindedir.
        float shore = smoothstep(.02, .15, -v.y);
        vec3 c = heaven(r) * mix(.25, .5, shore) * mix(1., .28, smoothstep(.16, .5, -v.y));
        gl_FragColor = vec4(c, 1.);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  }));
  node.position.y = y;
  node.renderOrder = 2;
  return node;
}

/** Kuyunun suyu: göğü yansıtır, damladan halka açar; `open` dibindeki gözü gösterir. */
export function waterMaterial(moon, color) {
  return new THREE.ShaderMaterial({
    uniforms: { ...skyUniforms(moon, 0.05), hit: { value: -1 }, glow: { value: 0 }, open: { value: 0 }, gaze: { value: 0 }, tint: { value: new THREE.Color(color) } },
    vertexShader: `varying vec2 uvw; varying vec3 at; void main() { uvw = uv * 2. - 1.; vec4 w = modelMatrix * vec4(position, 1.); at = w.xyz; gl_Position = projectionMatrix * viewMatrix * w; }`,
    fragmentShader: `varying vec2 uvw; varying vec3 at; uniform float hit, glow, open, gaze; uniform vec3 tint; ${SKY}
      // Damla halkası: dışa doğru yürüyen, yol aldıkça sönen dalga paketi.
      float ring(float r, float t) {
        if (t <= 0.) return 0.;
        float x = r - t * .62;
        return sin(x * 34.) * exp(-x * x * 26.) * exp(-t * 1.1) * 1.3;
      }
      float height(vec2 p) {
        float r = length(p);
        return ring(r, hit) + ring(r, hit - .38) * .65 + ring(r, hit - .8) * .4 + (noise(p * 5. + time * .55) + noise(p * 9. - time * .7) * .5) * .10;
      }
      vec3 eye(vec2 p) {
        float r = length(p), a = atan(p.y, p.x);
        float pupil = .235 + .02 * sin(time * 1.7);
        float fibre = noise(vec2(a * 14., r * 3.2)) * .6 + noise(vec2(a * 34., r * 5. + 4.)) * .4;
        // Açının dikişi görünmesin diye lifler iki yarıda aynalanır.
        fibre = mix(fibre, noise(vec2(abs(a) * 22., r * 4.)), .55);
        vec3 c = mix(vec3(.95, .46, .075), vec3(.34, .085, .010), smoothstep(pupil, .72, r)) * (.30 + 1.0 * fibre);
        c += vec3(1., .60, .16) * exp(-pow((r - pupil - .05) * 15., 2.)) * .35;
        c *= smoothstep(pupil - .03, pupil + .035, r);
        // Ak yok: göz suyun karanlığına erir, dipteki bir ışık gibi kalır.
        c = mix(c, vec3(.05, .016, .004), smoothstep(.62, .84, r));
        c += vec3(1.) * smoothstep(.07, .02, length(p - vec2(-.24, .27))) * .8;
        return c;
      }
      void main() {
        vec2 p = uvw; float r = length(p), e = .012;
        float h = height(p);
        vec2 slope = vec2(height(p + vec2(e, 0)) - h, height(p + vec2(0, e)) - h) / e;
        vec3 n = normalize(vec3(-slope.x * .05, 1., slope.y * .05));
        vec3 v = normalize(at - cameraPosition);
        float fresnel = .04 + .96 * pow(1. - max(0., dot(-v, n)), 5.);
        vec3 c = heaven(reflect(v, n)) * (fresnel * 1.5 + .10);
        vec2 q = p - slope * .016;
        float d = length(q);
        float caustic = pow(1. - abs(noise(q * 5. + vec2(time * .35, -time * .2)) - noise(q * 6.5 - time * .3)), 7.);
        c += tint * tint * glow * (exp(-d * d * 3.4) * .85 + .05) * (.62 + .55 * caustic);
        c += tint * glow * max(0., slope.y * .6 + slope.x * .3) * .055;
        if (open > .001) {
          // Göz kapağı badem biçiminde açılır.
          float lid = open * (.86 - .78 * q.x * q.x);
          float shown = smoothstep(lid + .015, lid - .06, abs(q.y)) * smoothstep(1.02, .90, d);
          c = mix(c, eye((p - slope * .006 - vec2(gaze, 0.)) * 1.02) + c * .16, shown * smoothstep(0., .12, open));
          c += vec3(1., .62, .18) * exp(-pow((abs(q.y) - lid) * 15., 2.)) * .34 * open * smoothstep(1., .7, abs(q.x));
        }
        c *= smoothstep(1.02, .82, r) * .75 + .25;
        gl_FragColor = vec4(c, 1.);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  });
}

/** Yumuşak ışık noktaları; doku dosyası istemez. */
export function glow(points, color, size) {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(points.flat(), 3));
  geometry.setAttribute('scale', new THREE.Float32BufferAttribute(points.map((_, i) => 1 - i / points.length * 0.85), 1));
  const node = new THREE.Points(geometry, new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, blending: THREE.AdditiveBlending,
    uniforms: { power: { value: 1 }, tint: { value: new THREE.Color(color) }, size: { value: size }, tall: { value: 1 } },
    vertexShader: `attribute float scale; uniform float size, tall; varying float strong;
      void main() { strong = scale; vec4 v = modelViewMatrix * vec4(position, 1.); gl_Position = projectionMatrix * v; gl_PointSize = size * scale * tall * projectionMatrix[1][1] / -v.z; }`,
    fragmentShader: `uniform float power; uniform vec3 tint; varying float strong;
      void main() { float r = length(gl_PointCoord - .5) * 2.; float a = exp(-r * r * 9.) + exp(-r * r * 60.) * 1.6; gl_FragColor = vec4(tint * a * power * strong * smoothstep(1., .7, r), 1.); }`,
  }));
  node.frustumCulled = false;
  node.onBeforeRender = tall;
  return node;
}

/** Nokta boyu piksel ister; çizim yüksekliği telefonda ve PC'de farklıdır. */
export function tall(renderer, scene, camera, geometry, material) {
  material.uniforms.tall.value = renderer.domElement.height;
  material.uniformsNeedUpdate = true;
}

/** Sudan ağır ağır yükselen kıvılcımlar. */
export function moteCloud(count, radius, height, color) {
  const seeds = Array.from({ length: count }, (_, i) => {
    const a = i * 2.39996, r = radius * Math.sqrt((i + 0.5) / count);
    return [Math.cos(a) * r, (i * 0.618) % 1, Math.sin(a) * r];
  });
  const node = glow(seeds, color, 0.10);
  const m = node.material;
  Object.assign(m.uniforms, { time: { value: 0 }, height: { value: height } });
  m.vertexShader = `attribute float scale; uniform float size, tall, time, height; varying float strong;
    void main() {
      float life = fract(position.y + time * (.10 + .07 * scale));
      vec3 p = vec3(position.x + sin(time * .9 + position.y * 40.) * .10, life * height + .1, position.z + cos(time * .7 + position.y * 30.) * .10);
      strong = sin(life * 3.14159) * (.35 + .65 * scale);
      vec4 v = modelViewMatrix * vec4(p, 1.); gl_Position = projectionMatrix * v; gl_PointSize = size * (.5 + scale * .6) * tall * projectionMatrix[1][1] / -v.z;
    }`;
  return node;
}

/** Yapraklar: ışık dalgası geçerken yanar, sonra altın kalır. */
export function leafCloud(source, rise, clock) {
  const node = new THREE.Points(source.geometry, new THREE.ShaderMaterial({
    uniforms: { rise, clock, tall: { value: 1 } },
    vertexShader: `${NOISE} uniform float rise, clock, tall; varying float lit, edge, seed, shade;
      void main() {
        vec4 w = modelMatrix * vec4(position, 1.);
        seed = fract(sin(dot(w.xyz, vec3(12.98, 78.23, 37.71))) * 43758.5);
        w.xyz += vec3(sin(clock * 1.3 + seed * 6.3), cos(clock * 1.7 + seed * 9.), sin(clock * 1.1 + seed * 4.)) * .018;
        float reach = w.y - .25 + seed * .35;
        lit = smoothstep(rise + .05, rise - .45, reach);
        edge = exp(-pow((reach - rise + .15) * 2.6, 2.));
        shade = clamp((w.y - 2.) * .30 + length(w.xz) * .15, .12, 1.) * (.35 + 1.1 * grit(w.xyz * 2.1).x);
        vec4 v = viewMatrix * w; gl_Position = projectionMatrix * v;
        gl_PointSize = (.085 + .055 * seed) * tall * projectionMatrix[1][1] / -v.z * .72;
      }`,
    fragmentShader: `uniform float clock; varying float lit, edge, seed, shade;
      void main() {
        float a = seed * 6.283; vec2 p = (gl_PointCoord - .5) * 2.; p = mat2(cos(a), -sin(a), sin(a), cos(a)) * p;
        // İki yayın kesişimi yaprak biçimi verir.
        if (length(p - vec2(0., .72)) > 1.22 || length(p + vec2(0., .72)) > 1.22) discard;
        float rib = smoothstep(.0, .10, abs(p.y));
        vec3 rest = mix(vec3(.018, .060, .042), vec3(.045, .115, .062), seed) * (.5 + shade);
        vec3 gold = mix(vec3(.62, .22, .025), vec3(.95, .56, .12), fract(seed * 7.)) * (.18 + .85 * shade * shade) * (.85 + .15 * sin(clock * 2.4 + seed * 40.));
        vec3 c = mix(rest, gold, lit * (.72 + .28 * fract(seed * 13.))) * (.72 + .28 * rib) + vec3(.45, .85, 1.) * edge * .28;
        gl_FragColor = vec4(c, 1.);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  }));
  node.position.fromArray(source.at);
  node.scale.setScalar(source.size);
  node.onBeforeRender = tall;
  return node;
}

// ───── Kuzgun ─────

/** Kanadı omuzdan ve dirsekten bükülen kuzgun; sağ kanat solun aynasıdır. */
export function raven(parts) {
  const feather = new THREE.MeshStandardMaterial({ vertexColors: true, color: 0x54607a, roughness: 0.6, side: THREE.DoubleSide });
  const node = new THREE.Group(), body = new THREE.Group();
  node.add(body);
  body.add(mesh(parts.govde, feather), mesh(parts.goz, new THREE.MeshBasicMaterial({ color: 0xffd27a })));
  const wings = [1, -1].map((side) => {
    const holder = new THREE.Group(), inner = new THREE.Group(), outer = new THREE.Group();
    holder.scale.z = side;
    inner.position.set(0.06, 0.05, -0.09);
    outer.position.set(0.11, 0.01, -0.49);
    inner.add(mesh(parts['kanat-ic'], feather), outer);
    outer.add(mesh(parts['kanat-dis'], feather));
    holder.add(inner);
    body.add(holder);
    return { inner, outer, side };
  });
  const ahead = new THREE.Vector3(), here = new THREE.Vector3(), next = new THREE.Vector3();
  const basis = new THREE.Matrix4(), side = new THREE.Vector3(), up = new THREE.Vector3();
  return {
    node,
    /** Tünemiş duruş: `open` 0 kapalı kanat, 1 açık; başını sağa sola çevirir. */
    perch(t, open = 0) {
      const flap = Math.sin(t * 9) * open;
      body.rotation.set(0, 0.10 * Math.sin(t * 0.6) + 0.12 * Math.sign(Math.sin(t * 0.37)) * (1 - open), mix(0.62, 0.35, open));
      body.position.y = 0;
      wings.forEach(({ inner, outer, side }) => {
        inner.parent.scale.set(mix(0.72, 1, open), 1, mix(0.72, 1, open) * side);
        inner.rotation.set(mix(-1.25, 0.2 + flap * 0.6, open), mix(1.42, 0.1, open), 0);
        outer.rotation.set(mix(0, flap * 0.4, open), mix(0.12, 0, open), 0);
      });
    },
    follow(path, along, t, speed) {
      path.getPointAt(along, here);
      path.getTangentAt(along, ahead);
      path.getTangentAt(Math.min(1, along + 0.03), next);
      // Dönüşte içe yatar; kuşu canlı gösteren en çok budur.
      const bank = THREE.MathUtils.clamp((ahead.x * next.z - ahead.z * next.x) * 7, -0.8, 0.8);
      side.crossVectors(ahead, up.set(0, 1, 0)).normalize();
      up.crossVectors(side, ahead);
      basis.makeBasis(ahead, up, side);
      node.quaternion.setFromRotationMatrix(basis);
      node.position.copy(here);
      // Birkaç çırpıştan sonra kısa bir süzülüş gelir.
      const drive = 0.35 + 0.65 * (0.5 + 0.5 * Math.sin(t * 1.5 + 0.6)), beat = Math.sin(t * speed), late = Math.sin(t * speed - 0.95);
      body.rotation.set(bank, 0, 0);
      body.position.y = -beat * 0.05 * drive;
      for (const { inner, outer, side: hand } of wings) {
        inner.parent.scale.set(1, 1, hand);
        inner.rotation.x = 0.12 + beat * 0.62 * drive;
        inner.rotation.y = 0.05 - late * 0.10 * drive;
        outer.rotation.x = -0.10 + late * 0.58 * drive;
        outer.rotation.y = -0.18 * (1 - drive) - Math.max(0, beat) * 0.22 * drive;
      }
    },
  };
}

// ───── Model okuma ─────

export function mesh(source, material) {
  const node = new THREE.Mesh(source.geometry, material);
  node.position.fromArray(source.at);
  node.scale.setScalar(source.size);
  return node;
}

/** Kendi yazdığımız GLB'yi açar; telefona genel amaçlı yükleyici taşımaya gerek kalmaz. */
export function read(data) {
  const header = new DataView(data), length = header.getUint32(12, true);
  const json = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 20, length))), base = 28 + length;
  const types = { 5120: Int8Array, 5121: Uint8Array, 5122: Int16Array, 5123: Uint16Array, 5125: Uint32Array };
  const attribute = (index) => {
    const { bufferView, componentType, count, type } = json.accessors[index], view = json.bufferViews[bufferView], Type = types[componentType];
    if (type === 'SCALAR') return new THREE.BufferAttribute(new Type(data, base + view.byteOffset, count), 1);
    const step = view.byteStride / Type.BYTES_PER_ELEMENT;
    return new THREE.InterleavedBufferAttribute(new THREE.InterleavedBuffer(new Type(data, base + view.byteOffset, count * step), step), 3, 0, true);
  };
  const names = { POSITION: 'position', NORMAL: 'normal', COLOR_0: 'color' };
  return Object.fromEntries(json.nodes.map((node) => {
    const [part] = json.meshes[node.mesh].primitives, geometry = new THREE.BufferGeometry();
    for (const [name, index] of Object.entries(part.attributes)) geometry.setAttribute(names[name], attribute(index));
    if (part.indices != null) geometry.setIndex(attribute(part.indices));
    return [node.name, { geometry, at: node.translation, size: node.scale[0], pivot: node.extras?.eksen }];
  }));
}
