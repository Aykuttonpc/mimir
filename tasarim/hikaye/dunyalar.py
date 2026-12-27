"""Yggdrasil'in çevresindeki dokuz dünya: her biri kopup gelmiş küçük bir toprak parçası."""
import math
import random

import bmesh
import numpy as np
from mathutils import Matrix, Vector, noise

import ortak
import yazim
from uret import al, dolgun, karis, kaya, puruz, tuy
from yontu import ag

T, R = Matrix.Translation, Matrix.Rotation
AD = ('ot', 'toprakli', 'buz', 'lav', 'kor', 'cam', 'sari', 'catili', 'ahsap2', 'altin2', 'kaya2', 'beyaz', 'yesil2', 'sac2', 'deniz', 'yilan')
RENK = {'ahsap2': (.36, .22, .12), 'altin2': (.86, .56, .18), 'kaya2': (.32, .34, .38), 'beyaz': (.78, .82, .86), 'yesil2': (.16, .30, .12), 'sari': (.72, .52, .18),
        'buz': (.55, .74, .88), 'kor': (1, .36, .06), 'cam': (.55, .95, 1), 'catili': (.42, .27, .12), 'deniz': (.05, .20, .30), 'yilan': (.20, .40, .34), 'lav': (.12, .10, .10), 'sac2': (.24, .20, .20)}
ISIK = ('kor', 'cam')


def ada(rng, ust, yan, boy=.95, duz=1.0, ucgen=1100, adim=.042):
    """Altı kök gibi sivrilen kaya, üstü düzce toprak."""
    t = Vector((rng.uniform(0, 40),) * 3)

    def f(P):
        x, y, z = P[..., 0], P[..., 1], P[..., 2]
        a, r = np.arctan2(y, x), np.sqrt(x * x + y * y)
        s = np.clip(-z / boy, 0, 1)
        R_ = (1 - s) ** .8 * (.92 + .10 * np.sin(a * 3 + t.x) + .06 * np.sin(a * 7 + t.x * 2 + z * 5)) + .02
        d = (r - R_) * .7
        d = np.maximum(d, z - .05 * duz * np.sin(x * 3 + t.x) * np.cos(y * 3) - .02)
        return d + .035 * np.abs(np.sin(a * 9 + 3 * np.sin(z * 6))) * np.clip(-z * 4, 0, 1)
    o = ag(f, (-1.15, -1.15, -boy - .1), (1.15, 1.15, .16), adim, ucgen, 'toprakli', aci=50)

    def renk(p, n, g):
        u = np.clip((n[:, 2] - .45) * 4, 0, 1) * np.clip((p[:, 2] + .12) * 9, 0, 1)
        k = karis(np.array(yan) * .7, np.array(yan) * 1.3, .5 + puruz(p, 4))
        return karis(k, np.array(ust) * (1 + .35 * puruz(p, 6))[:, None], u) * (.2 + .8 * g)[:, None]
    ortak.parcalar.remove(o)
    return o, renk


def salon(M, L=.5, W=.2, H=.16, cati='catili', duvar='ahsap2', suslu=True):
    """Sırtı tekne gibi kavisli uzun ev."""
    bm_h = []
    for u in np.linspace(-1, 1, 7):
        w = W * (1 - .22 * u * u)
        bm_h.append([Vector((u * L, -w, 0)), Vector((u * L, -w, H)), Vector((u * L, w, H)), Vector((u * L, w, 0))])
    bm = bmesh.new(); ortak.halkalar(bm, bm_h); ortak.bitir(bm, duvar, 30, donusum=M)
    h = []
    for u in np.linspace(-1.12, 1.12, 9):
        w, z = W * (1.25 - .25 * u * u), H * (2.15 + .30 * u * u)
        h.append([Vector((u * L, -w, H * .82)), Vector((u * L, 0, z)), Vector((u * L, w, H * .82)), Vector((u * L, 0, z - .035))])
    bm = bmesh.new(); ortak.halkalar(bm, h); ortak.bitir(bm, cati, 20, donusum=M)
    if suslu:
        for s in (-1, 1):
            for y in (-1, 1):
                ortak.supur([(s * L * 1.12, y * W * .5, H * 1.6), (s * L * 1.16, -y * W * .1, H * 2.75), (s * L * 1.26, -y * W * .3, H * 3.1)], (.012, .012, .006), .010, 'altin2', m=5, donusum=M)
    ortak.kutu((.02, W * .5, H * .8), .004, 'sac2', donusum=M @ T((L + .004, 0, H * .4)))


def agacik(p, h, r, yaprak='yesil2', rng=None):
    ortak.supur([(p[0], p[1], p[2]), (p[0] + .01, p[1], p[2] + h * .6)], (.018, .012), .014, 'ahsap2', m=5, on=(0, 1, .01))
    kaya(T((p[0], p[1], p[2] + h * .75)), (r, r, r * 1.15), rng, 2, 2.2, .3)
    ortak.parcalar[-1].name = yaprak


def cam_agac(p, h, r):
    for i, t in enumerate((.18, .40, .60, .80)):
        ortak.torna([(0, h * (t + .32)), (r * (1.1 - t), h * t), (r * (.7 - t * .6), h * (t + .03)), (0, h * t)], 'yesil2', 7, 30, donusum=T(p) @ R(i, 4, 'Z'))


def asgard(rng):
    z = .02
    salon(T((0, 0, z)), .52, .22, .19, 'altin2', 'ahsap2')
    salon(T((-.12, .52, z)) @ R(.4, 4, 'Z'), .24, .11, .10, 'altin2', suslu=False)
    salon(T((.30, -.52, z)) @ R(-.5, 4, 'Z'), .24, .11, .10, 'altin2', suslu=False)
    for i in range(26):  # surun taşları
        a = i * 2 * math.pi / 26
        if abs(a - math.pi) < .2:
            continue
        kaya(T((.84 * math.cos(a), .84 * math.sin(a), .07)) @ R(a, 4, 'Z'), (.05, .098, .10), rng, 1, 5, .12)
        ortak.parcalar[-1].name = 'kaya2'
    return ada(rng, (.17, .27, .11), (.30, .29, .30))


def midgard(rng):
    # Denizi ve onu çepeçevre saran yılanı ayrı halka olarak görünür.
    ortak.torna([(.60, .0), (1.12, .0), (1.10, -.05), (.60, -.05)], 'deniz', 40, 60)
    p = [(1.02 * math.cos(a), 1.02 * math.sin(a), .035 + .045 * math.sin(a * 7), .050 * min(1, .25 + i / 9) * (1 if i < 54 else 1.25)) for i, a in enumerate(np.linspace(.1, 6.2, 60))]
    q = np.array(p)
    ortak.supur(q, q[:, 3], q[:, 3], 'yilan', m=7, on=(0, 0, 1), aci=80)
    ortak.kure(.075, 'yilan', (1.02 * math.cos(6.22), 1.02 * math.sin(6.22), .06), 10, (.8, 1.3, .8))
    salon(T((0, .08, .03)) @ R(.3, 4, 'Z'), .26, .11, .09)
    salon(T((-.25, -.26, .03)) @ R(1.4, 4, 'Z'), .16, .08, .07, suslu=False)
    for a in range(9):
        cam_agac((.46 * math.cos(a * .55 + .2), .46 * math.sin(a * .55 + .2), .02), rng.uniform(.18, .30), .07)
    return ada(rng, (.20, .30, .12), (.25, .20, .15), .8)


def jotunheim(rng):
    for x, y, h, r in ((-.2, .2, 1.05, .34), (.28, .30, .78, .28), (.05, -.12, .55, .30), (-.52, -.1, .60, .24), (.52, -.12, .48, .22), (-.18, -.5, .34, .2)):
        n = 13
        prof = []
        for t in (0, .14, .30, .46, .62, .78, .90, 1):
            prof.append([Vector((x, y, 0)) + Vector((math.cos(b), math.sin(b), 0)) * r * 1.25 * (1 - t) ** 1.15 * (1 + .55 * noise.noise(Vector((math.cos(b) * 1.6, math.sin(b) * 1.6 + t * 2.5, x * 9))) + .18 * noise.noise(Vector((math.cos(b) * 5, math.sin(b) * 5, t * 9)))) + Vector((0, 0, h * t + .04 * noise.noise(Vector((b, t * 5, y * 9)))))
                         for b in np.linspace(0, 2 * math.pi, n, endpoint=False)])
        bm = bmesh.new(); ortak.halkalar(bm, prof); ortak.bitir(bm, 'dag', 15)
    return ada(rng, (.26, .29, .33), (.20, .21, .25), 1.1)


def vanaheim(rng):
    for i in range(9):  # başaklı tarla sıraları
        for j in range(11):
            x, y = -.55 + i * .075, -.55 + j * .072
            if math.hypot(x, y) < .84:
                tuy((x, y, .02), (rng.gauss(0, .12), rng.gauss(0, .12), 1), (0, 1, 0), rng.uniform(.11, .17), .017, .2, n=3)
                ortak.parcalar[-1].name = 'sari'
    for x, y, h in ((.35, .35, .34), (.58, .05, .30), (.12, .60, .32), (.45, -.35, .28), (-.35, .52, .3)):
        agacik((x, y, .02), h, h * .42, rng=rng)
    salon(T((.18, .02, .03)) @ R(.9, 4, 'Z'), .19, .09, .08, suslu=False)
    return ada(rng, (.24, .34, .12), (.30, .22, .14))


def alfheim(rng):
    for i in range(13):
        a, r = i * 2.4, .22 + .055 * i
        x, y, h = r * math.cos(a), r * math.sin(a), rng.uniform(.30, .62)
        dolgun([(x, y, 0, .022), (x + .03, y + .01, h * .5, .015), (x + rng.uniform(-.05, .05), y, h, .006)], 6, 5, i)
        ortak.parcalar[-1].name = 'beyaz'
        for k in range(5):
            b = k * 1.26 + i
            ortak.kure(.026, 'cam', (x + .09 * math.cos(b), y + .09 * math.sin(b), h * (.72 + .08 * k)), 6)
    ortak.torna([(0, .34), (.075, .20), (.05, .02), (0, .02)], 'cam', 6, 20)
    return ada(rng, (.34, .46, .40), (.40, .42, .46), .8)


def svartalfheim(rng):
    # Mağaranın ağzı izleyiciye açıktır; içerideki ocak görünür.
    for i in range(9):
        a = -.55 + i * .53
        kaya(T((.44 * math.cos(a), .44 * math.sin(a), .16 + .05 * (i % 3))) @ R(a, 4, 'Z'), (.19, .17, .30 + .08 * (i % 2)), rng, 2, 3, .3)
        ortak.parcalar[-1].name = 'kaya2'
    kaya(T((0, .10, .56)), (.50, .42, .15), rng, 3, 3, .35)
    ortak.parcalar[-1].name = 'kaya2'
    for i in range(9):
        kaya(T((.13 * math.cos(i * 2.4) * (i / 9), -.08 + .13 * math.sin(i * 2.4) * (i / 9), .07 + .02 * (i % 3))), (.07, .06, .06), rng, 1, 3, .3)
        ortak.parcalar[-1].name = 'kor'
    ortak.kutu((.18, .08, .05), .008, 'sac2', T((.30, -.52, .13)))
    ortak.kutu((.07, .06, .09), .008, 'sac2', T((.30, -.52, .06)))
    for a in (.0, 2.2, 4.0):
        ortak.kure(.028, 'kor', (.74 * math.cos(a + .3), .74 * math.sin(a + .3), .05), 6)
    return ada(rng, (.15, .14, .15), (.17, .15, .16), 1.2)


def niflheim(rng):
    for i in range(24):
        a, r = i * 2.39996, .80 * math.sqrt((i + .3) / 24)
        h = rng.uniform(.18, .42) + .5 * math.exp(-(r / .3) ** 2)
        e = Vector((math.cos(a) * r * .5, math.sin(a) * r * .5, 1)).normalized()
        M = T((r * math.cos(a), r * math.sin(a), 0)) @ e.to_track_quat('Z', 'Y').to_matrix().to_4x4()
        ortak.torna([(0, h), (.055 * (.6 + h), h * .62), (.075 * (.6 + h), 0), (0, 0)], 'buz', 6, 20, donusum=M)
    return ada(rng, (.62, .74, .84), (.34, .46, .58), 1.0)


def muspelheim(rng):
    for i in range(15):
        a, r = i * 2.39996, .82 * math.sqrt((i + .5) / 15)
        b = rng.uniform(.10, .20)
        kaya(T((r * math.cos(a), r * math.sin(a), b * .3)) @ R(a, 4, 'Z'), (b, b * .8, b * rng.uniform(.8, 2.0)), rng, 1, 3, .35)
        ortak.parcalar[-1].name = 'lav'
    for i in range(6):  # lav yarıkları
        a = i * 1.05
        p = [(.12 * k * math.cos(a + .25 * math.sin(k * 1.3 + i)), .12 * k * math.sin(a + .25 * math.sin(k * 1.3 + i)), .028) for k in range(1, 8)]
        ortak.supur(p, .024, .018, 'kor', m=5, on=(0, 0, 1))
    for i in range(7):
        a = i * .9
        tuy((.30 * math.cos(a) * (i % 3) / 2, .30 * math.sin(a) * (i % 3) / 2, .02), (rng.gauss(0, .2), rng.gauss(0, .2), 1), (math.cos(a), math.sin(a), 0), rng.uniform(.3, .55), .06, .1, .2, n=5)
        ortak.parcalar[-1].name = 'kor'
    return ada(rng, (.09, .07, .07), (.11, .08, .08), 1.1)


def hel(rng):
    for s in (-1, 1):  # kapının iki direği ve kirişi
        ortak.supur([(.42, s * .20, 0), (.42, s * .19, .52), (.42, s * .14, .72)], (.045, .038, .028), .04, 'sac2', m=6)
    ortak.supur([(.42, -.30, .56), (.42, 0, .64), (.42, .30, .56)], .035, .035, 'sac2', m=6, on=(1, 0, 0))
    for i in range(30):
        a = .42 + i * (2 * math.pi - .84) / 29
        tuy((.78 * math.cos(a), .78 * math.sin(a), 0), (.05 * math.cos(a), .05 * math.sin(a), 1), (math.cos(a), math.sin(a), 0), rng.uniform(.26, .38), .034, 0, n=4)
        ortak.parcalar[-1].name = 'sac2'
    salon(T((-.25, 0, .02)), .30, .16, .13, 'sac2', 'kaya2', suslu=False)
    for s in (-1, 1):
        ortak.kure(.03, 'cam', (.42, s * .20, .80), 6)
    p = [(.55 + .11 * k, 0, .06 + .12 * math.sin(k * .52)) for k in range(7)]  # altın döşeli köprü
    ortak.supur(p, .02, .10, 'altin2', sec=[(1, 1), (-1, 1), (-1, -1), (1, -1)], on=(0, 1, 0), aci=20)
    return ada(rng, (.16, .19, .22), (.13, .14, .18), 1.2)


HEPSI = (asgard, vanaheim, alfheim, midgard, jotunheim, svartalfheim, niflheim, muspelheim, hel)


def uret(klasor, yaz):
    dug = {}
    for i, f in enumerate(HEPSI):
        rng = random.Random(20 + i)
        zemin, renk = f(rng)
        parca = al()
        yazim.golge(parca + [zemin], .45, 28)
        ad = f.__name__
        mat = [o for o in parca if o.name.split('.')[0] not in ISIK]
        isik = [o for o in parca if o.name.split('.')[0] in ISIK]

        def boya(o):
            k = o.name.split('.')[0]
            if k == 'dag':
                return lambda p, n, g: karis(karis((.17, .19, .24), (.28, .30, .35), .5 + puruz(p, 6)), (.86, .90, .96), (p[:, 2] - .42 + .22 * puruz(p, 7)) * 7 + n[:, 2]) * (.2 + .8 * g)[:, None]
            c = np.array(RENK[k])
            return lambda p, n, g: karis(c * .75, c * 1.25, .5 + .5 * puruz(p, 9)) * (.2 + .8 * g)[:, None]
        dug[ad] = yazim.birlestir([yazim.ag(zemin, renk)] + [yazim.ag(o, boya(o)) for o in mat])
        if isik:
            dug[ad + '-isik'] = yazim.birlestir([yazim.ag(o, lambda p, n, g, c=np.array(RENK[o.name.split('.')[0]]): np.tile(c, (len(p), 1))) for o in isik])
    yaz(klasor, 'dunyalar', dug, {k: (0, 0, 0) for k in dug})
