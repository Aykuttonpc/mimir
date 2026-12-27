"""Hikâyenin kişileri: yontulmuş ahşap ve taş heykeller. Baş ve kollar ayrı parçadır ki sahnede oynasın."""
import math

import numpy as np

import ortak
import yazim
from uret import karis, puruz
from yontu import ag, bir, boru, dondur, elips, gizli_sil, kapsul, kes, kure, kutu, oluk, v

# Kişi başına renkler: pelerin, gömlek, ten, saç, süs.
TEN, ALTIN = (.50, .37, .28), (.80, .50, .16)


def yuz(P, kapali=False, sakal=2.4, biyik=1.0, sac='uzun', tac=False, genc=0.0, tasma=0.0):
    """Baş, yarım boyu 1 birim olan kendi uzayında; -Y öne bakar. Ad -> alan sözlüğü döner."""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]
    ax = np.abs(x)
    M = np.stack([ax, y, z], -1)  # sağ ve sol yarı eş
    ten = bir(elips(M, (0, .10, .20), (.72, .86, .82)), elips(M, (0, -.12, -.42), (.50, .60, .52)), k=.25)
    ten = bir(ten, kapsul(M, (.08, -.74, .27), (.46, -.58, .28), .13, .11), k=.10)
    ten = bir(ten, elips(M, (.42, -.50, -.14), (.20, .20, .15)), k=.16)
    ten = kes(ten, elips(M, (.29, -.86, .07), (.20, .17, .12)), k=.09)
    ten = bir(ten, kapsul(M, (0, -.76, .20), (0, -1.05, -.20), .075, .115), k=.07)
    ten = bir(ten, kure(M, (.10, -.90, -.22), .085), k=.05)
    ten = bir(ten, elips(M, (.74, .10, .02), (.09, .17, .24)), k=.05)
    ten = bir(ten, elips(M, (0, -.72, -.52), (.20, .12, .055)), k=.05)
    kapak = kure(M, (.29, -.60, .055), .185)
    if kapali:
        # Kapalı gözde iki kapağın buluştuğu yay okunur; uyku gibi, dingin.
        ten = bir(ten, kapak, k=.03)
        ten = kes(ten, boru(M, [(.12, -.685, .03, .030), (.29, -.785, -.035, .046), (.45, -.675, .02, .030)], 8), k=.02)
    else:
        ten = bir(ten, np.maximum(kapak, .075 - (z - .055 + (y + .60) * .15)), np.maximum(kapak, (z - .055) + .085), k=.03)
        ten = bir(ten, np.maximum(kapak + .03, -.5 - y), k=.02)
    if genc < 1:
        for h in (.52, .64):
            ten = ten + (1 - genc) * .018 * np.exp(-((z - h - .04 * np.cos(ax * 5)) * 22) ** 2) * (y < 0)
    ten = bir(ten, kapsul(M, (0, .10, -.5), (0, .22, -1.35), .42, .46), k=.12)
    son = {'ten': ten}
    kas = boru(M, [(.10, -.90, .27, .05), (.28, -.90, .36, .075), (.50, -.70, .30, .045)], 8)
    kil = kas + oluk((ax * 1.5 + z) * 22, .015)
    tel = x * 11 + 1.1 * np.sin(z * 2.6 + .6) + .5 * np.sin(z * 6 + x * 3)
    if sakal:
        uc = -.55 - sakal
        govde = boru(P * v(1, 1.25, 1), [(0, -.62 * 1.25, -.62, .50), (0, (-.80 - .12 * tasma) * 1.25, -1.05, .52), (.03, (-.84 - .62 * tasma) * 1.25, -.62 - sakal * .55, .40), (-.02, (-.70 - .84 * tasma) * 1.25, uc, .13)], 16)
        yan = boru(M, [(.66, -.10, .05, .10), (.62, -.24, -.30, .20), (.40, -.50, -.72, .30)], 10)
        kil = bir(kil, bir(govde, yan, k=.18) + oluk(tel, .085), k=.02)
        kil = kes(kil, elips(M, (0, -.98, -.52), (.17, .22, .065)), k=.05)
    if biyik:
        b = boru(M, [(.03, -.98, -.35, .09), (.24, -.98, -.44, .125), (.46, -.84, -.72, .10), (.50, -.80, -1.02 * biyik, .03)], 12)
        kil = bir(kil, b + oluk((ax * 1.2 - z * .8) * 13, .03), k=.03)
    if sac:
        L = {'uzun': 1.9, 'kisa': .9}[sac]
        a = np.arctan2(x, y - .05)  # sıfır arkada
        kep = bir(elips(M, (0, .20, .30), (.84, .92, .86)), boru(M, [(.62, .10, .2, .30), (.70, .22, -.5, .30), (.58, .30, -L, .20)], 10),
                  elips(M, (0, .48, -.45 * L), (.62, .42, .75 * L)), k=.2)
        kep = np.maximum(kep, .10 - (y + .60 + np.maximum(0, .62 - z) * .95 - np.maximum(0, -z) * .35))
        kil = bir(kil, kep + oluk(a * 13 + 1.2 * np.sin(z * 2.4) + np.sin(z * 5 + a * 2) * .5, .075), k=.02)
    son['sac'] = kil
    if tac:
        r = np.sqrt((x / .90) ** 2 + ((y - .14) / 1.02) ** 2)
        son['sus'] = np.maximum(np.abs(r - 1.0) * .9 - .055, np.abs(z - .60 - .10 * y) - .075 - .06 * np.exp(-(ax * 4) ** 2) * (y < 0))
    son['goz'] = kure(M, (.29, -.60, .055), .162)
    return son


def sapka(P, egik=.22):
    """Gezginin geniş kenarlı şapkası; önü alçalır, tepesi arkaya yıkılır."""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]
    r, a = np.sqrt(x * x + (y - .05) ** 2 * .92), np.arctan2(x, -y)
    sarkma = .70 + egik * y * .55 - .16 * r * r * .5 + .07 * np.sin(a * 3 + .8) * r - .05 * np.cos(a * 2) * r
    kenar = np.maximum(np.abs(z - sarkma) * .85 - .055, (r - 1.72 - .06 * np.sin(a * 5)) * .8)
    kenar = np.maximum(kenar, .62 - r)
    tepe = boru(P, [(0, .10, .60, .90), (0, .14, .92, .80), (.03, .28, 1.20, .56), (.06, .52, 1.36, .30)], 12)
    tepe = np.maximum(tepe, sarkma - .05 - z) + .02 * np.sin(z * 9 + a * 2)
    serit = np.maximum(np.abs(tepe) - .035, np.abs(z - sarkma - .17) - .07)
    return bir(kenar, tepe, serit, k=.06)


def kurk(P, one=0.0, genc=1.0):
    """Omuzları örten kürk yaka; kolun gövdeye bağlandığı yer bunun altında kalır."""
    x, y, z = P[..., 0], P[..., 1] + one * .92, P[..., 2]
    a = np.arctan2(x, -y)
    d = elips(np.stack([x, y - .012, z], -1), (0, 0, 1.335), (.318 * genc, .222, .185))
    d = np.maximum(d, 1.255 - z - .035 * np.cos(a) ** 2 + .022 * np.sin(a * 17) * np.sin(a * 5 + 1))
    d = np.maximum(d, -elips(np.stack([x, y, z], -1), (0, .0, 1.24), (.262, .165, .165)))
    r = np.sqrt((x / .32) ** 2 + (y / .22) ** 2)
    return d + .013 * np.sin(a * 23 + 5 * np.sin(r * 9)) * np.sin(r * 21 + 2 * np.sin(a * 7))


def pelerin(P, h=1.46, genis=.40, derin=.33, acik=.55, kat=9, tohum=0.0, one=0.0):
    """Omuzdan yere inen kıvrımlı kumaş; önü `acik` kadar aralıktır. `one` gövdeyi öne eğer."""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]
    t = np.clip(1 - z / h, 0, 1)
    x = x - .03 * np.sin(t * 3 + tohum) * t
    y = y + one * np.clip(z / h, 0, 1.2) ** 1.5 - .06 * t * t
    rx = np.interp(t, [0, .04, .14, .35, .7, .93, 1], [.10, .19, .255, .275, .325, genis * .98, genis])
    ry = np.interp(t, [0, .04, .14, .35, .7, .93, 1], [.09, .125, .165, .20, .255, derin * .98, derin])
    a = np.arctan2(x / rx, -y / ry)
    q = np.sqrt((x / rx) ** 2 + (y / ry) ** 2)
    f = kat * a + 1.4 * np.sin(t * 2.2 + tohum) + .9 * np.sin(2 * a + tohum)
    kivrim = (.105 * np.clip((t - .10) * 1.5, 0, 1)) * (1 - 2 * np.abs(np.sin(f * .5)) ** .8 + .25 * np.sin(f * 2 + 1))
    ara = acik * np.interp(t, [0, .06, .25, 1], [0, .45, .8, 1])
    ic = np.clip((ara - np.abs(a)) / .10, 0, 1)
    ic = ic * ic * (3 - 2 * ic) * np.clip((t - .03) * 12, 0, 1)
    d = (q - 1 - kivrim * (1 - ic) + .30 * ic) * np.minimum(rx, ry) * .72
    kenar = np.exp(-((np.abs(a) - ara - .10) / .09) ** 2) * np.clip((t - .05) * 8, 0, 1)
    d = d - .014 * kenar
    return np.maximum(d, np.maximum(-z, z - h - .02)), a, t, ara


def etek(P, one=0.0, tohum=0.0):
    """Pelerinin altındaki gömlek ve etek."""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]
    y = y + one * np.clip(z / 1.46, 0, 1.2) ** 1.5
    t = np.clip(1 - z / 1.44, 0, 1)
    rx, ry = np.interp(t, [0, .1, .3, .42, .7, 1], [.12, .20, .195, .18, .235, .28]), np.interp(t, [0, .1, .3, .42, .7, 1], [.10, .145, .15, .14, .195, .25])
    a = np.arctan2(x, -y)
    k = .05 * np.clip((t - .42) * 3, 0, 1) * np.sin(a * 13 + tohum + np.sin(t * 4))
    d = (np.sqrt((x / rx) ** 2 + (y / ry) ** 2) - 1 - k) * np.minimum(rx, ry) * .8
    return np.maximum(d, np.maximum(.02 - z, z - 1.44))


def el(P, c, yon, r=.045, avuc=0.0):
    """Kavrayan ya da açık duran el; parmaklar yan yana dört boru."""
    son = elips(P, c, (r * .92, r * 1.05, r * 1.1))
    s = 1 if yon == 'sag' else -1
    for i in range(4):
        u = (i - 1.5) * r * .46
        if avuc:
            n = [(c[0] + u, c[1] - r * .6, c[2], r * .27), (c[0] + u * 1.15, c[1] - r * 1.7, c[2] - r * .05, r * .25), (c[0] + u * 1.2, c[1] - r * 2.5, c[2] + r * .28, r * .19)]
        else:
            n = [(c[0] + s * r * .55, c[1] - r * .75, c[2] + u, r * .27), (c[0] - s * r * .25, c[1] - r * 1.45, c[2] + u, r * .27), (c[0] - s * r * .85, c[1] - r * .80, c[2] + u, r * .24)]
        son = bir(son, boru(P, n, 6), k=.008)
    b = [(c[0] - s * r * .5, c[1] - r * .2, c[2] + r * .6, r * .30), (c[0] - s * r * (1.3 if avuc else .9), c[1] - r * (1.0 if avuc else .9), c[2] + r * .9, r * .24)]
    return bir(son, boru(P, b, 4), k=.01)


def kol(P, omuz, dirsek, bilek, yon, avuc=0.0, r=.045):
    """Bol yenli kol: kumaş ayrı, el ayrı alan."""
    kumas = bir(kapsul(P, omuz, dirsek, .085, .068), kapsul(P, dirsek, bilek, .066, .082), k=.05)
    d = (np.asarray(bilek) - np.asarray(dirsek))
    u = P @ v(*(d / np.linalg.norm(d)))
    kumas = kumas + .008 * np.sin(u * 60 + 3 * np.sin(P[..., 0] * 20))
    b = np.asarray(bilek) + d / np.linalg.norm(d) * .035
    agiz = kapsul(P, bilek, b + d / np.linalg.norm(d) * .05, .062, .066)
    kumas = kes(kumas, agiz, k=.012)
    e = b + d / np.linalg.norm(d) * .045
    return kumas, bir(kapsul(P, bilek, e, .032, .034), el(P, e, yon, r, avuc), k=.02), e


BAS = .148  # baş yarım boyu


def renkci(renkler, desen=None):
    def f(o):
        ton = np.array(renkler[o.name.split('.')[0]])

        def g(p, n, golge):
            c = karis(ton * .80, ton * 1.18, .5 + .5 * puruz(p, 9))
            if desen and o.name.startswith('pelerin'):
                c = desen(p, c)
            return c * (.13 + .87 * golge)[:, None]
        return g
    return f


def kisi(ad, yaz, klasor, bas=None, bas_poz=(0, 0, 1.63), one=0.0, pel=None, renkler=None, kollar=None, ek=None, ucgen=(4600, 1300, 4600, 3000), kusak=True, tohum=0.0, yaka=1.0):
    """Bir kişiyi eklemlerine ayrılmış düğümler hâlinde yazar."""
    bas, pel, kollar, ek = bas or {}, pel or {}, kollar or {}, ek or {}
    R = {'pelerin': (.10, .15, .22), 'gomlek': (.26, .20, .15), 'ten': TEN, 'sac': (.52, .52, .50), 'sus': ALTIN, 'sapka': (.13, .15, .19), 'goz': (1, 1, 1), 'kumas': (.20, .16, .13), 'kurk': (.30, .24, .18), **(renkler or {})}
    c = v(bas_poz[0], bas_poz[1] - one, bas_poz[2])
    dug, eksen = {}, {}

    # Gövde
    fp = lambda P: pelerin(P, one=one, tohum=tohum, **pel)[0]
    fe = lambda P: etek(P, one, tohum)
    kutu_ = ((-.55, -.55, -.03), (.55, .52, 1.56))
    govde = []
    if pel is not None:
        govde.append(ag(fp, *kutu_, .0115, ucgen[0], 'pelerin'))
    govde.append(ag(fe, *kutu_, .0125, ucgen[1], 'gomlek'))
    if kusak:
        # Toka ve kemer; siluetin ortasında gözün tutunduğu tek parlak yer.
        def fk(P):
            Q = P + v(0, one * .55, 0)
            r = np.sqrt((Q[..., 0] / .205) ** 2 + (Q[..., 1] / .165) ** 2)
            kemer = np.maximum(np.abs(r - 1) * .17 - .010, np.abs(Q[..., 2] - .86) - .026)
            toka = np.maximum(np.abs(kure(Q, (0, -.172, .86), .036)) - .009, np.abs(Q[..., 1] + .17) - .016)
            return np.minimum(kemer, toka)
        govde.append(ag(fk, (-.25, -.42, .80), (.25, .22, .92), .0065, 700, 'sus'))
    gizli_sil(govde[0], [fe]); gizli_sil(govde[1], [fp])
    if yaka:
        fy = lambda P: kurk(P, one, yaka)
        govde.append(ag(fy, (-.40, -.40 - one, 1.10), (.40, .32, 1.56), .0085, ucgen[3], 'kurk', yumusat=0))
        for s in (-1, 1):
            # Yakayı tutan iki toka ve aralarındaki zincir.
            broş = lambda P: np.minimum(np.maximum(np.abs(np.hypot(P[..., 0] - s * .115, P[..., 2] - 1.300) - .030) - .008, np.abs(P[..., 1] + .222 + one) - .012), kure(P, (s * .115, -.222 - one, 1.300), .013))
            govde.append(ag(broş, (s * .115 - .05, -.26 - one, 1.25), (s * .115 + .05, -.14 - one, 1.35), .0042, 420, 'sus'))

    # Baş
    sap = bas.pop('sapka', False)
    yer = lambda P: (P - c) / BAS
    alan = lambda ad: (lambda P: yuz(yer(P), **bas)[ad] * BAS)
    adlar = [k for k in yuz(np.zeros((1, 3), 'f4'), **bas) if k != 'goz']
    bas_p, k2 = [], ((c[0] - .20, c[1] - .32, c[2] - BAS * (1.2 + bas.get('sakal', 2.4))), (c[0] + .20, c[1] + .24, c[2] + .20))
    for a in adlar:
        bas_p.append(ag(alan(a), *k2, 0.0055, {'ten': ucgen[2] * .42, 'sac': ucgen[2], 'sus': 700}[a], a))
    if sap:
        bas_p.append(ag(lambda P: sapka(yer(P)) * BAS, (c[0] - .29, c[1] - .29, c[2] - .02), (c[0] + .29, c[1] + .30, c[2] + .31), .0085, 2000, 'sapka'))
    hep = {a: alan(a) for a in adlar}
    if sap:
        basik = lambda P: np.where(P[..., 2] > c[2] + BAS * (.62 - .25 * (P[..., 1] - c[1]) / BAS), -1.0, 1.0)
    for o in bas_p:
        a = o.name.split('.')[0]
        gizli_sil(o, [f for b, f in hep.items() if b != a] + ([basik] if sap and a != 'sapka' else []))
    gozler = []
    if not bas.get('kapali'):
        for s, ad2 in ((-1, 'goz-sag'), (1, 'goz-sol')):
            ortak.kure(BAS * .166, ad2, tuple(c + v(s * .29, -.60, .055) * BAS), 14)
            gozler.append(ortak.parcalar[-1])

    # Kollar
    uzuv = {}
    for yon, k in kollar.items():
        k = dict(k)
        o, d, b = (tuple(np.asarray(k[n]) - v(0, one if n == 'omuz' else one * .8, 0)) for n in ('omuz', 'dirsek', 'bilek'))
        tut = kol(np.zeros((1, 3), 'f4'), o, d, b, yon, k.get('avuc', 0))[2]
        uc = np.array([o, d, b, tut])
        kk = (tuple(uc.min(0) - .15), tuple(uc.max(0) + .15))
        l = [ag(lambda P: kol(P, o, d, b, yon, k.get('avuc', 0))[0], *kk, .0085, ucgen[1], 'kumas'),
             ag(lambda P: kol(P, o, d, b, yon, k.get('avuc', 0))[1], *kk, .0048, ucgen[1], 'ten')]
        uzuv[yon] = l
        eksen[f'kol-{yon}'] = o
        eksen[f'el-{yon}'] = tuple(tut)
    tum = govde + bas_p + [o for l in uzuv.values() for o in l]
    # Kol ve baş oynayınca gölgesi yerinde kalmasın diye her eklem yalnızca kendini ve gövdeyi görür.
    yazim.golge(govde + bas_p, .55, 40)
    for l in uzuv.values():
        yazim.golge(l, .25, 32)
    ren = renkci(R, ek.get('desen'))
    top = lambda l: yazim.birlestir([yazim.ag(o, ren(o)) for o in l])
    dug['govde'] = top(govde)
    dug['bas'] = top(bas_p)
    eksen['bas'] = (0, .02 - one, 1.47)
    for o in gozler:
        dug[o.name.split('.')[0]] = yazim.ag(o, lambda p, n, g: np.ones((len(p), 3)))
    for yon, l in uzuv.items():
        dug[f'kol-{yon}'] = top(l)
    ortak.parcalar.clear()
    if ek.get('dugum'):
        dug.update(ek['dugum'](eksen))
    yaz(klasor, ad, dug, eksen)
