#!/usr/bin/env bash
# Sunucuda çalışır: repo'nun şu anki hâlini yayınlar, sağlıklı açılmazsa verilen commit'e döner.
# Kullanım: yayinla.sh <önceki commit>
set -euo pipefail
kok=/opt/mimir
onceki=${1:?önceki commit}
cd "$kok/repo"
yeni=$(git rev-parse HEAD)

yedekle() (
  umask 077
  mkdir -p "$kok/yedek"
  cd "$kok/yedek"
  f="yayin-$(date -u +%Y%m%d-%H%M%S)-${yeni::7}.dump"
  trap 'rm -f "$f.part"' EXIT
  docker exec mimir-db sh -c 'pg_dump -Fc -U "$POSTGRES_USER" "$POSTGRES_DB"' >"$f.part"
  # Okunamayan yedek yedek değildir; yayın burada dursun.
  docker exec -i mimir-db pg_restore -l <"$f.part" | grep 'TABLE DATA' >/dev/null
  mv "$f.part" "$f"
  echo "yedek: $f ($(stat -c %s "$f") bayt)"
  # Yalnızca bu adımın yedekleri döner; elle alınanlara dokunulmaz.
  ls -1t yayin-*.dump | tail -n +21 | xargs -r rm --
)

baslat() (
  export WEB_TAG=${1::7}
  cd "$kok/repo"
  git reset -q --hard "$1"
  install -m 644 api/deployment/docker-compose.prod.yml "$kok/docker-compose.prod.yml"
  install -D -m 644 api/deployment/indir/index.html "$kok/apks/index.html"
  cd "$kok"
  if grep -q '^WEB_TAG=' .env.prod; then sed -i "s/^WEB_TAG=.*/WEB_TAG=$WEB_TAG/" .env.prod
  else printf 'WEB_TAG=%s\n' "$WEB_TAG" >>.env.prod; fi
  docker compose -f docker-compose.prod.yml --env-file .env.prod up -d --build --force-recreate api
)

saglikli() {
  local kod
  for _ in {1..12}; do
    sleep 5
    kod=$(curl -s -m 5 -o /dev/null -w '%{http_code}' http://127.0.0.1:9001/health || true)
    echo "/health → $kod"
    [[ "$kod" != 200 ]] || return 0
  done
  return 1
}

# `if işlev` biçiminde çağrılan işlevde `set -e` susar; sonuç bu yüzden ayrı alınır.
dene() {
  set +e
  (set -e; "$@")
  sonuc=$?
  set -e
}

dene yedekle
if ((sonuc != 0)); then
  git reset -q --hard "$onceki"
  echo "Yedek alınamadı, yayın yapılmadı." >&2
  exit 1
fi
dene baslat "$yeni"
if ((sonuc == 0)) && saglikli; then
  bash "$kok/repo/api/scripts/eski-surum-sil.sh" api || echo "eski imajlar silinemedi" >&2
  echo "yayında: ${yeni::7}"
  exit 0
fi
echo "Yayın açılmadı, ${onceki::7} sürümüne dönülüyor." >&2
baslat "$onceki"
saglikli || echo "Önceki sürüm de yanıt vermiyor." >&2
exit 1
