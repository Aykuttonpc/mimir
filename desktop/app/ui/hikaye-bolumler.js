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

/** Elden ağza giden boynuz: `side` tutan kolun yönüdür; içilen yer dar ucu değil geniş ağzıdır. */
function drinkingHorn(part, figure, side) {
  const node = mesh(part, carved(part, { grain: 40 })), cup = new THREE.Group();
  node.castShadow = true;
  cup.add(node);
  figure.node.add(cup);
  const turn = new THREE.Quaternion(), rest = V(), lips = V(), rim = V(0.475, 0.165, 0);
  const x = V(-0.8 * side, 0.05, -0.6).normalize(), y = V(0, 0.55, -0.83), z = x.clone().cross(y).normalize();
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
function ringing(color, count = 5) {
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

  kuyu: {
    models: ['tur-kuyu', 'hikaye-mimir', 'hikaye-odin', 'hikaye-boynuz'],
    build(stage, parts) {
      const well = atWell(stage, parts, WATER, WATER), { scene } = stage;
      const mimir = statue(parts.mimir), odin = statue(parts.odin, { eyes: 0x8fc4ff, rim: 0xa8ccff });
      const seat = [-1.42, -0.8], far = [6.4, 4.6], near = [3.6, 2.3];
      stand(stage, mimir, ...seat, [0.5, 0.25]);
      stand(stage, odin, ...far, [0, 0]);
      const wall = body(mimir, 0.45), guest = body(odin), ground = mimir.node.position.y;
      stage.solids.push(wall, guest);
      mimir.find('boynuz').visible = false;
      const horn = drinkingHorn(parts.boynuz.boynuz, mimir, -1), hold = V(0.13, -0.08, 0.27), tip = V(), waves = ringing(GOLD), dawn = new THREE.DirectionalLight(0xffb070, 0);
      dawn.position.set(5, 1.6, -4);
      const drops = glow(Array.from({ length: 16 }, (_, i) => [Math.sin(i * 2.4) * 0.05, -i * 0.028, Math.cos(i * 2.4) * 0.05]), 0x8fdcff, 0.07);
      scene.add(waves.node, dawn, drops);
      const cold = new THREE.Color(0xb9d3f5), warm = new THREE.Color(0xffc9a0);
      return {
        limits: { near: 1.1, far: 7.5, low: -0.02, high: 1.42 },
        spots: {
          kuyu: { at: [0, 0.05, 0], far: 3.2, up: 1.1 },
          boynuz: { at: [-0.24, 1.2, 0.36], on: mimir.node, far: 1.9, up: 0.2 },
          mimir: { at: [0, 1.55, 0.1], on: mimir.node, far: 2.0, up: 0.08, yaw: 1.05 },
        },
        shots: [
          [[0, 0.5, 0, -0.5, 0.5, 6.2], [-0.8, 0.95, -0.4, 0.35, 0.16, 4.2]],
          [[-1.4, 1.35, -0.75, 1.75, 0.1, 2.9], [-1.4, 1.45, -0.75, 0.75, 0.03, 2.3]],
          [[-0.7, 0.75, -0.4, 0.15, 0.2, 4.4], [-1.2, 1.2, -0.65, 0.5, 0.08, 2.9]],
          [[-0.6, 0.7, -0.3, 0.9, 0.34, 4.6], [-0.4, 0.6, -0.2, -0.35, 0.3, 5.4]],
          [[-1.1, 1.3, -0.5, 0.55, 0.1, 2.4], [-0.5, 1.1, -0.2, 0.1, 0.24, 5.6]],
          [[-0.6, 1.2, -0.3, -1.9, 0.14, 4.6], [0.7, 0.95, 0.5, -1.2, 0.17, 6.4]],
        ],
        pose(since, now) {
          // Bir günün işi: eğil, doldur, doğrul, iç. 4. adımda günler peş peşe geçer.
          const morning = since(2), days = since(3), day = days > 0 ? days % 6.4 + 1.6 : morning * 0.75;
          const bow = ease(day, 0.8, 2.8) * (1 - ease(day, 3.6, 5.2)), sip = ease(day, 4.8, 6.1) * (1 - ease(day, 7.2, 8)) * (1 - ease(since(4), 0, 1));
          const low = morning > 0 && since(4) < 0 ? bow : 0, hit = day - 2.5;
          const call = since(4), lift = ease(call, 1, 3.5) * (1 - ease(since(5), 0, 2)), meet = ease(since(5), 3, 6);
          const sun = days > 0 ? (0.55 + 0.45 * Math.cos((days % 6.4) / 6.4 * 6.283)) * (1 - ease(call, 0, 2)) : ease(morning, -1, 5);

          mimir.node.position.y = ground - 0.40 * low;
          mimir.node.rotation.x = 0.36 * low;
          mimir.head.rotation.set(0.36 * (1 - low) * (1 - lift) * (1 - meet) - 0.2 * sip + 0.02 * Math.sin(now * 0.5), 0.09 * Math.sin(now * 0.31) + 0.45 * meet, 0);
          mimir.right.rotation.set(0.42 * low - 1.02 * sip - 0.6 * lift, 0.34 * sip + 0.15 * lift, 0);
          mimir.left.rotation.x = 0.15 * low;
          mimir.breathe(now);
          mimir.node.updateMatrixWorld(true);
          wall.at[1] = mimir.node.position.y + 0.3;

          well.pose(now, { hit: morning > 0 && call < 0 && hit > 0 ? hit : now % 6.5 - 0.4, glow: 0.42 + 0.35 * low, runes: 0.35 + 0.75 * ease(since(1), 0, 4), motes: 0.35 + 0.5 * low, open: 0, gaze: 0 });
          well.moon.color.lerpColors(cold, warm, sun);
          well.moon.intensity = 3.2 + 0.8 * sun;
          well.lamp.intensity = 6 + 3 * sun;
          dawn.intensity = 2.6 * sun;

          horn.pose(mimir.right, hold, 2.6, ease(sip, 0.25, 1));
          mimir.right.localToWorld(tip.set(0.02, -0.12, 0.42));
          drops.position.copy(tip);
          drops.material.uniforms.power.value = 0.9 * ease(hit, 0.3, 0.8) * (1 - ease(hit, 1.2, 2.6)) * (morning > 0 && call < 0 ? 1 : 0);
          waves.pose(tip, call - 3.2, 0.8 * (1 - ease(since(5), 0, 2)));

          const go = ease(since(5), -2, 11);
          stride(stage, odin, far, near, go, now);
          odin.head.rotation.x = 0.12;
          odin.breathe(now, 1);
          odin.node.visible = since(5) > -2.4;
          guest.at[0] = odin.node.position.x;
          guest.at[2] = odin.node.position.z;
        },
      };
    },
  },

  bedel: {
    models: ['tur-kuyu', 'hikaye-odin', 'hikaye-mimir', 'hikaye-boynuz'],
    build(stage, parts) {
      const well = atWell(stage, parts, GOLD, 0x3d8fc4), { scene } = stage;
      const mimir = statue(parts.mimir), odin = statue(parts.odin, { eyes: 0x8fc4ff, rim: 0xa8ccff });
      const seat = [-1.72, -0.95], place = [1.78, 0.35], far = [4.2, 2.1];
      stand(stage, mimir, ...seat, [0.5, 0.2]);
      stand(stage, odin, ...place, [-0.6, -0.35]);
      stage.solids.push(body(mimir), body(odin));
      const spark = glow([[0, 0, 0]], 0xffdf9a, 0.55), trail = glow(Array.from({ length: 26 }, (_, i) => [0, i * 0.02, 0]), 0xffc65c, 0.12);
      const carry = new THREE.PointLight(0xffc65c, 0, 4, 1.6);
      const cup = drinkingHorn(parts.boynuz.boynuz, odin, 1), grip = V(-0.02, -0.26, 0.26);
      scene.add(spark, trail, carry);
      const eyeOf = V(), palm = V(), at = V();
      const given = mimir.find('boynuz');
      return {
        limits: { near: 1.1, far: 7.5, low: -0.02, high: 1.42 },
        spots: {
          goz: { at: [0, 0.05, 0], far: 3.1, up: 1.3 },
          boynuz: { at: [-0.24, 1.2, 0.36], on: mimir.node, far: 1.9, up: 0.2 },
          mizrak: { at: [-0.36, 1.9, 0.3], on: odin.node, far: 2.4, up: 0.12 },
          mimir: { at: [0, 1.55, 0.1], on: mimir.node, far: 2.0, up: 0.08, yaw: 1.05 },
        },
        shots: [
          [[0.4, 0.85, 0.1, 0.75, 0.16, 7.0], [0.15, 0.95, 0, 0.2, 0.15, 5.4]],
          [[-1.45, 1.3, -0.8, 0.95, 0.08, 3.3], [-1.55, 1.4, -0.85, 0.72, 0.04, 2.5]],
          [[1.3, 1.35, 0.3, -1.0, 0.08, 3.4], [1.0, 1.05, 0.2, -0.8, 0.26, 3.7]],
          [[1.5, 1.5, 0.25, -1.05, 0.1, 2.5], [0.45, 0.7, 0.1, -0.5, 0.5, 4.6]],
          [[0, 0, 0, -0.1, 1.28, 3.5], [-0.35, 0.65, -0.2, 0.35, 0.42, 4.6]],
          [[1.5, 1.45, 0.3, -0.95, 0.08, 2.7], [0, 0.95, 0, -0.1, 0.2, 6.4]],
        ],
        pose(since, now) {
          const give = since(3), take = since(4), drink = since(5);
          // Göz: yüzden avuca, avuçtan suya.
          const shut = ease(give, 1.4, 2.6), fall = Math.min(1, Math.max(0, (give - 6.2) / 1.1)), hit = give - 7.3;
          const open = ease(hit, 0.5, 2.2);
          const deep = ease(hit, 0, 1.5);
          well.pose(now, { hit: hit > 0 ? hit : now % 6.5 - 0.4, glow: 0.16 + 0.34 * deep, runes: ease(give, 7.4, 11) * 1.1, motes: 0.25 + 0.5 * deep, open, gaze: Math.sin(now * 0.7) * 0.07 * open });
          well.lamp.intensity = 7;

          const walk = ease(since(0), -1.5, 6.5), moving = stride(stage, odin, far, place, walk, now);
          const bend = ease(since(2), 0.5, 3.2) * (1 - ease(give, 0, 1.6)) + 0.55 * ease(give, 5, 6.2) * (1 - ease(take, 1, 4));
          odin.node.rotation.x = 0.13 * bend;
          odin.head.rotation.set(0.42 * bend - 0.12 * ease(drink, 1.5, 4) + 0.06 * Math.sin(now * 0.4) * (1 - moving), 0.12 * Math.sin(now * 0.23), 0);
          const reach = ease(give, 1.0, 2.6) * (1 - ease(give, 3.4, 5.6)), out = ease(give, 3.6, 5.8) * (1 - ease(give, 7.6, 10));
          const sip = ease(drink, 1, 3.6);
          odin.left.rotation.set(-1.25 * reach - 0.35 * out - 1.05 * sip, -0.5 * reach - 0.55 * sip, 0);
          odin.right.rotation.x = 0.03 * Math.sin(now * 3.1) * moving;
          odin.breathe(now, 1, [0, shut]);

          const greet = ease(since(0), 5, 8), low = ease(take, 2, 4.5) * (1 - ease(take, 6, 8.5)), hold = ease(take, 7, 10) * (1 - ease(drink, 0, 1.6));
          mimir.head.rotation.set(0.38 * (1 - greet) + 0.3 * low + 0.2 * ease(hit, 0, 2) * (1 - ease(take, 6, 8)), 0.1 * Math.sin(now * 0.31), 0);
          mimir.right.rotation.set(0.5 * low - 0.35 * hold, 0.35 * hold, 0);
          mimir.node.rotation.x = 0.10 * low + 0.05 * hold;
          mimir.breathe(now);
          given.visible = drink < 0.4;
          cup.node.visible = !given.visible;
          cup.pose(odin.left, grip, -0.5, ease(sip, 0.3, 1));

          odin.head.localToWorld(eyeOf.set(0.045, 0.165, 0.13));
          odin.left.localToWorld(palm.set(0.035, -0.30, 0.36));
          const down = ease(give, 2.4, 4.6);
          at.lerpVectors(eyeOf, palm, down);
          at.y += Math.sin(down * Math.PI) * 0.08;
          if (fall > 0) at.set(mix(palm.x, 0, fall), mix(palm.y, 0, fall * fall) + Math.sin(fall * Math.PI) * 0.35, mix(palm.z, 0, fall));
          const seen = ease(give, 1.6, 2.6) * (fall < 1 ? 1 : 0);
          spark.position.copy(at);
          trail.position.copy(at);
          spark.material.uniforms.power.value = seen * (0.85 + 0.15 * Math.sin(now * 9));
          trail.material.uniforms.power.value = seen * fall * 0.5;
          carry.position.copy(at);
          carry.intensity = 0.9 * seen;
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
