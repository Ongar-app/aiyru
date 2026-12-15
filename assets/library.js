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

    return { open, close, draw: () => { if (idx >= 0) draw(); } };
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
