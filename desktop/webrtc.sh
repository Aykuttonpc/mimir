#!/usr/bin/env bash
# Hazır libwebrtc'yi indirir ve özetini doğrular; kasa kendi başına özet denetlemeden indirirdi.
set -euo pipefail
cd "$(dirname "$0")"

tag=webrtc-a6e4448
case "$(uname -s)" in
  Linux) name=linux-x64-release sum=f132b5744dc5b3d0a4a5cf5e06b8331a0a71fc955e73901cacb9f0ca027031fa ;;
  MINGW* | MSYS*) name=win-x64-release sum=464c2aff2ff84f78e08c205a21cff82ef093a2532cf0bd800bb34347a0f0360c ;;
  *) echo "bu sistem için hazır libwebrtc seçilmedi" >&2; exit 1 ;;
esac

[ "$(cat webrtc/OZET 2>/dev/null || true)" = "$sum" ] && exit 0
rm -rf webrtc webrtc.tmp && mkdir webrtc.tmp
trap 'rm -rf webrtc.tmp' EXIT
curl --proto '=https' -fsSL --retry 3 -o webrtc.tmp/paket.zip \
  "https://github.com/livekit/rust-sdks/releases/download/$tag/webrtc-$name.zip"
echo "$sum  webrtc.tmp/paket.zip" | sha256sum -c - >/dev/null
"$(command -v python3 || echo python)" -m zipfile -e webrtc.tmp/paket.zip webrtc.tmp
chmod -R u+rwX "webrtc.tmp/$name"
echo "$sum" >"webrtc.tmp/$name/OZET"
mv "webrtc.tmp/$name" webrtc
