const cacheName = 'recall-shell-' + __BUILD_VERSION__
const assets = __PRECACHE_ASSETS__

self.addEventListener('install', event => {
  event.waitUntil(caches.open(cacheName).then(cache => cache.addAll(assets.map(url =>
    new Request(url, { cache: 'reload' }),
  ))))
})

self.addEventListener('activate', event => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) {
      if (name.startsWith('recall-shell-') && name !== cacheName) await caches.delete(name)
    }
    await self.clients.claim()
  })())
})

self.addEventListener('fetch', event => {
  const { request } = event
  const url = new URL(request.url)
  if (request.method !== 'GET' || url.origin !== self.location.origin || url.pathname.startsWith('/api/')) return
  if (request.mode !== 'navigate' && !assets.includes(url.pathname)) return
  event.respondWith((async () => {
    const cache = await caches.open(cacheName)
    if (request.mode === 'navigate') {
      // Keep the shell and its content-hashed assets on the same installed revision.
      return await cache.match('/index.html') ?? fetch(request)
    }
    return await cache.match(url.pathname) ?? fetch(request)
  })())
})
