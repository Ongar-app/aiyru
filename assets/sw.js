// Service worker Aiyru. Хранит только «оболочку» приложения: страницу, шрифты и
// значки, чтобы установленное приложение быстро открывалось. Скачиваемые видео,
// ответы сервера, погода и склейка через ffmpeg сюда НЕ попадают никогда.
const CACHE = 'aiyru-shell-{{BUILD}}';
const SHELL = [
    '/assets/lora-bold.woff2',
    '/assets/commissioner-regular.woff2',
    '/assets/commissioner-medium.woff2',
    '/assets/emblem.svg',
    '/assets/favicon.svg',
    '/assets/icon-192.png',
    '/assets/icon-512.png',
];
const PAGES = ['/', '/offer', '/rightholders', '/premium', '/library', '/montage', '/guide'];

self.addEventListener('install', event => {
    event.waitUntil((async () => {
        const cache = await caches.open(CACHE);
        await cache.addAll(SHELL);
        // Главная страница отдаётся как HTML только по заголовку Accept.
        const res = await fetch(new Request('/', { headers: { Accept: 'text/html' } }));
        if (res.ok) await cache.put('/', res);
        await self.skipWaiting();
    })());
});

self.addEventListener('activate', event => {
    event.waitUntil((async () => {
        for (const key of await caches.keys()) {
            if (key.startsWith('aiyru-shell-') && key !== CACHE) await caches.delete(key);
        }
        await self.clients.claim();
    })());
});

self.addEventListener('fetch', event => {
    const req = event.request;
    if (req.method !== 'GET') return;
    const url = new URL(req.url);
    if (url.origin !== self.location.origin) return;

    // Страница: сначала сеть (там свежая версия и список сервисов), без сети — из кэша.
    if (req.mode === 'navigate' && PAGES.includes(url.pathname)) {
        event.respondWith((async () => {
            try {
                const res = await fetch(req);
                if (res.ok && url.pathname === '/' && !url.search) {
                    const copy = res.clone();
                    caches.open(CACHE).then(c => c.put('/', copy));
                }
                return res;
            } catch (err) {
                const cached = await caches.match('/');
                if (cached) return cached;
                throw err;
            }
        })());
        return;
    }

    // Шрифты и значки: из кэша, а если их там нет — из сети.
    if (url.pathname.startsWith('/assets/')) {
        event.respondWith((async () => {
            const cached = await caches.match(url.pathname);
            if (cached) return cached;
            const res = await fetch(req);
            if (res.ok) {
                const copy = res.clone();
                caches.open(CACHE).then(c => c.put(url.pathname, copy));
            }
            return res;
        })());
    }
    // Всё остальное (/tunnel, /merge, /weather, POST-запросы) идёт напрямую в сеть.
});
