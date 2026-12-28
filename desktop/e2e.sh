#!/usr/bin/env bash
# Sunucuyu boş bir veritabanına karşı başlatır ve gerçek istemcilerle uçtan uca sınar.
# Beklenen: localhost:5433'te parolasız mimir_dev Postgres'i, localhost:6380'de Redis.
# Aynı anda ikinci bir kopya için: MIMIR_TEST_PORT, MIMIR_TEST_DB, MIMIR_TEST_REDIS_DB, MIMIR_PREVIEW_PORT.
# --paket <AppRun> <çıktı> paketlenmiş uygulamayı iki kullanıcıyla dener, yalnızca CI içindir.
# --serve pencereyi tarayıcıda açar, --call arama motorunu sınar (önce desktop/webrtc.sh).
set -euo pipefail
cd "$(dirname "$0")/.."

random() { head -c 32 /dev/urandom | base64 -w0; }
port="${MIMIR_TEST_PORT:-5117}" db="${MIMIR_TEST_DB:-mimir_dev}" preview_port="${MIMIR_PREVIEW_PORT:-5180}"
[[ "$db" =~ ^[a-z_]+$ ]] || { echo "geçersiz veritabanı adı" >&2; exit 1; }
export MIMIR_TEST_URL="http://127.0.0.1:$port/"
export MIMIR_TEST_PASSWORD; MIMIR_TEST_PASSWORD="$(random)"
export ASPNETCORE_ENVIRONMENT=Development ASPNETCORE_URLS=$MIMIR_TEST_URL
export ConnectionStrings__Default="Host=127.0.0.1;Port=5433;Database=$db;Username=mimir_dev"
export Redis__ConnectionString="127.0.0.1:6380,defaultDatabase=${MIMIR_TEST_REDIS_DB:-0}"
export Jwt__Key Crypto__MessageKey; Jwt__Key="$(random)"; Crypto__MessageKey="$(random)"
export Admin__BootstrapEmail=deneme@localhost Admin__BootstrapUsername=yonetici
export Admin__BootstrapPassword="$MIMIR_TEST_PASSWORD"

export Photos__Directory; Photos__Directory="$(mktemp -d)"
# /tmp bellekte olabilir; boş yer eşiği testin konusu değil.
export Photos__MinFreeBytes=0

log="$(mktemp)"
on() { psql "postgresql://mimir_dev@127.0.0.1:5433/$1" -v ON_ERROR_STOP=1 -qAt -c "$2"; }
if ! command -v psql >/dev/null; then
  on() { docker exec mimir-test-db psql -U mimir_dev -d "$1" -v ON_ERROR_STOP=1 -qAt -c "$2"; }
fi
sql() { on "$db" "$1"; }
[ "$(on mimir_dev "SELECT 1 FROM pg_database WHERE datname = '$db'")" = 1 ] || on mimir_dev "CREATE DATABASE $db"
sql 'DROP SCHEMA public CASCADE; CREATE SCHEMA public;'

dotnet run --project api/src/Mimir.Api --no-launch-profile >"$log" 2>&1 &
server=$!
trap 'pkill -P $server 2>/dev/null || true; kill $server 2>/dev/null || true; rm -rf "$Photos__Directory" "$log"' EXIT
for _ in $(seq 90); do
  curl -sf "${MIMIR_TEST_URL}health" >/dev/null && break
  kill -0 $server 2>/dev/null || { tail -40 "$log"; exit 1; }
  sleep 1
done
curl -sf "${MIMIR_TEST_URL}health" >/dev/null || { tail -40 "$log"; exit 1; }

# Kullanıcılar yöneticinin parola özetini paylaşır; hepsi birbiriyle arkadaştır.
sql "INSERT INTO users SELECT (jsonb_populate_record(u, jsonb_build_object(
       'Id', gen_random_uuid(), 'Username', n, 'Email', n || '@localhost', 'IsAdmin', false,
       'FriendKey', upper(substr(md5(random()::text), 1, 8))))).*
     FROM users u, unnest(array['ayse','burak','cem','deniz','ece','firat','gizem','gul',
       'hakan','hale','irem','jale','kaan','lale','mert','nur','oya','pelin','rana','selim',
       'tarik','umut','vedat','yeliz','ziya','defne','emre','sema','sinan','veda']) n WHERE u.\"Username\" = 'yonetici';
     INSERT INTO friendships (\"Id\", \"RequesterId\", \"AddresseeId\", \"Status\", \"CreatedAt\")
     SELECT gen_random_uuid(), a.\"Id\", b.\"Id\", 'Accepted', now() FROM users a, users b
     WHERE a.\"Username\" < b.\"Username\" AND NOT a.\"IsAdmin\" AND NOT b.\"IsAdmin\";"

if [ "${1:-}" = "--serve" ]; then
  # Arama motoru indirildiyse kamera ve ekran da, üretilmiş görüntüyle, denenir.
  crate=mimir-client; [ -d desktop/webrtc ] && crate=mimir-call
  cargo build --manifest-path desktop/Cargo.toml -p $crate --example preview
  preview="${CARGO_TARGET_DIR:-desktop/target}/debug/examples/preview"
  MIMIR_PREVIEW_USER="${MIMIR_PREVIEW_USER:-ayse}" "$preview" "$preview_port" & ayse=$!
  MIMIR_PREVIEW_USER=burak "$preview" $((preview_port + 1)) & burak=$!
  trap 'pkill -P $server 2>/dev/null || true; kill $server $ayse $burak 2>/dev/null || true; rm -rf "$Photos__Directory" "$log"' EXIT
  wait $server
fi
if [[ "${1:-}" = "--paket" ]]; then
  out="$3"; mkdir -p "$out"
  openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=deneme -keyout "$out/kok.key" -out "$out/kok.pem" 2>/dev/null
  openssl req -newkey rsa:2048 -nodes -subj /CN=localhost -keyout "$out/sunucu.key" 2>/dev/null |
    openssl x509 -req -days 2 -CA "$out/kok.pem" -CAkey "$out/kok.key" -CAcreateserial -out "$out/sunucu.pem" \
      -extfile <(printf 'subjectAltName=DNS:localhost\nbasicConstraints=CA:FALSE\n') 2>/dev/null
  desktop/call/sanal-aygit.sh node "$PWD/desktop/app/deneme.mjs" "$2" "$out" || { grep -E "ERR|Exception|FTL" "$log" | tail -20; exit 1; }
  exit
fi
tests="-p mimir-client"
# Gerçek mikrofonu ve ekranı açan tests/local.rs bilerek dışarıda.
[ "${1:-}" = "--call" ] && tests="-p mimir-call --lib --test loopback --test server"
cargo test --manifest-path desktop/Cargo.toml $tests -- --include-ignored --test-threads=1 || {
  grep -E "ERR|Exception|FTL" "$log" | tail -20; exit 1; }
