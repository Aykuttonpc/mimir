#!/usr/bin/env bash
# PC paketlerini yayın anahtarıyla imzalar, uygulamadaki açık anahtarla dener, pc-guncel.json yazar.
# Kullanım: PC_GUNCELLEME_ANAHTARI=… imzala.sh <sürüm> <paket>...
set -euo pipefail
: "${PC_GUNCELLEME_ANAHTARI:?boş}"
surum=${1:?sürüm}; shift
conf=$(dirname "$0")/app/tauri.conf.json
umask 077
gizli=$(mktemp -d)
trap 'rm -rf "$gizli"' EXIT
base64 -d <<<"$PC_GUNCELLEME_ANAHTARI" >"$gizli/ozel"
python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["plugins"]["updater"]["pubkey"])' "$conf" | base64 -d >"$gizli/acik"

for paket in "$@"; do
  # Sürüm imzanın içinde: eski ama gerçek bir paket yeni diye sunulamaz.
  echo | minisign -Sm "$paket" -s "$gizli/ozel" -t "$(printf 'file:%s\tversion:%s' "$(basename "$paket")" "$surum")" >/dev/null
  minisign -Vqm "$paket" -p "$gizli/acik"
done
python3 - "$surum" "$@" <<'P'
import base64, json, sys
surum, *paketler = sys.argv[1:]
hedef = {"exe": ["windows-x86_64-nsis", "windows-x86_64"], "AppImage": ["linux-x86_64-appimage", "linux-x86_64"],
         "deb": ["linux-x86_64-deb"], "rpm": ["linux-x86_64-rpm"]}
platforms = {}
for paket in paketler:
    uzanti = paket.rsplit(".", 1)[1]
    imza = base64.b64encode(open(paket + ".minisig", "rb").read()).decode()
    for ad in hedef.pop(uzanti):
        platforms[ad] = {"url": f"https://aykutonpc.com/mimir/app/mimir-pc-{surum}.{uzanti}", "signature": imza}
assert not hedef, f"eksik paket: {list(hedef)}"
json.dump({"version": surum, "platforms": platforms}, open("pc-guncel.json", "w"))
P
