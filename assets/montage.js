// ---------- Монтаж (Премиум): один ролик из кусков разных видео ----------
// Список фрагментов хранится в браузере (localStorage), сервер получает его целиком
// и сам собирает ролик: /montage/start → /montage/status → /montage/file.

const MT = {
ru: {
    title: '🎬 Монтаж',
    lead: 'Соберите один ролик из кусков разных видео: добавьте ссылки, обрежьте каждую и расставьте по порядку.',
    premiumOnly: 'Монтаж доступен в Премиуме.',
    noVideo: 'По этой ссылке нет видео (фото или только звук).',
    addPh: 'Ссылка на видео (можно несколько)', vidAdd: '📁 Добавить своё видео', vidUp: 'Загружаю видео {0}%…',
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
    voTitle: '🗣 Озвучка текста',
    voHint: 'Напишите текст и выберите, с какой секунды ролика он прозвучит. Можно нажать на дорожку голоса на шкале — реплика встанет в это место.',
    voAdd: '＋ Добавить текст', voPh: 'Текст, который прочитает голос', voAt: 'С секунды', voListen: '▶ Послушать',
    voNone: 'Озвучка не установлена на сервере.',
    vKk_f: 'Қазақша, женский', vKk_m: 'Қазақша, мужской', vRu_f: 'Русский, женский', vRu_m: 'Русский, мужской',
    where: 'фрагмент {0}, {1}', afterEnd: 'после конца ролика: не прозвучит',
    snTitle: '🎵 Звуки и музыка',
    snHint: 'Загрузите свой звук или музыку (mp3, m4a, wav или видео) и выберите, с какой секунды он зазвучит. Можно нажать на дорожку звуков на шкале.',
    snAdd: '＋ Добавить звук или музыку', snUp: 'Загружаю {0}%…', snVol: 'Громкость', snLoop: 'Повторять до конца ролика',
    snFrom: 'С секунды файла', snDur: 'Длина', snDurPh: 'весь файл', snGone: 'Файл устарел на сервере: загрузите его снова.',
    duck: 'Приглушать звук видео и музыку, пока звучит голос',
    txTitle: '🔤 Надписи на экране',
    txHint: 'Заголовок, имя или подпись поверх видео. Можно нажать на дорожку надписей на шкале.',
    txAdd: '＋ Добавить надпись', txPh: 'Текст надписи (Enter — новая строка)', txDur: 'Сколько секунд',
    pTop: 'сверху', pCenter: 'по центру', pBottom: 'снизу', sS: 'мелко', sM: 'средне', sL: 'крупно', stBox: 'на плашке', stOutline: 'с обводкой',
    lgTitle: '🖼 Логотип', lgHint: 'Картинка PNG или JPG в углу на всё видео.', lgAdd: '＋ Загрузить логотип', lgSize: 'Размер', lgOp: 'Прозрачность',
    cTL: '↖ слева сверху', cTR: '↗ справа сверху', cBL: '↙ слева снизу', cBR: '↘ справа снизу',
    trans: 'Плавные переходы между фрагментами (затемнение)',
    lgGone: 'Логотип устарел на сервере: загрузите его снова.',
    voicing: 'Озвучиваю текст…', mixing: 'Накладываю голос и звуки: {0}%',
},
kk: {
    title: '🎬 Монтаж',
    lead: 'Әртүрлі бейнелердің үзінділерінен бір ролик құрастырыңыз: сілтемелерді қосып, әрқайсысын қиып, ретін қойыңыз.',
    premiumOnly: 'Монтаж Премиумда қолжетімді.',
    noVideo: 'Бұл сілтемеде бейне жоқ (фото немесе тек дыбыс).',
    addPh: 'Бейне сілтемесі (бірнешеу болады)', vidAdd: '📁 Өз бейнеңізді қосу', vidUp: 'Бейне жүктелуде {0}%…',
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
    voTitle: '🗣 Мәтінді дыбыстау',
    voHint: 'Мәтінді жазып, ол роликтің қай секундынан естілетінін таңдаңыз. Шкаладағы дауыс жолағын басуға болады — сөз сол жерге қойылады.',
    voAdd: '＋ Мәтін қосу', voPh: 'Дауыс оқитын мәтін', voAt: 'Секундтан', voListen: '▶ Тыңдау',
    voNone: 'Серверде дыбыстау орнатылмаған.',
    vKk_f: 'Қазақша, әйел', vKk_m: 'Қазақша, ер', vRu_f: 'Орысша, әйел', vRu_m: 'Орысша, ер',
    where: '{0}-үзінді, {1}', afterEnd: 'ролик біткен соң: естілмейді',
    snTitle: '🎵 Дыбыстар мен музыка',
    snHint: 'Өз дыбысыңызды не музыкаңызды жүктеңіз (mp3, m4a, wav немесе бейне) және ол қай секундтан басталатынын таңдаңыз. Шкаладағы дыбыс жолағын басуға болады.',
    snAdd: '＋ Дыбыс не музыка қосу', snUp: 'Жүктелуде {0}%…', snVol: 'Дыбыс деңгейі', snLoop: 'Ролик соңына дейін қайталау',
    snFrom: 'Файлдың секундынан', snDur: 'Ұзақтығы', snDurPh: 'толық файл', snGone: 'Файл серверде ескірді: қайта жүктеңіз.',
    duck: 'Дауыс естілгенде бейне дыбысы мен музыканы бәсеңдету',
    txTitle: '🔤 Экрандағы жазулар',
    txHint: 'Бейне үстіндегі тақырып, есім не жазу. Шкаладағы жазулар жолағын басуға болады.',
    txAdd: '＋ Жазу қосу', txPh: 'Жазу мәтіні (Enter — жаңа жол)', txDur: 'Неше секунд',
    pTop: 'жоғарыда', pCenter: 'ортада', pBottom: 'төменде', sS: 'ұсақ', sM: 'орташа', sL: 'ірі', stBox: 'тақтада', stOutline: 'жиекпен',
    lgTitle: '🖼 Логотип', lgHint: 'Бүкіл бейне бойы бұрышта тұратын PNG не JPG сурет.', lgAdd: '＋ Логотип жүктеу', lgSize: 'Өлшемі', lgOp: 'Мөлдірлігі',
    cTL: '↖ сол жақ жоғары', cTR: '↗ оң жақ жоғары', cBL: '↙ сол жақ төмен', cBR: '↘ оң жақ төмен',
    trans: 'Үзінділер арасындағы бірқалыпты ауысу (қараңғылау)',
    lgGone: 'Логотип серверде ескірді: қайта жүктеңіз.',
    voicing: 'Мәтін дыбысталуда…', mixing: 'Дауыс пен дыбыстар қосылуда: {0}%',
},
en: {
    title: '🎬 Montage',
    lead: 'Make one video from pieces of different videos: add links, trim each one and put them in order.',
    premiumOnly: 'Montage is part of Premium.',
    noVideo: 'There is no video at this link (a photo or audio only).',
    addPh: 'Video link (several are fine)', vidAdd: '📁 Add your own video', vidUp: 'Uploading the video {0}%…',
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
    voTitle: '🗣 Voice-over text',
    voHint: 'Type the text and choose the second of the video where it is spoken. You can also tap the voice track on the timeline to add a line there.',
    voAdd: '＋ Add text', voPh: 'Text for the voice to read', voAt: 'At second', voListen: '▶ Listen',
    voNone: 'Voice-over is not installed on the server.',
    vKk_f: 'Kazakh, female', vKk_m: 'Kazakh, male', vRu_f: 'Russian, female', vRu_m: 'Russian, male',
    where: 'piece {0}, {1}', afterEnd: 'after the end: will not be heard',
    snTitle: '🎵 Sounds and music',
    snHint: 'Upload your own sound or music (mp3, m4a, wav or a video) and choose when it starts. You can also tap the sound track on the timeline.',
    snAdd: '＋ Add sound or music', snUp: 'Uploading {0}%…', snVol: 'Volume', snLoop: 'Repeat to the end',
    snFrom: 'From second of the file', snDur: 'Length', snDurPh: 'whole file', snGone: 'The file expired on the server: upload it again.',
    duck: 'Lower video sound and music while the voice speaks',
    txTitle: '🔤 On-screen text',
    txHint: 'A title, a name or a caption over the video. You can also tap the text track on the timeline.',
    txAdd: '＋ Add text', txPh: 'Caption text (Enter for a new line)', txDur: 'Seconds on screen',
    pTop: 'top', pCenter: 'center', pBottom: 'bottom', sS: 'small', sM: 'medium', sL: 'large', stBox: 'on a box', stOutline: 'outlined',
    lgTitle: '🖼 Logo', lgHint: 'A PNG or JPG picture in a corner for the whole video.', lgAdd: '＋ Upload a logo', lgSize: 'Size', lgOp: 'Opacity',
    cTL: '↖ top left', cTR: '↗ top right', cBL: '↙ bottom left', cBR: '↘ bottom right',
    trans: 'Smooth transitions between pieces (fade)',
    lgGone: 'The logo expired on the server: upload it again.',
    voicing: 'Voicing the text…', mixing: 'Adding voice and sounds: {0}%',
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
            if (s && Array.isArray(s.clips)) { s.voices = s.voices || []; s.sounds = s.sounds || []; s.texts = s.texts || []; if (s.duck === undefined) s.duck = true; return s; }
        } catch (_) {}
        return { clips: [], voices: [], sounds: [], texts: [], logo: null, transition: '', duck: true, format: '16:9', fit: 'blur', quality: '720', name: '' };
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
            // Причина на языке страницы: сервер пишет её по-русски, но присылает и код.
            if (d.status !== 'ok') throw new Error((d.code === 'error.montage.no_video' ? mt('noVideo') : d.code && t('err')[d.code]) || srv(d.error) || mt('failed'));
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
        const pct = x => (Math.min(Math.max(x, 0), sum) / (sum || 1) * 100).toFixed(2) + '%';
        const marks = S.voices.map((v, k) => '<span class="mt-mk mt-mk-v" data-vo="' + v.id + '" style="left:' + pct(v.at) + ';width:' + pct(speechLen(v.text)) +
            '" title="' + esc(clock(v.at) + ' · ' + v.text) + '">' + (k + 1) + '</span>').join('');
        const bars = S.sounds.map((x, k) => '<span class="mt-mk mt-mk-s" data-sn="' + x.id + '" style="left:' + pct(x.at) + ';width:' + pct(soundLen(x, sum)) +
            '" title="' + esc(clock(x.at) + ' · ' + x.name) + '">♪' + (k + 1) + '</span>').join('');
        return '<div class="mt-tl">' +
            '<div class="mt-lane"><span class="mt-lbl">🎬</span><div class="mt-row">' + blocks + '</div></div>' +
            '<div class="mt-lane"><span class="mt-lbl">🗣</span><div class="mt-track" data-track="voice" title="' + esc(mt('voHint')) + '">' + marks + '</div></div>' +
            '<div class="mt-lane"><span class="mt-lbl">🔤</span><div class="mt-track" data-track="text" title="' + esc(mt('txHint')) + '">' +
                S.texts.map((c, k) => '<span class="mt-mk mt-mk-t" data-tx="' + c.id + '" style="left:' + pct(c.at) + ';width:' + pct(c.dur) + '" title="' +
                    esc(clock(c.at) + ' · ' + c.text) + '">' + (k + 1) + '</span>').join('') + '</div></div>' +
            '<div class="mt-lane"><span class="mt-lbl">🎵</span><div class="mt-track" data-track="sound" title="' + esc(mt('snHint')) + '">' + bars + '</div></div>' +
            '<div class="mt-total">' + esc(mt('total', clock(sum))) + '</div></div>';
    }

    // Примерная длина реплики: около 14 знаков в секунду.
    function speechLen(text) { return Math.max(1, String(text || '').length / 14 + 0.4); }
    function soundLen(x, sum) {
        const left = Math.max(0, sum - x.at);
        if (x.dur) return Math.min(x.dur, left);
        if (x.loop) return left;
        return Math.min(Math.max(0, (x.fileDur || 5) - (x.from || 0)), left);
    }
    // Где на шкале это время: в каком фрагменте и на какой секунде от его начала.
    function where(at) {
        let t0 = 0;
        for (let i = 0; i < S.clips.length; i++) {
            const l = len(S.clips[i]) || 0;
            if (at < t0 + l) return mt('where', i + 1, clock(at - t0));
            t0 += l;
        }
        return mt('afterEnd');
    }
    function voicesHtml() {
        const avail = (PLAN && PLAN.dub) || [];
        const sum = total();
        const opts = v => ['kk_f', 'kk_m', 'ru_f', 'ru_m'].map(id => '<option value="' + id + '"' + (id === v ? ' selected' : '') + (avail.includes(id) ? '' : ' disabled') + '>' +
            esc(mt('v' + id[0].toUpperCase() + id.slice(1))) + '</option>').join('');
        const rows = S.voices.map((v, k) =>
            '<li class="mt-line" data-vid="' + v.id + '"><b class="mt-n">' + (k + 1) + '</b><div class="mt-lbody">' +
                '<textarea class="mt-text" rows="2" maxlength="600" placeholder="' + esc(mt('voPh')) + '">' + esc(v.text) + '</textarea>' +
                '<div class="row mt-lrow"><label class="mt-at">' + esc(mt('voAt')) + ' <input class="mt-time" data-at value="' + esc(clock(v.at)) + '" inputmode="decimal"></label>' +
                    '<select data-voice>' + opts(v.voice) + '</select>' +
                    '<button type="button" class="mt-ic" data-vact="say">' + esc(mt('voListen')) + '</button>' +
                    '<button type="button" class="mt-ic" data-vact="del" title="' + esc(mt('del')) + '">✕</button></div>' +
                '<input type="range" class="mt-pos" data-atr min="0" max="' + Math.max(1, sum).toFixed(1) + '" step="0.1" value="' + v.at + '">' +
                '<div class="meta mt-where">' + esc(where(v.at)) + '</div>' +
            '</div></li>').join('');
        return '<div class="mt-sec"><h3>' + esc(mt('voTitle')) + '</h3><p class="meta">' + esc(mt('voHint')) + '</p>' +
            (avail.length ? '' : '<p class="msg info">' + esc(mt('voNone')) + '</p>') +
            (rows ? '<ol class="mt-lines">' + rows + '</ol>' : '') +
            '<button type="button" class="btn btn-plain mt-addline" data-vact="add"' + (avail.length ? '' : ' disabled') + '>' + esc(mt('voAdd')) + '</button>' +
            '<label class="mt-duck"><input type="checkbox" id="mt-duck"' + (S.duck ? ' checked' : '') + '> ' + esc(mt('duck')) + '</label></div>';
    }
    function soundsHtml() {
        const sum = total();
        const rows = S.sounds.map((x, k) =>
            '<li class="mt-line" data-sid="' + x.id + '"><b class="mt-n">♪' + (k + 1) + '</b><div class="mt-lbody">' +
                '<div class="mt-t">' + esc(x.name) + (x.fileDur ? ' <span class="meta">· ' + esc(clock(x.fileDur)) + '</span>' : '') + '</div>' +
                (x.gone ? '<p class="meta mt-err">' + esc(mt('snGone')) + '</p>' : '') +
                '<div class="row mt-lrow"><label class="mt-at">' + esc(mt('voAt')) + ' <input class="mt-time" data-at value="' + esc(clock(x.at)) + '" inputmode="decimal"></label>' +
                    '<label class="mt-at">' + esc(mt('snFrom')) + ' <input class="mt-time" data-from value="' + esc(clock(x.from || 0)) + '" inputmode="decimal"></label>' +
                    '<label class="mt-at">' + esc(mt('snDur')) + ' <input class="mt-time" data-dur value="' + (x.dur ? esc(clock(x.dur)) : '') + '" placeholder="' + esc(mt('snDurPh')) + '" inputmode="decimal"></label>' +
                    (sndUrl[x.id] ? '<button type="button" class="mt-ic" data-sact="play">▶</button>' : '') +
                    '<button type="button" class="mt-ic" data-sact="del" title="' + esc(mt('del')) + '">✕</button></div>' +
                '<input type="range" class="mt-pos" data-atr min="0" max="' + Math.max(1, sum).toFixed(1) + '" step="0.1" value="' + x.at + '">' +
                '<div class="meta mt-where">' + esc(where(x.at)) + '</div>' +
                '<div class="row mt-lrow"><label class="mt-vol">' + esc(mt('snVol')) + ' <input type="range" data-svol min="0" max="2" step="0.05" value="' + (x.volume != null ? x.volume : 1) + '"> <span>' +
                    Math.round((x.volume != null ? x.volume : 1) * 100) + '%</span></label>' +
                    '<label class="mt-duck"><input type="checkbox" data-loop' + (x.loop ? ' checked' : '') + '> ' + esc(mt('snLoop')) + '</label></div>' +
            '</div></li>').join('');
        return '<div class="mt-sec"><h3>' + esc(mt('snTitle')) + '</h3><p class="meta">' + esc(mt('snHint')) + '</p>' +
            (rows ? '<ol class="mt-lines">' + rows + '</ol>' : '') +
            '<label class="btn btn-plain mt-addline"><input type="file" id="mt-file" accept="audio/*,video/*" hidden>' + esc(mt('snAdd')) + '</label>' +
            '<p class="meta" id="mt-up" hidden></p></div>';
    }
    function textsHtml() {
        const sum = total();
        const seg = (attr, val, opts) => '<div class="seg mt-seg mt-mini">' + opts.map(([v, l]) =>
            '<label><input type="radio" name="' + attr + '-' + Math.random().toString(36).slice(2, 7) + '" data-' + attr + ' value="' + v + '"' + (v === val ? ' checked' : '') + '>' + esc(l) + '</label>').join('') + '</div>';
        const rows = S.texts.map((c, k) =>
            '<li class="mt-line" data-tid="' + c.id + '"><b class="mt-n">' + (k + 1) + '</b><div class="mt-lbody">' +
                '<textarea class="mt-text" rows="2" maxlength="200" placeholder="' + esc(mt('txPh')) + '">' + esc(c.text) + '</textarea>' +
                '<div class="row mt-lrow"><label class="mt-at">' + esc(mt('voAt')) + ' <input class="mt-time" data-at value="' + esc(clock(c.at)) + '" inputmode="decimal"></label>' +
                    '<label class="mt-at">' + esc(mt('txDur')) + ' <input class="mt-time" data-tdur value="' + esc(clock(c.dur)) + '" inputmode="decimal"></label>' +
                    '<button type="button" class="mt-ic" data-tact="del" title="' + esc(mt('del')) + '">✕</button></div>' +
                '<input type="range" class="mt-pos" data-atr min="0" max="' + Math.max(1, sum).toFixed(1) + '" step="0.1" value="' + c.at + '">' +
                '<div class="meta mt-where">' + esc(where(c.at)) + '</div>' +
                '<div class="row mt-lrow">' + seg('tpos', c.pos, [['top', mt('pTop')], ['center', mt('pCenter')], ['bottom', mt('pBottom')]]) +
                    seg('tsize', c.size, [['s', mt('sS')], ['m', mt('sM')], ['l', mt('sL')]]) +
                    seg('tstyle', c.style, [['box', mt('stBox')], ['outline', mt('stOutline')]]) + '</div>' +
            '</div></li>').join('');
        const lg = S.logo;
        const corner = lg ? '<select data-lpos>' + [['tl', 'cTL'], ['tr', 'cTR'], ['bl', 'cBL'], ['br', 'cBR']].map(([v, k]) =>
            '<option value="' + v + '"' + (lg.pos === v ? ' selected' : '') + '>' + esc(mt(k)) + '</option>').join('') + '</select>' : '';
        return '<div class="mt-sec"><h3>' + esc(mt('txTitle')) + '</h3><p class="meta">' + esc(mt('txHint')) + '</p>' +
            (rows ? '<ol class="mt-lines">' + rows + '</ol>' : '') +
            '<button type="button" class="btn btn-plain mt-addline" data-tact="add">' + esc(mt('txAdd')) + '</button></div>' +
            '<div class="mt-sec"><h3>' + esc(mt('lgTitle')) + '</h3><p class="meta">' + esc(mt('lgHint')) + '</p>' +
            (lg ? '<div class="mt-line mt-logo">' + (logoUrl ? '<img src="' + esc(logoUrl) + '" alt="">' : '') + '<div class="mt-lbody">' +
                '<div class="mt-t">' + esc(lg.name) + '</div>' + (lg.gone ? '<p class="meta mt-err">' + esc(mt('lgGone')) + '</p>' : '') +
                '<div class="row mt-lrow">' + corner + '<button type="button" class="mt-ic" data-lact="del" title="' + esc(mt('del')) + '">✕</button></div>' +
                '<label class="mt-vol">' + esc(mt('lgSize')) + ' <input type="range" data-lsize min="0.05" max="0.4" step="0.01" value="' + lg.size + '"></label>' +
                '<label class="mt-vol">' + esc(mt('lgOp')) + ' <input type="range" data-lop min="0.1" max="1" step="0.05" value="' + lg.opacity + '"></label>' +
              '</div></div>' : '') +
            '<label class="btn btn-plain mt-addline"><input type="file" id="mt-logo" accept="image/png,image/jpeg,image/webp" hidden>' + esc(mt('lgAdd')) + '</label>' +
            '<p class="meta" id="mt-lup" hidden></p></div>';
    }
    let logoUrl = null;
    const sndUrl = {};
    let addAt = null; // время, выбранное нажатием на дорожку звуков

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
            '<div class="row mt-own"><label class="btn btn-plain mt-addline"><input type="file" id="mt-vfile" accept="video/*,.mkv,.mov" hidden>' + esc(mt('vidAdd')) + '</label>' +
                '<span class="meta" id="mt-vup" hidden></span></div>' +
            stripHtml() +
            (S.clips.length ? '<ol class="mt-list" id="mt-list">' + S.clips.map(clipHtml).join('') + '</ol>' : '<p class="meta mt-empty">' + esc(mt('empty')) + '</p>') +
            (S.clips.length ? voicesHtml() + soundsHtml() + textsHtml() : '') +
            (S.clips.length ? '<div class="mt-opts">' +
                '<div class="mt-opt"><span class="meta">' + esc(mt('format')) + '</span>' + radios('format', S.format, [['16:9', mt('f169')], ['9:16', mt('f916')], ['1:1', mt('f11')]]) + '</div>' +
                '<div class="mt-opt"><span class="meta">' + esc(mt('fit')) + '</span>' + radios('fit', S.fit, [['blur', mt('fitBlur')], ['crop', mt('fitCrop')], ['pad', mt('fitPad')]]) + '</div>' +
                '<div class="mt-opt"><span class="meta">' + esc(mt('quality')) + '</span>' + radios('quality', S.quality, [['720', '720p'], ['1080', '1080p']]) + '</div>' +
                '<label class="mt-duck"><input type="checkbox" id="mt-trans"' + (S.transition === 'fade' ? ' checked' : '') + '> ' + esc(mt('trans')) + '</label>' +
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
        refreshStrip();
    }
    function refreshStrip() {
        const strip = document.querySelector('#montage-page .mt-tl');
        if (strip) strip.outerHTML = stripHtml();
        document.querySelectorAll('#montage-page .mt-line').forEach(li => {
            const it = itemOf(li);
            if (!it) return;
            const w = li.querySelector('.mt-where');
            if (w) w.textContent = where(it.at);
            const r = li.querySelector('[data-atr]');
            if (r) r.max = Math.max(1, total()).toFixed(1);
        });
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

    // ---------- реплики и звуки ----------
    function itemOf(el) {
        const li = el.closest('.mt-line');
        if (!li) return null;
        if (li.dataset.tid) return S.texts.find(c => c.id === li.dataset.tid);
        return li.dataset.vid ? S.voices.find(v => v.id === li.dataset.vid) : S.sounds.find(x => x.id === li.dataset.sid);
    }
    function addText(at) {
        if (at == null) { const last = S.texts[S.texts.length - 1]; at = last ? Math.min(total(), last.at + last.dur) : 0; }
        const c = { id: uid(), at: Math.round(at * 10) / 10, dur: 3, text: '', pos: 'bottom', size: 'm', style: 'box' };
        S.texts.push(c);
        S.texts.sort((a, b) => a.at - b.at);
        save(); draw();
        const ta = document.querySelector('.mt-line[data-tid="' + c.id + '"] textarea');
        if (ta) { ta.focus(); ta.scrollIntoView({ behavior: 'smooth', block: 'center' }); }
    }
    function uploadLogo(file) {
        const box = $('mt-lup');
        box.hidden = false; box.classList.remove('mt-err'); box.textContent = mt('snUp', 0);
        const xhr = new XMLHttpRequest();
        xhr.open('POST', '/montage/upload?kind=image');
        const code = premiumCode();
        if (code) xhr.setRequestHeader('X-Aiyru-Code', code);
        xhr.onload = () => {
            let d = {};
            try { d = JSON.parse(xhr.responseText); } catch (_) {}
            if (!d.id) { box.classList.add('mt-err'); box.textContent = srv(d.error) || mt('failed'); return; }
            logoUrl = URL.createObjectURL(file);
            S.logo = { file: d.id, name: file.name, pos: (S.logo && S.logo.pos) || 'tr', size: 0.18, opacity: 0.9 };
            save(); draw();
        };
        xhr.onerror = () => { box.classList.add('mt-err'); box.textContent = t('serverDown'); };
        xhr.send(file);
    }
    function addVoice(at) {
        const avail = (PLAN && PLAN.dub) || [];
        if (!avail.length) return;
        const last = S.voices[S.voices.length - 1];
        const pref = LANG === 'ru' ? 'ru_f' : 'kk_f';
        const voice = last ? last.voice : (avail.includes(pref) ? pref : avail[0]);
        if (at == null) at = last ? Math.min(total(), last.at + speechLen(last.text) + 0.5) : 0;
        const v = { id: uid(), at: Math.round(at * 10) / 10, text: '', voice };
        S.voices.push(v);
        S.voices.sort((a, b) => a.at - b.at);
        save();
        draw();
        const ta = document.querySelector('.mt-line[data-vid="' + v.id + '"] textarea');
        if (ta) { ta.focus(); ta.scrollIntoView({ behavior: 'smooth', block: 'center' }); }
    }
    // Своё видео как фрагмент: файл ложится на сервер, фрагмент получает ссылку file:<id>.
    function uploadVideo(file) {
        const box = $('mt-vup');
        const say = (msg, err) => { const b = $('mt-vup'); if (!b) return; b.hidden = false; b.classList.toggle('mt-err', !!err); b.textContent = msg; };
        if (!box) return;
        const max = (PLAN && PLAN.uploadMax) || 1024 * 1048576;
        if (file.size > max) { say(t('upTooBig', Math.round(max / 1048576)), true); return; }
        if (S.clips.length >= MAX) { show2(mt('max', MAX)); return; }
        say(mt('vidUp', 0));
        const xhr = new XMLHttpRequest();
        xhr.open('POST', '/files/upload?name=' + encodeURIComponent(file.name));
        const code = premiumCode();
        if (code) xhr.setRequestHeader('X-Aiyru-Code', code);
        xhr.upload.onprogress = e => { if (e.lengthComputable) say(mt('vidUp', Math.round(e.loaded * 100 / e.total))); };
        xhr.onload = () => {
            let d = {};
            try { d = JSON.parse(xhr.responseText); } catch (_) {}
            if (!d.link) { say(srv(d.error) || t('upFail'), true); return; }
            if (!d.video) { say(mt('noVideo'), true); return; }
            add([d.link], d.name || file.name);
        };
        xhr.onerror = () => say(t('upFail'), true);
        xhr.send(file);
    }
    function upload(file) {
        const box = $('mt-up');
        box.hidden = false;
        box.classList.remove('mt-err');
        box.textContent = mt('snUp', 0);
        const xhr = new XMLHttpRequest();
        xhr.open('POST', '/montage/upload');
        const code = premiumCode();
        if (code) xhr.setRequestHeader('X-Aiyru-Code', code);
        xhr.upload.onprogress = e => { if (e.lengthComputable) box.textContent = mt('snUp', Math.round(e.loaded * 100 / e.total)); };
        xhr.onload = () => {
            let d = {};
            try { d = JSON.parse(xhr.responseText); } catch (_) {}
            if (!d.id) { box.classList.add('mt-err'); box.textContent = srv(d.error) || mt('failed'); return; }
            const x = { id: uid(), file: d.id, name: file.name, fileDur: d.duration || null, at: addAt != null ? addAt : 0, from: 0, dur: null, volume: 0.6, loop: false };
            addAt = null;
            sndUrl[x.id] = URL.createObjectURL(file);
            S.sounds.push(x);
            save();
            draw();
        };
        xhr.onerror = () => { box.classList.add('mt-err'); box.textContent = t('serverDown'); };
        xhr.send(file);
    }
    let sayAudio = null;
    async function say(v, btn) {
        if (!v.text.trim()) return;
        btn.disabled = true;
        try {
            const res = await fetch('/montage/say', { method: 'POST', headers: planHeaders({ 'Content-Type': 'application/json' }), body: JSON.stringify({ text: v.text, voice: v.voice }) });
            if (!res.ok) throw new Error(srv((await res.json().catch(() => ({}))).error) || mt('failed'));
            if (sayAudio) sayAudio.pause();
            sayAudio = new Audio(URL.createObjectURL(await res.blob()));
            sayAudio.play();
        } catch (err) {
            const w = btn.closest('.mt-line').querySelector('.mt-where');
            if (w) w.textContent = '⚠ ' + err.message;
        }
        btn.disabled = false;
    }
    document.addEventListener('click', e => {
        const page = $('montage-page');
        if (!page || !page.contains(e.target)) return;
        const track = e.target.closest('[data-track]');
        if (track && !busy) {
            const mk = e.target.closest('[data-vo],[data-sn],[data-tx]');
            if (mk) {
                const li = page.querySelector(mk.dataset.vo ? '.mt-line[data-vid="' + mk.dataset.vo + '"]' : mk.dataset.tx ? '.mt-line[data-tid="' + mk.dataset.tx + '"]' : '.mt-line[data-sid="' + mk.dataset.sn + '"]');
                if (li) { li.scrollIntoView({ behavior: 'smooth', block: 'center' }); li.classList.add('flash'); setTimeout(() => li.classList.remove('flash'), 1200); }
                return;
            }
            const r = track.getBoundingClientRect();
            const at = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * total();
            if (track.dataset.track === 'voice') addVoice(at);
            else if (track.dataset.track === 'text') addText(at);
            else { addAt = Math.round(at * 10) / 10; $('mt-file').click(); }
            return;
        }
        const b = e.target.closest('[data-vact],[data-sact],[data-tact],[data-lact]');
        if (!b) return;
        if (b.dataset.vact === 'add') { addVoice(); return; }
        if (b.dataset.tact === 'add') { addText(); return; }
        if (b.dataset.lact === 'del') { S.logo = null; save(); draw(); return; }
        const it = itemOf(b);
        if (!it) return;
        if (b.dataset.vact === 'del') { S.voices = S.voices.filter(v => v !== it); save(); draw(); }
        else if (b.dataset.tact === 'del') { S.texts = S.texts.filter(c => c !== it); save(); draw(); }
        else if (b.dataset.vact === 'say') say(it, b);
        else if (b.dataset.sact === 'del') { S.sounds = S.sounds.filter(x => x !== it); save(); draw(); }
        else if (b.dataset.sact === 'play') {
            if (sayAudio) sayAudio.pause();
            sayAudio = new Audio(sndUrl[it.id]);
            sayAudio.currentTime = it.from || 0;
            sayAudio.volume = Math.min(1, it.volume != null ? it.volume : 1);
            sayAudio.play();
        }
    });
    document.addEventListener('input', e => {
        const page = $('montage-page');
        if (!page || !page.contains(e.target)) return;
        const el = e.target;
        if (S.logo && (el.dataset.lsize !== undefined || el.dataset.lop !== undefined)) {
            S.logo[el.dataset.lsize !== undefined ? 'size' : 'opacity'] = Number(el.value);
            save();
            return;
        }
        const it = itemOf(el);
        if (!it) return;
        if (el.classList.contains('mt-text')) {
            it.text = el.value;
            // Пока голос не выбран вручную: казахские буквы — казахский голос того же пола.
            if (it.voice && !it.picked) {
                const kk = /[әғқңөұүһі]/i.test(it.text), g = it.voice.slice(3);
                const want = kk ? 'kk_' + g : /[а-яё]/i.test(it.text) ? 'ru_' + g : it.voice;
                if (want !== it.voice && ((PLAN && PLAN.dub) || []).includes(want)) {
                    it.voice = want;
                    const sel = el.closest('.mt-line').querySelector('[data-voice]');
                    if (sel) sel.value = want;
                }
            }
            save(); refreshStrip();
        }
        else if (el.dataset.atr !== undefined) {
            it.at = Number(el.value);
            el.closest('.mt-line').querySelector('[data-at]').value = clock(it.at);
            save(); refreshStrip();
        } else if (el.dataset.svol !== undefined) {
            it.volume = Number(el.value);
            el.nextElementSibling.textContent = Math.round(it.volume * 100) + '%';
            save();
        }
    });
    document.addEventListener('change', e => {
        const page = $('montage-page');
        if (!page || !page.contains(e.target)) return;
        const el = e.target;
        if (el.id === 'mt-duck') { S.duck = el.checked; save(); return; }
        if (el.id === 'mt-vfile') { if (el.files[0]) uploadVideo(el.files[0]); el.value = ''; return; }
        if (el.id === 'mt-file') { if (el.files[0]) upload(el.files[0]); el.value = ''; return; }
        if (el.id === 'mt-logo') { if (el.files[0]) uploadLogo(el.files[0]); el.value = ''; return; }
        if (el.id === 'mt-trans') { S.transition = el.checked ? 'fade' : ''; save(); return; }
        if (el.dataset.lpos !== undefined && S.logo) { S.logo.pos = el.value; save(); return; }
        const it = itemOf(el);
        if (!it) return;
        if (el.dataset.voice !== undefined) { it.voice = el.value; it.picked = true; save(); }
        else if (el.dataset.tpos !== undefined) { it.pos = el.value; save(); }
        else if (el.dataset.tsize !== undefined) { it.size = el.value; save(); }
        else if (el.dataset.tstyle !== undefined) { it.style = el.value; save(); }
        else if (el.dataset.tdur !== undefined) {
            const v = parseTime(el.value);
            if (v && v >= 0.3) it.dur = v;
            el.value = clock(it.dur);
            save(); refreshStrip();
        }
        else if (el.dataset.loop !== undefined) { it.loop = el.checked; save(); refreshStrip(); }
        else if (el.dataset.atr !== undefined && S.voices.includes(it)) { S.voices.sort((a, b) => a.at - b.at); save(); draw(); }
        else if (el.dataset.atr !== undefined && S.texts.includes(it)) { S.texts.sort((a, b) => a.at - b.at); save(); draw(); }
        else if (el.dataset.at !== undefined || el.dataset.from !== undefined || el.dataset.dur !== undefined) {
            const v = parseTime(el.value);
            const key = el.dataset.at !== undefined ? 'at' : el.dataset.from !== undefined ? 'from' : 'dur';
            if (Number.isNaN(v) || (key !== 'dur' && v == null)) { el.value = it[key] ? clock(it[key]) : ''; return; }
            it[key] = key === 'dur' ? (v || null) : v;
            el.value = it[key] ? clock(it[key]) : (key === 'dur' ? '' : '0:00');
            if (key === 'at') {
                el.closest('.mt-line').querySelector('[data-atr]').value = it.at;
                if (S.voices.includes(it)) { S.voices.sort((a, b) => a.at - b.at); save(); draw(); return; }
                if (S.texts.includes(it)) { S.texts.sort((a, b) => a.at - b.at); save(); draw(); return; }
            }
            save(); refreshStrip();
        }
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
        // Как и обычное скачивание: сначала условия оферты.
        if (!offerAccepted()) { openOffer(false); return; }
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
            voices: S.voices.filter(v => v.text.trim()).map(v => ({ at: v.at, text: v.text, voice: v.voice })),
            sounds: S.sounds.map(x => ({ file: x.file, at: x.at, from: x.from || 0, dur: x.dur || null, volume: x.volume != null ? x.volume : 1, loop: !!x.loop })),
            duck: S.duck !== false,
            texts: S.texts.filter(c => c.text.trim()).map(c => ({ at: c.at, dur: c.dur, text: c.text, pos: c.pos, size: c.size, style: c.style })),
            logo: S.logo ? { file: S.logo.file, pos: S.logo.pos, size: S.logo.size, opacity: S.logo.opacity } : null,
            transition: S.transition || '',
            format: S.format, fit: S.fit, quality: S.quality, filename: name,
        };
        const finish = () => { busy = false; const r = $('mt-render'); if (r) r.disabled = false; const c = $('mt-clear'); if (c) c.disabled = false; };
        let id;
        try {
            const res = await fetch('/montage/start', { method: 'POST', headers: planHeaders({ 'Content-Type': 'application/json' }), body: JSON.stringify(body) });
            const d = await res.json().catch(() => ({}));
            if (!d.id) throw new Error(srv(d.error) || t('pServerErr', res.status));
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
            else if (st.stage === 'voicing') { b2.classList.add('busy'); b2.style.width = '100%'; t2.textContent = mt('voicing'); }
            else if (st.stage === 'mixing') {
                b2.classList.remove('busy');
                const pct = st.total > 0 ? Math.min(99, Math.round(st.done * 100 / st.total)) : 0;
                b2.style.width = pct + '%';
                t2.textContent = mt('mixing', pct);
            }
            else if (st.stage === 'ready') {
                b2.classList.remove('busy');
                await takeFile(id, name.replace(/\.mp4$/i, '') + '.mp4', { size: st.size, audio: false }, b2, t2, '/montage/file?id=' + id);
                finish();
                return;
            } else {
                b2.classList.remove('busy');
                live.classList.add('failed');
                t2.textContent = srv(st.error) || mt('failed');
                // Загруженный звук устарел: помечаем его, чтобы загрузить снова.
                const gone = /Звук (\d+) больше не хранится/.exec(st.error || '');
                if (gone && S.sounds[gone[1] - 1]) { S.sounds[gone[1] - 1].gone = true; save(); }
                if (/логотип больше не хранится/.test(st.error || '') && S.logo) { S.logo.gone = true; save(); }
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
