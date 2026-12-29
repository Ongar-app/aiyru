# Aiyru

Aiyru is a small web service for downloading videos and audio from popular
sites (YouTube, Instagram, TikTok, VK, Facebook and others). It is written in
Rust (axum) and has a web page in Kazakh, Russian and English.

## Running

```
cargo run --release
```

The service needs the `API_URL` environment variable (the address the page is
served at). `API_PORT` defaults to 9000. `ffmpeg` must be on `PATH` to join
separate video and audio streams.

Threads support is written from scratch (neither cobalt nor yt-dlp has it). Meta
sometimes changes the GraphQL query number for Threads posts; set
`THREADS_DOC_ID` in `.env` to override it without a new build.

## Server (Ubuntu)

On a fresh Ubuntu 22.04/24.04 server (for example Oracle Cloud):

```
git clone https://github.com/Ongar-app/aiyru.git ~/aiyru && bash ~/aiyru/deploy/install.sh
```

The script installs ffmpeg, Rust and Caddy, builds Aiyru, writes `~/aiyru/.env`,
starts the `aiyru` systemd service behind Caddy with automatic https and opens
ports 80/443 in iptables. Without an argument the site gets the free address
`<ip-with-dashes>.sslip.io`; pass your own domain (with an A record pointing to
the server) as the first argument instead. The domain is remembered for later
runs, and the free address keeps working next to it.
Run the same script again to update. Cloud firewalls (Oracle Security List)
must allow TCP 80 and 443 too.

## Licence

Aiyru is free software under the **GNU Affero General Public License v3.0**
(see [LICENSE](LICENSE)). If you run a modified version of Aiyru as a network
service, you must offer its users the source code of your version. The page
links to this repository under “Исходный код / Бастапқы код / Source code”.

## Acknowledgements

The download logic of Aiyru was written by studying, and in places closely
following, these projects. We thank their authors.

- **cobalt** by imput — https://github.com/imputnet/cobalt
  Licensed under the GNU Affero General Public License v3.0.
  The service handlers in `src/processing/services/` follow the approach of cobalt's
  `api/src/processing/services/`.
- **yt-dlp** — https://github.com/yt-dlp/yt-dlp
  Released into the public domain under the Unlicense.
  Client settings for YouTube and the TikTok bot-check solution follow yt-dlp
  extractors.

Aiyru is an independent project and is not affiliated with or endorsed by
cobalt, imput or yt-dlp. Site names belong to their owners.
