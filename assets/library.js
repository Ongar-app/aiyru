// ---------- медиатека: файлы, плейлисты и история хранятся только в этом браузере ----------
// Файлы лежат в IndexedDB, на сервер ничего не уходит. История — в localStorage.
const Lib = (() => {
    let dbp = null;
    function db() {
        if (!dbp) dbp = new Promise((resolve, reject) => {
            if (!window.indexedDB) { reject(new Error('no indexedDB')); return; }
            const r = indexedDB.open('aiyru', 1);
            r.onupgradeneeded = () => {
                r.result.createObjectStore('files', { keyPath: 'id' });
                r.result.createObjectStore('lists', { keyPath: 'id' });
            };
            r.onsuccess = () => resolve(r.result);
            r.onerror = () => reject(r.error);
        });
        return dbp;
    }
    // Выполняет fn над хранилищем и ждёт конца транзакции.
    async function run(store, mode, fn) {
        const d = await db();
        return new Promise((resolve, reject) => {
            const tx = d.transaction(store, mode);
            const req = fn(tx.objectStore(store));
            tx.oncomplete = () => resolve(req ? req.result : undefined);
            tx.onerror = () => reject(tx.error);
            tx.onabort = () => reject(tx.error);
        });
    }
    const newId = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 8);

    async function addFile(blob, name, kind, link) {
        const id = newId();
        await run('files', 'readwrite', s => s.put({ id, name, kind, link: link || '', size: blob.size, added: Date.now(), blob }));
        if (navigator.storage && navigator.storage.persist) navigator.storage.persist().catch(() => {});
        return id;
    }
    async function files() {
        const all = await run('files', 'readonly', s => s.getAll()) || [];
        return all.sort((a, b) => b.added - a.added);
    }
    const file = id => run('files', 'readonly', s => s.get(id));
    async function removeFile(id) {
        await run('files', 'readwrite', s => s.delete(id));
        for (const l of await lists()) {
            if (l.items.includes(id)) await saveList(Object.assign(l, { items: l.items.filter(x => x !== id) }));
        }
    }
    async function lists() {
        const all = await run('lists', 'readonly', s => s.getAll()) || [];
        return all.sort((a, b) => a.created - b.created);
    }
    const saveList = l => run('lists', 'readwrite', s => s.put(l));
    const removeList = id => run('lists', 'readwrite', s => s.delete(id));
    async function createList(name) {
        const l = { id: newId(), name, items: [], created: Date.now() };
        await saveList(l);
        return l;
    }
    async function addToList(listId, fileId) {
        const l = await run('lists', 'readonly', s => s.get(listId));
        if (l && !l.items.includes(fileId)) { l.items.push(fileId); await saveList(l); }
    }

    // История: последние 200 ссылок.
    function history() {
        try { return JSON.parse(localStorage.getItem('aiyru.history') || '[]'); } catch (_) { return []; }
    }
    function addHistory(entry) {
        const h = history().filter(e => e.link !== entry.link);
        h.unshift(Object.assign({ date: Date.now() }, entry));
        localStorage.setItem('aiyru.history', JSON.stringify(h.slice(0, 200)));
    }
    function clearHistory() { localStorage.removeItem('aiyru.history'); }
    // Сохранять ли скачанное в медиатеку (по умолчанию да).
    const keep = () => localStorage.getItem('aiyru.keep') !== '0';
    const setKeep = on => localStorage.setItem('aiyru.keep', on ? '1' : '0');

    return { addFile, files, file, removeFile, lists, saveList, removeList, createList, addToList,
             history, addHistory, clearHistory, keep, setKeep };
})();

// ---------- плеер: очередь, скорость, повтор отрезка, звук в фоне ----------
// Элемент очереди: { name, kind: 'video'|'audio'|'photo'|'none', blob?, src?, id?, note? }.
const Player = (() => {
    let queue = [], idx = -1, el = null, url = null;
    let repeat = 'off', shuffle = false, a = null, b = null, bg = false;
    let speed = Number(localStorage.getItem('aiyru.speed')) || 1;

    function revoke() { if (url) { URL.revokeObjectURL(url); url = null; } }
    function srcOf(item) {
        if (!item.blob) return item.src;
        revoke();
        url = URL.createObjectURL(item.blob);
        return url;
    }
    function stop() {
        if (el) { el.pause(); el.removeAttribute('src'); el.load(); }
        el = null;
        $('player-body').innerHTML = '';
        revoke();
    }
    function close() {
        stop();
        queue = []; idx = -1;
        $('player-note').textContent = '';
        $('player').hidden = true;
        if ('mediaSession' in navigator) navigator.mediaSession.metadata = null;
    }
    function open(items, start, autoplay) {
        queue = items.slice();
        load(start || 0, !!autoplay);
    }
    function load(i, autoplay, at) {
        if (i < 0 || i >= queue.length) return;
        stop();
        idx = i; a = b = null;
        const item = queue[idx];
        const kind = item.kind === 'video' && bg ? 'audio' : item.kind;
        const body = $('player-body');
        $('player-title').textContent = item.name;
        $('player-note').textContent = item.note || '';
        if (kind === 'photo') {
            const img = document.createElement('img');
            img.alt = item.name;
            img.src = srcOf(item);
            body.appendChild(img);
        } else if (kind !== 'none') {
            el = document.createElement(kind === 'audio' ? 'audio' : 'video');
            el.controls = true;
            // Ссылку /tunnel плеер начинает качать только по нажатию ▶: на сервере ничего не хранится.
            el.preload = item.blob || autoplay ? 'auto' : 'none';
            el.setAttribute('playsinline', '');
            el.defaultPlaybackRate = el.playbackRate = speed;
            el.addEventListener('error', () => { if (el && el.getAttribute('src')) $('player-note').textContent = t('playerErr'); });
            el.addEventListener('ended', onEnded);
            el.addEventListener('timeupdate', onTime);
            el.addEventListener('loadedmetadata', () => {
                el.playbackRate = speed;
                if (at) el.currentTime = at;
            }, { once: true });
            el.src = srcOf(item);
            if (item.subs && kind === 'video') {
                const tr = document.createElement('track');
                Object.assign(tr, { kind: 'subtitles', src: item.subs.src, label: item.subs.label, srclang: item.subs.lang, default: true });
                el.appendChild(tr);
            }
            body.appendChild(el);
            if (autoplay) el.play().catch(() => {});
        }
        $('player').hidden = false;
        draw();
        session(item);
    }
    function nextIndex() {
        if (queue.length < 2) return repeat === 'all' ? idx : -1;
        if (shuffle) {
            let n;
            do { n = Math.floor(Math.random() * queue.length); } while (n === idx);
            return n;
        }
        if (idx + 1 < queue.length) return idx + 1;
        return repeat === 'all' ? 0 : -1;
    }
    function next() { const n = nextIndex(); if (n >= 0) load(n, true); }
    function prev() {
        if (el && el.currentTime > 3) { el.currentTime = 0; return; }
        if (idx > 0) load(idx - 1, true);
        else if (repeat === 'all' && queue.length > 1) load(queue.length - 1, true);
    }
    function onEnded() {
        if (repeat === 'one') { el.currentTime = 0; el.play().catch(() => {}); return; }
        next();
    }
    function onTime() {
        if (el && a !== null && b !== null && el.currentTime >= b) el.currentTime = a;
    }
    function fmt(s) {
        s = Math.max(0, Math.floor(s));
        const m = Math.floor(s / 60), h = Math.floor(m / 60);
        return (h ? h + ':' + String(m % 60).padStart(2, '0') : m) + ':' + String(s % 60).padStart(2, '0');
    }
    // Кнопка A–B: первое нажатие ставит начало отрезка, второе — конец, третье снимает повтор.
    function abClick() {
        if (!el) return;
        if (a === null) a = el.currentTime;
        else if (b === null) {
            if (el.currentTime <= a + 0.3) return;
            b = el.currentTime;
            el.currentTime = a;
        } else a = b = null;
        draw();
    }
    // Видео как звук: можно свернуть браузер или погасить экран телефона.
    function bgClick() {
        const item = queue[idx];
        if (!item || item.kind !== 'video') return;
        const time = el ? el.currentTime : 0;
        const playing = el && !el.paused;
        bg = !bg;
        load(idx, playing, time);
    }
    function session(item) {
        if (!('mediaSession' in navigator) || !window.MediaMetadata) return;
        navigator.mediaSession.metadata = new MediaMetadata({
            title: item.name, artist: 'Aiyru',
            artwork: [{ src: '/assets/icon-512.png', sizes: '512x512', type: 'image/png' }],
        });
        try {
            navigator.mediaSession.setActionHandler('previoustrack', prev);
            navigator.mediaSession.setActionHandler('nexttrack', queue.length > 1 ? next : null);
        } catch (_) {}
    }
    async function addMenu() {
        const sel = $('pl-add');
        const item = queue[idx];
        let html = '<option value="">' + esc(t('plAdd')) + '</option>';
        if (item && !item.id && item.kind !== 'none') html += '<option value="lib">' + esc(t('plToLib')) + '</option>';
        if (item && item.id) {
            for (const l of await Lib.lists().catch(() => [])) html += '<option value="l:' + esc(l.id) + '">' + esc(l.name) + '</option>';
            html += '<option value="new">' + esc(t('plNewList')) + '</option>';
        }
        sel.innerHTML = html;
        sel.hidden = !item || item.kind === 'none' || (!item.id && !item.src && !item.blob);
    }
    function draw() {
        const item = queue[idx];
        const media = !!el;
        $('player-ctl').hidden = !item || item.kind === 'none' || item.kind === 'photo';
        $('pl-prev').hidden = $('pl-next').hidden = queue.length < 2;
        $('pl-shuffle').hidden = queue.length < 2;
        $('pl-shuffle').classList.toggle('on', shuffle);
        $('pl-repeat').textContent = repeat === 'one' ? '🔂' : '🔁';
        $('pl-repeat').classList.toggle('on', repeat !== 'off');
        $('pl-repeat').title = t('plRepeat')[repeat];
        $('pl-speed').value = String(speed);
        $('pl-ab').disabled = !media;
        $('pl-ab').classList.toggle('on', a !== null);
        $('pl-ab').textContent = a === null ? 'A–B' : b === null ? 'A ' + fmt(a) + '–…' : fmt(a) + '–' + fmt(b);
        $('pl-bg').hidden = !item || item.kind !== 'video';
        $('pl-bg').classList.toggle('on', bg);
        const q = $('pl-queue');
        q.hidden = queue.length < 2;
        q.innerHTML = queue.map((it, i) => '<li class="' + (i === idx ? 'on' : '') + '" data-i="' + i + '">' + esc(it.name) + '</li>').join('');
        addMenu();
    }
    async function onAdd(v) {
        const item = queue[idx];
        if (!item || !v) return;
        if (v === 'lib') {
            $('player-note').textContent = t('plSaving');
            try {
                let blob = item.blob;
                if (!blob) {
                    const res = await fetch(item.src);
                    if (!res.ok) throw new Error();
                    blob = await res.blob();
                }
                item.id = await Lib.addFile(blob, item.name, item.kind, item.link);
                item.blob = blob;
                $('player-note').textContent = t('plSaved');
            } catch (_) { $('player-note').textContent = t('plSaveErr'); }
        } else if (v === 'new') {
            const name = (window.prompt(t('plNewName'), t('plDefaultName')) || '').trim();
            if (!name) return draw();
            const l = await Lib.createList(name);
            await Lib.addToList(l.id, item.id);
            $('player-note').textContent = t('plAdded', name);
        } else if (v.startsWith('l:')) {
            const id = v.slice(2);
            await Lib.addToList(id, item.id);
            const l = (await Lib.lists()).find(x => x.id === id);
            $('player-note').textContent = t('plAdded', l ? l.name : '');
        }
        draw();
        if (!$('view-library').hidden) drawLibrary();
    }

    $('pl-prev').addEventListener('click', prev);
    $('pl-next').addEventListener('click', next);
    $('pl-shuffle').addEventListener('click', () => { shuffle = !shuffle; draw(); });
    $('pl-repeat').addEventListener('click', () => {
        repeat = repeat === 'off' ? 'all' : repeat === 'all' ? 'one' : 'off';
        draw();
    });
    $('pl-speed').addEventListener('change', e => {
        speed = Number(e.target.value) || 1;
        localStorage.setItem('aiyru.speed', String(speed));
        if (el) el.playbackRate = speed;
    });
    $('pl-ab').addEventListener('click', abClick);
    $('pl-bg').addEventListener('click', bgClick);
    $('pl-add').addEventListener('change', e => onAdd(e.target.value));
    $('pl-queue').addEventListener('click', e => {
        const li = e.target.closest('li[data-i]');
        if (li) load(Number(li.dataset.i), true);
    });
    $('player-close').addEventListener('click', close);

    // Субтитры к тому, что сейчас играет (только к видео).
    function addSubs(src, label, lang) {
        const item = queue[idx];
        if (!item || item.kind !== 'video') return false;
        if (item.subs && item.subs.src !== src) URL.revokeObjectURL(item.subs.src);
        item.subs = { src, label, lang };
        const time = el ? el.currentTime : 0;
        const playing = el && !el.paused;
        load(idx, playing, time);
        return true;
    }
    const hasVideo = () => !!(queue[idx] && queue[idx].kind === 'video');

    return { open, close, addSubs, hasVideo, draw: () => { if (idx >= 0) draw(); } };
})();

// ---------- раздел «Медиатека» ----------
function fileItem(f) { return { id: f.id, name: f.name, kind: f.kind, blob: f.blob, link: f.link }; }
function fmtDate(ms) {
    const d = new Date(ms);
    return String(d.getDate()).padStart(2, '0') + '.' + String(d.getMonth() + 1).padStart(2, '0') + '.' + d.getFullYear() +
        ' ' + String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
}
const KIND_IC = { video: '🎬', audio: '🎵', photo: '🖼' };

async function drawLibrary() {
    const box = $('library-page');
    let files = [], lists = [], err = false;
    try { [files, lists] = await Promise.all([Lib.files(), Lib.lists()]); } catch (_) { err = true; }
    const byId = Object.fromEntries(files.map(f => [f.id, f]));
    let used = '';
    if (navigator.storage && navigator.storage.estimate) {
        try {
            const e = await navigator.storage.estimate();
            used = t('libUsed', mb(files.reduce((s, f) => s + (f.size || 0), 0)), mb(e.quota || 0));
        } catch (_) {}
    }
    const fileRow = (f, listId) => '<li><button type="button" class="lib-play" data-file="' + esc(f.id) + '"' + (listId ? ' data-list="' + esc(listId) + '"' : '') + '>▶</button>' +
        '<span class="lib-name">' + (KIND_IC[f.kind] || '📄') + ' ' + esc(f.name) + '</span>' +
        '<span class="meta">' + mb(f.size || 0) + ' · ' + fmtDate(f.added) + '</span>' +
        '<button type="button" class="lib-ic" data-save="' + esc(f.id) + '" title="' + esc(t('libSave')) + '">⬇</button>' +
        (listId ? '<button type="button" class="lib-ic" data-unlist="' + esc(f.id) + '" data-list="' + esc(listId) + '" title="' + esc(t('libUnlist')) + '">−</button>'
                : '<button type="button" class="lib-ic" data-del="' + esc(f.id) + '" title="' + esc(t('libDelete')) + '">🗑</button>') + '</li>';

    let html = '<h1 class="title" style="font-size:28px">' + esc(t('libTitle')) + '</h1>' +
        '<p class="para">' + esc(t('libLead')) + '</p>' +
        '<label class="lib-keep"><input type="checkbox" id="lib-keep"' + (Lib.keep() ? ' checked' : '') + '> ' + esc(t('libKeep')) + '</label>' +
        (used ? '<p class="meta">' + esc(used) + '</p>' : '');
    if (err) html += '<div class="msg error">' + esc(t('libNoDb')) + '</div>';

    html += '<h2>' + esc(t('libFiles')) + ' (' + files.length + ')</h2>';
    if (files.length) {
        html += '<div class="row lib-actions"><button type="button" class="btn btn-main" data-playall="">▶ ' + esc(t('libPlayAll')) + '</button></div>' +
            '<ul class="lib-list">' + files.map(f => fileRow(f)).join('') + '</ul>';
    } else html += '<p class="meta">' + esc(t('libEmpty')) + '</p>';

    html += '<h2>' + esc(t('libLists')) + '</h2>' +
        '<div class="prem-code"><input id="lib-new" autocomplete="off" placeholder="' + esc(t('plNewName')) + '">' +
        '<button type="button" class="btn btn-plain" id="lib-create">＋ ' + esc(t('libCreate')) + '</button></div>';
    if (!lists.length) html += '<p class="meta">' + esc(t('libNoLists')) + '</p>';
    for (const l of lists) {
        const items = l.items.map(id => byId[id]).filter(Boolean);
        html += '<details class="lib-pl"><summary><b>' + esc(l.name) + '</b> <span class="meta">' + esc(t('libCount', items.length)) + '</span></summary>' +
            '<div class="row lib-actions">' +
            (items.length ? '<button type="button" class="btn btn-main" data-playall="' + esc(l.id) + '">▶ ' + esc(t('libPlayAll')) + '</button>' : '') +
            '<button type="button" class="btn btn-plain" data-dellist="' + esc(l.id) + '">🗑 ' + esc(t('libDelList')) + '</button></div>' +
            (items.length ? '<ul class="lib-list">' + items.map(f => fileRow(f, l.id)).join('') + '</ul>' : '<p class="meta">' + esc(t('libListEmpty')) + '</p>') +
            '</details>';
    }

    const hist = Lib.history();
    html += '<h2>' + esc(t('libHistory')) + '</h2>';
    if (hist.length) {
        html += '<ul class="lib-list">' + hist.map(h => '<li><span class="lib-name"><a href="/" data-again="' + esc(h.link) + '">' + esc(h.name || h.link) + '</a></span>' +
            '<span class="meta">' + fmtDate(h.date) + '</span></li>').join('') + '</ul>' +
            '<button type="button" class="btn btn-plain" id="lib-clear">' + esc(t('libClear')) + '</button>';
    } else html += '<p class="meta">' + esc(t('libNoHistory')) + '</p>';
    box.innerHTML = html;
}

$('library-page').addEventListener('change', e => {
    if (e.target.id === 'lib-keep') Lib.setKeep(e.target.checked);
});
$('library-page').addEventListener('click', async e => {
    const el = e.target.closest('button, a[data-again]');
    if (!el) return;
    const d = el.dataset;
    const listFiles = async listId => {
        const files = await Lib.files();
        if (!listId) return files;
        const l = (await Lib.lists()).find(x => x.id === listId);
        const byId = Object.fromEntries(files.map(f => [f.id, f]));
        return l ? l.items.map(id => byId[id]).filter(Boolean) : [];
    };
    if (d.file) {
        const files = await listFiles(d.list);
        const i = files.findIndex(f => f.id === d.file);
        Player.open(files.map(fileItem), Math.max(0, i), true);
        $('player').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    } else if (d.playall !== undefined) {
        const files = await listFiles(d.playall);
        if (files.length) {
            Player.open(files.map(fileItem), 0, true);
            $('player').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
        }
    } else if (d.save) {
        const f = await Lib.file(d.save);
        if (f) { const u = URL.createObjectURL(f.blob); saveBlob(u, f.name); setTimeout(() => URL.revokeObjectURL(u), 60000); }
    } else if (d.del) {
        await Lib.removeFile(d.del);
        drawLibrary();
    } else if (d.unlist) {
        const l = (await Lib.lists()).find(x => x.id === d.list);
        if (l) { l.items = l.items.filter(x => x !== d.unlist); await Lib.saveList(l); }
        drawLibrary();
    } else if (d.dellist) {
        await Lib.removeList(d.dellist);
        drawLibrary();
    } else if (el.id === 'lib-create') {
        const name = $('lib-new').value.trim();
        if (!name) { $('lib-new').focus(); return; }
        await Lib.createList(name);
        drawLibrary();
    } else if (el.id === 'lib-clear') {
        Lib.clearHistory();
        drawLibrary();
    } else if (d.again) {
        e.preventDefault();
        history.pushState(null, '', '/');
        showView('home');
        $('url').value = d.again;
        syncClear();
        $('url').focus();
    }
});

// ---------- весь плейлист или канал YouTube (Премиум) ----------
// Видео скачиваются по очереди тем же путём, что и одно видео, и складываются
// в медиатеку в плейлист с тем же названием.
let batch = null;

// Как скачать уже найденное видео: задание склейки на сервере или прямой файл.
function downloadPlan(data, mode) {
    if (!data || data.status === 'error') return null;
    if (data.audioOnly) mode = 'audio';
    const filename = data.filename || (data.output && data.output.filename) || 'file';
    let urls = data.url !== undefined ? data.url : data.tunnel;
    if (!Array.isArray(urls)) urls = [urls];
    urls = urls.filter(Boolean);
    if (!urls.length) return null;
    const audioName = n => n.replace(/\.[^.]+$/, '') + '.m4a';
    if (data.hls) {
        if (!FFMPEG) return null;
        return { job: { hls: urls[0], mode: mode === 'auto' ? 'video' : mode }, filename: mode === 'audio' ? audioName(filename) : filename, kind: mode === 'audio' ? 'audio' : 'video' };
    }
    if (urls.length >= 2) {
        if (FFMPEG) return { job: { video: urls[0], audio: urls[1] }, filename, kind: 'video' };
        if (data.progressive) return { direct: data.progressive.url, filename: data.progressive.filename, kind: 'video' };
        return null;
    }
    if (mode === 'audio' && !/\.mp3$/i.test(filename)) {
        return FFMPEG ? { job: { audio: urls[0] }, filename: audioName(filename), kind: 'audio' } : { direct: urls[0], filename: audioName(filename), kind: 'audio' };
    }
    if (mode === 'mute' && FFMPEG) return { job: { video: urls[0] }, filename, kind: 'video' };
    return { direct: urls[0], filename, kind: /\.mp3$/i.test(filename) ? 'audio' : 'video' };
}

async function jobBlob(job, signal, onText) {
    const res = await fetch('/merge/start', { method: 'POST', headers: planHeaders({ 'Content-Type': 'application/json' }), body: JSON.stringify(job), signal });
    const data = await res.json();
    if (!data.id) throw new Error(srv(data.error) || t('pCantStart'));
    while (true) {
        await new Promise(r => setTimeout(r, 1000));
        if (signal.aborted) throw new DOMException('aborted', 'AbortError');
        let st;
        try { st = await (await fetch('/merge/status?id=' + data.id, { signal })).json(); } catch (e) { if (signal.aborted) throw e; continue; }
        if (st.stage === 'downloading') onText(st.total > 0 ? Math.round(st.done * 100 / st.total) + '%' : mb(st.done));
        else if (st.stage === 'merging') onText(t('pMerge'));
        else if (st.stage === 'converting') onText(t('pConvert', fmtClock(st.converted || 0)));
        else if (st.stage === 'ready') {
            const f = await fetch('/merge/file?id=' + data.id, { signal });
            if (!f.ok) throw new Error(t('pFail'));
            return await f.blob();
        } else throw new Error(srv(st.error) || t('pFail'));
    }
}

async function fetchVideo(link, mode, quality, signal, onText) {
    const res = await fetch('/', {
        method: 'POST', signal,
        headers: planHeaders({ 'Content-Type': 'application/json', 'Accept': 'application/json' }),
        body: JSON.stringify({ url: link, downloadMode: mode, videoQuality: quality }),
    });
    const data = await res.json();
    if (data.status === 'error') {
        const code = data.error && data.error.code;
        throw new Error(t('err')[code] || I18N.ru.err[code] || t('pFail'));
    }
    // Пост из нескольких файлов (карусель Instagram, Threads): забираем все по очереди.
    if (data.status === 'picker' && Array.isArray(data.picker)) {
        const out = [];
        for (let i = 0; i < data.picker.length; i++) {
            const item = data.picker[i];
            const name = item.filename || ('file_' + (i + 1));
            onText((i + 1) + '/' + data.picker.length);
            const f = await fetch(tunnelSrc(item.url, name), { signal });
            if (!f.ok) throw new Error(t('pFail'));
            out.push({ blob: await f.blob(), filename: name, kind: item.type === 'photo' || isPhoto(name) ? 'photo' : mediaKind(name, item.type) });
        }
        if (!out.length) throw new Error(t('noFiles'));
        return out;
    }
    const plan = downloadPlan(data, mode);
    if (!plan) throw new Error(t('noFiles'));
    // Фото: просто файл, обрезка и эффекты к нему не применяются.
    if (plan.direct && isPhoto(plan.filename)) {
        const f = await fetch(tunnelSrc(plan.direct, plan.filename), { signal });
        if (!f.ok) throw new Error(t('pFail'));
        return [{ blob: await f.blob(), filename: plan.filename, kind: 'photo' }];
    }
    // Формат из «Обрезка и формат» (например, mp3 320) применяется ко всем видео плейлиста.
    const edit = FFMPEG ? currentEdit(true) : null;
    if (edit) {
        if (!plan.job) plan.job = plan.kind === 'audio' ? { audio: plan.direct } : { video: plan.direct, whole: mode !== 'mute' };
        plan.job.edit = edit;
        plan.filename = editedName(plan.filename, edit);
        if (edit.format && edit.format !== 'compress') plan.kind = 'audio';
    }
    // «Сделать из видео» (9:16, GIF, стикер) тоже ко всем видео; субтитры у каждого свои, их не трогаем.
    const fx = FFMPEG && plan.kind === 'video' ? currentFx() : null;
    if (fx && fx.kind && fx.kind !== 'transcript') {
        if (!plan.job) plan.job = { video: plan.direct, whole: mode !== 'mute' };
        plan.job.effect = { kind: fx.kind };
        plan.filename = fxName(plan.filename, { kind: fx.kind });
        if (/\.(gif|webp)$/.test(plan.filename)) plan.kind = 'photo';
    }
    let blob;
    if (plan.job) blob = await jobBlob(plan.job, signal, onText);
    else {
        const f = await fetch(tunnelSrc(plan.direct, plan.filename), { signal });
        if (!f.ok) throw new Error(t('pFail'));
        blob = await f.blob();
    }
    return [{ blob, filename: plan.filename, kind: plan.kind }];
}

function fmtLen(s) {
    if (!s) return '';
    const m = Math.floor(s / 60), h = Math.floor(m / 60);
    return (h ? h + ':' + String(m % 60).padStart(2, '0') : m) + ':' + String(s % 60).padStart(2, '0');
}

function renderPlaylist(data, mode) {
    const items = data.items || [];
    const rows = items.map((it, i) => '<li data-i="' + i + '"><label><input type="checkbox" class="bt-chk" checked> ' +
        '<span class="lib-name">' + esc(it.title || it.id) + '</span></label><span class="meta">' + fmtLen(it.seconds) + '</span>' +
        '<span class="bt-st meta"></span></li>').join('');
    result.innerHTML = '<div class="msg ok">📃 <b>' + esc(data.title) + '</b> · ' + esc(t('btCount', items.length)) +
        (data.truncated ? '<br>' + esc(t('btTruncated', items.length)) : '') + '</div>' +
        '<div class="row lib-actions">' +
        '<button type="button" class="btn btn-plain" id="bt-all">' + esc(t('btAll')) + '</button>' +
        '<button type="button" class="btn btn-plain" id="bt-none">' + esc(t('btNone')) + '</button></div>' +
        '<ul class="lib-list bt-list">' + rows + '</ul>' +
        '<label class="lib-keep"><input type="checkbox" id="bt-save" checked> ' + esc(t('btSaveEach')) + '</label>' +
        '<div class="row lib-actions"><button type="button" class="btn btn-main" id="bt-go"></button>' +
        '<button type="button" class="btn btn-plain" id="bt-stop" hidden>✕ ' + esc(t('btStop')) + '</button></div>' +
        '<p class="meta" id="bt-msg"></p>';
    const count = () => result.querySelectorAll('.bt-chk:checked').length;
    const drawGo = () => { $('bt-go').textContent = '⬇ ' + t('btGo', count()); $('bt-go').disabled = !count() || !!batch; };
    drawGo();
    result.querySelector('.bt-list').addEventListener('change', drawGo);
    $('bt-all').onclick = () => { result.querySelectorAll('.bt-chk').forEach(c => { c.checked = true; }); drawGo(); };
    $('bt-none').onclick = () => { result.querySelectorAll('.bt-chk').forEach(c => { c.checked = false; }); drawGo(); };
    $('bt-stop').onclick = () => { if (batch) batch.abort(); };
    $('bt-go').onclick = async () => {
        if (batch) return;
        const quality = $('quality').value;
        const lis = [...result.querySelectorAll('.bt-list li')].filter(li => li.querySelector('.bt-chk').checked);
        batch = new AbortController();
        const signal = batch.signal;
        $('bt-stop').hidden = false;
        drawGo();
        let list = null, ok = 0, failed = 0;
        try { if (Lib.keep()) list = await Lib.createList(data.title); } catch (_) {}
        for (let n = 0; n < lis.length && !signal.aborted; n++) {
            const li = lis[n], it = items[Number(li.dataset.i)];
            const st = li.querySelector('.bt-st');
            $('bt-msg').textContent = t('btProgress', n + 1, lis.length);
            st.textContent = '⏳';
            li.scrollIntoView({ block: 'nearest' });
            try {
                const link = it.link || 'https://www.youtube.com/watch?v=' + it.id;
                const files = await fetchVideo(link, mode, quality, signal, s => { st.textContent = '⏳ ' + s; });
                for (const f of files) {
                    if ($('bt-save').checked) { const u = URL.createObjectURL(f.blob); saveBlob(u, f.filename); setTimeout(() => URL.revokeObjectURL(u), 60000); }
                    if (Lib.keep()) {
                        const id = await Lib.addFile(f.blob, f.filename, f.kind, it.link || 'https://youtu.be/' + it.id);
                        if (list) await Lib.addToList(list.id, id);
                    }
                }
                st.textContent = '✓';
                ok++;
            } catch (err) {
                if (signal.aborted) { st.textContent = ''; break; }
                st.textContent = '✕ ' + (err.message || '');
                st.title = err.message || '';
                failed++;
            }
        }
        $('bt-msg').textContent = signal.aborted ? t('btStopped', ok) : t('btDone', ok, failed);
        batch = null;
        $('bt-stop').hidden = true;
        drawGo();
        if (ok && Lib.keep()) $('bt-msg').insertAdjacentHTML('beforeend', ' <a href="/library" data-nav="library">' + esc(t('navLibrary')) + '</a>');
    };
}

async function loadPlaylist(link, mode) {
    show('info', esc(t('btLoading')));
    try {
        const res = await fetch('/playlist', {
            method: 'POST',
            headers: planHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify({ url: link }),
        });
        const data = await res.json();
        if (data.status === 'playlist') renderPlaylist(data, mode);
        else render(data, mode);
    } catch (_) {
        show('error', esc(t('serverDown')));
    }
}


// ---------- субтитры YouTube: скачать и авто-перевод (перевод — в Премиуме) ----------
const LANG_NAMES = { kk: 'Қазақша', ru: 'Русский', en: 'English' };
function subsPanel(data) {
    const subs = data.subtitles;
    if (!subs || !subs.tracks || !subs.tracks.length) return;
    // Сначала дорожка на языке интерфейса, потом написанные людьми, потом автоматические.
    const tracks = subs.tracks.slice().sort((a, b) => (b.lang === LANG) - (a.lang === LANG) || a.auto - b.auto);
    const prem = isPremium();
    const trOpts = tracks.map((tr, i) => '<option value="' + i + '">' + esc(tr.name || tr.lang) + (tr.auto ? ' (' + esc(t('subAuto')) + ')' : '') + '</option>').join('');
    const tlOpts = '<option value="">' + esc(t('subNoTr')) + '</option>' +
        (subs.translate || []).map(l => '<option value="' + esc(l) + '">' + esc(t('subTo')) + ' ' + esc(LANG_NAMES[l] || l) + (prem ? '' : ' 👑') + '</option>').join('');
    result.insertAdjacentHTML('beforeend', '<div class="subs-box" id="subs-box"><b>💬 ' + esc(t('subTitle')) + '</b>' +
        '<div class="options"><select id="sub-track">' + trOpts + '</select>' +
        '<select id="sub-tl">' + tlOpts + '</select>' +
        '<select id="sub-fmt"><option value="srt">SRT</option><option value="vtt">VTT</option><option value="txt">' + esc(t('subTxt')) + '</option></select>' +
        '<button type="button" class="btn btn-plain" id="sub-dl">⬇ ' + esc(t('subDl')) + '</button>' +
        '<button type="button" class="btn btn-plain" id="sub-play">▶ ' + esc(t('subPlay')) + '</button>' +
        (PLAN && PLAN.ai ? '<button type="button" class="btn btn-plain" id="sub-ai">✨ ' + esc(t('aiBtn')) + (prem ? '' : ' 👑') + '</button>' : '') +
        '</div><p class="meta" id="sub-msg"></p><div class="msg info" id="sub-ai-out" hidden></div></div>');
    $('subs-box').tracks = tracks; // для «Вшить в видео» в app.js
    const drawTr = () => {
        const tr = tracks[Number($('sub-track').value)];
        $('sub-tl').disabled = !tr || !tr.translatable;
        if ($('sub-tl').disabled) $('sub-tl').value = '';
    };
    drawTr();
    $('sub-track').onchange = drawTr;
    const get = async fmt => {
        const tr = tracks[Number($('sub-track').value)];
        const tl = $('sub-tl').value;
        if (tl && !isPremium()) throw new Error(t('subPremium'));
        const q = '/subtitles?url=' + encodeURIComponent(tr.url) + '&fmt=' + fmt + (tl ? '&tlang=' + tl : '') +
            '&name=' + encodeURIComponent((data.filename || 'subtitles').replace(/\.[^.]+$/, ''));
        const res = await fetch(q, { headers: planHeaders() });
        if (!res.ok) throw new Error(srv(await res.text()) || t('pFail'));
        return { blob: await res.blob(), tl, tr };
    };
    $('sub-dl').onclick = async () => {
        const fmt = $('sub-fmt').value;
        $('sub-msg').textContent = t('subLoading');
        try {
            const { blob, tl, tr } = await get(fmt);
            const base = (data.filename || 'subtitles').replace(/\.[^.]+$/, '');
            const u = URL.createObjectURL(blob);
            saveBlob(u, base + '.' + (tl || tr.lang) + '.' + fmt);
            setTimeout(() => URL.revokeObjectURL(u), 60000);
            $('sub-msg').textContent = t('subDone');
        } catch (e) { $('sub-msg').textContent = e.message; }
    };
    const ai = $('sub-ai');
    if (ai) ai.onclick = async () => {
        if (!isPremium()) { $('sub-msg').textContent = t('aiPremium'); return; }
        const tr = tracks[Number($('sub-track').value)];
        const out = $('sub-ai-out');
        ai.disabled = true;
        $('sub-msg').textContent = t('aiWait');
        try {
            const res = await fetch('/summary', {
                method: 'POST',
                headers: planHeaders({ 'Content-Type': 'application/json' }),
                body: JSON.stringify({ url: tr.url, lang: LANG, title: data.title || data.filename || '' }),
            });
            let r = {};
            try { r = await res.json(); } catch (_) {}
            if (!res.ok || !r.summary) throw new Error(srv(r.error) || t('pFail'));
            out.innerHTML = '<b>✨ ' + esc(t('aiTitle')) + '</b><div style="white-space:pre-line;margin-top:6px">' + esc(r.summary) + '</div>' +
                '<p class="meta" style="margin:8px 0 0">' + esc(t('aiNote')) + ' <button type="button" class="btn btn-plain" id="sub-ai-copy" style="padding:4px 10px;font-size:14px">' + esc(t('aiCopy')) + '</button></p>';
            out.hidden = false;
            $('sub-ai-copy').onclick = () => { navigator.clipboard && navigator.clipboard.writeText(r.summary); $('sub-ai-copy').textContent = '✓'; };
            $('sub-msg').textContent = '';
        } catch (e) { $('sub-msg').textContent = e.message; }
        ai.disabled = false;
    };
    $('sub-play').onclick = async () => {
        if (!Player.hasVideo()) { $('sub-msg').textContent = t('subNoVideo'); return; }
        $('sub-msg').textContent = t('subLoading');
        try {
            const { blob, tl, tr } = await get('vtt');
            const lang = tl || tr.lang;
            Player.addSubs(URL.createObjectURL(new Blob([blob], { type: 'text/vtt' })), LANG_NAMES[lang] || tr.name || lang, lang);
            $('sub-msg').textContent = t('subShown');
        } catch (e) { $('sub-msg').textContent = e.message; }
    };
}
