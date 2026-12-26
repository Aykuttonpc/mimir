#!/usr/bin/env bash
# Sunucuyu boş bir veritabanına karşı başlatır ve gerçek istemcilerle uçtan uca sınar.
# Beklenen: localhost:5433'te parolasız mimir_dev Postgres'i, localhost:6380'de Redis.
set -euo pipefail
cd "$(dirname "$0")/.."

random() { head -c 32 /dev/urandom | base64 -w0; }
export MIMIR_TEST_URL=http://127.0.0.1:5117/
export MIMIR_TEST_PASSWORD; MIMIR_TEST_PASSWORD="$(random)"
export ASPNETCORE_ENVIRONMENT=Development ASPNETCORE_URLS=$MIMIR_TEST_URL
export ConnectionStrings__Default="Host=127.0.0.1;Port=5433;Database=mimir_dev;Username=mimir_dev"
export Redis__ConnectionString=127.0.0.1:6380
export Jwt__Key Crypto__MessageKey; Jwt__Key="$(random)"; Crypto__MessageKey="$(random)"
export Admin__BootstrapEmail=deneme@localhost Admin__BootstrapUsername=yonetici
export Admin__BootstrapPassword="$MIMIR_TEST_PASSWORD"

log="$(mktemp)"
sql() { psql "postgresql://mimir_dev@127.0.0.1:5433/mimir_dev" -v ON_ERROR_STOP=1 -qAt -c "$1"; }
if ! command -v psql >/dev/null; then
  sql() { docker exec mimir-test-db psql -U mimir_dev -d mimir_dev -v ON_ERROR_STOP=1 -qAt -c "$1"; }
fi
sql 'DROP SCHEMA public CASCADE; CREATE SCHEMA public;'

dotnet run --project api/src/Mimir.Api --no-launch-profile >"$log" 2>&1 &
server=$!
trap 'pkill -P $server 2>/dev/null || true; kill $server 2>/dev/null || true' EXIT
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
     FROM users u, unnest(array['ayse','burak','cem','deniz','ece','firat','gul',
       'hakan','irem','jale','kaan','lale','mert','nur','oya']) n WHERE u.\"Username\" = 'yonetici';
     INSERT INTO friendships (\"Id\", \"RequesterId\", \"AddresseeId\", \"Status\", \"CreatedAt\")
     SELECT gen_random_uuid(), a.\"Id\", b.\"Id\", 'Accepted', now() FROM users a, users b
     WHERE a.\"Username\" < b.\"Username\" AND NOT a.\"IsAdmin\" AND NOT b.\"IsAdmin\";"

if [ "${1:-}" = "--serve" ]; then
  cargo build --manifest-path desktop/Cargo.toml -p mimir-client --example preview
  preview="${CARGO_TARGET_DIR:-desktop/target}/debug/examples/preview"
  MIMIR_PREVIEW_USER="${MIMIR_PREVIEW_USER:-ayse}" "$preview" 5180 & ayse=$!
  MIMIR_PREVIEW_USER=burak "$preview" 5181 & burak=$!
  trap 'pkill -P $server 2>/dev/null || true; kill $server $ayse $burak 2>/dev/null || true' EXIT
  wait $server
fi
cargo test --manifest-path desktop/Cargo.toml -p mimir-client -- --include-ignored --test-threads=1 || {
  grep -E "ERR|Exception|FTL" "$log" | tail -20; exit 1; }
