import { useEffect, useState } from 'react';
import { csrfHeaders } from './csrf';

let working = false;

export function useRoxyQueue(jobId?: number) {
    const [notice, setNotice] = useState('');
    useEffect(() => {
        setNotice('');
        if (!jobId) return;
        const controller = new AbortController();
        let timer: number;
        async function check() {
            if (controller.signal.aborted) return;
            timer = window.setTimeout(check, 8000);
            if (working || document.hidden) return;
            working = true;
            try {
                const response = await fetch('/ajax/ai_queue_status.php?job_id=' + jobId, {
                    headers: { Accept: 'application/json' }, cache: 'no-store',
                    signal: AbortSignal.any([controller.signal, AbortSignal.timeout(6500)]),
                });
                if (response.redirected || response.status === 401) {
                    setNotice('Sesi berakhir. Silakan login kembali.');
                    return;
                }
                const data = await response.json();
                if (!response.ok || !data.ok) throw new Error();
                if (controller.signal.aborted) return;
                setNotice(data.worker_delayed ? 'Antrean tertunda. Roxy mencoba menghubungkan ulang.' : '');
                if (data.status !== 'queued' || data.active?.length || data.position !== 1) return;
                await fetch('/ajax/ai_queue_work.php', {
                    method: 'POST', headers: { ...csrfHeaders(), Accept: 'application/json' },
                    signal: AbortSignal.timeout(180000),
                });
            } catch {
                if (!controller.signal.aborted) setNotice('Menghubungkan kembali ke antrean Roxy…');
            } finally { working = false; }
        }
        void check();
        return () => { controller.abort(); window.clearTimeout(timer); };
    }, [jobId]);
    return jobId ? notice : '';
}
