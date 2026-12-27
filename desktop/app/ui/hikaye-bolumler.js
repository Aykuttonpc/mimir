import * as THREE from './three/three.module.min.js';
import { ease, fjord, glow, leafCloud, mesh, mix, moteCloud, nightLights, raven, ridges, rough, skyDome, waterMaterial, wellScene, NOISE } from './tur-sahne.js';
import { carved, statue } from './hikaye-heykel.js';

/* Bölümlerin sahneleri. `since(n)` n. adımın başından beri geçen süredir; adım gelmediyse eksidir.
   Çekim: [bakılan x, y, z, dönüş, yükseliş, uzaklık], adımın başı ve sonu. */

const GOLD = 0xffc65c, WATER = 0x58c8ff;
const V = (...p) => new THREE.Vector3(...p);
const curve = (points) => new THREE.CatmullRomCurve3(points.map((p) => V(...p)), false, 'centripetal');

/** Heykelleri yere bağlayan tek canlı gölge; ışığın baktığı alan küçük tutulur ki kenarı keskin kalsın. */
function shadows(stage, light, reach, from) {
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
function stand(stage, figure, x, z, [lx, lz], sink = 0.03) {
  figure.node.position.set(x, (stage.floor(x, z) ?? 0) - sink, z);
  figure.node.rotation.set(0, Math.atan2(lx - x, lz - z), 0, 'YXZ');
  if (!figure.node.parent) stage.scene.add(figure.node);
}

/** Yürüyüş: pelerin ayağı örter, adımı omuzların hafif salınımı anlatır. */
function stride(stage, figure, from, to, go, t, sink = 0.03) {
  const x = mix(from[0], to[0], go), z = mix(from[1], to[1], go), moving = ease(go, 0, 0.08) * (1 - ease(go, 0.9, 1));
  figure.node.position.set(x, (stage.floor(x, z) ?? 0) - sink + Math.abs(Math.sin(t * 3.1)) * 0.022 * moving, z);
  figure.node.rotation.z = Math.sin(t * 3.1) * 0.022 * moving;
  return moving;
}

const body = (figure, r = 0.5) => { const p = figure.node.position; return { at: [p.x, p.y + 0.3, p.z], r, tall: 1.4 }; };

/** Kuyunun başı: 3., 5. ve 10. bölümün ortak yeri. */
function atWell(stage, parts, color, water) {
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

export const CHAPTERS = {
  dunyalar: {
    models: ['tur-agac', 'hikaye-dunyalar', 'tur-kuzgun'],
    build(stage, parts) {
      const { scene } = stage;
      Object.assign(stage.view, { fov: 42, wide: 1.05, rise: 0.1 });
      const moon = V(-0.42, 0.42, -1).normalize(), sky = skyDome(moon, 0.05), sea = fjord(moon, 0.05, -1.6);
      scene.add(sky, ridges(7), sea);
      scene.fog = new THREE.Fog(0x050b10, 13, 34);
      nightLights(scene, V(-3, 5, 4), 1.35);
      const back = new THREE.DirectionalLight(0x88b8ff, 1.5);
      back.position.set(4, 3, -5);
      scene.add(back);
      const rise = { value: 6.3 }, clock = { value: 0 };
      const wood = rough([5, 1.7, 5], 9, { rise, clock }, `
        float turn = atan(at.z, at.x), away = length(at.xz);
        float vein = pow(1. - abs(noise(vec2(turn * 5. + at.y * 2.4 + grit(at * 2.2).x * 1.3, at.y * 1.1)) * 2. - 1.), 9.);
        // Öz su kökten dala doğru sürekli yürür.
        float pulse = .35 + .65 * pow(.5 + .5 * sin(clock * 1.1 - at.y * 1.7), 3.);
        totalEmissiveRadiance += vec3(1., .55, .16) * vein * pulse * .34 * smoothstep(-.2, .7, at.y) * smoothstep(3.6, 1.6, away) * smoothstep(rise + .1, rise - .5, at.y);`);
      const tree = mesh(parts.agac.agac, wood);
      stage.grounds.push(tree);
      scene.add(tree, leafCloud(parts.agac.yaprak, rise, clock));
      const pool = new THREE.Mesh(new THREE.CircleGeometry(0.21, 40).rotateX(-Math.PI / 2), waterMaterial(moon, WATER));
      pool.position.set(0.95, -0.02, 1.32);
      const spring = new THREE.PointLight(WATER, 2, 5, 1.6), crown = new THREE.PointLight(0xffb650, 14, 9, 1.3);
      spring.position.set(0.95, 0.5, 1.32);
      crown.position.set(0, 3.1, 0.6);
      const motes = moteCloud(60, 3, 5, 0xffd88a);
      scene.add(pool, spring, crown, motes);

      // Üç kat hâlinde: yukarıda tanrılar ve elfler, ortada insanlar, devler, cüceler, aşağıda buz, ateş ve ölüler.
      const homes = {
        asgard: [0.15, 5.0, 4.0, 1, GOLD, 0.95], vanaheim: [2.25, 4.7, 4.3, 1, 0xd8e07a, 0.85], alfheim: [-1.95, 4.75, 4.2, 1, 0xa8f0ff, 0.85],
        midgard: [0.55, 2.15, 4.7, 2, 0x7ec8ff, 1.0], jotunheim: [2.7, 2.4, 4.9, 2, 0xc8d8f0, 0.95], svartalfheim: [-1.6, 2.0, 4.6, 2, 0xff9a4a, 0.85],
        niflheim: [-0.7, -0.35, 4.6, 3, 0xaee0ff, 0.9], muspelheim: [1.45, -0.4, 4.7, 3, 0xff6a24, 0.9], hel: [3.6, -0.45, 4.8, 3, 0x9db0d8, 0.9],
      };
      const lands = Object.entries(homes).map(([name, [turn, high, far, step, color, size]], i) => {
        const node = new THREE.Group();
        node.position.set(Math.sin(turn) * far, high, Math.cos(turn) * far);
        node.scale.setScalar(size);
        const land = mesh(parts.dunyalar[name], carved(parts.dunyalar[name], { grain: 9, rim: color, edge: 0.3, tone: 1.15 }));
        node.add(land);
        const lights = parts.dunyalar[`${name}-isik`];
        const lit = lights && mesh(lights, new THREE.MeshBasicMaterial({ vertexColors: true, color: 0xffffff }));
        if (lit) node.add(lit);
        const lamp = new THREE.PointLight(color, 0, 3.4, 1.4);
        lamp.position.set(0, 1.0, 0.7);
        node.add(lamp);
        // Dünyayı ağaca bağlayan ışık damarı.
        const start = V(Math.sin(turn) * 0.45, mix(0.7, 3.4, (high + 0.5) / 5.5), Math.cos(turn) * 0.45), end = node.position.clone().add(V(0, -0.25 * size, 0));
        const middle = start.clone().lerp(end, 0.5).add(V(0, step === 3 ? 0.5 : -0.35, 0));
        const thread = new THREE.Mesh(new THREE.TubeGeometry(new THREE.QuadraticBezierCurve3(start, middle, end), 48, 0.016, 6), threadMaterial(color));
        const halo = glow([[0, 0.35, 0]], color, 3.4);
        node.add(halo);
        scene.add(node, thread);
        return { name, node, lamp, lit, halo, thread, step, high, i };
      });
      const by = Object.fromEntries(lands.map((l) => [l.name, l]));
      const bridge = bifrost(by.midgard.node.position, by.asgard.node.position);
      scene.add(bridge);
      const bird = raven(parts.kuzgun), path = curve([[-7, 5.6, 2], [-3, 6.0, 3.4], [0.5, 6.4, 1.2], [2.4, 6.1, -2.2], [-1, 6.3, -3.4], [-3.4, 6.0, -0.5], [0.4, 6.35, 2.4], [6, 6.6, 3]]);
      bird.node.scale.setScalar(0.62);
      scene.add(bird.node);
      const walls = lands.map(({ node }) => ({ at: node.position.toArray(), r: 1.55 }));
      stage.solids.push(...walls, { at: [0, 0, 0], r: 0.9, tall: 2.6 }, { at: [0, 3.5, 0], r: 2.3 });
      const spots = { agac: { at: [0, 2.4, 0], far: 7.5, up: 0.12 } };
      for (const { name, node } of lands) spots[name] = { at: [0, 0.3, 0], on: node, far: 3.0, up: 0.42, yaw: homes[name][0] };
      const front = (name, up, far, turn = 0, lift = 0.15) => { const p = by[name].node.position; return [p.x, p.y + lift, p.z, homes[name][0] + turn, up, far]; };
      return {
        limits: { near: 1.8, far: 14, low: -0.1, high: 0.95 },
        spots,
        shots: [
          [[0, 1.5, 0, -0.95, 0.05, 6.4], [0, 2.6, 0, -0.25, 0.1, 14]],
          [[0.2, 4.6, 0.8, -0.5, 0.2, 9.4], [0.2, 4.7, 1.2, 0.5, 0.26, 8.4]],
          [front('midgard', 0.3, 3.9, -0.35), [0.8, 2.4, 1.2, 1.35, 0.2, 9.4]],
          [[-2.3, -0.1, 2.6, -0.5, 0.26, 5.6], [3.7, -0.1, 0.5, 1.15, 0.24, 5.8]],
          [[0, 3.7, 0, 1.25, 0.05, 8.2], [0, 0.8, 0, 1.2, 0.14, 5.6]],
          [[0, 2.6, 0, 0.3, 0.16, 14], [0.95, 0.1, 1.32, -0.12, 0.4, 2.6]],
        ],
        pose(since, now) {
          clock.value = now;
          sky.material.uniforms.time.value = sea.material.uniforms.time.value = pool.material.uniforms.time.value = motes.material.uniforms.time.value = now;
          sky.material.uniforms.aurora.value = sea.material.uniforms.aurora.value = 0.75 * ease(since(1), 0, 5);
          pool.material.uniforms.glow.value = 0.6 + 1.1 * ease(since(5), 2, 9);
          spring.intensity = 2 + 5 * ease(since(5), 2, 9);
          for (const { node, lamp, lit, halo, thread, step, high, i } of lands) {
            // Anlatılan katın dünyaları parlar, ötekiler sönmeden geride bekler.
            const here = ease(since(step), 0.2, 2.4) * (1 - 0.75 * ease(since(step + 1), 0, 2.5)) + 0.3 * ease(since(5), 0, 3);
            node.position.y = high + Math.sin(now * 0.5 + i * 1.9) * 0.05;
            walls[i].at[1] = node.position.y;
            node.rotation.y = Math.sin(now * 0.13 + i) * 0.35 + i;
            lamp.intensity = 1.2 + 7 * here;
            halo.material.uniforms.power.value = 0.05 + 0.13 * here;
            thread.material.uniforms.time.value = now;
            thread.material.uniforms.power.value = 0.16 + 0.9 * here;
            lit?.material.color.setScalar(0.75 + 0.5 * here + 0.14 * Math.sin(now * 3.1 + i));
          }
          bridge.material.uniforms.time.value = now;
          bridge.material.uniforms.power.value = 0.18 + 0.75 * ease(since(2), 4, 9) * (1 - 0.6 * ease(since(3), 0, 3));
          bird.follow(path, (now * 0.035) % 1, now, 6.2);
        },
      };
    },
  },

};

/** Ağaçtan dünyaya akan ışık: damar boyunca yürüyen parıltılar. */
function threadMaterial(color) {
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
function bifrost(from, to) {
  const start = from.clone().add(V(0, 0.15, 0)), end = to.clone().add(V(0, 0.05, 0.5));
  const path = new THREE.CubicBezierCurve3(start, start.clone().add(V(1.5, 1.6, 1.6)), end.clone().add(V(1.6, -0.4, 1.5)), end);
  const points = path.getPoints(70), place = [], uv = [], index = [];
  points.forEach((p, i) => {
    const t = path.getTangent(i / 70), side = V(0, 1, 0).cross(t).normalize().multiplyScalar(0.17);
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
