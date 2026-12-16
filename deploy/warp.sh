#!/usr/bin/env bash
# YouTube через Cloudflare WARP (бесплатно).
#
# YouTube не пускает адреса облачных серверов («YouTube решил, что запрос от робота»).
# Скрипт ставит бесплатный WARP от Cloudflare как маленький прокси на этом сервере
# (wgcf + wireproxy, без изменения сети системы) и включает его только для YouTube:
# остальные сайты и сам сервер работают как раньше.
#
#   bash ~/aiyru/deploy/warp.sh          # включить (можно запускать повторно)
#   bash ~/aiyru/deploy/warp.sh off      # выключить: YouTube снова напрямую
#   bash ~/aiyru/deploy/warp.sh check    # проверить, что WARP работает
set -euo pipefail
{

if [ "$(id -u)" = 0 ]; then
  echo "Запустите без sudo, от обычного пользователя (ubuntu)." >&2
  exit 1
fi

APP_DIR="$HOME/aiyru"
ENV_FILE="$APP_DIR/.env"
WARP_DIR=/opt/aiyru-warp
PROXY_PORT=8086
PROXY_URL="http://127.0.0.1:$PROXY_PORT"

step() { printf '\n\033[1;32m==> %s\033[0m\n' "$*"; }

set_env() { # имя значение
  touch "$ENV_FILE"
  if grep -q "^$1=" "$ENV_FILE"; then
    sed -i "s#^$1=.*#$1=$2#" "$ENV_FILE"
  else
    echo "$1=$2" >> "$ENV_FILE"
  fi
}

check() {
  local trace
  trace="$(curl -fsS --max-time 15 -x "$PROXY_URL" https://www.cloudflare.com/cdn-cgi/trace || true)"
  if echo "$trace" | grep -q '^warp=on'; then
    echo "WARP работает. Адрес для YouTube: $(echo "$trace" | sed -n 's/^ip=//p')"
  else
    echo "WARP не отвечает. Журнал: sudo journalctl -u aiyru-warp -n 30" >&2
    return 1
  fi
  local code
  code="$(curl -s -o /dev/null -w '%{http_code}' --max-time 15 -x "$PROXY_URL" https://www.youtube.com/ || true)"
  echo "YouTube через WARP ответил: HTTP $code"
}

case "${1:-on}" in
  off)
    sed -i '/^YOUTUBE_PROXY=/d' "$ENV_FILE"
    sudo systemctl disable --now aiyru-warp >/dev/null 2>&1 || true
    sudo systemctl restart aiyru
    echo "WARP выключен, YouTube снова идёт напрямую."
    exit 0
    ;;
  check)
    check
    exit $?
    ;;
  on) ;;
  *)
    echo "Неизвестная команда: $1 (можно: on, off, check)" >&2
    exit 1
    ;;
esac

case "$(uname -m)" in
  aarch64|arm64) ARCH=arm64 ;;
  x86_64|amd64)  ARCH=amd64 ;;
  *) echo "Процессор $(uname -m) не поддерживается." >&2; exit 1 ;;
esac

# Ссылка на файл из последнего выпуска на GitHub: repo, шаблон имени.
latest_asset() {
  curl -fsSL "https://api.github.com/repos/$1/releases/latest" \
    | grep -o '"browser_download_url": *"[^"]*"' \
    | sed 's/.*"\(https[^"]*\)"/\1/' \
    | grep -E "$2" | head -n1
}

sudo mkdir -p "$WARP_DIR"
sudo chown "$(id -un)" "$WARP_DIR"
cd "$WARP_DIR"

step "1/4 Программы wgcf и wireproxy"
if [ ! -x "$WARP_DIR/wgcf" ]; then
  url="$(latest_asset ViRb3/wgcf "_linux_${ARCH}\$")"
  [ -n "$url" ] || { echo "Не нашёл wgcf для $ARCH на GitHub." >&2; exit 1; }
  curl -fsSL -o wgcf "$url"
  chmod +x wgcf
fi
if [ ! -x "$WARP_DIR/wireproxy" ]; then
  url="$(latest_asset whyvl/wireproxy "linux_${ARCH}\.tar\.gz\$")"
  [ -n "$url" ] || { echo "Не нашёл wireproxy для $ARCH на GitHub." >&2; exit 1; }
  tmp="$(mktemp -d)"
  curl -fsSL "$url" | tar -xz -C "$tmp"
  install -m 755 "$(find "$tmp" -type f -name wireproxy | head -n1)" "$WARP_DIR/wireproxy"
  rm -rf "$tmp"
fi

step "2/4 Бесплатная учётная запись WARP"
if [ ! -f wgcf-account.toml ]; then
  ./wgcf register --accept-tos
fi
if [ ! -f wgcf-profile.conf ]; then
  ./wgcf generate
fi

cat > wireproxy.conf <<CONF
WGConfig = $WARP_DIR/wgcf-profile.conf

[http]
BindAddress = 127.0.0.1:$PROXY_PORT
CONF

step "3/4 Автозапуск WARP"
sudo tee /etc/systemd/system/aiyru-warp.service >/dev/null <<UNIT
[Unit]
Description=Aiyru: Cloudflare WARP proxy for YouTube
After=network-online.target
Wants=network-online.target

[Service]
User=$(id -un)
WorkingDirectory=$WARP_DIR
ExecStart=$WARP_DIR/wireproxy -c $WARP_DIR/wireproxy.conf
Restart=always
RestartSec=3

[Install]
WantedBy=multi-user.target
UNIT
sudo systemctl daemon-reload
sudo systemctl enable aiyru-warp >/dev/null 2>&1
sudo systemctl restart aiyru-warp
sleep 3

step "4/4 Проверка и включение для YouTube"
check
set_env YOUTUBE_PROXY "$PROXY_URL"
sudo systemctl restart aiyru
echo
echo "Готово. Aiyru качает YouTube через WARP. Попробуйте ссылку на сайте."
echo "Выключить: bash ~/aiyru/deploy/warp.sh off"
exit 0
}
