#!/usr/bin/env bash
# Установка и обновление Aiyru на сервере Ubuntu (проверено на Oracle Cloud, Ubuntu 22.04).
#
#   bash ~/aiyru/deploy/install.sh                 # адрес вида 92-6-101-98.sslip.io
#   bash ~/aiyru/deploy/install.sh aiyru.kz        # свой домен (A-запись на IP сервера)
#
# Свой домен достаточно указать один раз: дальше скрипт берёт его из ~/aiyru/.env.
# Адрес sslip.io при этом тоже остаётся рабочим: на него установлены приложения на телефонах,
# а «Медиатека» и история хранятся в браузере отдельно для каждого адреса.
#
# Скрипт можно запускать повторно: он обновит код, пересоберёт программу и перезапустит её.
# Файл ~/aiyru/.env создаётся один раз и потом не меняется (кроме адреса API_URL).
set -euo pipefail
# Всё тело в фигурных скобках: bash прочитает скрипт целиком до запуска,
# поэтому git pull посреди работы не сломает его.
{

if [ "$(id -u)" = 0 ]; then
  echo "Запустите без sudo, от обычного пользователя (ubuntu)." >&2
  exit 1
fi

REPO_URL="https://github.com/Ongar-app/aiyru.git"
APP_DIR="$HOME/aiyru"
PORT=9010
USER_NAME="$(id -un)"

step() { printf '\n\033[1;32m==> %s\033[0m\n' "$*"; }

PUBLIC_IP="$(curl -4 -fsS -m 15 https://api.ipify.org || true)"
if [ -z "$PUBLIC_IP" ]; then
  echo "Не удалось узнать внешний IP сервера. Ничего не изменено, запустите ещё раз." >&2
  exit 1
fi
FREE_DOMAIN="$(echo "$PUBLIC_IP" | tr . -).sslip.io"

DOMAIN="${1:-}"
if [ -z "$DOMAIN" ] && [ -f "$APP_DIR/.env" ]; then
  DOMAIN="$(sed -n 's#^API_URL=https://\([A-Za-z0-9.-]*\).*#\1#p' "$APP_DIR/.env" | head -1)"
fi
DOMAIN="${DOMAIN:-$FREE_DOMAIN}"
if ! [[ "$DOMAIN" =~ ^[A-Za-z0-9.-]+$ ]]; then
  echo "Укажите только имя сайта, без https:// и косой черты: bash install.sh aiyru.kz" >&2
  exit 1
fi

SITES="$DOMAIN"
if [ "$DOMAIN" != "$FREE_DOMAIN" ]; then
  SITES="$DOMAIN, $FREE_DOMAIN"
  # Без записи DNS сертификат не выдадут. Уже подключённый домен не проверяем: DNS может сбоить.
  if ! sudo grep -qF "$SITES {" /etc/caddy/Caddyfile 2>/dev/null; then
    GOT="$(curl -fsS -m 15 "https://dns.google/resolve?name=$DOMAIN&type=A" | grep -o '"data": *"[0-9.]*"' | grep -o '[0-9][0-9.]*' | tr '\n' ' ' || true)"
    if [ "${GOT% }" != "$PUBLIC_IP" ]; then
      echo "Запись DNS для $DOMAIN ещё не указывает на $PUBLIC_IP (сейчас: ${GOT:-записи нет})." >&2
      echo "Ничего не изменено. Добавьте A-запись, подождите и запустите ещё раз." >&2
      exit 1
    fi
  fi
fi
echo "Адрес сайта: https://$DOMAIN"

step "1/7 Пакеты системы (сборка, OpenSSL, git, ffmpeg, шрифт для субтитров)"
sudo apt-get update -y
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y \
  build-essential pkg-config libssl-dev git curl ffmpeg fonts-dejavu-core python3-venv \
  debian-keyring debian-archive-keyring apt-transport-https gnupg

step "2/7 Caddy (https-сертификат выдаётся сам)"
if ! command -v caddy >/dev/null; then
  curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' \
    | sudo gpg --dearmor --yes -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
  curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' \
    | sudo tee /etc/apt/sources.list.d/caddy-stable.list >/dev/null
  sudo apt-get update -y
  sudo apt-get install -y caddy
fi

# На маленьких машинах (1 ГБ памяти) сборке Rust не хватает памяти: добавляем файл подкачки.
MEM_MB=$(awk '/MemTotal/{print int($2/1024)}' /proc/meminfo)
if [ "$MEM_MB" -lt 3500 ] && [ ! -f /swapfile ]; then
  step "Добавляю файл подкачки 4 ГБ (памяти всего $MEM_MB МБ)"
  sudo fallocate -l 4G /swapfile
  sudo chmod 600 /swapfile
  sudo mkswap /swapfile
  sudo swapon /swapfile
  echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab >/dev/null
fi

step "3/7 Rust"
if [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
# shellcheck disable=SC1091
. "$HOME/.cargo/env"

step "4/7 Код Aiyru"
if [ -d "$APP_DIR/.git" ]; then
  git -C "$APP_DIR" pull --ff-only
else
  git clone "$REPO_URL" "$APP_DIR"
fi

step "5/7 Сборка (первый раз 5–20 минут)"
cd "$APP_DIR"
cargo build --release

step "5+ Озвучка: Piper и голоса (первый раз ~450 МБ)"
# Ошибка здесь не мешает остальному: без голосов кнопка озвучки просто не появится.
(
  set -e
  if [ ! -x "$APP_DIR/piper-venv/bin/python" ]; then
    python3 -m venv "$APP_DIR/piper-venv"
  fi
  "$APP_DIR/piper-venv/bin/pip" install -q --upgrade "piper-tts>=1.3,<2"
  mkdir -p "$APP_DIR/voices"
  HF="https://huggingface.co/rhasspy/piper-voices/resolve/main"
  for v in kk/kk_KZ/issai/high/kk_KZ-issai-high ru/ru_RU/irina/medium/ru_RU-irina-medium ru/ru_RU/dmitri/medium/ru_RU-dmitri-medium \
           ru/ru_RU/denis/medium/ru_RU-denis-medium ru/ru_RU/ruslan/medium/ru_RU-ruslan-medium; do
    name="$(basename "$v")"
    for ext in onnx onnx.json; do
      if [ ! -s "$APP_DIR/voices/$name.$ext" ]; then
        curl -fsSL -o "$APP_DIR/voices/$name.$ext.part" "$HF/$v.$ext"
        mv "$APP_DIR/voices/$name.$ext.part" "$APP_DIR/voices/$name.$ext"
      fi
    done
  done
) || echo "Озвучка не установилась (можно запустить скрипт ещё раз позже)." >&2

step "5+ Текст из видео: распознавание речи faster-whisper (первый раз ~800 МБ)"
(
  set -e
  "$APP_DIR/piper-venv/bin/pip" install -q --upgrade "faster-whisper>=1.1,<2"
  # Казахская модель: Whisper Large-v3 Turbo, дообученная на 1500 часах казахской речи
  # (shyngys879/kazakh-whisper-large-v3-turbo, Apache-2.0), в формате faster-whisper (int8).
  # На казахском ошибок в словах в 10 раз меньше, чем у прежней small, на русском тоже меньше.
  # Файл model.bin проверен: он байт в байт совпадает с нашей собственной конверсией
  # оригинала (ct2-transformers-converter --quantization int8), поэтому берём его по
  # точной версии и сверяем контрольную сумму.
  # Модель качаем обычным curl: так не нужен вход на Hugging Face.
  REPO="https://huggingface.co/d1nagul00/kazakh-whisper-turbo-ct2/resolve/a9c9cf93b8eed200a9b3f8eb5ab8cca3af2aaa8f"
  SUM="e25e148034d904fe85befdf753e682744e5eb95cefc545388d706d2c3315e51b"
  W="$APP_DIR/whisper/kk-turbo"
  mkdir -p "$W"
  for f in config.json preprocessor_config.json tokenizer.json vocabulary.json model.bin; do
    if [ ! -s "$W/$f" ]; then
      curl -fsSL -o "$W/$f.part" "$REPO/$f"
      if [ "$f" = model.bin ] && [ "$(sha256sum "$W/$f.part" | cut -d' ' -f1)" != "$SUM" ]; then
        rm -f "$W/$f.part"
        echo "Модель распознавания скачалась с ошибкой (не совпала контрольная сумма)." >&2
        exit 1
      fi
      mv "$W/$f.part" "$W/$f"
    fi
  done
  # Прежняя модель small больше не нужна: освобождаем ~500 МБ.
  rm -rf "$APP_DIR/whisper/small"
) || echo "Распознавание речи не установилось (можно запустить скрипт ещё раз позже)." >&2

step "6/7 Настройки и автозапуск"
if [ ! -f "$APP_DIR/.env" ]; then
  SECRET="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  cat > "$APP_DIR/.env" <<ENV
# Настройки Aiyru на сервере. Изменить: nano ~/aiyru/.env, потом sudo systemctl restart aiyru
API_URL=https://$DOMAIN
API_PORT=$PORT
API_LISTEN_ADDRESS=127.0.0.1
TRUST_PROXY=1
FFMPEG_PATH=/usr/bin/ffmpeg
BLOCKLIST_PATH=blocked-links.txt
CONTACT_EMAIL=
PREMIUM_MODE=all
PREMIUM_SECRET=$SECRET
FREE_DAILY_LIMIT=30
ANTHROPIC_API_KEY=
ANTHROPIC_MODEL=
# Прокси только для YouTube (облачные адреса YouTube не пускает). Ставит bash ~/aiyru/deploy/warp.sh
# YOUTUBE_PROXY=http://127.0.0.1:8086
ENV
  chmod 600 "$APP_DIR/.env"
fi
touch "$APP_DIR/blocked-links.txt"

sudo tee /etc/systemd/system/aiyru.service >/dev/null <<UNIT
[Unit]
Description=Aiyru
After=network-online.target
Wants=network-online.target

[Service]
User=$USER_NAME
WorkingDirectory=$APP_DIR
ExecStart=$APP_DIR/target/release/aiyru
Restart=always
RestartSec=3
Environment=RUST_LOG=info

[Install]
WantedBy=multi-user.target
UNIT

# Другие сайты этого сервера (например, Qulyp) лежат в /etc/caddy/sites/*.caddy:
# общий Caddyfile переписывается, но всегда подключает их.
sudo mkdir -p /etc/caddy/sites
CADDY_OLD="$(mktemp)"
sudo cat /etc/caddy/Caddyfile >"$CADDY_OLD" 2>/dev/null || true
sudo tee /etc/caddy/Caddyfile >/dev/null <<CADDY
$SITES {
	reverse_proxy 127.0.0.1:$PORT {
		flush_interval -1
	}
}

import /etc/caddy/sites/*.caddy
CADDY
# Caddy общий для всех сайтов сервера: при ошибке возвращаем прежнюю настройку.
if ! CADDY_ERR="$(sudo caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile 2>&1)"; then
  sudo tee /etc/caddy/Caddyfile <"$CADDY_OLD" >/dev/null
  rm -f "$CADDY_OLD"
  echo "Новая настройка Caddy не прошла проверку, прежняя возвращена. Пришлите этот текст:" >&2
  printf '%s\n' "$CADDY_ERR" | tail -5 >&2
  exit 1
fi
rm -f "$CADDY_OLD"
# Адрес запоминаем только после проверки: следующий запуск возьмёт его отсюда.
sed -i "s#^API_URL=.*#API_URL=https://$DOMAIN#" "$APP_DIR/.env"

sudo systemctl daemon-reload
sudo systemctl enable aiyru >/dev/null 2>&1
sudo systemctl restart aiyru
sudo systemctl enable caddy >/dev/null 2>&1
sudo systemctl restart caddy

step "7/7 Порты 80 и 443 в брандмауэре сервера"
for p in 80 443; do
  if ! sudo iptables -C INPUT -p tcp --dport "$p" -j ACCEPT 2>/dev/null; then
    n=$(sudo iptables -L INPUT --line-numbers -n | awk '$2=="REJECT"{print $1; exit}')
    if [ -n "$n" ]; then
      sudo iptables -I INPUT "$n" -p tcp --dport "$p" -j ACCEPT
    else
      sudo iptables -A INPUT -p tcp --dport "$p" -j ACCEPT
    fi
  fi
done
if command -v netfilter-persistent >/dev/null; then
  sudo netfilter-persistent save >/dev/null 2>&1 || true
fi

sleep 2
if curl -fsS -o /dev/null "http://127.0.0.1:$PORT/"; then
  echo
  echo "Готово. Aiyru работает: https://$DOMAIN"
  if [ "$DOMAIN" != "$FREE_DOMAIN" ]; then
    echo "Прежний адрес тоже работает: https://$FREE_DOMAIN"
    echo "Сертификат для нового адреса может готовиться пару минут."
  fi
  echo "Если сайт не открывается, проверьте, что в Oracle открыты порты 80 и 443 (Security List)."
  if ! grep -q '^YOUTUBE_PROXY=' "$APP_DIR/.env"; then
    echo "Если YouTube пишет «запрос от робота», включите WARP: bash ~/aiyru/deploy/warp.sh"
  fi
else
  echo
  echo "Aiyru не отвечает. Посмотрите журнал: sudo journalctl -u aiyru -n 50" >&2
  exit 1
fi
exit 0
}
