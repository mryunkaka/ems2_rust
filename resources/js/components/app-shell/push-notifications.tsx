import { clearIdentityDrafts } from '@/lib/identity-draft';
import { router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { csrfHeaders } from '@/lib/csrf';

type PushProps = { push_public_key: string | null; current_account?: {id: number} | null };

function supported() {
    return typeof window !== 'undefined' && 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
}

function applicationKey(key: string): Uint8Array<ArrayBuffer> {
    const value = atob((key + '='.repeat((4 - key.length % 4) % 4)).replace(/-/g, '+').replace(/_/g, '/'));
    return Uint8Array.from(value, char => char.charCodeAt(0));
}

function save(subscription: PushSubscription): Promise<boolean> {
    const json = subscription.toJSON();
    return new Promise(resolve => router.post('/notifications/push-subscription', {
        endpoint: subscription.endpoint, p256dh: json.keys?.p256dh, auth: json.keys?.auth,
    }, {preserveState: true, preserveScroll: true, onSuccess: () => resolve(true),
        onError: () => resolve(false), onCancel: () => resolve(false)}));
}

export function PushNotificationSync() {
    const {push_public_key, current_account} = usePage<PushProps>().props;
    useEffect(() => {
        if (!push_public_key || !current_account?.id || !supported() || Notification.permission !== 'granted') return;
        void (async () => {
            try {
                const registration = await navigator.serviceWorker.register('/push-worker.js');
                const subscription = await registration.pushManager.getSubscription();
                if (subscription && !document.documentElement.dataset.signingOut) await save(subscription);
            } catch { /* The settings button can retry registration. */ }
        })();
    }, [push_public_key, current_account?.id]);
    return null;
}

export function PushNotificationSettings() {
    const {push_public_key} = usePage<PushProps>().props;
    const [enabled, setEnabled] = useState(false);
    const [checking, setChecking] = useState(true);
    const [busy, setBusy] = useState(false);
    const [message, setMessage] = useState('');
    useEffect(() => {
        if (!push_public_key || !supported()) return;
        let active = true;
        const read = async () => {
            try {
                const registration = await navigator.serviceWorker.getRegistration('/');
                const subscription = await registration?.pushManager.getSubscription();
                if (active) {
                    setEnabled(!!subscription && Notification.permission === 'granted');
                    setMessage(Notification.permission === 'denied' ? 'Izin diblokir. Izinkan notifikasi di pengaturan situs browser.' : '');
                }
            } catch {
                if (active) setMessage('Status notifikasi belum dapat dibaca.');
            } finally { if (active) setChecking(false); }
        };
        const resume = () => { if (!document.hidden) void read(); };
        void read();
        document.addEventListener('visibilitychange', resume);
        return () => { active = false; document.removeEventListener('visibilitychange', resume); };
    }, [push_public_key]);

    async function toggle() {
        if (!push_public_key || !supported() || checking || busy) return;
        setBusy(true);
        setMessage('');
        try {
            if (!enabled) {
                const permission = await Notification.requestPermission();
                if (permission !== 'granted') { setMessage('Izin notifikasi belum diberikan.'); return; }
                const registration = await navigator.serviceWorker.register('/push-worker.js');
                await navigator.serviceWorker.ready;
                const subscription = await registration.pushManager.getSubscription()
                    ?? await registration.pushManager.subscribe({userVisibleOnly: true, applicationServerKey: applicationKey(push_public_key)});
                if (await save(subscription)) setEnabled(true);
                else setMessage('Gagal menyimpan notifikasi. Coba lagi.');
            } else {
                const registration = await navigator.serviceWorker.getRegistration('/');
                const subscription = await registration?.pushManager.getSubscription();
                if (subscription) {
                    await new Promise<void>((resolve, reject) => router.post('/notifications/push-subscription/remove',
                        {endpoint: subscription.endpoint}, {preserveState: true, preserveScroll: true,
                            onSuccess: () => resolve(), onError: () => reject(new Error()), onCancel: () => reject(new Error())}));
                    if (!await subscription.unsubscribe() && await registration?.pushManager.getSubscription()) {
                        setMessage('Langganan browser belum terlepas. Coba nonaktifkan lagi.');
                        return;
                    }
                }
                setEnabled(false);
            }
        } catch { setMessage('Notifikasi perangkat tidak dapat diubah. Coba lagi.'); }
        finally { setBusy(false); }
    }
    if (!push_public_key || !supported()) return null;
    return <div className="border-border/40 space-y-1 border-b px-4 py-2">
        <Button variant="outline" size="sm" aria-pressed={enabled} disabled={busy || checking} onClick={() => void toggle()}>
            {checking ? 'Memuat status notifikasi…' : busy ? 'Memperbarui…' : enabled ? 'Nonaktifkan notifikasi perangkat' : 'Aktifkan notifikasi perangkat'}
        </Button>
        {message && <p role="status" className="text-muted-foreground text-xs">{message}</p>}
    </div>;
}


export async function clearSignOutLocalState() {
    clearIdentityDrafts();
    try {
        for (const key of Object.keys(sessionStorage)) {
            if (key.startsWith('ems:pharmacy:')) sessionStorage.removeItem(key);
        }
    } catch { /* Storage may be disabled. */ }
    try {
        for (const key of Object.keys(localStorage)) {
            if (key.startsWith('medical-record-draft:') || key.startsWith('medical-services-draft:')) localStorage.removeItem(key);
        }
    } catch { /* Storage may be disabled. */ }
    if (!supported()) return;
    const controller = new AbortController();
    const timeout = window.setTimeout(() => controller.abort(), 2000);
    try {
        await Promise.race([
            removeDeviceSubscription(controller.signal),
            new Promise<void>(resolve => controller.signal.addEventListener('abort', () => resolve(), { once: true })),
        ]);
    } catch {
        // Device cleanup must not block logout.
    } finally {
        window.clearTimeout(timeout);
    }
}

async function removeDeviceSubscription(signal: AbortSignal) {
    const registration = await navigator.serviceWorker.getRegistration('/');
    const subscription = await registration?.pushManager.getSubscription();
    if (!subscription || signal.aborted) return;
    await Promise.allSettled([
        subscription.unsubscribe(),
        fetch('/notifications/push-subscription/remove', {
            method: 'POST', credentials: 'same-origin', keepalive: true, signal,
            headers: { 'Content-Type': 'application/json', Accept: 'application/json', ...csrfHeaders() },
            body: JSON.stringify({ endpoint: subscription.endpoint }),
        }),
    ]);
}
