"""blender -b --factory-startup -P uret.py -- <glb klasörü> [ad ...]: tur sonu sahnelerinin modelleri."""
import math
import os
import random
import sys

import bmesh
import numpy as np
from mathutils import Matrix, Vector, noise

BURA = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [BURA, os.path.join(BURA, '..', 'odul')]
sys.dont_write_bytecode = True
import ortak  # noqa: E402
import yazim  # noqa: E402
from ortak import bitir, egri, halkalar, supur  # noqa: E402

YUKARI = Vector((0, 0, 1))
# Renk köşelere yazıldığından bunlar yalnızca parça adıdır.
ortak.MALZEME.update({ad: ortak.MALZEME['tas'] for ad in ('govde', 'tuy', 'kol', 'goz', 'toprak')})


def karis(a, b, t):
    t = np.clip(np.asarray(t, float), 0, 1)[..., None]
    return np.asarray(a) * (1 - t) + np.asarray(b) * t


def puruz(p, sik, tohum=0.0):
    """Konuma bağlı -1..1 leke; taş ve kabuk tek renk kalmasın."""
    return np.array([noise.noise(Vector(x) * sik + Vector((tohum, tohum * 2, 0))) for x in p])


def al():
    """Biriken parçaları alıp listeyi boşaltır."""
    son = list(ortak.parcalar)
    ortak.parcalar.clear()
    return son


def yaz(klasor, ad, dugumler):
    yazim.glb(os.path.join(klasor, f'tur-{ad}.glb'), dugumler)


# ───── Kuzgun: gövde ve iki parçalı sol kanat; sağ kanat aynasıdır ─────

def tuy(kok, yon, yuz, boy, en, egim=0.0, yana=0.0, n=6):
    """Uçarken görünen ince tüy: sırtı kalkık tek yüzey, ucu yuvarlak."""
    yon, yuz = Vector(yon).normalized(), Vector(yuz).normalized()
    yan = yuz.cross(yon).normalized()
    bm = bmesh.new()
    sira = []
    for t in np.linspace(0, 1, n):
        g = float(np.interp(t, [0, .15, .6, .85, .96, 1], [.55, .9, 1, .82, .45, .10])) * en
        c = Vector(kok) + yon * boy * t - yuz * egim * boy * t * t + yan * yana * boy * t * t
        sira.append([bm.verts.new(c - yan * g), bm.verts.new(c + yuz * en * .22), bm.verts.new(c + yan * g * .8)])
    for a, b in zip(sira, sira[1:]):
        for i in (0, 1):
            bm.faces.new((a[i], b[i], b[i + 1], a[i + 1]))
    bitir(bm, 'tuy', 60)


def kuzgun(klasor):
    # Uçuş yönü +X; gaga önde, kuyruk arkada.
    g = egri([(-.50, 0, .015, .035, .05), (-.36, 0, .005, .085, .10), (-.16, 0, -.015, .135, .145), (.06, 0, -.02, .150, .155),
              (.24, 0, .005, .125, .125), (.37, 0, .035, .095, .092), (.47, 0, .055, .088, .080), (.56, 0, .055, .066, .060),
              (.62, 0, .045, .036, .034)], 26)
    supur(g, g[:, 3], g[:, 4], 'govde', m=14, aci=80)
    u = egri([(.565, 0, .062, .046, .036), (.66, 0, .062, .040, .026), (.75, 0, .045, .026, .015), (.815, 0, .008, .004, .003)], 10)
    supur(u, u[:, 3], u[:, 4], 'gaga', m=8, aci=60)
    u = egri([(.56, 0, .022, .024, .030), (.66, 0, .014, .018, .020), (.755, 0, .006, .004, .004)], 7)
    supur(u, u[:, 3], u[:, 4], 'gaga', m=6, aci=60)
    for s in (-1, 1):
        ortak.kure(.0135, 'goz', (.515, s * .066, .078), 8)
    # Boğaz tüyleri kabarık, kuyruk kama biçiminde.
    for sira, x in enumerate((.36, .27, .17, .06, -.06, -.18, -.29)):
        i = int(np.argmin(abs(g[:, 0] - x)))
        c, ra, rb = g[i][:3], g[i, 3], g[i, 4]
        for q in range(12):
            a = (q + .5 * (sira % 2)) * 2 * math.pi / 12
            d = Vector((0, math.sin(a), math.cos(a)))
            kok = Vector(c) + Vector((0, d.y * rb, d.z * ra)) * .97
            tuy(kok, Vector((-1, 0, 0)) + d * (.10 - .16 * max(0, -x)), d, .19, .040, .06, n=4)
    for i in (-4, 4, -3, 3, -2, 2, -1, 1, 0):
        a = math.radians(i * 7.5)
        tuy((-.40, i * .013, .012 + .004 * (4 - abs(i))), (-math.cos(a), math.sin(a), -.04), (0, 0, 1), .52 - .030 * abs(i), .047, .02, n=6)
    govde = al()

    # Kol: omuz başlangıç noktasıdır, dirsekten sonrası ayrı parça olur ki kanat bükülebilsin.
    def kol(noktalar, ad):
        q = egri(noktalar, 9)
        supur(q, q[:, 3], q[:, 4], ad, m=8, on=(0, 0, 1), aci=80)

    kol([(.05, -.02, 0, .085, .040), (.10, .22, .012, .072, .034), (.135, .50, .016, .055, .026)], 'kol')
    for i in range(9):
        t = i / 8
        tuy((-.02 + .05 * t, .03 + .47 * t, -.004), (-1, .05 + .16 * t, -.02), (0, 0, 1), .40 + .05 * t, .056, .05, n=6)
    for k, (dz, L, n) in enumerate(((.012, .25, 9), (.026, .15, 9))):
        for i in range(n):
            t = (i + .5 * (k % 2)) / (n - .5)
            tuy((.05 + .05 * t - .02 * k, .02 + .48 * t, dz), (-1, .08 + .12 * t, .02), (0, 0, 1), L, .046, .10, n=4)
    ic = al()

    kol([(0, -.02, 0, .055, .026), (.035, .13, .004, .046, .020), (.01, .30, .002, .028, .012), (-.05, .42, 0, .010, .005)], 'kol')
    # El tüyleri yelpaze gibi açılır; aralarından gök görünür.
    for i in range(10):
        t = i / 9
        a = math.radians(172 - 118 * t ** 1.15)
        kok = Vector((float(np.interp(t, [0, .5, 1], [-.03, .0, -.02])), .01 + .37 * t, -.004 + .003 * i))
        L = float(np.interp(t, [0, .35, .7, .9, 1], [.44, .55, .66, .62, .52]))
        tuy(kok, (math.cos(a), math.sin(a), 0), (0, 0, 1), L, .046 - .010 * t, -.05 - .10 * t, .07, n=8)
    for k, (dz, L, n) in enumerate(((.014, .24, 8), (.025, .14, 7))):
        for i in range(n):
            t = (i + .5 * (k % 2)) / n
            a = math.radians(172 - 95 * t)
            tuy((.015 - .02 * t, .01 + .36 * t, dz), (math.cos(a), math.sin(a), .02), (0, 0, 1), L * (1 - .25 * t), .040, .08, n=4)
    dis = al()

    yazim.golge(govde, .35)
    yazim.golge(ic, .35)
    yazim.golge(dis, .35)

    def renk(o):
        def f(p, n, g):
            ton = {'gaga': (.30, .31, .35), 'goz': (1, 1, 1)}.get(o.name.split('.')[0], (.42, .47, .58))
            return karis(ton, (.55, .52, .72), .5 + .5 * puruz(p, 5)) * (.35 + .65 * g)[:, None]
        return f
    topla = lambda l: yazim.birlestir([yazim.ag(o, renk(o)) for o in l])
    yaz(klasor, 'kuzgun', {'govde': topla([o for o in govde if not o.name.startswith('goz')]),
                           'goz': topla([o for o in govde if o.name.startswith('goz')]),
                           'kanat-ic': topla(ic), 'kanat-dis': topla(dis)})


# ───── Taş, toprak, kök ─────

def kaya(M, boyut, rng, kat=3, us=3.2, kir=.10):
    """Köşeleri yıpranmış taş: üstelips, sonra iri ve ince pürüz."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=2)
    bmesh.ops.subdivide_edges(bm, edges=bm.edges[:], cuts=kat, use_grid_fill=True)
    t = Vector((rng.uniform(0, 50), rng.uniform(0, 50), rng.uniform(0, 50)))
    en = min(boyut)
    for v in bm.verts:
        d = v.co.copy()
        v.co = d / (abs(d.x) ** us + abs(d.y) ** us + abs(d.z) ** us) ** (1 / us)
        n = v.co.normalized()
        v.co = Vector((v.co.x * boyut[0], v.co.y * boyut[1], v.co.z * boyut[2]))
        v.co += n * en * (kir * noise.noise(v.co * 1.6 / en + t) + kir * .5 * noise.noise(v.co * 4.5 / en + t))
    return bitir(bm, 'tas', 75, donusum=M)


def halka_tas(rng, k, r, z, boyut, kay=0.0, oyn=.03, kat=3):
    for i in range(k):
        a = (i + rng.uniform(-.06, .06)) * 2 * math.pi / k + kay
        d = Vector((math.cos(a), math.sin(a), 0))
        M = (Matrix.Translation(d * (r + rng.uniform(-oyn, oyn)) + YUKARI * (z + rng.uniform(-oyn, oyn) * .5))
             @ Matrix.Rotation(a + rng.uniform(-.06, .06), 4, 'Z') @ Matrix.Rotation(rng.uniform(-.05, .05), 4, 'X'))
        kaya(M, [b * rng.uniform(.92, 1.06) for b in boyut], rng, kat)


def toprak(yuk, r0, r1, halka=16, dilim=48):
    bm = bmesh.new()
    sira = []
    for R in r0 + (r1 - r0) * np.linspace(0, 1, halka) ** 1.6:
        sira.append([Vector((R * math.cos(a), R * math.sin(a), yuk(R * math.cos(a), R * math.sin(a))))
                     for a in np.linspace(0, 2 * math.pi, dilim, endpoint=False)])
    halkalar(bm, sira, uclar=False)
    for f in bm.faces:
        if f.normal.z < 0:
            f.normal_flip()
    o = bitir(bm, 'toprak', 80)
    if sum(p.normal.z for p in o.data.polygons) < 0:
        o.data.flip_normals()
    return o


def tas_rengi(tohum, yosun=.5):
    tint = random.Random(tohum).uniform(-1, 1)

    def f(p, n, g):
        c = karis((.30, .33, .38), (.46, .45, .43), .5 + .35 * tint + .5 * puruz(p, 3.1, tohum % 17))
        c = c * (1 + .28 * puruz(p, 11, 3))[:, None]
        y = (n[:, 2] - .25) * 1.1 + puruz(p, 2.3, 9) * 1.3 - (1 - yosun)
        return karis(c, (.13, .17, .08), y) * (.16 + .84 * g)[:, None]
    return f


def kabuk_rengi(p, n, g):
    c = karis((.24, .165, .11), (.40, .30, .21), .5 + puruz(p * (1, 1, .35), 7))
    c = karis(c, (.17, .19, .09), (n[:, 2] - .55) * 1.3 + puruz(p, 2, 4))
    return c * (.14 + .86 * g)[:, None]


def toprak_rengi(p, n, g):
    c = karis((.075, .085, .055), (.15, .13, .09), .5 + puruz(p, 2.2))
    return c * (1 + .3 * puruz(p, 9))[:, None] * (.18 + .82 * g)[:, None]


def dolgun(yol, n, m=9, tohum=0, bogum=.13):
    """Budaklı kök ya da dal; kesiti boyunca dalgalanır ki boru gibi durmasın."""
    q = egri(yol, n)
    w = np.arange(n)
    ra = q[:, 3] * (1 + bogum * np.sin(w * 1.3 + tohum) + bogum * .5 * np.sin(w * 2.9 + tohum * 2))
    rb = q[:, 3] * (1 + bogum * np.cos(w * 1.1 + tohum * 1.7))
    a = np.linspace(0, 2 * math.pi, m, endpoint=False)
    s = 1 + .16 * np.cos(3 * a + tohum) + .07 * np.cos(5 * a - tohum)
    return supur(q, ra, rb, 'kok', sec=np.stack([np.cos(a) * s, np.sin(a) * s], 1), on=(.13, .21, .97), aci=130)


# ───── Mimir'in kuyusu ─────

def kuyu(klasor):
    rng = random.Random(11)
    halka_tas(rng, 13, 1.30, -.26, (.20, .30, .17), kat=2)
    halka_tas(rng, 12, 1.24, .04, (.19, .31, .15), .2)
    k = 12
    for i in range(k):
        a = i * 2 * math.pi / k - math.pi / 2
        d = Vector((math.cos(a), math.sin(a), 0))
        M = Matrix.Translation(d * 1.27 + YUKARI * (.285 + rng.uniform(-.012, .012))) @ Matrix.Rotation(a, 4, 'Z') @ Matrix.Rotation(rng.uniform(-.03, .03), 4, 'Y')
        kaya(M, (.265, .318, .115), rng, 4, 4.5, .07)
    for _ in range(26):
        a, R = rng.uniform(0, 2 * math.pi), rng.uniform(1.75, 4.2)
        b = rng.uniform(.06, .20) * (1 if R < 3 else 1.6)
        M = Matrix.Translation((R * math.cos(a), R * math.sin(a), yer(R * math.cos(a), R * math.sin(a)) + b * .2)) @ Matrix.Rotation(rng.uniform(0, 3), 4, 'Z')
        kaya(M, (b, b * rng.uniform(.7, 1.2), b * .62), rng, 2, 2.6, .2)
    taslar = al()

    # Yggdrasil'in üç kökünden biri bu kuyuya uzanır; kökler taşın üstünden aşıp suya değer.
    for j, (a, b, s) in enumerate(((118, 26, 1.25), (62, -22, 1.0), (176, 30, .8), (6, -28, .72), (228, 20, .55), (322, -24, .5))):
        n = []
        # Kökün ucu toprağa gömülür; hikâyede kamera arkasına da dolanır.
        for f, R, z, r in ((-.28, 6.1, -.75, .27), (-.15, 5.2, -.02, .27), (0, 4.2, .25, .26), (.2, 3.0, .30, .22), (.42, 2.15, .22, .18), (.62, 1.72, .36, .145),
                           (.78, 1.38, .52, .115), (.9, 1.08, .40, .082), (1, .97, .08, .052), (1.05, .95, -.22, .02)):
            w = math.radians(a + b * math.sin(f * 2.4))
            n.append((R * math.cos(w), R * math.sin(w), z * (.75 + .25 * s) + .05 * math.sin(f * 9 + j), r * s))
        dolgun(n, 36, 9, j * 1.9)
        q = egri(n, 36)
        for f0, yan in ((15, 1), (19, -1), (23, 1)):
            c = Vector(q[f0][:3])
            w, R = math.atan2(c.y, c.x), math.hypot(c.x, c.y)
            dolgun([((R - .5 * t) * math.cos(w + yan * .34 * t), (R - .5 * t) * math.sin(w + yan * .34 * t),
                     max(c.z * (1 - t) + .04 * t, yer((R - .5 * t) * math.cos(w), (R - .5 * t) * math.sin(w))) + .05 * math.sin(3 * t), .075 * s * (1.05 - t))
                    for t in (0, .33, .66, 1)], 10, 6, j + f0)
    kokler = al()

    # Bilezik taşlarına kazınmış runlar; ışığı üç.js verir, kırmızı kanal sıradaki yeridir.
    aglar = []
    for i, h in enumerate('MIMIRODINHAR'):
        a = i * 2 * math.pi / k - math.pi / 2
        d = Vector((math.cos(a), math.sin(a), 0))
        M = Matrix.Translation(d * 1.27 + YUKARI * .416) @ Matrix((d.cross(YUKARI) * -1, -YUKARI, d * -1)).transposed().to_4x4()
        ortak.run(h, .27, .019, 'isik', M, .010)
        for o in al():
            aglar.append(yazim.ag(o, lambda p, n, g, i=i: np.repeat([[(i + .5) / k, 0, 0]], len(p), 0)))
    zemin = toprak(yer, 1.05, 7.5, 18, 56)
    ortak.parcalar.clear()
    yazim.golge(taslar + kokler + [zemin], .9, 40)
    yaz(klasor, 'kuyu', {
        'tas': yazim.birlestir([yazim.ag(o, tas_rengi(i, .42)) for i, o in enumerate(taslar)] + [yazim.ag(o, kabuk_rengi) for o in kokler] + [yazim.ag(zemin, toprak_rengi)]),
        'run': yazim.birlestir(aglar)})


def yer(x, y):
    R = math.hypot(x, y)
    return .10 * noise.noise(Vector((x * .8, y * .8, 3))) + .035 * noise.noise(Vector((x * 2.6, y * 2.6, 7))) + max(0, R - 3.2) ** 1.5 * .09 - .02


# ───── Yggdrasil ─────

def tepe(x, y):
    R = math.hypot(x, y)
    return -.055 * R ** 1.7 + .13 * noise.noise(Vector((x * .7, y * .7, 1))) * min(1, R) + .04 * noise.noise(Vector((x * 2.2, y * 2.2, 5)))


def agac(klasor):
    rng = random.Random(5)
    yapraklar = []

    def sap(c, yon, yay, adet):
        for _ in range(adet):
            d = Vector((rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(0, .75)))
            yapraklar.append(c + yon * rng.uniform(-.10, .16) + d * yay)

    def dal(p, yon, r, L, kat):
        n = [(*p, r)]
        c, y = Vector(p), Vector(yon).normalized()
        adim = 4
        for i in range(1, adim + 1):
            y = (y + Vector((rng.gauss(0, .20), rng.gauss(0, .20), rng.gauss(.05, .15)))).normalized()
            c = c + y * L / adim
            n.append((*c, r * (1 - .52 * i / adim)))
        dolgun(n, (0, 8, 5, 4)[kat], (0, 6, 4, 3)[kat], rng.uniform(0, 6), .06)
        if kat >= 2:
            sap(c, y, .16, 11 if kat == 3 else 7)
        if kat == 3:
            return
        for i in range(3 if kat else 4):
            t = rng.uniform(.42, .98) if i else 1
            k = min(adim - 1, int(t * adim))
            b = Vector(n[k][:3]).lerp(Vector(n[k + 1][:3]), t * adim - k)
            dis = Vector((b.x, b.y, 0)).normalized()
            yan = Vector((rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(.1, .6))).normalized()
            dal(b, y * .75 + yan * .75 + dis * .30 + YUKARI * .10, n[k][3] * (.66 if i else .82), L * rng.uniform(.58, .80), kat + 1)

    # Her kol tek parça: kök ucundan başlar, gövdede ötekilere dolanır, ana dal olur.
    kol = 8
    for j in range(kol):
        a0 = j * 2 * math.pi / kol + rng.uniform(-.15, .15)
        ic = j % 4 == 3
        s = rng.uniform(.9, 1.12)
        nok = []
        for R, z, don, r in ((2.6 * s, None, -.50, .035), (1.75 * s, None, -.34, .085), (1.05, None, -.18, .135), (.62, .22, -.04, .175),
                             (.37, .62, .20, .185), (.27, 1.12, .62, .165), (.27, 1.62, 1.08, .150),
                             (.36 if not ic else .20, 2.05, 1.42, .140), (.78 if not ic else .28, 2.48, 1.62, .118), (1.28 if not ic else .42, 2.82 if not ic else 3.05, 1.74, .092)):
            w = a0 + don
            x, y = R * math.cos(w), R * math.sin(w)
            nok.append((x, y, tepe(x, y) + r * .35 if z is None else z, r))
        dolgun(nok, 34, 9, j * 2.3, .10)
        son = Vector(nok[-1][:3])
        yon = (son - Vector(nok[-2][:3])).normalized()
        dal(son, yon, .088, .72, 1)
        q = egri(nok, 34)
        for t, L in ((25, .60), (28, .68), (31, .62)):
            dis = Vector((q[t][0], q[t][1], 0)).normalized()
            dal(q[t][:3], dis * .7 + YUKARI * .75 + Vector((rng.gauss(0, .35), rng.gauss(0, .35), 0)), float(q[t][3]) * .62, L, 1)
        for t in (6, 10):      # yan kökler
            c, w = Vector(q[t][:3]), math.atan2(q[t][1], q[t][0])
            yan = rng.choice((-1, 1))
            nn = []
            for f in (0, .35, .7, 1):
                R = math.hypot(c.x, c.y) + .75 * f
                x, y = R * math.cos(w + yan * .38 * f), R * math.sin(w + yan * .38 * f)
                nn.append((x, y, max(tepe(x, y), c.z * (1 - f) - .5 * f) + .02, .07 * (1.08 - f)))
            dolgun(nn, 9, 6, j + t)
    odun = al()

    # Köklerin arasındaki küçük kuyu; suyunu üç.js çizer.
    for i in range(11):
        a = i * 2 * math.pi / 11
        x, y = .95 + .235 * math.cos(a), -1.32 + .235 * math.sin(a)
        M = Matrix.Translation((x, y, tepe(.95, -1.32) + .085)) @ Matrix.Rotation(a, 4, 'Z')
        kaya(M, (.058, .070, .085), rng, 2, 3, .12)
    for _ in range(22):
        a, R = rng.uniform(0, 2 * math.pi), rng.uniform(1.6, 4.6)
        x, y, b = R * math.cos(a), R * math.sin(a), rng.uniform(.05, .16)
        kaya(Matrix.Translation((x, y, tepe(x, y) + b * .2)), (b, b * rng.uniform(.7, 1.2), b * .6), rng, 2, 2.6, .2)
    taslar = al()
    zemin = toprak(tepe, .02, 9, 18, 48)
    ortak.parcalar.clear()
    yazim.golge(odun + taslar + [zemin], .8, 28)
    yap = np.array([v for v in yapraklar], 'f4')
    print('   yaprak', len(yap))
    yaz(klasor, 'agac', {
        'agac': yazim.birlestir([yazim.ag(o, kabuk_rengi) for o in odun] + [yazim.ag(o, tas_rengi(i, .5)) for i, o in enumerate(taslar)] + [yazim.ag(zemin, toprak_rengi)]),
        'yaprak': yap})


HEPSI = {'kuzgun': kuzgun, 'kuyu': kuyu, 'agac': agac}
if __name__ == '__main__':
    klasor, *adlar = sys.argv[sys.argv.index('--') + 1:]
    for ad in adlar or HEPSI:
        ortak.temizle()
        HEPSI[ad](klasor)
