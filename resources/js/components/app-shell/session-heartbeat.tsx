import { router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';

export function SessionHeartbeat() {
    const { props } = usePage<{ current_account?: { id: number } | null }>();
    const accountId = props.current_account?.id;
    const [notice, setNotice] = useState<string | null>(null);
    const [warning, setWarning] = useState<{ message: string; deadline: number } | null>(null);
    const [now, setNow] = useState(Date.now);
    const [submitting, setSubmitting] = useState(false);

    useEffect(() => {
        if (!accountId) return;
        let pending = false;
        let disposed = false;
        const controller = new AbortController();

        async function heartbeat() {
            if (document.hidden || pending || disposed || document.documentElement.dataset.signingOut === 'true') return;
            pending = true;
            try {
                const token = document.cookie.split('; ').find(value => value.startsWith('XSRF-TOKEN='))?.split('=').slice(1).join('=');
                const response = await fetch('/dashboard/heartbeat', {
                    method: 'POST',
                    credentials: 'same-origin',
                    headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest',
                        ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}) },
                    signal: controller.signal,
                });
                if (disposed || document.documentElement.dataset.signingOut === 'true') return;
                if (response.status === 401 || response.redirected) {
                    router.visit('/login', { replace: true });
                    return;
                }
                if (!response.ok) return;
                const data = await response.json() as { status: 'online' | 'offline'; message?: string };
                if (data.status === 'offline' && data.message) {
                    setNotice(data.message);
                    window.dispatchEvent(new CustomEvent('ems-pharmacy-offline', { detail: data.message }));
                }
                if (data.status === 'offline') {
                    setWarning(null);
                    return;
                }
                const notification = await fetch('/actions/check_farmasi_notif.php', {
                    credentials: 'same-origin', cache: 'no-store', signal: controller.signal,
                    headers: { Accept: 'application/json' },
                });
                if (!notification.ok || notification.redirected) return;
                const result = await notification.json() as { has_notif: boolean; status?: string; message?: string };
                if (result.status === 'offline' || !result.has_notif || !result.message) {
                    if (!disposed) setWarning(null);
                    return;
                }
                const deadline = await fetch('/actions/get_farmasi_deadline.php', {
                    credentials: 'same-origin', cache: 'no-store', signal: controller.signal,
                    headers: { Accept: 'application/json' },
                });
                if (!deadline.ok || deadline.redirected) return;
                const timing = await deadline.json() as { active: boolean; remaining?: number };
                if (!disposed) {
                    setNow(Date.now());
                    setWarning(timing.active && timing.remaining && timing.remaining > 0
                        ? { message: result.message, deadline: Date.now() + timing.remaining * 1000 }
                        : null);
                }
            } catch {
                // A temporary network failure can be retried on the next interval.
            } finally {
                pending = false;
            }
        }

        void heartbeat();
        const timer = window.setInterval(heartbeat, 15_000);
        document.addEventListener('visibilitychange', heartbeat);
        return () => {
            disposed = true;
            controller.abort();
            window.clearInterval(timer);
            document.removeEventListener('visibilitychange', heartbeat);
        };
    }, [accountId]);

    useEffect(() => {
        if (!warning) return;
        const timer = window.setInterval(() => setNow(Date.now()), 1000);
        return () => window.clearInterval(timer);
    }, [warning]);

    async function respond(action: 'confirm_farmasi_online' | 'set_farmasi_offline') {
        if (submitting) return;
        setSubmitting(true);
        try {
            const token = document.cookie.split('; ').find(value => value.startsWith('XSRF-TOKEN='))?.split('=').slice(1).join('=');
            const response = await fetch('/actions/' + action + '.php', {
                method: 'POST', credentials: 'same-origin',
                headers: { Accept: 'application/json', ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}) },
            });
            if (!response.ok || response.redirected) throw new Error('Konfirmasi gagal.');
            setWarning(null);
            if (action === 'set_farmasi_offline') {
                window.dispatchEvent(new CustomEvent('ems-pharmacy-offline', { detail: 'Status farmasi diubah menjadi offline.' }));
            }
        } catch {
            setNotice('Status farmasi belum dapat diperbarui. Silakan coba lagi.');
        } finally {
            setSubmitting(false);
        }
    }

    const seconds = warning ? Math.max(0, Math.ceil((warning.deadline - now) / 1000)) : 0;
    return <><Dialog open={!!warning && !notice} onOpenChange={() => {}}>
        <DialogContent showCloseButton={false}>
            <DialogHeader>
                <DialogTitle>Konfirmasi Status Farmasi</DialogTitle>
                <DialogDescription>{warning?.message}</DialogDescription>
            </DialogHeader>
            <p>Otomatis offline dalam {Math.floor(seconds / 60)} menit {seconds % 60} detik.</p>
            <DialogFooter>
                <Button variant="outline" disabled={submitting} onClick={() => void respond('set_farmasi_offline')}>Jadikan offline</Button>
                <Button disabled={submitting || seconds === 0} onClick={() => void respond('confirm_farmasi_online')}>Saya masih online</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog><Dialog open={!!notice} onOpenChange={open => { if (!open) setNotice(null); }}>
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Status Farmasi</DialogTitle>
                <DialogDescription>{notice}</DialogDescription>
            </DialogHeader>
            <DialogFooter><Button onClick={() => setNotice(null)}>Tutup</Button></DialogFooter>
        </DialogContent>
    </Dialog></>;
}
