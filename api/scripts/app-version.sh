#!/usr/bin/env bash
# Sunucuda çalışır: bir platformun son sürümünü ve istenirse en düşük sürümünü yazar, API'yi yeniler.
#   ssh … bash -s -- <android|ios|desktop> <sürüm> <true|false: zorunlu> [indirme adresi] < app-version.sh
set -euo pipefail
platform=${1:?platform}; version=${2:?sürüm}; force=${3:?zorunlu}; url=${4:-}
[[ $platform =~ ^(android|ios|desktop)$ ]] || { echo "bilinmeyen platform: $platform"; exit 1; }
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "geçersiz sürüm: $version"; exit 1; }

cd "${MIMIR_DIR:-/opt/mimir}"
key=${platform^^}
# İki yayın akışı aynı anda bitebilir.
exec 9>.surum.lock
flock 9

get() { sed -n "s|^$1=||p" .env.prod | tail -1; }
put() {
  if grep -q "^$1=" .env.prod; then sed -i "s|^$1=.*|$1=$2|" .env.prod
  else printf '%s=%s\n' "$1" "$2" >> .env.prod; fi
}
older() { [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -1)" = "$1" ]; }

# Dosyanın son satırı yeni satırla bitmiyorsa eklenen ayar ona yapışırdı.
[ -z "$(tail -c1 .env.prod)" ] || echo >> .env.prod
latest=$(get "LATEST_APP_VERSION_$key")
if [ -z "$latest" ] || ! older "$version" "$latest"; then
  put "LATEST_APP_VERSION_$key" "$version"
  [ -z "$url" ] || put "APP_DOWNLOAD_URL_$key" "$url"
fi
[ "$force" != true ] || put "MIN_APP_VERSION_$key" "$version"
grep -E "^(MIN|LATEST)_APP_VERSION_$key=|^APP_DOWNLOAD_URL_$key=" .env.prod

[ -n "${MIMIR_NO_RESTART:-}" ] || docker compose -f docker-compose.prod.yml --env-file .env.prod up -d --force-recreate api
