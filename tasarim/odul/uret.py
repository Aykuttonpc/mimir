"""blender -b --factory-startup -P uret.py -- <glb klasörü> [--png klasör] [--boy 512] [--ornek 48] [ad ...]"""
import argparse
import os
import sys

import bpy

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.dont_write_bytecode = True
import modeller  # noqa: E402
import ortak  # noqa: E402

p = argparse.ArgumentParser()
p.add_argument('cikti')
p.add_argument('--png')
p.add_argument('--boy', type=int, default=512)
p.add_argument('--ornek', type=int, default=48)
p.add_argument('--yan', type=float, default=20)
p.add_argument('--yukari', type=float, default=17)
p.add_argument('--dolu', type=float, default=.95, help='modelin karede kapladığı oran')
p.add_argument('ad', nargs='*')
a = p.parse_args(sys.argv[sys.argv.index('--') + 1:])

for ad in a.ad or modeller.HEPSI:
    ortak.temizle()
    getattr(modeller, ad)()
    ortak.topla(ad)
    yol = os.path.join(a.cikti, ad + '.glb')
    ortak.glb_yaz(yol)
    print('BOYUT', ad, os.path.getsize(yol), sum(len(o.data.vertices) for o in ortak.parcalar))
    if a.png:
        k = ortak.sahne(a.boy, a.ornek)
        if ad == 'kuyu':
            ortak.su_isigi()
        ortak.kamera(k, a.yan, a.yukari, a.dolu)
        bpy.context.scene.render.filepath = os.path.join(a.png, ad + '.png')
        bpy.ops.render.render(write_still=True)
