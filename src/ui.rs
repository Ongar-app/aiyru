/// Сервисы, для которых уже есть рабочий код скачивания.
const WORKING_SERVICES: &[&str] = &["bilibili", "bluesky", "dailymotion", "facebook", "instagram", "loom", "newgrounds", "ok", "pinterest", "reddit", "rutube", "snapchat", "soundcloud", "streamable", "tiktok", "tumblr", "twitch", "twitter", "vimeo", "vk", "youtube"];

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn get_html_interface(version: &str, api_url: &str, services: &[String], ffmpeg: bool) -> String {
    let mut sorted: Vec<&String> = services.iter().collect();
    sorted.sort();
    let services_html = sorted
        .iter()
        .map(|s| {
            let name = escape_html(s);
            if WORKING_SERVICES.contains(&s.as_str()) {
                format!(r#"<li class="ok">{name} <span class="tag">работает</span></li>"#)
            } else {
                format!(r#"<li class="soon">{name} <span class="tag">скоро</span></li>"#)
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    PAGE.replace("{{VERSION}}", &escape_html(version))
        .replace("{{API_URL}}", &escape_html(api_url))
        .replace("{{COUNT}}", &services.len().to_string())
        .replace("{{SERVICES}}", &services_html)
        .replace("{{FFMPEG}}", if ffmpeg { "true" } else { "false" })
}

const PAGE: &str = r#"<!DOCTYPE html>
<html lang="ru">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>Aiyru Cabinet</title>
    <style>
        * { box-sizing: border-box; }
        body { font-family: system-ui, sans-serif; background: #f5f7fa; margin: 0; color: #1f2937; }
        .header { background: #1e3a5f; color: white; padding: 15px 30px; display: flex; justify-content: space-between; align-items: center; }
        .header-title { font-size: 20px; font-weight: 600; }
        .container { max-width: 900px; margin: 0 auto; padding: 30px; }
        .page-title { font-size: 28px; color: #1e3a5f; margin-top: 0; }
        .card { background: white; padding: 24px; border-radius: 10px; margin-top: 20px; box-shadow: 0 1px 3px rgba(0,0,0,.06); }
        .row { display: flex; gap: 10px; flex-wrap: wrap; }
        input[type=url] { flex: 1 1 400px; padding: 12px 14px; font-size: 16px; border: 1px solid #cbd5e1; border-radius: 8px; }
        input[type=url]:focus { outline: 2px solid #3b82f6; border-color: transparent; }
        button { padding: 12px 22px; font-size: 16px; font-weight: 600; color: white; background: #2563eb; border: none; border-radius: 8px; cursor: pointer; }
        button:hover { background: #1d4ed8; }
        button:disabled { background: #94a3b8; cursor: wait; }
        .options { display: flex; gap: 18px; flex-wrap: wrap; margin-top: 14px; font-size: 15px; }
        .options label { display: flex; gap: 6px; align-items: center; cursor: pointer; }
        select { padding: 6px 8px; font-size: 15px; border-radius: 6px; border: 1px solid #cbd5e1; }
        #result { margin-top: 18px; }
        .msg { padding: 12px 14px; border-radius: 8px; }
        .msg.error { background: #fef2f2; color: #991b1b; }
        .msg.info { background: #eff6ff; color: #1e40af; }
        .msg.ok { background: #f0fdf4; color: #166534; }
        .dl { display: inline-block; margin: 10px 10px 0 0; padding: 10px 18px; background: #16a34a; color: white; text-decoration: none; border-radius: 8px; font-weight: 600; }
        .dl:hover { background: #15803d; }
        .meta { color: #64748b; font-size: 14px; }
        .progress { margin-top: 12px; }
        .bar { height: 10px; background: #e2e8f0; border-radius: 5px; overflow: hidden; }
        .bar > div { height: 100%; width: 0; background: #16a34a; transition: width .5s; }
        .bar > div.busy { background: repeating-linear-gradient(45deg, #16a34a 0 10px, #22c55e 10px 20px); background-size: 28px 28px; animation: move 1s linear infinite; }
        @keyframes move { to { background-position: 28px 0; } }
        .progress.failed p { color: #991b1b; }
        button.dl { border: none; font-size: 16px; cursor: pointer; }
        code { background: #e2e8f0; padding: 1px 5px; border-radius: 4px; }
        ul.services { columns: 3; padding-left: 18px; }
        ul.services li { margin: 4px 0; }
        li.soon { color: #94a3b8; }
        .tag { font-size: 11px; padding: 1px 6px; border-radius: 8px; margin-left: 4px; }
        li.ok .tag { background: #dcfce7; color: #166534; }
        li.soon .tag { background: #f1f5f9; color: #64748b; }
        @media (max-width: 600px) { ul.services { columns: 2; } .container { padding: 16px; } }
    </style>
</head>
<body>
    <div class="header">
        <div class="header-title">Aiyru Cabinet</div>
        <div id="time">00:00</div>
    </div>
    <div class="container">
        <h1 class="page-title">Aiyru Media Downloader</h1>

        <div class="card">
            <form id="form">
                <div class="row">
                    <input id="url" type="url" required placeholder="Вставьте ссылку на видео или пост" autocomplete="off">
                    <button id="go" type="submit">Скачать</button>
                </div>
                <div class="options">
                    <label><input type="radio" name="mode" value="auto" checked> Видео</label>
                    <label><input type="radio" name="mode" value="audio"> Только звук</label>
                    <label><input type="radio" name="mode" value="mute"> Видео без звука</label>
                    <label>Качество
                        <select id="quality">
                            <option value="max">Максимальное</option>
                            <option value="2160">2160p</option>
                            <option value="1440">1440p</option>
                            <option value="1080" selected>1080p</option>
                            <option value="720">720p</option>
                            <option value="480">480p</option>
                            <option value="360">360p</option>
                        </select>
                    </label>
                </div>
            </form>
            <div id="result"></div>
        </div>

        <div class="card">
            <h2>Сервисы ({{COUNT}})</h2>
            <ul class="services">{{SERVICES}}</ul>
        </div>
        <p class="meta">Версия {{VERSION}} · {{API_URL}}</p>
    </div>
    <script>
        function updateTime() {
            const now = new Date();
            const h = String(now.getHours()).padStart(2, '0');
            const m = String(now.getMinutes()).padStart(2, '0');
            document.getElementById('time').textContent = h + ':' + m;
        }
        updateTime();
        setInterval(updateTime, 1000);

        const ERRORS = {
            'error.api.link.missing': 'Вставьте ссылку.',
            'error.api.link.invalid': 'Не удалось распознать ссылку. Список сервисов, которые уже работают, ниже на странице.',
            'error.api.link.unsupported': 'Такой тип ссылки пока не поддерживается.',
            'error.api.service.unsupported': 'Этот сервис отключён.',
            'error.api.service.audio_not_supported': 'Для этого сервиса нельзя скачать только звук.',
            'error.api.content.video.unavailable': 'Сервис не отдал это видео. Посмотрите окно, где запущен Aiyru: там написано, что именно ответил сайт.',
            'error.api.content.post.unavailable': 'Пост удалён или недоступен.',
            'error.api.content.post.age': 'Пост с ограничением 18+, без входа в аккаунт его не скачать.',
            'error.api.content.no_audio': 'В этом посте нет видео, поэтому звук скачать нельзя.',
            'error.api.fetch.short_link': 'Не удалось открыть короткую ссылку. Откройте её в браузере и вставьте полную ссылку.',
            'error.api.fetch.fail': 'Сайт ответил не так, как ожидалось. Посмотрите окно, где запущен Aiyru: там написано, что именно он ответил.',
            'error.api.instagram.blocked': 'Instagram не отдал пост. Он может быть закрытым или 18+, или Instagram временно не пускает гостей. Попробуйте позже; подробности в окне, где запущен Aiyru.',
            'error.api.facebook.login': 'Facebook не показывает это видео без входа в аккаунт. Скорее всего, оно закрытое.',
            'error.api.reddit.blocked': 'Reddit не пустил запрос (часто так бывает с гостями). Попробуйте позже или через другую сеть.',
            'error.api.soundcloud.paid': 'Этот трек на SoundCloud платный: бесплатно доступен только отрывок.',
            'error.api.instagram.story': 'Истории Instagram без входа в аккаунт скачать нельзя.',
            'error.api.content.video.age': 'Видео с ограничением по возрасту, без входа в аккаунт его не скачать.',
            'error.api.content.video.region': 'Видео недоступно в вашей стране.',
            'error.api.content.video.private': 'Это закрытое видео.',
            'error.api.content.video.live': 'Прямые трансляции пока не поддерживаются.',
            'error.api.youtube.blocked': 'YouTube не отдаёт файлы этого видео. Попробуйте через несколько минут.',
            'error.api.youtube.bot_check': 'YouTube решил, что запрос от робота. Попробуйте через пару минут или с другой сети.',
            'error.api.fetch.empty': 'Сервис не отдал файлы для этого видео.',
            'error.api.fetch.critical': 'Не удалось связаться с сервисом. Проверьте интернет и попробуйте ещё раз.',
        };

        const form = document.getElementById('form');
        const btn = document.getElementById('go');
        const result = document.getElementById('result');

        function show(cls, html) {
            result.innerHTML = '<div class="msg ' + cls + '">' + html + '</div>';
        }

        function esc(s) {
            return String(s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
        }

        const FFMPEG = {{FFMPEG}};
        const NO_FFMPEG_HINT = 'Чтобы скачивать в высоком качестве со звуком, установите ffmpeg ' +
            '(в Windows: откройте PowerShell и выполните <code>winget install Gyan.FFmpeg</code>) и перезапустите Aiyru.';

        function button(href, filename, label, slow) {
            return '<a class="dl" href="' + esc(href) + '" download="' + esc(filename) + '"' +
                (slow ? ' data-slow="1"' : '') + '>' + esc(label) + '</a>';
        }

        function tunnelLink(url, filename, label) {
            return button('/tunnel?url=' + encodeURIComponent(url) + '&filename=' + encodeURIComponent(filename), filename, label, false);
        }

        // Кнопка, которая запускает скачивание и склейку на сервере и показывает прогресс.
        const jobs = [];
        function jobButton(job, filename, label) {
            job.filename = filename;
            jobs.push(job);
            return '<button type="button" class="dl job" data-job="' + (jobs.length - 1) + '">' + esc(label) + '</button>' +
                '<div class="progress" hidden><div class="bar"><div></div></div><p class="meta"></p></div>';
        }

        function mb(n) { return (n / 1048576).toFixed(n < 10485760 ? 1 : 0) + ' МБ'; }

        async function runJob(btn) {
            const box = btn.nextElementSibling;
            const bar = box.querySelector('.bar > div');
            const text = box.querySelector('p');
            btn.disabled = true;
            box.hidden = false;
            text.textContent = 'Начинаю…';
            let id;
            try {
                const res = await fetch('/merge/start', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify(jobs[btn.dataset.job]),
                });
                const raw = await res.text();
                let data;
                try { data = JSON.parse(raw); } catch (_) {
                    console.error('merge/start:', res.status, raw);
                    throw new Error('Сервер ответил ошибкой (' + res.status + '). Посмотрите окно Aiyru.');
                }
                if (!data.id) throw new Error(data.error || 'Не удалось начать.');
                id = data.id;
            } catch (err) {
                text.textContent = err.message || 'Сервер не отвечает.';
                btn.disabled = false;
                return;
            }
            const started = Date.now();
            while (true) {
                await new Promise(r => setTimeout(r, 1000));
                let st;
                try { st = await (await fetch('/merge/status?id=' + id)).json(); } catch (_) { continue; }
                const secs = Math.round((Date.now() - started) / 1000);
                if (st.stage === 'downloading') {
                    if (st.total > 0) {
                        const pct = Math.min(100, Math.round(st.done * 100 / st.total));
                        bar.style.width = pct + '%';
                        text.textContent = 'Скачано ' + mb(st.done) + ' из ' + mb(st.total) + ' (' + pct + '%)';
                    } else {
                        bar.style.width = '100%';
                        bar.classList.add('busy');
                        text.textContent = 'Скачиваю… ' + mb(st.done) + ', прошло ' + secs + ' с';
                    }
                } else if (st.stage === 'merging') {
                    bar.style.width = '100%';
                    text.textContent = 'Склеиваю видео и звук…';
                } else if (st.stage === 'ready') {
                    bar.style.width = '100%';
                    bar.classList.remove('busy');
                    text.textContent = 'Готово! Файл сохраняется в загрузки браузера.';
                    window.location.href = '/merge/file?id=' + id;
                    btn.disabled = false;
                    return;
                } else {
                    bar.classList.remove('busy');
                    box.classList.add('failed');
                    text.textContent = st.error || 'Не получилось.';
                    btn.disabled = false;
                    return;
                }
            }
        }

        function audioName(filename) {
            return filename.replace(/\.[^.]+$/, '') + '.m4a';
        }

        const KIND_LABEL = { video: 'Видео', photo: 'Фото', audio: 'Звук' };

        function isPhoto(filename) {
            return /\.(jpe?g|png|webp|heic|gif)$/i.test(filename);
        }

        function render(data, mode) {
            if (!data || data.status === 'error') {
                const code = data && data.error && data.error.code;
                show('error', esc(ERRORS[code] || ('Ошибка: ' + (code || 'неизвестная'))));
                return;
            }

            if (data.audioOnly) mode = 'audio';

            // В посте несколько файлов: по кнопке на каждый.
            if (data.status === 'picker' && Array.isArray(data.picker)) {
                const buttons = data.picker.map((item, i) =>
                    tunnelLink(item.url, item.filename || ('file_' + (i + 1)),
                        (KIND_LABEL[item.type] || 'Файл') + ' ' + (i + 1))).join('');
                show('ok', 'В посте несколько файлов, скачайте нужные.<br>' + buttons);
                return;
            }
            const filename = data.filename || (data.output && data.output.filename) || 'file';
            let urls = data.url !== undefined ? data.url : data.tunnel;
            if (!Array.isArray(urls)) urls = [urls];
            urls = urls.filter(Boolean);
            if (urls.length === 0) {
                show('error', 'Сервис не отдал файлы для этого видео.');
                return;
            }

            // YouTube отдаёт видео только плейлистом HLS: собрать его может только ffmpeg.
            if (data.hls) {
                const name = mode === 'audio' ? audioName(filename) : filename;
                const label = mode === 'audio' ? 'Скачать звук' : (mode === 'mute' ? 'Скачать видео без звука' : 'Скачать видео со звуком');
                if (FFMPEG) {
                    show('ok', 'Готово. Скачивание длинного видео может занять несколько минут.<br>' +
                        jobButton({ hls: urls[0], mode: mode === 'auto' ? 'video' : mode }, name, label));
                } else {
                    show('info', 'Для этого видео нужен ffmpeg. ' + NO_FFMPEG_HINT);
                }
                return;
            }

            // Картинка и звук пришли отдельно.
            if (urls.length >= 2) {
                if (FFMPEG) {
                    show('ok', 'Готово. Скачивание длинного видео может занять несколько минут.<br>' +
                        jobButton({ video: urls[0], audio: urls[1] }, filename, 'Скачать видео со звуком'));
                } else if (data.progressive) {
                    show('info', 'Видео со звуком доступно в обычном качестве.<br>' +
                        tunnelLink(data.progressive.url, data.progressive.filename, 'Скачать видео со звуком') +
                        '<p class="meta">' + NO_FFMPEG_HINT + '</p>');
                } else {
                    show('info', NO_FFMPEG_HINT);
                }
                return;
            }

            if (isPhoto(filename)) {
                show('ok', 'Готово.<br>' + tunnelLink(urls[0], filename, 'Скачать фото'));
            } else if (/\.mp3$/i.test(filename)) {
                // Сервис отдал сразу музыку (mp3): склеивать нечего.
                show('ok', 'Готово.<br>' + tunnelLink(urls[0], filename, 'Скачать звук'));
            } else if (mode === 'audio') {
                const name = audioName(filename);
                show('ok', 'Готово.<br>' + (FFMPEG ? jobButton({ audio: urls[0] }, name, 'Скачать звук') : tunnelLink(urls[0], name, 'Скачать звук')));
            } else if (mode === 'mute') {
                show('ok', 'Готово.<br>' + (FFMPEG ? jobButton({ video: urls[0] }, filename, 'Скачать видео без звука') : tunnelLink(urls[0], filename, 'Скачать видео без звука')));
            } else {
                show('ok', 'Готово.<br>' + tunnelLink(urls[0], filename, 'Скачать видео'));
            }
        }

        result.addEventListener('click', (e) => {
            const btn = e.target.closest('button.job');
            if (btn && !btn.disabled) runJob(btn);
        });

        form.addEventListener('submit', async (e) => {
            e.preventDefault();
            const url = document.getElementById('url').value.trim();
            if (!url) { show('error', ERRORS['error.api.link.missing']); return; }
            const mode = form.querySelector('input[name=mode]:checked').value;
            btn.disabled = true;
            btn.textContent = 'Ищу…';
            show('info', 'Получаю файлы…');
            try {
                const res = await fetch('/', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json', 'Accept': 'application/json' },
                    body: JSON.stringify({
                        url: url,
                        downloadMode: mode,
                        videoQuality: document.getElementById('quality').value,
                    }),
                });
                let data = null;
                try { data = await res.json(); } catch (_) {}
                render(data, mode);
            } catch (err) {
                show('error', 'Сервер не отвечает. Проверьте, что Aiyru запущен.');
            } finally {
                btn.disabled = false;
                btn.textContent = 'Скачать';
            }
        });
    </script>
</body>
</html>"#;
