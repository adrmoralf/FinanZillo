// Deja la app entera en el teléfono para abrirla sin conexión. Solo guarda los
// archivos de la app: los datos y la nube no pasan por aquí.
const VERSION = '/*VERSION*/';
const ARCHIVOS = {/*ARCHIVOS*/};
const CAJA = `fz-${VERSION}`;
const clave = (n) => `/${n}?h=${ARCHIVOS[n]}`;

async function trae(n) {
  // Lo que no ha cambiado se aprovecha de la versión anterior.
  const ya = await caches.match(clave(n));
  if (ya) return ya;
  const r = await fetch(`/${n === 'index.html' ? '' : n}`, { cache: 'reload' });
  if (!r.ok) throw new Error(`${n}: ${r.status}`);
  const h = new Uint8Array(await crypto.subtle.digest('SHA-256', await r.clone().arrayBuffer()));
  if ([...h.slice(0, 6)].map((x) => x.toString(16).padStart(2, '0')).join('') !== ARCHIVOS[n]) throw new Error(`${n}: es de otra versión`);
  return r;
}

self.addEventListener('install', (e) => {
  e.waitUntil((async () => {
    const c = await caches.open(CAJA);
    await Promise.all(Object.keys(ARCHIVOS).map(async (n) => c.put(clave(n), await trae(n))));
  })());
});
self.addEventListener('activate', (e) => {
  e.waitUntil((async () => {
    for (const n of await caches.keys()) if (n.startsWith('fz-') && n !== CAJA) await caches.delete(n);
    await self.clients.claim();
  })());
});
self.addEventListener('message', (e) => { if (e.data === 'ya') self.skipWaiting(); });
self.addEventListener('fetch', (e) => {
  const u = new URL(e.request.url);
  if (e.request.method !== 'GET' || u.origin !== location.origin || u.pathname.startsWith('/api/')) return;
  const n = u.pathname === '/' ? 'index.html' : u.pathname.slice(1);
  if (ARCHIVOS[n]) e.respondWith(caches.open(CAJA).then((c) => c.match(clave(n))).then((r) => r || fetch(e.request)));
});
