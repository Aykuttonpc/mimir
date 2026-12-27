import * as THREE from './three/three.module.min.js';
import { ease, glow, mesh, mix, moteCloud, raven, rough, waterMaterial } from './tur-sahne.js';
import { carved, statue } from './hikaye-heykel.js';
import { GOLD, V, WATER, atWell, bifrost, body, curve, drinkingHorn, flame, lampAt, openNight, ringing, runeMaterial, shadows, solid, stand, stride, threadMaterial, worldTree } from './hikaye-arac.js';

/* Kökler, yolculuk, savaş, baş, kuzgunlar, Ragnarök ve bugün. Yerleri ayrı sahnelerdir; kesme siyahtan geçer. */

const ODIN = { eyes: 0x8fc4ff, rim: 0xa8ccff };
// Beşinci bölümden sonra Odin tek gözle bakar.
const GIVEN = [0, 1];
const polar = (turn, far, y) => [Math.sin(turn) * far, y, Math.cos(turn) * far];

/** Bir ışığın gölgesini yürüyen heykelin üstünde tutar. */
function follow(light, x, z, from) {
  light.target.position.set(x, 0, z);
  light.position.set(x + from[0], from[1], z + from[2]);
  light.target.updateMatrixWorld();
}

/** Adım adım yer değiştiren heykel. marks: [adım, gecikme, süre, [x, z], [bakılan x, z]]; ilki başlangıçtır. */
function travel(stage, figure, marks, since, now, sink = 0.03) {
  let [, , , at, look] = marks[0], go = 1, from = at, turn = Math.atan2(look[0] - at[0], look[1] - at[1]);
  for (const [step, wait, time, to, face] of marks.slice(1)) {
    const x = ease(since(step) - wait, 0, time);
    if (x <= 0) break;
    const target = Math.atan2(face[0] - to[0], face[1] - to[1]), way = Math.hypot(to[0] - at[0], to[1] - at[1]) > 0.2 ? Math.atan2(to[0] - at[0], to[1] - at[1]) : target;
    turn = swing(swing(turn, way, ease(x, 0, 0.15)), target, ease(x, 0.8, 1));
    from = at;
    go = x;
    at = to;
  }
  const moving = stride(stage, figure, from, at, go, now, sink) * (Math.hypot(at[0] - from[0], at[1] - from[1]) > 0.2 ? 1 : 0);
  figure.node.rotation.y = turn;
  return moving;
}

function swing(from, to, x) {
  const d = to - from;
  return from + (d - 2 * Math.PI * Math.round(d / (2 * Math.PI))) * x;
}

/** Elden saçılan su damlaları. */
function spray(count, color, size) {
  const node = glow(Array.from({ length: count }, () => [0, 0, 0]), color, size), place = node.geometry.attributes.position;
  return {
    node,
    pose(from, to, t, power) {
      for (let i = 0; i < count; i++) {
        const x = Math.min(1.1, Math.max(0, t / 1.5 - i * 0.012)), off = (k) => Math.sin(i * k) * 0.45 * x;
        place.setXYZ(i, mix(from.x, to.x, x) + off(12.9), mix(from.y, to.y, x) + Math.sin(x * Math.PI) * 0.9 + off(7.3) * 0.7, mix(from.z, to.z, x) + off(4.1));
      }
      place.needsUpdate = true;
      node.material.uniforms.power.value = power;
    },
  };
}

const pond = (scene, moon, at, r, color) => {
  const node = new THREE.Mesh(new THREE.CircleGeometry(r, 48).rotateX(-Math.PI / 2), waterMaterial(moon, color));
  node.position.set(...at);
  scene.add(node);
  return node.material.uniforms;
};

// Patikanın ortası; modelin eğrisiyle aynıdır.
const lane = (z) => 1.25 * Math.sin(z * 0.3) * (z > -11 ? 1 : Math.max(0, (z + 15) / 4));

const kokler = {
  models: ['tur-agac', 'hikaye-kokler', 'hikaye-norn', 'hikaye-mimir'],
  build(stage, parts) {
    const { scene } = stage, land = parts.kokler;
    Object.assign(stage.view, { fov: 42, wide: 1.05 });
    const night = openNight(stage, { fog: [14, 38] });
    shadows(stage, night.light, 9, [-4, 7, 5]);
    const { tree, leaves, clock } = worldTree(parts.agac, 17);
    const ground = ['urd', 'buz', 'mimirin'].map((name) => solid(land[name], rough([4, 4, 4], 40)));
    stage.grounds.push(tree, ...ground);
    tree.receiveShadow = true;
    scene.add(tree, leaves, solid(land.kok, rough([5, 2, 5], 26)), ...ground);
    const W = { urd: [-0.95, 6.3, 1.15], mimir: [0.32, 5.9, -0.15], buz: [1.75, 6.9, -0.85] };
    const at = Object.fromEntries(Object.entries(W).map(([name, [turn, far, y]]) => [name, polar(turn, far, y)]));
    const near = (name, turn, far, lift = 0) => { const [x, y, z] = at[name], a = W[name][0] + turn; return [x + Math.sin(a) * far, y + lift, z + Math.cos(a) * far]; };
    const water = {
      urd: pond(scene, night.moon, near('urd', 0, 0, 0.1), 0.78, 0xa8e8ff), mimir: pond(scene, night.moon, near('mimir', 0, 0, 0.1), 0.74, WATER),
      buz: pond(scene, night.moon, near('buz', 0, 0, 0.1), 0.72, 0x5fb0e0),
    };
    const lamps = { urd: lampAt(scene, 0xffe2b8, 0, 6, near('urd', 0.6, 0.9, 1.7)), mimir: lampAt(scene, WATER, 0, 6, near('mimir', 0, 0, 0.8)), buz: lampAt(scene, 0x8fd0ff, 0, 7, near('buz', 0.3, 0.8, 1.4)) };
    const crown = lampAt(scene, 0xffb650, 12, 10, [0, 3.1, 0.6]);

    const norns = [[-0.75, 1.22, 0xffd9a8, 1.1], [0.55, 1.25, 0xbfe0ff, 1.0], [2.15, 1.2, 0xe0c8ff, 0.75]].map(([turn, far, rim, tone], i) => {
      const figure = statue(parts.norn, { rim, tone, eyes: 0xbfe6ff }), [x, , z] = near('urd', turn, far);
      figure.size = 0.62 + i * 0.02;
      stand(stage, figure, x, z, [at.urd[0], at.urd[2]], 0.02);
      return figure;
    });
    const swans = [0, Math.PI].map((phase) => {
      const node = new THREE.Group();
      node.add(solid(land.kugu, carved(land.kugu, { rim: 0xdff2ff, tone: 1.25 })));
      node.scale.setScalar(0.52);
      scene.add(node);
      return { node, phase };
    });
    const old = statue(parts.mimir);
    old.size = 0.66;
    { const [x, , z] = near('mimir', -1.2, 1.28); stand(stage, old, x, z, [at.mimir[0], at.mimir[2]], 0.02); }

    const scales = carved(land.ejder, { grain: 26, rim: 0x9fe0c8, edge: 0.6, tone: 1.35 });
    scene.add(solid(land.ejder, scales));
    const jaw = new THREE.Group(), pivot = V(...land['ejder-bas'].pivot), nod = V(Math.cos(1.75), 0, -Math.sin(1.75));
    jaw.position.copy(pivot);
    for (const [name, material] of [['ejder-bas', carved(land['ejder-bas'], { grain: 26, rim: 0x9fe0c8, edge: 0.6, tone: 1.35 })], ['ejder-goz', new THREE.MeshBasicMaterial({ color: 0xffb04a })]]) {
      const piece = mesh(land[name], material);
      piece.position.sub(pivot);
      jaw.add(piece);
    }
    scene.add(jaw);
    // Hvergelmir'den denize inen ırmaklar.
    const rivers = [-1.5, -0.7, 0.1, 0.9, 1.7].map((turn, i) => {
      const line = curve([near('buz', turn, 0.8, 0.14), near('buz', turn + 0.15, 1.35, 0.13), near('buz', turn + 0.05, 1.98, -0.02), near('buz', turn, 2.35, -0.72), near('buz', turn - 0.25, 5 + i % 2, -0.74)]);
      const node = new THREE.Mesh(new THREE.TubeGeometry(line, 60, 0.022, 6), threadMaterial(0x7cc8ff));
      scene.add(node);
      return node.material.uniforms;
    });
    const drops = spray(40, 0xe8f8ff, 0.16), cold = moteCloud(50, 1.7, 2.0, 0xbfe6ff), motes = moteCloud(60, 4, 5, 0xffd88a), spoon = V(), bark = V(-0.35, 2.7, 0.45);
    cold.position.set(...at.buz);
    drops.node.renderOrder = cold.renderOrder = motes.renderOrder = 2;
    scene.add(drops.node, cold, motes);
    stage.solids.push({ at: [0, 0, 0], r: 0.9, tall: 2.6 }, { at: [0, 3.5, 0], r: 2.1 }, ...norns.map((n) => ({ at: n.node.position.toArray(), r: 0.35, tall: 0.9 })), { at: old.node.position.toArray(), r: 0.35, tall: 0.9 },
      ...Object.values(at).map(([x, y, z]) => ({ at: [x, y - 1.6, z], r: 1.7, tall: 0.3 })));
    const look = (name, turn, up, far, lift = 0.4) => [...near(name, 0, 0, lift), W[name][0] + turn, up, far];
    const over = (name, x, lift) => { const p = at[name]; return [p[0] * x, p[1] + lift, p[2] * x]; };
    return {
      limits: { near: 1.4, far: 17, low: -0.08, high: 1.2 },
      spots: {
        urd: { at: near('urd', 0, 0, 0.15), far: 4, up: 0.5, yaw: -0.6 },
        hvergelmir: { at: near('buz', 0, 0, 0.15), far: 4.2, up: 0.5, yaw: 1.9 },
        mimir: { at: near('mimir', 0, 0, 0.15), far: 3.8, up: 0.5, yaw: 0.6 },
        kok: { at: [polar(0.36, 2.6, 1.5)[0], 1.35, polar(0.36, 2.6, 0)[2]], far: 4.6, up: 0.15, yaw: 0.9 },
      },
      shots: [
        [[0, 2.4, 0, 0.1, 0.1, 9], [0.3, 1.0, 1.2, 0.5, 0.24, 15.5]],
        [look('urd', -0.9, 0.42, 6.2), look('urd', 0.35, 0.26, 3.9, 0.55)],
        [look('urd', 0.95, 0.2, 3.6, 0.6), [...over('urd', 0.5, 1.1), 0.35, 0.12, 8.6]],
        [look('buz', 0.8, 0.3, 7, 0.6), look('buz', -0.95, 0.16, 5.0, 0.85)],
        [look('mimir', 0.7, 0.16, 7, 0.9), look('mimir', -0.25, 0.42, 3.7, 0.3)],
        [[0, 1.2, 0, 1.35, 0.3, 12], [0.2, 1.5, 0.8, 0.2, 0.42, 16]],
      ],
      pose(since, now) {
        const on = (step, wait = 0) => ease(since(step) - wait, 0, 2.5) * (1 - 0.65 * ease(since(step + 1), 0, 2.5));
        const light = { urd: Math.max(on(1), on(2)), buz: on(3), mimir: on(4) }, end = ease(since(5), 0, 3);
        clock.value = now;
        night.pose(now, 0.35 + 0.4 * end);
        crown.intensity = 12 + 5 * ease(since(2), 8, 12);
        for (const name of ['urd', 'mimir', 'buz']) {
          const power = Math.max(light[name], 0.8 * end);
          Object.assign(water[name].time, { value: now });
          water[name].glow.value = 0.2 + (name === 'buz' ? 0.3 : 0.7) * power;
          lamps[name].intensity = 0.8 + 3.4 * power;
        }
        water.urd.hit.value = now % 7 - 0.4;
        water.mimir.hit.value = now % 9 - 0.4;
        // Kaynayan pınar durmadan halkalanır.
        water.buz.hit.value = now % 1.7 - 0.2;
        cold.material.uniforms.time.value = now * 2.4;
        cold.material.uniforms.power.value = 0.3 + 0.6 * light.buz;
        motes.material.uniforms.time.value = now;
        for (const river of rivers) { river.time.value = now * 0.8; river.power.value = 0.25 + 1.0 * light.buz + 0.3 * end; }

        const care = since(2), day = care > 0 ? care % 7.5 : -1;
        norns.forEach((figure, i) => {
          const own = i === 1 ? day : -1, dip = ease(own, 0.3, 1.7) * (1 - ease(own, 2.2, 3.2)), cast = ease(own, 3.1, 3.7) * (1 - ease(own, 4.8, 6.4));
          figure.node.rotation.x = 0.3 * dip;
          const facing = Math.atan2(at.urd[0] - figure.node.position.x, at.urd[2] - figure.node.position.z), away = Math.atan2(-figure.node.position.x, -figure.node.position.z);
          figure.node.rotation.y = swing(facing, away, own > 0 ? ease(own, 2.2, 3.3) * (1 - ease(own, 5.4, 7.2)) : 0);
          figure.right.rotation.x = 0.5 * dip - 1.5 * cast + 0.05 * Math.sin(now * 0.7 + i);
          figure.head.rotation.set(0.22 - 0.45 * cast + 0.1 * dip, 0.16 * Math.sin(now * 0.27 + i * 2), 0);
          figure.breathe(now, i);
        });
        norns[1].node.updateMatrixWorld(true);
        norns[1].right.localToWorld(spoon.set(0, -0.1, 0.5));
        drops.pose(spoon, bark, day - 3.4, ease(day, 3.4, 3.7) * (1 - ease(day, 5, 5.9)));
        swans.forEach(({ node, phase }, i) => {
          const a = now * 0.13 + phase, r = 0.42;
          node.position.set(at.urd[0] + Math.sin(a) * r, at.urd[1] + 0.09 + Math.sin(now * 1.1 + i) * 0.004, at.urd[2] + Math.cos(a) * r);
          node.rotation.y = a;
        });
        jaw.quaternion.setFromAxisAngle(nod, 0.10 * Math.sin(now * 1.9) * (0.4 + 0.6 * light.buz) - 0.05);
        old.head.rotation.set(0.32, 0.08 * Math.sin(now * 0.3), 0);
        old.breathe(now, 5);
      },
    };
  },
};

const yolculuk = {
  models: ['hikaye-odin', 'hikaye-taht', 'hikaye-yol', 'hikaye-mimir', 'tur-agac', 'tur-kuyu'],
  build(stage, parts) {
    // Taht
    stage.place([0]);
    const high = throne(stage, parts), ruler = statue(parts.odin, ODIN);
    sit(high, ruler);

    // Patika
    stage.place([1, 2, 4, 5]);
    Object.assign(stage.view, { fov: 40, rise: 0.08 });
    const wood = forest(stage, parts), odin = statue(parts.odin, ODIN), old = statue(parts.mimir);
    const { scene } = stage, back = body(odin, 0.42);
    stand(stage, odin, lane(8), 8, [0, 0]);
    stand(stage, old, -1.75, -15.75, [0.4, -14.6]);
    stage.solids.push(back, body(old));
    const lamp = lampAt(scene, 0xffc890, 2.2, 6, [0, 2, 8]);
    const walk = [[1, 8.6, 4.4], [2, 4.4, 0.4], [4, -2.6, -7.6], [5, -8.2, -12.4]];

    // Rüzgârlı ağaç
    stage.place([3]);
    Object.assign(stage.view, { fov: 40, rise: 0.08 });
    const night = openNight(stage, { fog: [10, 30] }), hung = statue(parts.odin, ODIN);
    const { tree, leaves, clock } = worldTree(parts.agac);
    stage.grounds.push(tree);
    tree.receiveShadow = tree.castShadow = true;
    shadows(stage, night.light, 4, [-3, 5, 5.5]);
    const rope = new THREE.Mesh(new THREE.CylinderGeometry(0.014, 0.014, 2.1, 6), new THREE.MeshStandardMaterial({ color: 0x8a7350, roughness: 1 }));
    const runes = mesh(parts.kuyu.run, runeMaterial(GOLD)), ring = new THREE.Group(), under = lampAt(stage.scene, 0xffb84a, 0, 5, [-0.9, 0.7, 2.0]), motes = moteCloud(70, 2.4, 4.6, 0xbfdcff);
    ring.add(runes);
    ring.scale.setScalar(1.15);
    hung.size = 0.6;
    hung.find('mizrak').visible = false;
    stage.scene.add(tree, leaves, hung.node, rope, ring, motes);
    stage.solids.push({ at: [0, 0, 0], r: 0.85, tall: 3 }, { at: [0, 3.9, 0], r: 1.8 });

    const eye = (z, lift, turn, up, far, side = 0) => [lane(z) + side, lift, z, turn, up, far], road = [1, 2, 4, 5];
    return {
      limits: { near: 1.3, far: 9, low: -0.05, high: 1.1 },
      spots: {
        mizrak: { at: [-0.36, 1.9, 0.3], on: odin.node, far: 2.4, up: 0.12, steps: road },
        tas: { at: [lane(-1.2) + 1.45, 1.2, -1.2], far: 2.8, up: 0.1, yaw: -0.8, steps: road },
        odin: { at: [0, 1.5, 0.1], on: odin.node, far: 2.4, up: 0.08, steps: road },
      },
      shots: [
        [[0, 1.6, 0, -0.75, 0.05, 6.4], [0, 1.75, 0.1, 0.3, 0.04, 3.2]],
        [eye(8.0, 1.2, 2.75, 0.1, 4.6), eye(4.2, 1.35, 2.35, 0.06, 3.3)],
        [eye(3.2, 1.2, 1.05, 0.1, 4.2), eye(0, 1.3, -0.5, 0.12, 4.4)],
        [[0, 1.9, 0.6, 0.75, 0.02, 5.2], [0.1, 0.85, 0.8, -0.3, 0.52, 4.4]],
        [eye(-2.8, 1.5, 0.05, 0.1, 5.0), eye(-9.4, 1.0, 0.1, 0.12, 5.2)],
        [eye(-10.4, 1.2, 0.35, 0.16, 5.4), [-0.4, 0.8, -14.2, 0.75, 0.2, 5.0]],
      ],
      pose(since, now, story) {
        const step = story.step, x = Math.min(1, Math.max(0, story.at / story.lengths[step]));
        if (step === 0) {
          high.pose(now, 0.8);
          ruler.head.rotation.set(0.06, 0.5 * Math.sin(now * 0.33), 0);
          ruler.breathe(now, 1);
        } else if (step === 3) {
          const t = since(3), length = story.lengths[3], seen = ease(t, length * 0.45, length * 0.72), fall = ease(t, length - 3.4, length - 2.5);
          // Dokuz gece peş peşe geçer.
          const dark = 0.5 + 0.5 * Math.cos(Math.min(9, t * 0.75) * 6.283);
          clock.value = now;
          night.pose(now, 0.3 + 0.4 * dark);
          night.light.intensity = 1.5 + 2.2 * dark;
          const y = mix(0.98, -0.12, fall * fall), sway = Math.sin(now * 1.1) * 0.035 * (1 - fall);
          hung.node.position.set(0.12 + sway * 2, y, 0.98 + 0.3 * fall);
          hung.node.rotation.set(0.08 + 0.12 * fall, 0.05 * Math.sin(now * 0.8), sway);
          hung.head.rotation.set(0.55 - 0.1 * seen + 0.05 * Math.sin(now * 0.9), 0.1 * Math.sin(now * 0.5), 0);
          hung.right.rotation.set(-0.15 - 1.0 * seen, 0, -0.7 * (1 - seen));
          hung.left.rotation.set(-0.15 - 1.0 * seen, 0, 0.7 * (1 - seen));
          hung.breathe(now, 1);
          rope.position.set(sway * 1.5, y + 1.05 + 1.02, 0.86);
          rope.rotation.x = -0.1;
          rope.visible = fall < 0.05;
          ring.visible = seen > 0.02;
          ring.position.y = 0.02 + 0.2 * seen;
          ring.rotation.y = now * 0.07;
          runes.material.uniforms.lit.value = 1.1 * seen;
          runes.material.uniforms.clock.value = now;
          under.intensity = 2.2 * seen;
          motes.material.uniforms.time.value = now * 2.2;
        } else {
          const [, from, to] = walk.find(([n]) => n === step), go = x * x * (3 - 2 * x) * 0.4 + x * 0.6, z = mix(from, to, go), slow = step === 5 ? 1 - ease(x, 0.75, 1) : 1;
          const p = odin.node.position, ahead = z - 0.4;
          p.set(lane(z), (stage.floor(lane(z), z) ?? 0) - 0.03 + Math.abs(Math.sin(now * 3.1)) * 0.022 * slow, z);
          odin.node.rotation.set(0, Math.atan2(lane(ahead) - lane(z), -0.4), Math.sin(now * 3.1) * 0.022 * slow, 'YXZ');
          odin.head.rotation.set(0.1, 0.22 * Math.sin(now * 0.4) * slow, 0);
          odin.right.rotation.x = 0.05 * Math.sin(now * 3.1) * slow;
          odin.breathe(now, 1);
          back.at = [p.x, p.y + 0.3, p.z];
          lamp.position.set(p.x + 1.2, p.y + 2.3, p.z - 1.4);
          old.head.rotation.set(0.34 * (1 - ease(since(5), 7, 10)), 0.5 * ease(since(5), 7, 10), 0);
          old.breathe(now, 3);
          wood.pose(now, z, step === 5 ? 1 : 0.55);
          follow(wood.light, p.x, p.z, wood.from);
        }
      },
    };
  },
};

/** Hlidskjalf: kayalık tepe, taht ve iki ateş; altında açık deniz. */
function throne(stage, parts, sea = -5.4) {
  const { scene } = stage;
  Object.assign(stage.view, { fov: 40, rise: 0.09 });
  const night = openNight(stage, { sea, fog: [12, 40], moon: V(-0.5, 0.34, -1) }), rock = solid(parts.taht.taht, carved(parts.taht.taht, { grain: 9, edge: 0.3, tone: 1.15 }));
  shadows(stage, night.light, 4.2, [-4, 7, 5]);
  scene.add(rock);
  stage.grounds.push(rock);
  const fires = [-1, 1].map((side) => flame(scene, [side * 1.95, 2.12, -0.95], 1.5, 7)), front = lampAt(scene, 0xffd0a0, 3.5, 7, [1.4, 2.6, 3]);
  const motes = moteCloud(50, 3.2, 4, 0xffd88a);
  scene.add(motes);
  return {
    ...night, front, scene, stage, knees: solid(parts.taht.diz, carved(parts.taht.diz, { rim: 0xa8ccff })),
    pose(now, aurora) {
      night.pose(now, aurora);
      fires.forEach((fire, i) => fire(now + i * 3));
      motes.material.uniforms.time.value = now;
    },
  };
}

/** Odin'i tahta oturtur: heykel alçalır, dizlerini ayrı örtü çizer. */
function sit(high, odin) {
  odin.node.position.set(0, 0.02, -0.1);
  high.scene.add(odin.node, high.knees);
  high.stage.solids.push({ at: [0, 0.6, 0], r: 0.75, tall: 1.6 });
}

/** Çamların arasındaki patika ve ucundaki kuyu. */
function forest(stage, parts) {
  const { scene } = stage, { yol } = parts, from = [-5, 9, 4];
  const night = openNight(stage, { sea: null, fog: [5, 24], power: 1.5, tall: 11 });
  shadows(stage, night.light, 5, from);
  night.light.shadow.camera.far = 30;
  const ground = solid(yol.yer, rough([3, 3, 3], 90)), stones = solid(yol.tas, rough([6, 6, 6], 90)), needles = solid(yol.cam, rough([5, 2.5, 5], 90)), blades = mesh(yol.ot, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.95, side: THREE.DoubleSide }));
  needles.material.side = THREE.DoubleSide;
  blades.receiveShadow = true;
  stage.grounds.push(ground);
  const runes = mesh(yol.run, runeMaterial(WATER)), water = pond(scene, night.moon, [0, 0.16, -15], 1.15, WATER);
  const well = lampAt(scene, WATER, 10, 11, [0, 1.3, -15]), halo = glow([[0, 0.7, -15]], WATER, 7), motes = moteCloud(50, 1.6, 3, WATER), dust = moteCloud(70, 5, 3, 0x9fc8ff);
  motes.position.set(0, 0.1, -15);
  scene.add(ground, stones, needles, blades, runes, halo, motes, dust, night.light.target);
  stage.solids.push({ at: [0, -0.4, -15], r: 1.3, tall: 0.6 }, ...[[-1.55, 2.6], [1.45, -1.2], [-1.6, -4.6], [1.7, -8], [-1.35, -10.6], [1.7, 6.4]].map(([side, z]) => ({ at: [lane(z) + side, 0, z], r: 0.62, tall: 1.8 })));
  halo.renderOrder = motes.renderOrder = dust.renderOrder = 2;
  return {
    light: night.light, from,
    pose(now, z, near) {
      night.pose(now, 0.35);
      water.time.value = runes.material.uniforms.clock.value = now;
      water.glow.value = 0.9;
      water.hit.value = now % 6.5 - 0.4;
      runes.material.uniforms.lit.value = THREE.MathUtils.clamp((5.5 - z) / 13, 0, 1.1);
      well.intensity = 5 + 4 * near;
      halo.material.uniforms.power.value = 0.18 + 0.08 * Math.sin(now * 0.9);
      motes.material.uniforms.time.value = dust.material.uniforms.time.value = now;
      dust.material.uniforms.power.value = 0.35;
      dust.position.set(lane(z), 0, z - 2);
    },
  };
}


/** Asgard modelinin toprağı ve istenen parçaları. */
function field(stage, part, names) {
  const ground = solid(part.yer, rough([3, 3, 3], 60));
  stage.grounds.push(ground);
  stage.scene.add(ground, ...names.map((name) => solid(part[name], rough([6, 6, 6], 70))));
  return ground;
}

const rehineler = {
  models: ['hikaye-asgard', 'hikaye-savasci', 'hikaye-odin', 'hikaye-hoenir', 'hikaye-mimir', 'hikaye-norn'],
  build(stage, parts) {
    // Yıkılan surun önü
    stage.place([0, 1]);
    Object.assign(stage.view, { fov: 42, rise: 0.09 });
    const war = openNight(stage, { sea: null, fog: [9, 30], power: 1.5, moon: V(0.5, 0.3, -1), tall: 9 });
    shadows(stage, war.light, 7, [-5, 7, 5]);
    field(stage, parts.asgard, ['yikik']);
    const fires = [[-3.4, 0.35, -2.9], [3.7, 0.3, -2.2], [0.9, 0.3, 4.9]].map((at) => flame(stage.scene, at, 1.7, 9));
    const embers = moteCloud(80, 5, 4, 0xff9a4a), dust = lampAt(stage.scene, 0xffc090, 5, 9, [0, 3.4, 1]);
    const soldier = (i, side) => {
      const figure = statue(parts.savasci, side < 0 ? { rim: 0x9cc4ff, tone: 1.05 } : { rim: 0xc8e08a, tone: 1.35 });
      const x = (i - 1.5) * 1.25 + Math.sin(i * 5 + side) * 0.22, z = side < 0 ? -1.7 + Math.cos(i * 3) * 0.3 : 3.0 + Math.sin(i * 4) * 0.35;
      stand(stage, figure, x, z, [x, -z * 9]);
      stage.solids.push(body(figure, 0.45));
      return { figure, i, side, x, z };
    };
    const ranks = [-1, 1].flatMap((side) => [0, 1, 2, 3].map((i) => soldier(i, side)));
    const lord = statue(parts.odin, ODIN), spear = new THREE.Group(), shaft = solid(parts.odin.mizrak, carved(parts.odin.mizrak));
    stand(stage, lord, 0.1, -3.1, [0.1, 9]);
    stage.solids.push(body(lord), { at: [0, 0, -4.6], r: 1.2, tall: 1 });
    shaft.position.sub(V(...parts.odin.mizrak.at));
    spear.add(shaft);
    const tail = glow(Array.from({ length: 30 }, (_, i) => [0, -i * 0.07, 0]), GOLD, 0.22);
    spear.add(tail);
    embers.renderOrder = tail.renderOrder = 2;
    stage.scene.add(spear, embers);
    const arc = curve([[-0.3, 2.2, -2.7], [-0.1, 4.0, 0.2], [0.1, 4.1, 3.4], [0.3, 1.0, 7.4]]), up = V(0, 1, 0);

    // Vanirlerin meclisi
    stage.place([2, 3, 4, 5]);
    Object.assign(stage.view, { fov: 40, rise: 0.09 });
    const { scene } = stage, night = openNight(stage, { sea: null, fog: [10, 30], power: 1.2 });
    shadows(stage, night.light, 5.5, [-4, 7, 4]);
    field(stage, parts.asgard, ['meclis']);
    const hearth = flame(scene, [0, 0.42, 0], 2.2, 13), sparks = moteCloud(50, 0.6, 3.2, 0xffa050), seat = lampAt(scene, 0xffd9a0, 3, 6, [1.3, 2.6, -1]), front = lampAt(scene, 0xffd0a8, 3, 8, [1.5, 2.8, 4.2]);
    sparks.renderOrder = 2;
    scene.add(sparks);
    const hoenir = statue(parts.hoenir, { eyes: 0x9fd0ff }), mimir = statue(parts.mimir);
    hoenir.size = 1.08;
    mimir.find('boynuz').visible = false;
    const folk = [[-2.2, 0.7], [-1.95, -0.75], [2.0, -0.85], [2.3, 0.65]].map(([x, z], i) => {
      const lady = i === 1, figure = lady ? statue(parts.norn, { rim: 0xd8e08a, tone: 1.1, eyes: 0xb8e08a }) : statue(parts.savasci, { rim: 0xc8e08a, tone: 1.4, eyes: 0xb8e08a });
      for (const name of ['mizrak', 'migfer', 'kalkan', 'kepce']) if (figure.find(name)) figure.find(name).visible = false;
      if (lady) figure.size = 0.98;
      stand(stage, figure, x, z, [0, 0.6]);
      const own = body(figure, 0.42);
      stage.solids.push(own);
      return { figure, x, z, i };
    });
    // Njörd ile Freyr karşı yöne çıkar.
    const leaving = [[-1.15, 1.9], [-1.9, 1.7]].map((from, i) => {
      const figure = statue(parts.savasci, { rim: 0xffe0a0, tone: 1.6 });
      for (const name of ['mizrak', 'migfer', 'kalkan']) figure.find(name).visible = false;
      stand(stage, figure, ...from, [0, 9]);
      return { figure, marks: [[2, 0, 1, from, [0.4, 5]], [2, 3 + i, 12, [-1.6 - i * 0.8, 9.5], [-2, 14]]] };
    });
    stand(stage, hoenir, 0.7, 6.4, [0, 0]);
    stand(stage, mimir, 1.6, 7.0, [0, 0]);
    const chief = body(hoenir, 0.5), sage = body(mimir, 0.5);
    stage.solids.push(chief, sage, { at: [0, 0, 0], r: 0.7, tall: 0.4 }, { at: [0, 0.4, -3.1], r: 0.8, tall: 1.2 });
    const ways = {
      hoenir: [[2, 0, 1, [0.7, 6.4], [0.3, 0]], [2, 0.5, 9, [0.75, 1.55], [0, -2]], [3, 0, 5, [0.05, -2.3], [0, 4]]],
      mimir: [[2, 0, 1, [1.6, 7.0], [0.5, 0]], [2, 1.3, 9, [1.5, 2.0], [0, -2]], [3, 0.6, 5.4, [-0.95, -1.95], [0.4, 3]], [4, 0, 6, [-2.9, 4.6], [-6, 9]], [5, 0, 5.5, [0, 1.5], [0, -3]]],
    };
    const meet = [2, 3, 4, 5];
    return {
      limits: { near: 1.3, far: 9.5, low: -0.03, high: 1.15 },
      spots: {
        hoenir: { at: [0, 1.6, 0.1], on: hoenir.node, far: 2.5, up: 0.06, steps: meet },
        mimir: { at: [0, 1.5, 0.1], on: mimir.node, far: 2.4, up: 0.08, steps: meet },
        kalkan: { at: [2.4, 0.42, 2.4 - 4.8], far: 2.8, up: 0.3, steps: [0, 1] },
      },
      shots: [
        [[0.1, 1.5, -2.4, 0.5, 0.06, 5.2], [0, 2.0, 0.8, 1.2, 0.12, 8.8]],
        [[-0.6, 0.9, 0.6, 0.35, 0.2, 7.6], [0.2, 1.2, -1.6, -0.62, 0.24, 6.6]],
        [[0.6, 1.2, 3.4, 3.35, 0.14, 4.4], [0.9, 1.4, 1.9, 3.4, 0.05, 3.3]],
        [[0, 1.4, -1.4, 0.75, 0.14, 5.4], [-0.35, 1.5, -2.1, 0.25, 0.05, 3.3]],
        [[0, 1.6, -2.2, -0.3, 0.05, 3.0], [-0.4, 1.1, 0.2, 0.55, 0.2, 7.2]],
        [[0, 1.1, 0.4, 2.75, 0.2, 5.6], [0, 1.35, 1.4, 3.5, 0.06, 3.5]],
      ],
      pose(since, now, story) {
        if (story.step < 2) {
          const t = since(0), tired = ease(since(1), -0.5, 2.5), throwing = ease(t, 2.2, 3.4) * (1 - ease(t, 3.8, 5)), wind = ease(t, 0.8, 2.1) * (1 - ease(t, 2.3, 2.9)), fly = Math.min(1, Math.max(0, (t - 3.0) / 4.2));
          war.pose(now, 0.15);
          fires.forEach((fire, i) => fire(now + i * 2, 0.6 + 0.4 * tired));
          embers.material.uniforms.time.value = now * 1.6;
          dust.intensity = 5;
          lord.right.rotation.set(-1.5 * throwing + 0.5 * wind, 0, 0);
          lord.node.rotation.x = 0.1 * throwing - 0.06 * wind;
          lord.head.rotation.set(0.25 * tired, 0.1 * Math.sin(now * 0.4), 0);
          lord.find('mizrak').visible = fly <= 0;
          lord.breathe(now, 1, GIVEN);
          spear.visible = fly > 0 && tired < 0.5;
          arc.getPointAt(fly, spear.position);
          spear.quaternion.setFromUnitVectors(up, arc.getTangentAt(fly));
          tail.material.uniforms.power.value = 0.8 * (1 - ease(fly, 0.9, 1));
          for (const { figure, i, side, x, z } of ranks) {
            // Savaşın sonunda saflar açılmış, omuzlar düşmüştür.
            const drop = tired * (0.7 + 0.3 * Math.sin(i * 7 + side)), watch = side > 0 ? ease(fly, 0.3, 0.6) * (1 - ease(fly, 0.9, 1)) : 0;
            const nx = x + tired * Math.sin(i * 3.3 + side) * 0.5, nz = z + tired * side * 0.5;
            figure.node.position.set(nx, (stage.floor(nx, nz) ?? 0) - 0.03 - 0.05 * drop, nz);
            figure.node.rotation.set(0.10 * drop, (side < 0 ? 0 : Math.PI) + tired * Math.sin(i * 5.1 + side * 2) * 0.7, 0.03 * Math.sin(now * 0.9 + i));
            figure.head.rotation.set(0.45 * drop - 0.35 * watch, 0.12 * Math.sin(now * 0.5 + i * 2), 0);
            figure.right.rotation.x = 0.22 * drop;
            figure.left.rotation.x = 0.45 * drop - 0.35 * (1 - tired) * (side > 0 ? 0.6 : 1);
            figure.breathe(now * (1 + tired), i + side);
          }
          return;
        }
        const alone = since(4), anger = ease(since(5), 1, 5), trust = ease(since(3), 5, 7.5) * (1 - ease(alone, 0, 1.5)), ask = ease(alone, 3, 5) * (1 - ease(alone, 11, 13));
        night.pose(now, 0.3);
        hearth(now, 1 + 0.35 * anger);
        sparks.material.uniforms.time.value = now * 2;
        seat.intensity = 2 + 3 * ease(since(3), 1, 4);
        front.intensity = 3;
        for (const { figure, marks } of leaving) { travel(stage, figure, marks, since, now); figure.breathe(now, 4); figure.node.visible = since(3) < 0; }
        travel(stage, hoenir, ways.hoenir, since, now);
        travel(stage, mimir, ways.mimir, since, now);
        for (const [figure, wall] of [[hoenir, chief], [mimir, sage]]) { const p = figure.node.position; wall.at = [p.x, p.y + 0.3, p.z]; }
        // Yanında akıl varken dik durur; yalnızken omuz silker, başını çevirir.
        hoenir.head.rotation.set(0.05 + 0.12 * ask, -0.35 * trust * (0.6 + 0.4 * Math.sin(now * 0.7)) + 0.4 * ask * Math.sin(now * 1.5), 0);
        hoenir.right.rotation.set(-0.35 * trust * (0.5 + 0.5 * Math.sin(now * 0.8)) - 0.25 * ask, -0.45 * ask, 0);
        hoenir.left.rotation.set(-0.25 * ask, 0.45 * ask, 0);
        hoenir.breathe(now, 2);
        mimir.head.rotation.set(0.08 + 0.12 * trust, 0.5 * trust, 0.05 * trust);
        mimir.right.rotation.x = -0.15 * trust;
        mimir.breathe(now, 5);
        const { x: hx, z: hz } = hoenir.node.position, { x: mx, z: mz } = mimir.node.position;
        folk.forEach(({ figure, x, z, i }) => {
          const close = 0.14 * anger, px = mix(x, mx, close), pz = mix(z, mz, close);
          figure.node.position.set(px, (stage.floor(px, pz) ?? 0) - 0.03, pz);
          figure.node.rotation.y = swing(Math.atan2(hx - px, hz - pz), Math.atan2(mx - px, mz - pz), anger);
          figure.head.rotation.set(0.05 - 0.05 * anger, 0.35 * ask * Math.sin(now * 0.8 + i * 1.8), 0);
          figure.right.rotation.x = -0.8 * anger * (i % 2 ? 0.4 : 1) + 0.06 * Math.sin(now * 0.7 + i);
          figure.breathe(now, i);
        });
      },
    };
  },
};

// Odin'in taşın başındaki yeri.
const SIDE = [-0.72, 0.5];

/** Dikili taşların arasında Mimir'in başı ve başında Odin: 7. ve 9. bölümün danışma yeri. */
function counsel(stage, parts) {
  const { scene } = stage;
  Object.assign(stage.view, { fov: 38, rise: 0.09 });
  const night = openNight(stage, { sea: null, fog: [10, 30], power: 1.5 });
  shadows(stage, night.light, 4, [-4, 6, 4]);
  field(stage, parts.asgard, ['dikili']);
  const far = solid(parts.asgard.kapi, rough([6, 6, 6], 70)), rest = new THREE.Group();
  far.position.z -= 5.5;
  const table = solid(parts.bas.tas, carved(parts.bas.tas, { grain: 12 })), herbs = solid(parts.bas.ot, carved(parts.bas.ot, { rim: 0xa8e0a0 })), face = solid(parts.bas.bas, carved(parts.bas.bas));
  rest.add(table, face, herbs);
  rest.scale.setScalar(0.66);
  rest.position.set(0, 0.98, 0);
  scene.add(far, rest);
  // Mum taşın köşesinde durur; yüksekliği taşın kendisinden okunur.
  stage.grounds.push(table);
  const top = stage.floor(0.34, 0.24) ?? 0.8;
  stage.grounds.pop();
  const wax = new THREE.Mesh(new THREE.CylinderGeometry(0.028, 0.034, 0.17, 14), new THREE.MeshStandardMaterial({ color: 0xe9d9b4, roughness: 0.7, emissive: 0x5a3208 }));
  wax.position.set(0.34, top + 0.07, 0.24);
  const candle = flame(scene, [0.34, top + 0.19, 0.24], 0.4, 2.6), warm = lampAt(scene, 0xffd9a0, 3, 5, [0.9, 2.3, 1.7]);
  const runes = mesh(parts.asgard.run, runeMaterial(GOLD)), odin = statue(parts.odin, ODIN), words = ringing(GOLD, 4), breath = moteCloud(26, 0.4, 1.3, 0xffe0a0), dawn = new THREE.DirectionalLight(0xffb070, 0);
  dawn.position.set(5, 1.6, -4);
  breath.position.set(0, 1.1, 0);
  breath.renderOrder = 2;
  scene.add(wax, runes, words.node, breath, dawn);
  stand(stage, odin, ...SIDE, [0, 0]);
  const guest = body(odin, 0.42);
  stage.solids.push(guest, { at: [0, 0, 0], r: 0.5, tall: 1.2 });
  return {
    odin,
    keep() { const p = odin.node.position; guest.at = [p.x, p.y + 0.3, p.z]; },
    pose(now, { herb = 1, runes: lit = 1, morning = 0, awake = 1, call = now % 9, soft = 1 }) {
      night.pose(now, 0.5 * lit * (1 - morning));
      night.light.intensity = 2.4 - 0.6 * morning;
      dawn.intensity = 2.8 * morning;
      candle(now, 1 - 0.4 * morning);
      warm.intensity = 3 + 1.5 * awake;
      herbs.visible = herb > 0;
      herbs.scale.setScalar(parts.bas.ot.size * (0.4 + 0.6 * herb));
      runes.material.uniforms.clock.value = breath.material.uniforms.time.value = now;
      runes.material.uniforms.lit.value = 1.15 * lit;
      words.pose(V(0, 1.25, 0.1), call, 0.4 * awake * soft, 2.2);
      breath.material.uniforms.power.value = 0.7 * awake;
      // Konuşan başın yüzünde yalnızca ışık ve çok küçük bir kıpırtı değişir.
      face.rotation.z = 0.012 * Math.sin(now * 1.7) * awake;
    },
  };
}

const bas = {
  models: ['hikaye-asgard', 'hikaye-odin', 'hikaye-bas', 'tur-kuyu', 'hikaye-mimir'],
  build(stage, parts) {
    // Akşamüstü kapı
    stage.place([0]);
    Object.assign(stage.view, { fov: 40, rise: 0.09, turn: 1.1 });
    const dusk = openNight(stage, { sea: null, fog: [10, 32], power: 0.9, moon: V(0.55, 0.12, -1), back: 0.8 });
    shadows(stage, dusk.light, 5, [6, 3.6, 4]);
    dusk.light.color.set(0xffa870);
    dusk.light.intensity = 3.4;
    field(stage, parts.asgard, ['kapi']);
    const gate = [-1, 1].map((side) => flame(stage.scene, [side * 1.15, 2.55, -2.95], 1.3, 6)), waits = statue(parts.odin, ODIN);
    lampAt(stage.scene, 0xffc8a0, 4, 6, [-1.3, 1.5, 0.8]);
    stand(stage, waits, 0, -1.7, [0, 9]);
    stage.solids.push(body(waits), { at: [-4.4, 0, -3.4], r: 1, tall: 2.6 }, { at: [4.4, 0, -3.4], r: 1, tall: 2.6 });

    // Dikili taşların arası
    stage.place([1, 2, 3, 4]);
    const yard = counsel(stage, parts), { odin } = yard;
    stand(stage, odin, -2.7, 3.4, [0, 0]);
    const way = [[1, 0, 1, [-2.7, 3.4], [0, 0]], [1, 0.3, 6, SIDE, [0, 0]]], again = [[4, 0, 1, [-3.4, 2.9], [0, 0]], [4, 0.2, 6, SIDE, [0, 0]]];

    // Öteki anlatı: kuyunun başı
    stage.place([5]);
    const well = atWell(stage, parts, WATER, WATER), old = statue(parts.mimir);
    stand(stage, old, -1.42, -0.8, [0.5, 0.25]);
    stage.solids.push(body(old, 0.45));
    const nights = [1, 2, 3, 4];
    return {
      limits: { near: 1.0, far: 7.5, low: -0.03, high: 1.2 },
      spots: {
        bas: { at: [0, 1.25, 0], far: 1.5, up: 0.12, yaw: 0.35, steps: nights },
        ot: { at: [0.18, 1.06, 0.18], far: 1.4, up: 0.5, yaw: 0.5, steps: nights },
        run: { at: polar(2.55, 2.15, 0.9), far: 2.3, up: 0.1, yaw: -0.55, steps: nights },
      },
      shots: [
        [[0, 1.8, -2.6, -0.5, 0.06, 7.2], [0, 1.55, -1.7, 0.12, 0.03, 3.4]],
        [[-0.7, 1.2, 0.6, 0.75, 0.16, 5.2], [-0.25, 1.3, 0.15, 0.35, 0.10, 2.7]],
        [[-0.15, 1.2, 0, 1.0, 0.24, 2.3], [-0.1, 1.15, -0.2, -0.05, 0.36, 4.0]],
        [[0, 1.28, 0, 0.55, 0.08, 1.35], [-0.3, 1.35, 0.15, 0.85, 0.08, 2.4]],
        [[-0.6, 1.2, 0.3, -0.75, 0.2, 5.0], [-0.3, 1.35, 0.2, 0.3, 0.10, 2.8]],
        [[-0.6, 1.05, -0.4, -0.1, 0.2, 6.0], [-0.8, 1.2, -0.5, 0.5, 0.12, 4.6]],
      ],
      pose(since, now, { step }) {
        if (step === 0) {
          dusk.pose(now, 0.05);
          gate.forEach((fire, i) => fire(now + i * 3));
          const bow = ease(since(0), 7, 11);
          waits.head.rotation.set(0.05 + 0.4 * bow, 0.08 * Math.sin(now * 0.4) * (1 - bow), 0);
          waits.node.rotation.x = 0.05 * bow;
          waits.breathe(now, 1, GIVEN);
          return;
        }
        if (step === 5) {
          well.pose(now, { hit: now % 6.5 - 0.4, glow: 0.55, runes: ease(since(5), 0, 4), motes: 0.6, open: 0, gaze: 0 });
          old.head.rotation.set(0.34, 0.09 * Math.sin(now * 0.31), 0);
          old.breathe(now);
          return;
        }
        const work = since(2), wake = since(3), later = since(4), morning = ease(wake, -1, 6) * (1 - ease(later, -1, 0)), awake = ease(wake, 2, 5);
        yard.pose(now, { herb: ease(work, 1, 5), runes: ease(work, 3, 15), morning, awake, call: wake - 2.5, soft: later > 0 ? 0.7 : 1 });
        travel(stage, odin, later > 0 ? again : way, since, now);
        const near = later > 0 ? ease(later, 5, 7) : ease(since(1), 5, 7.5), tend = ease(work, 1, 3) * (1 - ease(wake, 0, 1.5));
        odin.node.rotation.x = 0.10 * near + 0.06 * tend;
        odin.head.rotation.set(0.32 * near - 0.10 * awake + 0.04 * Math.sin(now * 0.5), 0.10 * Math.sin(now * 0.33), 0.12 * awake * near);
        odin.left.rotation.set((-0.42 - 0.12 * Math.sin(now * 1.3)) * tend - 0.25 * near * (1 - tend), -0.25 * tend, 0);
        odin.breathe(now, 1, GIVEN);
        yard.keep();
      },
    };
  },
};


/** Tahtın başındaki kuş: tünekte bekler, yol boyunca uçar, döner. away ve home saniyedir; negatifse daha olmamıştır. */
function flier(scene, part, at, out, back) {
  const bird = raven(part), perch = new THREE.Quaternion().setFromEuler(new THREE.Euler(0, -Math.PI / 2 + Math.sign(at[0]) * 0.6, -0.34, 'YXZ')), pointed = new THREE.Quaternion();
  bird.node.scale.setScalar(0.42);
  // Kara tüy koyu tahtın önünde seçilsin.
  bird.node.traverse(({ material }) => material?.isMeshStandardMaterial && material.color.set(0x8f9dc0));
  scene.add(bird.node);
  const leave = curve([at, ...out]), come = curve([...back, at]);
  return {
    node: bird.node,
    pose(now, away, home, long) {
      const go = away / long, land = home / long, flying = away > 0.5 && go < 1, coming = home > 0 && land < 1;
      bird.node.visible = away <= 0.5 || flying || home > 0;
      if (flying || coming) {
        const x = coming ? 1 - (1 - land) ** 1.4 : ease((away - 0.5) / long, 0, 1) * 0.5 + (away - 0.5) / long * 0.5;
        bird.follow(coming ? come : leave, Math.min(1, Math.max(0, x)), now, 8);
        const still = coming ? ease(x, 0.94, 1) : 1 - ease(x, 0, 0.05);
        bird.node.quaternion.copy(pointed.copy(bird.node.quaternion).slerp(perch, still));
      } else {
        bird.node.position.set(...at);
        bird.node.quaternion.copy(perch);
        bird.perch(now + at[0] * 9, home > 0 ? 1 - ease(home - long, 0, 0.8) : ease(away, 0, 0.5));
      }
    },
  };
}

const kuzgunlar = {
  models: ['hikaye-taht', 'hikaye-odin', 'tur-kuzgun', 'hikaye-dunyalar', 'hikaye-bas'],
  build(stage, parts) {
    stage.place([0, 1, 3, 4, 5]);
    const high = throne(stage, parts), odin = statue(parts.odin, ODIN), { scene } = stage;
    sit(high, odin);
    const head = new THREE.Group();
    for (const name of ['bas', 'ot']) head.add(solid(parts.bas[name], carved(parts.bas[name])));
    head.scale.setScalar(0.62);
    head.position.set(1.18, 0.3, 1.0);
    head.rotation.y = -0.25;
    const lit = lampAt(scene, 0xffe0a8, 0, 3, [1.5, 1.4, 1.9]), dawn = new THREE.DirectionalLight(0xffb27a, 0);
    dawn.position.set(6, 2.2, 3);
    scene.add(head, dawn);
    stage.solids.push({ at: [1.18, 0, 1], r: 0.45, tall: 0.7 });
    const shoulder = (name, side) => { const [x, y, z] = parts.odin[name].pivot; return [x + 0.13 * side, y + 0.27, z + 0.07]; };
    const huginn = flier(scene, parts.kuzgun, shoulder('kol-sag', -1), [[-0.9, 2.3, 1.6], [0.6, 3.0, 2.6], [2.6, 3.3, 0.6], [1.2, 3.6, -2.2], [-2.4, 4.0, -3.0], [-6, 5.2, -8], [-9, 7, -17]], [[-9, 6.5, -15], [-5, 4.4, -5], [-3.6, 3.4, 1.6], [-1.6, 2.7, 2.8], [-0.6, 2.1, 1.2]]);
    const muninn = flier(scene, parts.kuzgun, shoulder('kol-sol', 1), [[0.8, 2.2, 1.7], [-0.8, 2.8, 3.0], [-2.8, 3.2, 1.0], [-1.4, 3.7, -2.0], [2.2, 4.3, -3.2], [6, 5.6, -8], [10, 7.2, -17]], [[10, 6.8, -15], [5.4, 4.6, -5], [3.8, 3.5, 1.8], [1.8, 2.8, 2.8], [0.7, 2.1, 1.2]]);

    // Dünyanın üstü
    stage.place([2]);
    Object.assign(stage.view, { fov: 44, rise: 0.08 });
    const day = openNight(stage, { sea: -2.2, fog: [12, 40], power: 1.7 }), world = stage.scene;
    const lands = [['vanaheim', -9.5, 0.2, -1.2, 1.7, 0xd8e07a], ['asgard', -5.0, 1.5, -7.5, 1.9, GOLD], ['midgard', -1.6, -0.5, 1.9, 1.7, 0x7ec8ff], ['jotunheim', 3.4, 0.1, -3.2, 2.0, 0xc8d8f0], ['svartalfheim', 7.2, -0.6, 2.6, 1.6, 0xff9a4a], ['midgard', 11.8, -0.4, -0.4, 1.9, 0xffc070]].map(([name, x, y, z, size, color], i) => {
      const node = new THREE.Group(), glint = parts.dunyalar[`${name}-isik`];
      node.add(mesh(parts.dunyalar[name], carved(parts.dunyalar[name], { grain: 9, rim: color, edge: 0.3, tone: 1.2 })));
      if (glint) node.add(mesh(glint, new THREE.MeshBasicMaterial({ vertexColors: true })));
      node.position.set(x, y, z);
      node.scale.setScalar(size);
      node.rotation.y = i * 1.7;
      const lamp = lampAt(world, color, 7, 5, [x, y + 1.9, z + 1]);
      lamp.castShadow = false;
      world.add(node);
      stage.solids.push({ at: [x, y, z], r: 1.55 * size });
      return { node, y, i };
    });
    const pair = [0, 1].map(() => raven(parts.kuzgun)), sky = [[[-14, 3.6, 2.6], [-8, 3.0, 2.4], [-3, 2.5, 3.6], [2, 3.0, 1.2], [7, 2.6, 0.6], [12, 2.8, 2.4], [18, 4.2, 1.6]], [[-14.6, 4.0, 1.2], [-9, 3.7, 1.0], [-4, 3.3, 1.8], [1, 3.7, 2.6], [6, 3.4, 2.0], [11, 3.5, 0.8], [17.4, 4.8, 3.0]]].map(curve);
    for (const { node } of pair) { node.scale.setScalar(0.9); node.traverse(({ material }) => material?.isMeshStandardMaterial && material.color.set(0xb4c0de)); world.add(node); }
    const seat = [0, 1, 3, 4, 5];
    return {
      limits: { near: 1.3, far: 10, low: 0.0, high: 1.05 },
      spots: {
        huginn: { at: [0, 0.3, 0], on: huginn.node, far: 1.7, up: 0.1, yaw: -0.5, steps: [0, 5] },
        muninn: { at: [0, 0.3, 0], on: muninn.node, far: 1.7, up: 0.1, yaw: 0.5, steps: [0, 5] },
        taht: { at: [0, 2.1, -0.3], far: 4.6, up: 0.1, yaw: 0.2, steps: seat },
      },
      shots: [
        [[0, 1.4, 0, -0.55, 0.08, 4.4], [0, 1.6, 0.1, 0.32, 0.03, 2.2]],
        [[0, 1.8, 0, 0.35, 0.02, 4.2], [0, 2.7, 0, 0.05, 0.02, 8.6]],
        [[-8.2, 2.0, 0.6, 0.5, 0.26, 9], [8.2, 1.9, 0.6, -0.3, 0.22, 9]],
        [[0, 2.3, 0, -0.9, 0.06, 7.6], [0, 1.6, 0.1, -0.35, 0.06, 3.4]],
        [[0, 1.6, 0.1, 0.75, 0.05, 3.0], [0.2, 1.8, 0, 1.2, 0.1, 5.2]],
        [[0.5, 1.2, 0.5, 0.75, 0.12, 5.4], [0.42, 1.25, 0.4, 0.1, 0.08, 4.2]],
      ],
      pose(since, now, { step, at, lengths }) {
        if (step === 2) {
          const x = Math.min(1, at / lengths[2]);
          day.pose(now, 0.5);
          pair.forEach((bird, i) => bird.follow(sky[i], 0.16 + 0.66 * x, now + i * 0.7, 6.4 + i * 0.5));
          for (const { node, y, i } of lands) node.position.y = y + Math.sin(now * 0.5 + i * 1.9) * 0.05;
          return;
        }
        const gone = since(1), back = since(3), worry = since(4), last = since(5), morning = ease(gone, -0.5, 4);
        high.pose(now, 0.7 * (1 - morning));
        dawn.intensity = 1.5 * morning;
        // Dördüncü adım yeni bir sabahtır: Huginn döner, Muninn gecikir.
        const late = worry > 0;
        huginn.pose(now, late ? worry - 0.5 : back > 0 ? 99 : gone - 1.4, late ? worry - 8 : back - 0.6, late ? 5 : back > 0 ? 6 : 9);
        muninn.pose(now, late ? worry - 0.9 : back > 0 ? 99 : gone - 2.4, last > 0 ? last - 0.5 : late ? -1 : back - 2.6, late ? 5 : back > 0 ? 6 : 9);
        const wait = ease(worry, 6, 9) * (1 - ease(last, 0, 3)), listen = 1 - ease(gone, 0, 1.5);
        odin.head.rotation.set(-0.12 * ease(gone, 2, 5) * (1 - ease(back, 4, 7)) + 0.04, listen * 0.22 * Math.sin(now * 0.45) + 0.42 * wait + 0.25 * ease(last, 4, 7) * Math.sin(now * 0.35), 0.10 * listen * Math.sin(now * 0.45));
        odin.breathe(now, 1, GIVEN);
        lit.intensity = 1.2 + 2.4 * ease(last, 0, 3);
      },
    };
  },
};

const ragnarok = {
  models: ['hikaye-asgard', 'hikaye-heimdall', 'hikaye-boynuz', 'hikaye-odin', 'hikaye-bas', 'tur-agac', 'hikaye-yesil', 'hikaye-hoenir', 'hikaye-savasci'],
  build(stage, parts) {
    // Köprünün başı
    stage.place([0, 1, 4]);
    Object.assign(stage.view, { fov: 42, rise: 0.09, turn: 1.4 });
    const { scene } = stage, dark = openNight(stage, { sea: null, fog: [10, 34], power: 1.3 });
    shadows(stage, dark.light, 6, [-5, 7, 5]);
    field(stage, parts.asgard, ['kapi']);
    const torches = [-1, 1].map((side) => flame(scene, [side * 1.15, 2.55, -2.95], 1.3, 7));
    const bridge = bifrost(V(-1.3, 0, 1.0), V(-19, 8, -7), { bend: [V(-5, 0.7, 1.6), V(7, 0.4, 5)], wide: 0.8, land: V(0, 0, 0) });
    const watch = statue(parts.heimdall, { eyes: 0xffe08a, rim: 0xffe0a8 }), horn = drinkingHorn(parts.boynuz.boynuz, watch, 1, true), hold = V(-0.02, -0.26, 0.26), echo = ringing(GOLD, 6), mouth = V();
    stand(stage, watch, 0.35, 0.9, [-0.3, 5]);
    const snow = moteCloud(140, 7, 6, 0xdcecff), glint = lampAt(scene, 0xffe0b0, 4, 7, [1.6, 2.4, 3.2]), bow = lampAt(scene, 0xb090ff, 3, 6, [-1.8, 1.1, 1.8]), traveller = statue(parts.odin, ODIN);
    snow.renderOrder = bridge.renderOrder = 2;
    scene.add(bridge, echo.node, snow);
    stand(stage, traveller, 0.2, -6.4, [0.2, 9]);
    const own = body(traveller);
    stage.solids.push(body(watch), own, { at: [-4.4, 0, -3.4], r: 1, tall: 2.6 }, { at: [4.4, 0, -3.4], r: 1, tall: 2.6 });

    // Ürperen ağaç
    stage.place([2]);
    Object.assign(stage.view, { fov: 42, rise: 0.09 });
    const storm = openNight(stage, { fog: [10, 30] }), whole = new THREE.Group(), fallen = [moteCloud(90, 2.6, 4.4, 0xffb84a), moteCloud(70, 5, 6, 0xdcecff)];
    const { tree, leaves, clock } = worldTree(parts.agac), crown = lampAt(stage.scene, 0xffb650, 10, 9, [0, 3.1, 0.6]);
    shadows(stage, storm.light, 5, [-3, 5, 5.5]);
    tree.receiveShadow = tree.castShadow = true;
    stage.grounds.push(tree);
    whole.add(tree, leaves);
    for (const cloud of fallen) cloud.renderOrder = 2;
    stage.scene.add(whole, ...fallen);
    stage.solids.push({ at: [0, 0, 0], r: 0.85, tall: 3 }, { at: [0, 3.9, 0], r: 1.8 });

    // Danışma
    stage.place([3]);
    const yard = counsel(stage, parts), { odin } = yard, haste = [[3, 0, 1, [-3.2, 3.6], [0, 0]], [3, 0, 4.2, SIDE, [0, 0]]];
    stand(stage, odin, -3.2, 3.6, [0, 0]);

    // Yeniden yeşeren toprak
    stage.place([5]);
    Object.assign(stage.view, { fov: 40, rise: 0.09 });
    const calm = openNight(stage, { sea: -0.5, fog: [14, 40], power: 1.2, moon: V(0.35, 0.16, -1), size: 0.09, tall: 5 }), sun = new THREE.DirectionalLight(0xffc88a, 2.6), isle = new THREE.Group(), after = stage.scene;
    shadows(stage, calm.light, 5.5, [5, 5.5, 3]);
    calm.light.color.set(0xffdcb0);
    sun.position.set(3, 2.4, -6);
    const earth = solid(parts.yesil.yer, rough([3, 3, 3], 60)), blades = mesh(parts.yesil.ot, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.9, side: THREE.DoubleSide })), pieces = solid(parts.yesil.altin, new THREE.MeshStandardMaterial({ vertexColors: true, metalness: 0.35, roughness: 0.35, emissive: 0x6a4208 }));
    blades.receiveShadow = true;
    isle.add(earth, blades, pieces);
    after.add(isle, sun);
    stage.grounds.push(earth);
    const heirs = [statue(parts.hoenir, { eyes: 0x9fd0ff }), statue(parts.savasci, { rim: 0xffe0a0, tone: 1.6 })];
    for (const name of ['mizrak', 'migfer', 'kalkan']) heirs[1].find(name).visible = false;
    [[-1.0, 0.7], [1.15, 0.35]].forEach(([x, z], i) => { stand(stage, heirs[i], x, z, [0.1, 1.1]); stage.solids.push(body(heirs[i], 0.42)); });
    const found = [[[5, 0, 1, [-1.7, -3.7], [0, 0]], [5, 7.5, 6, [-1.0, 0.7], [0.1, 1.1]]], [[5, 0, 1, [0.6, -3.9], [0, 0]], [5, 8.2, 6, [1.15, 0.35], [0.1, 1.1]]]];
    // Tepenin ardındaki şafak kızıllığı.
    const blush = glow([[11, 3.4, -31]], 0xff9a50, 34);
    const pollen = moteCloud(80, 4, 3, 0xffe6a0), shine = lampAt(after, 0xffd070, 2, 3, [0.1, 1.5, 1.2]);
    pollen.renderOrder = 2;
    after.add(pollen, blush);
    const gate = [0, 1, 4];
    return {
      limits: { near: 1.3, far: 11, low: -0.03, high: 1.1 },
      spots: {
        boynuz: { at: [0.475, 0.165, 0], on: horn.node, far: 1.9, up: 0.1, steps: [0, 1] },
        heimdall: { at: [0, 1.75, 0.1], on: watch.node, far: 2.4, up: 0.06, steps: gate },
        bas: { at: [0, 1.25, 0], far: 1.5, up: 0.12, yaw: 0.35, steps: [3] },
      },
      shots: [
        [[-1.6, 1.8, 0.4, 0.75, 0.12, 8.6], [-0.3, 1.5, 0.7, 0.95, 0.05, 4.2]],
        [[0.25, 1.65, 1.0, 1.05, 0.03, 2.9], [-1.4, 2.2, 0, 0.8, 0.12, 9.4]],
        [[0, 3.2, 0, -0.5, -0.02, 6.0], [0, 2.1, 0, 0.45, 0.1, 9.4]],
        [[-0.9, 1.2, 0.6, 0.8, 0.16, 5.4], [-0.25, 1.35, 0.15, 0.35, 0.08, 2.6]],
        [[0, 1.5, -3.0, -0.12, 0.06, 6.2], [-0.5, 1.5, 0.4, 0.75, 0.12, 6.0]],
        [[0, 0.3, 0, -0.55, 0.12, 10.5], [0, 1.25, 0.6, 0.28, 0.2, 5.4]],
      ],
      pose(since, now, { step }) {
        if (step === 2) {
          const t = since(2), shake = 0.35 + 0.65 * ease(t, 0.5, 2.5) * (0.6 + 0.4 * Math.sin(now * 0.8));
          clock.value = now * 2.2;
          storm.pose(now, 0.2);
          whole.rotation.set(0.006 * Math.sin(now * 13) * shake, 0, 0.008 * Math.sin(now * 11 + 1) * shake + 0.008 * Math.sin(now * 1.3));
          crown.intensity = 10 + 5 * Math.sin(now * 2.3) * shake;
          fallen.forEach((cloud, i) => { cloud.material.uniforms.time.value = 900 - now * (1.6 + i * 0.5); cloud.material.uniforms.power.value = 0.9; });
          return;
        }
        if (step === 3) {
          const near = ease(since(3), 3.6, 5.6);
          yard.pose(now, { call: since(3) - 6 });
          travel(stage, odin, haste, since, now);
          odin.node.rotation.x = 0.13 * near;
          odin.head.rotation.set(0.28 * near + 0.03 * Math.sin(now * 0.5), 0.08 * Math.sin(now * 0.33), 0.14 * near);
          odin.left.rotation.set(-0.35 * near, 0, 0);
          odin.breathe(now, 1, GIVEN);
          yard.keep();
          return;
        }
        if (step === 5) {
          const rise = ease(since(5), 0.5, 8);
          calm.pose(now, 0.5 * (1 - rise));
          isle.position.y = mix(-2.6, 0, rise);
          pieces.material.emissiveIntensity = 0.5 + 0.7 * ease(since(5), 8, 11) * (0.8 + 0.2 * Math.sin(now * 2));
          shine.intensity = 3 * ease(since(5), 8, 11);
          pollen.material.uniforms.time.value = now;
          pollen.material.uniforms.power.value = rise * 0.8;
          blush.material.uniforms.power.value = 0.45 * rise;
          heirs.forEach((figure, i) => {
            travel(stage, figure, found[i], since, now);
            figure.node.visible = since(5) > 7.4;
            figure.head.rotation.set(0.34 * ease(since(5), 12, 14.5), 0.12 * Math.sin(now * 0.4 + i * 2), 0);
            figure.left.rotation.x = i ? -0.25 : 0;
            figure.breathe(now, i);
          });
          return;
        }
        const call = since(1), lift = ease(call, 0.8, 2.6) * (1 - ease(since(4), -1, 0)), blow = ease(call, 2.6, 3.2) * (1 - ease(since(4), -1, 0));
        dark.pose(now, 0.15);
        torches.forEach((fire, i) => fire(now + i * 3));
        bridge.material.uniforms.time.value = now;
        bridge.material.uniforms.power.value = 0.5 + 0.35 * blow * (0.5 + 0.5 * Math.sin(now * 5));
        bow.intensity = 2.5 + blow;
        glint.intensity = 4;
        snow.material.uniforms.time.value = 900 - now * 1.4;
        watch.left.rotation.set(-1.25 * lift, 0.25 * lift, 0);
        watch.right.rotation.x = 0.03 * Math.sin(now * 0.8);
        watch.head.rotation.set(-0.16 * lift, 0.35 * Math.sin(now * 0.4) * (1 - lift), 0);
        watch.breathe(now, 2);
        horn.pose(watch.left, hold, -0.5, lift);
        horn.node.localToWorld(mouth.set(0.475, 0.165, 0));
        echo.pose(mouth, call - 2.8, 0.45 * blow, 8);
        const leaving = since(4);
        traveller.node.visible = leaving > -0.5;
        if (leaving > -0.5) {
          travel(stage, traveller, [[4, -1, 1, [0.1, -5.6], [0.1, 9]], [4, 0.3, 13, [-0.85, 1.35], [-6, 2.2]]], since, now);
          traveller.head.rotation.set(0.04, 0, 0);
          traveller.breathe(now, 1, GIVEN);
          own.at = traveller.node.position.toArray();
        } else own.at = [0, -9, 0];
      },
    };
  },
};

const bugun = {
  models: ['tur-kuyu', 'hikaye-mimir', 'hikaye-masa', 'tur-kuzgun'],
  build(stage, parts) {
    const { scene } = stage, well = atWell(stage, parts, GOLD, WATER), old = statue(parts.mimir), part = parts.masa;
    stand(stage, old, -1.72, -0.95, [0.5, 0.2]);
    const wood = (name) => solid(part[name], carved(part[name], { grain: 14, edge: 0.2, tone: 1.15 }));
    const desk = new THREE.Group(), flamelit = new THREE.MeshBasicMaterial({ color: 0xffc56a });
    const lantern = (scale) => { const node = new THREE.Group(); node.add(solid(part.fener, carved(part.fener, { tone: 0.45, edge: 0.15 })), mesh(part.alev, flamelit)); node.scale.setScalar(scale); return node; };
    const top = lantern(1), phone = mesh(part.ekran, new THREE.MeshBasicMaterial({ color: 0x9fd8ff }));
    top.position.set(-0.52, 0.438, -0.06);
    desk.add(wood('masa'), phone, top);
    const place = (node, x, z, turn, scale = 1) => { node.position.set(x, (stage.floor(x, z) ?? 0) - 0.02, z); node.rotation.y = turn; node.scale.setScalar(scale); scene.add(node); return node; };
    place(desk, 0.4, 1.95, 0.12, 1.15);
    place(wood('oturak'), 0.5, 2.8, 0.12, part.oturak.size);
    const lamp = lampAt(scene, 0xffb765, 5, 5, [-0.1, 1.25, 2.1]);
    // Arkadaşların yerleri: kuyunun çevresinde birer oturak ve fener.
    const friends = [[2.05, -0.55, -1.8], [0.55, -2.0, -0.3], [-1.75, 1.05, 2.1]].map(([x, z, turn], i) => {
      place(wood('oturak'), x, z, turn, part.oturak.size);
      const light = place(lantern(0.9), x * 0.86 + 0.18, z * 0.86 + 0.12 * (i - 1), turn, 0.9);
      const node = light.position;
      stage.solids.push({ at: [x, 0, z], r: 0.35, tall: 0.4 });
      return { shine: lampAt(scene, [0x9fd8ff, 0xffc070, 0xc8e08a][i], 0, 3.4, [node.x, node.y + 0.5, node.z]), halo: scene.add(glow([[node.x, node.y + 0.16, node.z]], 0xffb765, 0.9)).children.at(-1), i };
    });
    stage.solids.push(body(old, 0.45), { at: [0.4, 0, 1.95], r: 0.75, tall: 0.5 });
    const drop = glow([[0, 0, 0], [0, 0.05, 0]], 0xdff4ff, 0.3), birds = [0, 1].map(() => raven(parts.kuzgun));
    drop.renderOrder = 2;
    scene.add(drop, ...birds.map(({ node }) => node));
    const paths = [[[-1.2, 1.4, 0.4], [0.3, 1.9, 1.5], [2.2, 2.3, 0.2], [1.2, 2.8, -2.2], [-2.6, 3.4, -4], [-7, 5, -11]], [[-0.7, 1.5, -1.6], [1.4, 2.0, -1.2], [2.0, 2.5, 1.2], [-0.4, 2.9, 1.6], [-3.2, 3.4, -1.5], [-3, 5.2, -11]]].map(curve);
    for (const { node } of birds) node.scale.setScalar(0.42);
    return {
      limits: { near: 1.1, far: 7.5, low: -0.02, high: 1.35 },
      spots: {
        kuyu: { at: [0, 0.2, 0], far: 3.2, up: 0.6 },
        lamba: { at: [-0.52, 0.62, -0.06], on: desk, far: 1.7, up: 0.2 },
        kitap: { at: [-0.12, 0.5, 0.06], on: desk, far: 1.5, up: 0.6 },
      },
      shots: [
        [[-0.4, 0.9, -0.2, -0.45, 0.14, 7.2], [-1.0, 1.2, -0.6, 0.45, 0.08, 4.2]],
        [[0, 0.2, 0, 0.6, 0.4, 4.2], [0, 0.15, 0, -0.5, 0.75, 3.1]],
        [[0.1, 0.95, 1.2, 0.95, 0.22, 5.2], [0, 0.95, 0.9, 0.3, 0.2, 5.0]],
        [[0.35, 0.55, 1.95, 0.45, 0.42, 2.3], [0.1, 0.4, 0.9, 0.2, 0.36, 3.9]],
        [[0, 1.0, 0, -0.5, 0.14, 5.4], [0, 0.95, 0.3, 0.45, 0.36, 6.8]],
        [[0.1, 0.9, 0.6, 0.85, 0.16, 5.4], [0, 1.1, 0.4, 0.2, 0.12, 6.8]],
      ],
      pose(since, now) {
        const secrets = ease(since(1), 0, 5), study = ease(since(2), 0, 3), give = since(3), fall = give > 0 ? give % 3.2 : -1, dropping = fall > 0 && fall < 0.9 && since(4) < 0, rest = since(4), end = ease(since(5), 0, 4);
        const last = give > 0 && since(4) < 0 ? fall - 0.9 : now % 6.5 - 0.4;
        well.pose(now, { hit: last, glow: 0.3 + 0.3 * secrets + 0.15 * Math.min(1, Math.max(0, give / 14)), runes: 0.2 + 0.9 * Math.max(secrets * 0.5, study), motes: 0.4 + 0.4 * secrets, open: 0, gaze: 0 });
        drop.position.set(0.05, 1.7 - 1.65 * Math.max(0, fall / 0.9) ** 2, 0.05);
        drop.material.uniforms.power.value = dropping ? 0.9 : 0;
        const shake = 0.93 + 0.07 * Math.sin(now * 7.3);
        lamp.intensity = (3 + 3.5 * study) * shake;
        flamelit.color.setRGB(1.0 * shake, 0.62 * shake, 0.24 * shake);
        // Telefonun ışığı dikkat işe dönünce söner.
        phone.material.color.set(0x9fd8ff).multiplyScalar(0.9 - 0.82 * ease(give, 1.5, 3.5) + 0.3 * end);
        friends.forEach(({ shine, halo, i }) => {
          const on = ease(rest, 3 + i * 1.6, 4.6 + i * 1.6);
          shine.intensity = 0.4 + 4 * on * shake;
          halo.material.uniforms.power.value = 0.15 + 0.6 * on * shake;
        });
        birds.forEach((bird, i) => {
          const x = (rest - 0.6 - i * 0.7) / 10;
          bird.node.visible = x > 0 && x < 1;
          if (bird.node.visible) bird.follow(paths[i], x, now + i, 8);
        });
        old.head.rotation.set(0.3 - 0.22 * end, 0.09 * Math.sin(now * 0.31) + 0.55 * end, 0);
        old.breathe(now);
      },
    };
  },
};

export const LATER = { kokler, yolculuk, rehineler, bas, kuzgunlar, ragnarok, bugun };
