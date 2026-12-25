import { router } from '@inertiajs/react';
import { Download } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { csrfHeaders } from '@/lib/csrf';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type Batch = { synced?: number; absent?: number; next?: number | null; error?: string };

export function ConsumerProfileSync({ unit }: { unit: string }) {
    const [open, setOpen] = useState(false);
    const [mode, setMode] = useState('all');
    const [running, setRunning] = useState(false);
    const [message, setMessage] = useState('');
    const [error, setError] = useState('');
    const stop = useRef(false);
    const request = useRef<AbortController | null>(null);
    useEffect(() => () => request.current?.abort(), []);

    async function start() {
        if (request.current) return;
        const controller = new AbortController();
        request.current = controller;
        stop.current = false;
        setRunning(true);
        setError('');
        setMessage('Menghubungi MDT…');
        let before: number | null = null;
        let synced = 0;
        let absent = 0;
        try {
            do {
                const response = await fetch('/dashboard/consumers/sync-profiles', {
                    method: 'POST',
                    headers: { ...csrfHeaders(), Accept: 'application/json', 'Content-Type': 'application/json' },
                    body: JSON.stringify({ unit, mode, before }),
                    signal: controller.signal,
                });
                if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) {
                    setError([401, 403, 419].includes(response.status) ? 'Periksa sesi dan izin akun Anda.' : 'Sinkronisasi gagal. Coba lagi nanti.');
                    break;
                }
                const batch: Batch = await response.json();
                if (batch.error && batch.synced === undefined) {
                    setMessage(synced + absent ? `${synced} profil disinkronkan · ${absent} tidak ditemukan di MDT` : '');
                    setError(batch.error.includes('belum dikonfigurasi')
                        ? `Sinkronisasi belum dimulai. Server ${unit === 'alta' ? 'Alta' : 'Roxwood'} memerlukan akses API MDT. Login Firefox hanya berlaku di browser. Minta pengelola MDT menyediakan akses API untuk server ini.`
                        : batch.error);
                    break;
                }
                synced += batch.synced ?? 0;
                absent += batch.absent ?? 0;
                before = batch.next ?? null;
                setMessage(`${synced} profil disinkronkan · ${absent} tidak ditemukan di MDT`);
                if (batch.error) {
                    setError(batch.error);
                    break;
                }
                if (stop.current && before !== null) {
                    setMessage(previous => 'Dihentikan. ' + previous);
                    break;
                }
                if (before === null) setMessage(previous => synced + absent ? 'Selesai. ' + previous : 'Tidak ada profil yang perlu diperiksa.');
            } while (before !== null && !controller.signal.aborted);
        } catch {
            if (!controller.signal.aborted) setError('Koneksi terputus. Periksa jaringan lalu coba lagi.');
        } finally {
            request.current = null;
            setRunning(false);
            if (synced && !controller.signal.aborted) router.reload({ only: ['transactions', 'totals', 'total', 'page_count'] });
        }
    }

    return <>
        <Button type="button" onClick={() => setOpen(true)}><Download /> Tarik API</Button>
        <Dialog open={open} onOpenChange={value => { if (!running) setOpen(value); }}>
            <DialogContent className="max-w-md">
                <DialogHeader>
                    <DialogTitle>Tarik profil konsumen dari MDT</DialogTitle>
                    <DialogDescription>Semua periode transaksi {unit === 'alta' ? 'Alta' : 'Roxwood'} akan diperiksa. Biarkan halaman ini terbuka sampai selesai.</DialogDescription>
                </DialogHeader>
                <fieldset disabled={running} className="grid gap-3 text-sm">
                    <legend className="mb-2 font-medium">Pilih profil</legend>
                    {['all', 'missing'].map(value => <label key={value} className="flex items-center gap-2">
                        <input type="radio" name="profile-mode" checked={mode === value} onChange={() => { setMode(value); setError(''); setMessage(''); }} />
                        {value === 'all' ? 'Lengkapi dan perbarui semua profil' : 'Hanya profil yang belum lengkap'}
                    </label>)}
                </fieldset>
                <p className="text-muted-foreground text-sm">Kolom kosong dari MDT tidak akan menghapus data lama.</p>
                {message && <p role="status" className="text-sm">{message}</p>}
                {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
                <div className="flex justify-end gap-2">
                    {running ? <Button variant="outline" onClick={() => {
                        stop.current = true;
                        setMessage('Menyelesaikan kelompok yang sedang diproses…');
                    }}>Hentikan</Button> : <>
                        <Button variant="outline" onClick={() => setOpen(false)}>Tutup</Button>
                        <Button onClick={start}>{error ? 'Coba lagi' : 'Mulai'}</Button>
                    </>}
                </div>
            </DialogContent>
        </Dialog>
    </>;
}
