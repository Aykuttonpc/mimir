#!/usr/bin/env bash
# Yayın akışının sunucuya tek yolu; ne yapılabildiğini sunucudaki api/deployment/mimir-yayin belirler.
#   sunucu.sh api <commit> | dosya <ad> < dosya | bagla <platform> <sürüm> | surum <platform> <sürüm> <true|false> | temizle <platform> | saglik
set -euo pipefail
: "${YAYIN_SSH_KEY:?boş}" "${VPS_HOST:?boş}" "${VPS_USER:?boş}"
umask 077
klasor=$(mktemp -d)
trap 'rm -rf "$klasor"' EXIT
printf '%s\n' "$YAYIN_SSH_KEY" >"$klasor/anahtar"
echo "$VPS_HOST ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA6r1lcFJskWIz49w5nOpXHLML+FKlKhb1lvoutKfkO0" >"$klasor/bilinen"
ssh -i "$klasor/anahtar" -o IdentitiesOnly=yes -o BatchMode=yes -o ServerAliveInterval=30 \
  -o StrictHostKeyChecking=yes -o UserKnownHostsFile="$klasor/bilinen" "$VPS_USER@$VPS_HOST" "$*"
