// ---------- язык ----------
let LANG = localStorage.getItem('aiyru.lang');
const qLang = new URLSearchParams(location.search).get('lang');
if (qLang && I18N[qLang]) LANG = qLang;
if (!I18N[LANG]) LANG = 'ru';

function t(key, ...args) {
    let s = I18N[LANG][key];
    if (s === undefined) s = I18N.ru[key];
    if (typeof s !== 'string') return s;
    return s.replace(/\{(\d)\}/g, (_, i) => args[i]);
}

function esc(s) {
    return String(s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
}

const $ = id => document.getElementById(id);

// ---------- Telegram Mini App ----------
// Скрипт Telegram подключается только когда страницу открыл сам Telegram (он передаёт
// tgWebAppData в адресе). Дальше: цвета шапки, безопасные зоны, кнопка «Назад», язык.
let TG = null;
function bgColor() { return getComputedStyle(document.documentElement).getPropertyValue('--bg').trim() || '#EAF5FD'; }
function paintTelegram() {
    if (!TG || !TG.isVersionAtLeast) return;
    try {
        if (TG.isVersionAtLeast('6.1')) { TG.setHeaderColor(bgColor()); TG.setBackgroundColor(bgColor()); }
        if (TG.isVersionAtLeast('7.10')) TG.setBottomBarColor(bgColor());
    } catch (_) { /* старый Telegram */ }
}
function initTelegram() {
    const tg = window.Telegram && window.Telegram.WebApp;
    if (!tg || !tg.initData && !/tgWebApp/.test(location.hash)) return;
    TG = tg;
    document.body.classList.add('tg');
    tg.ready();
    tg.expand();
    const ver = v => tg.isVersionAtLeast && tg.isVersionAtLeast(v);
    try {
        paintTelegram();
        if (ver('7.7')) tg.disableVerticalSwipes();
    } catch (_) { /* старые версии Telegram не умеют, это не страшно */ }
    tg.onEvent && tg.onEvent('themeChanged', paintTelegram);
    tg.BackButton.onClick(() => {
        if (fsActive()) exitFs(); else history.back();
    });
    if (!localStorage.getItem('aiyru.lang') && !qLang) {
        const code = ((tg.initDataUnsafe && tg.initDataUnsafe.user && tg.initDataUnsafe.user.language_code) || '').slice(0, 2);
        const l = code === 'kk' ? 'kk' : code === 'ru' ? 'ru' : code ? 'en' : '';
        if (l && l !== LANG) { LANG = l; applyLang(); }
    }
    if (typeof showView === 'function') showView(viewFromPath());
}
if (/tgWebApp/.test(location.hash + location.search)) {
    const s = document.createElement('script');
    s.src = 'https://telegram.org/js/telegram-web-app.js';
    s.onload = () => { if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', initTelegram); else initTelegram(); };
    document.head.appendChild(s);
}

function applyLang() {
    document.documentElement.lang = LANG === 'kk' ? 'kk' : LANG;
    document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = t(el.dataset.i18n); });
    document.querySelectorAll('[data-i18n-ph]').forEach(el => { el.placeholder = t(el.dataset.i18nPh); });
    document.querySelectorAll('[data-i18n-title]').forEach(el => { el.title = t(el.dataset.i18nTitle); el.setAttribute('aria-label', el.title); });
    document.querySelectorAll('.langs button').forEach(b => b.classList.toggle('on', b.dataset.lang === LANG));
    document.querySelectorAll('ul.services .tag').forEach(el => { el.textContent = t(el.parentElement.classList.contains('ok') ? 'works' : 'soon'); });
    document.title = 'Aiyru ' + t('titleRest');
    $('lead').textContent = t('lead2', Math.max(0, $('lead').dataset.count - 4));
    syncUrl();
    $('pl-fs').title = t(fsActive() ? 'exitFullscreen' : 'fullscreen');
    updateSideTitle();
    updateOffer();
    drawDocs();
    drawClock();
    drawWeather();
    drawPlan();
    if (!$('view-library').hidden) drawLibrary();
    if (typeof Montage !== 'undefined') Montage.draw();
    if (typeof Guide !== 'undefined') Guide.draw();
    Player.draw();
    $('ios-steps').innerHTML = t('iosSteps').replace('{SHARE}', SHARE_ICON);
    // Перерисовываем результат на новом языке, если не идёт скачивание.
    if (lastRender && !batch && !result.querySelector('button.job:disabled')) render(lastRender.data, lastRender.mode, false);
}

document.querySelectorAll('.langs button').forEach(b => b.addEventListener('click', () => {
    LANG = b.dataset.lang;
    localStorage.setItem('aiyru.lang', LANG);
    applyLang();
}));

// ---------- дата и время ----------
function drawClock() {
    const now = new Date();
    $('time').textContent = String(now.getHours()).padStart(2, '0') + ':' + String(now.getMinutes()).padStart(2, '0');
    let d;
    if (LANG === 'kk') {
        // Не во всех браузерах есть казахские названия дней и месяцев, поэтому пишем сами.
        d = now.getFullYear() + ' жылғы ' + now.getDate() + ' ' + KK_MONTHS[now.getMonth()] + ', ' + KK_DAYS[now.getDay()];
    } else try {
        d = new Intl.DateTimeFormat(LOCALE[LANG], { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }).format(now);
    } catch (_) { d = now.toLocaleDateString(); }
    $('date').textContent = d;
}
setInterval(drawClock, 5000);
const KK_MONTHS = ['қаңтар', 'ақпан', 'наурыз', 'сәуір', 'мамыр', 'маусым', 'шілде', 'тамыз', 'қыркүйек', 'қазан', 'қараша', 'желтоқсан'];
const KK_DAYS = ['жексенбі', 'дүйсенбі', 'сейсенбі', 'сәрсенбі', 'бейсенбі', 'жұма', 'сенбі'];

// ---------- погода (как в ЦКБ: Open-Meteo через сервер) ----------
const IC = {
    sun: '<circle cx="12" cy="12" r="4.5"/><path d="M12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M4.9 19.1l1.8-1.8M17.3 6.7l1.8-1.8"/>',
    moon: '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>',
    pcloud: '<path d="M8.5 5.5V4M3.8 7.3l1 1M13.2 7.3l-1 1"/><circle cx="8.5" cy="10" r="3"/><path d="M8 19h9a3.5 3.5 0 0 0 0-7 5 5 0 0 0-9.6 1.2A3 3 0 0 0 8 19z"/>',
    cloud: '<path d="M7 19h10.5a4 4 0 0 0 0-8 6 6 0 0 0-11.5 1.6A3.3 3.3 0 0 0 7 19z"/>',
    fog: '<path d="M7 13h10.5a3.5 3.5 0 0 0 0-7 5.5 5.5 0 0 0-10.6 1.4A2.8 2.8 0 0 0 7 13z"/><path d="M4 17h16M6 20.5h12"/>',
    rain: '<path d="M7 15h10.5a4 4 0 0 0 0-8 6 6 0 0 0-11.5 1.6A3.3 3.3 0 0 0 7 15z"/><path d="M8 18l-1 3M12 18l-1 3M16 18l-1 3"/>',
    snow: '<path d="M7 14h10.5a4 4 0 0 0 0-8 6 6 0 0 0-11.5 1.6A3.3 3.3 0 0 0 7 14z"/><path d="M8 18v.01M12 17v.01M16 18v.01M10 21v.01M14 21v.01" stroke-width="2.6"/>',
    storm: '<path d="M7 14h10.5a4 4 0 0 0 0-8 6 6 0 0 0-11.5 1.6A3.3 3.3 0 0 0 7 14z"/><path d="M12.5 15l-2.5 4h3.5l-2 4"/>',
};
function wxIcon(code, day) {
    const k = code === 0 ? (day ? 'sun' : 'moon') : code <= 2 ? 'pcloud' : code === 3 ? 'cloud' : code <= 48 ? 'fog'
        : code <= 67 || (code >= 80 && code <= 82) ? 'rain' : code <= 86 ? 'snow' : 'storm';
    return '<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + IC[k] + '</svg>';
}
let WX = null;
function drawWeather() {
    const box = $('wx'), sep = $('wx-sep');
    if (!WX || WX.off) { box.hidden = sep.hidden = true; return; }
    box.hidden = sep.hidden = false;
    const city = (CITY[WX.city] && CITY[WX.city][LANG]) || WX.city || '';
    const n = WX.now;
    if (!n) { box.innerHTML = '<span class="wx-txt">' + esc(city) + ': ' + esc(t('wxOff')) + '</span>'; return; }
    const sg = v => { v = Math.round(v); return (v > 0 ? '+' : v < 0 ? '−' : '') + Math.abs(v); };
    const text = WMO[LANG][n.code] || WMO.ru[n.code] || '';
    box.title = city + ': ' + text + '; ' + t('feels') + ' ' + sg(n.feels) + ' °C; ' + t('hum') + ' ' + Math.round(n.hum) + ' %; ' + t('wind') + ' ' + n.wind.toFixed(1) + ' ' + t('ms') + ' (Open-Meteo)';
    box.innerHTML = wxIcon(n.code, n.day) + '<b>' + sg(n.temp) + ' °C</b><span class="wx-txt">' + esc(city) + ', ' + esc(text) + ', ' + esc(t('wind')) + ' ' + Math.round(n.wind) + ' ' + esc(t('ms')) + '</span>';
}
async function loadWeather() {
    try { WX = await (await fetch('/weather')).json(); } catch (_) { WX = null; }
    drawWeather();
}
setInterval(loadWeather, 15 * 60000);

// ---------- левая панель ----------
function updateSideTitle() {
    const closed = document.body.classList.contains('side-closed');
    $('side-toggle').title = t(closed ? 'showPanel' : 'hidePanel');
    $('side-toggle').setAttribute('aria-label', $('side-toggle').title);
}
// Панель выезжает поверх страницы и по умолчанию спрятана: сервисы видны в бегущей ленте.
document.body.classList.add('side-closed');
function setSide(open) {
    document.body.classList.toggle('side-closed', !open);
    updateSideTitle();
}
$('side-toggle').addEventListener('click', () => setSide(document.body.classList.contains('side-closed')));
$('tab-more').addEventListener('click', () => setSide(document.body.classList.contains('side-closed')));
$('scrim').addEventListener('click', () => setSide(false));
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !document.body.classList.contains('side-closed')) setSide(false); });

// ---------- сервисы ----------
const SERVICE_COLORS = { youtube: '#FF0033', tiktok: '#25F4EE', instagram: '#E1306C', vk: '#0077FF', twitter: '#9CA3AF', facebook: '#1877F2',
    reddit: '#FF4500', soundcloud: '#FF5500', twitch: '#9146FF', vimeo: '#1AB7EA', rutube: '#00A1E7', pinterest: '#E60023', ok: '#EE8208',
    bilibili: '#00A1D6', dailymotion: '#0D6EFD', snapchat: '#FFFC00', bluesky: '#1185FE', tumblr: '#6A8CB4', loom: '#625DF5',
    streamable: '#0F90FA', newgrounds: '#FDA238', threads: '#E5E5E5' };
// «Работает с»: первые шесть сервисов и «+N», которое открывает полный список.
(function buildServices() {
    const items = [...document.querySelectorAll('ul.services li.ok')];
    items.forEach(li => { const c = SERVICE_COLORS[li.dataset.id]; if (c) li.style.setProperty('--c', c); });
    const top = ['youtube', 'tiktok', 'instagram', 'vk', 'facebook', 'twitter'];
    const shown = top.map(id => items.find(li => li.dataset.id === id)).filter(Boolean);
    const chips = shown.map(li => '<span class="chip"><i style="--c:' + (SERVICE_COLORS[li.dataset.id] || '#888') + '"></i>' + esc(li.firstChild.textContent.trim()) + '</span>').join('');
    const rest = items.length - shown.length;
    $('svc-row').innerHTML = chips + (rest > 0 ? '<button type="button" class="chip" id="svc-more">+' + rest + '</button>' : '');
    if (rest > 0) $('svc-more').addEventListener('click', () => setSide(true));
})();

// ---------- цвет оформления ----------
function setTheme(name) {
    document.documentElement.dataset.theme = name;
    localStorage.setItem('aiyru.theme', name);
    drawTheme();
}
function drawTheme() {
    const cur = document.documentElement.dataset.theme;
    document.querySelectorAll('[data-set-theme]').forEach(b => b.classList.toggle('on', b.dataset.setTheme === cur));
    $('theme-color').content = bgColor();
    paintTelegram();
}
document.querySelectorAll('[data-set-theme]').forEach(b => b.addEventListener('click', () => setTheme(b.dataset.setTheme)));
$('hdr-theme').addEventListener('click', () => setSide(true));
drawTheme();

// ---------- разделы: главная, оферта, правообладателям ----------
const VIEWS = { home: '/', offer: '/offer', rights: '/rightholders', premium: '/premium', library: '/library', montage: '/montage', guide: '/guide' };
function viewFromPath() {
    if (location.pathname.startsWith('/offer')) return 'offer';
    if (location.pathname.startsWith('/premium')) return 'premium';
    if (location.pathname.startsWith('/library')) return 'library';
    if (location.pathname.startsWith('/montage')) return 'montage';
    if (location.pathname.startsWith('/rightholders')) return 'rights';
    if (location.pathname.startsWith('/guide')) return 'guide';
    return 'home';
}
function showView(v) {
    for (const k of Object.keys(VIEWS)) $('view-' + k).hidden = k !== v;
    // Плеер один на всю страницу: он переезжает в медиатеку и обратно, не прерывая звук.
    const slot = v === 'library' ? $('lib-slot') : $('home-slot');
    if ($('player').parentElement !== slot) slot.appendChild($('player'));
    if (v === 'library') drawLibrary();
    if (v === 'montage') Montage.draw();
    document.querySelectorAll('.side-nav a, .topnav a, .tabbar a').forEach(a => a.classList.toggle('on', a.dataset.nav === v));
    if (TG) TG.BackButton[v === 'home' ? 'hide' : 'show']();
    window.scrollTo(0, 0);
    if (v === 'guide') { Guide.draw(); Guide.jump(); }
}
document.addEventListener('click', e => {
    const a = e.target.closest('a[data-nav]');
    if (!a || e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault();
    setSide(false);
    const v = a.dataset.nav;
    if (location.pathname !== VIEWS[v]) history.pushState(null, '', VIEWS[v]);
    showView(v);
});
window.addEventListener('popstate', () => showView(viewFromPath()));

function docHtml(sections, email) {
    return sections.map(([h, body]) => (h ? '<h2>' + esc(h) + '</h2>' : '') +
        '<div class="para">' + body.replace('{EMAIL}', email) + '</div>').join('');
}
function emailHtml() {
    return CONTACT_EMAIL ? '<a href="mailto:' + esc(CONTACT_EMAIL) + '"><b>' + esc(CONTACT_EMAIL) + '</b></a>' : '<i>(' + esc(t('noEmail')) + ')</i>';
}
function drawDocs() {
    const offer = docHtml(t('offer'), emailHtml());
    $('offer-title').textContent = t('offerTitle');
    $('offer-body').innerHTML = offer + '<p class="edition">' + esc(t('offerEdition')) + '</p>';
    $('offer-page').innerHTML = '<h1 class="title" style="font-size:28px">' + esc(t('offerTitle')) + '</h1>' + offer +
        '<p class="edition">' + esc(t('offerEdition')) + '</p>' +
        (offerAccepted() ? '<p><b>✓ ' + esc(t('offerBtnOk')) + '</b></p>' : '<button type="button" class="btn btn-main" id="offer-page-btn">' + esc(t('accept')) + '…</button>');
    const pb = $('offer-page-btn');
    if (pb) pb.addEventListener('click', () => openOffer(false));
    $('rights-page').innerHTML = '<h1 class="title" style="font-size:28px">' + esc(t('rightsTitle')) + '</h1>' + docHtml(t('rights'), emailHtml());
}

// ---------- тарифы: бесплатный и премиум ----------
// Купленный код хранится только в этом браузере и отправляется серверу с каждым запросом.
let PLAN = null;
function premiumCode() { return localStorage.getItem('aiyru.code') || ''; }
function planHeaders(extra) {
    const h = Object.assign({}, extra || {});
    const code = premiumCode();
    if (code) h['X-Aiyru-Code'] = code;
    return h;
}
function isPremium() { return !!(PLAN && PLAN.premium); }
async function loadPlan(code) {
    const headers = code !== undefined ? (code ? { 'X-Aiyru-Code': code } : {}) : planHeaders();
    try { return await (await fetch('/plan', { headers })).json(); } catch (_) { return null; }
}
async function refreshPlan() {
    const p = await loadPlan();
    if (p) PLAN = p;
    drawPlan();
}
function drawPlan() {
    const on = isPremium();
    $('prem-badge').classList.toggle('on', on);
    $('prem-text').textContent = t(on ? 'premiumOn' : 'premiumBtn');
    // Качество выше 1080p — значок 👑, если премиума нет.
    document.querySelectorAll('#quality option[data-q]').forEach(o => {
        const label = o.dataset.q === 'qMax' ? t('qMax') : o.dataset.q;
        o.textContent = label + (o.hasAttribute('data-prem') && PLAN && !on ? ' 👑' : '');
    });
    drawPremiumPage();
    drawEditBox();
    drawAuto();
    drawFx();
    // Монтаж рисуется раньше, чем приходит тариф: перерисовать, иначе висит «только в Премиуме».
    if (typeof Montage !== 'undefined' && !$('view-montage').hidden) Montage.draw();
    // Руководство показывает только то, что включено на этом сервере.
    if (typeof Guide !== 'undefined') Guide.draw();
}
function drawPremiumPage() {
    const box = $('premium-page');
    const limit = PLAN && PLAN.free ? PLAN.free.dailyLimit : 30;
    const rows = t('premRows').map(([name, free, paid]) =>
        '<tr><td>' + esc(name) + '</td><td>' + esc(free.replace('{LIMIT}', limit)) + '</td><td class="paid">' + esc(paid) + '</td></tr>').join('');
    let status = '';
    if (PLAN && PLAN.source === 'all') status = '<div class="msg ok">' + esc(t('premAll')) + '</div>';
    else if (PLAN && PLAN.premium && PLAN.until) status = '<div class="msg ok">👑 ' + esc(t('premUntil', PLAN.until.split('-').reverse().join('.'))) + '</div>';
    else if (PLAN && PLAN.free && PLAN.free.dailyLimit > 0)
        status = '<div class="msg info">' + esc(t('premLeft', Math.max(0, PLAN.free.dailyLimit - PLAN.free.usedToday), PLAN.free.dailyLimit)) + '</div>';
    const code = premiumCode();
    box.innerHTML = '<h1 class="title" style="font-size:28px">👑 ' + esc(t('premTitle')) + '</h1>' +
        '<p class="para">' + esc(t('premLead')) + '</p>' +
        '<table class="plans"><thead><tr><th></th><th>' + esc(t('premFree')) + '</th><th class="paid">👑 ' + esc(t('premPaid')) + '</th></tr></thead><tbody>' + rows + '</tbody></table>' +
        '<div class="prem-status">' + status + '</div>' +
        '<p class="para">' + esc(t('premBuy')) + '</p>' +
        '<label for="prem-input"><b>' + esc(t('premCode')) + '</b></label>' +
        '<div class="prem-code"><input id="prem-input" autocomplete="off" spellcheck="false" placeholder="' + esc(t('premCodePh')) + '" value="' + esc(code) + '">' +
        '<button type="button" class="btn btn-main" id="prem-activate">' + esc(t('premActivate')) + '</button>' +
        (code ? '<button type="button" class="btn btn-plain" id="prem-forget">' + esc(t('premForget')) + '</button>' : '') + '</div>' +
        '<p class="meta" id="prem-msg"></p>';
    $('prem-activate').addEventListener('click', activateCode);
    const f = $('prem-forget');
    if (f) f.addEventListener('click', () => { localStorage.removeItem('aiyru.code'); refreshPlan(); });
}
async function activateCode() {
    const code = $('prem-input').value.trim().toUpperCase();
    if (!code) return;
    const p = await loadPlan(code);
    if (p && p.premium && p.source === 'code') {
        localStorage.setItem('aiyru.code', code);
        PLAN = p;
        drawPlan();
    } else {
        $('prem-msg').textContent = t('premBad');
    }
}

// ---------- обрезка и конвертация (Премиум) ----------
// «1:23», «83» или «1:02:03» → секунды. Пусто — null, ошибка — NaN.
function parseClock(v) {
    v = String(v || '').trim().replace(',', '.');
    if (!v) return null;
    if (!/^\d+(\.\d+)?$|^\d+:\d{1,2}(\.\d+)?$|^\d+:\d{1,2}:\d{1,2}(\.\d+)?$/.test(v)) return NaN;
    return v.split(':').reduce((acc, p) => acc * 60 + Number(p), 0);
}
function fmtClock(s) {
    s = Math.max(0, Math.floor(s));
    const m = Math.floor(s / 60), h = Math.floor(m / 60);
    return (h ? h + ':' + String(m % 60).padStart(2, '0') : m) + ':' + String(s % 60).padStart(2, '0');
}
// Монтаж: дополнительные фрагменты «с … по …» под первым. Все склеиваются по порядку.
const MAX_SEGMENTS = 20;
function segRows() { return [...$('edit-segs').querySelectorAll('.edit-seg')]; }
function renumberSegs() {
    const rows = segRows();
    rows.forEach((r, i) => { r.querySelector('.seg-n').textContent = (i + 2) + '.'; });
    $('seg-n1').hidden = !rows.length;
    $('seg-hint').hidden = !rows.length;
    $('seg-add').hidden = rows.length + 1 >= MAX_SEGMENTS;
}
function addSegment() {
    if (segRows().length + 1 >= MAX_SEGMENTS) return;
    const row = document.createElement('div');
    row.className = 'edit-seg';
    row.innerHTML = '<span class="seg-n"></span>' +
        '<label><span data-i18n="editFrom">' + esc(t('editFrom')) + '</span> <input class="edit-time seg-start" placeholder="0:00" autocomplete="off"></label>' +
        '<label><span data-i18n="editTo">' + esc(t('editTo')) + '</span> <input class="edit-time seg-end" placeholder="' + esc(t('editToPh')) + '" data-i18n-ph="editToPh" autocomplete="off"></label>' +
        '<button type="button" class="seg-del" data-i18n-title="segDel" title="' + esc(t('segDel')) + '" aria-label="' + esc(t('segDel')) + '">×</button>';
    $('edit-segs').appendChild(row);
    renumberSegs();
    row.querySelector('.seg-start').focus();
}
$('seg-add').addEventListener('click', addSegment);
$('edit-segs').addEventListener('click', e => {
    const del = e.target.closest('.seg-del');
    if (!del) return;
    del.closest('.edit-seg').remove();
    renumberSegs();
    editChanged();
});
// Что выбрано в «Обрезка и формат». null — ничего (или нет Премиума, или ошибка во времени).
function currentEdit(formatOnly) {
    const format = $('edit-format').value;
    // У звука нет картинки: поворот к нему не относится.
    const audio = $('form').querySelector('input[name=mode]:checked').value === 'audio' || (format && format !== 'compress');
    const rotate = (!audio && $('edit-rotate').value) || null;
    const ranges = formatOnly ? [] : [[$('edit-start'), $('edit-end')]]
        .concat(segRows().map(r => [r.querySelector('.seg-start'), r.querySelector('.seg-end')]))
        .map(([a, b]) => ({ start: parseClock(a.value), end: parseClock(b.value) }))
        .filter(r => r.start !== null || r.end !== null);
    let note = '';
    if (ranges.some(r => Number.isNaN(r.start) || Number.isNaN(r.end))) note = t('editBadTime');
    else if (ranges.some(r => r.start !== null && r.end !== null && r.end <= r.start)) note = t('editOrder');
    else if ((ranges.some(r => r.start || r.end) || format || rotate) && PLAN && !PLAN.premium) note = t('editPremium');
    if (!formatOnly) $('edit-note').textContent = note;
    const cut = ranges.filter(r => r.start || r.end).map(r => ({ start: r.start || null, end: r.end || null }));
    if (note || !(cut.length || format || rotate)) return null;
    // Несколько фрагментов — монтаж, один — обычная обрезка.
    if (cut.length > 1) return { start: null, end: null, segments: cut, format: format || null, rotate };
    return { start: cut[0] ? cut[0].start : null, end: cut[0] ? cut[0].end : null, format: format || null, rotate };
}
function editedName(name, edit) {
    const ext = edit.format && edit.format.startsWith('mp3') ? 'mp3' : edit.format === 'm4a' ? 'm4a' : null;
    return ext ? name.replace(/\.[^.]+$/, '') + '.' + ext : name;
}
function drawEditBox() {
    $('edit-crown').hidden = isPremium();
    $('edit-box').classList.toggle('on', !!currentEdit());
}
function editChanged() {
    drawEditBox();
    // Кнопки результата перестраиваются под новую обработку, если ничего не качается.
    if (lastRender && !batch && !result.querySelector('button.job:disabled')) render(lastRender.data, lastRender.mode, false);
}
// Поля фрагментов добавляются на ходу, поэтому слушаем всю панель.
$('edit-box').addEventListener('change', e => { if (e.target.matches('input, select')) editChanged(); });

// ---------- «Сделать из видео»: GIF, стикеры, 9:16, субтитры в кадре, озвучка (Премиум) ----------
// Что делать с субтитрами YouTube: { idx, url, tlang, burn, dub } или null.
let burn = null;
const FX_EXT = { gif: 'gif', sticker_tg: 'webm', sticker_wa: 'webp' };
// Автосубтитры: речь самого видео распознаётся на сервере. Работают для любого
// видео, а для своего файла это единственный способ получить субтитры.
function currentAuto() {
    if (!PLAN || !PLAN.stt || $('as-box').hidden) return null;
    const burnOn = $('as-burn').checked;
    const dub = ($('as-dub') && $('as-dub').value) || null;
    if (!burnOn && !dub) return null;
    return {
        auto: true, burn: burnOn, dub,
        lang: $('as-lang').value || null,
        tlang: (PLAN.ai && $('as-tl').value) || null,
        style: ($('form').querySelector('input[name=as-style]:checked') || {}).value || null,
        fix: !!(PLAN.ai && $('as-fix').checked),
    };
}
// Голоса автосубтитров: под язык перевода или речи; с ИИ — все (перевод сделается сам).
function fillAutoDub() {
    const voices = (PLAN && PLAN.dub) || [];
    const sel = $('as-dub');
    $('as-dub-box').hidden = !voices.length;
    if (!voices.length) return;
    const keep = sel.value;
    const lang = (PLAN.ai && $('as-tl').value) || $('as-lang').value;
    const crown = isPremium() ? '' : ' 👑';
    sel.innerHTML = '<option value="">' + esc(t('dubNone')) + '</option>' + voiceOptions(voices, PLAN.ai && !$('as-tl').value ? '' : lang, keep, crown);
    if (keep && sel.value !== keep) sel.value = '';
    $('as-listen').hidden = !sel.value;
}
function drawAuto() {
    $('as-box').hidden = !(PLAN && PLAN.stt && FFMPEG);
    if ($('as-box').hidden) return;
    $('as-crown').hidden = isPremium();
    $('as-tl-box').hidden = !PLAN.ai;
    $('as-fix-box').hidden = !PLAN.ai;
    $('as-styles').hidden = !$('as-burn').checked;
    fillAutoDub();
}
['as-burn', 'as-lang', 'as-tl', 'as-fix', 'as-dub'].forEach(id => $(id).addEventListener('change', () => {
    if (id === 'as-lang' || id === 'as-tl') fillAutoDub();
    if (id === 'as-burn') $('as-styles').hidden = !$('as-burn').checked;
    $('as-listen').hidden = !$('as-dub').value;
    drawFx();
    redrawResult();
}));
$('form').querySelectorAll('input[name=as-style]').forEach(r => r.addEventListener('change', () => { drawFx(); redrawResult(); }));
$('as-listen').addEventListener('click', () => playVoice($('as-dub').value));

function currentFx() {
    const kind = ($('form').querySelector('input[name=fx]:checked') || {}).value || '';
    const mode = $('form').querySelector('input[name=mode]:checked').value;
    const yt = burn && (burn.burn || burn.dub) ? burn : null;
    // Субтитры YouTube важнее автосубтитров: они уже готовы и точнее.
    const auto = yt ? null : currentAuto();
    $('as-note').textContent = yt && $('as-box').open && ($('as-burn').checked || $('as-dub').value) ? t('asYt') : '';
    const subs = yt || auto;
    // Текст из видео: только язык речи, работает и для «Только звук».
    if (kind === 'transcript') {
        const n = PLAN && !PLAN.premium ? t('fxPremium') : '';
        $('fx-note').textContent = n;
        return n ? null : { kind, lang: $('fx-lang').value || null };
    }
    let note = '';
    if (!kind && !subs) note = '';
    else if (PLAN && !PLAN.premium) note = t('fxPremium');
    else if (mode === 'audio') note = t('fxAudio');
    else if (subs && subs.burn && FX_EXT[kind] && kind !== 'gif') note = t('fxNoSubs');
    else if (subs && subs.dub && FX_EXT[kind]) note = t('fxNoDub');
    else if (subs && subs.dub && mode === 'mute') note = t('fxDubMute');
    $('fx-note').textContent = note;
    if (note || (!kind && !subs)) return null;
    return {
        kind: kind || null,
        subs: !subs ? null : subs.auto
            ? { auto: true, lang: subs.lang, tlang: subs.tlang, burn: subs.burn, style: subs.style, fix: subs.fix }
            : { url: subs.url, tlang: subs.tlang || null, burn: !!subs.burn },
        dub: subs && subs.dub ? subs.dub : null,
    };
}
function fxName(name, fx) {
    const base = name.replace(/\.[^.]+$/, '');
    if (fx.kind === 'transcript') return base + '.srt';
    if (FX_EXT[fx.kind]) return base + (fx.kind.startsWith('sticker') ? '.sticker.' : '.') + FX_EXT[fx.kind];
    const lang = fx.subs && (fx.subs.tlang || (fx.dub ? fx.dub.slice(0, 2) : 'subs'));
    return base + (fx.kind ? '.9x16' : '') + (lang ? '.' + lang : '') + (fx.dub ? '.voice' : '') + '.mp4';
}
function fxLabel(fx) {
    if (fx.kind === 'transcript') return t('dlText');
    if (fx.kind === 'gif') return t('dlGif');
    if (fx.kind && fx.kind.startsWith('sticker')) return t('dlSticker');
    if (fx.kind) return t('dlVertical');
    if (fx.dub) return t('dlDub');
    return t('dlSubs');
}
function drawFx() {
    $('fx-crown').hidden = isPremium();
    $('fx-tr').hidden = !(PLAN && PLAN.stt);
    const tr = $('form').querySelector('input[name=fx][value=transcript]');
    if (tr.checked && $('fx-tr').hidden) $('form').querySelector('input[name=fx][value=""]').checked = true;
    $('fx-lang-box').hidden = !tr.checked;
    const fx = currentFx();
    $('fx-box').classList.toggle('on', !!(fx && fx.kind));
    $('as-box').classList.toggle('on', !!(fx && fx.subs && fx.subs.auto));
}
// Перерисовать кнопки результата под новый выбор, если сейчас ничего не качается.
function redrawResult() {
    if (lastRender && !batch && !result.querySelector('button.job:disabled')) render(lastRender.data, lastRender.mode, false);
}
$('fx-lang').addEventListener('change', redrawResult);
$('form').querySelectorAll('input[name=fx]').forEach(r => r.addEventListener('change', () => {
    drawFx();
    redrawResult();
}));
// Язык, на котором будут субтитры: перевод или сама дорожка («ru-RU» → «ru»).
function subsLang(tracks) {
    const tr = tracks[Number($('sub-track').value)];
    return ($('sub-tl').value || (tr && tr.lang) || '').toLowerCase().split('-')[0];
}
// ---------- голоса озвучки ----------
// kk_f2 → «Женский 2», ru_child → «Детский». Порядок голосов — как прислал сервер.
function voiceName(id) {
    const kind = id.split('_')[1] || '';
    const m = /^(f|m)(\d*)$/.exec(kind);
    if (m) return t(m[1] === 'f' ? 'voF' : 'voM', m[2] || '1');
    return t(kind === 'child' ? 'voChild' : 'voDeep');
}
// Пункты списка голосов; lang — только этот язык, иначе все с подписями языков.
function voiceOptions(voices, lang, selected, crown) {
    const opt = id => '<option value="' + id + '"' + (id === selected ? ' selected' : '') + '>' + esc(voiceName(id)) + (crown || '') + '</option>';
    const own = voices.filter(v => v.startsWith(lang + '_'));
    if (own.length) return own.map(opt).join('');
    return ['kk', 'ru'].map(l => {
        const list = voices.filter(v => v.startsWith(l + '_'));
        return list.length ? '<optgroup label="' + esc(t(l === 'kk' ? 'voKk' : 'voRu')) + '">' + list.map(opt).join('') + '</optgroup>' : '';
    }).join('');
}
// Образец голоса: одна и та же короткая фраза, чтобы сравнить голоса.
let voiceAudio = null;
function playVoice(id) {
    if (!id) return;
    if (voiceAudio) voiceAudio.pause();
    voiceAudio = new Audio('/voices/sample?voice=' + encodeURIComponent(id));
    voiceAudio.play().catch(() => {});
}

// «Вшить в видео» и «Озвучить» в панели субтитров YouTube.
function wireBurn() {
    const box = $('subs-box');
    if (!box || !FFMPEG || !box.tracks) return;
    const crown = isPremium() ? '' : ' 👑';
    const voices = (PLAN && PLAN.dub) || [];
    box.querySelector('.options').insertAdjacentHTML('beforeend', '<label class="sub-burn"><input type="checkbox" id="sub-burn"> 🔥 ' +
        esc(t('subBurn')) + crown + '</label>' +
        (voices.length ? '<label class="sub-burn">🗣 <select id="sub-dub"></select></label>' +
            '<button type="button" class="btn btn-plain vo-listen" id="sub-listen" hidden title="' + esc(t('voListen')) + '">▶ ' + esc(t('voListen')) + '</button>' : ''));
    const dubSel = $('sub-dub');
    // Голоса под язык субтитров: перевод на казахский — казахские голоса, на русский — русские.
    const fillDub = keep => {
        if (!dubSel) return;
        dubSel.innerHTML = '<option value="">' + esc(t('dubNone')) + '</option>' + voiceOptions(voices, subsLang(box.tracks), keep, crown);
        if (keep && dubSel.value !== keep) dubSel.value = '';
        $('sub-listen').hidden = !dubSel.value;
    };
    fillDub('');
    if (burn && box.tracks[burn.idx] && box.tracks[burn.idx].url === burn.url) {
        $('sub-track').value = String(burn.idx);
        $('sub-track').onchange && $('sub-track').onchange();
        $('sub-tl').value = burn.tlang || '';
        $('sub-burn').checked = !!burn.burn;
        fillDub(burn.dub || '');
    } else {
        burn = null;
    }
    const update = () => {
        const wantDub = dubSel && dubSel.value;
        if (($('sub-burn').checked || wantDub) && !isPremium()) {
            $('sub-burn').checked = false;
            if (dubSel) dubSel.value = '';
            $('sub-msg').textContent = t('fxPremium');
            return;
        }
        let dub = null;
        if (wantDub) {
            dub = dubSel.value;
            if (!dub.startsWith(subsLang(box.tracks) + '_')) {
                dub = null;
                dubSel.value = '';
                $('sub-msg').textContent = t('dubLang');
            }
        }
        const idx = Number($('sub-track').value);
        const on = $('sub-burn').checked || dub;
        burn = on ? { idx, url: box.tracks[idx].url, tlang: $('sub-tl').value, burn: $('sub-burn').checked, dub } : null;
        drawFx();
        redrawResult();
        if (burn && $('sub-msg')) $('sub-msg').textContent = t(dub ? 'dubOn' : 'subBurnOn');
    };
    ['sub-burn', 'sub-dub', 'sub-track', 'sub-tl'].forEach(id => $(id) && $(id).addEventListener('change', () => {
        if (id === 'sub-track' || id === 'sub-tl') fillDub(dubSel && dubSel.value);
        if (id === 'sub-burn' || id === 'sub-dub' || burn) update();
        if (dubSel) $('sub-listen').hidden = !dubSel.value;
    }));
    if (dubSel) $('sub-listen').addEventListener('click', () => playVoice(dubSel.value));
}

// ---------- оферта: без согласия скачать нельзя ----------
function offerAccepted() { return localStorage.getItem('aiyru.offer') === OFFER_VERSION; }
let pendingSubmit = false;
function updateOffer() {
    // Отдельной кнопки нет: строка «Нажимая кнопку, вы принимаете условия» под кнопкой.
    // При первом нажатии всё равно откроется текст оферты с галочкой.
    $('offer-note').hidden = offerAccepted();
}
function openOffer(thenSubmit) {
    pendingSubmit = thenSubmit;
    $('offer-chk').checked = offerAccepted();
    $('offer-accept').disabled = !$('offer-chk').checked;
    $('offer-modal').hidden = false;
    $('offer-body').scrollTop = 0;
}
function closeOffer() { $('offer-modal').hidden = true; pendingSubmit = false; }
$('offer-btn').addEventListener('click', () => openOffer(false));
$('offer-chk').addEventListener('change', () => { $('offer-accept').disabled = !$('offer-chk').checked; });
$('offer-close').addEventListener('click', closeOffer);
$('offer-modal').addEventListener('click', e => { if (e.target === $('offer-modal')) closeOffer(); });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !$('offer-modal').hidden) closeOffer(); });
$('offer-accept').addEventListener('click', () => {
    if (!$('offer-chk').checked) return;
    localStorage.setItem('aiyru.offer', OFFER_VERSION);
    const go = pendingSubmit;
    closeOffer();
    updateOffer();
    drawDocs();
    if (go && ($('url').value.trim() || localFile)) form.requestSubmit();
});

// ---------- скачивание ----------
const form = $('form');
const btn = $('go');
const result = $('result');
let lastRender = null;
let lastLink = '';
// Своё видео: { id, link: 'file:<id>', name, duration, video, audio }. Файл лежит на сервере
// и дальше работает как ссылка — обрезка, эффекты, текст из видео, монтаж.
let localFile = null;

function show(cls, html) {
    result.innerHTML = '<div class="msg ' + cls + '">' + html + '</div>';
}

function button(href, filename, label) {
    return '<a class="dl" href="' + esc(href) + '" download="' + esc(filename) + '">' + esc(label) + '</a>';
}

function tunnelLink(url, filename, label) {
    return button(tunnelSrc(url, filename), filename, label);
}

// Кнопка, которая запускает скачивание и склейку на сервере и показывает прогресс.
const jobs = [];
function jobButton(job, filename, label) {
    const edit = currentEdit();
    if (edit) {
        job.edit = edit;
        filename = editedName(filename, edit);
        // В mp3 или m4a остаётся только звук.
        if (edit.format && edit.format !== 'compress') label = t('dlAudio');
    }
    let fx = currentFx();
    const toAudio = (job.audio && !job.video) || (edit && edit.format && edit.format !== 'compress');
    if (fx && toAudio && fx.kind !== 'transcript') fx = null;
    if (fx) {
        job.effect = fx;
        filename = fxName(filename, fx);
        label = fxLabel(fx);
    }
    job.filename = filename;
    jobs.push(job);
    return '<button type="button" class="dl job" data-job="' + (jobs.length - 1) + '">' + esc(label) + '</button>' +
        '<div class="progress" hidden><div class="bar-p"><div></div></div><p class="meta"></p></div>';
}

function mb(n) { return (n / 1048576).toFixed(n < 10485760 ? 1 : 0) + ' ' + t('mb'); }

async function runJob(jb) {
    const box = jb.nextElementSibling;
    const bar = box.querySelector('.bar-p > div');
    const text = box.querySelector('p');
    jb.disabled = true;
    box.hidden = false;
    text.textContent = t('pStart');
    let id;
    try {
        const res = await fetch('/merge/start', {
            method: 'POST',
            headers: planHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify(jobs[jb.dataset.job]),
        });
        const raw = await res.text();
        let data;
        try { data = JSON.parse(raw); } catch (_) {
            console.error('merge/start:', res.status, raw);
            throw new Error(t('pServerErr', res.status));
        }
        if (!data.id) throw new Error(srv(data.error) || t('pCantStart'));
        id = data.id;
    } catch (err) {
        text.textContent = err.message || t('serverDown');
        jb.disabled = false;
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
                text.textContent = t('pOf', mb(st.done), mb(st.total), pct);
            } else {
                bar.style.width = '100%';
                bar.classList.add('busy');
                text.textContent = t('pBusy', mb(st.done), secs);
            }
        } else if (st.stage === 'merging') {
            bar.style.width = '100%';
            text.textContent = t('pMerge');
        } else if (st.stage === 'converting') {
            bar.style.width = '100%';
            bar.classList.add('busy');
            text.textContent = t(jobs[jb.dataset.job].effect ? 'pFx' : 'pConvert', fmtClock(st.converted || 0));
        } else if (st.stage === 'ready') {
            bar.style.width = '100%';
            bar.classList.remove('busy');
            await takeFile(id, jobs[jb.dataset.job].filename, st, bar, text);
            jb.disabled = false;
            return;
        } else {
            bar.classList.remove('busy');
            box.classList.add('failed');
            text.textContent = srv(st.error) || t('pFail');
            jb.disabled = false;
            return;
        }
    }
}

// Готовый файл забирается с сервера один раз (там он сразу удаляется):
// браузер держит его у себя, сохраняет в загрузки и открывает в плеере.
// Слишком большой файл не держим в памяти: он просто скачивается, как раньше.
const BLOB_MAX = 1536 * 1048576;
// Текст из видео: SRT → обычный текст без времени, повторы подряд убраны.
function srtToText(srt) {
    const out = [];
    srt.replace(/\r/g, '').split(/\n\s*\n/).forEach(block => {
        block.split('\n').filter(l => l.trim() && !/^\d+$/.test(l.trim()) && !/-->/.test(l)).forEach(l => {
            if (out[out.length - 1] !== l.trim()) out.push(l.trim());
        });
    });
    return out.join('\n');
}
function saveText(body, name, type) {
    const u = URL.createObjectURL(new Blob([body], { type }));
    saveBlob(u, name);
    setTimeout(() => URL.revokeObjectURL(u), 60000);
}
async function showTranscript(id, filename, text) {
    const res = await fetch('/merge/file?id=' + id);
    if (!res.ok) throw new Error(t('pFail'));
    const srt = await res.text();
    const plain = srtToText(srt);
    const base = filename.replace(/\.[^.]+$/, '');
    text.innerHTML = '<div class="tx-box"><b>📝 ' + esc(t('txTitle')) + '</b><div class="tx-text">' + esc(plain) + '</div>' +
        '<div class="options"><button type="button" class="btn btn-plain" data-tx="txt">⬇ ' + esc(t('txTxt')) + '</button>' +
        '<button type="button" class="btn btn-plain" data-tx="srt">⬇ SRT</button>' +
        '<button type="button" class="btn btn-plain" data-tx="copy">' + esc(t('aiCopy')) + '</button>' +
        (PLAN && PLAN.ai ? '<button type="button" class="btn btn-plain" data-tx="ai">✨ ' + esc(t('aiBtn')) + '</button>' : '') +
        '</div><p class="meta tx-msg">' + esc(t('txNote')) + '</p><div class="msg info tx-ai" hidden></div></div>';
    const box = text.querySelector('.tx-box');
    const msg = box.querySelector('.tx-msg');
    box.addEventListener('click', async e => {
        const b = e.target.closest('button[data-tx]');
        if (!b) return;
        const what = b.dataset.tx;
        if (what === 'txt') saveText(plain + '\n', base + '.txt', 'text/plain;charset=utf-8');
        else if (what === 'srt') saveText(srt, base + '.srt', 'application/x-subrip;charset=utf-8');
        else if (what === 'copy') { navigator.clipboard && navigator.clipboard.writeText(plain); b.textContent = '✓'; }
        else if (what === 'ai') {
            b.disabled = true;
            msg.textContent = t('aiWait');
            try {
                const r = await fetch('/summary', {
                    method: 'POST',
                    headers: planHeaders({ 'Content-Type': 'application/json' }),
                    body: JSON.stringify({ text: plain, lang: LANG, title: base }),
                });
                let d = {};
                try { d = await r.json(); } catch (_) {}
                if (!r.ok || !d.summary) throw new Error(srv(d.error) || t('pFail'));
                const out = box.querySelector('.tx-ai');
                out.innerHTML = '<b>✨ ' + esc(t('aiTitle')) + '</b><div style="white-space:pre-line;margin-top:6px">' + esc(d.summary) + '</div>';
                out.hidden = false;
                msg.textContent = t('aiNote');
            } catch (err) { msg.textContent = err.message; }
            b.disabled = false;
        }
    });
}

// src — откуда забрать файл (по умолчанию готовое задание /merge).
async function takeFile(id, filename, st, bar, text, src) {
    src = src || '/merge/file?id=' + id;
    if (/\.srt$/i.test(filename)) {
        try { await showTranscript(id, filename, text); } catch (err) { text.textContent = err.message || t('pFail'); }
        return;
    }
    const kind = st.audio ? 'audio' : /\.(gif|webp)$/i.test(filename) ? 'photo' : 'video';
    if (!window.ReadableStream || (st.size && st.size > BLOB_MAX)) {
        text.textContent = t('pDone');
        window.location.href = src;
        if (st.size > BLOB_MAX) playerNote(filename, t('playerBig'));
        return;
    }
    try {
        const res = await fetch(src);
        if (!res.ok || !res.body) throw new Error(t('pFail'));
        const total = Number(res.headers.get('Content-Length')) || st.size || 0;
        const reader = res.body.getReader();
        const parts = [];
        let got = 0;
        while (true) {
            const { done, value } = await reader.read();
            if (done) break;
            parts.push(value);
            got += value.length;
            if (total > 0) {
                const pct = Math.min(100, Math.round(got * 100 / total));
                bar.style.width = pct + '%';
                text.textContent = t('pTake', mb(got), mb(total), pct);
            }
        }
        const blob = new Blob(parts, { type: res.headers.get('Content-Type') || (kind === 'audio' ? 'audio/mp4' : 'video/mp4') });
        const url = URL.createObjectURL(blob);
        saveBlob(url, filename);
        text.innerHTML = esc(t('pDone')) + ' ' + button(url, filename, t('saveAgain'));
        const item = { name: filename, kind, blob, link: lastLink };
        Player.open([item], 0, false);
        if (Lib.keep()) {
            Lib.addFile(blob, filename, kind, lastLink).then(id => { item.id = id; Player.draw(); }).catch(() => {});
        }
    } catch (err) {
        text.textContent = err.message || t('pFail');
    }
}

function saveBlob(url, filename) {
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
}

// ---------- плеер внизу страницы (сам плеер — в library.js) ----------
function mediaKind(filename, mode) {
    if (isPhoto(filename)) return 'photo';
    if (mode === 'audio' || /\.(m4a|mp3|opus|ogg|oga|wav|aac|flac)$/i.test(filename)) return 'audio';
    return 'video';
}
function closePlayer() { Player.close(); }
// src — адрес файла /tunnel: плеер начнёт его качать только по нажатию ▶.
function openPlayer(src, filename, kind) {
    Player.open([{ name: filename, kind, src, link: lastLink }], 0, false);
}
function playerNote(filename, note) {
    Player.open([{ name: filename, kind: 'none', note }], 0, false);
}

function tunnelSrc(url, filename) {
    return '/tunnel?url=' + encodeURIComponent(url) + '&filename=' + encodeURIComponent(filename);
}
function playButton(url, filename, kind) {
    return '<button type="button" class="dl play" data-src="' + esc(tunnelSrc(url, filename)) + '" data-name="' + esc(filename) +
        '" data-kind="' + kind + '">▶ ' + esc(t(kind === 'photo' ? 'show' : 'play')) + '</button>';
}

function audioName(filename) {
    return filename.replace(/\.[^.]+$/, '') + '.m4a';
}

function isPhoto(filename) {
    return /\.(jpe?g|png|webp|heic|gif)$/i.test(filename);
}

// fresh = false, когда результат просто перерисован на другом языке: плеер не трогаем.
function render(data, mode, fresh = true) {
    if (data && data.status === 'playlist') { renderPlaylist(data, mode); return; }
    renderResult(data, mode, fresh);
    if (data && data.subtitles && data.status !== 'error') { subsPanel(data); wireBurn(); }
    // Видео можно отправить в монтаж: склеить с кусками других видео.
    if (data && data.status !== 'error' && data.status !== 'playlist' && lastLink && !isPhoto(data.filename || (data.output && data.output.filename) || '') &&
        mode !== 'audio' && !data.audioOnly && typeof Montage !== 'undefined') {
        const btn = Montage.offerButton(lastLink, data.output && data.output.metadata && data.output.metadata.title);
        if (btn) result.insertAdjacentHTML('beforeend', '<div class="row lib-actions">' + btn + '</div>');
    }
    // Видео из плейлиста: можно скачать весь плейлист (Премиум).
    if (data && data.inPlaylist && data.status !== 'error') {
        result.insertAdjacentHTML('beforeend', '<div class="row lib-actions"><button type="button" class="btn btn-plain" id="bt-open">📃 ' +
            esc(t('btWhole')) + (isPremium() ? '' : ' 👑') + '</button></div>');
        $('bt-open').onclick = () => loadPlaylist(lastLink, mode);
    }
    // На бесплатном тарифе качество выше 1080p снижено: говорим об этом.
    if (data && data.limited && data.status !== 'error') {
        result.insertAdjacentHTML('beforeend', '<p class="meta">👑 ' + esc(t('limitedQ', data.limited.quality)) +
            ' <a href="/premium" data-nav="premium">' + esc(t('navPremium')) + '</a></p>');
    }
}
function renderResult(data, mode, fresh) {
    lastRender = { data, mode };
    jobs.length = 0;
    if (!data || data.status === 'error') {
        const code = data && data.error && data.error.code;
        show('error', esc(t('err')[code] || I18N.ru.err[code] || (t('errPrefix') + (code || t('errUnknown')))));
        return;
    }

    if (data.status === 'local') { renderLocal(data, mode, fresh); return; }
    if (data.audioOnly) mode = 'audio';

    // В посте несколько файлов: по кнопке на каждый.
    if (data.status === 'picker' && Array.isArray(data.picker)) {
        const kinds = t('kind');
        const buttons = data.picker.map((item, i) => {
            const name = item.filename || ('file_' + (i + 1));
            const kind = item.type === 'photo' ? 'photo' : mediaKind(name, item.type);
            return '<div>' + tunnelLink(item.url, name, (kinds[item.type] || kinds.file) + ' ' + (i + 1)) +
                playButton(item.url, name, kind) + '</div>';
        }).join('');
        show('ok', esc(t('picker')) + '<br>' + buttons);
        return;
    }
    const filename = data.filename || (data.output && data.output.filename) || 'file';
    let urls = data.url !== undefined ? data.url : data.tunnel;
    if (!Array.isArray(urls)) urls = [urls];
    urls = urls.filter(Boolean);
    if (urls.length === 0) {
        show('error', esc(t('noFiles')));
        return;
    }

    // YouTube отдаёт видео только плейлистом HLS: собрать его может только ffmpeg.
    if (data.hls) {
        const name = mode === 'audio' ? audioName(filename) : filename;
        const label = t(mode === 'audio' ? 'dlAudio' : (mode === 'mute' ? 'dlMute' : 'dlVideoAudio'));
        if (FFMPEG) {
            show('ok', esc(t('readyLong')) + '<br>' +
                jobButton({ hls: urls[0], mode: mode === 'auto' ? 'video' : mode }, name, label));
        } else {
            show('info', esc(t('needFfmpeg')) + ' ' + t('noFfmpeg'));
        }
        return;
    }

    // Картинка и звук пришли отдельно.
    if (urls.length >= 2) {
        if (FFMPEG) {
            show('ok', esc(t('readyLong')) + '<br>' +
                jobButton({ video: urls[0], audio: urls[1] }, filename, t('dlVideoAudio')));
        } else if (data.progressive) {
            show('info', esc(t('progressive')) + '<br>' +
                tunnelLink(data.progressive.url, data.progressive.filename, t('dlVideoAudio')) +
                '<p class="meta">' + t('noFfmpeg') + '</p>');
            if (fresh) openPlayer(tunnelSrc(data.progressive.url, data.progressive.filename), data.progressive.filename, 'video');
        } else {
            show('info', t('noFfmpeg'));
        }
        return;
    }

    const ready = esc(t('ready')) + '<br>';
    // Выбрана обрезка или конвертация: файл идёт через сервер и ffmpeg.
    if (FFMPEG && (currentEdit() || currentFx()) && !isPhoto(filename)) {
        const audio = mode === 'audio' || /\.mp3$/i.test(filename);
        const name = audio && !/\.mp3$/i.test(filename) ? audioName(filename) : filename;
        show('ok', ready + jobButton(audio ? { audio: urls[0] } : { video: urls[0], whole: mode !== 'mute' }, name,
            t(audio ? 'dlAudio' : mode === 'mute' ? 'dlMute' : 'dlVideo')));
        return;
    }
    // Файл идёт напрямую через /tunnel: его можно сразу открыть в плеере.
    const direct = (name, kind) => { if (!fresh) return; openPlayer(tunnelSrc(urls[0], name), name, kind); };
    if (isPhoto(filename)) {
        show('ok', ready + tunnelLink(urls[0], filename, t('dlPhoto')));
        direct(filename, 'photo');
    } else if (/\.mp3$/i.test(filename)) {
        // Сервис отдал сразу музыку (mp3): склеивать нечего.
        show('ok', ready + tunnelLink(urls[0], filename, t('dlAudio')));
        direct(filename, 'audio');
    } else if (mode === 'audio') {
        const name = audioName(filename);
        show('ok', ready + (FFMPEG ? jobButton({ audio: urls[0] }, name, t('dlAudio')) : tunnelLink(urls[0], name, t('dlAudio'))));
        if (!FFMPEG) direct(name, 'audio');
    } else if (mode === 'mute') {
        show('ok', ready + (FFMPEG ? jobButton({ video: urls[0] }, filename, t('dlMute')) : tunnelLink(urls[0], filename, t('dlMute'))));
        if (!FFMPEG) direct(filename, 'video');
    } else {
        show('ok', ready + tunnelLink(urls[0], filename, t('dlVideo')));
        direct(filename, 'video');
    }
}

result.addEventListener('click', (e) => {
    const jb = e.target.closest('button.job');
    if (jb && !jb.disabled) runJob(jb);
    const pb = e.target.closest('button.play');
    if (pb) openPlayer(pb.dataset.src, pb.dataset.name, pb.dataset.kind);
});

// Крестик в поле ссылки: виден, когда там что-то есть, и очищает поле.
const urlInput = $('url');
const urlClear = $('url-clear');
// Сайт по адресу ссылки: чтобы сразу показать «Ссылка на YouTube».
const HOSTS = [[/(^|\.)(youtube\.com|youtu\.be)$/, 'youtube'], [/(^|\.)tiktok\.com$/, 'tiktok'], [/(^|\.)instagram\.com$/, 'instagram'],
    [/(^|\.)(vk\.com|vk\.ru|vkvideo\.ru)$/, 'vk'], [/(^|\.)(facebook\.com|fb\.watch)$/, 'facebook'], [/(^|\.)(twitter\.com|x\.com)$/, 'twitter'],
    [/(^|\.)(reddit\.com|redd\.it)$/, 'reddit'], [/(^|\.)soundcloud\.com$/, 'soundcloud'], [/(^|\.)twitch\.tv$/, 'twitch'], [/(^|\.)vimeo\.com$/, 'vimeo'],
    [/(^|\.)rutube\.ru$/, 'rutube'], [/(^|\.)(pinterest\.[a-z.]+|pin\.it)$/, 'pinterest'], [/(^|\.)ok\.ru$/, 'ok'], [/(^|\.)(bilibili\.com|b23\.tv)$/, 'bilibili'],
    [/(^|\.)(dailymotion\.com|dai\.ly)$/, 'dailymotion'], [/(^|\.)snapchat\.com$/, 'snapchat'], [/(^|\.)bsky\.app$/, 'bluesky'], [/(^|\.)tumblr\.com$/, 'tumblr'],
    [/(^|\.)loom\.com$/, 'loom'], [/(^|\.)streamable\.com$/, 'streamable'], [/(^|\.)newgrounds\.com$/, 'newgrounds'], [/(^|\.)threads\.(com|net)$/, 'threads']];
function serviceOf(link) {
    let host;
    try { host = new URL(link).hostname.toLowerCase(); } catch (_) { return null; }
    const hit = HOSTS.find(([re]) => re.test(host));
    if (!hit) return '';
    const li = document.querySelector('ul.services li[data-id="' + hit[1] + '"]');
    return li ? li.firstChild.textContent.trim() : '';
}
// «D:\видео.mp4», «\\сервер\папка», «file:///…»: файл на диске, а не ссылка. Сам браузер его не откроет.
function isDiskPath(text) {
    return /^["']?(?:[a-z]:(?:[\\/]|$)|\\\\|file:\/\/)/i.test(String(text || '').trim());
}
// Первая ссылка из текста: приложения при «Поделиться» часто присылают «Название https://…».
function linkFrom(text) {
    return linksFrom(text)[0] || '';
}
// Все ссылки из текста, без повторов: можно вставить сразу список.
const MULTI_MAX = 50;
// Ссылки, склеенные без пробела («https://youtu.be/…https://threads.com/…»), разделяются;
// из склеенных остаются те, что ведут на известный сайт (обрывок вроде «youtube.co» отпадает).
function linksFrom(text) {
    const out = [];
    for (const word of String(text || '').match(/https?:\/\/[^\s<>"']+/g) || []) {
        let parts = word.match(/https?:\/\/(?:(?!https?:\/\/)[^\s<>"'])+/g) || [];
        parts = parts.map(l => l.replace(/[),.;!?]+$/, ''));
        if (parts.length > 1) {
            const known = parts.filter(l => serviceOf(l));
            parts = known.length ? known : parts.slice(-1);
        }
        out.push(...parts);
    }
    return [...new Set(out)];
}
// Короткое имя ссылки для списка: сайт и путь.
function shortLink(link) {
    try { const u = new URL(link); return u.hostname.replace(/^www\./, '') + u.pathname.replace(/\/$/, '') + (u.search.length < 30 ? u.search : ''); } catch (_) { return link; }
}
function drawGo() {
    const mode = form.querySelector('input[name=mode]:checked').value;
    const n = linksFrom(urlInput.value).length;
    if (localFile && !urlInput.value.trim()) { $('go-text').textContent = t(localFile.video ? 'upGo' : 'upGoAudio'); return; }
    $('go-text').textContent = n > 1 ? t('goMany', Math.min(n, MULTI_MAX)) :
        urlInput.value.trim() ? t(mode === 'audio' ? 'goAudio' : mode === 'mute' ? 'goMute' : 'goVideo') : t('download');
}
// Пока ссылки нет, видно только поле и кнопку; настройки появляются после вставки.
function syncUrl() {
    const v = urlInput.value.trim();
    // Свой файл загружен, а ссылки нет: работаем с файлом.
    const own = !!localFile && v === '';
    const disk = isDiskPath(v);
    urlInput.required = !own;
    urlClear.classList.toggle('on', v !== '' || own);
    $('paste').hidden = v !== '' || !(navigator.clipboard && navigator.clipboard.readText);
    $('opts').hidden = (v === '' && !own) || disk;
    $('try').hidden = v !== '' || own;
    $('up-row').hidden = v !== '' && !disk;
    $('up-hint').textContent = t('upHint', Math.round(uploadMax() / 1048576));
    $('go').classList.toggle('off', v === '' && !own);
    if (disk) {
        $('found').className = 'found warn';
        $('found').textContent = t('upPath');
        if (!btn.disabled) drawGo();
        return;
    }
    const many = linksFrom(v).length;
    const svc = v && many < 2 ? serviceOf(linkFrom(v) || v) : null;
    $('found').className = 'found' + (svc === '' ? ' warn' : '');
    if (own) {
        $('found').className = 'found';
        $('found').textContent = '📁 ' + t('upFound', localFile.name + (localFile.duration ? ' · ' + fmtClock(localFile.duration) : ''));
        if (!btn.disabled) drawGo();
        return;
    }
    $('found').textContent = many > 1 ? '✓ ' + t('foundMany', many) + (many > MULTI_MAX ? ' ' + t('multiMax', MULTI_MAX) : '') :
        svc ? '✓ ' + t('foundSvc', svc) : svc === '' ? t('foundOther') : '';
    if (!btn.disabled) drawGo();
}
const syncClear = syncUrl;
urlInput.addEventListener('input', syncUrl);

// ---------- своё видео с телефона или компьютера ----------
function uploadMax() { return (PLAN && PLAN.uploadMax) || 1024 * 1048576; }
function uploadFile(file) {
    if (!file) return;
    if (file.size > uploadMax()) { show('error', esc(t('upTooBig', Math.round(uploadMax() / 1048576)))); return; }
    localFile = null;
    urlInput.value = '';
    lastRender = null;
    closePlayer();
    syncUrl();
    show('info', esc(t('upProgress', 0)) + '<div class="progress"><div class="bar-p"><div id="up-bar"></div></div></div>');
    if (matchMedia('(max-width: 860px)').matches) result.scrollIntoView({ behavior: 'smooth', block: 'start' });
    btn.disabled = true;
    const xhr = new XMLHttpRequest();
    xhr.open('POST', '/files/upload?name=' + encodeURIComponent(file.name));
    const code = premiumCode();
    if (code) xhr.setRequestHeader('X-Aiyru-Code', code);
    xhr.upload.onprogress = e => {
        if (!e.lengthComputable) return;
        const pct = Math.round(e.loaded * 100 / e.total);
        const msg = result.querySelector('.msg');
        if (msg && msg.firstChild) msg.firstChild.textContent = pct >= 100 ? t('upProbe') : t('upProgress', pct);
        if ($('up-bar')) $('up-bar').style.width = pct + '%';
    };
    const done = () => { btn.disabled = false; syncUrl(); };
    xhr.onload = () => {
        let d = {};
        try { d = JSON.parse(xhr.responseText); } catch (_) {}
        if (!d.id) { show('error', esc(srv(d.error) || t('upFail'))); done(); return; }
        localFile = { id: d.id, link: d.link, name: d.name || file.name, duration: d.duration, video: !!d.video, audio: !!d.audio };
        done();
        form.requestSubmit();
    };
    xhr.onerror = () => { show('error', esc(t('upFail'))); done(); };
    xhr.send(file);
}
$('file-in').addEventListener('change', e => { uploadFile(e.target.files[0]); e.target.value = ''; });
// Файл можно просто перетащить на карточку с полем.
(function dragDrop() {
    const card = form.closest('.form-card') || form;
    let depth = 0;
    const hasFile = e => e.dataTransfer && [...e.dataTransfer.types].includes('Files');
    card.addEventListener('dragenter', e => { if (!hasFile(e)) return; e.preventDefault(); depth++; card.classList.add('drag'); });
    card.addEventListener('dragover', e => { if (hasFile(e)) e.preventDefault(); });
    card.addEventListener('dragleave', () => { if (--depth <= 0) { depth = 0; card.classList.remove('drag'); } });
    card.addEventListener('drop', e => {
        if (!hasFile(e)) return;
        e.preventDefault();
        depth = 0;
        card.classList.remove('drag');
        uploadFile(e.dataTransfer.files[0]);
    });
})();
// Результат для своего файла: что сделать — выбирают в «Обрезать» и «Сделать из видео».
function renderLocal(data, mode, fresh) {
    const link = data.link, name = data.name;
    const kind = data.video ? 'video' : 'audio';
    if (!data.video) mode = 'audio';
    const base = name.replace(/\.[^.]+$/, '');
    if (!FFMPEG) { show('info', esc(t('needFfmpeg')) + ' ' + t('noFfmpeg')); return; }
    const go = esc(t('upReadyGo')) + '<br>';
    if (currentEdit() || currentFx()) {
        const audio = mode === 'audio';
        show('ok', go + jobButton(audio ? { audio: link } : { video: link, whole: mode !== 'mute' }, audio ? base + '.m4a' : base + '.mp4',
            t(audio ? 'dlAudio' : mode === 'mute' ? 'dlMute' : 'dlVideo')));
    } else if (mode === 'audio' && data.video) {
        show('ok', go + jobButton({ audio: link }, base + '.m4a', t('dlAudio')));
    } else if (mode === 'mute' && data.video) {
        show('ok', go + jobButton({ video: link }, base + '.mp4', t('dlMute')));
    } else {
        show('ok', esc(t('upReady')));
    }
    if (fresh) openPlayer('/files/media?id=' + encodeURIComponent(data.id), name, kind);
}
form.querySelectorAll('input[name=mode]').forEach(r => r.addEventListener('change', () => { if (!btn.disabled) drawGo(); }));
$('paste').addEventListener('click', async () => {
    try {
        const text = await navigator.clipboard.readText();
        const many = linksFrom(text);
        const link = many.length > 1 ? many.join(' ') : linkFrom(text) || text.trim();
        if (!link) { show('info', esc(t('pasteEmpty'))); return; }
        urlInput.value = link;
        syncUrl();
        autoStart();
    } catch (_) {
        // Браузер не дал прочитать буфер: пусть человек вставит сам.
        urlInput.focus();
        show('info', esc(t('pasteManual')));
    }
});
// Вставили ссылку — сразу ищем видео: на шаг меньше. В первый раз сначала откроются условия.
function autoStart() {
    if (btn.disabled || !linksFrom(urlInput.value).length) return;
    form.requestSubmit();
}
// Вставили новую ссылку в поле, где уже есть ссылка: заменяем старую, а не склеиваем
// их в одну строку. Если в конце поля пробел или перенос — значит, собирают список.
urlInput.addEventListener('paste', e => {
    const text = e.clipboardData && e.clipboardData.getData('text');
    const cur = urlInput.value;
    const all = urlInput.selectionStart === 0 && urlInput.selectionEnd === cur.length;
    if (!text || !linksFrom(text).length || all || !cur.trim() || /\s$/.test(cur) || !linksFrom(cur).length) return;
    e.preventDefault();
    urlInput.value = text.trim();
});
urlInput.addEventListener('paste', () => setTimeout(() => { syncUrl(); autoStart(); }, 0));
// Режим и качество запоминаются: в следующий раз не надо выбирать снова.
(function rememberChoice() {
    const mode = localStorage.getItem('aiyru.mode');
    const r = mode && form.querySelector('input[name=mode][value="' + mode + '"]');
    if (r) r.checked = true;
    const q = localStorage.getItem('aiyru.quality');
    if (q && $('quality').querySelector('option[value="' + q + '"]')) $('quality').value = q;
    form.querySelectorAll('input[name=mode]').forEach(x => x.addEventListener('change', () => localStorage.setItem('aiyru.mode', x.value)));
    $('quality').addEventListener('change', () => localStorage.setItem('aiyru.quality', $('quality').value));
})();
// Пример для пробы: «Большой кролик» студии Blender, распространяется свободно (CC BY).
$('try-btn').addEventListener('click', () => {
    urlInput.value = 'https://www.youtube.com/watch?v=aqz-KE-bpKQ';
    syncUrl();
    $('go').focus();
});
// «Поделиться → Aiyru» на Android: ссылка приходит в адресе (?url= или внутри ?text=).
(function sharedLink() {
    const q = new URLSearchParams(location.search);
    const link = q.get('url') || linkFrom(q.get('text')) || linkFrom(q.get('title'));
    if (!link) return;
    urlInput.value = link;
    q.delete('url'); q.delete('text'); q.delete('title');
    history.replaceState(null, '', location.pathname + (q.toString() ? '?' + q : '') + location.hash);
    // «Поделиться → Aiyru»: сразу ищем видео, когда страница готова.
    setTimeout(() => { syncUrl(); autoStart(); }, 300);
})();
urlClear.addEventListener('click', () => {
    if (!urlInput.value.trim() && localFile) {
        localFile = null;
        lastRender = null;
        result.innerHTML = '';
        closePlayer();
    }
    urlInput.value = '';
    syncClear();
    urlInput.focus();
});
syncClear();

form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (!offerAccepted()) { openOffer(true); return; }
    let url = $('url').value.trim();
    // Свой загруженный файл: на сервер ничего искать не надо.
    if (!url && localFile) {
        lastLink = localFile.link;
        closePlayer();
        render({ status: 'local', ...localFile, audioOnly: !localFile.video, output: { metadata: { title: localFile.name } } },
            form.querySelector('input[name=mode]:checked').value);
        if (matchMedia('(max-width: 860px)').matches) result.scrollIntoView({ behavior: 'smooth', block: 'start' });
        return;
    }
    if (!url) { lastRender = null; show('error', esc(t('err')['error.api.link.missing'])); return; }
    // Введён путь на диске: сразу открываем выбор файла.
    if (isDiskPath(url)) { $('file-in').click(); return; }
    const mode = form.querySelector('input[name=mode]:checked').value;
    // Несколько ссылок: список с галочками, скачивание по очереди.
    const many = linksFrom(url);
    if (many.length > 1) {
        lastRender = null;
        closePlayer();
        renderPlaylist({ title: t('multiTitle'), items: many.slice(0, MULTI_MAX).map(l => ({ title: shortLink(l), link: l })), truncated: many.length > MULTI_MAX }, mode);
        return;
    }
    // «Название https://…» из «Поделиться»: берём саму ссылку.
    url = linkFrom(url) || url;
    btn.disabled = true;
    $('go-text').textContent = t('searching');
    lastRender = null;
    closePlayer();
    show('info', esc(t('getting')));
    try {
        const res = await fetch('/', {
            method: 'POST',
            headers: planHeaders({ 'Content-Type': 'application/json', 'Accept': 'application/json' }),
            body: JSON.stringify({
                url: url,
                downloadMode: mode,
                videoQuality: $('quality').value,
            }),
        });
        let data = null;
        try { data = await res.json(); } catch (_) {}
        lastLink = url;
        render(data, mode);
        // На телефоне результат ниже поля: показываем его, чтобы не искать.
        if (matchMedia('(max-width: 860px)').matches) result.scrollIntoView({ behavior: 'smooth', block: 'start' });
        if (data && data.status && data.status !== 'error') {
            Lib.addHistory({ link: url, name: data.filename || (data.output && data.output.filename) || data.title || '' });
        }
    } catch (err) {
        show('error', esc(t(navigator.onLine === false ? 'offline' : 'serverDown')));
    } finally {
        btn.disabled = false;
        drawGo();
        if (PLAN && !PLAN.premium) refreshPlan();
    }
});

// ---------- установка как приложение (PWA) ----------
// Значок «Поделиться» из Safari: квадрат со стрелкой вверх.
const SHARE_ICON = '<svg class="share-ic" width="18" height="20" viewBox="0 0 18 20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M6 7H3.5v11h11V7H12M9 12.5V1.5M5.8 4.6L9 1.4l3.2 3.2"/></svg>';
// Chrome, Edge, Samsung Internet и другие на Android и компьютере присылают
// событие beforeinstallprompt — тогда показываем свою кнопку «Установить».
// Safari на iPhone такого события не знает: там кнопка открывает подсказку.
const standalone = matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
const isIos = /iphone|ipad|ipod/i.test(navigator.userAgent) ||
    (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
let installEvent = null;
if ('serviceWorker' in navigator && window.isSecureContext) {
    window.addEventListener('load', () => navigator.serviceWorker.register('/sw.js').catch(() => {}));
}
window.addEventListener('beforeinstallprompt', e => {
    e.preventDefault();
    installEvent = e;
    $('install').hidden = false;
});
window.addEventListener('appinstalled', () => { installEvent = null; $('install').hidden = true; });
if (isIos && !standalone) $('install').hidden = false;
$('install').addEventListener('click', async () => {
    if (installEvent) {
        installEvent.prompt();
        const choice = await installEvent.userChoice.catch(() => null);
        if (choice && choice.outcome === 'accepted') $('install').hidden = true;
        installEvent = null;
        return;
    }
    $('ios-modal').hidden = false;
});
$('ios-close').addEventListener('click', () => { $('ios-modal').hidden = true; });
$('ios-modal').addEventListener('click', e => { if (e.target.id === 'ios-modal') $('ios-modal').hidden = true; });

// ---------- плеер во весь экран ----------
// Порядок: Fullscreen API для всего плеера (с кнопками и очередью); на iPhone — встроенный
// полноэкранный режим видео; иначе (например, Telegram без Fullscreen API) плеер растягивается
// на всё окно средствами страницы, а Telegram дополнительно прячет свою шапку.
function fsActive() { return !!(document.fullscreenElement || document.webkitFullscreenElement || $('player').classList.contains('fs')); }
function setPageFs(on) {
    $('player').classList.toggle('fs', on);
    document.body.classList.toggle('fs-lock', on);
    if (TG && TG.isVersionAtLeast && TG.isVersionAtLeast('8.0')) {
        try { if (on) TG.requestFullscreen(); else if (TG.isFullscreen) TG.exitFullscreen(); } catch (_) { /* старый Telegram */ }
    }
    $('pl-fs').title = t(fsActive() ? 'exitFullscreen' : 'fullscreen');
}
function exitFs() {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    else if (document.webkitFullscreenElement) document.webkitExitFullscreen();
    if ($('player').classList.contains('fs')) setPageFs(false);
}
function toggleFs() {
    if (fsActive()) { exitFs(); return; }
    const p = $('player'), v = $('player-body').querySelector('video');
    if (!TG && document.fullscreenEnabled && p.requestFullscreen) p.requestFullscreen().catch(() => setPageFs(true));
    else if (!TG && document.webkitFullscreenEnabled && p.webkitRequestFullscreen) p.webkitRequestFullscreen();
    else if (!TG && v && v.webkitEnterFullscreen) v.webkitEnterFullscreen();
    else setPageFs(true);
}
$('pl-fs').addEventListener('click', toggleFs);
$('player-body').addEventListener('dblclick', e => { if (e.target.closest('video, img')) { e.preventDefault(); toggleFs(); } });
$('player-close').addEventListener('click', exitFs);
['fullscreenchange', 'webkitfullscreenchange'].forEach(ev => document.addEventListener(ev, () => { $('pl-fs').title = t(fsActive() ? 'exitFullscreen' : 'fullscreen'); }));
document.addEventListener('keydown', e => { if (e.key === 'Escape' && $('player').classList.contains('fs')) setPageFs(false); });

// ---------- старт ----------
// После всех скриптов страницы: плеер и медиатека описаны в library.js.
document.addEventListener('DOMContentLoaded', () => {
    applyLang();
    showView(viewFromPath());
    loadWeather();
    refreshPlan();
});
