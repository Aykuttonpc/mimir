#!/usr/bin/env python3
"""Bir platformda olup ötekinde olmayan özellikleri bulur. Kayıtlı farklar: docs/platform-farklari.json

Koddan okur: sunucu uçları ve canlı olaylar (Android, ortak çekirdek), çekirdek komutları (iPhone, bilgisayar).
Yalnızca ekranda olan özellikler için aynı dosyadaki "ekranlar" listesi kullanılır.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RECORD = "docs/platform-farklari.json"
KINDS = {"eksik", "istisna"}


def read(root, folder, *suffixes):
    files = [p for p in sorted((root / folder).rglob("*")) if p.suffix in suffixes and p.is_file()]
    if not files:
        raise SystemExit(f"{folder} altında okunacak dosya yok; klasör taşındıysa bu betik de güncellenmeli.")
    return "\n".join(unfold(p.read_text(encoding="utf-8")) for p in files)


def unfold(text):
    """Kotlin'de ortak kök bir değişkendeyse ("$root/...") yerine yazılır."""
    for name, value in re.findall(r'val (\w+) = "(api/[^"]+)"', text):
        text = re.sub(rf'"\${name}(?=[/"])', lambda _: f'"{value}', text)
    return text


def shape(path):
    """Değişken parçalar * olur; sorgu düşer. Parçanın içine yapışık değişken gerisini de karşılar (**)."""
    parts = []
    for part in path.split("?")[0].strip("/").split("/"):
        if re.search(r"(?:^[$\w]+.*[{$])|(?:[}\w]\{)", part) and not re.fullmatch(r"\$\w+|\$?\{[^}]*\}", part):
            parts += ["*", "**"]
        else:
            parts.append("*" if re.search(r"[{$]", part) else part)
    return tuple(parts)


def covers(used, wanted):
    if used and used[-1] == "**":
        return wanted[: len(used) - 1] == used[:-1]
    return used == wanted


def endpoints(root):
    found = set()
    for file in sorted((root / "api/src/Mimir.Api/Controllers").glob("*.cs")):
        text = file.read_text(encoding="utf-8")
        base = re.search(r'\[Route\("([^"]+)"\)\]', text)
        if base:
            for sub in re.findall(r'\[Http(?:Get|Post|Put|Patch|Delete)(?:\("([^"]*)"\))?\]', text):
                found.add("/".join(shape(f"{base[1]}/{sub}" if sub else base[1])))
    return found


def commands(root):
    text = (root / "desktop/core/src/commands.rs").read_text(encoding="utf-8")
    body = text[text.index("match command {"): text.index("Error::BadCommand(other")]
    return set(re.findall(r'^        "(\w+)" =>', body, re.M))


def spoken(text, caller, names):
    """İki sözcüklü adlar tırnak içinde geçiyorsa çağrılıyordur; tek sözcüklüler ("room") çağrının yanında aranır."""
    quoted = set(re.findall(r"""["'](\w+)["']""", text))
    near = set(re.findall(caller + r"""\([^"'\n]*\n?[^"'\n]*["'](\w+)["']""", text))
    return {n for n in names if n in near or (n in quoted and not n.islower())}


def compare(root):
    """(tür, ad) -> eksik platformlar"""
    android = read(root, "android/app/src/main", ".kt") + read(root, "android/data/src/main", ".kt")
    core = read(root, "desktop/core/src", ".rs")
    ios = read(root, "ios/Mimir", ".swift")
    # Şifreleme çekirdeği iki yerde de var; grup isteklerini o yapar.
    common = read(root, "crypto/src", ".rs")
    gaps = {}

    def note(kind, name, **present):
        missing = {platform for platform, has in present.items() if not has}
        if missing:
            gaps[f"{kind}:{name}"] = missing

    used = {who: {shape(p) for p in re.findall(r'"/?(api/[^"\s]+)"', text)} for who, text in (("android", android + common), ("core", core + common))}
    for path in endpoints(root):
        wanted = tuple(path.split("/"))
        has = {who: any(covers(u, wanted) for u in paths) for who, paths in used.items()}
        note("uc", path, android=has["android"], iphone=has["core"], bilgisayar=has["core"])

    server = read(root, "api/src", ".cs")
    known = set(re.findall(r'\.on\(\s*"(\w+)"', android)) | set(re.findall(r'"([A-Z]\w+)"(?= =>| \|)', core))
    events = set(re.findall(r'SendAsync\(\s*"(\w+)"', server)) | {name for name in known if f'"{name}"' in server}
    for name in events:
        both = f'"{name}"' in core
        note("olay", name, android=f'"{name}"' in android, iphone=both, bilgisayar=both)

    names = commands(root)
    phone = spoken(ios, r"\b(?:run|call|query|now|raw|perform)", names)
    shared = spoken(read(root, "desktop/app/ui", ".js"), r"\bcall", names)
    room = spoken((root / "desktop/app/ui/room.js").read_text(encoding="utf-8"), r"\bcall", names)
    direct = read(root, "desktop/app/src", ".rs") + read(root, "desktop/call/src", ".rs")
    snake = {n: re.sub(r"([A-Z])", lambda m: "_" + m[1].lower(), n) for n in names}
    native = {n for n in names if re.search(rf"\.{snake[n]}\(", direct)}
    for name in names:
        note("komut", name, iphone=name in phone | room, bilgisayar=name in shared | native)
    return gaps


def screens(root, record):
    """Ekran özelliklerinin kanıtı: platform başına "dosya::aranan metin"."""
    gaps, broken = {}, []
    for name, places in record.get("ekranlar", {}).items():
        missing = {"android", "iphone", "bilgisayar"} - places.keys()
        if missing:
            gaps[f"ekran:{name}"] = missing
        for platform, place in places.items():
            path, _, needle = place.partition("::")
            file = root / path
            if not needle or not file.is_file() or needle not in file.read_text(encoding="utf-8"):
                broken.append(f"{name} ({platform}): {place} bulunamadı; özellik silindiyse ya da taşındıysa listeyi güncelle.")
    return gaps, broken


def check(root):
    record = json.loads((root / RECORD).read_text(encoding="utf-8"))
    gaps = compare(root)
    more, errors = screens(root, record)
    gaps |= more
    accepted = {}
    for entry in record["farklar"]:
        if entry.get("tur") not in KINDS or not entry.get("neden", "").strip():
            errors.append(f"{entry.get('ad')}: tur (eksik/istisna) ve neden yazılmalı.")
        for item in entry["neler"]:
            accepted.setdefault(item, set()).update(entry["yok"])
    for item in sorted(gaps.keys() | accepted.keys()):
        new = gaps.get(item, set()) - accepted.get(item, set())
        done = accepted.get(item, set()) - gaps.get(item, set())
        if new:
            errors.append(f"{item}: şurada yok: {', '.join(sorted(new))}. Ekle ya da nedenini {RECORD} dosyasına yaz.")
        if done:
            errors.append(f"{item}: artık fark değil ({', '.join(sorted(done))}); {RECORD} kaydından çıkar.")
    return errors, record


def main():
    if "--farklar" in sys.argv:
        for item, missing in sorted(compare(ROOT).items()):
            print(item, "->", ", ".join(sorted(missing)))
        return 0
    errors, record = check(ROOT)
    for entry in record["farklar"]:
        if entry.get("tur") == "eksik":
            print(f"Bilinen eksik: {entry['ad']} ({', '.join(entry['yok'])}): {entry['neden']}")
    for error in errors:
        print(f"::error::{error}")
    if not errors:
        print("Kayıtlı olanlar dışında fark yok.")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
