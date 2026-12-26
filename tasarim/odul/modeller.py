"""Yedi ödül modeli. Eksenler Blender'ınki: X sağ, Z yukarı, -Y izleyici."""
import math
import random

import bmesh
import numpy as np
from mathutils import Matrix, Vector

from ortak import (ON, bak, bitir, dugum, egri, halkalar, kesit, kure, kutu, levha, run, supur, torna)

HEPSI = ['goz', 'kuzgun', 'boynuz', 'gemi', 'cekic', 'ates', 'kuyu']
ONE = Matrix.Rotation(math.pi / 2, 4, 'X')  # Torna eksenini izleyiciye çevirir.
SERIT = [(1, -1), (1, .3), (.6, 1), (-.6, 1), (-1, .3), (-1, -1)]


def halka(r0, r1, pah, y0, y1, mat, m=64, donusum=None):
    """Yüzü izleyiciye bakan, kenarları pahlı yassı halka (y0 ön)."""
    pr = [(r0, -y1), (r0, -y0 - pah), (r0 + pah, -y0), (r1 - pah, -y0), (r1, -y0 - pah), (r1, -y1)]
    return torna(pr, mat, m, donusum=(donusum or Matrix()) @ ONE)


# ───── Odin'in gözü ─────

def goz():
    def ust(x, h=.50):
        return h * (1 - abs(x) ** 1.9) ** 1.12

    def alt(x, h=.40):
        return -h * (1 - abs(x) ** 1.8) ** 1.12

    # Güneş çarkı: rünlü halka ve mızrak ucu ışınlar.
    halka(.50, .80, .025, .02, .16, 'altin_koyu', 72)
    halka(.755, .83, .022, -.04, .18, 'altin', 72)
    halka(.50, .56, .022, -.03, .16, 'altin', 72)
    for i, h in enumerate('DNMTRZO'):
        a = math.radians(-90 + (i - 3) * 16)
        yer = Vector((math.cos(a) * .655, .015, math.sin(a) * .655))
        run(h, .135, .014, 'altin', Matrix.Translation(yer) @ Matrix.Rotation(-math.pi / 2 - a, 4, 'Y'), .022)
    for i in range(12):
        a = math.radians(i * 30)
        if i % 6 == 0:
            continue
        L = 1.16 if i % 3 == 0 else 1.04
        g = .115 if i % 3 == 0 else .085
        yol = [(.80, g * .45), (.85, g), (L, .003)]
        d = [(r, w) for r, w in yol] + [(r, -w) for r, w in yol[::-1]]
        bm = bmesh.new()
        r1 = [Vector((r, .06, w)) for r, w in d]
        orta = [Vector((r, -.02 if .82 < r < .9 else .03, w * .12)) for r, w in d]
        arka = [Vector((r, .12, w)) for r, w in d]
        halkalar(bm, [orta, r1, arka])
        bitir(bm, 'altin', 25, donusum=Matrix.Rotation(-a, 4, 'Y'))

    # Göz küresi: badem biçimli mine yastık.
    xs = np.sin(np.linspace(-1, 1, 25) * math.pi / 2) * .93
    bm = bmesh.new()
    r = []
    for x in xs:
        u, a = ust(x, .50), alt(x, .41)
        r.append([Vector((x, -.04 - (.13 + .075 * math.sqrt(max(0, 1 - v * v))) * (1 - x * x) ** .5, (u + a) / 2 + v * (u - a) / 2))
                  for v in np.linspace(-1, 1, 11)] + [Vector((x, .12, a)), Vector((x, .12, u))][::-1])
    halkalar(bm, r)
    bitir(bm, 'mine', 60)

    # İris: ışıyan kubbe, altın teller, koyu gözbebeği.
    m = Matrix.Translation((0, -.185, .050)) @ ONE
    kubbe = [(R, .10 * (1 - (R / .335) ** 2) + .02) for R in np.linspace(0, .335, 9)]
    torna(kubbe + [(.335, -.06), (0, -.06)], 'iris', 48, uv=lambda c: (math.hypot(c.x, c.y) / .335 - .30) / .7, donusum=m)
    torna([(.325, -.05), (.325, .035), (.34, .055), (.365, .055), (.385, .03), (.385, -.05)], 'altin', 56, donusum=m)
    torna([(R, .135 - .35 * R * R) for R in np.linspace(0, .125, 5)] + [(.125, .05), (0, .05)], 'siyah', 32, donusum=m)
    torna([(.120, .09), (.120, .128), (.130, .134), (.142, .128), (.142, .09)], 'altin', 40, donusum=m)
    for i in range(16):
        a = i * math.pi / 8 + math.pi / 16
        R = np.array([.145, .21, .27 if i % 2 else .325])
        yol = [Vector((math.cos(a) * q, math.sin(a) * q, .10 * (1 - (q / .335) ** 2) + .022)) for q in R]
        supur(yol, [.013, .009, .003], .010, 'altin', on=(0, 0, 1), sec=[(1, -1), (0, 1), (-1, -1)], aci=20, donusum=m)
    kure(.040, 'parilti', (-.095, -.325, .165), 12, (1, .35, 1))

    # Arka yüz de dönerken görünür: üçlü düğüm.
    torna([(0, -.155), (.56, -.155), (.56, -.17), (.53, -.185), (0, -.185)], 'mine', 48, donusum=ONE)

    def uclu(t):
        a = 2 * math.pi * t
        return .155 * (math.sin(a) + 2 * math.sin(2 * a)), .155 * (math.cos(a) - 2 * math.cos(2 * a))
    dugum(uclu, 72, .038, .018, 'altin', .016, donusum=Matrix.Rotation(math.pi, 4, 'Z') @ Matrix.Translation((0, -.205, 0)))

    # Göz kapakları: üst kapak ağır, uçları dışa kıvrılır.
    n = 41
    t = np.sin(np.linspace(-1, 1, n) * math.pi / 2)
    kal = 1 - np.abs(t) ** 3
    y = -.05 - .17 * np.sqrt(np.clip(1 - t * t, 0, 1))
    yol = [(x * .97, yy, ust(x, .50) + .02) for x, yy in zip(t, y)]
    supur(yol, .028 + .062 * kal, .05 + .05 * kal, 'altin', sec=kesit(10, 2.6, math.pi / 10), aci=50)
    yol = [(x * .97, yy, ust(x, .50) + .115 * (1 - abs(x) ** 4) + .02) for x, yy in zip(t, y + .05)]
    supur(yol, .012 + .026 * kal, .05 + .03 * kal, 'altin_koyu', sec=kesit(8, 2.2), aci=50)
    yol = [(x * .97, yy, ust(x, .50) + .185 * (1 - abs(x) ** 4) + .02) for x, yy in zip(t, y + .06)]
    supur(yol, .008 + .034 * kal, .04 + .05 * kal, 'altin', sec=kesit(8, 2.2), aci=50)
    yol = [(x * .97, yy, alt(x, .40) - .01) for x, yy in zip(t, y)]
    supur(yol, .022 + .042 * kal, .05 + .035 * kal, 'altin', sec=kesit(10, 2.6, math.pi / 10), aci=50)
    for s in (-1, 1):
        yol = egri([(s * .90, -.06, .02, .05), (s * 1.0, -.07, 0, .045), (s * 1.10, -.07, .03, .035),
                    (s * 1.15, -.07, .11, .026), (s * 1.10, -.07, .165, .022), (s * 1.05, -.07, .13, .012)], 16)
        supur(yol, yol[:, 3], yol[:, 3] * 1.1, 'altin', m=8, aci=60)


# ───── Kuzgun ─────

def tuy(kok, yon, yuz, boy, en, mat, kalin=.022, egim=.0, n=6):
    """Ortası sırtlı, ucu sivri tek tüy."""
    yon, yuz = Vector(yon).normalized(), Vector(yuz).normalized()
    s = np.linspace(0, 1, n) ** .8
    g = np.interp(s, [0, .2, .55, .8, .92, 1], [.5, .85, 1, .82, .52, .08]) * en
    yol = [Vector(kok) + yon * float(boy * a) - yuz * float(egim * boy * a * a) for a in s]
    supur(yol, g, kalin, mat, on=yuz, sec=[(1, -.2), (0, 1), (-1, -.2), (0, -.8)], aci=28)


def kuzgun():
    # Kaide
    kz = -1.02
    torna([(0, kz), (.47, kz), (.50, kz + .03), (.50, kz + .07), (.46, kz + .10), (0, kz + .10)], 'gumus', 48)
    torna([(0, kz + .09), (.42, kz + .09), (.42, kz + .24), (.40, kz + .26), (0, kz + .26)], 'gaga', 48)
    torna([(0, kz + .25), (.43, kz + .25), (.45, kz + .27), (.45, kz + .30), (.42, kz + .33), (0, kz + .345)], 'gumus', 48)
    for i, h in enumerate('HTMRNDHTMRND'):
        a = math.radians(i * 30 + 15)
        on = Vector((math.cos(a), math.sin(a), 0))
        run(h, .105, .011, 'gumus', bak(on * .42 + Vector((0, 0, kz + .175)), on), .014)

    # Gövde, boyun ve baş tek yüzey.
    g = egri([(-.52, 0, -.36, .07, .08), (-.38, 0, -.24, .17, .17), (-.16, 0, -.04, .29, .26), (.08, 0, .18, .335, .29),
              (.24, 0, .40, .285, .245), (.33, 0, .58, .235, .205), (.42, 0, .715, .215, .188), (.54, 0, .765, .185, .165),
              (.64, 0, .755, .135, .125), (.71, 0, .74, .10, .092)], 30)
    supur(g, g[:, 3], g[:, 4], 'cik', m=20, aci=60)

    # Gaga: kalın, sırtı kemerli, ucu kancalı; altı hafif aralık.
    u = egri([(.60, 0, .775, .105, .095), (.74, 0, .785, .088, .070), (.88, 0, .765, .068, .046), (1.00, 0, .715, .044, .026),
              (1.07, 0, .650, .014, .010)], 14)
    supur(u, u[:, 3], u[:, 4], 'gaga', sec=[(1, -.55), (.35, -1), (-.55, -.75), (-1, 0), (-.55, .75), (.35, 1), (1, .55)], aci=45)
    u = egri([(.60, 0, .69, .06, .080), (.74, 0, .672, .048, .058), (.88, 0, .652, .032, .036), (.98, 0, .632, .010, .010)], 10)
    supur(u, u[:, 3], u[:, 4], 'gaga', m=8, aci=50)

    for s in (-1, 1):
        kure(.040, 'isik', (.565, s * .150, .795), 14)
        yol = egri([(.45, s * .165, .80, .012), (.53, s * .172, .856, .024), (.62, s * .145, .835, .020), (.69, s * .10, .79, .008)], 10)
        supur(yol, yol[:, 3], yol[:, 3] * 1.2, 'gumus', m=6, on=(0, s, 0), aci=60)
        halk = [Vector((.565 + .048 * math.cos(a), s * .147, .795 + .048 * math.sin(a))) for a in np.linspace(0, 2 * math.pi, 16, endpoint=False)]
        supur(halk, .010, .014, 'gaga', m=6, on=(0, s, 0), kapali=True)

        # Gaga dibi kılları
        for i in range(3):
            tuy((.60, s * (.085 + .01 * i), .80 - i * .035), (1, s * .05, .02 - i * .1), (0, s, .3), .20 - .02 * i, .022, 'cik', .012, n=4)

        # Kanat: omuzdan uca, kiremit gibi üst üste binen sıralar.
        omuz, uc = Vector((.20, 0, .30)), Vector((-.60, 0, -.42))
        eks = (uc - omuz).normalized()
        dik = Vector((-eks.z, 0, eks.x))
        boy = (uc - omuz).length

        def kanat(t, l):
            """t omuzdan uca, l enine -1..1; yüzeydeki nokta."""
            w = float(np.interp(t, [-.1, 0, .2, .45, .75, 1], [.06, .15, .245, .235, .17, .08]))
            y = float(np.interp(t, [-.1, 0, .3, .7, 1], [.20, .27, .315, .27, .19])) - .10 * l * l
            return omuz + eks * boy * t + dik * w * l + Vector((0, s * y, 0)), w

        bm = bmesh.new()
        halkalar(bm, [[kanat(t, l)[0] - Vector((0, s * d, 0)) for l, d in
                       [(q, .012) for q in np.linspace(-1, 1, 7)] + [(1, .10), (-1, .10)]] for t in np.linspace(-.1, 1, 9)])
        bitir(bm, 'cik', 70)
        for t, k, L, mat in ((.66, 4, .60, 'cik_koyu'), (.46, 5, .46, 'cik'), (.31, 5, .34, 'gumus'), (.18, 5, .27, 'cik'),
                             (.06, 4, .23, 'gumus'), (-.05, 3, .20, 'cik')):
            for i in range(k):
                l = (i - (k - 1) / 2) / (k / 2)
                c, w = kanat(t, l)
                yuz = Vector((0, s, 0)) + dik * l * .42
                uzun = L * (1 - .16 * abs(l))
                son = kanat(t + uzun / boy, l * .92)[0] + yuz * (.030 if t < .6 else 0)
                tuy(c + yuz * .004, son - c, yuz, uzun, w / k * 1.36, mat, .020, -.035, 7)

        # Bacak: tüylü baldır, pullu ayak
        yol = egri([(-.02, s * .13, -.12, .15), (.02, s * .15, -.30, .115), (.06, s * .155, -.46, .05)], 9)
        supur(yol, yol[:, 3], yol[:, 3] * .95, 'cik', m=10, aci=60)
        for i in range(5):
            a = i * 2 * math.pi / 5
            yon = Vector((math.cos(a), math.sin(a), 0))
            tuy(Vector((.02, s * .15, -.28)) + yon * .075, yon * .10 + Vector((.12, 0, -1)), yon, .25, .055, 'cik', .02, .05, 5)
        yol = [(.05, s * .155, -.44), (.07, s * .155, -.55), (.04, s * .155, kz + .37)]
        supur(yol, [.032, .027, .034], [.032, .027, .034], 'gaga', m=8, aci=60)
        for a in (-32, 0, 32, 180):
            d = Vector((math.cos(math.radians(a)), math.sin(math.radians(a)), 0))
            b = Vector((.04, s * .155, kz + .365))
            L = .20 if a != 180 else .14
            yol = egri([(*b, .030), (*(b + d * L * .5 + Vector((0, 0, .022))), .026), (*(b + d * L * .9), .022),
                        (*(b + d * L * 1.22 + Vector((0, 0, -.02))), .003)], 8)
            supur(yol, yol[:, 3], yol[:, 3], 'gaga', m=6, on=(0, 0, 1), aci=60)

    # Kama kuyruk
    for i in (-2, 2, -1, 1, 0):
        a = math.radians(i * 10)
        yon = Vector((-.80 * math.cos(a), math.sin(a) * .8, -.56))
        tuy((-.36, i * .040, -.22 + .012 * (2 - abs(i))), yon, (-.56, 0, .80), .74 - .055 * abs(i), .080,
            'cik_koyu' if i % 2 else 'cik', .024, -.02, 7)

    # Göğüs ve boyun tüyleri gövde yüzeyine kiremit gibi dizilir; boğazda kabarır.
    for sira, i in enumerate((9, 12, 15, 18, 20)):
        c, t = Vector(g[i][:3]), Vector(g[i + 1][:3]) - Vector(g[i - 1][:3])
        t.normalize()
        on = Vector((t.z, 0, -t.x))
        k = 9 if sira < 4 else 6
        for q in range(k):
            a = math.radians((q - (k - 1) / 2) * 27 + (13 if sira % 2 else 0) * (sira < 4))
            yon = on * math.cos(a) + Vector((0, 1, 0)) * math.sin(a)
            kok, son = [Vector(g[j][:3]) + on * math.cos(a) * float(g[j, 3]) + Vector((0, math.sin(a) * float(g[j, 4]), 0))
                        for j in (i, i - 5)]
            boyu = son + yon * .035 - kok
            tuy(kok, boyu, yon, min(boyu.length * 1.1, .30), .072, 'cik' if sira % 2 else 'cik_koyu', .020, -.05 if sira < 4 else -.10, 6)


# ───── Gjallarhorn ─────

def boynuz():
    p = egri([(-.70, -.10, .60, .400), (-.60, -.06, .28, .345), (-.40, -.02, -.06, .295), (-.08, 0, -.32, .240),
              (.30, 0, -.36, .185), (.62, 0, -.16, .130), (.82, 0, .16, .082), (.90, 0, .50, .045)], 57)
    n = len(p)
    # Yüzeyde boyuna hafif burgu yivler.
    P = [Vector(q[:3]) for q in p]
    r = []
    m = 24
    for i in range(n):
        t = (P[min(i + 1, n - 1)] - P[max(i - 1, 0)]).normalized()
        y = t.cross(ON).normalized()
        o = y.cross(t)
        r.append([P[i] + (y * math.cos(a) + o * math.sin(a)) * p[i, 3] * (1 + .022 * math.cos(7 * a + i * .16))
                  for a in np.linspace(0, 2 * math.pi, m, endpoint=False)])
    k = 14      # ağzın iç duvarı
    ic = [[P[i] + (v - P[i]) * .86 for v in r[i]] for i in range(k)][::-1]
    bm = bmesh.new()
    halkalar(bm, ic + r)

    def uv(c):
        return min(range(n), key=lambda i: (P[i] - c).length_squared) / (n - 1)
    bitir(bm, 'boynuz', 60, uv)

    def bant(i0, i1, mat, pay=.02, sec=None, kat=1.0):
        q = p[i0:i1 + 1]
        q = egri(q, max(4, (i1 - i0) * 2 + 1))
        pr = np.interp(np.linspace(0, 1, len(q)), [0, .12, .88, 1], [.5, 1, 1, .5])
        dis = q[:, 3] * kat + pay * pr
        supur(q, dis, dis, mat, m=32, aci=45)

    def cember(i, mat, kal, pay=0.0):
        q, t = P[i], (P[min(i + 1, n - 1)] - P[max(i - 1, 0)]).normalized()
        y = t.cross(ON).normalized()
        o = y.cross(t)
        R = p[i, 3] + pay
        yol = [q + (y * math.cos(a) + o * math.sin(a)) * R for a in np.linspace(0, 2 * math.pi, 32, endpoint=False)]
        supur(yol, kal, kal, mat, m=7, on=t, kapali=True, aci=70)
        return q, t, y, o, R

    # Ağız bileziği: içi boş kaldığı için iki çember arası duvar.
    def duvar(i0, i1, pay, mat):
        bm = bmesh.new()
        dis, icr = [], []
        for i in range(i0, i1 + 1):
            t = (P[min(i + 1, n - 1)] - P[max(i - 1, 0)]).normalized()
            y = t.cross(ON).normalized()
            o = y.cross(t)
            A = np.linspace(0, 2 * math.pi, 40, endpoint=False)
            dis.append([P[i] + (y * math.cos(a) + o * math.sin(a)) * (p[i, 3] + pay) for a in A])
            icr.append([P[i] + (y * math.cos(a) + o * math.sin(a)) * (p[i, 3] * .84) for a in A])
        halkalar(bm, dis + icr[::-1], kapali=True)
        bitir(bm, mat, 45)

    duvar(0, 9, .018, 'bronz_koyu')
    cember(0, 'bronz', .040, .012)
    cember(9, 'bronz', .024, .016)
    # Bilezikte rün kuşağı
    for j, h in enumerate('HMDATRNZOFIM'):
        i = 4
        t = (P[i + 1] - P[i - 1]).normalized()
        y = t.cross(ON).normalized()
        o = y.cross(t)
        a = j * 2 * math.pi / 12 + .26
        on = y * math.cos(a) + o * math.sin(a)
        run(h, .16, .015, 'bronz', bak(P[i] + on * (p[i, 3] + .018), on, -t), .018)
    for i0, i1 in ((20, 24), (35, 38)):
        bant(i0, i1, 'bronz_koyu', .014)
        for i in (i0, i1):
            cember(i, 'bronz', .021, .012)
        i = (i0 + i1) // 2
        t = (P[i + 1] - P[i - 1]).normalized()
        y = t.cross(ON).normalized()
        o = y.cross(t)
        for j in range(10):
            a = j * math.pi / 5 + .3
            kure(.024 if i0 < 30 else .017, 'bronz', P[i] + (y * math.cos(a) + o * math.sin(a)) * (p[i, 3] + .016), 8)
    bant(48, 56, 'bronz', .014)
    cember(48, 'bronz', .019, .012)
    uc = P[-1]
    kure(.075, 'bronz', uc + Vector((.012, 0, .05)), 16)
    cember(56, 'bronz', .018, .012)
    kure(.030, 'bronz', uc + Vector((.02, 0, .135)), 10)

    # Askı zinciri, iki bilezik arasında sarkar.
    a0 = P[22] + Vector((-.10, 0, -p[22, 3] - .015))
    a1 = P[37] + Vector((.09, 0, -p[37, 3] - .015))
    N = 15
    pts = [a0.lerp(a1, u) + Vector((0, 0, -.20 * 4 * u * (1 - u))) for u in np.linspace(0, 1, N)]
    for i in range(N - 1):
        c, d = (pts[i] + pts[i + 1]) / 2, (pts[i + 1] - pts[i])
        L = d.length * .74
        t = d.normalized()
        yan = Vector((0, 1, 0)) if i % 2 else t.cross(Vector((0, 1, 0)))
        yol = [c + t * L * math.cos(a) + yan * L * .55 * math.sin(a) for a in np.linspace(0, 2 * math.pi, 12, endpoint=False)]
        supur(yol, .013, .013, 'bronz', m=6, on=t.cross(yan), kapali=True, aci=80)


# ───── Drakkar ─────

def gemi():
    N = 33
    us = np.linspace(-1, 1, N)

    def ust(u):
        return .02 + .34 * abs(u) ** 3.0

    def omurga(u):
        return -.36 + .46 * abs(u) ** 3.4

    def yari(u):
        return .27 * (1 - abs(u) ** 2.3) + .012

    def nokta(u, s, pay=0.0):
        a = s * math.pi / 2
        b, z0, z1 = yari(u), omurga(u), ust(u)
        return Vector((u * .84, (b + pay) * math.sin(a) ** .85, z0 + (z1 - z0) * (1 - math.cos(a)) ** .95 - pay * .4))

    # Bindirme kaplama: her tahta alttakinin üstüne biner.
    K = 5
    for yan in (-1, 1):
        for k in range(K):
            s0, s1 = k / K, (k + 1) / K + .03
            r = []
            for u in us:
                w = 1 - abs(u) ** 6
                q = [nokta(u, s0, .030 * w), nokta(u, min(s1, 1), .008), nokta(u, min(s1, 1), -.012), nokta(u, s0, 0)]
                r.append([Vector((v.x, v.y * yan, v.z)) for v in q])
            bm = bmesh.new()
            halkalar(bm, r)
            bitir(bm, 'ahsap' if k % 2 == 0 else 'ahsap_koyu', 35)
        yol = [nokta(u, 1, .012) + Vector((0, 0, .012)) for u in us]
        supur([Vector((v.x, v.y * yan, v.z)) for v in yol], .022, .026, 'altin', m=6, on=(0, 0, 1), aci=50)
    bm = bmesh.new()
    halkalar(bm, [[Vector((u * .82, y * yari(u) * .93, -.09 + .30 * abs(u) ** 3 + dz)) for y, dz in ((-1, 0), (1, 0), (1, -.02), (-1, -.02))]
                  for u in us[2:-2]])
    bitir(bm, 'ahsap_koyu', 40)

    # Omurga; pruvada ejder boynu, kıçta kıvrık kuyruk.
    yol = egri([(-.80, 0, .02, .034), (-.55, 0, -.27, .034), (-.2, 0, -.375, .034), (.2, 0, -.375, .034), (.55, 0, -.27, .034), (.80, 0, .02, .034)], 27)
    supur(yol, yol[:, 3], .026, 'ahsap_koyu', m=6, aci=50)
    boyun = egri([(.76, 0, -.05, .040), (.87, 0, .13, .056), (.925, 0, .32, .056), (.90, 0, .50, .052), (.90, 0, .64, .058),
                  (.96, 0, .72, .066)], 20)
    supur(boyun, boyun[:, 3], boyun[:, 3] * .80, 'ahsap', m=10, aci=60)
    for i in range(7):      # yele
        a, b = Vector(boyun[4 + i * 2][:3]), Vector(boyun[5 + i * 2][:3])
        yan = (b - a).cross(ON).normalized()
        yan = yan if yan.x < 0 else -yan
        tuy(a + yan * .035, yan * .8 + Vector((0, 0, .75)), (0, -1, 0), .13, .026, 'altin', .018, 0, 4)
    ust_cene = egri([(.93, 0, .725, .072, .062), (1.02, 0, .745, .062, .056), (1.10, 0, .725, .044, .042), (1.17, 0, .725, .036, .034), (1.20, 0, .735, .012, .014)], 12)
    supur(ust_cene, ust_cene[:, 3], ust_cene[:, 4], 'altin', m=10, aci=60)
    alt_cene = egri([(.96, 0, .675, .040, .044), (1.05, 0, .635, .028, .034), (1.13, 0, .625, .018, .024), (1.16, 0, .64, .006, .008)], 9)
    supur(alt_cene, alt_cene[:, 3], alt_cene[:, 4], 'altin', m=8, aci=60)
    for s in (-1, 1):
        kure(.020, 'kirmizi', (1.005, s * .052, .775), 10)
        yol = egri([(.96, s * .04, .775, .024), (.90, s * .065, .85, .018), (.82, s * .075, .87, .004)], 8)
        supur(yol, yol[:, 3], yol[:, 3], 'altin', m=6, on=(0, s, 0), aci=60)
    kuyruk = egri([(-.76, 0, -.05, .040), (-.88, 0, .15, .054), (-.95, 0, .36, .050), (-.93, 0, .56, .044), (-.83, 0, .66, .038),
                   (-.73, 0, .61, .032), (-.72, 0, .52, .026), (-.78, 0, .49, .020), (-.815, 0, .53, .012)], 32)
    supur(kuyruk, kuyruk[:, 3], kuyruk[:, 3] * .80, 'ahsap', m=10, aci=60)
    kure(.036, 'altin', (-.785, 0, .545), 12)
    for x, z, r in ((.905, .24, .066), (-.925, .27, .064)):
        kure(r, 'altin', (x, 0, z), 14, (1, .86, .42))

    # Kalkanlar
    for yan in (-1, 1):
        for i in range(6):
            x = -.50 + i * .195
            u = x / .84
            v = nokta(u, 1)
            M = bak((x, yan * (v.y + .035), v.z - .035), (0, yan, .10))
            renk = ('kirmizi', 'yelken')[i % 2]
            q = M @ ONE
            torna([(0, .022), (.045, .021), (.092, .010), (.092, -.012), (0, -.012)], renk, 20, donusum=q)
            torna([(.084, -.014), (.084, .016), (.094, .024), (.106, .016), (.106, -.014)], 'altin', 20, donusum=q)
            torna([(0, .052), (.018, .047), (.032, .030), (.036, .012), (0, .012)], 'altin', 12, donusum=q)

    # Direk ve rüzgârla dolmuş çizgili yelken.
    dx = -.06
    supur([(dx, 0, -.15), (dx, 0, 1.13)], [.030, .020], [.030, .020], 'ahsap_koyu', m=10, aci=50)
    kure(.034, 'altin', (dx, 0, 1.15), 12)
    a = math.radians(28)
    en, yon = Vector((math.cos(a), math.sin(a), 0)), Vector((math.sin(a), -math.cos(a), 0))
    orta = Vector((dx, 0, 0)) + yon * .045
    w, z0, z1 = .60, .20, 1.02

    def yelken(s, t, pay=0.0):
        dar = 1 - .10 * (1 - t)
        kabar = .235 * math.sin(math.pi * min(1, t * 1.02) ** .8) ** .8 * (1 - .75 * abs(s) ** 2.4) + .05 * (1 - t) * (1 - s * s)
        alt = z0 + .07 * (1 - s * s) * (1 - t) ** 2
        return orta + en * (s * w * dar) + yon * (kabar + pay) + Vector((0, 0, alt + (z1 - alt) * t))
    S = 7
    for k in range(S):
        r = []
        for t in np.linspace(0, 1, 13):
            ss = np.linspace(-1 + 2 * k / S, -1 + 2 * (k + 1) / S, 4)
            r.append([yelken(s, t, .008) for s in ss] + [yelken(s, t, -.008) for s in ss[::-1]])
        bm = bmesh.new()
        halkalar(bm, r)
        bitir(bm, 'kirmizi' if k % 2 == 0 else 'yelken', 50)
    supur([orta - en * (w + .06) + Vector((0, 0, z1 + .01)), orta + en * (w + .06) + Vector((0, 0, z1 + .01))], .025, .025, 'ahsap_koyu', m=8, on=(0, 0, 1))
    for s in (-1, 1):
        kure(.030, 'altin', orta + en * s * (w + .06) + Vector((0, 0, z1 + .01)), 10)
        kose = yelken(s, 0)
        v = nokta((kose.x - .05) / .84, 1)
        supur([kose, Vector((kose.x - .06, math.copysign(v.y, kose.y), v.z))], .006, .006, 'yelken', m=5)
    supur([(dx, 0, 1.10), (-.84, 0, .40)], .006, .006, 'yelken', m=5)
    # Rüzgâr gülü bayrak
    levha([(dx + .02, 1.23), (dx + .02, 1.12), (dx + .30, 1.165)], .014, .003, 'altin', -.007)


# ───── Mjölnir ─────

def cekic():
    def kose(ry, rz, p):
        return [(ry, rz - p), (ry - p, rz), (-ry + p, rz), (-ry, rz - p), (-ry, -rz + p), (-ry + p, -rz), (ry - p, -rz), (ry, -rz + p)]

    def blok(ist, mat, aci=30):
        """X boyunca pahlı dikdörtgen kesitler: (x, derinlik, yükseklik, köşe pahı, z kayması)."""
        bm = bmesh.new()
        halkalar(bm, [[Vector((x, y, z + dz)) for y, z in kose(ry, rz, p)] for x, ry, rz, p, dz in ist])
        bitir(bm, mat, aci)

    z = .38
    blok([(-.62, .285, .315, .07, z), (.62, .285, .315, .07, z)], 'celik_koyu')
    for s in (-1, 1):       # vuruş yüzleri
        blok([(s * .56, .30, .335, .075, z), (s * .60, .345, .385, .09, z), (s * .83, .365, .41, .095, z), (s * .89, .315, .36, .085, z)], 'celik')
        blok([(s * .885, .235, .28, .065, z), (s * .905, .225, .27, .06, z)], 'altin')
        blok([(s * .535, .305, .34, .078, z), (s * .55, .325, .36, .083, z), (s * .585, .325, .36, .083, z), (s * .60, .305, .34, .078, z)], 'altin')
        blok([(s * .69, .362, .404, .094, z), (s * .70, .374, .417, .097, z), (s * .73, .376, .420, .098, z), (s * .74, .366, .408, .095, z)], 'altin')

    # Yüzlerde çerçeveli, kakma örgü pano.
    for yan in (0, math.pi):
        M = Matrix.Rotation(yan, 4, 'Z')
        dis = [(-.50, z - .245), (.50, z - .245), (.50, z + .245), (-.50, z + .245)]
        for a, b in zip(dis, dis[1:] + dis[:1]):
            a3, b3 = Vector((a[0], -.285, a[1])), Vector((b[0], -.285, b[1]))
            d = (b3 - a3).normalized() * .016
            supur([a3 - d, b3 + d], .016, .022, 'altin', sec=SERIT, donusum=M, aci=30)

        def orgu(t):
            a = 2 * math.pi * t
            return .435 * math.sin(2 * a + math.pi / 20), z + .185 * math.sin(5 * a)
        dugum(orgu, 150, .021, .014, 'altin', .013, donusum=M @ Matrix.Translation((0, -.296, 0)))

    # Tepe ve boyun bilezikleri
    torna([(0, .02), (.215, .02), (.215, .055), (.19, .075), (.16, .085), (0, .085)], 'altin', 32, donusum=Matrix.Translation((0, 0, z + .29)))
    kure(.085, 'altin', (0, 0, z + .37), 18, (1, 1, .55))
    torna([(0, 0), (.175, 0), (.205, .03), (.205, .06), (.18, .085), (0, .09)], 'altin', 32, donusum=Matrix.Translation((0, 0, z - .40)))

    # Deri sargılı sap
    torna([(0, -.86), (.105, -.86), (.105, .02), (0, .02)], 'ahsap_koyu', 20)
    tur = 9
    t = np.linspace(0, 1, tur * 16 + 1)
    yol = [Vector((.112 * math.cos(2 * math.pi * tur * u), .112 * math.sin(2 * math.pi * tur * u), -.80 + .76 * u)) for u in t]
    P = [Vector(v) for v in yol]
    r = []
    for i, v in enumerate(P):
        d = Vector((v.x, v.y, 0)).normalized()
        r.append([v + d * a + Vector((0, 0, b)) for a, b in ((-.012, -.043), (.012, -.030), (.020, 0), (.012, .030), (-.012, .043))])
    bm = bmesh.new()
    halkalar(bm, r)
    bitir(bm, 'deri', 60)
    torna([(0, -.94), (.12, -.94), (.155, -.915), (.155, -.865), (.13, -.835), (0, -.83)], 'altin', 28)
    kure(.115, 'altin', (0, 0, -1.0), 20, (1, 1, .72))
    halka_yol = [Vector((.095 * math.cos(a), 0, -1.13 + .095 * math.sin(a))) for a in np.linspace(0, 2 * math.pi, 28, endpoint=False)]
    supur(halka_yol, .024, .024, 'celik', m=8, kapali=True, aci=70)


# ───── Ateş ─────

def ates():
    def dil(yol, mat, z0, z1, n=22, m=16, yassi=.8):
        q = egri(yol, n)
        r = np.maximum(q[:, 3], .002)
        supur(q, r, r * yassi, mat, sec=kesit(m, 1.75), aci=75, uv=lambda c: (c.z - z0) / (z1 - z0))

    # Dış alev: ortak bir gövdeden kıvrılarak çıkan diller.
    A = (-.60, 1.0)
    dil([(0, 0, -.62, .30), (.0, 0, -.40, .50), (-.04, 0, -.10, .53), (-.05, 0, .20, .40), (.05, 0, .50, .255), (.14, 0, .76, .125), (.10, 0, 1.02, .0)], 'alev', *A, 28, 22)
    dil([(-.22, -.02, -.55, .22), (-.44, -.02, -.28, .245), (-.56, -.02, .02, .185), (-.52, -.02, .27, .105), (-.60, -.02, .50, .0)], 'alev', *A)
    dil([(.22, -.02, -.55, .22), (.44, -.02, -.30, .25), (.55, -.02, .0, .20), (.49, -.02, .27, .125), (.57, -.02, .46, .062), (.54, -.02, .62, .0)], 'alev', *A)
    dil([(-.10, -.22, -.52, .20), (-.24, -.30, -.22, .20), (-.27, -.29, .10, .135), (-.17, -.24, .36, .070), (-.24, -.22, .56, .0)], 'alev', *A)
    dil([(.10, .22, -.52, .22), (.22, .30, -.18, .22), (.25, .28, .18, .15), (.14, .22, .50, .075), (.21, .20, .72, .0)], 'alev', *A)
    dil([(-.10, .24, -.52, .22), (-.24, .30, -.20, .20), (-.26, .28, .10, .13), (-.33, .22, .34, .0)], 'alev', *A)
    # İç alev: önde ve arkada, dıştakinin içinden parlayan açık diller.
    for s in (-1, 1):
        B = (-.62, .42)
        dil([(0, s * .18, -.60, .24), (0, s * .245, -.36, .315), (.02 * s, s * .28, -.10, .235), (-.03 * s, s * .27, .16, .12), (.04 * s, s * .24, .42, .0)], 'alev_ic', *B)
        dil([(.20 * s, s * .24, -.52, .13), (.31 * s, s * .28, -.30, .135), (.34 * s, s * .27, -.08, .075), (.29 * s, s * .24, .14, .0)], 'alev_ic', *B, 14, 12)

    # Mangal: dövme çanak, rünlü kuşak, ayaklar.
    torna([(0, -.90), (.16, -.90), (.34, -.84), (.47, -.72), (.53, -.58), (.50, -.56), (.44, -.68), (.30, -.76), (0, -.80)], 'celik_koyu', 40)
    torna([(.50, -.60), (.555, -.605), (.585, -.58), (.585, -.535), (.555, -.51), (.50, -.515)], 'altin', 48)
    torna([(.30, -.875), (.355, -.865), (.36, -.835), (.33, -.82)], 'altin', 40)
    for i in range(12):
        a = i * math.pi / 6 + math.pi / 12
        d = Vector((math.cos(a), math.sin(a), 0))
        kure(.030, 'altin', d * .475 + Vector((0, 0, -.70)), 8)
    for i in range(3):
        a = math.radians(-90 + 120 * i + 60)
        d = Vector((math.cos(a), math.sin(a), 0))
        yol = egri([(*(d * .30 + Vector((0, 0, -.82))), .045), (*(d * .42 + Vector((0, 0, -.90))), .045), (*(d * .40 + Vector((0, 0, -1.02))), .036),
                    (*(d * .48 + Vector((0, 0, -1.09))), .042), (*(d * .55 + Vector((0, 0, -1.06))), .020)], 12)
        supur(yol, yol[:, 3], yol[:, 3], 'altin', m=8, on=d.cross(Vector((0, 0, 1))), aci=60)


# ───── Mimir'in kuyusu ─────

def tas_blok(a0, a1, r0, r1, z0, z1, mat, rng, pah=.022, oyn=.012, n=4):
    """Halkanın bir dilimi; köşeleri hafif oynatılmış, kenarı kırık taş."""
    bm = bmesh.new()
    r = []
    dr, dz = rng.uniform(-oyn, oyn), rng.uniform(-oyn, oyn) * .5
    for a in np.linspace(a0, a1, n):
        c, s = math.cos(a), math.sin(a)
        r.append([Vector(((R + dr) * c, (R + dr) * s, z + dz)) for R, z in ((r0, z0), (r1, z0), (r1, z1), (r0, z1))])
    halkalar(bm, r)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    k = [e for e in bm.edges if len(e.link_faces) == 2 and e.calc_face_angle() > .5]
    bmesh.ops.bevel(bm, geom=k, offset=pah, segments=2, affect='EDGES', profile=.6)
    for v in bm.verts:
        v.co += Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-1, 1))) * .0045
    bitir(bm, mat, 50)


def kuyu():
    rng = random.Random(3)
    # Üç sıra örme taş, üstte rünlü bilezik taşları.
    for sira, (z0, z1, r1, k) in enumerate([(-.62, -.36, .92, 11), (-.345, -.10, .86, 11), (-.085, .15, .82, 11)]):
        kay = sira * math.pi / k + .1
        a = [i * 2 * math.pi / k + kay + rng.uniform(-.05, .05) for i in range(k)]
        a.append(a[0] + 2 * math.pi)
        for i in range(k):
            tas_blok(a[i] + .016, a[i + 1] - .016, .60, r1, z0, z1, rng.choice(['tas', 'tas', 'tas_acik', 'tas_orta']), rng)
    torna([(.605, -.60), (.80, -.60), (.77, .16), (.93, .19), (.93, .37), (.605, .37)], 'tas_koyu', 40)
    k = 8
    harf = 'MIMIRODN'
    for i in range(k):
        a0, a1 = i * 2 * math.pi / k - math.pi / 2 - math.pi / k, (i + 1) * 2 * math.pi / k - math.pi / 2 - math.pi / k
        tas_blok(a0 + .014, a1 - .014, .585, .97, .16, .40, 'tas_acik', rng, .03, .005, 7)
        a = (a0 + a1) / 2
        d = Vector((math.cos(a), math.sin(a), 0))
        run(harf[i], .165, .017, 'isik', bak(d * .972 + Vector((0, 0, .28)), d), .014)

    # Su: ortadan yükselen kabarma ve halkalar.
    def su_z(R):
        return .25 + .07 * math.exp(-(R / .17) ** 2) + .018 * math.cos(R * 30) * math.exp(-R * 2.2) * (R > .02)
    pr = [(R, su_z(R)) for R in np.linspace(0, .60, 26)]
    torna(pr + [(.60, .10), (0, .10)], 'su', 48, aci=60, uv=lambda c: math.hypot(c.x, c.y) / .60)
    # Bilgelik damlası
    dam = [(0, .50), (.055, .515), (.105, .56), (.125, .62), (.110, .69), (.075, .76), (.040, .83), (.014, .90), (0, .95)]
    q = egri([(a, b) for a, b in dam], 20)
    torna([(max(0, a), b) for a, b in q], 'su', 24, aci=80, uv=lambda c: (c.z - .50) / .62, kapali=False)
    for a, R, z, r in ((.6, .26, .44, .034), (2.5, .22, .52, .026), (4.3, .28, .40, .030)):
        kure(r, 'su', (R * math.cos(a), R * math.sin(a), z), 10, uv=lambda c: .3)

    # Yggdrasil'in kökleri kuyuyu sarar.
    for a, b, s in ((-152, 42, 1), (-28, -34, .85), (75, 40, 1), (165, -30, .9)):
        nok = []
        for f, R, z, r in ((0, 1.16, -.60, .030), (.10, 1.03, -.56, .075), (.30, .975, -.30, .080), (.55, .93, .02, .068),
                           (.78, 1.03, .27, .056), (.92, .88, .45, .046), (1.0, .70, .43, .032), (1.05, .60, .33, .006)):
            w = math.radians(a + b * f)
            nok.append((R * math.cos(w), R * math.sin(w), z, r * s))
        q = egri(nok, 30)
        orta = math.radians(a + b * .5)
        yon = Vector((math.cos(orta), math.sin(orta), .25))
        supur(q, q[:, 3] * (1 + .10 * np.sin(np.arange(30) * 1.7)), q[:, 3], 'kok', m=9, on=yon, aci=60)
        for f0, yan in ((8, 1), (15, -1)):      # yan kökçükler
            c = Vector(q[f0][:3])
            w = math.atan2(c.y, c.x)
            nk = []
            for g, dz, r in ((0, 0, .042), (.12, .08, .034), (.24, .10, .024), (.36, .03, .005)):
                R = math.hypot(c.x, c.y) - .02 * g
                nk.append((R * math.cos(w + yan * g), R * math.sin(w + yan * g), c.z + dz * yan, r))
            e = egri(nk, 10)
            supur(e, e[:, 3], e[:, 3], 'kok', m=7, on=yon, aci=60)
