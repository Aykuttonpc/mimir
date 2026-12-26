"""python3 webp.py <png klasörü> <hedef klasör>: çizimleri 256 piksel saydam WebP'ye indirir."""
import pathlib
import sys

from PIL import Image

kaynak, hedef = map(pathlib.Path, sys.argv[1:3])
for p in sorted(kaynak.glob('*.png')):
    im = Image.open(p).convert('RGBa').resize((256, 256), Image.LANCZOS).convert('RGBA')
    im.save(hedef / f'{p.stem}.webp', quality=88, alpha_quality=95, method=6)
    print(p.stem, (hedef / f'{p.stem}.webp').stat().st_size)
