import * as THREE from './three/three.module.min.js';
import { NOISE, mesh } from './tur-sahne.js';

/* Hikâyenin heykelleri: yüzeyleri, gözleri ve eklemleri. */

/** Ahşap ya da taş heykel yüzeyi. Pürüz nesnenin kendi uzayındadır, yoksa yürüyen heykelin üstünde kayardı. */
export function carved(source, { grain = 30, hem = false, rim = 0x9cc4ff, edge = 0.34, tone = 1 } = {}) {
  const material = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.86, side: THREE.DoubleSide });
  material.customProgramCacheKey = () => `carved${hem}`;
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, { size: { value: source.size }, from: { value: new THREE.Vector3(...source.at) }, grain: { value: grain }, rim: { value: new THREE.Color(rim) }, edge: { value: edge }, tone: { value: tone } });
    shader.vertexShader = shader.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 own; uniform float size; uniform vec3 from;')
      .replace('#include <project_vertex>', '#include <project_vertex>\nown = position * size + from;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>\nvarying vec3 own; uniform float grain, edge, tone; uniform vec3 rim; uniform mat3 turned; float gold;\n${NOISE}`)
      .replace('#include <color_fragment>', `#include <color_fragment>
        // Altın, renginin doygunluğundan tanınır; ayrı parça taşımaya gerek kalmaz.
        gold = smoothstep(.60, .68, (diffuseColor.r - diffuseColor.b) / max(diffuseColor.r, .02)) * step(.03, diffuseColor.r);
        vec4 wide = grit(own * grain * vec3(1., .55, 1.)), fine = grit(own * grain * 2.9 + 5.);
        diffuseColor.rgb *= tone * mix(.72 + .56 * (wide.x * .6 + fine.x * .4), 1.15, gold);
        ${hem ? `
        float turn = atan(own.x, own.z), high = own.y;
        float a = sin(turn * 26.) * .014, b = -a;
        float band = smoothstep(.052, .056, high) * smoothstep(.142, .138, high);
        float braid = max(smoothstep(.0085, .0055, abs(high - .097 - a)), smoothstep(.0085, .0055, abs(high - .097 - b)));
        float line = max(smoothstep(.0045, .003, abs(high - .062)), smoothstep(.0045, .003, abs(high - .132)));
        float trim = band * max(braid, line) * step(.25, length(own.xz));
        diffuseColor.rgb = mix(diffuseColor.rgb * mix(1., .55, band), vec3(.62, .38, .11) * (.4 + 1.6 * diffuseColor.b + .3 * fine.x), trim);
        gold = max(gold, trim);` : ''}`)
      .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor = mix(roughnessFactor, .34, gold);')
      .replace('#include <metalnessmap_fragment>', '#include <metalnessmap_fragment>\nmetalnessFactor = gold * .55;')
      .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
        vec3 push = turned * (wide.yzw * .6 + fine.yzw * .5) * .17 * (1. - gold) * smoothstep(9., 1.5, length(vViewPosition));
        normal = normalize(normal - (push - normal * dot(push, normal)));`)
      .replace('#include <emissivemap_fragment>', `#include <emissivemap_fragment>
        float away = 1. - abs(dot(normal, normalize(vViewPosition)));
        totalEmissiveRadiance += rim * pow(away, 3.2) * edge * (.35 + diffuseColor.g * 2.) * smoothstep(-.35, .6, (vec4(normal, 0.) * viewMatrix).y + .25);`);
    shader.uniforms.turned = material.userData.turned = { value: new THREE.Matrix3() };
  };
  return material;
}

/** Gözün camı: karanlık küre, içinde ışıyan iris. `shut` kapağı indirir. */
function eyeMaterial(color, skin) {
  return new THREE.ShaderMaterial({
    uniforms: { tint: { value: new THREE.Color(color) }, skin: { value: new THREE.Color(...skin) }, gaze: { value: new THREE.Vector2() }, shut: { value: 0 }, lit: { value: 1 } },
    vertexShader: 'varying vec3 n; varying vec3 w; void main() { n = normalize(position); w = normalize(mat3(modelMatrix) * position); gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }',
    fragmentShader: `varying vec3 n, w; uniform vec3 tint, skin; uniform vec2 gaze; uniform float shut, lit;
      void main() {
        vec2 p = n.xy - gaze; float r = length(p);
        float light = .25 + .75 * max(0., dot(normalize(w), normalize(vec3(-.4, .8, .5))));
        vec3 c = vec3(.30, .27, .24) * light;
        c = mix(c, tint * lit * (.35 + .9 * smoothstep(.48, .20, r)), smoothstep(.56, .50, r));
        c = mix(c, vec3(.004), smoothstep(.24, .20, r));
        c += smoothstep(.16, .08, length(n.xy - vec2(-.18, .26))) * .9;
        // Kapanan gözde yalnızca kapağın dingin çizgisi kalır.
        vec3 lid = skin * light * (1. - .75 * smoothstep(.09, .02, abs(n.y + .22 - .25 * n.x * n.x)));
        gl_FragColor = vec4(mix(c, lid, step(.5 - n.y * .5, shut - .001)), 1.);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  });
}

/** Eklemli heykel: baş ve kollar kendi ekseninde döner, elindeki eşya koluyla gelir. */
export function statue(parts, { hem = true, eyes = 0xd8a24a, skin = [0.30, 0.20, 0.14], held = { boynuz: 'kol-sag', mizrak: 'kol-sag', kepce: 'kol-sag', kalkan: 'kol-sol', migfer: 'bas' }, ...look } = {}) {
  const node = new THREE.Group(), joints = {};
  const joint = (name) => (joints[name] ??= new THREE.Group());
  for (const [name, part] of Object.entries(parts)) {
    const eye = name.startsWith('goz');
    const material = eye ? eyeMaterial(eyes, skin) : carved(part, { hem: hem && name === 'govde', ...look });
    const piece = mesh(part, material);
    piece.castShadow = piece.receiveShadow = !eye;
    if (!eye) {
      const { userData } = material, turn = new THREE.Matrix4();
      piece.onBeforeRender = (_, __, camera) => { userData.turned?.value.setFromMatrix4(turn.multiplyMatrices(camera.matrixWorldInverse, piece.matrixWorld).extractRotation(turn)); };
    }
    const owner = eye ? 'bas' : held[name] ?? name;
    const group = joint(owner), pivot = parts[owner]?.pivot;
    if (pivot) { group.position.set(...pivot); piece.position.sub(group.position); }
    piece.name = name;
    group.add(piece);
    if (!group.parent) node.add(group);
  }
  const find = (name) => node.getObjectByName(name);
  return {
    node, find, size: 1,
    head: joints.bas, right: joints['kol-sag'], left: joints['kol-sol'], body: joints.govde,
    eyes: ['goz-sag', 'goz-sol'].map(find).filter(Boolean).map((e) => e.material.uniforms),
    /** Heykel canlı dursun diye soluk alır, arada göz kırpar. */
    breathe(t, seed = 0, shut = [0, 0]) {
      const wink = (t + seed * 1.7) % 5.3 < 0.13 ? 1 : 0;
      this.eyes.forEach((eye, i) => { eye.shut.value = Math.max(wink, shut[i]); });
      const breath = Math.sin(t * 1.25 + seed);
      node.scale.set(this.size, this.size * (1 + breath * 0.0035), this.size);
      if (joints.bas) joints.bas.position.y = (parts.bas.pivot?.[1] ?? 0) + breath * 0.003;
    },
  };
}
