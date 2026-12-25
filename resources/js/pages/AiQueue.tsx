import { Head } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';

type Entry = { requester_name: string; feature_label: string; waited_seconds?: number; running_seconds?: number };
type Status = { status: string; position: number | null; waited_seconds: number; estimated_wait_seconds: number; job_running_seconds: number; worker_delayed: boolean; queue_ahead: Entry[]; active: Entry[]; result?: unknown; error?: string };
type Props = { job_id: number; feature: string; requester: string; next_url: string };
const labels: Record<string, string> = { queued: 'Menunggu giliran di antrean…', running: 'Model AI sedang bekerja…', completed: 'Permintaan selesai.', failed: 'Permintaan tidak berhasil.' };
function duration(seconds: number) {
    const n = Math.max(0, seconds || 0);
    return n < 60 ? `${n} detik` : `${Math.floor(n / 60)} menit ${n % 60} detik`;
}
export default function AiQueue({ job_id, feature, requester, next_url }: Props) {
    const [status, setStatus] = useState<Status>();
    const [error, setError] = useState('');
    useEffect(() => {
        let stopped = false;
        let timer: ReturnType<typeof setTimeout>;
        let workerActive = false;
        let nextWorkerAttempt = 0;
        let workerBackoff = 1200;
        let pollDelay = 1800;
        const controller = new AbortController();
        const triggerWorker = async () => {
            if (stopped || workerActive || Date.now() < nextWorkerAttempt) return;
            workerActive = true;
            try {
                const token = document.cookie.split('; ').find(cookie => cookie.startsWith('XSRF-TOKEN='))?.split('=')[1];
                const response = await fetch('/ajax/ai_queue_work.php', {
                    method: 'POST', credentials: 'same-origin', cache: 'no-store', signal: controller.signal,
                    headers: { Accept: 'application/json', ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}) },
                });
                const data = await response.json() as { ok?: boolean; status?: string };
                if (!response.ok || !data.ok) throw new Error('Worker unavailable');
                workerBackoff = data.status === 'idle' ? Math.min(15000, Math.round(workerBackoff * 1.7)) : 1200;
            } catch {
                workerBackoff = Math.min(15000, Math.round(workerBackoff * 1.7));
            } finally {
                workerActive = false;
                nextWorkerAttempt = Date.now() + workerBackoff;
            }
        };
        const poll = async () => {
            if (stopped) return;
            void triggerWorker();
            try {
                const response = await fetch(`/ajax/ai_queue_status.php?job_id=${job_id}`, { credentials: 'same-origin', cache: 'no-store', signal: controller.signal, headers: { Accept: 'application/json' } });
                if (response.redirected || response.status === 401 || response.status === 404) {
                    setError('Sesi berakhir atau pekerjaan tidak ditemukan.');
                    return;
                }
                const data = await response.json();
                if (!response.ok || !data.ok) throw new Error(data.error || 'Status belum dapat dimuat.');
                if (stopped) return;
                setStatus(data);
                setError('');
                if (data.status === 'completed' || data.status === 'failed') return;
            } catch {
                if (stopped) return;
                setError('Koneksi terputus. Mencoba kembali…');
            }
            if (!stopped) {
                timer = setTimeout(poll, pollDelay);
                pollDelay = Math.min(8000, pollDelay * 1.35);
            }
        };
        void poll();
        return () => { stopped = true; controller.abort(); clearTimeout(timer); };
    }, [job_id]);
    useEffect(() => {
        if (status?.status !== 'completed' || !next_url) return;
        const timer = setTimeout(() => window.location.assign(next_url), 1200);
        return () => clearTimeout(timer);
    }, [status?.status, next_url]);
    return <><Head title="AI Queue" /><main className="bg-muted/40 flex min-h-dvh items-center justify-center p-3 sm:p-6">
        <Card className="w-full max-w-2xl"><CardContent className="space-y-5">
            <header className="space-y-1"><p className="text-muted-foreground text-sm font-medium">AI Queue</p>
                <h1 className="text-2xl font-semibold sm:text-3xl">Permintaan Anda sedang diproses</h1>
                <p className="text-muted-foreground">{feature} untuk {requester}</p></header>
            {status && !['completed', 'failed'].includes(status.status) && <div className="bg-muted h-2 overflow-hidden rounded-full"><div className="bg-primary h-full w-1/3 animate-pulse rounded-full" /></div>}
            <div aria-live="polite" className="space-y-1"><p className="font-medium">{status ? labels[status.status] : 'Menghubungkan ke antrean…'}</p>
                {error && <p className="text-destructive text-sm">{error}</p>}
                {status?.status === 'queued' && <p className="text-muted-foreground text-sm">Posisi {status.position} · Menunggu {duration(status.waited_seconds)} · Perkiraan {duration(status.estimated_wait_seconds)}</p>}
                {status?.status === 'running' && <p className="text-muted-foreground text-sm">Diproses selama {duration(status.job_running_seconds)}</p>}
                {status?.worker_delayed && <p className="text-destructive text-sm">Worker belum memproses antrean. Hubungi administrator.</p>}
            </div>
            {status && <div className="bg-muted/40 space-y-4 rounded-xl border p-4">
                {([['Penggunaan AI saat ini', status.active], ['Menunggu sebelum Anda', status.queue_ahead]] as const).map(([title, entries]) =>
                    <section key={title}><h2 className="mb-2 text-sm font-semibold">{title}</h2>
                        {entries.length ? <ul className="list-disc space-y-1 pl-5 text-sm">{entries.map((entry, i) => <li key={i}>{entry.requester_name} · {entry.feature_label} · {duration(entry.running_seconds ?? entry.waited_seconds ?? 0)}</li>)}</ul> : <p className="text-muted-foreground text-sm">Tidak ada aktivitas.</p>}
                    </section>)}
            </div>}
            {status?.status === 'failed' && <p className="text-destructive">{status.error}</p>}
            {status?.status === 'completed' && !next_url && status.result != null && <pre className="bg-muted overflow-auto rounded-lg p-3 text-sm">{JSON.stringify(status.result, null, 2)}</pre>}
            {(['completed', 'failed'].includes(status?.status ?? '') || error.includes('Sesi berakhir')) && <Button render={<a href={next_url || '/dashboard'} />}>Lanjut ke halaman</Button>}
            <p className="text-muted-foreground text-xs">Status diperbarui otomatis selama halaman terbuka.</p>
        </CardContent></Card>
    </main></>;
}
