'use strict';

/* Odanın duvar kâğıtları. Tuval kullanmaz; hareketi room.css verir. */
const SCENES = { fiyort: 'Fiyort', agac: 'Yggdrasil', kuyu: "Mimir'in kuyusu", kar: 'Karlı orman', ocak: 'Uzun evin ocağı' };

function scenery(name) {
  // Her açılışta aynı gökyüzü çıksın diye sayılar tohumdan gelir.
  let seed = 7;
  const random = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  const svg = (box, body, fit = 'none') => {
    const node = el('div');
    // Metin sabittir; dışarıdan gelen hiçbir şey buraya girmez.
    node.innerHTML = `<svg viewBox="${box}" preserveAspectRatio="${fit}" fill="currentColor" aria-hidden="true">${body}</svg>`;
    return node;
  };
  const layer = (name, node = el('div')) => { node.className = name; return node; };
  const stars = (count) => svg('0 0 1600 500', Array.from({ length: count }, () =>
    `<circle cx="${(random() * 1600).toFixed()}" cy="${(random() * 480).toFixed()}" r="${(random() * 1.1 + .5).toFixed(1)}" fill="#fff"/>`).join(''), 'xMidYMin slice');
  const ridge = (peaks, low, high) => {
    const points = Array.from({ length: peaks * 2 + 1 }, (_, i) =>
      `${(i / (peaks * 2) * 1600 + (i % (peaks * 2) ? random() * 50 - 25 : 0)).toFixed()},${(300 - (i % 2 ? high : low) * (.7 + random() * .3)).toFixed()}`);
    return svg('0 0 1600 300', `<polygon points="0,300 ${points.join(' ')} 1600,300"/>`);
  };
  const wave = () => svg('0 0 1600 16', `<path fill="none" stroke="currentColor" stroke-width="2" d="M0 8 ${Array.from({ length: 20 }, (_, i) => `q20 ${i % 2 ? 10 : -10} 40 0 t40 0`).join(' ')}"/>`);
  const ship = svg('0 0 74 58', '<path d="M4 34c8 14 58 14 66-2-2 0-3-4-1-8-5 3-6 12-14 13H18C10 36 9 28 5 25c2 4 1 8-1 9z"/><path d="M36 4h2v33h-2z"/><path opacity=".8" d="M20 9q17 5 34 0-4 10 0 21-17 5-34 0 4-11 0-21z"/>', 'xMidYMax meet');
  // Süreler farklı ve başlangıçlar geriden: tanecikler sıra hâlinde akmaz, durdurulunca da yerlerinde kalır.
  const motes = (kind, count, shortest) => layer(`motes ${kind}`, el('div', {}, ...Array.from({ length: count }, () => {
    const node = el('i'), time = shortest * (1 + random());
    node.style.cssText = `left:${(random() * 100).toFixed(1)}%;--size:${(random() * 4 + 3).toFixed(1)}px;--sway:${(random() * 120 - 60).toFixed()}px;animation-duration:${time.toFixed(1)}s;animation-delay:-${(random() * time).toFixed(1)}s`;
    return node;
  })));
  const tree = () => {
    const strokes = {}, leaves = [];
    const grow = (x, y, angle, length, width, depth) => {
      const [x2, y2] = [x + Math.cos(angle) * length, y + Math.sin(angle) * length];
      const bend = (random() - .5) * length * .5;
      (strokes[width.toFixed()] ??= []).push(`M${x.toFixed()} ${y.toFixed()}Q${((x + x2) / 2 + bend).toFixed()} ${((y + y2) / 2).toFixed()} ${x2.toFixed()} ${y2.toFixed()}`);
      if (!depth) { if (angle < 0) leaves.push(`<circle cx="${x2.toFixed()}" cy="${y2.toFixed()}" r="${(14 + random() * 22).toFixed()}"/>`); return; }
      for (const side of [-1, 1]) grow(x2, y2, angle + side * (.26 + random() * .3), length * (.72 + random() * .12), Math.max(1, width * .62), depth - 1);
    };
    grow(500, 560, -Math.PI / 2, 150, 46, 7);
    for (const angle of [.35, .8, 2.35, 2.8]) grow(500, 555, angle, 110, 22, 3);
    const wood = Object.entries(strokes).map(([width, all]) => `<path stroke-width="${width}" d="${all.join('')}"/>`).join('');
    return svg('0 0 1000 760', `<g class="crown">${leaves.join('')}</g><g fill="none" stroke="currentColor" stroke-linecap="round">${wood}</g>`, 'xMidYMax meet');
  };
  const pines = (count, height) => svg('0 0 1600 300', Array.from({ length: count }, (_, i) => {
    const x = (i + random()) * 1600 / count, h = height * (.6 + random() * .4), w = h * .24;
    return `<path d="M${[0, 1, 2].map((n) => `${x.toFixed()} ${(300 - h + n * h * .22).toFixed()}l${(w * (.5 + n * .25)).toFixed()} ${(h * .42).toFixed()}h-${(w * (1 + n * .5)).toFixed()}z`).join('M')}"/>`;
  }).join('') + '<path d="M0 290h1600v10H0z"/>', 'xMidYMax slice');
  const cabin = svg('0 0 120 80', '<path d="M10 42 60 10l50 32v6h-8v32H18V48h-8z"/><path class="lit" d="M34 52h14v14H34zM72 52h14v14H72z"/>', 'xMidYMax meet');
  const well = svg('0 0 400 150', `<ellipse class="water" cx="200" cy="44" rx="150" ry="30"/>${[1, 2, 3].map((n) => `<ellipse class="ripple r${n}" cx="200" cy="44" rx="150" ry="30"/>`).join('')}
    <path fill-rule="evenodd" d="M20 44a180 40 0 0 1 360 0v70a180 36 0 0 1-360 0zM50 44a150 30 0 0 0 300 0 150 30 0 0 0-300 0z"/>
    <path class="seam" d="M22 78q178 72 356 0M24 104q176 66 352 0M70 78v28M130 92v28M200 97v28M270 92v28M330 78v28M100 111v30M165 121v26M235 121v26M300 111v30"/>`, 'xMidYMax meet');
  const post = () => svg('0 0 120 800', '<path d="M34 0h52v800H34z"/><path d="M14 120h92l-20 40H34zM20 0h80v26H20z"/><path class="seam" d="M60 200q26 30 0 60t0 60 0 60 0 60 0 60 0 60 0 60 0 60M60 200q-26 30 0 60t0 60 0 60 0 60 0 60 0 60 0 60 0 60"/>', 'xMidYMid slice');
  const flame = () => svg('0 0 300 160', '<path class="f1" d="M60 160C30 110 92 96 84 40c40 34 30 60 48 74 6-34 34-46 28-98 48 42 34 84 52 100 8-12 10-22 8-34 34 34 28 60 16 78z"/><path class="f2" d="M96 160c-14-32 24-44 22-76 26 22 20 42 34 50 8-18 20-28 18-52 28 28 24 58 24 78z"/>', 'xMidYMax meet');
  const scenes = {
    fiyort: () => [layer('stars', stars(90)), layer('stars two', stars(50)), layer('aurora'), layer('aurora two'), layer('far', ridge(5, 90, 260)), layer('mist'),
      layer('near', ridge(7, 50, 170)), layer('ship', ship), ...[1, 2, 3].map((n) => layer(`wave w${n}`, wave()))],
    agac: () => [layer('stars', stars(90)), layer('stars two', stars(50)), layer('halo'), layer('tree', tree()), layer('mist'), motes('leaf', 16, 16)],
    kuyu: () => [layer('stars', stars(60)), layer('beam'), layer('well', well), motes('rise', 20, 12)],
    kar: () => [layer('stars', stars(70)), layer('moon'), layer('far', pines(34, 210)), layer('mist'), layer('cabin', cabin), layer('near', pines(17, 290)), layer('ground'), motes('snow', 34, 13)],
    ocak: () => [layer('halo'), layer('post left', post()), layer('post right', post()), layer('flame', flame()), motes('ember', 24, 7)],
  };
  const chosen = Object.hasOwn(scenes, name) ? name : 'fiyort';
  const node = el('div', { className: 'scenery', ariaHidden: 'true' }, ...scenes[chosen]());
  node.dataset.scene = chosen;
  return node;
}
