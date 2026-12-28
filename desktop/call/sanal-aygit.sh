#!/usr/bin/env bash
# Gerçek aygıt yolunu boş bir ses sunucusu ve sanal ekranda sınar. Yalnızca CI içindir:
# masaüstünde çalışsaydı kullanıcının ses sunucusuna ve ekranına dokunurdu.
# Komut verilirse aynı aygıtlarla o çalışır.
set -euo pipefail
[ "${CI:-}" = true ] || { echo "yalnızca CI'da çalışır" >&2; exit 1; }
cd "$(dirname "$0")/.."

export XDG_RUNTIME_DIR; XDG_RUNTIME_DIR="$(mktemp -d)"
pulseaudio --daemonize=yes --exit-idle-time=-1 -n \
  -L module-native-protocol-unix \
  -L "module-null-sink sink_name=sanal_hoparlor sink_properties=device.description=sanal_hoparlor" \
  -L "module-null-sink sink_name=besleme sink_properties=device.description=besleme" \
  -L "module-remap-source master=besleme.monitor source_name=sanal_mikrofon source_properties=device.description=sanal_mikrofon"
trap 'kill ${tone:-} 2>/dev/null || true; pulseaudio --kill || true' EXIT
pactl set-default-sink sanal_hoparlor
pactl set-default-source sanal_mikrofon

# Kesik kesik ton: gürültü azaltma düz tonu gürültü sayıp susturabilir.
python3 - <<'P' | pacat --raw --format=s16le --rate=48000 --channels=1 -d besleme &
import array, math, sys
second = array.array('h', (int(12000 * math.sin(i * 440 * math.tau / 48000)) if i % 12000 < 8000 else 0 for i in range(48000))).tobytes()
for _ in range(600):
    sys.stdout.buffer.write(second)
P
tone=$!

[[ $# = 0 ]] || { xvfb-run -a -s "-screen 0 1600x1000x24" "$@"; exit; }

MIMIR_SANAL_AYGIT=1 xvfb-run -a -s "-screen 0 1280x720x24" \
  cargo test --locked -p mimir-call --test local -- --ignored --nocapture
