"""M kuyusu simgesini bütün platformların boyutlarında üretir. Gerekenler: rsvg-convert, Pillow."""
import io
import subprocess
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
GOLD, STONE, NIGHT = ("#f8dfa2", "#cf9540"), ("#aab6c4", "#5d6c81"), ("#1d4163", "#0a121b")


def ellipse(cy, rx, ry):
    return f"M{512 - rx},{cy}a{rx},{ry} 0 1,0 {2 * rx},0a{rx},{ry} 0 1,0 {-2 * rx},0Z"


M = "M262,650V200L512,396L762,200V650"
DROP = "M512,466c26,38 44,62 44,86a44,44 0 0,1 -88,0c0,-24 18,-48 44,-86Z"
WALL = "M186,694L204,826a308,84 0 0,0 616,0L838,694Z"
JOINTS = ("M196,768a316,84 0 0,0 632,0M346,764v68M512,784v68M678,764v68"
          "M264,820v60M428,850v60M596,850v60M760,820v60")
RIM, WATER, RIPPLE = ellipse(694, 326, 88), ellipse(694, 256, 57), ellipse(698, 122, 24)

# (yol, dolgu, çizgi rengi, çizgi kalınlığı); renk çifti yukarıdan aşağı geçiştir.
LAYERS = [
    (M, None, GOLD, 76), (WALL, STONE, None, 0), (JOINTS, None, "#46546a", 12), (RIM, "#dbe2ea", None, 0),
    (WATER, "#2f8fcb", None, 0), (RIPPLE, None, "#c8f0ff", 14), (DROP, "#8fe0ff", None, 0),
]
SPAN = {M: (162, 650), WALL: (694, 910)}


def svg(corner):
    defs, body = [], []
    for i, (path, fill, stroke, width) in enumerate(LAYERS):
        paint = fill or stroke
        if isinstance(paint, tuple):
            top, bottom = SPAN[path]
            defs.append(f'<linearGradient id="g{i}" gradientUnits="userSpaceOnUse" x1="0" y1="{top}" x2="0" y2="{bottom}">'
                        f'<stop stop-color="{paint[0]}"/><stop offset="1" stop-color="{paint[1]}"/></linearGradient>')
            paint = f"url(#g{i})"
        body.append(f'<path d="{path}" fill="{paint if fill else "none"}" stroke="{paint if stroke else "none"}" '
                    f'stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round" clip-path="url(#kuyu)"/>'
                    if path is JOINTS else
                    f'<path d="{path}" fill="{paint if fill else "none"}" stroke="{paint if stroke else "none"}" '
                    f'stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>')
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs>'
            f'<linearGradient id="gece" x2="0" y2="1"><stop stop-color="{NIGHT[0]}"/><stop offset="1" stop-color="{NIGHT[1]}"/></linearGradient>'
            f'<clipPath id="kuyu"><path d="{WALL}"/></clipPath>{"".join(defs)}</defs>'
            f'<rect width="1024" height="1024" rx="{corner}" fill="url(#gece)"/>'
            f'<g transform="translate(0,-24)">{"".join(body)}</g></svg>')


def render(size, corner):
    png = subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size)], input=svg(corner).encode(),
                         capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


def vector(layers, note):
    def paint(kind, value, span):
        if value is None:
            return "", ""
        if isinstance(value, str):
            return f' android:{kind}Color="{value}"', ""
        return "", (f'<aapt:attr name="android:{kind}Color"><gradient android:type="linear" android:startX="0" android:startY="{span[0]}" '
                    f'android:endX="0" android:endY="{span[1]}" android:startColor="{value[0]}" android:endColor="{value[1]}" /></aapt:attr>')

    rows = []
    for path, fill, stroke, width in layers:
        (a, x), (b, y) = paint("fill", fill, SPAN.get(path)), paint("stroke", stroke, SPAN.get(path))
        line = f' android:strokeWidth="{width}" android:strokeLineCap="round" android:strokeLineJoin="round"' if stroke else ""
        rule = ' android:fillType="evenOdd"' if fill else ""
        clip = (f'<group><clip-path android:pathData="{WALL}" />', "</group>") if path is JOINTS else ("", "")
        rows.append(f'        {clip[0]}<path android:pathData="{path}"{a}{b}{line}{rule}>{x}{y}</path>{clip[1]}')
    # Şekil, başlatıcının kestiği daireye sığacak kadar küçültülür.
    return ('<?xml version="1.0" encoding="utf-8"?>\n'
            f'<!-- {note} araclar/simge/ciz.py üretir. -->\n'
            '<vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt"\n'
            '    android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n'
            '    <group android:scaleX="0.073" android:scaleY="0.073" android:translateX="16.6" android:translateY="14.9">\n'
            + "\n".join(rows) + "\n    </group>\n</vector>\n")


def main():
    res = ROOT / "android/app/src/main/res"
    (res / "drawable/ic_launcher_foreground.xml").write_text(vector(LAYERS, "M kuyusu."))
    white = "#FFFFFF"
    mono = [(M.replace("650", "625"), None, white, 76), (RIM + WATER, white, None, 0),
            ("M190,730L204,826a308,84 0 0,0 616,0L834,730a326,88 0 0,1 -644,0Z", white, None, 0), (DROP, white, None, 0)]
    (res / "drawable/ic_launcher_monochrome.xml").write_text(vector(mono, "Tek renkli simge."))
    (res / "drawable/ic_launcher_background.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n<!-- Gece göğü. araclar/simge/ciz.py üretir. -->\n'
        '<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">\n'
        f'    <gradient android:angle="270" android:startColor="{NIGHT[0]}" android:endColor="{NIGHT[1]}" />\n</shape>\n')
    for name in ("ic_launcher", "ic_launcher_round"):
        file = res / f"mipmap-anydpi-v26/{name}.xml"
        file.write_text(file.read_text().replace('monochrome android:drawable="@drawable/ic_launcher_foreground"',
                                                 'monochrome android:drawable="@drawable/ic_launcher_monochrome"'))
        for density, size in dict(mdpi=48, hdpi=72, xhdpi=96, xxhdpi=144, xxxhdpi=192).items():
            render(size, 512 if name.endswith("round") else 200).save(res / f"mipmap-{density}/{name}.webp", lossless=True)
    render(1024, 0).convert("RGB").save(ROOT / "ios/Mimir/Assets.xcassets/AppIcon.appiconset/AppIcon.png")
    icons = ROOT / "desktop/app/icons"
    for name, size in {"32x32": 32, "128x128": 128, "icon": 512}.items():
        render(size, 200).save(icons / f"{name}.png")
    sizes = [16, 32, 48, 256]
    pictures = [render(s, 200) for s in sizes]
    pictures[-1].save(icons / "icon.ico", sizes=[(s, s) for s in sizes], append_images=pictures[:-1])


if __name__ == "__main__":
    main()
