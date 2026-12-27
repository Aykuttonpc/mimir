"""blender -b --factory-startup -P hikaye.py -- <glb klasörü> [ad ...]: Mimir'in Hikâyesi'nin modelleri."""
import math
import os
import random
import sys

import numpy as np
from mathutils import Matrix, Vector

BURA = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [BURA, os.path.join(BURA, '..', 'tur'), os.path.join(BURA, '..', 'odul')]
sys.dont_write_bytecode = True
import dunyalar  # noqa: E402
import figur  # noqa: E402
import ortak  # noqa: E402
import yazim  # noqa: E402
import yerler  # noqa: E402
from uret import al, karis, puruz  # noqa: E402


# Renk köşelere yazıldığından bunlar yalnızca parça adıdır.
ortak.MALZEME.update({ad: ortak.MALZEME['tas'] for ad in ('goz-sag', 'goz-sol', 'boynuz', 'agiz', 'ortu', 'dag', *dunyalar.AD)})


def yaz(klasor, ad, dugumler, eksen=None):
    yazim.glb(os.path.join(klasor, f'hikaye-{ad}.glb'), dugumler, eksen)


def duz(ton, koyu=.25):
    return lambda p, n, g: karis(np.array(ton) * .8, np.array(ton) * 1.2, .5 + .5 * puruz(p, 8)) * (koyu + (1 - koyu) * g)[:, None]


def yakala(renkler):
    """Biriken ortak parçaları malzeme adına göre boyayıp tek ağ yapar."""
    l = al()
    yazim.golge(l, .3, 28)
    return yazim.birlestir([yazim.ag(o, duz(renkler[o.name.split('.')[0]])) for o in l])


CELIK, ALTIN, AHSAP, AHSAP2 = (.52, .58, .68), (.80, .50, .16), (.34, .20, .11), (.18, .10, .06)
TON = {'celik': CELIK, 'altin': ALTIN, 'ahsap': AHSAP, 'ahsap_koyu': AHSAP2}


def mizrak(el, boy=2.25):
    """Gungnir: dişbudak sap, altın bilezikler ve yaprak ağızlı temren."""
    x, y, _ = el
    M = Matrix.Translation((x, y - .012, 0))
    ortak.torna([(0, .02), (.012, .02), (.014, .10), (.0155, 1.1), (.0135, boy - .30), (0, boy - .30)], 'ahsap', 10, 60, donusum=M)
    for z in (.10, .13, 1.48, 1.51, boy - .33, boy - .30, boy - .27):
        ortak.torna([(.010, z - .009), (.021, z - .007), (.023, z), (.021, z + .007), (.010, z + .009)], 'altin', 12, 60, donusum=M)
    t = boy - .27
    for don in (0, math.pi / 2):
        g = [(0, t, .008), (.012, t + .03, .010), (.040, t + .09, .011), (.034, t + .15, .010), (0, t + .30, .002)]
        yarim = [(a, z) for a, z, _ in g] if don == 0 else [(a * .28, z) for a, z, _ in g]
        dis = yarim + [(-a, z) for a, z in yarim[-2:0:-1]]
        ortak.levha(dis, .012 if don == 0 else .02, .0055, 'celik', y=-.006 if don == 0 else -.01, donusum=M @ Matrix.Rotation(don, 4, 'Z'), aci=20)
    return yakala(TON)


def odin(klasor):
    figur.kisi('odin', yaz, klasor,
               bas={'sakal': 2.9, 'sapka': True, 'tasma': 1}, pel={'acik': .50}, tohum=.4,
               kollar={'sag': {'omuz': (-.215, .0, 1.36), 'dirsek': (-.36, -.03, 1.13), 'bilek': (-.36, -.25, 1.20)},
                       'sol': {'omuz': (.215, .0, 1.36), 'dirsek': (.33, .0, 1.09), 'bilek': (.25, -.20, 1.00), 'avuc': 1}},
               ek={'dugum': lambda e: {'mizrak': mizrak(e['el-sag'])}})


def boynuz(M=Matrix(), dilim=16, n=26):
    """Gjallarhorn: ağızlığı başlangıç noktasında, kıvrılıp yukarı açılan altın bilezikli boynuz."""
    yol = ortak.egri([(0, 0, 0, .011), (.045, 0, -.06, .017), (.13, 0, -.125, .028), (.25, 0, -.135, .042), (.37, 0, -.07, .058), (.45, 0, .055, .074), (.475, 0, .165, .086)], n)
    ortak.supur(yol, yol[:, 3], yol[:, 3], 'boynuz', m=dilim, on=(0, 1, 0), aci=70, donusum=M)
    # Ağzın içi koyu kalsın ki dolu bir çubuk gibi durmasın.
    P, T = [Vector(q[:3]) for q in yol], None
    for i, kat in ((1, 1.5), (int(n * .30), 1.16), (int(n * .34), 1.16), (int(n * .62), 1.10), (int(n * .66), 1.10), (n - 3, 1.07), (n - 1, 1.12)):
        T = (P[min(i + 1, n - 1)] - P[i - 1]).normalized()
        r = yol[i, 3]
        D = M @ Matrix.Translation(P[i]) @ T.to_track_quat('Z', 'Y').to_matrix().to_4x4()
        g = .008 + r * .07
        ortak.torna([(r * .8, -g), (r * kat, -g * .8), (r * kat * 1.05, 0), (r * kat, g * .8), (r * .8, g)], 'altin', dilim + 4, 50, donusum=D)
    r = yol[-1, 3]
    D = M @ Matrix.Translation(P[-1]) @ T.to_track_quat('Z', 'Y').to_matrix().to_4x4()
    ortak.torna([(0, .004), (r * .80, .004), (r * .90, .010), (r * .90, .002), (0, .002)], 'agiz', dilim + 4, 50, donusum=D)
    return yakala({'boynuz': (.62, .46, .28), 'altin': ALTIN, 'agiz': (.03, .02, .015)})


def mimir(klasor):
    figur.kisi('mimir', yaz, klasor, tohum=2.1, yaka=.96,
               bas={'sakal': 3.7, 'tac': True, 'tasma': 1}, pel={'acik': .42, 'genis': .42, 'derin': .36, 'kat': 11},
               renkler={'pelerin': (.11, .20, .17), 'gomlek': (.42, .37, .28), 'kumas': (.34, .30, .23), 'sac': (.74, .73, .69), 'kurk': (.36, .33, .27), 'sus': (.62, .50, .22)},
               kollar={'sag': {'omuz': (-.215, .0, 1.36), 'dirsek': (-.33, -.04, 1.10), 'bilek': (-.17, -.27, 1.12)},
                       'sol': {'omuz': (.215, .0, 1.36), 'dirsek': (.33, .0, 1.09), 'bilek': (.24, -.21, 1.02), 'avuc': 1}},
               ek={'dugum': lambda e: {'boynuz': boynuz(Matrix.Translation(Vector(e['el-sag']) + Vector((-.02, -.02, .06))) @ Matrix.Rotation(2.6, 4, 'Z') @ Matrix.Translation((-.14, 0, .13)))}})


def bas(klasor):
    """Mimir'in başı, yakın plan: gözleri kapalı, taşın üstünde otlarla çevrili."""
    from figur import yuz
    from uret import kaya, tas_rengi, tuy
    from yontu import ag, elips, gizli_sil
    s, c = .30, np.array((0, 0, .46))
    yer = lambda P: (P - c.astype('f4')) / s
    ayar = dict(kapali=True, sakal=1.5, tac=True)
    alan = lambda ad: (lambda P: yuz(yer(P), **ayar)[ad] * s)

    def ortu(P):
        x, y, z = P[..., 0], P[..., 1], P[..., 2]
        a, r = np.arctan2(x, -y), np.sqrt(x * x + y * y)
        d = elips(P, (0, -.03, -.06), (.56, .55, .19))
        kat = np.sin(a * 11 + 3 * np.sin(r * 9) + np.sin(a * 3)) * np.clip((r - .2) * 4, 0, 1)
        return np.maximum(d + .016 * kat, -.17 - z)
    l = [ag(alan(a), (-.42, -.48, -.22), (.42, .46, .84), .0085, u, a) for a, u in (('ten', 7000), ('sac', 10000), ('sus', 1200))]
    for o, digr in zip(l, (('sac', 'sus'), ('ten', 'sus'), ('ten', 'sac'))):
        gizli_sil(o, [alan(a) for a in digr] + [ortu])
    l.append(ag(ortu, (-.62, -.64, -.20), (.62, .58, .18), .014, 3600, 'ortu'))
    boya = {'ten': (.44, .36, .30), 'sac': (.66, .66, .62), 'sus': (.62, .50, .22), 'ortu': (.17, .20, .24)}
    rng = random.Random(3)
    ortak.parcalar.clear()
    kaya(Matrix.Translation((0, .0, -.40)), (.74, .70, .30), rng, 9, 5, .07)
    kaya(Matrix.Translation((.02, .02, -.80)), (.90, .84, .26), rng, 7, 4.5, .09)
    taslar = al()

    def ust(a, R):
        return Vector((R * math.sin(a), -.03 - R * math.cos(a), -.06 + .19 * math.sqrt(max(0, 1 - (R / .555) ** 2))))
    # Şifalı otlar örtünün üstünde çelenk olur; çiçekler yaprakların arasına oturur.
    for i in range(330):
        a = i * 2.39996
        R = rng.uniform(.33, .53)
        yon = Vector((math.cos(a), math.sin(a), 0)) * rng.choice((-1, 1)) + Vector((math.sin(a), -math.cos(a), 0)) * rng.uniform(-.2, .9)
        tuy(ust(a, R) - Vector((0, 0, .008)), yon + Vector((0, 0, rng.uniform(.10, .75))), Vector((0, 0, 1)) + Vector((rng.gauss(0, .3), rng.gauss(0, .3), 0)), rng.uniform(.09, .17), rng.uniform(.014, .027), .3, rng.uniform(-.3, .3), n=4)
    ot = al()
    for i in range(34):
        a = i * 2.39996 + .4
        p = ust(a, rng.uniform(.36, .52)) + Vector((0, 0, .035))
        for q in range(5):
            b = q * 2 * math.pi / 5 + i
            tuy(p, (math.cos(b), math.sin(b), .5), (0, 0, 1), .030, .013, .1, n=3)
    cicek = al()
    yazim.golge(l + taslar, .5, 40)
    yazim.golge(ot + cicek, .06, 8)
    yesil = lambda p, n, g: karis((.12, .22, .09), (.32, .42, .19), .5 + puruz(p, 7)) * (.45 + .55 * g)[:, None]
    yaz(klasor, 'bas', {
        'bas': yazim.birlestir([yazim.ag(o, duz(boya[o.name.split('.')[0]], .12)) for o in l]),
        'tas': yazim.birlestir([yazim.ag(o, tas_rengi(4 + i, .3)) for i, o in enumerate(taslar)]),
        'ot': yazim.birlestir([yazim.ag(o, yesil) for o in ot] + [yazim.ag(o, lambda p, n, g: np.tile((.72, .66, .80), (len(p), 1))) for o in cicek])})


KOL_SOL = {'omuz': (.215, .0, 1.36), 'dirsek': (.33, .0, 1.09), 'bilek': (.24, -.21, 1.02), 'avuc': 1}


def norn(klasor):
    """Üç norn aynı heykelin üç rengidir; elindeki kepçeyle ağacı sular."""
    def kepce(e):
        M = Matrix.Translation(Vector(e['el-sag']) + Vector((0, -.02, -.02)))
        ortak.supur([(0, .10, .02), (0, -.08, .0), (0, -.20, -.04)], (.013, .012, .012), (.013, .012, .012), 'ahsap', m=7, donusum=M)
        ortak.torna([(0, -.075), (.045, -.07), (.080, -.03), (.090, .01), (.080, .01), (.066, -.025), (0, -.055)], 'altin', 16, 60, donusum=M @ Matrix.Translation((0, -.27, -.03)))
        return {'kepce': yakala(TON)}
    figur.kisi('norn', yaz, klasor, bas={'sakal': 0, 'biyik': 0, 'tac': True, 'genc': 1}, tohum=3.3, yaka=.88,
               pel={'acik': .36, 'genis': .40, 'derin': .35, 'kat': 13},
               renkler={'pelerin': (.40, .44, .50), 'gomlek': (.62, .60, .56), 'kumas': (.56, .55, .52), 'ten': (.60, .47, .38), 'sac': (.42, .33, .25), 'kurk': (.60, .60, .60)},
               kollar={'sag': {'omuz': (-.205, .0, 1.35), 'dirsek': (-.31, -.05, 1.12), 'bilek': (-.20, -.27, 1.16)}, 'sol': KOL_SOL},
               ek={'dugum': kepce})


def hoenir(klasor):
    figur.kisi('hoenir', yaz, klasor, bas={'sakal': .25, 'biyik': .6, 'tac': True, 'genc': 1}, tohum=1.2,
               pel={'acik': .52, 'genis': .43},
               renkler={'pelerin': (.31, .13, .15), 'gomlek': (.50, .45, .36), 'kumas': (.44, .39, .31), 'ten': (.56, .42, .33), 'sac': (.60, .45, .29), 'kurk': (.50, .45, .37)},
               kollar={'sag': {'omuz': (-.215, .0, 1.36), 'dirsek': (-.33, .0, 1.09), 'bilek': (-.22, -.22, 1.02), 'avuc': 1}, 'sol': KOL_SOL})


def heimdall(klasor):
    figur.kisi('heimdall', yaz, klasor, bas={'sakal': .9, 'biyik': .8, 'tac': True, 'sac': 'uzun'}, tohum=5.1, yaka=1.02,
               pel={'acik': .55, 'genis': .42},
               renkler={'pelerin': (.56, .60, .68), 'gomlek': (.36, .40, .47), 'kumas': (.40, .44, .52), 'ten': (.60, .47, .39), 'sac': (.66, .60, .47), 'kurk': (.68, .70, .74)},
               kollar={'sag': {'omuz': (-.215, .0, 1.36), 'dirsek': (-.33, -.04, 1.10), 'bilek': (-.17, -.27, 1.12)}, 'sol': KOL_SOL})


def savasci(klasor):
    """Saflardaki nöbetçi; çok kez çizildiği için hafif tutulur."""
    def silah(e):
        dug = {'mizrak': mizrak(e['el-sag'], 2.15)}
        yerler.kalkan(Matrix.Translation(Vector(e['el-sol']) + Vector((.03, -.07, -.02))) @ Matrix.Rotation(math.pi / 2, 4, 'X'), 'bez', 18)
        dug['kalkan'] = yerler.topla(al(), .3, 20)
        ortak.torna([(0, .245), (.035, .215), (.085, .165), (.128, .085), (.146, .0), (.150, -.02), (.140, -.02), (.10, .06), (0, .19)], 'celik', 14, 60, donusum=Matrix.Translation((0, .012, 1.69)))
        ortak.torna([(.138, -.022), (.156, -.020), (.158, .012), (.140, .014)], 'altin', 14, 60, donusum=Matrix.Translation((0, .012, 1.69)))
        ortak.levha([(-.014, 1.70), (.014, 1.70), (.018, 1.63), (0, 1.615), (-.018, 1.63)], .014, .003, 'celik', y=-.172)
        dug['migfer'] = yakala(TON)
        return dug
    figur.kisi('savasci', yaz, klasor, bas={'sakal': 1.1, 'biyik': .9, 'sac': 'kisa'}, tohum=.9, ucgen=(1500, 500, 1500, 900),
               pel={'acik': .55, 'kat': 7}, renkler={'pelerin': (.20, .22, .25), 'gomlek': (.27, .25, .23), 'kumas': (.25, .23, .22), 'sac': (.34, .28, .22), 'kurk': (.27, .24, .21)},
               kollar={'sag': {'omuz': (-.215, .0, 1.36), 'dirsek': (-.36, -.03, 1.13), 'bilek': (-.36, -.25, 1.20)},
                       'sol': {'omuz': (.215, .0, 1.36), 'dirsek': (.33, -.02, 1.10), 'bilek': (.22, -.25, 1.10)}},
               ek={'dugum': silah})


def horn(klasor):
    yaz(klasor, 'boynuz', {'boynuz': boynuz(dilim=28, n=44)})


HEPSI = {'odin': odin, 'mimir': mimir, 'bas': bas, 'boynuz': horn, 'dunyalar': lambda k: dunyalar.uret(k, yaz), 'norn': norn, 'hoenir': hoenir, 'heimdall': heimdall, 'savasci': savasci,
         **{ad: (lambda k, f=f: f(k, yaz)) for ad, f in yerler.HEPSI.items()}}
if __name__ == '__main__':
    klasor, *adlar = sys.argv[sys.argv.index('--') + 1:]
    for ad in adlar or HEPSI:
        ortak.temizle()
        HEPSI[ad](klasor)
