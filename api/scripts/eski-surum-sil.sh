#!/usr/bin/env bash
# Güncel sürümle bir önceki kalır; öncekine sorun çıkarsa dönülür.
# Kullanım: eski-surum-sil.sh android|desktop|api [dosya klasörü]
set -euo pipefail

klasor=${2:-/opt/mimir/apks}

eskiler() { sort -Vr | tail -n +3; }

case "${1:-}" in
  android)
    cd "$klasor"
    [[ -e mimir.apk ]] || { echo "mimir.apk yok, silinmedi" >&2; exit 1; }
    guncel=$(readlink mimir.apk)
    find . -maxdepth 1 -type f -name 'mimir-[0-9]*.apk' -printf '%f\n' | eskiler |
      while read -r dosya; do [[ "$dosya" = "$guncel" ]] || rm -v -- "$dosya"; done
    ;;
  desktop)
    cd "$klasor"
    for sabit in mimir-windows.exe mimir-linux.AppImage mimir-linux.deb mimir-linux.rpm; do
      [[ -e "$sabit" ]] || { echo "$sabit yok, silinmedi" >&2; exit 1; }
      guncel=$(readlink "$sabit")
      find . -maxdepth 1 -type f -name "mimir-pc-[0-9]*.${sabit##*.}" -printf '%f\n' | eskiler |
        while read -r dosya; do [[ "$dosya" = "$guncel" ]] || rm -v -- "$dosya"; done
    done
    ;;
  api)
    # Çalışan imajı docker zaten sildirmez; başka uygulamaların imajına dokunulmaz.
    docker images mimir-api --format '{{.CreatedAt}}|{{.Tag}}' | sort -r | tail -n +3 | cut -d'|' -f2 |
      while read -r etiket; do docker rmi "mimir-api:$etiket" >/dev/null && echo "silindi: mimir-api:$etiket" || true; done
    ;;
  *) echo "android, desktop ya da api yaz" >&2; exit 2 ;;
esac
