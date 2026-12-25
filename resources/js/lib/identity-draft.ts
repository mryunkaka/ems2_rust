const cacheName = 'ems-identity-drafts';
const prefix = 'ems-identity-key:' + (document.cookie.split('; ').includes('ems_hospital=alta') ? 'alta:' : 'roxwood:');
const lifetime = 15 * 60 * 1000;

type DraftKey = { secret: JsonWebKey; url: string; expires: number };
function readKey(scope: string): DraftKey | null {
    return JSON.parse(sessionStorage.getItem(prefix + scope) ?? 'null');
}

export function discardDraft(scope: string) {
    try {
        const key = readKey(scope);
        sessionStorage.removeItem(prefix + scope);
        if (key) void caches.open(cacheName).then(cache => cache.delete(key.url)).catch(() => {});
    } catch { /* Storage is optional. */ }
}

export function clearIdentityDrafts() {
    try {
        for (const key of Object.keys(sessionStorage)) if (key.startsWith(prefix)) sessionStorage.removeItem(key);
        void caches.delete(cacheName).catch(() => {});
    } catch { /* Sign out even if storage is blocked. */ }
}

export async function saveDraft(scope: string, image: File, fields: object, signal: AbortSignal) {
    const cache = await caches.open(cacheName);
    const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, true, ['encrypt', 'decrypt']);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const payload = new Blob([JSON.stringify({ fields, type: image.type }), '\n', image]);
    const encrypted = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, await payload.arrayBuffer());
    const expires = Date.now() + lifetime;
    const url = location.origin + '/.identity-draft/' + expires + '/' + crypto.randomUUID();
    const secret = await crypto.subtle.exportKey('jwk', key);
    if (signal.aborted) return;
    await cache.put(url, new Response(new Blob([iv, encrypted])));
    if (signal.aborted) { await cache.delete(url); return; }
    const previous = readKey(scope);
    try { sessionStorage.setItem(prefix + scope, JSON.stringify({ secret, url, expires })); }
    catch (error) { await cache.delete(url); throw error; }
    if (previous) await cache.delete(previous.url);
    window.setTimeout(() => {
        if (readKey(scope)?.url === url) discardDraft(scope);
    }, lifetime);
}

export async function restoreDraft<T>(scope: string) {
    const cache = await caches.open(cacheName);
    for (const request of await cache.keys()) {
        if (Number(new URL(request.url).pathname.split('/')[2]) <= Date.now()) await cache.delete(request);
    }
    const saved = readKey(scope);
    if (!saved) return;
    if (saved.expires <= Date.now()) { discardDraft(scope); return; }
    const response = await cache.match(saved.url);
    if (!response) return;
    const bytes = new Uint8Array(await response.arrayBuffer());
    const key = await crypto.subtle.importKey('jwk', saved.secret, 'AES-GCM', false, ['decrypt']);
    const plain = new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: bytes.slice(0, 12) }, key, bytes.slice(12)));
    const split = plain.indexOf(10);
    const { fields, type } = JSON.parse(new TextDecoder().decode(plain.slice(0, split)));
    if (readKey(scope)?.url !== saved.url || saved.expires <= Date.now()) return;
    return { fields: fields as T, image: new File([plain.slice(split + 1)], 'identitas.' + type.split('/')[1], { type }) };
}
