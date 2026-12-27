import * as THREE from './three/three.module.min.js';
import { NOISE, ease, fjord, glow, leafCloud, mesh, mix, nightLights, ridges, rough, skyDome, wellScene } from './tur-sahne.js';
import { carved } from './hikaye-heykel.js';

/* Hikâye sahnelerinin ortak araçları: ışık, duruş, yürüyüş, kuyu başı, ağaç, köprü. */

export const GOLD = 0xffc65c, WATER = 0x58c8ff;
export const V = (...p) => new THREE.Vector3(...p);
export const curve = (points) => new THREE.CatmullRomCurve3(points.map((p) => V(...p)), false, 'centripetal');

/** Heykelleri yere bağlayan tek canlı gölge; ışığın baktığı alan küçük tutulur ki kenarı keskin kalsın. */
export function shadows(stage, light, reach, from) {
  if (from) light.position.set(...from);
  light.position.setLength(12);
  light.castShadow = true;
  Object.assign(light.shadow.camera, { left: -reach, right: reach, top: reach, bottom: -reach, near: 2, far: 24 });
  light.shadow.mapSize.set(1024, 1024);
  light.shadow.bias = -0.0006;
  light.shadow.normalBias = 0.03;
  light.shadow.radius = 3;
}

/** Heykeli toprağa oturtur ve bir noktaya çevirir. */
export function stand(stage, figure, x, z, [lx, lz], sink = 0.03) {
  figure.node.position.set(x, (stage.floor(x, z) ?? 0) - sink, z);
  figure.node.rotation.set(0, Math.atan2(lx - x, lz - z), 0, 'YXZ');
  if (!figure.node.parent) stage.scene.add(figure.node);
}

/** Yürüyüş: pelerin ayağı örter, adımı omuzların hafif salınımı anlatır. */
export function stride(stage, figure, from, to, go, t, sink = 0.03) {
  const x = mix(from[0], to[0], go), z = mix(from[1], to[1], go), moving = ease(go, 0, 0.08) * (1 - ease(go, 0.9, 1));
  figure.node.position.set(x, (stage.floor(x, z) ?? 0) - sink + Math.abs(Math.sin(t * 3.1)) * 0.022 * moving, z);
  figure.node.rotation.z = Math.sin(t * 3.1) * 0.022 * moving;
  return moving;
}

export const body = (figure, r = 0.5) => { const p = figure.node.position; return { at: [p.x, p.y + 0.3, p.z], r, tall: 1.4 }; };

/** Kuyunun başı: 3., 5. ve 10. bölümün ortak yeri. */
export function atWell(stage, parts, color, water) {
  const well = wellScene(stage, parts.kuyu, color, water);
  const { scene } = stage;
  Object.assign(stage.view, { fov: 38, wide: 1, rise: 0.1 });
  scene.fog = new THREE.Fog(0x050b10, 9, 22);
  const stones = scene.children.find((n) => n.material?.vertexColors);
  stones.receiveShadow = stones.castShadow = true;
  stage.grounds.push(stones);
  const moon = scene.children.find((n) => n.isDirectionalLight);
  moon.intensity = 3.2;
  shadows(stage, moon, 4.2, [-4.5, 6.2, 3.2]);
  // Kuyunun ağzı kapalı bir taş gibi davranır; kamera suya dalmaz.
  stage.solids.push({ at: [0, -0.4, 0], r: 1.05, tall: 0.5 });
  const lamp = new THREE.PointLight(0xffc98a, 7, 7, 1.7);
  lamp.position.set(0.4, 2.4, 2.6);
  scene.add(lamp);
  return { ...well, moon, lamp };
}

/** Elden ağza giden boynuz: `side` tutan kolun yönüdür; içilen yer dar ucu değil geniş ağzıdır. */
export function drinkingHorn(part, figure, side, blown = false) {
  const node = mesh(part, carved(part, { grain: 40 })), cup = new THREE.Group();
  node.castShadow = true;
  cup.add(node);
  figure.node.add(cup);
  const turn = new THREE.Quaternion(), rest = V(), lips = V(), rim = blown ? V() : V(0.475, 0.165, 0);
  // Üflenirken dar uç dudakta, geniş ağız ileri ve yukarıdadır.
  const x = blown ? V(0.25 * side, 0.42, 0.87).normalize() : V(-0.8 * side, 0.05, -0.6).normalize(), y = blown ? V(0, 0.9, -0.43) : V(0, 0.55, -0.83), z = x.clone().cross(y).normalize();
  const tilt = new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().makeBasis(x, z.clone().cross(x), z));
  return {
    node: cup,
    /** hold: tutan kolun içinde boynuzun yeri ve dönüşü. */
    pose(arm, hold, spin, sip) {
      figure.node.updateMatrixWorld(true);
      rest.copy(hold).applyMatrix4(arm.matrix);
      turn.setFromEuler(new THREE.Euler(0, spin, 0)).premultiply(arm.quaternion);
      cup.quaternion.copy(turn).slerp(tilt, sip);
      lips.set(0, 0.075, 0.19).applyMatrix4(figure.head.matrix).sub(rim.clone().applyQuaternion(tilt));
      cup.position.lerpVectors(rest, lips, sip);
    },
  };
}

/** Boynuzun sesi: büyüyerek sönen altın halkalar. */
export function ringing(color, count = 5) {
  const node = new THREE.Group(), shape = new THREE.TorusGeometry(1, 0.012, 6, 72).rotateX(Math.PI / 2);
  for (let i = 0; i < count; i++) node.add(new THREE.Mesh(shape, new THREE.MeshBasicMaterial({ color, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending })));
  return {
    node,
    pose(at, t, power, reach = 5) {
      node.position.copy(at);
      node.children.forEach((ring, i) => {
        const age = t - i * 0.9, x = (age % (count * 0.9)) / (count * 0.9);
        ring.visible = age > 0 && power > 0.01;
        ring.scale.setScalar(0.08 + x * reach);
        ring.material.opacity = power * (1 - x) ** 2 * 0.7;
      });
    },
  };
}

/** Ağaçtan dünyaya akan ışık: damar boyunca yürüyen parıltılar. */
export function threadMaterial(color) {
  return new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, blending: THREE.AdditiveBlending,
    uniforms: { time: { value: 0 }, power: { value: 0 }, tint: { value: new THREE.Color(color) } },
    vertexShader: 'varying vec2 way; void main() { way = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `varying vec2 way; uniform float time, power; uniform vec3 tint;
      void main() {
        float run = pow(.5 + .5 * sin(way.x * 26. - time * 2.4), 6.);
        gl_FragColor = vec4(tint * (.10 + .8 * run) * power * smoothstep(0., .12, way.x), 1.);
        #include <colorspace_fragment>
      }`,
  });
}

/** Bifröst: Midgard'dan Asgard'a titreyen gökkuşağı şeridi. */
export function bifrost(from, to, { bend = [V(1.5, 1.75, 1.6), V(1.6, -0.35, 2)], wide = 0.17, land = V(0, 0.05, 0.5) } = {}) {
  const start = from.clone().add(V(0, 0.15, 0)), end = to.clone().add(land);
  const path = new THREE.CubicBezierCurve3(start, from.clone().add(bend[0]), to.clone().add(bend[1]), end);
  const points = path.getPoints(70), place = [], uv = [], index = [];
  points.forEach((p, i) => {
    const t = path.getTangent(i / 70), side = V(0, 1, 0).cross(t).normalize().multiplyScalar(wide);
    for (const s of [-1, 1]) { place.push(p.x + side.x * s, p.y, p.z + side.z * s); uv.push(i / 70, (s + 1) / 2); }
    if (i) index.push(i * 2 - 2, i * 2 - 1, i * 2, i * 2 - 1, i * 2 + 1, i * 2);
  });
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(place, 3));
  geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  geometry.setIndex(index);
  return new THREE.Mesh(geometry, new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, side: THREE.DoubleSide, blending: THREE.AdditiveBlending,
    uniforms: { time: { value: 0 }, power: { value: 0 } },
    vertexShader: 'varying vec2 way; void main() { way = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `varying vec2 way; uniform float time, power; ${NOISE}
      void main() {
        vec3 c = .5 + .5 * cos(6.283 * (way.y * .78 + vec3(0., .33, .67)));
        float shake = .55 + .45 * noise(vec2(way.x * 30. - time * .9, way.y * 5. + time * .4));
        float edge = smoothstep(0., .12, way.y) * smoothstep(1., .88, way.y) * smoothstep(0., .05, way.x) * smoothstep(1., .95, way.x);
        gl_FragColor = vec4(c * shake * edge * power * .55, 1.);
        #include <colorspace_fragment>
      }`,
  }));
}

/** Yggdrasil: özü kökten dala yürüyen gövde ve yaprakları. */
export function worldTree(part, reach = 9) {
  const rise = { value: 6.3 }, clock = { value: 0 };
  const wood = rough([5, 1.7, 5], reach, { rise, clock }, `
    float turn = atan(at.z, at.x), away = length(at.xz);
    float vein = pow(1. - abs(noise(vec2(turn * 5. + at.y * 2.4 + grit(at * 2.2).x * 1.3, at.y * 1.1)) * 2. - 1.), 9.);
    // Öz su kökten dala doğru sürekli yürür.
    float pulse = .35 + .65 * pow(.5 + .5 * sin(clock * 1.1 - at.y * 1.7), 3.);
    totalEmissiveRadiance += vec3(1., .55, .16) * vein * pulse * .34 * smoothstep(-.2, .7, at.y) * smoothstep(3.6, 1.6, away) * smoothstep(rise + .1, rise - .5, at.y);`);
  const tree = mesh(part.agac, wood);
  return { tree, leaves: leafCloud(part.yaprak, rise, clock), clock };
}

/** Açık gece: gök, dağlar, deniz ve ay ışığı. */
export function openNight(stage, { moon = V(-0.42, 0.42, -1), size = 0.05, sea = -1.6, power = 1.35, from = V(-3, 5, 4), fog = [13, 34], tall = 7, back = 1.5 } = {}) {
  const { scene } = stage;
  moon.normalize();
  const sky = skyDome(moon, size), water = sea == null ? null : fjord(moon, size, sea);
  scene.add(sky, ridges(tall));
  if (water) scene.add(water);
  scene.fog = new THREE.Fog(0x050b10, ...fog);
  const light = nightLights(scene, from, power), rim = new THREE.DirectionalLight(0x88b8ff, back);
  rim.position.set(4, 3, -5);
  scene.add(rim);
  return {
    light, rim, moon,
    pose(now, aurora = 0) {
      for (const node of [sky, water]) {
        if (!node) continue;
        node.material.uniforms.time.value = now;
        node.material.uniforms.aurora.value = aurora;
      }
    },
  };
}

/** Kazınmış runlar: `lit` 0'dan 1'e çıktıkça sırayla yanar. */
export function runeMaterial(color) {
  return new THREE.ShaderMaterial({
    side: THREE.DoubleSide, uniforms: { lit: { value: 0 }, clock: { value: 0 }, tint: { value: new THREE.Color(color) } },
    vertexShader: 'attribute vec3 color; varying float order; void main() { order = color.r; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `uniform float lit, clock; uniform vec3 tint; varying float order;
      void main() {
        float on = smoothstep(order - .05, order + .08, lit);
        gl_FragColor = vec4(mix(vec3(.03, .04, .05), tint * tint * (1.1 + .25 * sin(clock * 1.7 + order * 25.)), on), 1.);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  });
}

/** Gölge alan ve düşüren sabit parça. */
export function solid(part, material) {
  const node = mesh(part, material);
  node.castShadow = node.receiveShadow = true;
  return node;
}

export function lampAt(scene, color, power, reach, at) {
  const light = new THREE.PointLight(color, power, reach, 1.6);
  light.position.set(...at);
  scene.add(light);
  return light;
}

/** Titreyen alev: iki ışıma ve bir ışık. */
export function flame(scene, at, size = 1, power = 5) {
  const halo = glow([[0, 0, 0], [0, 0.07 * size, 0], [0, 0.13 * size, 0]], 0xff9a3c, 0.8 * size), light = lampAt(scene, 0xff9a4a, power, 6 * size + 2, at);
  halo.position.set(...at);
  // Dağlar da saydam çizilir; ışıma onlardan sonra gelmeli.
  halo.renderOrder = 2;
  scene.add(halo);
  return (now, strong = 1) => {
    const shake = 0.86 + 0.09 * Math.sin(now * 9.1 + at[0]) + 0.05 * Math.sin(now * 17.3 + at[2] * 3);
    halo.material.uniforms.power.value = 0.8 * shake * strong;
    light.intensity = power * shake * strong;
  };
}
