"""python3 webp.py <png klasörü> <hedef klasör> [boy] [ek]: çizimleri saydam WebP'ye indirir."""
import pathlib
import sys

from PIL import Image

kaynak, hedef = map(pathlib.Path, sys.argv[1:3])
boy = int(sys.argv[3]) if len(sys.argv) > 3 else 256
ek = sys.argv[4] if len(sys.argv) > 4 else ''
for p in sorted(kaynak.glob('*.png')):
    im = Image.open(p).convert('RGBa').resize((boy, boy), Image.LANCZOS).convert('RGBA')
    cikti = hedef / f'{p.stem}{ek}.webp'
    im.save(cikti, quality=88, alpha_quality=95, method=6)
    print(cikti.name, cikti.stat().st_size)
