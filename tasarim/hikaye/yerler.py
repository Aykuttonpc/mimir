"""Hikâyenin yerleri: kökler, patika, taht, sur, yeşeren toprak ve kuyu başındaki masa."""
import math
import random

import bmesh
import numpy as np
from mathutils import Matrix, Vector, noise

import dunyalar
import ortak
import yazim
from uret import al, dolgun, halka_tas, kabuk_rengi, karis, kaya, puruz, tas_rengi, toprak, toprak_rengi, tuy
from yontu import ag, bir, boru, elips, kapsul

T, R = Matrix.Translation, Matrix.Rotation
RENK = {'odun': (.33, .225, .15), 'odun2': (.20, .135, .095), 'yaldiz': (.80, .50, .16), 'demir': (.40, .44, .50), 'bez': (.34, .15, .16), 'bez2': (.15, .24, .34),
        'kar': (.46, .54, .62), 'pul': (.17, .27, .25), 'dis': (.70, .68, .60), 'ak': (.84, .86, .88), 'gaga2': (.46, .28, .20), 'kara': (.05, .05, .06),
        'igne': (.075, .125, .095), 'ot1': (.13, .24, .08), 'basak': (.62, .48, .26), 'kagit': (.74, .69, .58), 'yazi': (.20, .16, .14), 'cini': (.24, .32, .38), 'cicek': (.74, .70, .84)}
ortak.MALZEME.update({ad: ortak.MALZEME['tas'] for ad in RENK})


def U(x, y, z):
    """three.js konumundan Blender konumuna."""
    return Vector((x, -z, y))


def boya(o, tohum=0, koyu=.16):
    ad = o.name.split('.')[0]
    if ad == 'kok':
        return yazim.ag(o, kabuk_rengi)
    if ad in ('tas', 'kaya2'):
        return yazim.ag(o, tas_rengi(tohum, .30))
    if ad == 'toprak':
        return yazim.ag(o, toprak_rengi)
    ton = np.array(RENK.get(ad) or dunyalar.RENK[ad])
    damar = np.array((1, 1, .25)) if ad.startswith('odun') else np.array((1, 1, 1))
    return yazim.ag(o, lambda p, n, g: karis(ton * .72, ton * 1.25, .5 + .6 * puruz(p * damar, 9)) * (koyu + (1 - koyu) * g)[:, None])


def topla(l, uzak=.7, isin=30, tum=None):
    if tum is None:
        yazim.golge(l, uzak, isin)
    return yazim.birlestir([boya(o, i) for i, o in enumerate(l)])


def kubbe(p, r, mat='yaldiz', m=10):
    ortak.kure(r, mat, tuple(p), m)


def rune(harf, boy, M, kalem=.016):
    ortak.run(harf, boy, kalem, 'isik', M, .010)


def isikli(k=None):
    """Runları tek ağ yapar; kırmızı kanal yanma sırasıdır."""
    l = al()
    return yazim.birlestir([yazim.ag(o, lambda p, n, g, i=i: np.repeat([[(i + .5) / len(l), 0, 0]], len(p), 0)) for i, o in enumerate(l)])


# ───── Üç kök, üç kuyu ─────

# Kuyunun yönü, uzaklığı, yüksekliği; sahne aynı sayıları kullanır.
KUYULAR = {'urd': (-.95, 6.3, 1.15), 'mimirin': (.32, 5.9, -.15), 'buz': (1.75, 6.9, -.85)}


def kiyi(ad, rng, ust, yan):
    a, uz, z = KUYULAR[ad]
    c = U(math.sin(a) * uz, z, math.cos(a) * uz)
    o, renk = dunyalar.ada(rng, ust, yan, boy=.85, ucgen=3800, adim=.03)
    o.data.transform(T(c) @ Matrix.Scale(2.0, 4))
    ortak.parcalar.append(o)
    al()
    return c, o, renk


def kokler(klasor, yaz):
    rng = random.Random(21)
    dug = {}
    odun = []
    for ad, (a, uz, z) in KUYULAR.items():
        for j in range(4):
            b, s = a + (j - 1.5) * .10, (1.0, 1.25, 1.1, .8)[j]
            yan = (j - 1.5)
            n = []
            for f, r in ((0, .16), (.12, .21), (.32, .20), (.55, .165), (.74, .13), (.86, .10), (.95, .065), (1.0, .03)):
                Rr = .30 + (uz - .62) * f
                w = b * f + a * (1 - f) + .16 * math.sin(f * 7 + j * 1.6) * f * (1 - f) * 2
                yuk = 1.3 * (1 - f) ** 2 + (z + .30) * min(1, f * 1.15) + .85 * math.sin(math.pi * f) * (1 - .35 * (j % 2)) - (0 if f < .97 else .42)
                n.append((*U(math.sin(w) * Rr + math.cos(w) * yan * .16, yuk, math.cos(w) * Rr - math.sin(w) * yan * .16), r * s * 1.15))
            dolgun(n, 40, 10, j * 2.1 + a, .09)
            q = ortak.egri(n, 40)
            for t in (14, 22, 29):
                p = Vector(q[t][:3])
                y = rng.choice((-1, 1))
                d = Vector((math.cos(w) * y, math.sin(w) * y, -.9))
                dolgun([(*(p + d * u * .7 + Vector((0, 0, -.35 * u * u)) + Vector((.05 * math.sin(u * 7 + t), 0, 0))), .05 * (1.1 - u)) for u in (0, .33, .66, 1)], 9, 5, t)
    odun = al()
    yazim.golge(odun, .8, 28)
    dug['kok'] = yazim.birlestir([yazim.ag(o, kabuk_rengi) for o in odun])

    # Urd: yeşil çayır, ak balçık kıyı.
    def bitir_kiyi(ad, c, o, renk, parca, ak=None):
        yazim.golge(parca + [o], .8, 30)

        def ton(p, n, g):
            q = (p - np.array(c)) / 2.0
            k = renk(q, n, g)
            if ak is not None:
                r = np.hypot(q[:, 0], q[:, 1]) + .05 * puruz(q, 5)
                k = karis(k, np.array(ak) * (.3 + .7 * g)[:, None], np.clip((.56 - r) * 14, 0, 1) * np.clip((n[:, 2] - .3) * 4, 0, 1))
            return k
        dug[ad] = yazim.birlestir([boya(p, i) for i, p in enumerate(parca)] + [yazim.ag(o, ton)])

    c, o, renk = kiyi('urd', rng, (.075, .135, .045), (.33, .31, .29))
    for i in range(15):
        a = i * 2 * math.pi / 15
        kaya(T(c + Vector((math.cos(a) * .80, math.sin(a) * .80, .10))) @ R(a, 4, 'Z'), (.13, .17, .11), rng, 2, 3, .12)
        ortak.parcalar[-1].name = 'ak' if i % 3 else 'tas'
    for i in range(330):
        a, r = i * 2.39996, rng.uniform(1.08, 1.80)
        p = c + Vector((math.cos(a) * r, math.sin(a) * r, .02 + .03 * math.sin(r * 9)))
        for _ in range(2):
            tuy(p, (rng.gauss(0, .35), rng.gauss(0, .35), 1), (math.cos(a), math.sin(a), .2), rng.uniform(.10, .22), .013, .3, n=3)
            ortak.parcalar[-1].name = 'ot1'
        if i % 7 == 0:
            kubbe(p + Vector((0, 0, .15)), .022, 'cicek', 5)
    bitir_kiyi('urd', c, o, renk, al(), (.50, .50, .47))

    # Hvergelmir: kaynayan pınar, buz dikitleri.
    c, o, renk = kiyi('buz', rng, (.33, .41, .50), (.24, .32, .42))
    for i in range(13):
        a = i * 2 * math.pi / 13
        kaya(T(c + Vector((math.cos(a) * .72, math.sin(a) * .72, .07))) @ R(a, 4, 'Z'), (.12, .17, .10), rng, 2, 3.4, .16)
        ortak.parcalar[-1].name = 'kar' if i % 2 else 'tas'
    for i in range(34):
        a, r = i * 2.39996 + 1, rng.uniform(1.10, 1.85)
        h = rng.uniform(.10, .62) * (1.25 if r > 1.4 else .6)
        ortak.torna([(0, -.2), (.075 + h * .10, -.1), (.055 + h * .07, h * .55), (0, h)], 'buz', 6, 20,
                    donusum=T(c + Vector((math.cos(a) * r, math.sin(a) * r, .02))) @ R(rng.uniform(-.25, .25), 4, 'X') @ R(rng.uniform(-.25, .25), 4, 'Y') @ R(a, 4, 'Z'))
    bitir_kiyi('buz', c, o, renk, al())

    # Mimir'in kuyusu: koyu taş, durgun su.
    c, o, renk = kiyi('mimirin', rng, (.10, .125, .10), (.25, .27, .31))
    for i in range(12):
        a = i * 2 * math.pi / 12
        kaya(T(c + Vector((math.cos(a) * .74, math.sin(a) * .74, .13))) @ R(a, 4, 'Z'), (.13, .185, .13), rng, 3, 4, .08)
    for i in range(16):
        a, r, b = i * 2.39996, rng.uniform(1.15, 1.75), rng.uniform(.05, .17)
        kaya(T(c + Vector((math.cos(a) * r, math.sin(a) * r, .03 + b * .3))) @ R(a, 4, 'Z'), (b, b * .8, b * .75), rng, 2, 2.8, .2)
    bitir_kiyi('mimirin', c, o, renk, al())

    # Nidhögg köke dolanır, başı ayrı düğümdür.
    a, uz, z = KUYULAR['buz']
    c = U(math.sin(a) * uz, z, math.cos(a) * uz)
    dis = Vector((c.x, c.y, 0)).normalized()
    yanv = Vector((-dis.y, dis.x, 0))

    def merkez(f):
        # Kökün pınara inen bölümü.
        return c + dis * (-3.0 + 1.75 * f) + Vector((0, 0, 1.12 - .62 * f))
    nok = [(*(c + dis * -1.15 + yanv * 1.45 + Vector((0, 0, .06))), .012), (*(c + dis * -1.5 + yanv * 1.05 + Vector((0, 0, .12))), .045)]
    tur = 15
    for i in range(tur):
        f = 1 - i / (tur - 1)
        t = 1.2 + i * 2 * math.pi * 1.9 / (tur - 1)
        kal = .07 + .075 * math.sin(math.pi * min(1, (i + 2) / tur) * .8)
        nok.append((*(merkez(f) + (yanv * math.cos(t) + Vector((0, 0, 1)) * math.sin(t)) * .47), kal))
    son = Vector(nok[-1][:3])
    boyun = [(*(son + yanv * .30 + Vector((0, 0, .28)) + dis * .06), .115), (*(son + yanv * .55 + Vector((0, 0, .46)) + dis * .42), .10), (*(son + yanv * .42 + Vector((0, 0, .40)) + dis * .78), .095)]
    q = ortak.egri(nok + boyun, 90)
    ortak.supur(q, q[:, 3], q[:, 3] * .92, 'pul', m=11, on=(.1, .2, .97), aci=70)
    for i in range(6, 88, 2):
        p, t = Vector(q[i][:3]), (Vector(q[i + 1][:3]) - Vector(q[i - 1][:3])).normalized()
        g = merkez(min(1, max(0, (90 - i) / 84)))
        d = (p - g)
        d = (d - t * d.dot(t)).normalized()
        r = q[i][3]
        ortak.torna([(0, 0), (r * .30, 0), (0, r * .95)], 'dis', 4, 20, donusum=T(p + d * r * .82) @ (d * .8 - t * .6).to_track_quat('Z', 'Y').to_matrix().to_4x4())
    dug['ejder'] = topla(al(), .5, 28)
    bp = Vector(q[-1][:3])
    hedef = merkez(.93) + Vector((0, 0, .12))
    yon = (hedef - bp).normalized()
    M = ortak.bak(bp, yon)
    f_bas = lambda P: bir(elips(P, (0, -.10, .02), (.125, .19, .10)), elips(P, (0, -.33, .015), (.075, .19, .055)), elips(P, (0, .06, 0), (.10, .14, .095)),
                          kapsul(P, (-.075, -.12, .085), (-.045, -.36, .055), .028, .014), kapsul(P, (.075, -.12, .085), (.045, -.36, .055), .028, .014), k=.05)
    b = ag(f_bas, (-.24, -.62, -.18), (.24, .26, .22), .0125, 1500, 'pul')
    b.data.transform(M)
    ortak.supur([(0, .02, -.07), (0, -.22, -.115), (0, -.44, -.10)], (.085, .06, .022), (.03, .025, .015), 'pul', m=8, on=(0, 0, 1), donusum=M)
    for s in (-1, 1):
        ortak.supur([(s * .07, .02, .08), (s * .13, .18, .17), (s * .12, .34, .30)], (.032, .022, .004), (.032, .022, .004), 'dis', m=6, donusum=M)
        for i in range(5):
            ortak.torna([(0, 0), (.012, 0), (0, -.05)], 'dis', 4, 20, donusum=M @ T((s * (.058 - i * .008), -.24 - i * .055, -.025)))
    kafa = al()
    dug['ejder-bas'] = topla(kafa, .3, 24)
    for s in (-1, 1):
        kubbe(M @ Vector((s * .088, -.17, .062)), .021, 'ak', 8)
    dug['ejder-goz'] = topla(al(), .3, 6)

    # Kuğu
    ortak.supur([(-.30, 0, .10), (-.20, 0, .075), (-.05, 0, .06), (.10, 0, .06), (.20, 0, .08), (.25, 0, .11)], (.012, .075, .125, .125, .08, .03), (.012, .055, .088, .085, .062, .03), 'ak', m=12, on=(0, 0, 1), aci=80)
    for s in (-1, 1):
        for i in range(9):
            tuy((.13 - i * .025, s * (.085 + .012 * math.sin(i)), .135 - i * .004), (-1, s * .05, .14 + .03 * (i % 3)), (0, s * .8, .6), .22 + .012 * i, .034, .15, 0, n=4)
            ortak.parcalar[-1].name = 'ak'
    b = ortak.egri([(.20, 0, .10, .046), (.29, 0, .19, .030), (.27, 0, .31, .023), (.23, 0, .41, .021), (.265, 0, .475, .026), (.315, 0, .46, .024), (.345, 0, .445, .014)], 24)
    ortak.supur(b, b[:, 3], b[:, 3], 'ak', m=8, on=(0, 1, 0), aci=80)
    ortak.supur([(.330, 0, .452), (.365, 0, .436), (.405, 0, .420)], (.017, .015, .006), (.013, .010, .004), 'gaga2', m=7, on=(0, 1, 0))
    for s in (-1, 1):
        kubbe((.305, s * .020, .470), .006, 'kara', 6)
    dug['kugu'] = topla(al(), .25, 24)
    yaz(klasor, 'kokler', dug, {'ejder-bas': tuple(bp), 'ejder-goz': tuple(bp)})


# ───── Patika ─────

def iz(z):
    """Patikanın three.js x'i; sahne aynı eğriyi yürür."""
    return 1.25 * math.sin(z * .30) * (1 if z > -11 else max(0, (z + 15) / 4))


def orman_yeri(x, y):
    z = -y
    u = abs(x - iz(z))
    d = .16 * noise.noise(Vector((x * .5, y * .5, 2))) + .05 * noise.noise(Vector((x * 1.9, y * 1.9, 6)))
    kuyu = math.hypot(x, z + 15)
    d = d * min(1, .25 + u * .5) + .55 * min(1, max(0, (u - 1.1) / 3.2)) ** 1.5 - .07 * math.exp(-(u / .62) ** 2)
    return d * min(1, max(.15, (kuyu - 1.2) / 2.2))


def cam(x, y, h, rng):
    """Dalları sarkan, etekleri yırtık çam."""
    z = orman_yeri(x, y) - .1
    egik = Matrix.Rotation(rng.uniform(-.04, .04), 4, 'X') @ Matrix.Rotation(rng.uniform(-.04, .04), 4, 'Y')
    M = T((x, y, z)) @ egik
    ortak.supur([(0, 0, 0), (0, 0, h * .5), (0, 0, h * .93)], (h * .024, h * .017, h * .004), (h * .024, h * .017, h * .004), 'odun2', m=6, on=(0, 1, 0), donusum=M)
    kat = 7
    for i in range(kat):
        f = i / (kat - 1)
        t, gen = h * (.17 + .74 * f), h * .235 * (1 - f) ** .85 + h * .03
        bm = bmesh.new()
        m = 14
        tepe_ = bm.verts.new((0, 0, t + h * .135))
        kay = rng.uniform(0, 6)
        sira = []
        for j in range(m):
            a = kay + j * 2 * math.pi / m
            uc = j % 2 == 0
            r = gen * (rng.uniform(.88, 1.15) if uc else rng.uniform(.50, .62))
            sira.append((bm.verts.new((math.cos(a) * r * .52, math.sin(a) * r * .52, t + h * .045)), bm.verts.new((math.cos(a) * r, math.sin(a) * r, t - (h * .045 if uc else -h * .012)))))
        for (a, b), (c, d) in zip(sira, sira[1:] + sira[:1]):
            bm.faces.new((tepe_, a, c)); bm.faces.new((a, b, d, c))
        ortak.bitir(bm, 'igne', 30, donusum=M)


def yol(klasor, yaz):
    rng = random.Random(8)
    bm = bmesh.new()
    xs, zs = np.concatenate([-np.linspace(3.2, 13, 9)[::-1], np.linspace(-2.6, 2.6, 17), np.linspace(3.2, 13, 9)]), np.linspace(13, -26, 66)
    sira = [[bm.verts.new((x + iz(z) * max(0, 1 - abs(x) / 9), -z, 0)) for x in xs] for z in zs]
    for s in sira:
        for k in s:
            k.co.z = orman_yeri(k.co.x, k.co.y)
    for a, b in zip(sira, sira[1:]):
        for i in range(len(xs) - 1):
            bm.faces.new((a[i], a[i + 1], b[i + 1], b[i]))
    zemin = ortak.bitir(bm, 'toprak', 80)
    if sum(p.normal.z for p in zemin.data.polygons) < 0:
        zemin.data.flip_normals()
    al()
    kalan = 0
    while kalan < 40:
        x, z = rng.uniform(-11, 11), rng.uniform(-23, 11.5)
        u = abs(x - iz(z))
        if u < 2.3 + (1.3 if kalan % 3 else 0) or math.hypot(x, z + 15) < 4.2:
            continue
        cam(x, -z, rng.uniform(4.2, 7.5), rng)
        kalan += 1
    camlar = al()
    # Dikili taşlar yolun iki yanında; ilk üçünde kazıma vardır.
    TASLAR = ((-1.55, 2.6, 1.75), (1.45, -1.2, 2.15), (-1.6, -4.6, 1.95), (1.7, -8.0, 1.6), (-1.35, -10.6, 2.3), (1.7, 6.4, 1.5))
    yazilar = []
    for i, (u, z, h) in enumerate(TASLAR):
        x = iz(z) + u
        M = T((x, -z, orman_yeri(x, -z) + h * .42)) @ R(-.75 * (1 if u > 0 else -1), 4, 'Z') @ R(rng.uniform(-.07, .07), 4, 'Y') @ R(rng.uniform(-.05, .05), 4, 'X')
        kaya(M, (.36, .17, h * .56), rng, 6, 3.4, .10)
        for j, harf in enumerate(('ODIN', 'RUN', 'MIMIR', 'TH', 'FAR', 'OD')[i]):
            if harf in ortak.RUN:
                yazilar.append((harf, M @ T((0, -.150, h * .34 - j * .27))))
    for _ in range(70):
        z = rng.uniform(-20, 11)
        x = iz(z) + rng.choice((-1, 1)) * rng.uniform(.75, 4.5)
        b = rng.uniform(.05, .22)
        kaya(T((x, -z, orman_yeri(x, -z) + b * .15)) @ R(rng.uniform(0, 3), 4, 'Z'), (b, b * .8, b * .6), rng, 2, 2.6, .2)
    for i in range(12):
        a = i * 2 * math.pi / 12
        kaya(T((math.cos(a) * 1.27, 15 + math.sin(a) * 1.27, .16)) @ R(a, 4, 'Z'), (.24, .32, .26), rng, 3, 4, .08)
    taslar = al()
    for h, M in yazilar:
        rune(h, .22, M, .017)
    run = isikli()
    otlar = []
    for i in range(720):
        z = rng.uniform(-15, 9)
        x = iz(z) + rng.choice((-1, 1)) * (.58 + abs(rng.gauss(0, 1.1)))
        p = Vector((x, -z, orman_yeri(x, -z) - .01))
        for _ in range(2):
            tuy(p, (rng.gauss(0, .4), rng.gauss(0, .4), 1), (rng.gauss(0, 1), rng.gauss(0, 1), .2), rng.uniform(.10, .28), .012, .35, n=3)
            ortak.parcalar[-1].name = 'ot1'
    otlar = al()
    yazim.golge(taslar + [zemin], .8, 28)
    yazim.golge(camlar, 1.0, 20)
    yaz(klasor, 'yol', {'yer': yazim.ag(zemin, lambda p, n, g: karis(toprak_rengi(p, n, g) * (.62, .80, .50), np.array((.34, .29, .225)) * (.35 + .65 * g)[:, None], np.exp(-((p[:, 0] - np.array([iz(-y) for y in p[:, 1]])) / .50) ** 2) * (.7 + .5 * puruz(p, 5)))),
                        'tas': yazim.birlestir([yazim.ag(o, tas_rengi(i, .5)) for i, o in enumerate(taslar)]),
                        'cam': yazim.birlestir([boya(o, i, .08) for i, o in enumerate(camlar)]),
                        'ot': yazim.birlestir([boya(o, i, .5) for i, o in enumerate(otlar)]), 'run': run})


# ───── Hlidskjalf ─────

def taht(klasor, yaz):
    rng = random.Random(14)
    # Kayalık tepe: düz üst, aşağı doğru sivrilen gövde.
    f = lambda P: (np.sqrt(P[..., 0] ** 2 + P[..., 1] ** 2) - np.interp(P[..., 2], [-6, -3, -1, -.35, 0], [5.2, 4.1, 3.5, 3.35, 3.2])
                   + .22 * np.sin(np.arctan2(P[..., 1], P[..., 0]) * 9 + P[..., 2] * .8) * np.clip(-P[..., 2], 0, 1) + .14 * np.abs(np.sin(P[..., 2] * 2.6 + np.arctan2(P[..., 1], P[..., 0]) * 3)) * np.clip(-P[..., 2] * 2, 0, 1))
    k = ag(lambda P: np.maximum(f(P) * .7, P[..., 2] + .02), (-5.8, -5.8, -6), (5.8, 5.8, .2), .15, 5200, 'tas', aci=50)
    # Döşeme taşları iki halka
    for halka, (r, n, b) in enumerate(((2.05, 14, .30), (2.72, 18, .33))):
        for i in range(n):
            a = (i + .5 * halka) * 2 * math.pi / n
            kaya(T((math.cos(a) * r, math.sin(a) * r, 0)) @ R(a, 4, 'Z'), (b, math.pi * r / n * .95, .055), rng, 2, 7, .04)
    for r, z, h in ((1.72, .0, .15), (1.42, .15, .14), (1.12, .29, .13)):
        n = int(r * 8)
        for i in range(n):
            a = i * 2 * math.pi / n + r
            kaya(T((math.cos(a) * (r - .20), math.sin(a) * (r - .20), z + h / 2)) @ R(a, 4, 'Z'), (.215, math.pi * (r - .1) / n * .98, h * .56), rng, 2, 7, .03)
        ortak.torna([(0, z), (r - .22, z), (r - .22, z + h * .98), (0, z + h * .98)], 'tas', 28, 40)
    Z = .42
    # Taht; oturan +Z'ye (Blender -Y) bakar.
    for s in (-1, 1):
        ortak.kutu((.12, .74, .52), .02, 'odun', T((s * .40, .06, Z + .26)))
        ortak.supur([(s * .40, -.34, Z + .60), (s * .40, -.02, Z + .66), (s * .40, .40, Z + .68)], (.052, .046, .046), (.042, .036, .036), 'odun', m=8, on=(0, 0, 1))
        kubbe((s * .40, -.36, Z + .60), .062, 'yaldiz', 12)
        # Arka dikmeler kuzgun başıyla biter.
        ortak.torna([(0, 0), (.072, 0), (.066, .9), (.056, 1.72), (0, 1.72)], 'odun', 10, 60, donusum=T((s * .43, .42, Z)))
        for z in (.70, .74, 1.20, 1.60, 1.64):
            ortak.torna([(.05, -.014), (.078, -.012), (.082, 0), (.078, .012), (.05, .014)], 'yaldiz', 14, 60, donusum=T((s * .43, .42, Z + z)))
        g = ortak.egri([(s * .43, .42, Z + 1.70, .058), (s * .43, .44, Z + 1.84, .062), (s * .45, .37, Z + 1.96, .070), (s * .47, .25, Z + 1.965, .052), (s * .48, .12, Z + 1.90, .012)], 18)
        ortak.supur(g, g[:, 3] * .8, g[:, 3], 'odun2', m=9, on=(0, 0, 1), aci=70)
        for y in (-1, 1):
            kubbe((s * .455 + y * .052, .335, Z + 1.985), .014, 'yaldiz', 7)
    ortak.kutu((.76, .74, .10), .02, 'odun', T((0, .06, Z + .44)))
    ortak.kutu((.72, .66, .06), .025, 'bez', T((0, .02, Z + .515)))
    ortak.kutu((.70, .05, .40), .015, 'odun2', T((0, -.30, Z + .21)))
    dis = [(-.36, .45), (.36, .45), (.36, 1.55), (.24, 1.78), (.10, 1.90), (0, 2.06), (-.10, 1.90), (-.24, 1.78), (-.36, 1.55)]
    ortak.levha([(x, z + Z) for x, z in dis], .07, .015, 'odun', y=.40)
    dg = lambda t: (.21 * math.sin(2 * math.pi * t * 2) * (1 + .25 * math.cos(2 * math.pi * t * 5)), .33 * math.cos(2 * math.pi * t * 3) + Z + 1.24)
    ortak.dugum(dg, 220, .017, .014, 'yaldiz', donusum=T((0, .395, 0)))
    ortak.dugum(dg, 220, .017, .014, 'yaldiz', donusum=T((0, .475, 0)) @ R(math.pi, 4, 'Z'))
    # Ateşlikli iki sütun
    for s in (-1, 1):
        M = T((s * 1.95, .95, 0))
        ortak.torna([(0, 0), (.20, 0), (.20, .12), (.13, .18), (.105, 1.0), (.115, 1.62), (.17, 1.70), (.17, 1.78), (0, 1.78)], 'tas', 14, 50, donusum=M)
        ortak.torna([(0, 1.78), (.08, 1.78), (.25, 1.98), (.27, 2.02), (.235, 2.02), (.10, 1.86), (0, 1.86)], 'demir', 18, 60, donusum=M)
        for i in range(6):
            a = i * 1.05
            ortak.supur([(math.cos(a) * .15, math.sin(a) * .15, 1.93), (-math.cos(a) * .08, -math.sin(a) * .08, 2.08)], (.035, .03), (.035, .03), 'odun2', m=6, on=(.1, .9, .1), donusum=M)
    # Baş için alçak taş
    kaya(T((1.18, -1.0, .16)), (.25, .24, .24), rng, 4, 5, .06)
    l = al()
    yazim.golge(l, .8, 30)

    # Diz örtüsü ayaktaki heykeli oturuyor gösterir.
    def diz(P):
        x, y, z = P[..., 0], P[..., 1], P[..., 2]
        M = np.stack([np.abs(x), y, z], -1)
        d = bir(kapsul(M, (.10, .10, Z + .66), (.155, -.42, Z + .62), .16, .125), kapsul(M, (.155, -.42, Z + .60), (.165, -.47, Z + .06), .118, .15), k=.10)
        d = bir(d, elips(P, (0, -.40, Z + .30), (.20, .10, .34)), k=.10)
        a = np.arctan2(x, -(y + .20))
        alt = np.clip((Z + .60 - z) * 2.2, 0, 1)
        return np.maximum(d + (.016 * np.sin(a * 17 + 2 * np.sin(z * 6)) + .010 * np.sin(a * 31)) * alt + .006 * np.sin(y * 26 + x * 9) * (1 - alt), Z + .005 - z)
    ag(diz, (-.42, -.72, Z - .05), (.42, .32, Z + .9), .0125, 3600, 'bez2')
    o = al()
    yazim.golge(o, .5, 32)
    yaz(klasor, 'taht', {'taht': yazim.birlestir([boya(p, 5 if p is k else i) for i, p in enumerate(l)]),
                         'diz': yazim.birlestir([yazim.ag(p, lambda p, n, g: karis((.08, .12, .176), (.118, .177, .26), .5 + .5 * puruz(p, 9)) * (.13 + .87 * g)[:, None]) for p in o])})


# ───── Asgard'ın kapısı, yıkık sur, Vanirlerin meclisi ─────

def ova(x, y):
    r = math.hypot(x, y)
    return .14 * noise.noise(Vector((x * .35, y * .35, 4))) * min(1, r / 3) + .035 * noise.noise(Vector((x * 1.7, y * 1.7, 8))) + max(0, r - 9) ** 1.4 * .10


def kalkan(M, renk='bez', m=22):
    ortak.torna([(0, .035), (.10, .035), (.33, .012), (.35, .0), (.33, -.014), (0, -.008)], renk, m, 40, donusum=M)
    ortak.torna([(.325, .020), (.352, .022), (.366, .004), (.352, -.020), (.325, -.020)], 'demir', m, 50, donusum=M)
    ortak.torna([(0, .10), (.045, .092), (.075, .060), (.105, .036), (.105, .028), (0, .028)], 'demir', 12, 50, donusum=M)
    for i in range(8):
        a = i * math.pi / 4
        kubbe(M @ Vector((math.cos(a) * .28, math.sin(a) * .28, .022)), .012, 'yaldiz', 6)


def saplı(p, egim, yon, boy=2.0):
    M = T(p) @ R(yon, 4, 'Z') @ R(egim, 4, 'X')
    ortak.torna([(0, -.1), (.013, -.1), (.013, boy - .22), (0, boy - .22)], 'odun', 7, 60, donusum=M)
    ortak.levha([(0, boy + .08), (.036, boy - .10), (.012, boy - .24), (-.012, boy - .24), (-.036, boy - .10)], .012, .005, 'demir', y=-.006, donusum=M, aci=20)


def duvar(rng, x0, x1, y, yuk, kopuk=None):
    """İki yüzlü taş sur; `kopuk` yıkıntının üst sınırını verir."""
    z, k = 0, 0
    while z < yuk:
        h = .30 - .012 * k
        x = x0 + (k % 2) * .24
        while x < x1:
            w = rng.uniform(.40, .58)
            if kopuk is None or z + h * .5 < kopuk(x):
                kaya(T((x + w / 2, y + rng.uniform(-.03, .03), ova(x, y) + z + h / 2 - .06)) @ R(rng.uniform(-.03, .03), 4, 'Z'), (w * .53, .36 - .012 * k, h * .55), rng, 1, 6, .06)
            x += w
        z += h
        k += 1


def asgard(klasor, yaz):
    rng = random.Random(31)
    zemin = toprak(ova, .02, 15, 22, 64)
    al()
    Y = 3.4
    # Kapı
    for s in (-1, 1):
        M = T((s * 1.15, Y, 0))
        ortak.kutu((.34, .36, 3.5), .04, 'odun', M @ T((0, 0, 1.72)), 2)
        for z in (.5, 1.9, 3.1):
            ortak.kutu((.38, .40, .07), .015, 'yaldiz', M @ T((0, 0, z)))
        dg = lambda t, z=0: (.075 * math.sin(2 * math.pi * t * 3), .50 * math.cos(2 * math.pi * t * 2 + .3) + 1.22)
        ortak.dugum(dg, 160, .013, .012, 'yaldiz', donusum=M @ T((0, -.185, 0)))
        ortak.dugum(dg, 160, .013, .012, 'yaldiz', donusum=M @ T((0, -.185, 1.27)))
        # Açık kanat
        for i in range(5):
            ortak.kutu((.07, .195, 2.65), .012, 'odun2', T((s * .97, Y + .30 + i * .20, 1.40)))
        for z in (.55, 1.35, 2.15):
            ortak.kutu((.09, 1.0, .09), .015, 'demir', T((s * .965, Y + .70, z)))
    ortak.kutu((3.3, .34, .34), .05, 'odun', T((0, Y, 3.42)), 2)
    for s in (-1, 1):
        ortak.levha([(0, 4.55), (s * 1.95, 3.55), (s * 1.95, 3.38), (0, 4.34)], .9, .03, 'odun2', y=Y - .45)
        for y in (-.47, .47):
            g = ortak.egri([(s * 1.0, Y + y, 4.05, .06), (0, Y + y, 4.52, .065), (-s * .45, Y + y, 4.95, .055), (-s * .55, Y + y, 5.2, .05), (-s * .36, Y + y, 5.32, .035), (-s * .22, Y + y, 5.24, .012)], 18)
            ortak.supur(g, g[:, 3], g[:, 3] * .8, 'odun', m=8, on=(0, 1, 0))
        duvar(rng, *((-7.6, -1.35) if s < 0 else (1.35, 7.6)), Y, 2.5)
        for i in range(6):
            ortak.kutu((.55, .62, .34), .05, 'tas', T((s * (1.75 + i * 1.02), Y, ova(s * (1.75 + i), Y) + 2.62)), 2)
        # Meşale
        M = T((s * 1.15, Y - .30, 2.2))
        ortak.supur([(0, .1, -.25), (0, -.10, .05), (0, -.12, .22)], (.028, .034, .045), (.028, .034, .045), 'demir', m=8, on=(1, 0, 0), donusum=M)
    # Avludaki alçak taş: başın duracağı yer
    for _ in range(40):
        a, r = rng.uniform(0, 6.28), rng.uniform(1.8, 8)
        x, y, b = math.cos(a) * r, math.sin(a) * r, rng.uniform(.04, .13)
        if abs(x) < 1.0 and y > 0 or abs(y - Y) < .7:
            continue
        kaya(T((x, y, ova(x, y) + b * .2)) @ R(a, 4, 'Z'), (b, b * .8, b * .6), rng, 2, 2.6, .2)
    kapi = al()
    # Runlu taşlar
    dikili, yazi = [], []
    for i, (a, h) in enumerate(((2.55, 1.25), (3.35, 1.5), (4.15, 1.1), (.55, 1.0), (-.45, 1.2))):
        x, z = math.sin(a) * 2.15, math.cos(a) * 2.15
        M = T((x, -z, ova(x, -z) + h * .42)) @ R(a, 4, 'Z') @ R(rng.uniform(-.07, .07), 4, 'Y')
        kaya(M, (.24, .13, h * .55), rng, 5, 3.6, .09)
        for s in (1,):
            for j, harf in enumerate(('MIM', 'RAD', 'OTH', 'NI', 'ZAR')[i]):
                yazi.append((harf, M @ R(math.pi, 4, 'Z') @ T((0, -.118, h * .30 - j * .24))))
    dikili = al()
    for h, M in yazi:
        rune(h, .19, M, .015)
    run = isikli()

    # Yıkık sur, savaş alanı
    duvar(rng, -8.2, 8.2, 4.4, 3.2, lambda x: 2.9 - 2.7 * math.exp(-((x - .4) / 1.7) ** 2) - .8 * math.exp(-((x + 5) / 1.1) ** 2) + .5 * math.sin(x * 2.3))
    for i in range(70):
        x = .4 + rng.gauss(0, 1.5)
        y = 4.0 - abs(rng.gauss(0, 1.3))
        b = rng.uniform(.10, .27)
        kaya(T((x, y, ova(x, y) + b * .35)) @ R(rng.uniform(0, 3), 4, 'Z') @ R(rng.uniform(-.5, .5), 4, 'X'), (b * 1.3, b, b * .8), rng, 2, 5, .10)
    for x, z, e, a in ((-2.4, -2.2, .25, .4), (-3.3, .6, -.3, 1.2), (2.9, -1.4, .32, 2.2), (3.6, 1.7, -.22, .2), (-1.5, 2.9, .4, 3.0), (1.4, -2.9, .2, 5), (-4.6, -1.6, .15, 4), (4.9, -.6, .3, 1), (.7, 3.8, -.35, .6)):
        saplı((x, -z, ova(x, -z)), e, a)
    for i, (x, z, e, a) in enumerate(((-2.0, 1.7, .10, 0), (2.4, 2.4, -.12, 1), (-3.7, -1.1, .15, 2), (3.1, -2.6, 1.15, 3), (-1.0, -2.9, 1.2, 1.4), (4.4, 1.0, .1, 4))):
        kalkan(T((x, -z, ova(x, -z) + (.05 if e < .5 else .27))) @ R(a, 4, 'Z') @ R(e, 4, 'X'), ('bez', 'bez2', 'odun')[i % 3])
    yikik = al()

    # Meclis: oymalı direklerin çevirdiği açık hava salonu, başköşe ve ocak
    for i in range(9):
        a = math.pi / 2 + (i - 4) * .56
        x, y = math.cos(a) * 3.7, math.sin(a) * 3.7
        M = T((x, y, ova(x, y)))
        ortak.torna([(0, -.2), (.17, -.2), (.16, .5), (.13, .56), (.13, 2.3), (.18, 2.42), (.18, 2.55), (0, 2.55)], 'odun', 12, 50, donusum=M)
        for z in (.53, 1.2, 2.36):
            ortak.torna([(.12, z - .03), (.155, z - .025), (.165, z), (.155, z + .025), (.12, z + .03)], 'yaldiz', 14, 60, donusum=M)
        if i < 8:
            b = a + .56
            ortak.supur([(x, y, 2.68), ((x + math.cos(b) * 3.7) / 2 * 1.04, (y + math.sin(b) * 3.7) / 2 * 1.04, 2.78), (math.cos(b) * 3.7, math.sin(b) * 3.7, 2.68)], (.12, .13, .12), (.10, .11, .10), 'odun2', m=8, on=(0, 0, 1))
            c = a + .28
            if i not in (3, 4):
                kalkan(T((math.cos(c) * 3.62, math.sin(c) * 3.62, 1.55)) @ Vector((-math.cos(c), -math.sin(c), .12)).to_track_quat('Z', 'Y').to_matrix().to_4x4(), ('bez2', 'odun', 'bez')[i % 3])
                M2 = T((math.cos(c) * 3.0, math.sin(c) * 3.0, ova(0, 3) + .24)) @ R(c + math.pi / 2, 4, 'Z')
                ortak.kutu((1.35, .36, .09), .02, 'odun', M2 @ T((0, 0, .16)))
                for s in (-1, 1):
                    ortak.kutu((.12, .30, .40), .02, 'odun2', M2 @ T((s * .5, 0, -.08)))
    # Başköşe
    ortak.kutu((1.7, 1.15, .26), .04, 'odun2', T((0, 2.75, .10)))
    for s in (-1, 1):
        ortak.kutu((.12, .60, .55), .02, 'odun', T((s * .42, 3.0, .48)))
        ortak.torna([(0, .2), (.06, .2), (.05, 1.75), (.085, 1.83), (0, 1.98)], 'odun', 10, 60, donusum=T((s * .42, 3.28, 0)))
    ortak.kutu((.80, .56, .10), .02, 'odun', T((0, 3.0, .66)))
    ortak.levha([(-.36, .7), (.36, .7), (.36, 1.55), (0, 1.86), (-.36, 1.55)], .06, .015, 'odun', y=3.26)
    ortak.dugum(lambda t: (.20 * math.sin(2 * math.pi * t * 2), .24 * math.cos(2 * math.pi * t * 3) + 1.24), 160, .015, .012, 'yaldiz', donusum=T((0, 3.25, 0)))
    halka_tas(rng, 11, .58, .06, (.13, .17, .12), kat=2)
    for i in range(5):
        a = i * 1.257
        ortak.supur([(math.cos(a) * .34, math.sin(a) * .34, .06), (-math.cos(a) * .05, -math.sin(a) * .05, .30)], (.055, .045), (.055, .045), 'odun2', m=7, on=(.1, .2, .9))
    # Vanirlerin bereketi: ekin demetleri
    for a in (.35, 2.8, -.55, 3.75):
        c = Vector((math.cos(a) * 3.1, math.sin(a) * 3.1, 0))
        c.z = ova(c.x, c.y)
        for i in range(46):
            w = i * 2.39996
            r = .10 * math.sqrt(i / 46)
            p = c + Vector((math.cos(w) * r, math.sin(w) * r, 0))
            tuy(p, (math.cos(w) * r * 2.4, math.sin(w) * r * 2.4, 1), (math.cos(w), math.sin(w), 0), .85 + .12 * math.sin(i), .016, .10, n=5)
            ortak.parcalar[-1].name = 'basak'
        ortak.torna([(.09, .40), (.118, .41), (.118, .47), (.09, .48)], 'bez', 12, 50, donusum=T(c))
    meclis = al()
    for l in (kapi + dikili, yikik, meclis):
        yazim.golge(l, .7, 26)
    yazim.golge([zemin], .5, 24)
    ton = lambda l: yazim.birlestir([boya(o, i) for i, o in enumerate(l)])
    yaz(klasor, 'asgard', {'yer': yazim.ag(zemin, lambda p, n, g: karis(toprak_rengi(p, n, g), np.array((.105, .135, .07)) * (.3 + .7 * g)[:, None], .5 + puruz(p, .8, 3))),
                           'kapi': ton(kapi), 'dikili': ton(dikili), 'run': run, 'yikik': ton(yikik), 'meclis': ton(meclis)})


# ───── Denizden yükselen toprak ─────

def yesil(klasor, yaz):
    rng = random.Random(6)

    def yuk(x, y):
        r = math.hypot(x, y * 1.15)
        return .62 - .055 * r ** 1.75 + .16 * noise.noise(Vector((x * .6, y * .6, 9))) + .04 * noise.noise(Vector((x * 2, y * 2, 1)))
    zemin = toprak(yuk, .02, 7.6, 22, 60)
    al()
    for i in range(950):
        a, r = i * 2.39996, 4.6 * math.sqrt((i + 1) / 950)
        x, y = math.cos(a) * r + rng.gauss(0, .06), math.sin(a) * r + rng.gauss(0, .06)
        if math.hypot(x - .1, y + 1.0) < .52 or yuk(x, y) < -.05:
            continue
        for _ in range(3):
            tuy((x + rng.gauss(0, .03), y + rng.gauss(0, .03), yuk(x, y) - .01), (rng.gauss(0, .4), rng.gauss(0, .4), 1), (rng.gauss(0, 1), rng.gauss(0, 1), .2), rng.uniform(.12, .30), .011, .4, n=3)
            ortak.parcalar[-1].name = 'ot1'
    for i in range(420):
        # Ekilmeden biten tarla
        x, y = rng.uniform(-2.9, -.9), rng.uniform(.1, 2.3)
        tuy((x, y, yuk(x, y) - .01), (rng.gauss(0, .12), rng.gauss(.1, .12), 1), (rng.gauss(0, 1), rng.gauss(0, 1), 0), rng.uniform(.42, .62), .011, .25, n=5)
        ortak.parcalar[-1].name = 'basak'
    for i in range(110):
        a, r = rng.uniform(0, 6.28), rng.uniform(.6, 4.0)
        x, y = math.cos(a) * r, math.sin(a) * r
        for q in range(5):
            b = q * 1.257 + i
            tuy((x, y, yuk(x, y) + .15), (math.cos(b), math.sin(b), .4), (0, 0, 1), .036, .014, .1, n=3)
            ortak.parcalar[-1].name = 'cicek'
    ot = al()
    # Oyun tahtası toprağa yarı gömülü, altın taşlar üstünde ve çevresinde
    M = T((.1, -1.0, yuk(.1, -1.0) + .035)) @ R(.35, 4, 'Z') @ R(.05, 4, 'X')
    ortak.kutu((.62, .62, .05), .012, 'odun', M)
    for i in range(7):
        for j in range(7):
            if (i + j) % 2:
                ortak.kutu((.076, .076, .006), .001, 'odun2', M @ T(((i - 3) * .08, (j - 3) * .08, .0265)))
    l = al()
    yer_ = [(0, 0, 1.45), (.08, .16, 1), (-.16, .08, 1), (.16, -.08, 1), (-.08, -.16, 1), (.24, .16, 1), (-.24, -.08, 1), (.0, .24, 1)]
    dis = [(.42, -1.32), (-.36, -1.22), (.52, -.86), (-.28, -.62), (.70, -1.12)]
    for x, y, s in yer_:
        ortak.torna([(0, .0), (.026, .0), (.028, .012), (.018, .030), (.020, .044), (.010, .058), (0, .061)], 'yaldiz', 12, 60, donusum=M @ T((x, y, .028)) @ Matrix.Scale(s, 4))
    for x, y in dis:
        ortak.torna([(0, .0), (.026, .0), (.028, .012), (.018, .030), (.020, .044), (.010, .058), (0, .061)], 'yaldiz', 12, 60, donusum=T((x, y, yuk(x, y) + .03)) @ R(rng.uniform(.4, 1.5), 4, 'X') @ Matrix.Scale(1.25, 4))
    altin = al()
    # Genç dişbudak
    dolgun([(1.75, 1.3, yuk(1.75, 1.3) - .1, .075), (1.72, 1.3, 1.1, .055), (1.80, 1.24, 1.65, .040), (1.76, 1.26, 2.15, .018)], 14, 7, 1)
    for i in range(9):
        a, t = i * 2.4, .95 + i * .13
        d = Vector((math.cos(a), math.sin(a), .75))
        p = Vector((1.74, 1.28, t))
        dolgun([(*p, .026), (*(p + d * .22), .018), (*(p + d * .46 + Vector((0, 0, .05))), .006)], 6, 5, i)
        for q in range(26):
            u = rng.uniform(.35, 1.1)
            tuy(p + d * .46 * u + Vector([rng.gauss(0, .06) for _ in range(3)]), Vector([rng.gauss(0, 1) for _ in range(3)]) + d * .5, (0, 0, 1), .13, .032, .3, n=3)
            ortak.parcalar[-1].name = 'ot1'
    fidan = al()
    for i in range(26):
        a = i * 2.39996
        r = rng.uniform(3.3, 4.6)
        b = rng.uniform(.08, .28)
        x, y = math.cos(a) * r, math.sin(a) * r
        kaya(T((x, y, yuk(x, y) + b * .2)) @ R(a, 4, 'Z'), (b, b * .8, b * .65), rng, 2, 2.8, .18)
    taslar = al()
    yazim.golge(taslar + l + [zemin] + fidan, .7, 28)
    yazim.golge(ot, .10, 6)
    cayir = lambda p, n, g: karis(karis((.085, .16, .055), (.16, .25, .085), .5 + puruz(p, 1.6)), (.27, .24, .18), np.clip((.02 - p[:, 2]) * 5, 0, 1)) * (.2 + .8 * g)[:, None]
    yaz(klasor, 'yesil', {'yer': yazim.birlestir([yazim.ag(zemin, cayir)] + [boya(o, i) for i, o in enumerate(taslar + l + fidan)]),
                          'ot': yazim.birlestir([boya(o, i, .5) for i, o in enumerate(ot)]), 'altin': topla(altin, .1, 16)})


# ───── Bugünün masası ─────

def masa(klasor, yaz):
    rng = random.Random(17)
    # Taş ayaklar üstünde kalın kalas; kendi ortasında, yüksekliği .42
    for s in (-1, 1):
        kaya(T((s * .52, 0, .17)), (.15, .27, .20), rng, 3, 5, .07)
    for i in range(3):
        ortak.kutu((1.50 + .04 * (i % 2), .245, .065), .014, 'odun', T((.01 * i, (i - 1) * .25, .405)), 2)
    for s in (-1, 1):
        ortak.kutu((.07, .70, .04), .008, 'odun2', T((s * .52, 0, .355)))
    Z = .438
    # Açık kitap
    M = T((-.12, -.06, Z)) @ R(.10, 4, 'Z')
    ortak.kutu((.50, .35, .012), .004, 'bez2', M @ T((0, 0, .006)))
    for s in (-1, 1):
        prof = [(0, .018), (s * .03, .040), (s * .10, .046), (s * .19, .036), (s * .235, .022), (s * .235, .012), (0, .012)]
        ortak.levha(prof, .325, .003, 'kagit', y=-.1625, donusum=M, aci=60)
        for i in range(9):
            w = rng.uniform(.13, .17)
            if s < 0 and i < 4:
                w = .06
            ortak.kutu((w, .006, .002), .0005, 'yazi', M @ T((s * .045 + s * w / 2, .125 - i * .030, .0465 - .012 * max(0, (w - .06) * 6) * .5)) @ R(s * .06, 4, 'Y'))
    ortak.supur([(0, -.17, .042), (.01, -.20, .02), (.015, -.27, .004)], (.008, .008, .008), (.0015, .0015, .0015), 'bez', m=4, on=(0, 0, 1), donusum=M)
    # Telefon yüzü kapalıya yakın, kenarda; ekranı ayrı düğüm
    F = T((.42, -.18, Z + .008)) @ R(-.35, 4, 'Z')
    ortak.kutu((.085, .175, .012), .005, 'kara', F, 2)
    # Boynuz kadeh yerine toprak kupa
    ortak.torna([(0, 0), (.036, 0), (.044, .02), (.046, .085), (.042, .098), (.037, .096), (.040, .06), (.034, .012), (0, .012)], 'cini', 18, 60, donusum=T((-.52, -.12, Z)))
    ortak.supur([(-.563, -.12, Z + .08), (-.60, -.12, Z + .07), (-.60, -.12, Z + .035), (-.563, -.12, Z + .025)], .008, .006, 'cini', m=6, on=(0, 1, 0))
    # Tüy kalem
    tuy((.16, .16, Z + .01), (.7, .35, .10), (0, 0, 1), .26, .022, -.12)
    ortak.parcalar[-1].name = 'ak'
    l = al()

    def fener(M):
        ortak.kutu((.15, .15, .022), .006, 'demir', M @ T((0, 0, .011)))
        ortak.kutu((.15, .15, .018), .006, 'demir', M @ T((0, 0, .222)))
        for x in (-1, 1):
            for y in (-1, 1):
                ortak.kutu((.012, .012, .20), .003, 'demir', M @ T((x * .063, y * .063, .117)))
        ortak.torna([(0, .30), (.02, .295), (.045, .262), (.085, .232), (0, .232)], 'demir', 4, 20, donusum=M @ R(math.pi / 4, 4, 'Z'))
        ortak.supur([(.03 * math.cos(a), 0, .315 + .03 * math.sin(a)) for a in np.linspace(0, 2 * math.pi, 12, endpoint=False)], .005, .005, 'demir', m=5, on=(0, 1, 0), kapali=True, donusum=M)
        ortak.torna([(0, .02), (.028, .02), (.027, .088), (0, .09)], 'kagit', 12, 60, donusum=M)
    fener(Matrix())
    f = al()
    ortak.torna([(0, .09), (.010, .097), (.014, .112), (.008, .135), (0, .158)], 'ak', 10, 60)
    alev = al()
    ortak.kutu((.074, .158, .001), .0004, 'ak', F @ T((0, 0, .0066)))
    ekran = al()
    # Kütük oturak; minderi ayrı renkte
    ortak.torna([(0, 0), (.20, 0), (.185, .06), (.18, .24), (.175, .27), (0, .27)], 'odun2', 16, 50)
    ortak.torna([(0, .27), (.16, .27), (.185, .295), (.17, .325), (.08, .335), (0, .33)], 'bez', 18, 70)
    otur = al()
    ortak.torna([(0, 0), (.036, 0), (.044, .02), (.046, .085), (.042, .098), (.037, .096), (.040, .06), (.034, .012), (0, .012)], 'cini', 14, 60, donusum=T((.32, -.10, 0)))
    otur += al()
    beyaz = lambda l: yazim.birlestir([yazim.ag(o, lambda p, n, g: np.ones((len(p), 3))) for o in l])
    yaz(klasor, 'masa', {'masa': topla(l, .4, 36), 'fener': topla(f, .2, 24), 'alev': beyaz(alev), 'ekran': beyaz(ekran), 'oturak': topla(otur, .3, 28)})


HEPSI = {'kokler': kokler, 'yol': yol, 'taht': taht, 'asgard': asgard, 'yesil': yesil, 'masa': masa}
