// ---------- Монтаж (Премиум): один ролик из кусков разных видео ----------
// Список фрагментов хранится в браузере (localStorage), сервер получает его целиком
// и сам собирает ролик: /montage/start → /montage/status → /montage/file.

const MT = {
ru: {
    title: '🎬 Монтаж',
    lead: 'Соберите один ролик из кусков разных видео: добавьте ссылки, обрежьте каждую и расставьте по порядку.',
    premiumOnly: 'Монтаж доступен в Премиуме.',
    addPh: 'Ссылка на видео (можно несколько)',
    add: '＋ Добавить',
    empty: 'Пока пусто. Вставьте ссылку на видео из YouTube, TikTok, Instagram или другого сервиса.',
    loading: 'Получаю сведения о видео…',
    whole: 'целиком',
    unknownLen: 'длина неизвестна, укажите конец',
    trim: '✂ Обрезать', done: 'Готово',
    up: 'Выше', down: 'Ниже', del: 'Убрать', drag: 'Перетащите, чтобы поменять порядок',
    startHere: '⟦ Начало здесь', endHere: 'Конец здесь ⟧', playPart: '▶ Проиграть фрагмент',
    start: 'Начало', end: 'Конец', endPh: 'до конца',
    volume: 'Звук фрагмента', mute: 'без звука',
    noPreview: 'Это видео нельзя открыть в браузере: ниже кадры начала и конца.',
    silentPreview: 'Просмотр без звука, в ролике звук будет.',
    total: 'Длина ролика: {0}',
    format: 'Формат', f169: '16:9 обычное', f916: '9:16 Reels, Shorts, TikTok', f11: '1:1 квадрат',
    fit: 'Если кадр другой формы', fitBlur: 'размытый фон', fitCrop: 'обрезать края', fitPad: 'чёрные поля',
    quality: 'Качество',
    name: 'Название файла', namePh: 'мой-ролик',
    render: '🎬 Собрать ролик',
    tooLong: 'Ролик длиннее 30 минут: сократите фрагменты.',
    max: 'Не больше {0} фрагментов.',
    queued: 'Жду очереди на сервере…',
    preparing: 'Готовлю фрагмент {0} из {1}…',
    rendering: 'Монтирую фрагмент {0} из {1}: {2}%',
    joining: 'Склеиваю ролик…',
    take: 'Забираю ролик: {0} из {1} ({2}%)',
    ready: 'Ролик готов и сохранён в загрузки.',
    again: 'Сохранить ещё раз',
    failed: 'Не получилось собрать ролик.',
    toMontage: '🎬 В монтаж',
    added: 'Добавлено в монтаж ({0}).',
    open: 'Открыть монтаж',
    clear: 'Очистить всё', clearAsk: 'Убрать все фрагменты?',
    nav: 'Монтаж',
},
kk: {
    title: '🎬 Монтаж',
    lead: 'Әртүрлі бейнелердің үзінділерінен бір ролик құрастырыңыз: сілтемелерді қосып, әрқайсысын қиып, ретін қойыңыз.',
    premiumOnly: 'Монтаж Премиумда қолжетімді.',
    addPh: 'Бейне сілтемесі (бірнешеу болады)',
    add: '＋ Қосу',
    empty: 'Әзірге бос. YouTube, TikTok, Instagram немесе басқа сервистегі бейне сілтемесін қойыңыз.',
    loading: 'Бейне туралы мәлімет алынуда…',
    whole: 'толық',
    unknownLen: 'ұзақтығы белгісіз, соңын көрсетіңіз',
    trim: '✂ Қию', done: 'Дайын',
    up: 'Жоғары', down: 'Төмен', del: 'Алып тастау', drag: 'Ретін өзгерту үшін сүйреңіз',
    startHere: '⟦ Басы осында', endHere: 'Соңы осында ⟧', playPart: '▶ Үзіндіні ойнату',
    start: 'Басы', end: 'Соңы', endPh: 'соңына дейін',
    volume: 'Үзінді дыбысы', mute: 'дыбыссыз',
    noPreview: 'Бұл бейнені браузерде ашу мүмкін емес: төменде басы мен соңының кадрлары.',
    silentPreview: 'Қарау дыбыссыз, роликте дыбыс болады.',
    total: 'Ролик ұзақтығы: {0}',
    format: 'Пішім', f169: '16:9 кәдімгі', f916: '9:16 Reels, Shorts, TikTok', f11: '1:1 шаршы',
    fit: 'Кадр пішіні басқа болса', fitBlur: 'бұлыңғыр фон', fitCrop: 'шетін қию', fitPad: 'қара жолақтар',
    quality: 'Сапа',
    name: 'Файл атауы', namePh: 'менің-роликім',
    render: '🎬 Роликті құрастыру',
    tooLong: 'Ролик 30 минуттан ұзын: үзінділерді қысқартыңыз.',
    max: '{0} үзіндіден артық емес.',
    queued: 'Серверде кезек күтілуде…',
    preparing: '{1} үзіндінің {0}-і дайындалуда…',
    rendering: '{1} үзіндінің {0}-і өңделуде: {2}%',
    joining: 'Ролик біріктірілуде…',
    take: 'Ролик алынуда: {0} / {1} ({2}%)',
    ready: 'Ролик дайын, жүктеулерге сақталды.',
    again: 'Қайта сақтау',
    failed: 'Роликті құрастыру мүмкін болмады.',
    toMontage: '🎬 Монтажға',
    added: 'Монтажға қосылды ({0}).',
    open: 'Монтажды ашу',
    clear: 'Барлығын тазалау', clearAsk: 'Барлық үзінділерді алып тастау керек пе?',
    nav: 'Монтаж',
},
en: {
    title: '🎬 Montage',
    lead: 'Make one video from pieces of different videos: add links, trim each one and put them in order.',
    premiumOnly: 'Montage is part of Premium.',
    addPh: 'Video link (several are fine)',
    add: '＋ Add',
    empty: 'Nothing here yet. Paste a link to a video from YouTube, TikTok, Instagram or another service.',
    loading: 'Getting video details…',
    whole: 'whole',
    unknownLen: 'length unknown, set the end',
    trim: '✂ Trim', done: 'Done',
    up: 'Up', down: 'Down', del: 'Remove', drag: 'Drag to reorder',
    startHere: '⟦ Start here', endHere: 'End here ⟧', playPart: '▶ Play the piece',
    start: 'Start', end: 'End', endPh: 'to the end',
    volume: 'Piece sound', mute: 'muted',
    noPreview: 'This video can\'t be opened in the browser: below are the first and last frames.',
    silentPreview: 'Preview has no sound, the result will.',
    total: 'Video length: {0}',
    format: 'Format', f169: '16:9 landscape', f916: '9:16 Reels, Shorts, TikTok', f11: '1:1 square',
    fit: 'If the frame has another shape', fitBlur: 'blurred background', fitCrop: 'crop edges', fitPad: 'black bars',
    quality: 'Quality',
    name: 'File name', namePh: 'my-video',
    render: '🎬 Make the video',
    tooLong: 'The video is longer than 30 minutes: shorten the pieces.',
    max: 'At most {0} pieces.',
    queued: 'Waiting in the server queue…',
    preparing: 'Preparing piece {0} of {1}…',
    rendering: 'Editing piece {0} of {1}: {2}%',
    joining: 'Joining the video…',
    take: 'Downloading: {0} of {1} ({2}%)',
    ready: 'The video is ready and saved to downloads.',
    again: 'Save again',
    failed: 'Could not make the video.',
    toMontage: '🎬 To montage',
    added: 'Added to montage ({0}).',
    open: 'Open montage',
    clear: 'Clear all', clearAsk: 'Remove all pieces?',
    nav: 'Montage',
},
};
function mt(key, ...args) {
    let s = (MT[LANG] || MT.ru)[key];
    if (s === undefined) s = MT.ru[key];
    return String(s).replace(/\{(\d)\}/g, (_, i) => args[i]);
}

const Montage = (() => {
    const KEY = 'aiyru.montage';
    const MAX = 30, MAX_TOTAL = 30 * 60;
    let S = load();
    // Сведения, которые быстро устаревают (ссылки для просмотра): только в памяти.
    const info = {};
    let openId = null, busy = false;

    function load() {
        try {
            const s = JSON.parse(localStorage.getItem(KEY));
            if (s && Array.isArray(s.clips)) return s;
        } catch (_) {}
        return { clips: [], format: '16:9', fit: 'blur', quality: '720', name: '' };
    }
    function save() { try { localStorage.setItem(KEY, JSON.stringify(S)); } catch (_) {} }
    function uid() { return Math.random().toString(36).slice(2, 10); }
    function clock(s) {
        if (s == null || !isFinite(s)) return '?';
        s = Math.max(0, s);
        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), sec = s % 60;
        const ss = (sec < 10 ? '0' : '') + sec.toFixed(1).replace(/\.0$/, '');
        return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + ss;
    }
    function parseTime(v) {
        v = String(v || '').trim().replace(',', '.');
        if (!v) return null;
        const parts = v.split(':').map(Number);
        if (parts.some(x => !isFinite(x) || x < 0)) return NaN;
        return parts.reduce((a, x) => a * 60 + x, 0);
    }
    // Длина фрагмента в ролике: до конца или до конца видео.
    function len(c) {
        const end = c.end != null ? c.end : c.duration;
        return end != null ? Math.max(0, end - (c.start || 0)) : null;
    }
    function total() { return S.clips.reduce((a, c) => a + (len(c) || 0), 0); }

    async function probe(c) {
        info[c.id] = { loading: true };
        draw();
        try {
            const res = await fetch('/montage/probe', {
                method: 'POST', headers: planHeaders({ 'Content-Type': 'application/json' }), body: JSON.stringify({ link: c.link }),
            });
            const d = await res.json();
            if (d.status !== 'ok') throw new Error(d.error || mt('failed'));
            info[c.id] = { preview: d.preview, silent: d.previewSilent, frames: d.frames };
            if (d.title && !c.title) c.title = d.title;
            if (d.duration) c.duration = d.duration;
            if (c.end != null && c.duration && c.end > c.duration) c.end = null;
            save();
        } catch (err) {
            info[c.id] = { error: err.message };
        }
        draw();
    }

    function add(links, title) {
        let n = 0;
        for (const link of links) {
            if (S.clips.length >= MAX) break;
            const c = { id: uid(), link, title: links.length === 1 ? (title || '') : '', start: 0, end: null, volume: 1 };
            S.clips.push(c);
            n++;
            probe(c);
        }
        save();
        draw();
        return n;
    }

    function move(i, j) {
        if (j < 0 || j >= S.clips.length || i === j) return;
        const [c] = S.clips.splice(i, 1);
        S.clips.splice(j, 0, c);
        save();
        draw();
    }

    // ---------- отрисовка ----------
    const COLORS = ['#7C5CFF', '#0BB5D4', '#F0567A', '#F59E0B', '#22C55E', '#3B82F6', '#EC4899', '#14B8A6'];
    function stripHtml() {
        const sum = total();
        if (!S.clips.length) return '';
        const blocks = S.clips.map((c, i) => {
            const l = len(c);
            const w = sum > 0 && l ? Math.max(2, l / sum * 100) : 100 / S.clips.length;
            return '<button type="button" class="mt-blk" data-open="' + c.id + '" style="flex-basis:' + w.toFixed(2) + '%;--c:' + COLORS[i % COLORS.length] + '" title="' +
                esc((c.title || shortLink(c.link)) + ' · ' + clock(l)) + '">' + (i + 1) + '</button>';
        }).join('');
        return '<div class="mt-tl"><div class="mt-row">' + blocks + '</div><div class="mt-total">' + esc(mt('total', clock(sum))) + '</div></div>';
    }

    function clipHtml(c, i) {
        const inf = info[c.id] || {};
        const l = len(c);
        const range = (c.start ? clock(c.start) : '0:00') + '–' + (c.end != null ? clock(c.end) : (c.duration ? clock(c.duration) : '…'));
        const meta = inf.loading ? mt('loading') : inf.error ? '⚠ ' + inf.error :
            (c.end == null && c.start === 0 && c.duration ? mt('whole') + ' · ' + clock(c.duration) :
             l != null ? range + ' · ' + clock(l) : mt('unknownLen')) + (c.volume === 0 ? ' · 🔇' : '');
        const open = openId === c.id;
        return '<li class="mt-clip' + (open ? ' open' : '') + '" data-id="' + c.id + '" style="--c:' + COLORS[i % COLORS.length] + '">' +
            '<div class="mt-head">' +
                '<span class="mt-grip" data-grip title="' + esc(mt('drag')) + '">⠿</span>' +
                '<b class="mt-n">' + (i + 1) + '</b>' +
                '<div class="mt-name"><div class="mt-t">' + esc(c.title || shortLink(c.link)) + '</div><div class="meta' + (inf.error ? ' mt-err' : '') + '">' + esc(meta) + '</div></div>' +
                '<button type="button" class="mt-ic mt-trim" data-act="trim">' + esc(open ? mt('done') : mt('trim')) + '</button>' +
                '<button type="button" class="mt-ic" data-act="up" title="' + esc(mt('up')) + '"' + (i === 0 ? ' disabled' : '') + '>↑</button>' +
                '<button type="button" class="mt-ic" data-act="down" title="' + esc(mt('down')) + '"' + (i === S.clips.length - 1 ? ' disabled' : '') + '>↓</button>' +
                '<button type="button" class="mt-ic" data-act="del" title="' + esc(mt('del')) + '">✕</button>' +
            '</div>' + (open ? trimHtml(c, inf) : '') + '</li>';
    }

    function frameSrc(inf, t) {
        return '/montage/frame?url=' + encodeURIComponent(inf.frames) + '&t=' + (t || 0).toFixed(2) + '&code=' + encodeURIComponent(premiumCode());
    }

    function trimHtml(c, inf) {
        const d = c.duration || Math.max(c.end || 0, (c.start || 0) + 60);
        const view = inf.preview
            ? '<video class="mt-video" playsinline controls preload="metadata" src="/montage/media?url=' + esc(encodeURIComponent(inf.preview)) + '"></video>' +
              (inf.silent ? '<p class="meta">' + esc(mt('silentPreview')) + '</p>' : '')
            : inf.frames
                ? '<p class="meta">' + esc(mt('noPreview')) + '</p><div class="mt-frames"><img alt="" data-f="start" src="' + esc(frameSrc(inf, c.start)) + '"><img alt="" data-f="end" src="' +
                  esc(frameSrc(inf, Math.max(0, (c.end != null ? c.end : d) - 0.2))) + '"></div>'
                : '';
        const step = d > 600 ? 1 : 0.1;
        return '<div class="mt-trimbox">' + view +
            '<div class="mt-range" style="--a:' + ((c.start || 0) / d * 100) + '%;--b:' + ((c.end != null ? c.end : d) / d * 100) + '%">' +
                '<input type="range" data-r="start" min="0" max="' + d.toFixed(2) + '" step="' + step + '" value="' + (c.start || 0) + '">' +
                '<input type="range" data-r="end" min="0" max="' + d.toFixed(2) + '" step="' + step + '" value="' + (c.end != null ? c.end : d) + '">' +
            '</div>' +
            '<div class="row mt-times">' +
                '<label>' + esc(mt('start')) + ' <input class="mt-time" data-t="start" value="' + esc(clock(c.start || 0)) + '" inputmode="decimal"></label>' +
                '<label>' + esc(mt('end')) + ' <input class="mt-time" data-t="end" value="' + (c.end != null ? esc(clock(c.end)) : '') + '" placeholder="' + esc(mt('endPh')) + '" inputmode="decimal"></label>' +
            '</div>' +
            (inf.preview ? '<div class="row mt-btns"><button type="button" class="btn btn-plain" data-act="here-start">' + esc(mt('startHere')) + '</button>' +
                '<button type="button" class="btn btn-plain" data-act="here-end">' + esc(mt('endHere')) + '</button>' +
                '<button type="button" class="btn btn-plain" data-act="play">' + esc(mt('playPart')) + '</button></div>' : '') +
            '<label class="mt-vol">' + esc(mt('volume')) + ' <input type="range" data-act="vol" min="0" max="2" step="0.05" value="' + (c.volume != null ? c.volume : 1) + '">' +
                ' <span>' + (c.volume === 0 ? esc(mt('mute')) : Math.round((c.volume != null ? c.volume : 1) * 100) + '%') + '</span></label>' +
        '</div>';
    }

    function radios(name, value, opts) {
        return '<div class="seg mt-seg">' + opts.map(([v, label]) =>
            '<label><input type="radio" name="mt-' + name + '" value="' + v + '"' + (v === value ? ' checked' : '') + '>' + esc(label) + '</label>').join('') + '</div>';
    }

    function draw() {
        const page = $('montage-page');
        if (!page || $('view-montage').hidden) return;
        // Пока идёт сборка или открыт плеер обрезки, страницу целиком не перерисовываем.
        const prog = page.querySelector('.mt-progress');
        const keepProg = prog && busy ? prog.outerHTML : (prog ? prog.outerHTML : '');
        const video = page.querySelector('.mt-video');
        const vt = video ? video.currentTime : 0;
        page.innerHTML =
            '<h2>' + esc(mt('title')) + (isPremium() ? '' : ' 👑') + '</h2>' +
            '<p class="para">' + esc(mt('lead')) + '</p>' +
            (isPremium() ? '' : '<p class="msg info">' + esc(mt('premiumOnly')) + ' <a href="/premium" data-nav="premium">' + esc(t('navPremium')) + '</a></p>') +
            '<form class="row mt-add" id="mt-add"><input id="mt-link" type="text" autocomplete="off" autocapitalize="off" spellcheck="false" inputmode="url" placeholder="' + esc(mt('addPh')) + '">' +
                '<button class="btn btn-main" type="submit"><span>' + esc(mt('add')) + '</span></button></form>' +
            stripHtml() +
            (S.clips.length ? '<ol class="mt-list" id="mt-list">' + S.clips.map(clipHtml).join('') + '</ol>' : '<p class="meta mt-empty">' + esc(mt('empty')) + '</p>') +
            (S.clips.length ? '<div class="mt-opts">' +
                '<div class="mt-opt"><span class="meta">' + esc(mt('format')) + '</span>' + radios('format', S.format, [['16:9', mt('f169')], ['9:16', mt('f916')], ['1:1', mt('f11')]]) + '</div>' +
                '<div class="mt-opt"><span class="meta">' + esc(mt('fit')) + '</span>' + radios('fit', S.fit, [['blur', mt('fitBlur')], ['crop', mt('fitCrop')], ['pad', mt('fitPad')]]) + '</div>' +
                '<div class="mt-opt"><span class="meta">' + esc(mt('quality')) + '</span>' + radios('quality', S.quality, [['720', '720p'], ['1080', '1080p']]) + '</div>' +
                '<label class="mt-opt"><span class="meta">' + esc(mt('name')) + '</span><input id="mt-name" class="mt-time mt-namein" value="' + esc(S.name || '') + '" placeholder="' + esc(mt('namePh')) + '"></label>' +
            '</div>' +
            '<div class="row mt-go"><button type="button" class="btn btn-main" id="mt-render"' + (busy ? ' disabled' : '') + '><span>' + esc(mt('render')) + '</span></button>' +
                '<button type="button" class="btn btn-plain" id="mt-clear"' + (busy ? ' disabled' : '') + '>' + esc(mt('clear')) + '</button></div>' : '') +
            (keepProg || '<div class="mt-progress progress" hidden><div class="bar-p"><div></div></div><p class="meta"></p></div>');
        const v2 = page.querySelector('.mt-video');
        if (v2 && vt) v2.addEventListener('loadedmetadata', () => { v2.currentTime = vt; }, { once: true });
    }

    function clipOf(el) {
        const li = el.closest('.mt-clip');
        return li ? S.clips.find(c => c.id === li.dataset.id) : null;
    }
    function setTimes(c, start, end, redraw) {
        const d = c.duration;
        if (start != null && isFinite(start)) c.start = Math.max(0, d ? Math.min(start, d - 0.3) : start);
        if (end !== undefined) c.end = end == null || !isFinite(end) ? null : (d && end >= d - 0.05 ? null : Math.max(end, c.start + 0.3));
        if (c.end != null && c.end <= c.start + 0.3) c.end = c.start + 0.3;
        save();
        if (redraw) draw(); else refreshClip(c);
    }
    // Лёгкое обновление одной строки, без пересоздания плеера.
    function refreshClip(c) {
        const li = document.querySelector('.mt-clip[data-id="' + c.id + '"]');
        if (!li) return;
        const i = S.clips.indexOf(c);
        const tmp = document.createElement('div');
        tmp.innerHTML = clipHtml(c, i);
        li.querySelector('.mt-head .meta').textContent = tmp.querySelector('.mt-head .meta').textContent;
        const d = c.duration || Math.max(c.end || 0, c.start + 60);
        const r = li.querySelector('.mt-range');
        if (r) {
            r.style.setProperty('--a', (c.start / d * 100) + '%');
            r.style.setProperty('--b', ((c.end != null ? c.end : d) / d * 100) + '%');
            r.querySelector('[data-r=start]').value = c.start;
            r.querySelector('[data-r=end]').value = c.end != null ? c.end : d;
        }
        const ts = li.querySelector('[data-t=start]'), te = li.querySelector('[data-t=end]');
        if (ts && document.activeElement !== ts) ts.value = clock(c.start);
        if (te && document.activeElement !== te) te.value = c.end != null ? clock(c.end) : '';
        const inf = info[c.id] || {};
        li.querySelectorAll('.mt-frames img').forEach(img => {
            const t0 = img.dataset.f === 'start' ? c.start : Math.max(0, (c.end != null ? c.end : d) - 0.2);
            clearTimeout(img._t);
            img._t = setTimeout(() => { img.src = frameSrc(inf, t0); }, 500);
        });
        const strip = document.querySelector('#montage-page .mt-tl');
        if (strip) strip.outerHTML = stripHtml();
    }

    // ---------- события ----------
    document.addEventListener('submit', e => {
        if (e.target.id !== 'mt-add') return;
        e.preventDefault();
        const input = $('mt-link');
        const links = linksFrom(input.value);
        if (!links.length) { input.focus(); return; }
        if (S.clips.length + links.length > MAX) show2(mt('max', MAX));
        add(links);
        input.value = '';
    });
    document.addEventListener('click', e => {
        const page = $('montage-page');
        if (!page || !page.contains(e.target)) return;
        const blk = e.target.closest('[data-open]');
        if (blk) {
            openId = blk.dataset.open;
            draw();
            const li = page.querySelector('.mt-clip[data-id="' + openId + '"]');
            if (li) li.scrollIntoView({ behavior: 'smooth', block: 'center' });
            return;
        }
        if (e.target.closest('#mt-render')) { render(); return; }
        if (e.target.closest('#mt-clear')) {
            if (confirmClear()) { S.clips = []; openId = null; save(); draw(); }
            return;
        }
        const b = e.target.closest('[data-act]');
        if (!b || b.tagName === 'INPUT') return;
        const c = clipOf(b);
        if (!c) return;
        const i = S.clips.indexOf(c);
        const video = b.closest('.mt-clip').querySelector('.mt-video');
        switch (b.dataset.act) {
            case 'trim':
                openId = openId === c.id ? null : c.id;
                draw();
                if (openId && !info[c.id]) probe(c);
                break;
            case 'up': move(i, i - 1); break;
            case 'down': move(i, i + 1); break;
            case 'del':
                S.clips.splice(i, 1);
                if (openId === c.id) openId = null;
                save(); draw();
                break;
            case 'here-start': if (video) setTimes(c, video.currentTime); break;
            case 'here-end': if (video) setTimes(c, null, video.currentTime); break;
            case 'play':
                if (!video) break;
                video.currentTime = c.start;
                video.play();
                video.ontimeupdate = () => {
                    const end = c.end != null ? c.end : c.duration;
                    if (end != null && video.currentTime >= end) { video.pause(); video.ontimeupdate = null; }
                };
                break;
        }
    });
    document.addEventListener('input', e => {
        const page = $('montage-page');
        if (!page || !page.contains(e.target)) return;
        const el = e.target;
        if (el.name && el.name.startsWith('mt-')) { S[el.name.slice(3)] = el.value; save(); return; }
        if (el.id === 'mt-name') { S.name = el.value; save(); return; }
        const c = clipOf(el);
        if (!c) return;
        if (el.dataset.r) {
            const v = Number(el.value);
            const video = el.closest('.mt-clip').querySelector('.mt-video');
            if (el.dataset.r === 'start') setTimes(c, Math.min(v, (c.end != null ? c.end : c.duration || v + 1) - 0.3));
            else setTimes(c, null, Math.max(v, c.start + 0.3));
            if (video) video.currentTime = el.dataset.r === 'start' ? c.start : (c.end != null ? c.end : v);
        } else if (el.dataset.act === 'vol') {
            c.volume = Number(el.value);
            el.nextElementSibling.textContent = c.volume === 0 ? mt('mute') : Math.round(c.volume * 100) + '%';
            save();
            refreshClip(c);
        }
    });
    document.addEventListener('change', e => {
        const el = e.target;
        if (el.name && el.name.startsWith('mt-') && $('montage-page').contains(el)) { S[el.name.slice(3)] = el.value; save(); return; }
        if (!el.classList || !el.classList.contains('mt-time') || !el.dataset.t) return;
        const c = clipOf(el);
        if (!c) return;
        const v = parseTime(el.value);
        if (Number.isNaN(v)) { refreshClip(c); return; }
        if (el.dataset.t === 'start') setTimes(c, v || 0);
        else setTimes(c, null, v);
        refreshClip(c);
    });

    // Перетаскивание за ⠿: работает и пальцем, и мышью.
    let drag = null;
    document.addEventListener('pointerdown', e => {
        const grip = e.target.closest('[data-grip]');
        if (!grip || busy) return;
        const li = grip.closest('.mt-clip');
        e.preventDefault();
        grip.setPointerCapture(e.pointerId);
        drag = { li, from: [...li.parentElement.children].indexOf(li), y: e.clientY };
        li.classList.add('drag');
    });
    document.addEventListener('pointermove', e => {
        if (!drag) return;
        const list = drag.li.parentElement;
        drag.li.style.transform = 'translateY(' + (e.clientY - drag.y) + 'px)';
        const others = [...list.children].filter(x => x !== drag.li);
        let to = others.findIndex(x => { const r = x.getBoundingClientRect(); return e.clientY < r.top + r.height / 2; });
        if (to < 0) to = others.length;
        others.forEach((x, k) => x.classList.toggle('drop-before', k === to));
        list.classList.toggle('drop-end', to === others.length);
        drag.to = to;
    });
    function endDrag() {
        if (!drag) return;
        const { from, to } = drag;
        drag = null;
        if (to !== undefined && to !== from) move(from, to); else draw();
    }
    document.addEventListener('pointerup', endDrag);
    document.addEventListener('pointercancel', endDrag);

    function confirmClear() {
        // Без системного окна подтверждения: второе нажатие в течение 3 секунд.
        const b = $('mt-clear');
        if (b.dataset.sure) return true;
        b.dataset.sure = '1';
        b.textContent = mt('clearAsk');
        setTimeout(() => { if (b.isConnected) { delete b.dataset.sure; b.textContent = mt('clear'); } }, 3000);
        return false;
    }
    function show2(msg) {
        const box = $('montage-page').querySelector('.mt-progress');
        box.hidden = false;
        box.classList.add('failed');
        box.querySelector('p').textContent = msg;
    }

    // ---------- сборка ----------
    async function render() {
        if (busy || !S.clips.length) return;
        if (total() > MAX_TOTAL) { show2(mt('tooLong')); return; }
        busy = true;
        const page = $('montage-page');
        const box = page.querySelector('.mt-progress');
        const bar = box.querySelector('.bar-p > div');
        const text = box.querySelector('p');
        box.hidden = false;
        box.classList.remove('failed');
        bar.style.width = '0%';
        text.textContent = t('pStart');
        $('mt-render').disabled = true;
        const name = (S.name || '').trim() || 'aiyru-montage';
        const body = {
            clips: S.clips.map(c => ({ link: c.link, start: c.start || 0, end: c.end, volume: c.volume != null ? c.volume : 1 })),
            format: S.format, fit: S.fit, quality: S.quality, filename: name,
        };
        const finish = () => { busy = false; const r = $('mt-render'); if (r) r.disabled = false; const c = $('mt-clear'); if (c) c.disabled = false; };
        let id;
        try {
            const res = await fetch('/montage/start', { method: 'POST', headers: planHeaders({ 'Content-Type': 'application/json' }), body: JSON.stringify(body) });
            const d = await res.json().catch(() => ({}));
            if (!d.id) throw new Error(d.error || t('pServerErr', res.status));
            id = d.id;
        } catch (err) {
            box.classList.add('failed');
            text.textContent = err.message || mt('failed');
            finish();
            return;
        }
        while (true) {
            await new Promise(r => setTimeout(r, 1000));
            let st;
            try { st = await (await fetch('/montage/status?id=' + id)).json(); } catch (_) { continue; }
            const live = $('montage-page').querySelector('.mt-progress');
            const b2 = live.querySelector('.bar-p > div'), t2 = live.querySelector('p');
            if (st.stage === 'queued') { b2.classList.add('busy'); b2.style.width = '100%'; t2.textContent = mt('queued'); }
            else if (st.stage === 'preparing') { b2.classList.add('busy'); b2.style.width = '100%'; t2.textContent = mt('preparing', st.step, st.steps); }
            else if (st.stage === 'rendering') {
                b2.classList.remove('busy');
                const pct = st.total > 0 ? Math.min(99, Math.round(st.done * 100 / st.total)) : 0;
                b2.style.width = pct + '%';
                t2.textContent = mt('rendering', st.step, st.steps, pct);
            } else if (st.stage === 'joining') { b2.classList.add('busy'); b2.style.width = '100%'; t2.textContent = mt('joining'); }
            else if (st.stage === 'ready') {
                b2.classList.remove('busy');
                await takeFile(id, name.replace(/\.mp4$/i, '') + '.mp4', { size: st.size, audio: false }, b2, t2, '/montage/file?id=' + id);
                finish();
                return;
            } else {
                b2.classList.remove('busy');
                live.classList.add('failed');
                t2.textContent = st.error || mt('failed');
                finish();
                return;
            }
        }
    }

    // Кнопка «В монтаж» под результатом на главной.
    function offerButton(link, title) {
        if (!link || !FFMPEG) return '';
        return '<button type="button" class="btn btn-plain mt-to" data-mt-link="' + esc(link) + '" data-mt-title="' + esc(title || '') + '">' + esc(mt('toMontage')) + (isPremium() ? '' : ' 👑') + '</button>';
    }
    document.addEventListener('click', e => {
        const b = e.target.closest('[data-mt-link]');
        if (!b) return;
        add([b.dataset.mtLink], b.dataset.mtTitle);
        b.outerHTML = '<span class="meta">✓ ' + esc(mt('added', S.clips.length)) + ' <a href="/montage" data-nav="montage">' + esc(mt('open')) + '</a></span>';
    });

    return { draw, add, offerButton, count: () => S.clips.length };
})();
