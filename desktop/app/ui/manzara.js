'use strict';

/* Odanın duvar kâğıtları: serbest lisanslı resimler, çizerin adı yazılmak zorunda. Kaynakları docs/duvar-kagitlari.md'de. */
const SCENES = { firtina: 'Fırtınada gemi', magara: 'Mağarada ejderha', kizil: 'Kızıl mağarada savaş', ejderha: 'Dev ejderha', kamp: 'Ejderhayla kamp ateşi', savasci: 'Kızıl pelerinli savaşçı', kurt: 'Kurt binicisi', kovalamaca: 'Denizde kovalamaca', gozcu: 'Direkte gözcü', buyucu: 'Boynuzlu büyücü' };
const SCENE_CREDIT = 'Resimler: David Revoy (CC BY 4.0), Blender Foundation | durian.blender.org (CC BY 3.0), Emilien Rotival / Battle for Wesnoth (CC BY-SA 4.0). Küçültüldü.';
// at: öne çıkan kişinin resimdeki yeri; motes: uçuşan tanecik, sayısı ve en kısa süresi.
const SCENE_LOOKS = {
  firtina: { at: [62, 25], motes: null, extra: ['fog', 'bolt'] },
  magara: { at: [38, 55], motes: ['ember', 20, 8], extra: ['fog'] },
  kizil: { at: [45, 70], motes: ['ember', 24, 7], extra: ['blaze'] },
  ejderha: { at: [25, 40], motes: ['rise', 14, 12], extra: ['fog'] },
  kamp: { at: [60, 45], motes: ['ember', 24, 7], extra: ['shine'] },
  savasci: { at: [28, 40], motes: null, extra: ['fog'] },
  kurt: { at: [62, 50], motes: ['rise', 12, 14], extra: ['fog', 'shine'] },
  kovalamaca: { at: [28, 45], motes: null, extra: ['fog', 'bolt'] },
  gozcu: { at: [30, 50], motes: ['rise', 14, 12], extra: ['shine'] },
  buyucu: { at: [50, 45], motes: ['rise', 22, 8], extra: ['fog'] },
};

function scenery(name) {
  const chosen = Object.hasOwn(SCENES, name) ? name : 'firtina';
  const { at, motes, extra } = SCENE_LOOKS[chosen];
  const layer = (className, ...inside) => el('div', { className }, ...inside);
  const picture = (className) => {
    const node = layer(className);
    node.style.backgroundImage = `url("odul/duvar-${chosen}.webp")`;
    return node;
  };
  // Süreler farklı ve başlangıçlar geriden: tanecikler sıra hâlinde akmaz.
  const specks = ([kind, count, shortest]) => layer(`motes ${kind}`, ...Array.from({ length: count }, () => {
    const node = el('i'), time = shortest * (1 + Math.random());
    node.style.cssText = `left:${(Math.random() * 100).toFixed(1)}%;--size:${(Math.random() * 4 + 3).toFixed(1)}px;--sway:${(Math.random() * 120 - 60).toFixed()}px;animation-duration:${time.toFixed(1)}s;animation-delay:-${(Math.random() * time).toFixed(1)}s`;
    return node;
  }));
  const node = el('div', { className: 'scenery', ariaHidden: 'true' }, picture('back'), ...extra.map((kind) => layer(kind)), picture('front'), motes ? specks(motes) : null, layer('shade'));
  node.style.setProperty('--x', `${at[0]}%`);
  node.style.setProperty('--y', `${at[1]}%`);
  node.dataset.scene = chosen;
  return node;
}
