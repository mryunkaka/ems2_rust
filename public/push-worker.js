self.addEventListener('push', event => {
    let data = {};
    try { data = event.data?.json() ?? {}; } catch { /* Ignore malformed payloads. */ }
    event.waitUntil(self.registration.showNotification(data.title || 'Notifikasi EMS', {
        icon: '/favicon.ico',
        body: data.body || 'Ada notifikasi baru.',
        data: {url: allowedUrl(data.url)},
        ...(Number.isSafeInteger(data.id) && data.id > 0 ? {tag: 'ems-' + data.id} : {}),
    }));
});

function allowedUrl(url) {
    return ['/dashboard', '/dashboard/plastic-surgeries', '/dashboard/medical-records',
        '/dashboard/pharmacy-summary', '/dashboard/leave-requests', '/dashboard/dispatcher',
        '/dashboard/reduction-requests'].includes(url) ? url : '/dashboard';
}

self.addEventListener('notificationclick', event => {
    event.notification.close();
    event.waitUntil((async () => {
        const windows = await self.clients.matchAll({type: 'window', includeUncontrolled: true});
        const target = new URL(allowedUrl(event.notification.data?.url), self.location.origin).href;
        const existing = windows.find(client => client.url === target);
        if (existing) {
            try { await existing.focus(); return; } catch { /* Tab closed after matchAll. */ }
        }
        await self.clients.openWindow(target);
    })());
});
