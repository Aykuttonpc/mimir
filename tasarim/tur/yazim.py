"""Tur sonu modellerinin yazımı: köşe rengine gömülen gölge ve nicemlenmiş GLB."""
import json
import math
import struct

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree


def _yonler(n):
    """Yarım küreye kosinüs ağırlıklı, sabit dağılım; her üretimde aynı dosya çıkar."""
    i = np.arange(n) + .5
    r, a = np.sqrt(i / n), i * math.pi * (3 - math.sqrt(5))
    return np.stack([r * np.cos(a), r * np.sin(a), np.sqrt(1 - r * r)], 1)


def golge(parcalar, uzak=1.2, isin=48, guc=1.0):
    """Her köşenin gökyüzünü ne kadar gördüğü; telefonda gölge hesabı yapmadan derinlik verir."""
    k, y = [], []
    for o in parcalar:
        b = len(k)
        k += [v.co.copy() for v in o.data.vertices]
        y += [[b + i for i in p.vertices] for p in o.data.polygons]
    agac = BVHTree.FromPolygons(k, y)
    yon = _yonler(isin)
    for o in parcalar:
        son = np.empty(len(o.data.vertices))
        for i, v in enumerate(o.data.vertices):
            n = v.normal
            t = n.orthogonal().normalized()
            b = n.cross(t)
            bas = v.co + n * .012
            acik = 0
            for d in yon:
                vur = agac.ray_cast(bas, t * d[0] + b * d[1] + n * d[2], uzak)
                acik += 1 if vur[0] is None else (vur[3] / uzak) ** 2
            son[i] = (acik / isin) ** guc
        o['golge'] = son.tolist()


def ag(o, renk):
    """Nesneyi (konum, normal, renk, üçgen) dizilerine açar; renk(konum, normal, gölge) işlevdir."""
    me = o.data
    me.calc_loop_triangles()
    kose = np.empty(len(me.loops), 'i4')
    me.loops.foreach_get('vertex_index', kose)
    n = np.empty(len(me.loops) * 3, 'f4')
    me.corner_normals.foreach_get('vector', n)
    n = n.reshape(-1, 3)
    p = np.array([v.co for v in me.vertices], 'f4')
    g = np.array(o['golge']) if 'golge' in o else np.ones(len(p))
    uc = np.empty(len(me.loop_triangles) * 3, 'i4')
    me.loop_triangles.foreach_get('loops', uc)
    c = renk(p[kose], n, g[kose])
    return p[kose], n, np.clip(c, 0, 1), uc


def birlestir(aglar):
    """Aynı malzemeyle çizilecek parçaları tek çizim çağrısına indirir."""
    p, n, c, u, b = [], [], [], [], 0
    for a in aglar:
        p.append(a[0]); n.append(a[1]); c.append(a[2]); u.append(a[3] + b)
        b += len(a[0])
    return [np.concatenate(x) for x in (p, n, c, u)]


def glb(yol, dugumler, eksen=None):
    """dugumler: ad -> (konum, normal, renk, üçgen) ya da yalnız konum (nokta kümesi). Blender'ın Z'si Y olur.
    eksen: ad -> düğümün sahnede çevresinde döndüğü nokta."""
    veri, gor, eri, mesh, dug = bytearray(), [], [], [], []

    def ekle(d, ct, tur, hedef=34962, adim=None, **ek):
        while len(veri) % 4:
            veri.append(0)
        b = d.tobytes()
        v = {'buffer': 0, 'byteOffset': len(veri), 'byteLength': len(b), 'target': hedef}
        if adim:
            v['byteStride'] = adim
        gor.append(v)
        veri.extend(b)
        eri.append({'bufferView': len(gor) - 1, 'componentType': ct, 'count': len(d), 'type': tur, **ek})
        return len(eri) - 1

    for ad, a in dugumler.items():
        nokta = not isinstance(a, (tuple, list))
        p = (a if nokta else a[0])[:, [0, 2, 1]] * (1, 1, -1)
        orta = (p.min(0) + p.max(0)) / 2 if nokta or not ad.startswith('kanat') else np.zeros(3)
        olcek = float(np.abs(p - orta).max())
        q = np.round((p - orta) / olcek * 32767).astype('<i2')
        if nokta:
            oz = {'POSITION': ekle(np.pad(q, ((0, 0), (0, 1))), 5122, 'VEC3', adim=8, normalized=True, min=q.min(0).tolist(), max=q.max(0).tolist())}
            mesh.append({'name': ad, 'primitives': [{'attributes': oz, 'mode': 0}]})
        else:
            n = np.round(a[1][:, [0, 2, 1]] * (1, 1, -1) * 127).astype('i1')
            c = np.round(a[2] * 255).astype('u1')
            bayt = lambda d: np.frombuffer(d.tobytes(), 'u1').reshape(len(d), -1)
            hep = np.concatenate([bayt(q), bayt(n), c], 1)
            tek, ters = np.unique(hep, axis=0, return_inverse=True)
            ix = ters.ravel()[a[3]].reshape(-1, 3)
            ix = ix[(ix[:, 0] != ix[:, 1]) & (ix[:, 1] != ix[:, 2]) & (ix[:, 0] != ix[:, 2])]
            # Köşeler kullanım sırasına dizilir; ekran kartının önbelleği daha az ıskalar.
            _, ilk = np.unique(ix.ravel(), return_index=True)
            sira = ix.ravel()[np.sort(ilk)]
            yeni = np.zeros(len(tek), 'i4')
            yeni[sira] = np.arange(len(sira))
            tek, ix = tek[sira], yeni[ix].ravel()
            q = np.frombuffer(tek[:, :6].tobytes(), '<i2').reshape(-1, 3)
            bos = ((0, 0), (0, 1))
            oz = {'POSITION': ekle(np.pad(q, bos), 5122, 'VEC3', adim=8, normalized=True, min=q.min(0).tolist(), max=q.max(0).tolist()),
                  'NORMAL': ekle(np.pad(np.frombuffer(tek[:, 6:9].tobytes(), 'i1').reshape(-1, 3), bos), 5120, 'VEC3', adim=4, normalized=True),
                  'COLOR_0': ekle(np.pad(tek[:, 9:12], bos), 5121, 'VEC3', adim=4, normalized=True)}
            kisa = len(q) < 65536
            i = ekle(ix.astype('<u2' if kisa else '<u4'), 5123 if kisa else 5125, 'SCALAR', 34963)
            mesh.append({'name': ad, 'primitives': [{'attributes': oz, 'indices': i}]})
            print('  ', ad, len(q), 'köşe', len(ix) // 3, 'üçgen')
        dug.append({'name': ad, 'mesh': len(mesh) - 1, 'translation': orta.tolist(), 'scale': [olcek] * 3})
        if eksen and ad in eksen:
            x, y, z = eksen[ad]
            dug[-1]['extras'] = {'eksen': [round(float(u), 4) for u in (x, z, -y)]}
    while len(veri) % 4:
        veri.append(0)
    j = json.dumps({'asset': {'version': '2.0'}, 'extensionsUsed': ['KHR_mesh_quantization'], 'extensionsRequired': ['KHR_mesh_quantization'],
                    'scene': 0, 'scenes': [{'nodes': list(range(len(dug)))}], 'nodes': dug, 'meshes': mesh,
                    'accessors': eri, 'bufferViews': gor, 'buffers': [{'byteLength': len(veri)}]}, separators=(',', ':')).encode()
    j += b' ' * (-len(j) % 4)
    with open(yol, 'wb') as f:
        f.write(struct.pack('<4sIIII', b'glTF', 2, 28 + len(j) + len(veri), len(j), 0x4E4F534A) + j)
        f.write(struct.pack('<II', len(veri), 0x004E4942) + veri)
    print('BOYUT', yol, 28 + len(j) + len(veri))
