"""Ödül modellerinin ortak araçları: ağ kurma, malzeme, ışık, çizim ve GLB yazımı."""
import json
import math
import struct

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

ON = Vector((0, -1, 0))  # Blender'da izleyiciye bakan yön; GLB'de +Z olur.

# ad: (renk, metallik, pürüz, ışıma rengi, ışıma gücü)
MALZEME = {
    'altin': ((1.0, 0.60, 0.16), 1, 0.24, None, 0),
    'altin_koyu': ((0.50, 0.25, 0.055), 1, 0.42, None, 0),
    'gumus': ((0.80, 0.84, 0.90), 1, 0.24, None, 0),
    'celik': ((0.30, 0.35, 0.44), 1, 0.34, None, 0),
    'celik_koyu': ((0.085, 0.10, 0.14), 0.9, 0.36, None, 0),
    'bronz': ((0.86, 0.43, 0.17), 1, 0.27, None, 0),
    'bronz_koyu': ((0.17, 0.070, 0.028), 1, 0.42, None, 0),
    'mine': ((0.012, 0.035, 0.085), 0.2, 0.10, None, 0),
    'siyah': ((0.006, 0.007, 0.010), 0.0, 0.08, None, 0),
    'deri': ((0.20, 0.070, 0.028), 0, 0.58, None, 0),
    'ahsap': ((0.36, 0.155, 0.050), 0, 0.48, None, 0),
    'ahsap_koyu': ((0.17, 0.065, 0.022), 0, 0.55, None, 0),
    'yelken': ((0.90, 0.80, 0.62), 0, 0.75, None, 0),
    'kirmizi': ((0.60, 0.030, 0.022), 0, 0.50, None, 0),
    'mavi': ((0.02, 0.17, 0.28), 0.1, 0.40, None, 0),
    'cik': ((0.52, 0.59, 0.70), 1, 0.33, None, 0),
    'cik_koyu': ((0.27, 0.32, 0.41), 1, 0.34, None, 0),
    'gaga': ((0.095, 0.11, 0.15), 0.9, 0.30, None, 0),
    'parilti': ((1, 1, 1), 0, 0.2, (1, 1, 1), 1.0),
    'tas': ((0.20, 0.235, 0.28), 0, 0.80, None, 0),
    'tas_orta': ((0.145, 0.175, 0.215), 0, 0.82, None, 0),
    'tas_acik': ((0.33, 0.37, 0.42), 0, 0.74, None, 0),
    'tas_koyu': ((0.10, 0.12, 0.15), 0, 0.88, None, 0),
    'kok': ((0.25, 0.115, 0.045), 0, 0.66, None, 0),
    'isik': ((0.02, 0.30, 0.42), 0, 0.2, (0.06, 0.78, 1.0), 1.6),
}
# Renk geçişleri GLB'nin içine gömülen dar şeritlerdir: ad: (duraklar, metallik, pürüz, ışıma gücü, taban rengi)
# Işıyanlarda şerit yalnızca ışımadadır; taban koyu kalmazsa ışık altında renk beyaza kaçar.
GECIS = {
    'iris': ([(0, (.55, 1, 1)), (.30, (.06, .72, 1)), (.72, (0, .22, .70)), (1, (0, .04, .20))], 0, .10, 1.0, (.01, .10, .20)),
    'su': ([(0, (.62, 1, 1)), (.28, (.07, .78, .95)), (.75, (0, .34, .58)), (1, (0, .12, .28))], 0, .08, .95, (.01, .12, .18)),
    'boynuz': ([(0, (.84, .62, .36)), (.35, (.70, .40, .16)), (.62, (.36, .14, .040)), (1, (.06, .022, .012))], 0, .28, 0, None),
    'alev': ([(0, (1, .62, .07)), (.25, (1, .36, .02)), (.58, (.92, .10, .008)), (1, (.55, .015, .010))], 0, .45, 1.0, (.16, .012, .002)),
    'alev_ic': ([(0, (1, .95, .55)), (.45, (1, .78, .14)), (1, (1, .40, .02))], 0, .45, 1.0, (.20, .07, .005)),
}

parcalar = []


def temizle():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    parcalar.clear()


def malzeme(ad):
    if ad in bpy.data.materials:
        return bpy.data.materials[ad]
    m = bpy.data.materials.new(ad)
    m.use_nodes = True
    d, b = m.node_tree, m.node_tree.nodes['Principled BSDF']
    if ad in GECIS:
        durak, metal, puruz, guc, taban = GECIS[ad]
        t = np.linspace(0, 1, 64)
        yer = [x for x, _ in durak]
        rgb = np.stack([np.interp(t, yer, [c[k] for _, c in durak]) for k in range(3)], 1)
        srgb = np.where(rgb <= .0031308, rgb * 12.92, 1.055 * np.maximum(rgb, 1e-6) ** (1 / 2.4) - .055)
        img = bpy.data.images.new(ad, 2, 64)
        img.pixels = np.concatenate([np.repeat(srgb, 2, 0), np.ones((128, 1))], 1).ravel().tolist()
        img.pack()
        n = d.nodes.new('ShaderNodeTexImage')
        n.image, n.extension = img, 'EXTEND'
        d.links.new(n.outputs[0], b.inputs['Emission Color' if guc else 'Base Color'])
        if guc:
            b.inputs['Base Color'].default_value = (*taban, 1)
        b.inputs['Emission Strength'].default_value = guc
    else:
        renk, metal, puruz, isima, guc = MALZEME[ad]
        b.inputs['Base Color'].default_value = (*renk, 1)
        if isima:
            b.inputs['Emission Color'].default_value = (*isima, 1)
        b.inputs['Emission Strength'].default_value = guc
    b.inputs['Metallic'].default_value = metal
    b.inputs['Roughness'].default_value = puruz
    return m


def bitir(bm, mat, aci=38, uv=None, donusum=None):
    """bmesh'i nesneye çevirir; uv, köşe konumundan geçiş şeridindeki yeri veren işlevdir."""
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if uv:
        kat = bm.loops.layers.uv.new('UVMap')
        for f in bm.faces:
            for l in f.loops:
                l[kat].uv = (.5, min(1, max(0, uv(l.vert.co))))
    if donusum:
        bm.transform(donusum)
        if donusum.determinant() < 0:
            bmesh.ops.reverse_faces(bm, faces=bm.faces)
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4])
    me = bpy.data.meshes.new(mat)
    bm.to_mesh(me)
    bm.free()
    me.shade_smooth()
    me.set_sharp_from_angle(angle=math.radians(aci))
    me.materials.append(malzeme(mat))
    o = bpy.data.objects.new(mat, me)
    bpy.context.scene.collection.objects.link(o)
    parcalar.append(o)
    return o


def halkalar(bm, r, kapali=False, uclar=True):
    """Ardışık halkaları yüzeyle bağlar."""
    v = [[bm.verts.new(p) for p in h] for h in r]
    n, m = len(v), len(v[0])
    for i in range(n if kapali else n - 1):
        a, b = v[i], v[(i + 1) % n]
        for j in range(m):
            bm.faces.new((a[j], a[(j + 1) % m], b[(j + 1) % m], b[j]))
    if uclar and not kapali:
        bm.faces.new(v[0])
        bm.faces.new(v[-1][::-1])
    return v


def egri(noktalar, n, kapali=False):
    """Catmull-Rom; satırdaki fazladan sütunlar (yarıçap vb.) birlikte yumuşatılır."""
    p = np.array(noktalar, float)
    k = len(p)

    def al(j):
        if kapali:
            return p[j % k]
        return 2 * p[0] - p[1] if j < 0 else 2 * p[-1] - p[-2] if j >= k else p[j]

    cik = []
    for u in np.linspace(0, k if kapali else k - 1, n, endpoint=not kapali):
        i = min(int(u), k - 1 if kapali else k - 2)
        f = u - i
        a, b, c, d = al(i - 1), al(i), al(i + 1), al(i + 2)
        cik.append(.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f * f + (3 * b - a - 3 * c + d) * f ** 3))
    return np.array(cik)


def kesit(m, us=2.0, don=0.0):
    a = np.linspace(0, 2 * math.pi, m, endpoint=False) + don
    c, s = np.cos(a), np.sin(a)
    return np.stack([np.sign(c) * abs(c) ** (2 / us), np.sign(s) * abs(s) ** (2 / us)], 1)


def supur(yol, ra, rb, mat, m=12, on=ON, kapali=False, sec=None, aci=38, uv=None, boy_uv=False, donusum=None):
    """Kesiti yol boyunca süpürür. ra yol düzleminde, rb `on` yönünde yarıçaptır."""
    P = [Vector(p[:3]) for p in yol]
    n = len(P)
    ra = np.broadcast_to(ra, n)
    rb = np.broadcast_to(rb, n)
    sec = kesit(m) if sec is None else np.array(sec)
    r = []
    for i, p in enumerate(P):
        a = P[(i - 1) % n] if kapali or i else P[0]
        b = P[(i + 1) % n] if kapali or i < n - 1 else P[-1]
        t = (b - a).normalized()
        y = t.cross(Vector(on)).normalized()
        o = y.cross(t).normalized()
        r.append([p + y * float(ra[i]) * float(s[0]) + o * float(rb[i]) * float(s[1]) for s in sec])
    if boy_uv:
        orta = [sum(h, Vector()) / len(h) for h in r]

        def uv(c):
            return min(range(n), key=lambda i: (orta[i] - c).length_squared) / (n - 1)
    bm = bmesh.new()
    halkalar(bm, r, kapali)
    return bitir(bm, mat, aci, uv, donusum)


def torna(profil, mat, m=48, aci=38, uv=None, donusum=None, kapali=True):
    """(yarıçap, z) profilini Z ekseninde döndürür."""
    bm = bmesh.new()
    v = [[bm.verts.new((max(R, 1e-6) * math.cos(a), max(R, 1e-6) * math.sin(a), z)) for R, z in profil]
         for a in np.linspace(0, 2 * math.pi, m, endpoint=False)]
    k = len(profil)
    for i in range(m):
        a, b = v[i], v[(i + 1) % m]
        for j in range(k if kapali else k - 1):
            bm.faces.new((a[j], a[(j + 1) % k], b[(j + 1) % k], b[j]))
    return bitir(bm, mat, aci, uv, donusum)


def levha(dis, kalin, pah, mat, y=0.0, donusum=None, aci=38, uv=None):
    """XZ düzlemindeki kapalı çizgiden kenarı pahlı levha; ön yüzü y'dedir."""
    p = np.array(dis, float)
    if np.sum(p[:, 0] * np.roll(p[:, 1], -1) - np.roll(p[:, 0], -1) * p[:, 1]) < 0:
        p = p[::-1]
    e = np.roll(p, -1, 0) - p
    e /= np.linalg.norm(e, axis=1)[:, None]
    nrm = np.stack([-e[:, 1], e[:, 0]], 1)
    ort = nrm + np.roll(nrm, 1, 0)
    ort /= np.maximum(np.sum(ort * nrm, 1), .35)[:, None]
    ic = p + ort * pah
    r = [[Vector((a, Y, b)) for a, b in q] for q, Y in
         ((ic, y), (p, y + pah), (p, y + kalin - pah), (ic, y + kalin))]
    bm = bmesh.new()
    halkalar(bm, r)
    return bitir(bm, mat, aci, uv, donusum)


def kutu(boyut, pah, mat, donusum=None, kesim=1, aci=38):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1, matrix=Matrix.Diagonal((*boyut, 1)))
    bmesh.ops.bevel(bm, geom=bm.edges[:], offset=pah, segments=kesim, affect='EDGES', profile=.5)
    return bitir(bm, mat, aci, donusum=donusum)


def kure(r, mat, yer=(0, 0, 0), m=16, olcek=(1, 1, 1), uv=None):
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=m, v_segments=max(6, m // 2), radius=r)
    return bitir(bm, mat, uv=uv, donusum=Matrix.Translation(yer) @ Matrix.Diagonal((*olcek, 1)))


def dugum(f, n, en, kalin, mat, derinlik=.02, donusum=None):
    """Kendini kesen kapalı eğriden, kesişimlerde sırayla alttan üstten geçen örgü şeridi kurar."""
    p = np.array([f(x) for x in np.linspace(0, 1, n, endpoint=False)])
    q = np.roll(p, -1, 0)
    kes = []
    for i in range(n):
        for j in range(i + 2, n):
            if i == 0 and j == n - 1:
                continue
            d1, d2, w = q[i] - p[i], q[j] - p[j], p[j] - p[i]
            den = d1[0] * d2[1] - d1[1] * d2[0]
            if abs(den) < 1e-12:
                continue
            a = (w[0] * d2[1] - w[1] * d2[0]) / den
            b = (w[0] * d1[1] - w[1] * d1[0]) / den
            if 0 <= a < 1 and 0 <= b < 1:
                kes += [i + a, j + b]
    kes.sort()
    y = np.zeros(n)
    if kes:
        k = np.array(kes)
        s = np.array([1 if i % 2 else -1 for i in range(len(k))], float)
        kk = np.concatenate([[k[-1] - n], k, [k[0] + n]])
        ss = np.concatenate([[s[-1]], s, [s[0]]])
        for i in range(n):
            j = min(max(np.searchsorted(kk, i, 'right') - 1, 0), len(kk) - 2)
            u = (i - kk[j]) / max(kk[j + 1] - kk[j], 1e-9)
            y[i] = ss[j] + (ss[j + 1] - ss[j]) * (.5 - .5 * math.cos(math.pi * min(1, max(0, u))))
    yol = [(a, -derinlik * h, b) for (a, b), h in zip(p, y)]
    sec = [(1, -1), (1, .25), (.55, 1), (-.55, 1), (-1, .25), (-1, -1)]
    return supur(yol, en, kalin, mat, sec=sec, kapali=True, donusum=donusum, aci=50)


# Eski futhark harfleri, 0..1 genişlik ve yükseklikte çizgiler.
RUN = {
    'M': [[(0, 0), (0, 1), (1, .55)], [(1, 0), (1, 1), (0, .55)]],
    'I': [[(.5, 0), (.5, 1)]],
    'R': [[(.1, 0), (.1, 1), (.8, .75), (.1, .5), (.85, 0)]],
    'O': [[(.05, 0), (.9, .62), (.5, 1), (.1, .62), (.95, 0)]],
    'D': [[(0, 0), (0, 1), (1, 0), (1, 1), (0, 0)]],
    'N': [[(.5, 0), (.5, 1)], [(.1, .65), (.9, .35)]],
    'T': [[(.5, 0), (.5, 1)], [(.05, .68), (.5, 1), (.95, .68)]],
    'A': [[(.2, 0), (.2, 1), (.9, .7)], [(.2, .68), (.9, .38)]],
    'F': [[(.15, 0), (.15, 1)], [(.15, .35), (.9, .75)], [(.15, .62), (.9, 1.02)]],
    'H': [[(.05, 0), (.05, 1)], [(.95, 0), (.95, 1)], [(.05, .65), (.95, .35)]],
    'Z': [[(.5, 0), (.5, 1)], [(.05, 1), (.5, .55), (.95, 1)]],
}


def run(harf, boy, kalem, mat, donusum, kalin=.02):
    """Harfi yerel XZ düzleminde ortalayıp yerleştirir."""
    for c in RUN[harf]:
        for a, b in zip(c, c[1:]):
            a, b = [Vector(((x - .5) * boy * .55, 0, (z - .5) * boy)) for x, z in (a, b)]
            d = (b - a).normalized() * kalem * .4
            supur([a - d, b + d], kalem, kalin, mat, donusum=donusum,
                  sec=[(1, -1), (1, .3), (.45, 1), (-.45, 1), (-1, .3), (-1, -1)], aci=30)


def bak(yer, on, yukari=(0, 0, 1)):
    """Yerel -Y'si `on` yönüne, Z'si yukarıya bakan yerleştirme."""
    y = -Vector(on).normalized()
    x = y.cross(Vector(yukari)).normalized()
    z = x.cross(y)
    return Matrix.Translation(yer) @ Matrix((x, y, z)).transposed().to_4x4()


def topla(ad, boyut=2.0):
    """Aynı malzemeli parçaları birleştirir, merkeze alır, en uzun kenarı 2 birim yapar."""
    k = np.array([v.co for o in parcalar for v in o.data.vertices])
    alt, ust = k.min(0), k.max(0)
    s = boyut / (ust - alt).max()
    M = Matrix.Scale(s, 4) @ Matrix.Translation(-Vector((alt + ust) / 2))
    grup = {}
    for o in parcalar:
        o.data.transform(M)
        grup.setdefault(o.name.split('.')[0], []).append(o)
    son = []
    for mat, l in grup.items():
        with bpy.context.temp_override(active_object=l[0], selected_editable_objects=l, selected_objects=l):
            if len(l) > 1:
                bpy.ops.object.join()
        l[0].name = l[0].data.name = f'{ad}_{mat}'
        son.append(l[0])
    parcalar[:] = son


def _sikistir(yol):
    """Konumu 16, normali 8 bite indirir (KHR_mesh_quantization); çözücü gerektirmeden dosyayı yarılar."""
    ham = open(yol, 'rb').read()
    n = struct.unpack_from('<I', ham, 12)[0]
    g = json.loads(ham[20:20 + n])
    ikili = ham[28 + n:]
    tip = {5126: '<f4', 5123: '<u2', 5125: '<u4', 5121: 'u1'}
    say = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}

    def oku(i):
        a = g['accessors'][i]
        v = g['bufferViews'][a['bufferView']]
        bas = v.get('byteOffset', 0) + a.get('byteOffset', 0)
        return np.frombuffer(ikili, tip[a['componentType']], a['count'] * say[a['type']], bas).reshape(a['count'], -1)

    veri, gor, eri = bytearray(), [], []

    def yaz(b, hedef=None, adim=None):
        while len(veri) % 4:
            veri.append(0)
        v = {'buffer': 0, 'byteOffset': len(veri), 'byteLength': len(b)}
        if hedef:
            v['target'] = hedef
        if adim:
            v['byteStride'] = adim
        gor.append(v)
        veri.extend(b)
        return len(gor) - 1

    def ekle(d, ct, tur, hedef, adim=None, **ek):
        eri.append({'bufferView': yaz(d.tobytes(), hedef, adim), 'componentType': ct,
                    'count': len(d), 'type': tur, **ek})
        return len(eri) - 1

    for m in g['meshes']:
        for p in m['primitives']:
            a = p['attributes']
            k = np.clip(np.round(oku(a['POSITION']) * 32767), -32767, 32767).astype('<i2')
            yeni = {'POSITION': ekle(np.pad(k, ((0, 0), (0, 1))), 5122, 'VEC3', 34962, 8, normalized=True,
                                     min=k.min(0).tolist(), max=k.max(0).tolist())}
            nr = np.round(oku(a['NORMAL']) * 127).astype('i1')
            yeni['NORMAL'] = ekle(np.pad(nr, ((0, 0), (0, 1))), 5120, 'VEC3', 34962, 4, normalized=True)
            if 'TEXCOORD_0' in a:
                yeni['TEXCOORD_0'] = ekle(np.round(np.clip(oku(a['TEXCOORD_0']), 0, 1) * 65535).astype('<u2'),
                                          5123, 'VEC2', 34962, 4, normalized=True)
            p['attributes'] = yeni
            ix = oku(p['indices']).ravel()
            kucuk = len(k) < 65535
            p['indices'] = ekle(ix.astype('<u2' if kucuk else '<u4'), 5123 if kucuk else 5125, 'SCALAR', 34963)
    for im in g.get('images', []):
        v = g['bufferViews'][im['bufferView']]
        im['bufferView'] = yaz(ikili[v.get('byteOffset', 0):v.get('byteOffset', 0) + v['byteLength']])
    g['accessors'], g['bufferViews'] = eri, gor
    while len(veri) % 4:
        veri.append(0)
    g['buffers'] = [{'byteLength': len(veri)}]
    g['asset'] = {'version': '2.0'}
    for k in ('extensionsUsed', 'extensionsRequired'):
        g[k] = sorted(set(g.get(k, [])) | {'KHR_mesh_quantization'})
    j = json.dumps(g, separators=(',', ':')).encode()
    j += b' ' * (-len(j) % 4)
    with open(yol, 'wb') as f:
        f.write(struct.pack('<4sIIII', b'glTF', 2, 28 + len(j) + len(veri), len(j), 0x4E4F534A) + j)
        f.write(struct.pack('<II', len(veri), 0x004E4942) + veri)


def glb_yaz(yol):
    bpy.ops.object.select_all(action='DESELECT')
    for o in parcalar:
        o.select_set(True)
    bpy.ops.export_scene.gltf(filepath=yol, export_format='GLB', use_selection=True, export_yup=True,
                              export_apply=True, export_animations=False, export_tangents=False)
    _sikistir(yol)


def sahne(boy, ornek, cekirdek=6):
    """Hepsi için ortak stüdyo: metalin yansıtacağı yumuşak kutular ve kenarı ayıran arka ışıklar."""
    s = bpy.context.scene
    s.render.engine = 'CYCLES'
    s.cycles.device, s.cycles.samples = 'CPU', ornek
    s.cycles.use_denoising = True
    s.cycles.max_bounces = 6
    s.render.threads_mode, s.render.threads = 'FIXED', cekirdek
    s.render.resolution_x = s.render.resolution_y = boy
    s.render.film_transparent = True
    s.render.image_settings.file_format = 'PNG'
    s.render.image_settings.color_mode = 'RGBA'
    s.view_settings.view_transform = 'Khronos PBR Neutral'
    s.view_settings.exposure = 0.15

    w = bpy.data.worlds.new('w')
    s.world = w
    w.use_nodes = True
    d = w.node_tree
    d.nodes.clear()
    ark, cik = d.nodes.new('ShaderNodeBackground'), d.nodes.new('ShaderNodeOutputWorld')
    d.links.new(ark.outputs[0], cik.inputs[0])
    kor = d.nodes.new('ShaderNodeTexCoord')
    ayir = d.nodes.new('ShaderNodeSeparateXYZ')
    ramp = d.nodes.new('ShaderNodeValToRGB')
    es = d.nodes.new('ShaderNodeMapRange')
    es.inputs['From Min'].default_value = -1
    d.links.new(kor.outputs['Generated'], ayir.inputs[0])
    d.links.new(ayir.outputs['Z'], es.inputs['Value'])
    d.links.new(es.outputs[0], ramp.inputs[0])
    d.links.new(ramp.outputs[0], ark.inputs[0])
    c = ramp.color_ramp
    c.elements[0].position, c.elements[0].color = .30, (.035, .04, .055, 1)
    c.elements[1].position, c.elements[1].color = 1, (.75, .82, .95, 1)
    e = c.elements.new(.52)
    e.color = (.16, .18, .23, 1)
    ark.inputs[1].default_value = .8

    def kutu_isik(yer, en, yuk, guc, renk):
        l = bpy.data.lights.new('i', 'AREA')
        l.shape, l.size, l.size_y, l.energy, l.color = 'RECTANGLE', en, yuk, guc, renk
        o = bpy.data.objects.new('i', l)
        o.location = yer
        o.rotation_euler = Vector(yer).to_track_quat('Z', 'Y').to_euler()
        s.collection.objects.link(o)

    kutu_isik((-3.0, -3.6, 3.6), 2.2, 2.2, 300, (1, .95, .87))
    kutu_isik((3.8, -3.0, .8), 1.0, 3.2, 90, (.80, .90, 1))
    kutu_isik((3.0, 3.2, 2.6), 1.6, 2.6, 260, (.72, .87, 1))
    kutu_isik((-3.4, 2.6, 1.6), 1.2, 2.8, 170, (1, .82, .62))
    kutu_isik((0, -3.4, -2.6), 2.6, 1.0, 35, (.75, .85, 1))

    kam = bpy.data.cameras.new('k')
    kam.type, kam.lens = 'PERSP', 85
    o = bpy.data.objects.new('k', kam)
    s.collection.objects.link(o)
    s.camera = o
    return o


def su_isigi():
    """Kuyunun iç duvarına vuran mavi; suyun kendi ışıması düşük örnekte kumlu çıkıyor."""
    l = bpy.data.lights.new('su', 'POINT')
    l.energy, l.color, l.shadow_soft_size = 16, (.08, .62, 1), .12
    o = bpy.data.objects.new('su', l)
    o.location = (0, 0, .34)
    bpy.context.scene.collection.objects.link(o)


def kamera(o, yan=20, yukari=17, dolu=.95):
    """Bütün modellerde aynı bakış; uzaklık, model kareye tam sığacak kadar ayarlanır."""
    a, b = math.radians(yan), math.radians(yukari)
    yon = Vector((math.sin(a) * math.cos(b), -math.cos(a) * math.cos(b), math.sin(b)))
    o.rotation_euler = yon.to_track_quat('Z', 'Y').to_euler()
    R = o.rotation_euler.to_matrix().transposed()
    K = np.array([R @ v.co for p in parcalar for v in p.data.vertices])
    yari = o.data.sensor_width / 2 / o.data.lens * dolu
    # Perspektifte ortalamak için merkez ve uzaklık birkaç adımda bulunur.
    m = np.array([(K[:, 0].max() + K[:, 0].min()) / 2, (K[:, 1].max() + K[:, 1].min()) / 2])
    for _ in range(12):
        u = max((np.abs(K[:, i] - m[i]) / yari + K[:, 2]).max() for i in (0, 1))
        for i in (0, 1):
            q = (K[:, i] - m[i]) / (u - K[:, 2])
            m[i] += (q.max() + q.min()) / 2 * u
    o.location = R.transposed() @ Vector((m[0], m[1], u))
