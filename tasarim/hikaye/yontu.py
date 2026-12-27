"""Uzaklık alanıyla yontma: yumuşak birleşen kütleler, kıvrımlı kumaş ve saç; ağa openvdb çevirir."""
import math

import bmesh
import bpy
import numpy as np
import openvdb

import ortak


def v(*a):
    return np.array(a, 'f4')


def boy(d):
    return np.sqrt((d * d).sum(-1))


def kure(P, c, r):
    return boy(P - v(*c)) - r


def elips(P, c, r):
    q = (P - v(*c)) / v(*r)
    k = boy(q)
    # Tam uzaklık değil; yüzeye yakın doğru, kaynaşma için yeterli.
    return k * (k - 1) / np.maximum(boy(q / v(*r)), 1e-6)


def kapsul(P, a, b, ra, rb=None):
    a, b = v(*a), v(*b)
    rb = ra if rb is None else rb
    d = b - a
    t = np.clip(((P - a) @ d) / max(float(d @ d), 1e-9), 0, 1)
    return boy(P - a - t[..., None] * d) - (ra + (rb - ra) * t)


def boru(P, noktalar, n=14):
    """(x, y, z, yarıçap) noktalarından geçen yumuşak boru."""
    q = ortak.egri(noktalar, n)
    son = None
    for a, b in zip(q, q[1:]):
        d = kapsul(P, a[:3], b[:3], a[3], b[3])
        son = d if son is None else np.minimum(son, d)
    return son


def kutu(P, c, r, yay=.01):
    q = np.abs(P - v(*c)) - v(*r) + yay
    return boy(np.maximum(q, 0)) + np.minimum(q.max(-1), 0) - yay


def bir(*d, k=.03):
    son = d[0]
    for e in d[1:]:
        h = np.clip(.5 + .5 * (e - son) / k, 0, 1)
        son = e * (1 - h) + son * h - k * h * (1 - h)
    return son


def kes(d, e, k=.02):
    return -bir(-d, e, k=k)


def dondur(P, merkez, eksen, aci):
    """Uzayı ters çevirir; kütle `eksen` çevresinde `aci` kadar dönmüş görünür."""
    c, s = math.cos(-aci), math.sin(-aci)
    q = P - v(*merkez)
    i, j = [(1, 2), (2, 0), (0, 1)]['xyz'.index(eksen)]
    son = q.copy()
    son[..., i] = q[..., i] * c - q[..., j] * s
    son[..., j] = q[..., i] * s + q[..., j] * c
    return son + v(*merkez)


def oluk(u, derin):
    """Yan yana yatan teller: tepeleri yuvarlak, araları keskin."""
    return derin * (np.abs(np.sin(u)) - .6)


def ag(f, alt, ust, adim, ucgen, ad, aci=60, yumusat=1):
    """f(P) alanının sıfır yüzeyini istenen üçgen sayısına indirilmiş nesneye çevirir."""
    n = [int(math.ceil((b - a) / adim)) + 1 for a, b in zip(alt, ust)]
    eks = [np.arange(k, dtype='f4') * adim + a for k, a in zip(n, alt)]
    P = np.stack(np.meshgrid(*eks, indexing='ij'), -1)
    d = np.clip(f(P), -3 * adim, 3 * adim).astype('f4')
    d[0], d[-1], d[:, 0], d[:, -1], d[:, :, 0], d[:, :, -1] = (3 * adim,) * 6
    g = openvdb.FloatGrid(3 * adim)
    g.copyFromArray(d, tolerance=0)
    p, dort = g.convertToQuads(0.0)
    me = bpy.data.meshes.new(ad)
    me.from_pydata((p * adim + v(*alt)).tolist(), [], dort.tolist())
    o = bpy.data.objects.new(ad, me)
    bpy.context.scene.collection.objects.link(o)
    bm = bmesh.new()
    bm.from_mesh(me)
    for _ in range(yumusat):
        bmesh.ops.smooth_vert(bm, verts=bm.verts, factor=.5, use_axis_x=True, use_axis_y=True, use_axis_z=True)
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if bm.calc_volume(signed=True) < 0:
        bmesh.ops.reverse_faces(bm, faces=bm.faces)
    bm.to_mesh(me)
    sayi = len(bm.faces)
    bm.free()
    if sayi > ucgen:
        m = o.modifiers.new('az', 'DECIMATE')
        m.ratio = ucgen / sayi
        yeni = bpy.data.meshes.new_from_object(o.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        o.modifiers.clear()
        o.data = yeni
        me = yeni
    me.shade_smooth()
    me.set_sharp_from_angle(angle=math.radians(aci))
    ortak.parcalar.append(o)
    return o


def gizli_sil(o, alanlar, pay=.012):
    """Başka kütlenin içinde kalan yüzler hiç görünmez; dosyada yer tutmasın."""
    p = np.array([x.co for x in o.data.vertices], 'f4')
    ic = np.zeros(len(p), bool)
    for f in alanlar:
        ic |= f(p) < -pay
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bm.verts.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if all(ic[x.index] for x in f.verts)], context='FACES')
    bm.to_mesh(o.data)
    bm.free()
